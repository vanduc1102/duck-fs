use super::helpers::*;
use super::*;

/// Inline collection copies at most this large; bigger ones become tasks.
const COPY_INLINE_MAX_ENTRIES: u64 = 1000;
const COPY_INLINE_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// Size of a collection copy, gathered while authorizing its entries.
#[derive(Default)]
struct CopyTreeStats {
    entries: u64,
    bytes: u64,
}

impl CopyTreeStats {
    fn is_large(&self) -> bool {
        self.entries > COPY_INLINE_MAX_ENTRIES || self.bytes > COPY_INLINE_MAX_BYTES
    }
}

/// Remove a file, symlink or directory tree at `path`.
async fn remove_entry(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path).await {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path).await?,
        Ok(_) => fs::remove_file(path).await?,
        Err(_) => {}
    }
    Ok(())
}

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
        let args = self.args();
        let mut paths = match self.to_pathitem(path, &args.serve_path).await? {
            Some(v) => vec![v],
            None => vec![],
        };
        if depth == 1 {
            match self
                .list_dir(path, &args.serve_path, &access_paths, user.as_deref())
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
            .map(|v| v.to_dav_xml(args.uri_prefix.as_str()))
            .fold(String::new(), |mut acc, v| {
                acc.push_str(&v);
                acc
            });
        res_multistatus(res, &output);
        Ok(())
    }

    pub(super) async fn handle_propfind_file(&self, path: &Path, res: &mut Response) -> Result<()> {
        let args = self.args();
        if let Some(pathitem) = self.to_pathitem(path, &args.serve_path).await? {
            res_multistatus(res, &pathitem.to_dav_xml(args.uri_prefix.as_str()));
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
        user: Option<&str>,
        req: &Request,
        res: &mut Response,
    ) -> Result<()> {
        let dest = match self.extract_dest(req, res).await {
            Some(dest) => dest,
            None => {
                return Ok(());
            }
        };

        if self.guard_root_contained(&dest).await {
            DuckFsErrorCode::InvalidDestination.respond(res);
            return Ok(());
        }

        // Copying an entry onto itself or one of its ancestors would delete
        // the source (or write into it) before it has been read.
        if dest == path || dest.starts_with(path) || path.starts_with(&dest) {
            DuckFsErrorCode::InvalidDestination.respond(res);
            return Ok(());
        }

        let meta = fs::symlink_metadata(path).await?;
        let dest_meta = fs::symlink_metadata(&dest).await.ok();

        let overwrite = req
            .headers()
            .get("overwrite")
            .map(|v| v.as_bytes() != b"F")
            .unwrap_or(true);
        if dest_meta.is_some() {
            if !overwrite {
                DuckFsErrorCode::DestinationExists.respond(res);
                return Ok(());
            }
            if !self.args().allow_delete {
                DuckFsErrorCode::DeleteDisabled.respond(res);
                return Ok(());
            }
            if !self.authorize_copy_destination(&dest, user, res).await {
                return Ok(());
            }
        }

        if meta.is_dir() {
            self.handle_copy_dir(path, user, req, &dest, dest_meta.is_some(), res)
                .await
        } else {
            // RFC 4918 9.8.3: an existing destination is replaced before the copy.
            if dest_meta.is_some() {
                remove_entry(&dest).await?;
            }
            ensure_path_parent(&dest).await?;
            fs::copy(path, &dest).await?;
            status_no_content(res);
            Ok(())
        }
    }

    /// Copy a collection, honoring the WebDAV `Depth` header.
    ///
    /// `Depth: 0` copies the collection itself, `Depth: infinity` (the
    /// default) copies its members too. Small trees are copied inline through
    /// the task copy engine; large ones are handed to the background task
    /// manager and answered with `202 Accepted` and the task snapshot.
    async fn handle_copy_dir(
        &self,
        path: &Path,
        user: Option<&str>,
        req: &Request,
        dest: &Path,
        dest_exists: bool,
        res: &mut Response,
    ) -> Result<()> {
        let depth_zero = match req.headers().get("depth") {
            None => false,
            Some(v) if v.as_bytes().eq_ignore_ascii_case(b"0") => true,
            Some(v) if v.as_bytes().eq_ignore_ascii_case(b"infinity") => false,
            Some(_) => {
                DuckFsErrorCode::InvalidDepth
                    .respond_with(res, "Invalid depth: only 0 and infinity are allowed.");
                return Ok(());
            }
        };

        if depth_zero {
            if dest_exists {
                remove_entry(dest).await?;
            }
            ensure_path_parent(dest).await?;
            fs::create_dir_all(dest).await?;
            status_no_content(res);
            return Ok(());
        }

        // A relative symlink resolves against its own parent, so copying a
        // tree containing links into a different parent can change what they
        // point at. This mirrors the MOVE guard; the per-entry authorization
        // below only sees the locations as they are now.
        if self.args().auth.has_rules()
            && path.parent() != dest.parent()
            && contains_symlink(path).await
        {
            DuckFsErrorCode::Forbidden.respond_with(
                res,
                "Forbidden: cannot copy symlinks when access rules are enabled",
            );
            return Ok(());
        }

        let stats = match self.authorize_copy_tree(path, dest, user).await {
            Ok(stats) => stats,
            Err(code) => {
                code.respond(res);
                return Ok(());
            }
        };

        // The destination has been authorized above. Copies onto a new
        // destination may run in the background; replacing an existing one
        // stays inline so a rejected task submission cannot lose it.
        if stats.is_large() && !dest_exists {
            let source_rel = self.relative_parts(path).join("/");
            let dest_rel = self.relative_parts(dest).join("/");
            let spec = TaskSpec {
                action: TaskAction::Copy,
                source: format!("/{source_rel}"),
                destination: format!("/{dest_rel}"),
                source_abs: path.to_path_buf(),
                destination_abs: dest.to_path_buf(),
                owner: user.map(str::to_string),
                conflict: ConflictPolicy::Overwrite,
                auth: self.args().auth.clone(),
                serve_root: self.args().serve_path.clone(),
            };
            match self.tasks.create(spec) {
                Some(task) => respond_json(res, StatusCode::ACCEPTED, &task.snapshot(), false)?,
                None => DuckFsErrorCode::TooManyTasks.respond(res),
            }
            return Ok(());
        }

        if dest_exists {
            remove_entry(dest).await?;
        }

        let source_rel = self.relative_parts(path).join("/");
        let dest_rel = self.relative_parts(dest).join("/");
        let spec = TaskSpec {
            action: TaskAction::Copy,
            source: format!("/{source_rel}"),
            destination: format!("/{dest_rel}"),
            source_abs: path.to_path_buf(),
            destination_abs: dest.to_path_buf(),
            owner: user.map(str::to_string),
            conflict: ConflictPolicy::Overwrite,
            auth: self.args().auth.clone(),
            serve_root: self.args().serve_path.clone(),
        };

        if let Err(err) = self.tasks.run_inline(spec).await {
            DuckFsErrorCode::InternalError.respond_with(res, &err.to_string());
            return Ok(());
        }
        status_no_content(res);
        Ok(())
    }

    /// Authorize replacing an existing destination: the entry itself must be
    /// deletable and no descendant may keep a stricter rule, since the whole
    /// subtree is removed.
    async fn authorize_copy_destination(
        &self,
        dest: &Path,
        user: Option<&str>,
        res: &mut Response,
    ) -> bool {
        let dest_rel = self.relative_parts(dest).join("/");
        let Some(access) = self
            .args()
            .auth
            .user_guard(user, &dest_rel, &Method::DELETE, &self.args().serve_path)
            .await
        else {
            DuckFsErrorCode::Forbidden.respond(res);
            return false;
        };
        let is_dir = fs::symlink_metadata(dest)
            .await
            .map(|meta| meta.is_dir())
            .unwrap_or_default();
        if is_dir && Self::has_restricted_descendant(&access) {
            DuckFsErrorCode::ReadonlyDescendant.respond(res);
            return false;
        }
        true
    }

    /// Walk the source tree that a collection copy will read and authorize
    /// every entry: reads on the source and writes on the matching
    /// destination path. Returns what the copy will transfer so the caller
    /// can decide between an inline and a background copy.
    async fn authorize_copy_tree(
        &self,
        source: &Path,
        dest: &Path,
        user: Option<&str>,
    ) -> std::result::Result<CopyTreeStats, DuckFsErrorCode> {
        let has_rules = self.args().auth.has_rules();
        let mut stats = CopyTreeStats::default();
        let mut stack = vec![source.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let mut entries = fs::read_dir(&dir)
                .await
                .map_err(|_| DuckFsErrorCode::InternalError)?;
            loop {
                let entry = match entries.next_entry().await {
                    Ok(Some(entry)) => entry,
                    Ok(None) => break,
                    Err(_) => return Err(DuckFsErrorCode::InternalError),
                };
                let path = entry.path();
                let meta = fs::symlink_metadata(&path)
                    .await
                    .map_err(|_| DuckFsErrorCode::InternalError)?;
                stats.entries += 1;
                if meta.is_file() {
                    stats.bytes = stats.bytes.saturating_add(meta.len());
                }
                if has_rules {
                    let rel = self.relative_parts(&path).join("/");
                    if !self
                        .args()
                        .auth
                        .can_access(user, &rel, &Method::GET, &self.args().serve_path)
                        .await
                    {
                        return Err(DuckFsErrorCode::Forbidden);
                    }
                    let dest_path = dest.join(path.strip_prefix(source).unwrap_or(&path));
                    let dest_rel = self.relative_parts(&dest_path).join("/");
                    if !self
                        .args()
                        .auth
                        .can_access(user, &dest_rel, &Method::PUT, &self.args().serve_path)
                        .await
                    {
                        return Err(DuckFsErrorCode::Forbidden);
                    }
                }
                if meta.is_dir() {
                    stack.push(path);
                }
            }
        }
        Ok(stats)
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
        if self.args().auth.has_rules()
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
                return respond_lock(res, &lock, &self.args().uri_prefix, false, StatusCode::OK);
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
            if !self.args().allow_upload {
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
        respond_lock(res, &lock, &self.args().uri_prefix, true, status)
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

        if crate::trash::is_internal_path(&dest_path) {
            // Reserved server state is never a valid copy/move destination.
            DuckFsErrorCode::InvalidDestination.respond(res);
            return None;
        }

        let authorization = headers.get(AUTHORIZATION);
        let request_target = req.uri().to_string();
        let args = self.args();
        let guard = args
            .auth
            .guard(
                &dest_path,
                req.method(),
                &request_target,
                authorization,
                None,
                false,
                &args.serve_path,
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
