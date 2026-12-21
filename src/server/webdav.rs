use super::helpers::*;
use super::*;

impl Server {
    pub(super) async fn handle_propfind_dir(
        &self,
        path: &Path,
        headers: &HeaderMap<HeaderValue>,
        user: Option<String>,
        access_paths: AccessPaths,
        res: &mut Response,
    ) -> Result<()> {
        let depth: u32 = match headers.get("depth") {
            // RFC 4918 9.1: refusing infinite depth with DAV:propfind-finite-depth
            // lets clients fall back to walking the tree with Depth: 1.
            Some(v) if v.as_bytes().eq_ignore_ascii_case(b"infinity") => {
                *res.status_mut() = StatusCode::FORBIDDEN;
                res.headers_mut().insert(
                    "content-type",
                    HeaderValue::from_static("application/xml; charset=utf-8"),
                );
                *res.body_mut() = body_full(
                    r#"<?xml version="1.0" encoding="utf-8" ?>
<D:error xmlns:D="DAV:"><D:propfind-finite-depth/></D:error>"#,
                );
                return Ok(());
            }
            Some(v) => match v.to_str().ok().and_then(|v| v.parse().ok()) {
                Some(0) => 0,
                Some(1) => 1,
                _ => {
                    DuckFsErrorCode::InvalidDepth.respond(res);
                    return Ok(());
                }
            },
            None => 1,
        };
        let mut paths = match self.to_pathitem(path, &self.args.serve_path).await? {
            Some(v) => vec![v],
            None => vec![],
        };
        if depth == 1 {
            match self
                .list_dir(path, &self.args.serve_path, &access_paths, user.as_deref())
                .await
            {
                Ok(child) => paths.extend(child),
                Err(_) => {
                    DuckFsErrorCode::InternalError.respond(res);
                    return Ok(());
                }
            }
        }
        let output = paths
            .iter()
            .map(|v| v.to_dav_xml(self.args.uri_prefix.as_str()))
            .fold(String::new(), |mut acc, v| {
                acc.push_str(&v);
                acc
            });
        res_multistatus(res, &output);
        Ok(())
    }

    pub(super) async fn handle_propfind_file(&self, path: &Path, res: &mut Response) -> Result<()> {
        if let Some(pathitem) = self.to_pathitem(path, &self.args.serve_path).await? {
            res_multistatus(res, &pathitem.to_dav_xml(self.args.uri_prefix.as_str()));
        } else {
            status_not_found(res);
        }
        Ok(())
    }

    pub(super) async fn handle_mkcol(&self, path: &Path, res: &mut Response) -> Result<()> {
        fs::create_dir_all(path).await?;
        *res.status_mut() = StatusCode::CREATED;
        Ok(())
    }

    pub(super) async fn handle_copy(
        &self,
        path: &Path,
        req: &Request,
        res: &mut Response,
    ) -> Result<()> {
        let dest = match self.extract_dest(req, res).await {
            Some(dest) => dest,
            None => {
                return Ok(());
            }
        };

        let meta = fs::symlink_metadata(path).await?;
        if meta.is_dir() {
            DuckFsErrorCode::IsADirectory.respond(res);
            return Ok(());
        }

        if self.guard_root_contained(&dest).await {
            DuckFsErrorCode::InvalidDestination.respond(res);
            return Ok(());
        }

        let overwrite = req
            .headers()
            .get("overwrite")
            .map(|v| v.as_bytes() != b"F")
            .unwrap_or(true);
        if fs::symlink_metadata(&dest).await.is_ok() {
            if !overwrite {
                DuckFsErrorCode::DestinationExists.respond(res);
                return Ok(());
            }
            if !self.args.allow_delete {
                DuckFsErrorCode::DeleteDisabled.respond(res);
                return Ok(());
            }
        }

        ensure_path_parent(&dest).await?;

        fs::copy(path, &dest).await?;

        status_no_content(res);
        Ok(())
    }

    pub(super) async fn handle_move(
        &self,
        path: &Path,
        req: &Request,
        res: &mut Response,
    ) -> Result<()> {
        let dest = match self.extract_dest(req, res).await {
            Some(dest) => dest,
            None => {
                return Ok(());
            }
        };

        // A relative symlink resolves against its own parent directory, so moving
        // it to a different parent changes what it points at without changing the
        // request path. The target check below would catch the new target, but
        // refusing the move as well closes the race between that check and the
        // following filesystem operation. Renaming within the same parent
        // preserves every relative target, so only the target permission check
        // applies to it.
        if self.args.auth.has_rules()
            && path.parent() != dest.parent()
            && contains_symlink(path).await
        {
            DuckFsErrorCode::Forbidden.respond_with(
                res,
                "Forbidden: cannot move symlinks when access rules are enabled",
            );
            return Ok(());
        }

        if self.guard_root_contained(&dest).await {
            DuckFsErrorCode::InvalidDestination.respond(res);
            return Ok(());
        }

        let overwrite = req
            .headers()
            .get("overwrite")
            .map(|v| v.as_bytes() != b"F")
            .unwrap_or(true);
        if fs::symlink_metadata(&dest).await.is_ok() && !overwrite {
            DuckFsErrorCode::DestinationExists.respond(res);
            return Ok(());
        }

        ensure_path_parent(&dest).await?;

        fs::rename(path, &dest).await?;

        status_no_content(res);
        Ok(())
    }

