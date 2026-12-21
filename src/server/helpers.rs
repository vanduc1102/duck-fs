use super::*;

pub(super) fn to_timestamp(time: &SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Build an ETag from file metadata without reading the file contents.
/// Nanosecond mtime and, on Unix, device/inode reduce collisions between files.
pub(super) fn etag_from_metadata(meta: &Metadata) -> Option<String> {
    let mtime = meta.modified().ok()?;
    let timestamp = mtime
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let size = meta.len();

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(format!(
            r#""{timestamp}-{size}-{:x}-{:x}""#,
            meta.dev(),
            meta.ino()
        ))
    }

    #[cfg(not(unix))]
    {
        Some(format!(r#""{timestamp}-{size}""#))
    }
}

pub(super) fn parse_task_id(value: &str) -> Option<u64> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

pub(super) fn respond_json<T: Serialize>(
    res: &mut Response,
    status: StatusCode,
    value: &T,
    head_only: bool,
) -> Result<()> {
    let output = serde_json::to_string(value)?;
    res.headers_mut()
        .typed_insert(ContentType::from(mime_guess::mime::APPLICATION_JSON));
    res.headers_mut()
        .typed_insert(ContentLength(output.len() as u64));
    res.headers_mut()
        .typed_insert(CacheControl::new().with_no_cache());
    *res.status_mut() = status;
    if !head_only {
        *res.body_mut() = body_full(output);
    }
    Ok(())
}

pub(super) fn normalize_path<P: AsRef<Path>>(path: P) -> String {
    let path = path.as_ref().to_str().unwrap_or_default();
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_string()
    }
}

pub(super) async fn ensure_path_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        if fs::symlink_metadata(parent).await.is_err() {
            fs::create_dir_all(&parent).await?;
        }
    }
    Ok(())
}

/// Whether `path` is a symlink, or a directory containing one at any depth.
///
/// `MOVE` relocates a link without changing its text, so a relative target can
/// begin resolving somewhere else after the move. This check lets the caller
/// refuse such moves when path authorization is enabled.
pub(super) async fn contains_symlink(path: &Path) -> bool {
    match fs::symlink_metadata(path).await {
        Ok(meta) if meta.is_symlink() => true,
        Ok(meta) if meta.is_dir() => {
            let path = path.to_path_buf();
            tokio::task::spawn_blocking(move || {
                WalkDir::new(path)
                    .follow_links(false)
                    .into_iter()
                    .any(|entry| match entry {
                        Ok(entry) => entry.file_type().is_symlink(),
                        // An unreadable subtree could hide a link; fail closed.
                        Err(_) => true,
                    })
            })
            .await
            // Fail closed if the blocking task cannot run.
            .unwrap_or(true)
        }
        _ => false,
    }
}

pub(super) fn add_cors(res: &mut Response) {
    // A wildcard origin cannot be combined with credentialed requests, so the
    // credentials header is deliberately omitted. duck-fs authenticates with
    // Basic/Digest rather than cookies, and CORS stays as permissive as
    // possible for every other request.
    res.headers_mut()
        .typed_insert(AccessControlAllowOrigin::ANY);
    res.headers_mut().insert(
        "Access-Control-Allow-Methods",
        HeaderValue::from_static("*"),
    );
    res.headers_mut().insert(
        "Access-Control-Allow-Headers",
        HeaderValue::from_static("Authorization,*"),
    );
    res.headers_mut().insert(
        "Access-Control-Expose-Headers",
        HeaderValue::from_static("*"),
    );
}

