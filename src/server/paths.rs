use super::helpers::*;
use super::*;

impl Server {
    pub(super) fn auth_reject(&self, res: &mut Response, stale: bool) -> Result<()> {
        set_webdav_headers(res);

        www_authenticate(res, &self.args(), stale)?;
        *res.status_mut() = StatusCode::UNAUTHORIZED;
        Ok(())
    }

    pub(super) async fn guard_root_contained(&self, path: &Path) -> bool {
        if self.args().allow_symlink {
            return false;
        }
        let mut check_path = path.to_path_buf();
        while fs::symlink_metadata(&check_path).await.is_err() {
            match check_path.parent() {
                Some(parent) => check_path = parent.to_path_buf(),
                None => return true,
            }
        }
        !self.is_root_contained(check_path.as_path()).await
    }

    pub(super) async fn is_root_contained(&self, path: &Path) -> bool {
        fs::canonicalize(path)
            .await
            .ok()
            .map(|v| v.starts_with(&self.args().serve_path))
            .unwrap_or_default()
    }

    pub(super) fn resolve_path(&self, path: &str) -> Option<String> {
        let path = decode_uri(path)?;
        let path = path.trim_matches('/');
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
                parts.push(v);
            } else {
                return None;
            }
        }
        let new_path = parts.join("/");
        let args = self.args();
        let path_prefix = args.path_prefix.as_str();
        if path_prefix.is_empty() {
            return Some(new_path);
        }
        if new_path == path_prefix {
            return Some(String::new());
        }
        new_path
            .strip_prefix(&format!("{path_prefix}/"))
            .map(|v| v.trim_matches('/').to_string())
    }

    pub(super) fn join_path(&self, path: &str) -> Option<PathBuf> {
        if path.is_empty() {
            return Some(self.args().serve_path.clone());
        }
        let path = if cfg!(windows) {
            path.replace('/', "\\")
        } else {
            path.to_string()
        };
        join_within(&self.args().serve_path, &path)
    }

    /// Path components of `path` relative to the served root, used to resolve
    /// auth rules and filesystem aliases of configured names.
    pub(super) fn relative_parts<'a>(&self, path: &'a Path) -> Vec<&'a str> {
        path.strip_prefix(&self.args().serve_path)
            .unwrap_or(Path::new(""))
            .components()
            .filter_map(|component| match component {
                Component::Normal(name) => name.to_str(),
                _ => None,
            })
            .collect()
    }

    pub(super) fn set_item_access(&self, item: &mut PathItem, access: EntryAccess) {
        let readwrite = access.perm.readwrite();
        let restricted = item.is_dir() && access.restricted;
        let args = self.args();
        item.allow_upload = args.allow_upload && readwrite;
        item.allow_delete = args.allow_delete && readwrite && !restricted;
        item.readonly_descendant = restricted;
    }

    /// Whether `path` does not name its canonical target directly, for example
    /// because it is a symbolic link or a parent component is one.
    ///
    /// Dangling links do not canonicalize and are reported as aliases so the
    /// authorization check still runs for them.
    pub(super) async fn path_resolves_elsewhere(&self, path: &Path) -> bool {
        match fs::canonicalize(path).await {
            Ok(canonical) => canonical != path,
            Err(_) => true,
        }
    }

    /// Whether the final component of `path` is a symbolic link. Intermediate
    /// links are followed, since they make the path name a real target entry.
    pub(super) async fn path_is_symlink(&self, path: &Path) -> bool {
        fs::symlink_metadata(path)
            .await
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or_default()
    }

    /// Whether `user` may perform `method` on `path`, accounting for the
    /// canonical target of any symbolic link on the way.
    pub(super) async fn path_can_access(
        &self,
        path: &Path,
        method: &Method,
        user: Option<&str>,
    ) -> bool {
        let rel_path = self.relative_parts(path).join("/");
        let args = self.args();
        args.auth
            .can_access(user, &rel_path, method, &args.serve_path)
            .await
    }

    /// Whether `path` grants write permission, including its canonical target.
    pub(super) async fn path_readwrite(&self, path: &Path, user: Option<&str>) -> bool {
        self.path_can_access(path, &Method::PUT, user).await
    }
}
