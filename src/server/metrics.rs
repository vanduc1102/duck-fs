use super::*;
use crate::tasks::TaskStatus;

impl Server {
    /// Serve the Prometheus metrics endpoint.
    ///
    /// Like the task API this endpoint is path-independent, so it establishes
    /// the request identity first and then checks read permission itself.
    pub(super) async fn handle_metrics(
        &self,
        req: Request,
        relative_path: &str,
        authorization: Option<&HeaderValue>,
        request_target: &str,
        token: Option<&String>,
        res: &mut Response,
    ) -> Result<()> {
        let method = req.method().clone();
        let head_only = method == Method::HEAD;
        if method != Method::GET && !head_only {
            DuckFsErrorCode::MethodNotAllowed.respond(res);
            return Ok(());
        }

        let user = match self
            .args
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
        let can_read = self
            .args
            .auth
            .user_guard(
                user.as_deref(),
                relative_path,
                &Method::GET,
                &self.args.serve_path,
            )
            .await
            .is_some_and(|access| !access.perm().indexonly());
        if !can_read {
            DuckFsErrorCode::Forbidden.respond(res);
            return Ok(());
        }

        let tasks: Vec<(TaskStatus, TaskAction)> = self
            .tasks
            .list()
            .into_iter()
            .map(|task| {
                let snapshot = task.snapshot();
                (snapshot.status, snapshot.action)
            })
            .collect();
        let output = self.metrics.render(&tasks);

        res.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
        );
        res.headers_mut()
            .typed_insert(ContentLength(output.len() as u64));
        res.headers_mut()
            .typed_insert(CacheControl::new().with_no_cache());
        if !head_only {
            *res.body_mut() = body_full(output);
        }
        Ok(())
    }
}