pub(super) fn res_multistatus(res: &mut Response, content: &str) {
    *res.status_mut() = StatusCode::MULTI_STATUS;
    res.headers_mut().insert(
        "content-type",
        HeaderValue::from_static("application/xml; charset=utf-8"),
    );
    *res.body_mut() = body_full(format!(
        r#"<?xml version="1.0" encoding="utf-8" ?>
<D:multistatus xmlns:D="DAV:">
{content}
</D:multistatus>"#,
    ));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArchiveFormat {
    Zip,
    Tar,
    TarGz,
}

impl ArchiveFormat {
    /// Detect the requested archive format from the query flags
    /// (`?zip`, `?tar`, `?tar.gz`).
    pub(super) fn from_query(query_params: &HashMap<String, String>) -> Option<Self> {
        if has_query_flag(query_params, "zip") {
            Some(Self::Zip)
        } else if has_query_flag(query_params, "tar.gz") {
            Some(Self::TarGz)
        } else if has_query_flag(query_params, "tar") {
            Some(Self::Tar)
        } else {
            None
        }
    }

    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
        }
    }

    pub(super) fn content_type(self) -> &'static str {
        match self {
            Self::Zip => "application/zip",
            Self::Tar => "application/x-tar",
            Self::TarGz => "application/gzip",
        }
    }
}

/// Collect the entries of `dir` that may be included in an archive, applying
/// the same hidden/symlink/auth filtering as directory listings.
async fn collect_archive_paths(
    dir: &Path,
    access_paths: AccessPaths,
    hidden: &[String],
    follow_symlinks: bool,
    serve_path: PathBuf,
    auth: AccessControl,
    user: Option<String>,
    running: Arc<AtomicBool>,
) -> Result<Vec<PathBuf>> {
    let hidden = Arc::new(hidden.to_vec());
    let paths = tokio::task::spawn(collect_dir_entries(
        access_paths,
        running,
        dir.to_path_buf(),
        hidden,
        follow_symlinks,
        serve_path,
        auth,
        user,
        None,
        |x| {
            // Include both files and directories. Symbolic links are already
            // resolved by `follow_links`, so `file_type` reports the target's
            // type.
            x.path().symlink_metadata().is_ok() && {
                let file_type = x.file_type();
                file_type.is_file() || file_type.is_dir()
            }
        },
    ))
    .await?;
    Ok(paths)
}

pub(super) async fn zip_dir<W: AsyncWrite + Unpin>(
    writer: &mut W,
    dir: &Path,
    access_paths: AccessPaths,
    hidden: &[String],
    compression: CompressionLevel,
    follow_symlinks: bool,
    serve_path: PathBuf,
    auth: AccessControl,
    user: Option<String>,
    running: Arc<AtomicBool>,
) -> Result<()> {
    let zip_paths = collect_archive_paths(
        dir,
        access_paths,
        hidden,
        follow_symlinks,
        serve_path,
        auth,
        user,
        running,
    )
    .await?;
    let mut zip = ZipWriter::new(&mut *writer).with_compression_level(compression);
    for zip_path in zip_paths.into_iter() {
        let filename = match zip_path
            .strip_prefix(dir)
            .ok()
            .and_then(|v| v.to_str())
            .map(|v| v.replace(MAIN_SEPARATOR, "/"))
        {
            Some(v) => v,
            None => continue,
        };
        // Follow symlinks so that a symlinked entry records the permissions
        // and modification time of its target.
        let meta = match tokio::fs::metadata(&zip_path).await {
            Ok(v) => v,
            Err(_) => continue,
        };
        if meta.is_dir() {
            let options = EntryOptions::from_path_following(&zip_path).await?;
            zip.add_directory(&filename, &options).await?;
        } else {
            zip.add_file(&filename, &zip_path).await?;
        }
    }
    zip.finish().await?;
    Ok(())
}

