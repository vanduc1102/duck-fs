use super::helpers::*;
use super::*;
use crate::trash::{self, RestoreOutcome, StoredEntry, TrashEntry, TRASH_PATH};

impl Server {
    pub(super) async fn handle_trash(
        &self,
        req: Request,
        relative_path: &str,
        authorization: Option<&HeaderValue>,
        request_target: &str,
        token: Option<&String>,
        res: &mut Response,
    ) -> Result<()> {
        let method = req.method().clone();
        let args = self.args();
        let user = match args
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
        if !args.trash {
            DuckFsErrorCode::TrashDisabled.respond(res);
            return Ok(());
        }
        let suffix = relative_path.strip_prefix(TRASH_PATH).unwrap_or("");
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
                    let entries = self.trash_entries(user.as_deref()).await;
                    respond_json(res, StatusCode::OK, &entries, head_only)?;
                }
                Method::DELETE => {
                    let deleted = trash::empty(&args.serve_path, user.as_deref()).await;
                    respond_json(
                        res,
                        StatusCode::OK,
                        &serde_json::json!({ "deleted": deleted }),
                        false,
                    )?;
                }
                _ => DuckFsErrorCode::MethodNotAllowed.respond(res),
            },
            (Some(id_part), None) => {
                let Some(id) = trash::parse_id(id_part) else {
                    DuckFsErrorCode::TrashNotFound.respond(res);
                    return Ok(());
                };
                match method {
                    Method::DELETE => {
                        self.purge_trash_entry(&id, user.as_deref(), res).await?;
                    }
                    _ => DuckFsErrorCode::MethodNotAllowed.respond(res),
                }
            }
            (Some(id_part), Some("restore")) => {
                if method != Method::POST {
                    DuckFsErrorCode::MethodNotAllowed.respond(res);
                    return Ok(());
                }
                let Some(id) = trash::parse_id(id_part) else {
                    DuckFsErrorCode::TrashNotFound.respond(res);
                    return Ok(());
                };
                self.restore_trash_entry(&id, user.as_deref(), res).await?;
            }
            _ => DuckFsErrorCode::InvalidPath.respond(res),
        }
        Ok(())
    }

    async fn trash_entries(&self, user: Option<&str>) -> Vec<TrashEntry> {
        let args = self.args();
        let mut entries = vec![];
        for entry in trash::list(&args.serve_path, user).await {
            let can_restore = self.can_restore(&entry, user).await;
            entries.push(entry.manifest.entry(entry.id, can_restore));
        }
        entries
    }

    /// Whether `user` may currently write the entry back to its original
    /// path. The restore handler repeats this check, this only drives the UI.
    async fn can_restore(&self, entry: &StoredEntry, user: Option<&str>) -> bool {
        let args = self.args();
        args.auth
            .user_guard(
                user,
                &entry.manifest.original_path,
                &Method::PUT,
                &args.serve_path,
            )
            .await
            .is_some()
    }

    async fn restore_trash_entry(
        &self,
        id: &str,
        user: Option<&str>,
        res: &mut Response,
    ) -> Result<()> {
        let _guard = self.trash_lock.lock().await;
        let args = self.args();
        let Some(entry) = trash::get(&args.serve_path, id, user).await else {
            DuckFsErrorCode::TrashNotFound.respond(res);
            return Ok(());
        };
        let Some(original_abs) = self.join_path(&entry.manifest.original_path) else {
            DuckFsErrorCode::InvalidPath.respond(res);
            return Ok(());
        };
        if self.guard_root_contained(&original_abs).await {
            DuckFsErrorCode::Forbidden.respond_with(
                res,
                "Forbidden: the original path is outside the served root",
            );
            return Ok(());
        }
        let Some(access) = args
            .auth
            .user_guard(
                user,
                &entry.manifest.original_path,
                &Method::PUT,
                &args.serve_path,
            )
            .await
        else {
            DuckFsErrorCode::Forbidden
                .respond_with(res, "Forbidden: no write access to the original path");
            return Ok(());
        };
        let payload_is_dir = fs::symlink_metadata(trash::payload_path(&args.serve_path, id))
            .await
            .map(|meta| meta.is_dir())
            .unwrap_or_default();
        if payload_is_dir && access.has_stricter_descendant(AccessPerm::ReadWrite) {
            DuckFsErrorCode::ReadonlyDescendant.respond(res);
            return Ok(());
        }
        match trash::restore(&args.serve_path, &entry).await? {
            RestoreOutcome::Restored => {
                respond_json(
                    res,
                    StatusCode::OK,
                    &entry.manifest.entry(id.to_string(), true),
                    false,
                )?;
            }
            RestoreOutcome::Occupied => DuckFsErrorCode::TrashOccupied.respond(res),
        }
        Ok(())
    }

    async fn purge_trash_entry(
        &self,
        id: &str,
        user: Option<&str>,
        res: &mut Response,
    ) -> Result<()> {
        let args = self.args();
        if trash::get(&args.serve_path, id, user).await.is_none() {
            DuckFsErrorCode::TrashNotFound.respond(res);
            return Ok(());
        }
        match trash::purge(&args.serve_path, id).await {
            Ok(()) => status_no_content(res),
            Err(err)
                if err
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|err| err.kind() == std::io::ErrorKind::NotFound) =>
            {
                DuckFsErrorCode::TrashNotFound.respond(res);
            }
            Err(err) => return Err(err),
        }
        Ok(())
    }
}
