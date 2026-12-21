use super::path_resolve::*;
use super::*;

/// Upper bound on the depth of an auth rule path. The permission tree is built
/// and traversed recursively, so an absurdly deep rule would otherwise risk a
/// stack overflow (which aborts the process under `panic = "abort"`).
const MAX_ACCESS_PATH_DEPTH: usize = 128;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AccessPaths {
    perm: AccessPerm,
    children: IndexMap<String, AccessPaths>,
}

impl AccessPaths {
    pub fn new(perm: AccessPerm) -> Self {
        Self {
            perm,
            ..Default::default()
        }
    }

    pub fn perm(&self) -> AccessPerm {
        self.perm
    }

    pub fn set_perm(&mut self, perm: AccessPerm) {
        if !perm.indexonly() {
            self.perm = perm;
        }
    }

    pub fn merge(&mut self, paths: &str) -> Option<()> {
        for item in paths.trim_matches(',').split(',') {
            let (path, perm) = match item.split_once(':') {
                None => (item, AccessPerm::ReadOnly),
                Some((path, "ro")) => (path, AccessPerm::ReadOnly),
                Some((path, "rw")) => (path, AccessPerm::ReadWrite),
                _ => return None,
            };
            let trimmed = path.trim_matches('/');
            if !trimmed.is_empty() && trimmed.split('/').count() > MAX_ACCESS_PATH_DEPTH {
                return None;
            }
            self.add(path, perm);
        }
        Some(())
    }

    /// Guard `path` for `method` and return the resolved permission subtree.
    ///
    /// The result keeps the configured children of the matched node (instead of
    /// only its permission) so recursive operations can call
    /// [`Self::has_stricter_descendant`] to find rules the request path alone
    /// does not reveal.
    pub async fn guard(&self, path: &str, method: &Method, root: Option<&Path>) -> Option<Self> {
        let target = match self.resolve(path, root).await {
            Ok((node, perm)) => {
                let mut target = node.clone();
                // An index-only node has no permission of its own; its
                // effective permission is the one inherited from its parent.
                if !perm.indexonly() {
                    target.perm = perm;
                }
                target
            }
            Err(perm) => {
                if perm.indexonly() {
                    return None;
                }
                AccessPaths::new(perm)
            }
        };
        if !is_readonly_method(method) && !target.perm().readwrite() {
            return None;
        }
        Some(target)
    }

    pub(super) fn add(&mut self, path: &str, perm: AccessPerm) {
        let path = path.trim_matches('/');
        if path.is_empty() {
            self.set_perm(perm);
        } else {
            let parts: Vec<&str> = path.split('/').collect();
            self.add_impl(&parts, perm);
        }
    }

    pub(super) fn add_impl(&mut self, parts: &[&str], perm: AccessPerm) {
        if parts.is_empty() {
            self.perm = perm;
            return;
        }
        let child = self.children.entry(parts[0].to_string()).or_default();
        child.add_impl(&parts[1..], perm)
    }

    /// Merge anonymous `AccessPaths` into `self` (a user's paths) with "higher perm wins" semantics.
    /// `orig_user` is a snapshot of `self` before any anonymous merging begins, used so that
    /// the user's own effective perm is measured against the pre-merge state.
    pub(super) fn absorb_anon(
        &mut self,
        anon: &AccessPaths,
        orig_user: &AccessPaths,
        user_inherited: AccessPerm,
        anon_inherited: AccessPerm,
    ) {
        let anon_eff = if !anon.perm.indexonly() {
            anon.perm
        } else {
            anon_inherited
        };
        let orig_user_eff = if !orig_user.perm.indexonly() {
            orig_user.perm
        } else {
            user_inherited
        };

        let combined = std::cmp::max(anon_eff, orig_user_eff);
        if !combined.indexonly() && combined > self.perm {
            self.perm = combined;
        }

        let default_ap = AccessPaths::default();
        for (name, anon_child) in &anon.children {
            let orig_user_child = orig_user.children.get(name).unwrap_or(&default_ap);
            let user_child = self.children.entry(name.clone()).or_default();
            user_child.absorb_anon(anon_child, orig_user_child, orig_user_eff, anon_eff);
        }
    }

    /// Resolve `path` against the permission tree.
    ///
    /// This drops the configured children of the matched node and is used by
    /// unit tests only; production callers use [`Self::guard`], which keeps
    /// them so recursive operations can inspect the subtree.
    ///
    /// `root` is the on-disk directory the relative `path` resolves against. It
    /// is used to recognize filesystem aliases of configured names: the backing
    /// filesystem may resolve several different spellings (case variants, NTFS
    /// 8.3 short names, NTFS data streams, ...) to the same object. Matching such
    /// a request against the canonical rule instead of falling back to the parent
    /// permission keeps a restrictive child rule enforceable. Pass `None` for
    /// pure string matching.
    #[cfg(test)]
    pub async fn find(&self, path: &str, root: Option<&Path>) -> Option<AccessPaths> {
        match self.resolve(path, root).await {
            Ok((node, perm)) => {
                if perm.indexonly() {
                    Some(node.clone())
                } else {
                    Some(AccessPaths::new(perm))
                }
            }
            Err(perm) => {
                if perm.indexonly() {
                    None
                } else {
                    Some(AccessPaths::new(perm))
                }
            }
        }
    }