/// Stream a tar (optionally gzip-compressed) archive of `dir` to `writer`.
pub(super) async fn tar_dir<W>(
    writer: W,
    dir: &Path,
    access_paths: AccessPaths,
    hidden: &[String],
    compression: Compression,
    follow_symlinks: bool,
    serve_path: PathBuf,
    auth: AccessControl,
    user: Option<String>,
    running: Arc<AtomicBool>,
    gzip: bool,
) -> Result<()>
where
    W: AsyncWrite + Unpin + Send + 'static,
{
    let tar_paths = collect_archive_paths(
        dir,
        access_paths,
        hidden,
        follow_symlinks,
        serve_path,
        auth,
        user,
        running,
    )
    .await?;
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let writer = SyncIoBridge::new(writer);
        if gzip {
            let encoder = GzEncoder::new(writer, compression);
            let mut builder = TarBuilder::new(encoder);
            append_tar_entries(&mut builder, &dir, &tar_paths)?;
            builder.into_inner()?.finish()?;
        } else {
            let mut builder = TarBuilder::new(writer);
            append_tar_entries(&mut builder, &dir, &tar_paths)?;
            builder.finish()?;
        }
        Ok(())
    })
    .await??;
    Ok(())
}

fn append_tar_entries<W: std::io::Write>(
    builder: &mut TarBuilder<W>,
    dir: &Path,
    entries: &[PathBuf],
) -> Result<()> {
    for entry in entries {
        let rel = match entry.strip_prefix(dir) {
            Ok(rel) if !rel.as_os_str().is_empty() => rel,
            _ => continue,
        };
        // Follow symlinks so that a symlinked entry records the permissions
        // and modification time of its target.
        let meta = match std::fs::metadata(entry) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        let mut header = TarHeader::new_gnu();
        header.set_mtime(
            meta.modified()
                .ok()
                .and_then(|mtime| mtime.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs())
                .unwrap_or_default(),
        );
        set_tar_header_meta(&mut header, &meta);
        if meta.is_dir() {
            header.set_entry_type(TarEntryType::Directory);
            header.set_size(0);
            let mut name = tar_entry_path(rel).into_os_string();
            if !name.is_empty() {
                name.push("/");
            }
            builder.append_data(&mut header, PathBuf::from(name), std::io::empty())?;
        } else if meta.is_file() {
            header.set_entry_type(TarEntryType::Regular);
            header.set_size(meta.len());
            let mut file = match std::fs::File::open(entry) {
                Ok(file) => file,
                Err(_) => continue,
            };
            builder.append_data(&mut header, tar_entry_path(rel), &mut file)?;
        }
    }
    Ok(())
}

fn tar_entry_path(path: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().replace('\\', "/"))
    } else {
        path.to_path_buf()
    }
}

#[cfg(unix)]
fn set_tar_header_meta(header: &mut TarHeader, meta: &Metadata) {
    use std::os::unix::fs::MetadataExt;
    header.set_mode(meta.mode() & 0o7777);
    header.set_uid(meta.uid() as u64);
    header.set_gid(meta.gid() as u64);
}

#[cfg(not(unix))]
fn set_tar_header_meta(header: &mut TarHeader, meta: &Metadata) {
    header.set_mode(if meta.is_dir() { 0o755 } else { 0o644 });
}

