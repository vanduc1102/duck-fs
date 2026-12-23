use super::helpers::*;
use super::*;
use tokio::sync::broadcast;

#[derive(Debug, Deserialize)]
struct TaskRequest {
    action: TaskAction,
    source: String,
    #[serde(default)]
    destination: String,
    #[serde(default)]
    conflict: ConflictPolicy,
}

impl Server {
    /// Background copy/move tasks owned by this server.
    pub fn tasks(&self) -> &Arc<TaskManager> {
        &self.tasks
    }

    pub(super) async fn handle_update(
        &self,
        req: Request,
        relative_path: &str,
        res: &mut Response,
    ) -> Result<()> {
        let method = req.method().clone();
        let head_only = method == Method::HEAD;
        if relative_path == VERSION_PATH {
            if method != Method::GET && !head_only {
                DuckFsErrorCode::MethodNotAllowed.respond(res);
                return Ok(());
            }
            let status = update::check_latest().await;
            respond_json(res, StatusCode::OK, &status, head_only)?;
            return Ok(());
        }

        if method != Method::POST {
            DuckFsErrorCode::MethodNotAllowed.respond(res);
            return Ok(());
        }

        let authorization = req.headers().get(AUTHORIZATION).cloned();
        let request_target = req.uri().to_string();
        let args = self.args();
        let user = match args
            .auth
            .identify(
                relative_path,
                &method,
                &request_target,
                authorization.as_ref(),
                None,
            )
            .await
        {
            Ok(user) => user,
            Err(stale) => {
                self.auth_reject(res, stale)?;
                return Ok(());
            }
        };
        let can_upgrade = args
            .auth
            .user_guard(user.as_deref(), "", &Method::POST, &args.serve_path)
            .await
            .is_some_and(|access| access.perm().readwrite());
        if !can_upgrade {
            DuckFsErrorCode::Forbidden.respond(res);
            return Ok(());
        }
        if self
            .upgrading
            .compare_exchange(
                false,
                true,
                atomic::Ordering::AcqRel,
                atomic::Ordering::Acquire,
            )
            .is_err()
        {
            respond_json(
                res,
                StatusCode::CONFLICT,
                &serde_json::json!({ "error": "An upgrade is already in progress." }),
                false,
            )?;
            return Ok(());
        }
        let result = update::upgrade_to_latest().await;
        self.upgrading.store(false, atomic::Ordering::Release);
        match result {
            Ok(result) => {
                respond_json(res, StatusCode::OK, &result, false)?;
            }
            Err(err) => {
                respond_json(
                    res,
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &serde_json::json!({ "error": err.to_string() }),
                    false,
                )?;
            }
        }
        Ok(())
    }