    /// Handle `LOCK`: refresh the lock at `rel_path` when its token is
    /// submitted, otherwise create one. Locking a missing path creates an
    /// empty lock-null resource (RFC 4918 section 7.3).
    pub(super) async fn handle_lock(
        &self,
        rel_path: &str,
        path: &Path,
        req: Request,
        res: &mut Response,
    ) -> Result<()> {
        let headers = req.headers();
        let if_header = headers
            .get("if")
            .and_then(|v| v.to_str().ok())
            .and_then(IfHeader::parse);
        let timeout = parse_lock_timeout(headers);
        let requested_depth = match headers.get("depth").and_then(|v| v.to_str().ok()) {
            None => LockDepth::Infinity,
            Some(v) if v.eq_ignore_ascii_case("infinity") => LockDepth::Infinity,
            Some("0") => LockDepth::Zero,
            Some(_) => {
                DuckFsErrorCode::InvalidDepth
                    .respond_with(res, "Invalid Depth: LOCK accepts 0 or infinity.");
                return Ok(());
            }
        };
        let body = req.into_body().collect().await?.to_bytes();

        let meta = fs::metadata(path).await.ok();
        let exists = meta.is_some();
        let is_dir = meta.map(|meta| meta.is_dir()).unwrap_or_default();
        // Depth only matters for collections; a lock on a file is always
        // depth 0.
        let depth = if is_dir {
            requested_depth
        } else {
            LockDepth::Zero
        };

        if let Some(existing) = self.locks.get(rel_path) {
            let submitted = if_header
                .as_ref()
                .map(IfHeader::positive_tokens)
                .unwrap_or_default();
            if submitted.iter().any(|token| token.token == existing.token) {
                let lock = self
                    .locks
                    .refresh(rel_path, &existing.token, timeout)
                    .unwrap_or(existing);
                return respond_lock(res, &lock, &self.args.uri_prefix, false, StatusCode::OK);
            }
            respond_locked(res, &existing.root);
            return Ok(());
        }

        // Exclusive locks cannot be taken on a resource (or below a
        // collection) that is already locked.
        if let Some(conflict) = self
            .locks
            .conflicts(rel_path, None, depth == LockDepth::Infinity)
            .into_iter()
            .next()
        {
            respond_locked(res, &conflict.root);
            return Ok(());
        }

        if body.is_empty() {
            *res.status_mut() = StatusCode::BAD_REQUEST;
            return Ok(());
        }

        if !exists {
            if !self.args.allow_upload {
                DuckFsErrorCode::UploadDisabled.respond(res);
                return Ok(());
            }
            let parent_is_dir = match path.parent() {
                Some(parent) => fs::metadata(parent)
                    .await
                    .map(|meta| meta.is_dir())
                    .unwrap_or_default(),
                None => false,
            };
            if !parent_is_dir {
                *res.status_mut() = StatusCode::CONFLICT;
                return Ok(());
            }
            fs::write(path, "").await?;
        }

        let owner = extract_lock_owner(&body);
        let lock = WebdavLock::new(
            rel_path.to_string(),
            owner,
            depth,
            timeout.unwrap_or(DEFAULT_LOCK_TIMEOUT),
        );
        self.locks.insert(lock.clone());
        let status = if exists {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        };
        respond_lock(res, &lock, &self.args.uri_prefix, true, status)
    }

    /// Handle `UNLOCK`: remove the lock at `rel_path` only when the submitted
    /// `Lock-Token` matches it.
    pub(super) fn handle_unlock(
        &self,
        rel_path: &str,
        headers: &HeaderMap<HeaderValue>,
        res: &mut Response,
    ) {
        let token = headers
            .get("lock-token")
            .and_then(|v| v.to_str().ok())
            .map(|v| v.trim().trim_start_matches('<').trim_end_matches('>'))
            .unwrap_or_default();
        if token.is_empty() {
            *res.status_mut() = StatusCode::BAD_REQUEST;
            return;
        }
        if self.locks.remove(rel_path, token) {
            status_no_content(res);
        } else {
            *res.status_mut() = StatusCode::CONFLICT;
        }
    }