pub(super) fn extract_cache_headers(meta: &Metadata) -> Option<(ETag, LastModified)> {
    let mtime = meta.modified().ok().or_else(|| meta.created().ok())?;
    let etag = etag_from_metadata(meta)?.parse::<ETag>().ok()?;
    let last_modified = LastModified::from(mtime);
    Some((etag, last_modified))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Precondition {
    Passed,
    NotModified,
    Failed,
}

/// Evaluate the conditional request headers against the current representation.
///
/// `allow_not_modified` is true for GET/HEAD, where a matching `If-None-Match`
/// or an unchanged `If-Modified-Since` produces `304 Not Modified`. For all
/// other methods it produces `412 Precondition Failed` instead.
pub(super) fn evaluate_preconditions(
    headers: &HeaderMap<HeaderValue>,
    cache_headers: Option<&(ETag, LastModified)>,
    allow_not_modified: bool,
) -> Precondition {
    let if_match = headers.typed_get::<IfMatch>();
    if let Some(if_match) = &if_match {
        match cache_headers {
            Some((etag, _)) if if_match.precondition_passes(etag) => {}
            _ => return Precondition::Failed,
        }
    }

    // If-Match takes precedence over If-Unmodified-Since.
    if if_match.is_none() {
        if let (Some(if_unmodified_since), Some((_, last_modified))) =
            (headers.typed_get::<IfUnmodifiedSince>(), cache_headers)
        {
            if !if_unmodified_since.precondition_passes((*last_modified).into()) {
                return Precondition::Failed;
            }
        }
    }

    let if_none_match = headers.typed_get::<IfNoneMatch>();
    if let (Some(if_none_match), Some((etag, _))) = (&if_none_match, cache_headers) {
        if !if_none_match.precondition_passes(etag) {
            return if allow_not_modified {
                Precondition::NotModified
            } else {
                Precondition::Failed
            };
        }
    }

    // If-None-Match takes precedence over If-Modified-Since.
    if if_none_match.is_none() && allow_not_modified {
        if let (Some(if_modified_since), Some((_, last_modified))) =
            (headers.typed_get::<IfModifiedSince>(), cache_headers)
        {
            if !if_modified_since.is_modified((*last_modified).into()) {
                return Precondition::NotModified;
            }
        }
    }

    Precondition::Passed
}

/// Check conditional headers, writing a `304` or `412` response when the
/// request must stop. Returns whether the request may proceed.
pub(super) fn check_preconditions(
    headers: &HeaderMap<HeaderValue>,
    cache_headers: Option<&(ETag, LastModified)>,
    allow_not_modified: bool,
    res: &mut Response,
) -> bool {
    match evaluate_preconditions(headers, cache_headers, allow_not_modified) {
        Precondition::Passed => true,
        Precondition::NotModified => {
            if let Some((etag, _)) = cache_headers {
                res.headers_mut().typed_insert(etag.clone());
                res.headers_mut()
                    .typed_insert(CacheControl::new().with_no_cache());
            }
            *res.status_mut() = StatusCode::NOT_MODIFIED;
            false
        }
        Precondition::Failed => {
            DuckFsErrorCode::PreconditionFailed.respond(res);
            false
        }
    }
}

/// Check conditional headers against a target path. Used by the WebDAV
/// methods, where a failed `If-None-Match` must yield `412`, not `304`.
pub(super) fn check_preconditions_for_meta(
    headers: &HeaderMap<HeaderValue>,
    meta: Option<&Metadata>,
    res: &mut Response,
) -> bool {
    let cache_headers = meta.and_then(extract_cache_headers);
    check_preconditions(headers, cache_headers.as_ref(), false, res)
}

pub(super) fn status_not_found(res: &mut Response) {
    *res.status_mut() = StatusCode::NOT_FOUND;
    *res.body_mut() = body_full("Not Found");
}

pub(super) fn status_no_content(res: &mut Response) {
    *res.status_mut() = StatusCode::NO_CONTENT;
}

pub(super) fn set_content_disposition(
    res: &mut Response,
    inline: bool,
    filename: &str,
) -> Result<()> {
    let kind = if inline { "inline" } else { "attachment" };
    let filename: String = filename
        .chars()
        .map(|ch| {
            if ch.is_ascii_control() && ch != '\t' {
                ' '
            } else {
                ch
            }
        })
        .collect();
    let value = if filename.is_ascii() {
        HeaderValue::from_str(&format!("{kind}; filename=\"{filename}\"",))?
    } else {
        HeaderValue::from_str(&format!(
            "{kind}; filename=\"{}\"; filename*=UTF-8''{}",
            filename,
            encode_uri(&filename),
        ))?
    };
    res.headers_mut().insert(CONTENT_DISPOSITION, value);
    Ok(())
}

pub(super) fn is_hidden(hidden: &[String], file_name: &str, is_dir: bool) -> bool {
    hidden.iter().any(|v| {
        if is_dir {
            if let Some(x) = v.strip_suffix('/') {
                return glob(x, file_name);
            }
        }
        glob(v, file_name)
    })
}

/// Hidden patterns extended with the reserved internal directory, so walks
/// (search, archive) never descend into server state such as the trash.
pub(super) fn hidden_patterns(hidden: &[String]) -> Vec<String> {
    let mut patterns = hidden.to_vec();
    patterns.push(crate::trash::INTERNAL_DIR_NAME.to_string());
    patterns
}

impl Server {
    /// Whether an entry name is hidden from listings. The reserved internal
    /// directory is always hidden, even when it is not in `--hidden`.
    pub(super) fn is_hidden_entry(&self, name: &str, is_dir: bool) -> bool {
        name == crate::trash::INTERNAL_DIR_NAME || is_hidden(&self.args().hidden, name, is_dir)
    }
}

pub(super) fn set_webdav_headers(res: &mut Response) {
    res.headers_mut().insert(
        "Allow",
        HeaderValue::from_static(
            "GET,HEAD,PUT,OPTIONS,DELETE,PATCH,PROPFIND,COPY,MOVE,LOCK,UNLOCK,CHECKAUTH,LOGOUT",
        ),
    );
    res.headers_mut()
        .insert("DAV", HeaderValue::from_static("1, 2, 3"));
}

pub(super) async fn get_content_type(path: &Path) -> Result<String> {
    let mut buffer: Vec<u8> = vec![];
    fs::File::open(path)
        .await?
        .take(1024)
        .read_to_end(&mut buffer)
        .await?;
    let mime = mime_guess::from_path(path).first();
    let is_text = content_inspector::inspect(&buffer).is_text();
    let content_type = if is_text {
        let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
        detector.feed(&buffer, buffer.len() < 1024);
        let enc = detector.guess(None, chardetng::Utf8Detection::Allow);
        let charset = format!("; charset={}", enc.name());
        match mime {
            Some(m) => format!("{m}{charset}"),
            None => format!("text/plain{charset}"),
        }
    } else {
        match mime {
            Some(m) => m.to_string(),
            None => "application/octet-stream".into(),
        }
    };
    Ok(content_type)
}

pub(super) fn parse_upload_offset(
    headers: &HeaderMap<HeaderValue>,
    size: u64,
) -> Result<Option<u64>> {
    let value = match headers.get("x-update-range") {
        Some(v) => v,
        None => return Ok(None),
    };
    let err = || anyhow!("Invalid X-Update-Range Header");
    let value = value.to_str().map_err(|_| err())?;
    if value == "append" {
        return Ok(Some(size));
    }
    // use the first range
    let ranges = parse_range(value, size).ok_or_else(err)?;
    let (start, _) = ranges.first().ok_or_else(err)?;
    Ok(Some(*start))
}

pub(super) async fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];

    loop {
        let bytes_read = file.read(&mut buffer).await?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }

    let result = hasher.finalize();
    Ok(hex::encode(result))
}