    pub(super) async fn handle_tasks(
        &self,
        req: Request,
        relative_path: &str,
        authorization: Option<&HeaderValue>,
        request_target: &str,
        token: Option<&String>,
        res: &mut Response,
    ) -> Result<()> {
        let method = req.method().clone();
        let user = match self
            .args()
            .auth
            .identify(relative_path, &method, request_target, authorization, token)
            .await
        {
            Ok(user) => user,
            Err(stale) => {
                self.auth_reject(res, stale)?;
                return Ok(());
            }
        };
        let suffix = relative_path.strip_prefix(TASKS_PATH).unwrap_or("");
        let mut parts = suffix.split('/').filter(|part| !part.is_empty());
        let first = parts.next();
        let second = parts.next();
        if parts.next().is_some() {
            DuckFsErrorCode::InvalidPath.respond(res);
            return Ok(());
        }
        let head_only = method == Method::HEAD;
        match (first, second) {
            (None, None) => match method {
                Method::GET | Method::HEAD => {
                    let tasks = self.tasks.visible_snapshots(user.as_deref());
                    respond_json(res, StatusCode::OK, &tasks, head_only)?;
                }
                Method::POST => {
                    let body = req.into_body().collect().await?.to_bytes();
                    if body.len() > 64 * 1024 {
                        DuckFsErrorCode::InvalidTask.respond(res);
                        return Ok(());
                    }
                    let input: TaskRequest = match serde_json::from_slice(&body) {
                        Ok(input) => input,
                        Err(_) => {
                            DuckFsErrorCode::InvalidTask.respond(res);
                            return Ok(());
                        }
                    };
                    self.create_task(input, user, res).await?;
                }
                _ => DuckFsErrorCode::MethodNotAllowed.respond(res),
            },
            (Some("events"), None) => {
                if method != Method::GET {
                    DuckFsErrorCode::MethodNotAllowed.respond(res);
                    return Ok(());
                }
                self.handle_task_events(user, res)?;
            }
            (Some(id_part), None) => {
                let id = match parse_task_id(id_part) {
                    Some(id) => id,
                    None => {
                        DuckFsErrorCode::InvalidTask.respond(res);
                        return Ok(());
                    }
                };
                match method {
                    Method::GET | Method::HEAD => {
                        match self
                            .tasks
                            .get(id)
                            .filter(|task| task.is_owned_by(user.as_deref()))
                        {
                            Some(task) => {
                                respond_json(res, StatusCode::OK, &task.snapshot(), head_only)?;
                            }
                            None => DuckFsErrorCode::TaskNotFound.respond(res),
                        }
                    }
                    Method::DELETE => {
                        self.cancel_task(id, user.as_deref(), res)?;
                    }
                    _ => DuckFsErrorCode::MethodNotAllowed.respond(res),
                }
            }
            (Some(id_part), Some("cancel")) => {
                if method != Method::POST && method != Method::DELETE {
                    DuckFsErrorCode::MethodNotAllowed.respond(res);
                    return Ok(());
                }
                let id = match parse_task_id(id_part) {
                    Some(id) => id,
                    None => {
                        DuckFsErrorCode::InvalidTask.respond(res);
                        return Ok(());
                    }
                };
                self.cancel_task(id, user.as_deref(), res)?;
            }
            _ => DuckFsErrorCode::InvalidPath.respond(res),
        }
        Ok(())
    }

    /// Stream task updates as server-sent events: a snapshot on connect,
    /// then one event per task change and a heartbeat comment when idle.
    fn handle_task_events(&self, user: Option<String>, res: &mut Response) -> Result<()> {
        const HEARTBEAT: std::time::Duration = std::time::Duration::from_secs(15);

        // Subscribe before the snapshot so no update falls between them.
        let mut events = self.tasks.subscribe();
        let manager = self.tasks.clone();

        res.headers_mut()
            .insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
        res.headers_mut()
            .typed_insert(CacheControl::new().with_no_cache());
        res.headers_mut()
            .insert("X-Accel-Buffering", HeaderValue::from_static("no"));
        *res.status_mut() = StatusCode::OK;

        let stream = async_stream::stream! {
            let snapshot = manager.visible_snapshots(user.as_deref());
            yield Ok::<Bytes, anyhow::Error>(sse_event("snapshot", &sse_json(&snapshot)));
            let mut heartbeat = tokio::time::interval_at(
                tokio::time::Instant::now() + HEARTBEAT,
                HEARTBEAT,
            );
            loop {
                tokio::select! {
                    received = events.recv() => match received {
                        Ok(event) => {
                            if event.owner.as_deref() != user.as_deref() {
                                continue;
                            }
                            yield Ok(sse_event("task", &sse_json(&event.task)));
                        }
                        // The subscriber missed updates: resend the full state.
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            let snapshot = manager.visible_snapshots(user.as_deref());
                            yield Ok(sse_event("snapshot", &sse_json(&snapshot)));
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    },
                    _ = heartbeat.tick() => {
                        yield Ok(Bytes::from_static(b": heartbeat\n\n"));
                    }
                }
            }
        };
        *res.body_mut() = StreamBody::new(stream.map_ok(Frame::data)).boxed();
        Ok(())
    }

