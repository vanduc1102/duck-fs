use super::helpers::*;
use super::*;
use crate::http_utils::PayloadTooLarge;

use base64::engine::general_purpose::STANDARD_NO_PAD;
use tokio::io::AsyncWriteExt;

/// Response header carrying the SHA-256 of a stored file, as lowercase hex.
const SHA256_HEADER: &str = "x-duck-fs-sha256";

#[derive(Debug, Serialize)]
struct EditData {
    href: String,
    kind: DataKind,
    uri_prefix: String,
    version: String,
    allow_upload: bool,
    allow_delete: bool,
    auth: bool,
    user: Option<String>,
    editable: bool,
}

impl Server {
    pub(super) async fn handle_upload(
        &self,
        path: &Path,
        upload_offset: Option<u64>,
        size: u64,
        req: Request,
        res: &mut Response,
    ) -> Result<()> {
        let args = self.args();
        let limit = args.max_upload_size;
        let start = upload_offset.unwrap_or(0);

        // Reject an oversized upload before touching the filesystem when the
        // client declared its size: `PUT` replaces the file, `PATCH` extends it
        // from `start`.
        if limit > 0 {
            let declared = req
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok());
            if let Some(declared) = declared {
                if start.saturating_add(declared) > limit {
                    DuckFsErrorCode::UploadTooLarge.respond(res);
                    return Ok(());
                }
            }
        }

        // Digest headers describe the request body. Read them before the body
        // is consumed, and keep the length the file had before this request so
        // a failed verification can be rolled back.
        let content_md5 = header_str(req.headers(), "content-md5");
        let digest = header_str(req.headers(), "digest");
        let previous_len = fs::metadata(path).await.map(|meta| meta.len()).ok();

        ensure_path_parent(path).await?;
        let (mut file, status) = match upload_offset {
            None => (fs::File::create(path).await?, StatusCode::CREATED),
            Some(offset) if offset == size => (
                fs::OpenOptions::new().append(true).open(path).await?,
                StatusCode::NO_CONTENT,
            ),
            Some(offset) => {
                let mut file = fs::OpenOptions::new().write(true).open(path).await?;
                file.seek(SeekFrom::Start(offset)).await?;
                (file, StatusCode::NO_CONTENT)
            }
        };
        let stream = IncomingStream::new(req.into_body()).map_err(io::Error::other);
        // Without a declared size the body can still be streamed past the cap,
        // so enforce the remaining budget while copying.
        let budget = if limit == 0 {
            u64::MAX
        } else {
            limit.saturating_sub(start)
        };
        let body_reader = StreamReader::new(SizeLimitedStream::new(stream, budget));

        pin_mut!(body_reader);

        let _upload = self.metrics.upload_started();
        // Hash while copying: the body is never buffered beyond one chunk.
        let mut md5 = md5::Context::new();
        let mut sha256 = Sha256::new();
        let mut buffer = vec![0u8; BUF_SIZE];
        let ret = loop {
            match body_reader.read(&mut buffer).await {
                Ok(0) => break Ok(()),
                Ok(n) => {
                    md5.consume(&buffer[..n]);
                    sha256.update(&buffer[..n]);
                    if let Err(err) = file.write_all(&buffer[..n]).await {
                        break Err(err);
                    }
                }
                Err(err) => break Err(err),
            }
        };
        let ret = match ret {
            Ok(()) => file.flush().await,
            Err(err) => Err(err),
        };
        let size = fs::metadata(path)
            .await
            .map(|v| v.len())
            .unwrap_or_default();
        if let Err(err) = ret {
            if err
                .get_ref()
                .and_then(|err| err.downcast_ref::<PayloadTooLarge>())
                .is_some()
            {
                // A new file was only partially written: remove it. A resumed
                // upload keeps its partial data so the client can retry.
                if upload_offset.is_none() {
                    let _ = tokio::fs::remove_file(&path).await;
                }
                DuckFsErrorCode::UploadTooLarge.respond(res);
                return Ok(());
            }
            if upload_offset.is_none() && size < RESUMABLE_UPLOAD_MIN_SIZE {
                let _ = tokio::fs::remove_file(&path).await;
            }
            return Err(err.into());
        }

        let md5 = md5.finalize().0;
        let sha256 = sha256.finalize();