pub(super) fn has_query_flag(query_params: &HashMap<String, String>, name: &str) -> bool {
    query_params
        .get(name)
        .map(|v| v.is_empty())
        .unwrap_or_default()
}

#[derive(Debug, Default, Serialize)]
pub(super) struct CleanupResult {
    pub(super) deleted: usize,
    pub(super) skipped: usize,
    pub(super) failed: usize,
}

const CLEANUP_KINDS: [&str; 3] = ["macos", "windows", "linux"];

pub(super) fn parse_cleanup_kinds(value: &str) -> Option<Vec<String>> {
    let mut kinds = vec![];
    for kind in value.split(',').map(str::trim).filter(|v| !v.is_empty()) {
        if !CLEANUP_KINDS.contains(&kind) {
            return None;
        }
        if !kinds.iter().any(|v| v == kind) {
            kinds.push(kind.to_string());
        }
    }
    (!kinds.is_empty()).then_some(kinds)
}

pub(super) fn cleanup_name_matches(kinds: &[String], name: &str) -> bool {
    let lower = name.to_lowercase();
    kinds.iter().any(|kind| match kind.as_str() {
        "macos" => cleanup_matches_macos(&lower),
        "windows" => cleanup_matches_windows(&lower),
        "linux" => cleanup_matches_linux(&lower),
        _ => false,
    })
}