    /// Resolve an entry below this (guarded) path and return its effective
    /// permission as well as whether it protects a stricter descendant rule.
    ///
    /// `prefix` is this node's path relative to `root`, used to recognize
    /// filesystem aliases of configured names. Pass `None` for `root` in pure
    /// string matching tests.
    pub async fn entry_access(
        &self,
        path: &str,
        prefix: &[&str],
        root: Option<&Path>,
    ) -> EntryAccess {
        // Without configured children every entry inherits this node's
        // permission, so the common no-auth case needs no per-entry lookup.
        if self.children.is_empty() {
            return EntryAccess {
                perm: self.perm,
                restricted: false,
            };
        }
        match self.resolve_from(path, root, prefix).await {
            Ok((node, perm)) => EntryAccess {
                perm,
                restricted: perm.readwrite()
                    && node.has_stricter_child(perm, AccessPerm::ReadWrite),
            },
            Err(perm) => EntryAccess {
                perm,
                restricted: false,
            },
        }
    }

    /// Resolve `path` to its configured node and effective permission.
    ///
    /// `Ok((node, perm))` means every path component matched a configured rule
    /// (or a filesystem alias of one). `Err(perm)` means a component has no
    /// rule, so the path falls back to the inherited `perm`.
    pub(super) async fn resolve<'a>(
        &'a self,
        path: &str,
        root: Option<&Path>,
    ) -> Result<(&'a AccessPaths, AccessPerm), AccessPerm> {
        self.resolve_from(path, root, &[]).await
    }

    /// Resolve `path` relative to this node with `prefix` locating it under
    /// `root` for filesystem alias matching.
    pub(super) async fn resolve_from<'a>(
        &'a self,
        path: &str,
        root: Option<&Path>,
        prefix: &[&str],
    ) -> Result<(&'a AccessPaths, AccessPerm), AccessPerm> {
        let parts: Vec<&str> = path
            .trim_matches('/')
            .split('/')
            .filter(|v| !v.is_empty())
            .collect();
        let mut perm = self.perm;
        let mut paths = self;
        let mut base: Vec<&str> = prefix.to_vec();
        for name in parts {
            if !paths.perm.indexonly() {
                perm = paths.perm;
            }
            let child = match paths.children.get(name) {
                Some(child) => child,
                None => match paths.find_alias(name, &base, root).await {
                    Some(child) => child,
                    None => return Err(perm),
                },
            };
            paths = child;
            base.push(name);
        }
        if !paths.perm.indexonly() {
            perm = paths.perm;
        }
        Ok((paths, perm))
    }

    /// Whether the subtree rooted at this (guarded) path contains a rule more
    /// restrictive than `required`.
    ///
    /// [`Self::guard`] only resolves the permission of the request path itself,
    /// but deleting or moving a directory affects every descendant. Without
    /// this check an account with `:rw` on an ancestor could remove or relocate
    /// a child that is explicitly `:ro`, because the recursive filesystem
    /// operation never re-evaluates the child rule.
    pub fn has_stricter_descendant(&self, required: AccessPerm) -> bool {
        self.has_stricter_child(self.perm, required)
    }

    pub(super) fn has_stricter_child(&self, inherited: AccessPerm, required: AccessPerm) -> bool {
        self.children.values().any(|child| {
            let perm = if child.perm.indexonly() {
                inherited
            } else {
                child.perm
            };
            perm < required || child.has_stricter_child(perm, required)
        })
    }

    /// Find a configured child whose name the backing filesystem resolves to
    /// the same object as `name` under `prefix` (a path relative to `root`).
    pub(super) async fn find_alias<'a>(
        &'a self,
        name: &str,
        prefix: &[&str],
        root: Option<&Path>,
    ) -> Option<&'a AccessPaths> {
        let root = root?;
        // Cheap pre-filter: without a plausible alias there is no need to touch
        // the filesystem at all, so precise requests stay on the fast path.
        if !self.children.keys().any(|key| could_alias(name, key)) {
            return None;
        }
        let name_ident = path_identity(root, prefix, name).await?;
        // The identity exposes the on-disk spelling of `name`, so children that
        // could not spell it can be skipped without a lookup of their own, which
        // bounds the number of lookups however many children a rule has.
        let real_name = name_ident.file_name().and_then(|v| v.to_str());
        for (key, child) in &self.children {
            if real_name.is_some_and(|real| !could_alias(real, key)) {
                continue;
            }
            if path_identity(root, prefix, key)
                .await
                .is_some_and(|v| v == name_ident)
            {
                return Some(child);
            }
        }
        None
    }

    pub fn child_names(&self) -> Vec<&String> {
        self.children.keys().collect()
    }

    pub fn entry_paths(&self, base: &Path) -> Vec<PathBuf> {
        if !self.perm().indexonly() {
            return vec![base.to_path_buf()];
        }
        let mut output = vec![];
        self.entry_paths_impl(&mut output, base);
        output
    }

    pub(super) fn entry_paths_impl(&self, output: &mut Vec<PathBuf>, base: &Path) {
        for (name, child) in self.children.iter() {
            let base = base.join(name);
            if child.perm().indexonly() {
                child.entry_paths_impl(output, &base);
            } else {
                output.push(base)
            }
        }
    }
}

/// Effective permission of an entry below a guarded path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryAccess {
    pub perm: AccessPerm,
    /// Whether the subtree rooted at the entry contains a rule stricter than
    /// read-write. For directories this blocks recursive delete and move.
    pub restricted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum AccessPerm {
    #[default]
    IndexOnly,
    ReadOnly,
    ReadWrite,
}

impl AccessPerm {
    pub fn indexonly(&self) -> bool {
        self == &AccessPerm::IndexOnly
    }

    pub fn readwrite(&self) -> bool {
        self == &AccessPerm::ReadWrite
    }
}