        if !upload_digests_match(content_md5.as_deref(), digest.as_deref(), &md5, &sha256) {
            // The body was already streamed to disk; undo as much as possible.
            drop(file);
            rollback_upload(path, previous_len).await;
            DuckFsErrorCode::UploadDigestMismatch.respond(res);
            return Ok(());
        }

        drop(file);
        let sha256 = if upload_offset.is_none() {
            hex::encode(sha256)
        } else {
            // A resumed upload only hashed the bytes it sent, so read back the
            // stored file to report the hash of its full content.
            sha256_file(path).await?
        };
        res.headers_mut().insert(SHA256_HEADER, sha256.parse()?);

        *res.status_mut() = status;

        Ok(())
    }

    /// Whether a recursive write on the guarded path would also affect a path
    /// with a stricter rule.
    ///
    /// Recursive operations must be rejected then: `remove_dir_all` and
    /// `rename` act on the whole subtree, so they would remove or relocate a
    /// child that a direct request to that child is not allowed to touch.
    pub(super) fn has_restricted_descendant(access_paths: &AccessPaths) -> bool {
        access_paths.has_stricter_descendant(AccessPerm::ReadWrite)
    }

    pub(super) async fn handle_delete(
        &self,
        path: &Path,
        is_dir: bool,
        user: Option<&str>,
        res: &mut Response,
    ) -> Result<()> {
        let args = self.args();
        if args.trash {
            let original_path = self.relative_parts(path).join("/");
            if original_path.is_empty() {
                DuckFsErrorCode::InvalidPath.respond(res);
                return Ok(());
            }
            crate::trash::move_to_trash(&args.serve_path, path, &original_path, user).await?;
        } else {
            match is_dir {
                true => fs::remove_dir_all(path).await?,
                false => fs::remove_file(path).await?,
            }
        }

        status_no_content(res);
        Ok(())
    }

    pub(super) async fn handle_internal(
        &self,
        req_path: &str,
        head_only: bool,
        headers: &HeaderMap<HeaderValue>,
        res: &mut Response,
    ) -> Result<bool> {
        if let Some(name) = req_path.strip_prefix(&self.assets_prefix) {
            match self.args().assets.as_ref() {
                Some(assets_path) => {
                    let path = match join_within(assets_path, name) {
                        Some(path) => path,
                        None => {
                            status_not_found(res);
                            return Ok(true);
                        }
                    };
                    if path.exists() {
                        self.handle_send_file(&path, headers, head_only, res)
                            .await?;
                    } else {
                        status_not_found(res);
                        return Ok(true);
                    }
                }
                None => match name {
                    "index.js" => {
                        res.headers_mut().insert(
                            "content-type",
                            HeaderValue::from_static("application/javascript; charset=UTF-8"),
                        );
                        res.headers_mut()
                            .typed_insert(ContentLength(INDEX_JS.len() as u64));
                        if !head_only {
                            *res.body_mut() = body_full(INDEX_JS);
                        }
                    }
                    "index.css" => {
                        res.headers_mut().insert(
                            "content-type",
                            HeaderValue::from_static("text/css; charset=UTF-8"),
                        );
                        res.headers_mut()
                            .typed_insert(ContentLength(INDEX_CSS.len() as u64));
                        if !head_only {
                            *res.body_mut() = body_full(INDEX_CSS);
                        }
                    }
                    "bootstrap.min.css" => {
                        res.headers_mut().insert(
                            "content-type",
                            HeaderValue::from_static("text/css; charset=UTF-8"),
                        );
                        res.headers_mut()
                            .typed_insert(ContentLength(BOOTSTRAP_CSS.len() as u64));
                        if !head_only {
                            *res.body_mut() = body_full(BOOTSTRAP_CSS);
                        }
                    }
                    "bootstrap.bundle.min.js" => {
                        res.headers_mut().insert(
                            "content-type",
                            HeaderValue::from_static("application/javascript; charset=UTF-8"),
                        );
                        res.headers_mut()
                            .typed_insert(ContentLength(BOOTSTRAP_JS.len() as u64));
                        if !head_only {
                            *res.body_mut() = body_full(BOOTSTRAP_JS);
                        }
                    }
                    "favicon.ico" => {
                        res.headers_mut()
                            .insert("content-type", HeaderValue::from_static("image/x-icon"));
                        res.headers_mut()
                            .typed_insert(ContentLength(FAVICON_ICO.len() as u64));
                        if !head_only {
                            *res.body_mut() = body_full(FAVICON_ICO);
                        }
                    }
                    "favicon.svg" => {
                        res.headers_mut()
                            .insert("content-type", HeaderValue::from_static("image/svg+xml"));
                        res.headers_mut()
                            .typed_insert(ContentLength(FAVICON_SVG.len() as u64));
                        if !head_only {
                            *res.body_mut() = body_full(FAVICON_SVG);
                        }
                    }
                    _ => {
                        status_not_found(res);
                    }
                },
            }
            res.headers_mut()
                .insert("cache-control", HeaderValue::from_static("no-cache"));
            res.headers_mut().insert(
                "x-content-type-options",
                HeaderValue::from_static("nosniff"),
            );
            Ok(true)
        } else if req_path == HEALTH_CHECK_PATH {
            res.headers_mut()
                .typed_insert(ContentType::from(mime_guess::mime::APPLICATION_JSON));
            let body = r#"{"status":"OK"}"#;
            res.headers_mut()
                .typed_insert(ContentLength(body.len() as u64));
            if !head_only {
                *res.body_mut() = body_full(body);
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub(super) async fn handle_send_file(
        &self,
        path: &Path,
        headers: &HeaderMap<HeaderValue>,
        head_only: bool,
        res: &mut Response,
    ) -> Result<()> {
        let (file, meta) = tokio::join!(fs::File::open(path), fs::metadata(path),);
        let (mut file, meta) = (file?, meta?);
        let size = meta.len();
        let mut use_range = true;
        let cache_headers = extract_cache_headers(&meta);
        if !check_preconditions(headers, cache_headers.as_ref(), true, res) {
            return Ok(());
        }
        if let Some((etag, last_modified)) = cache_headers {
            res.headers_mut()
                .typed_insert(CacheControl::new().with_no_cache());
            res.headers_mut().typed_insert(last_modified);
            res.headers_mut().typed_insert(etag.clone());

            if headers.typed_get::<Range>().is_some() {
                use_range = headers
                    .typed_get::<IfRange>()
                    .map(|if_range| !if_range.is_modified(Some(&etag), Some(&last_modified)))
                    // Always be fresh if there is no validators
                    .unwrap_or(true);
            } else {
                use_range = false;
            }
        }

        // RFC 9110 §14.2: a server MAY ignore Range when the selected
        // representation has no content. A zero-length representation has no
        // non-empty byte range to serve and a 206 response cannot express an
        // empty one, so ignore Range and fall through to a 200 response.
        let ranges = if use_range && size != 0 {
            headers.get(RANGE).map(|range| {
                range
                    .to_str()
                    .ok()
                    .and_then(|range| parse_range(range, size))
            })
        } else {
            None
        };

        res.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_str(&get_content_type(path).await?)?,
        );

        let filename = try_get_file_name(path)?;
        set_content_disposition(res, true, filename)?;

        res.headers_mut().typed_insert(AcceptRanges::bytes());

        if let Some(ranges) = ranges {
            if let Some(ranges) = ranges {
                if ranges.len() == 1 {
                    let (start, end) = ranges[0];
                    file.seek(SeekFrom::Start(start)).await?;
                    let range_size = end - start + 1;
                    *res.status_mut() = StatusCode::PARTIAL_CONTENT;
                    let content_range = format!("bytes {start}-{end}/{size}");
                    res.headers_mut()
                        .insert(CONTENT_RANGE, content_range.parse()?);
                    res.headers_mut()
                        .insert(CONTENT_LENGTH, format!("{range_size}").parse()?);
                    if head_only {
                        return Ok(());
                    }

                    let stream_body = StreamBody::new(
                        LengthLimitedStream::new(file, range_size as usize)
                            .map_ok(Frame::data)
                            .map_err(|err| anyhow!("{err}")),
                    );
                    let boxed_body = stream_body.boxed();
                    *res.body_mut() = boxed_body;
                } else {
                    *res.status_mut() = StatusCode::PARTIAL_CONTENT;
                    let boundary = Uuid::new_v4();
                    let content_type = get_content_type(path).await?;
                    let footer = format!("--{boundary}--\r\n");

                    // Compute the exact length up front, so a HEAD request (and
                    // the Content-Length header) never has to read the file.
                    let mut content_length = footer.len();
                    for (start, end) in &ranges {
                        let range_size = end - start + 1;
                        let part_header = format!(
                            "--{boundary}\r\nContent-Type: {content_type}\r\nContent-Range: bytes {start}-{end}/{size}\r\n\r\n",
                        );
                        content_length = content_length
                            .saturating_add(part_header.len())
                            .saturating_add(usize::try_from(range_size).unwrap_or(usize::MAX))
                            .saturating_add(2);
                    }

                    res.headers_mut().insert(
                        CONTENT_TYPE,
                        format!("multipart/byteranges; boundary={boundary}").parse()?,
                    );
                    res.headers_mut()
                        .insert(CONTENT_LENGTH, format!("{content_length}").parse()?);
                    if head_only {
                        return Ok(());
                    }

                    // Stream the parts instead of materializing the whole body
                    // in memory.
                    let stream = async_stream::try_stream! {
                        let mut buffer = vec![0; BUF_SIZE];
                        for (start, end) in ranges {
                            file.seek(SeekFrom::Start(start)).await?;
                            let part_header = format!(
                                "--{boundary}\r\nContent-Type: {content_type}\r\nContent-Range: bytes {start}-{end}/{size}\r\n\r\n",
                            );
                            yield Bytes::from(part_header);
                            let mut remaining = end - start + 1;
                            while remaining > 0 {
                                let want = remaining.min(BUF_SIZE as u64) as usize;
                                file.read_exact(&mut buffer[..want]).await?;
                                yield Bytes::copy_from_slice(&buffer[..want]);
                                remaining -= want as u64;
                            }
                            yield Bytes::from_static(b"\r\n");
                        }
                        yield Bytes::from(footer);
                    };
                    let stream_body = StreamBody::new(
                        stream
                            .map_ok(Frame::data)
                            .map_err(|err: io::Error| anyhow::Error::new(err)),
                    );
                    *res.body_mut() = stream_body.boxed();
                }
            } else {
                *res.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
                res.headers_mut()
                    .insert(CONTENT_RANGE, format!("bytes */{size}").parse()?);
            }
        } else {
            res.headers_mut()
                .insert(CONTENT_LENGTH, format!("{size}").parse()?);
            if head_only {
                return Ok(());
            }

            let reader_stream = ReaderStream::with_capacity(file, BUF_SIZE);
            let stream_body = StreamBody::new(
                reader_stream
                    .map_ok(Frame::data)
                    .map_err(|err| anyhow!("{err}")),
            );
            let boxed_body = stream_body.boxed();
            *res.body_mut() = boxed_body;
        }
        Ok(())
    }

    pub(super) async fn handle_edit_file(
        &self,
        path: &Path,
        kind: DataKind,
        head_only: bool,
        user: Option<String>,
        access_paths: &AccessPaths,
        res: &mut Response,
    ) -> Result<()> {
        let (file, meta) = tokio::join!(fs::File::open(path), fs::metadata(path),);
        let (file, meta) = (file?, meta?);
        let args = self.args();
        let href = format!("/{}", normalize_path(path.strip_prefix(&args.serve_path)?));
        let mut buffer: Vec<u8> = vec![];
        file.take(1024).read_to_end(&mut buffer).await?;
        let editable =
            meta.len() <= EDITABLE_TEXT_MAX_SIZE && content_inspector::inspect(&buffer).is_text();
        let readwrite =
            access_paths.perm().readwrite() && self.path_readwrite(path, user.as_deref()).await;
        let data = EditData {
            href,
            kind,
            uri_prefix: args.uri_prefix.clone(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            allow_upload: args.allow_upload && readwrite,
            allow_delete: args.allow_delete && readwrite,
            auth: args.auth.has_users(),
            user,
            editable,
        };
        res.headers_mut()
            .typed_insert(ContentType::from(mime_guess::mime::TEXT_HTML_UTF_8));
        let index_data = STANDARD.encode(serde_json::to_string(&data)?);
        let output = self
            .render_html(&self.html)
            .replace("__INDEX_DATA__", &index_data);
        res.headers_mut()
            .typed_insert(ContentLength(output.len() as u64));
        res.headers_mut()
            .typed_insert(CacheControl::new().with_no_cache());
        if head_only {
            return Ok(());
        }
        *res.body_mut() = body_full(output);
        Ok(())
    }

    pub(super) async fn handle_hash_file(
        &self,
        path: &Path,
        head_only: bool,
        res: &mut Response,
    ) -> Result<()> {
        let output = sha256_file(path).await?;
        // Expose the hash as a header too, so `HEAD ?hash` can query it without
        // a response body.
        res.headers_mut().insert(SHA256_HEADER, output.parse()?);
        res.headers_mut()
            .typed_insert(ContentType::from(mime_guess::mime::TEXT_HTML_UTF_8));
        res.headers_mut()
            .typed_insert(ContentLength(output.len() as u64));
        if !head_only {
            *res.body_mut() = body_full(output);
        }
        Ok(())
    }

    pub(super) async fn handle_tokengen(
        &self,
        relative_path: &str,
        user: Option<String>,
        head_only: bool,
        res: &mut Response,
    ) -> Result<()> {
        let user = match user {
            Some(user) => user,
            None => {
                self.auth_reject(res, false)?;
                return Ok(());
            }
        };
        let output = self.args().auth.generate_token(relative_path, &user)?;
        res.headers_mut()
            .typed_insert(ContentType::from(mime_guess::mime::TEXT_PLAIN_UTF_8));
        res.headers_mut()
            .typed_insert(ContentLength(output.len() as u64));
        if !head_only {
            *res.body_mut() = body_full(output);
        }
        Ok(())
    }
}

/// Value of a request header as a `String`, when it is valid UTF-8.
fn header_str(headers: &HeaderMap<HeaderValue>, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

/// Undo a failed upload.
///
/// A file created by the request is removed. A file that already existed is
/// truncated back to its previous length: for a resumed upload that restores
/// the untouched prefix, and for an overwritten file it at least restores the
/// previous size (its old content was already truncated by the upload).
async fn rollback_upload(path: &Path, previous_len: Option<u64>) {
    match previous_len {
        None => {
            let _ = fs::remove_file(path).await;
        }
        Some(len) => {
            if let Ok(file) = fs::OpenOptions::new().write(true).open(path).await {
                let _ = file.set_len(len).await;
            }
        }
    }
}

/// Decode a base64 digest value.
///
/// Accepts the RFC 9530 structured-field byte-sequence syntax (`:...:`) and
/// missing padding, both of which appear in client `Digest` headers.
fn decode_base64_digest(value: &str) -> Option<Vec<u8>> {
    let value = value.trim().trim_matches('"');
    let value = value
        .strip_prefix(':')
        .and_then(|inner| inner.strip_suffix(':'))
        .unwrap_or(value);
    STANDARD
        .decode(value)
        .ok()
        .or_else(|| STANDARD_NO_PAD.decode(value).ok())
}

/// Decode a `Content-MD5` value: base64 per RFC 1864, hex for lenient clients.
fn decode_content_md5(value: &str) -> Option<[u8; 16]> {
    if let Some(bytes) = decode_base64_digest(value) {
        if let Ok(bytes) = <[u8; 16]>::try_from(bytes) {
            return Some(bytes);
        }
    }
    let bytes = hex::decode(value.trim()).ok()?;
    <[u8; 16]>::try_from(bytes).ok()
}

/// Extract the SHA-256 value of a `Digest` header (`sha-256=<base64>`).
///
/// The outer `Option` is `None` when the header declares no SHA-256 digest.
/// The inner one is `None` when it does but the value is malformed.
fn parse_sha256_digest(value: &str) -> Option<Option<Vec<u8>>> {
    for part in value.split(',') {
        let Some((algorithm, digest)) = part.split_once('=') else {
            continue;
        };
        let algorithm = algorithm.trim();
        if !algorithm.eq_ignore_ascii_case("sha-256") && !algorithm.eq_ignore_ascii_case("sha256") {
            continue;
        }
        return Some(decode_base64_digest(digest).filter(|bytes| bytes.len() == 32));
    }
    None
}

/// Whether every digest declared by the upload request matches the body that
/// was received.
fn upload_digests_match(
    content_md5: Option<&str>,
    digest: Option<&str>,
    md5: &[u8; 16],
    sha256: &[u8],
) -> bool {
    if let Some(value) = content_md5 {
        if decode_content_md5(value).is_none_or(|expected| expected != *md5) {
            return false;
        }
    }
    if let Some(value) = digest {
        if let Some(expected) = parse_sha256_digest(value) {
            if expected.is_none_or(|expected| expected != sha256) {
                return false;
            }
        }
    }
    true
}