    async fn create_task(
        &self,
        input: TaskRequest,
        user: Option<String>,
        res: &mut Response,
    ) -> Result<()> {
        let args = self.args();
        if input.action != TaskAction::Info && !args.allow_upload {
            DuckFsErrorCode::UploadDisabled.respond(res);
            return Ok(());
        }
        if input.action == TaskAction::Move && !args.allow_delete {
            DuckFsErrorCode::DeleteDisabled.respond(res);
            return Ok(());
        }
        let source_rel = match self.resolve_task_path(&input.source) {
            Some(path) => path,
            None => {
                DuckFsErrorCode::InvalidPath.respond(res);
                return Ok(());
            }
        };
        let dest_rel = if input.action == TaskAction::Info {
            // Info tasks have no destination; report the source as both.
            source_rel.clone()
        } else {
            match self.resolve_task_path(&input.destination) {
                Some(path) => path,
                None => {
                    DuckFsErrorCode::InvalidDestination.respond(res);
                    return Ok(());
                }
            }
        };
        if crate::trash::is_internal_path(&source_rel) {
            DuckFsErrorCode::InvalidPath.respond(res);
            return Ok(());
        }
        if crate::trash::is_internal_path(&dest_rel) {
            DuckFsErrorCode::InvalidDestination.respond(res);
            return Ok(());
        }
        let (Some(source_abs), Some(dest_abs)) =
            (self.join_path(&source_rel), self.join_path(&dest_rel))
        else {
            DuckFsErrorCode::InvalidDestination.respond(res);
            return Ok(());
        };
        if input.action != TaskAction::Info
            && (source_abs.starts_with(&dest_abs) || dest_abs.starts_with(&source_abs))
        {
            DuckFsErrorCode::InvalidTask.respond_with(
                res,
                "Invalid Task Request: source and destination must not overlap",
            );
            return Ok(());
        }
        let meta = match fs::symlink_metadata(&source_abs).await {
            Ok(meta) => meta,
            Err(_) => {
                status_not_found(res);
                return Ok(());
            }
        };
        if self.guard_root_contained(&source_abs).await {
            DuckFsErrorCode::InvalidPath.respond(res);
            return Ok(());
        }
        if self.guard_root_contained(&dest_abs).await {
            DuckFsErrorCode::InvalidDestination.respond(res);
            return Ok(());
        }
        let source_method = match input.action {
            TaskAction::Move => Method::DELETE,
            TaskAction::Info => Method::GET,
            TaskAction::Copy => Method::PUT,
        };
        let Some(source_access) = args
            .auth
            .user_guard(
                user.as_deref(),
                &source_rel,
                &source_method,
                &args.serve_path,
            )
            .await
        else {
            DuckFsErrorCode::Forbidden.respond(res);
            return Ok(());
        };
        if input.action == TaskAction::Move
            && meta.is_dir()
            && source_access.has_stricter_descendant(AccessPerm::ReadWrite)
        {
            DuckFsErrorCode::ReadonlyDescendant.respond(res);
            return Ok(());
        }
        if input.action != TaskAction::Info {
            let Some(dest_access) = args
                .auth
                .user_guard(user.as_deref(), &dest_rel, &Method::PUT, &args.serve_path)
                .await
            else {
                DuckFsErrorCode::Forbidden.respond(res);
                return Ok(());
            };
            if let Ok(dest_meta) = fs::symlink_metadata(&dest_abs).await {
                if input.action == TaskAction::Copy
                    && input.conflict != ConflictPolicy::Skip
                    && !args.allow_delete
                {
                    DuckFsErrorCode::DeleteDisabled.respond(res);
                    return Ok(());
                }
                if dest_meta.is_dir() && dest_access.has_stricter_descendant(AccessPerm::ReadWrite)
                {
                    DuckFsErrorCode::ReadonlyDescendant.respond(res);
                    return Ok(());
                }
            }
        }
        if input.action == TaskAction::Move
            && args.auth.has_rules()
            && source_abs.parent() != dest_abs.parent()
            && contains_symlink(&source_abs).await
        {
            DuckFsErrorCode::Forbidden.respond_with(
                res,
                "Forbidden: cannot move symlinks when access rules are enabled",
            );
            return Ok(());
        }
        let spec = TaskSpec {
            action: input.action,
            source: format!("/{source_rel}"),
            destination: format!("/{dest_rel}"),
            source_abs,
            destination_abs: dest_abs,
            owner: user,
            conflict: input.conflict,
            auth: args.auth.clone(),
            serve_root: args.serve_path.clone(),
        };
        let Some(task) = self.tasks.create(spec) else {
            DuckFsErrorCode::TooManyTasks.respond(res);
            return Ok(());
        };
        respond_json(res, StatusCode::CREATED, &task.snapshot(), false)
    }

