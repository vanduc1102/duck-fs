use super::*;

/// Where a request path resolves to after following symbolic links.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ResolvedTarget {
    /// The target is inside the served root, as a `/`-separated relative path.
    Inside(String),
    /// The target is outside the served root, where no path rule applies.
    Outside,
    /// The target cannot be resolved, for example because of a link loop, a
    /// dangling intermediate component, or invalid components.
    Unresolved,
}

/// Resolve `path` (relative to `root`) to its canonical target.
///
/// Missing paths are resolved through their nearest existing ancestor so that
/// uploads and directory creation are checked against the directory they will
/// actually land in. A dangling final symlink is resolved through its link
/// text, since creating a file through it writes to the link target.
pub(super) async fn resolve_target_rel(path: &str, root: &Path) -> ResolvedTarget {
    let path = path.trim_matches('/');
    if path.is_empty() {
        return ResolvedTarget::Inside(String::new());
    }
    if Path::new(path)
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return ResolvedTarget::Unresolved;
    }
    let abs = root.join(path);
    if let Ok(target) = tokio::fs::canonicalize(&abs).await {
        return match target.strip_prefix(root) {
            Ok(rel) => ResolvedTarget::Inside(path_to_rel(rel)),
            Err(_) => ResolvedTarget::Outside,
        };
    }

    // `canonicalize` fails for a dangling final symlink. Resolve its text
    // against the canonical parent directory so that `..` and any further
    // links in the text are resolved by the filesystem, not lexically.
    if let Ok(meta) = tokio::fs::symlink_metadata(&abs).await {
        if meta.is_symlink() {
            let link = match tokio::fs::read_link(&abs).await {
                Ok(link) => link,
                Err(_) => return ResolvedTarget::Unresolved,
            };
            let parent = match abs.parent() {
                Some(parent) => parent,
                None => return ResolvedTarget::Unresolved,
            };
            let parent = match tokio::fs::canonicalize(parent).await {
                Ok(parent) => parent,
                Err(_) => return ResolvedTarget::Unresolved,
            };
            return resolve_missing_rel(&parent.join(link), root).await;
        }
    }

    resolve_missing_rel(&abs, root).await
}

/// Whether the final component of `path` is itself a symbolic link.
///
/// Unlike [`resolve_target_rel`], this deliberately does not follow the final
/// component: a delete or move of a link acts on the link entry, while a path
/// whose intermediate components contain a link still names the real target.
pub(super) async fn is_symlink_entry(path: &str, root: &Path) -> bool {
    tokio::fs::symlink_metadata(root.join(path.trim_matches('/')))
        .await
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
}

/// Resolve an absolute path whose tail may not exist yet.
///
/// The nearest existing ancestor is canonicalized so that every symlink in the
/// existing prefix is honored, then the missing components are appended. The
/// input is deliberately not normalized lexically: `..` components must be
/// resolved by the filesystem, after any preceding symlinks have been followed.
pub(super) async fn resolve_missing_rel(abs: &Path, root: &Path) -> ResolvedTarget {
    let mut ancestor = abs;
    let mut missing: Vec<&std::ffi::OsStr> = vec![];
    while tokio::fs::symlink_metadata(ancestor).await.is_err() {
        let name = match ancestor.file_name() {
            Some(name) => name,
            None => return ResolvedTarget::Unresolved,
        };
        missing.push(name);
        ancestor = match ancestor.parent() {
            Some(parent) => parent,
            None => return ResolvedTarget::Unresolved,
        };
    }
    let canonical = match tokio::fs::canonicalize(ancestor).await {
        Ok(canonical) => canonical,
        Err(_) => return ResolvedTarget::Unresolved,
    };
    let mut target = match canonical.strip_prefix(root) {
        Ok(target) => target.to_path_buf(),
        Err(_) => return ResolvedTarget::Outside,
    };
    for name in missing.into_iter().rev() {
        target.push(name);
    }
    ResolvedTarget::Inside(path_to_rel(&target))
}

pub(super) fn path_to_rel(path: &Path) -> String {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Resolve the on-disk identity of `root/<prefix...>/<name>`.
pub(super) async fn path_identity(root: &Path, prefix: &[&str], name: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    for part in prefix {
        path.push(part);
    }
    path.push(name);
    tokio::fs::canonicalize(path).await.ok()
}

/// Whether `name` could be a filesystem alias of the configured child `key`.
pub(super) fn could_alias(name: &str, key: &str) -> bool {
    if !is_plain_name(name) || !is_plain_name(key) {
        return true;
    }
    name.eq_ignore_ascii_case(key)
}

pub(super) fn is_plain_name(name: &str) -> bool {
    name.is_ascii()
        && !name.contains(':')
        && !name.contains('~')
        && !name.ends_with('.')
        && !name.ends_with(' ')
}

pub(super) fn is_readonly_method(method: &Method) -> bool {
    method == Method::GET
        || method == Method::OPTIONS
        || method == Method::HEAD
        || method.as_str() == "PROPFIND"
        || method.as_str() == "CHECKAUTH"
        || method.as_str() == "LOGOUT"
}

/// Methods that operate on every descendant of the request path.
pub(super) fn is_recursive_write(method: &Method) -> bool {
    method == Method::DELETE || method.as_str() == "MOVE"
}