pub(super) fn cleanup_matches_macos(name: &str) -> bool {
    name.starts_with("._")
        || matches!(
            name,
            ".ds_store"
                | "__macosx"
                | ".spotlight-v100"
                | ".fseventsd"
                | ".trashes"
                | ".temporaryitems"
                | ".appledouble"
                | ".appledb"
                | ".appledesktop"
        )
}

pub(super) fn cleanup_matches_windows(name: &str) -> bool {
    name.starts_with("~$")
        || name.ends_with(".tmp")
        || name.ends_with(".temp")
        || matches!(
            name,
            "thumbs.db"
                | "ehthumbs.db"
                | "desktop.ini"
                | "$recycle.bin"
                | "system volume information"
        )
}

pub(super) fn cleanup_matches_linux(name: &str) -> bool {
    name.ends_with('~')
        || name.ends_with(".tmp")
        || name.ends_with(".swp")
        || name.ends_with(".swo")
        || name.ends_with(".swn")
        || name.starts_with(".#")
        || name.starts_with(".trash-")
        || name.starts_with(".nfs")
        || name.starts_with(".fuse_hidden")
        || name == ".directory"
        || (name.starts_with('#') && name.ends_with('#') && name.len() > 2)
        || (name.starts_with(".~lock.") && name.ends_with('#'))
}

pub(super) async fn collect_dir_entries<F>(
    access_paths: AccessPaths,
    running: Arc<AtomicBool>,
    path: PathBuf,
    hidden: Arc<Vec<String>>,
    follow_symlinks: bool,
    serve_path: PathBuf,
    auth: AccessControl,
    user: Option<String>,
    max_entries: Option<usize>,
    include_entry: F,
) -> Vec<PathBuf>
where
    F: Fn(&DirEntry) -> bool,
{
    let mut paths: Vec<PathBuf> = vec![];
    for dir in access_paths.entry_paths(&path) {
        let mut it = WalkDir::new(&dir).follow_links(true).into_iter();
        it.next();
        while let Some(entry) = it.next() {
            if !running.load(atomic::Ordering::SeqCst) {
                // Shutdown: stop walking every remaining subtree, not just this
                // one.
                return paths;
            }
            let entry = match entry {
                Ok(v) => v,
                Err(_) => continue,
            };
            let entry_path = entry.path();
            let base_name = get_file_name(entry_path);
            let is_dir = entry.file_type().is_dir();
            if is_hidden(&hidden, base_name, is_dir) {
                if is_dir {
                    it.skip_current_dir();
                }
                continue;
            }

            if !follow_symlinks
                && !fs::canonicalize(entry_path)
                    .await
                    .ok()
                    .map(|v| v.starts_with(&serve_path))
                    .unwrap_or_default()
            {
                // We walked outside the server's root. This could only have
                // happened if we followed a symlink, and hence we only allow it
                // if allow_symlink is enabled, otherwise we skip this entry.
                if is_dir {
                    it.skip_current_dir();
                }
                continue;
            }

            // Check every entry, not only links: a junction or another
            // filesystem alias may not report as a symlink, and a link below a
            // symlinked directory changes the target of paths that are not
            // links themselves. Without this, an archive or search could read
            // through the alias and bypass path rules.
            if auth.has_rules() {
                let rel_path = entry_path
                    .strip_prefix(&serve_path)
                    .ok()
                    .map(normalize_path)
                    .unwrap_or_default();
                if !auth
                    .can_access(user.as_deref(), &rel_path, &Method::GET, &serve_path)
                    .await
                {
                    if is_dir {
                        it.skip_current_dir();
                    }
                    continue;
                }
            }

            if !include_entry(&entry) {
                continue;
            }
            paths.push(entry_path.to_path_buf());
            if max_entries.is_some_and(|max| paths.len() >= max) {
                return paths;
            }
        }
    }
    paths
}