    pub(super) async fn handle_proppatch(&self, req_path: &str, res: &mut Response) -> Result<()> {
        let output = format!(
            r#"<D:response>
<D:href>{req_path}</D:href>
<D:propstat>
<D:prop>
</D:prop>
<D:status>HTTP/1.1 403 Forbidden</D:status>
</D:propstat>
</D:response>"#
        );
        res_multistatus(res, &output);
        Ok(())
    }

    pub(super) async fn extract_dest(&self, req: &Request, res: &mut Response) -> Option<PathBuf> {
        let headers = req.headers();
        let dest_path = match self
            .extract_destination_header(headers)
            .and_then(|dest| self.resolve_path(&dest))
        {
            Some(dest) => dest,
            None => {
                DuckFsErrorCode::InvalidDestination.respond(res);
                return None;
            }
        };

        let authorization = headers.get(AUTHORIZATION);
        let request_target = req.uri().to_string();
        let guard = self
            .args
            .auth
            .guard(
                &dest_path,
                req.method(),
                &request_target,
                authorization,
                None,
                false,
                &self.args.serve_path,
            )
            .await;

        match guard {
            (_, Some(_), _, _) => {}
            _ => {
                DuckFsErrorCode::Forbidden.respond(res);
                return None;
            }
        };

        let if_header = headers
            .get("if")
            .and_then(|v| v.to_str().ok())
            .and_then(IfHeader::parse);
        if let Some(conflict) = self
            .locks
            .conflicts(&dest_path, if_header.as_ref(), false)
            .into_iter()
            .next()
        {
            respond_locked(res, &conflict.root);
            return None;
        }

        let dest = match self.join_path(&dest_path) {
            Some(dest) => dest,
            None => {
                DuckFsErrorCode::InvalidDestination.respond(res);
                return None;
            }
        };

        Some(dest)
    }

    pub(super) fn extract_destination_header(
        &self,
        headers: &HeaderMap<HeaderValue>,
    ) -> Option<String> {
        let dest = headers.get("Destination")?.to_str().ok()?;
        let uri: Uri = dest.parse().ok()?;
        Some(uri.path().to_string())
    }
}

/// Write the `lockdiscovery` body for `lock`. A new lock also carries its
/// token in the `Lock-Token` response header, as required by RFC 4918.
fn respond_lock(
    res: &mut Response,
    lock: &WebdavLock,
    uri_prefix: &str,
    new_lock: bool,
    status: StatusCode,
) -> Result<()> {
    if new_lock {
        res.headers_mut()
            .insert("lock-token", format!("<{}>", lock.token).parse()?);
    }
    res.headers_mut().insert(
        "content-type",
        HeaderValue::from_static("application/xml; charset=utf-8"),
    );
    let href = encode_uri(&format!("{}{}", uri_prefix, lock.root));
    let owner = lock
        .owner
        .as_deref()
        .map(|owner| format!("<D:owner>{owner}</D:owner>"))
        .unwrap_or_else(|| "<D:owner/>".to_string());
    let timeout = lock.remaining().as_secs().max(1);
    *res.status_mut() = status;
    *res.body_mut() = body_full(format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<D:prop xmlns:D="DAV:"><D:lockdiscovery><D:activelock>
<D:locktype><D:write/></D:locktype>
<D:lockscope><D:exclusive/></D:lockscope>
<D:depth>{}</D:depth>
{owner}
<D:timeout>Second-{timeout}</D:timeout>
<D:locktoken><D:href>{}</D:href></D:locktoken>
<D:lockroot><D:href>{href}</D:href></D:lockroot>
</D:activelock></D:lockdiscovery></D:prop>"#,
        lock.depth.as_str(),
        escape_str_pcdata(&lock.token),
    ));
    Ok(())
}

/// Extract the raw XML inside the `owner` element of a `lockinfo` body.
fn extract_lock_owner(body: &[u8]) -> Option<String> {
    let body = std::str::from_utf8(body).ok()?;
    let mut rest = body;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        if rest.starts_with("<!--") {
            let end = rest.find("-->")?;
            rest = &rest[end + 3..];
            continue;
        }
        let end = rest.find('>')?;
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        if tag.starts_with('/') || tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        let name = tag
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .trim_end_matches('/');
        let local_name = name.rsplit(':').next().unwrap_or(name);
        if local_name != "owner" {
            continue;
        }
        if tag.ends_with('/') {
            return Some(String::new());
        }
        let closing = format!("</{name}>");
        let close = rest.find(&closing)?;
        return Some(rest[..close].trim().to_string());
    }
    None
}