    pub(super) fn cancel_task(
        &self,
        id: u64,
        user: Option<&str>,
        res: &mut Response,
    ) -> Result<()> {
        let Some(task) = self.tasks.get(id).filter(|task| task.is_owned_by(user)) else {
            DuckFsErrorCode::TaskNotFound.respond(res);
            return Ok(());
        };
        task.cancel();
        respond_json(res, StatusCode::ACCEPTED, &task.snapshot(), false)
    }

    pub(super) fn resolve_task_path(&self, raw: &str) -> Option<String> {
        let path = raw.trim_matches('/');
        if path.is_empty() {
            return None;
        }
        let mut parts = vec![];
        for comp in Path::new(path).components() {
            if let Component::Normal(v) = comp {
                let v = v.to_string_lossy();
                if cfg!(windows) {
                    let chars: Vec<char> = v.chars().collect();
                    if chars.len() == 2 && chars[1] == ':' && chars[0].is_ascii_alphabetic() {
                        return None;
                    }
                }
                parts.push(v.into_owned());
            } else {
                return None;
            }
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("/"))
        }
    }

    pub(super) async fn handle_cleanup(
        &self,
        path: &Path,
        kinds: &[String],
        user: Option<&str>,
    ) -> Result<CleanupResult> {
        let args = self.args();
        let mut candidates: Vec<(PathBuf, bool)> = vec![];
        let internal_dir = args.serve_path.join(crate::trash::INTERNAL_DIR_NAME);
        let mut walker = WalkDir::new(path)
            .min_depth(1)
            .follow_links(false)
            .into_iter();
        while let Some(entry) = walker.next() {
            let Ok(entry) = entry else {
                continue;
            };
            if entry.path() == internal_dir {
                // Reserved server state (the trash) is never cleaned up.
                walker.skip_current_dir();
                continue;
            }
            let name = get_file_name(entry.path());
            if !cleanup_name_matches(kinds, name) {
                continue;
            }
            let is_dir = entry.file_type().is_dir();
            candidates.push((entry.path().to_path_buf(), is_dir));
            if is_dir {
                walker.skip_current_dir();
            }
        }

        let mut result = CleanupResult::default();
        for (candidate, is_dir) in candidates {
            let rel_path = self.relative_parts(&candidate).join("/");
            let Some(entry_guard) = args
                .auth
                .user_guard(user, &rel_path, &Method::DELETE, &args.serve_path)
                .await
            else {
                result.skipped += 1;
                continue;
            };
            if is_dir && entry_guard.has_stricter_descendant(AccessPerm::ReadWrite) {
                result.skipped += 1;
                continue;
            }
            let outcome = if is_dir {
                fs::remove_dir_all(&candidate).await
            } else {
                fs::remove_file(&candidate).await
            };
            match outcome {
                Ok(()) => result.deleted += 1,
                Err(_) => result.failed += 1,
            }
        }
        Ok(result)
    }
}

/// Serialize an SSE payload; the task API only emits JSON-safe values.
fn sse_json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_string())
}

/// Format one named SSE event. `data` must not contain newlines.
fn sse_event(event: &str, data: &str) -> Bytes {
    Bytes::from(format!("event: {event}\ndata: {data}\n\n"))
}
