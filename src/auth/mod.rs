use crate::{args::Args, server::Response, utils::unix_now};

use anyhow::{anyhow, bail, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use ed25519_dalek::{ed25519::signature::Signer, Signature, SigningKey};
use headers::HeaderValue;
use hyper::{header::WWW_AUTHENTICATE, Method};
use indexmap::IndexMap;
use md5::Context;
use sha2::{Digest, Sha256};
use sha_crypt::PasswordVerifier;
use std::{
    collections::HashMap,
    path::{Component, Path, PathBuf},
    sync::Mutex,
};
use uuid::Uuid;

mod access;
mod digest;
mod path_resolve;
#[cfg(test)]
mod tests;

pub use access::{AccessPaths, AccessPerm, EntryAccess};
use digest::derive_secret_key;
pub use digest::{check_auth, get_auth_user, www_authenticate, AuthResult};
use path_resolve::{is_recursive_write, is_symlink_entry, resolve_target_rel, ResolvedTarget};

const TOKEN_EXPIRATION: u64 = 1000 * 60 * 60 * 24 * 3; // 3 days

#[derive(Debug, Clone, PartialEq)]
pub struct AccessControl {
    empty: bool,
    use_hashed_password: bool,
    users: IndexMap<String, (String, AccessPaths)>,
    anonymous: Option<AccessPaths>,
}

impl Default for AccessControl {
    fn default() -> Self {
        AccessControl {
            empty: true,
            use_hashed_password: false,
            users: IndexMap::new(),
            anonymous: Some(AccessPaths::new(AccessPerm::ReadWrite)),
        }
    }
}

impl AccessControl {
    pub fn new(raw_rules: &[&str]) -> Result<Self> {
        if raw_rules.is_empty() {
            return Ok(Self::default());
        }
        let new_raw_rules = split_rules(raw_rules);
        let mut use_hashed_password = false;
        let mut annoy_paths = None;
        let mut account_paths_pairs = vec![];
        for rule in &new_raw_rules {
            let (account, paths) =
                split_account_paths(rule).ok_or_else(|| anyhow!("Invalid auth `{rule}`"))?;
            if account.is_empty() {
                if annoy_paths.is_some() {
                    bail!("Invalid auth, no duplicate anonymous rules");
                }
                annoy_paths = Some(paths)
            } else if let Some((user, pass)) = account.split_once(':') {
                if user.is_empty() || pass.is_empty() {
                    bail!("Invalid auth `{rule}`");
                }
                account_paths_pairs.push((user, pass, paths));
            }
        }
        let mut anonymous = None;
        if let Some(paths) = annoy_paths {
            let mut access_paths = AccessPaths::default();
            access_paths
                .merge(paths)
                .ok_or_else(|| anyhow!("Invalid auth value `@{paths}"))?;
            anonymous = Some(access_paths);
        }
        let mut users = IndexMap::new();
        for (user, pass, paths) in account_paths_pairs.into_iter() {
            let mut access_paths = AccessPaths::default();
            access_paths
                .merge(paths)
                .ok_or_else(|| anyhow!("Invalid auth value `{user}:{pass}@{paths}"))?;
            if let Some(anon_ap) = &anonymous {
                let orig_user = access_paths.clone();
                access_paths.absorb_anon(
                    anon_ap,
                    &orig_user,
                    AccessPerm::IndexOnly,
                    AccessPerm::IndexOnly,
                );
            }
            if pass.starts_with("$6$") {
                use_hashed_password = true;
            }
            users.insert(user.to_string(), (pass.to_string(), access_paths));
        }

        Ok(Self {
            empty: false,
            use_hashed_password,
            users,
            anonymous,
        })
    }

    pub fn has_users(&self) -> bool {
        !self.users.is_empty()
    }

    /// Whether any access rule is configured, including anonymous-only rules.
    pub fn has_rules(&self) -> bool {
        !self.empty
    }

    /// Returns the guarded `(user, access_paths, via_token, stale)`. `via_token`
    /// is true only when the identity was established by a share token rather
    /// than primary credentials or anonymous access. `stale` is true when the
    /// credentials were valid but the Digest nonce has expired, so the caller
    /// should answer with a `stale=true` challenge instead of a plain 401.
    /// `request_target` is the raw request target from the request line (path
    /// and query), used to bind Digest credentials to the request they were
    /// computed for. `root` is the served directory, used to resolve filesystem
    /// aliases of configured names.
    #[allow(clippy::too_many_arguments)]
    pub async fn guard(
        &self,
        path: &str,
        method: &Method,
        request_target: &str,
        authorization: Option<&HeaderValue>,
        token: Option<&String>,
        guard_options: bool,
        root: &Path,
    ) -> (Option<String>, Option<AccessPaths>, bool, bool) {
        if self.empty {
            return (
                None,
                Some(AccessPaths::new(AccessPerm::ReadWrite)),
                false,
                false,
            );
        }

        if method == Method::GET {
            if let Some(token) = token {
                if let Ok((user, ap)) = self.verify_token(token, path) {
                    return (
                        Some(user),
                        self.guard_with_target(ap, path, method, root).await,
                        true,
                        false,
                    );
                }
            }
        }

        if let Some(authorization) = authorization {
            if let Some(user) = get_auth_user(authorization) {
                if let Some((pass, ap)) = self.users.get(&user) {
                    match check_auth(authorization, method.as_str(), request_target, &user, pass) {
                        AuthResult::Valid => {
                            if method == Method::OPTIONS {
                                return (
                                    Some(user),
                                    Some(AccessPaths::new(AccessPerm::ReadOnly)),
                                    false,
                                    false,
                                );
                            }
                            return (
                                Some(user),
                                self.guard_with_target(ap, path, method, root).await,
                                false,
                                false,
                            );
                        }
                        AuthResult::Stale => return (None, None, false, true),
                        AuthResult::Invalid => {}
                    }
                }
            }

            return (None, None, false, false);
        }

        if !guard_options && method == Method::OPTIONS {
            return (
                None,
                Some(AccessPaths::new(AccessPerm::ReadOnly)),
                false,
                false,
            );
        }

        if let Some(ap) = self.anonymous.as_ref() {
            return (
                None,
                self.guard_with_target(ap, path, method, root).await,
                false,
                false,
            );
        }

        (None, None, false, false)
    }

    /// Resolve `path` against `access_paths` for `method`, and require the same
    /// principal to be authorized for the canonical target as well.
    ///
    /// A request path and the object it resolves to can differ when the path
    /// contains a symbolic link. Authorizing only the request path would let a
    /// link inside a granted directory act as a grant for its target, so the
    /// effective permission is the stricter of the two paths.
    ///
    /// The target check only applies inside the served root. Content outside
    /// the root has no path rules and keeps being governed by `--allow-symlink`
    /// and the requested path's permission. Targets that cannot be resolved are
    /// denied.
    async fn guard_with_target(
        &self,
        access_paths: &AccessPaths,
        path: &str,
        method: &Method,
        root: &Path,
    ) -> Option<AccessPaths> {
        let target = access_paths.guard(path, method, Some(root)).await?;
        if self.empty || matches!(method.as_str(), "CHECKAUTH" | "LOGOUT") {
            return Some(target);
        }
        match resolve_target_rel(path, root).await {
            ResolvedTarget::Inside(resolved) => {
                if resolved != path.trim_matches('/') {
                    let target_node = access_paths.guard(&resolved, method, Some(root)).await?;
                    // `DELETE` and `MOVE` act on a whole directory. A symlink
                    // parent can make the request path look unrestricted while
                    // the real target contains a stricter rule, so recursive
                    // methods must also inspect the resolved target's subtree.
                    // A symlink as the final component is only the link entry
                    // itself, not its target subtree.
                    if is_recursive_write(method)
                        && !is_symlink_entry(path, root).await
                        && target_node.has_stricter_descendant(AccessPerm::ReadWrite)
                    {
                        return None;
                    }
                }
            }
            ResolvedTarget::Outside => {}
            ResolvedTarget::Unresolved => return None,
        }
        Some(target)
    }

    /// Whether the canonical target of `path` contains a rule stricter than
    /// read-write. This is the target-side counterpart of
    /// [`AccessPaths::entry_access`]'s `restricted` flag, used to avoid
    /// advertising recursive delete for a directory behind a link.
    pub async fn target_has_restricted_descendant(
        &self,
        user: Option<&str>,
        path: &str,
        root: &Path,
    ) -> bool {
        if self.empty {
            return false;
        }
        let access_paths = match user {
            Some(user) => match self.users.get(user) {
                Some((_, access_paths)) => access_paths,
                None => return false,
            },
            None => match self.anonymous.as_ref() {
                Some(access_paths) => access_paths,
                None => return false,
            },
        };
        let resolved = match resolve_target_rel(path, root).await {
            ResolvedTarget::Inside(resolved) => resolved,
            // Targets outside the root have no path rules.
            ResolvedTarget::Outside | ResolvedTarget::Unresolved => return false,
        };
        if resolved == path.trim_matches('/') {
            return false;
        }
        match access_paths
            .guard(&resolved, &Method::GET, Some(root))
            .await
        {
            Some(target) => target.has_stricter_descendant(AccessPerm::ReadWrite),
            // The target itself has no effective permission; fail closed.
            None => true,
        }
    }

    /// Establish the request's identity without checking a specific path.
    ///
    /// Returns `Ok(user)` when the request is authenticated (or anonymous
    /// access is configured) and `Err(stale)` when authentication failed;
    /// `stale` follows the same meaning as in [`Self::guard`]. This is used by
    /// path-independent endpoints, such as the background task API, that
    /// authorize their own source and destination paths afterwards.
    pub async fn identify(
        &self,
        path: &str,
        method: &Method,
        request_target: &str,
        authorization: Option<&HeaderValue>,
        token: Option<&String>,
    ) -> std::result::Result<Option<String>, bool> {
        if self.empty {
            return Ok(None);
        }

        if method == Method::GET {
            if let Some(token) = token {
                if let Ok((user, _)) = self.verify_token(token, path) {
                    return Ok(Some(user));
                }
            }
        }

        if let Some(authorization) = authorization {
            if let Some(user) = get_auth_user(authorization) {
                if let Some((pass, _)) = self.users.get(&user) {
                    match check_auth(authorization, method.as_str(), request_target, &user, pass) {
                        AuthResult::Valid => return Ok(Some(user)),
                        AuthResult::Stale => return Err(true),
                        AuthResult::Invalid => {}
                    }
                }
            }
            return Err(false);
        }

        if method == Method::OPTIONS || self.anonymous.is_some() {
            return Ok(None);
        }
        Err(false)
    }

    /// Resolve the guarded access paths for an already identified `user`.
    ///
    /// Unlike [`Self::guard`], no credentials are re-checked, so this can be
    /// called for paths other than the request target with the same identity.
    pub async fn user_guard(
        &self,
        user: Option<&str>,
        path: &str,
        method: &Method,
        root: &Path,
    ) -> Option<AccessPaths> {
        if self.empty {
            return Some(AccessPaths::new(AccessPerm::ReadWrite));
        }
        let access_paths = match user {
            Some(user) => &self.users.get(user)?.1,
            None => self.anonymous.as_ref()?,
        };
        self.guard_with_target(access_paths, path, method, root)
            .await
    }

    /// Whether `user` may perform `method` on `path`, including the canonical
    /// target of a symbolic link when that target is inside the served root.
    pub async fn can_access(
        &self,
        user: Option<&str>,
        path: &str,
        method: &Method,
        root: &Path,
    ) -> bool {
        if self.empty {
            return true;
        }
        let access_paths = match user {
            Some(user) => match self.users.get(user) {
                Some((_, access_paths)) => access_paths,
                None => return false,
            },
            None => match self.anonymous.as_ref() {
                Some(access_paths) => access_paths,
                None => return false,
            },
        };
        self.guard_with_target(access_paths, path, method, root)
            .await
            .is_some()
    }

    /// Whether `user` may read `path` according to the complete rule tree.
    ///
    /// Unlike [`Self::guard`], the check is not scoped to the request path. It
    /// is used for files that are served implicitly, such as the index file
    /// rendered for a directory request or used as the SPA fallback. A share
    /// token's path scope is intentionally not re-applied here: the token
    /// scopes the requested route, while the index file is part of that
    /// route's response.
    pub async fn can_read(&self, user: Option<&str>, path: &str, root: &Path) -> bool {
        if self.empty {
            return true;
        }
        let access_paths = match user {
            Some(user) => match self.users.get(user) {
                Some((_, access_paths)) => access_paths,
                None => return false,
            },
            None => match self.anonymous.as_ref() {
                Some(access_paths) => access_paths,
                None => return false,
            },
        };
        self.guard_with_target(access_paths, path, &Method::GET, root)
            .await
            .is_some_and(|access_paths| !access_paths.perm().indexonly())
    }

    pub fn generate_token(&self, path: &str, user: &str) -> Result<String> {
        let (pass, _) = self
            .users
            .get(user)
            .ok_or_else(|| anyhow!("Not found user '{user}'"))?;
        let exp = (unix_now().as_millis() as u64).saturating_add(TOKEN_EXPIRATION);
        let message = format!("{path}:{exp}");
        let signing_key = derive_secret_key(user, pass);
        let sig = signing_key.sign(message.as_bytes()).to_bytes();

        let mut raw = Vec::with_capacity(64 + 8 + user.len());
        raw.extend_from_slice(&sig);
        raw.extend_from_slice(&exp.to_be_bytes());
        raw.extend_from_slice(user.as_bytes());

        Ok(hex::encode(raw))
    }

    fn verify_token<'a>(&'a self, token: &str, path: &str) -> Result<(String, &'a AccessPaths)> {
        let raw = hex::decode(token)?;

        if raw.len() < 72 {
            bail!("Invalid token");
        }

        let sig_bytes = &raw[..64];
        let exp_bytes = &raw[64..72];
        let user_bytes = &raw[72..];

        let exp = u64::from_be_bytes(exp_bytes.try_into()?);
        if unix_now().as_millis() as u64 > exp {
            bail!("Token expired");
        }

        let user = std::str::from_utf8(user_bytes)?;
        let (pass, ap) = self
            .users
            .get(user)
            .ok_or_else(|| anyhow!("Not found user '{user}'"))?;

        let sig = Signature::from_bytes(&<[u8; 64]>::try_from(sig_bytes)?);

        let message = format!("{path}:{exp}");
        derive_secret_key(user, pass).verify(message.as_bytes(), &sig)?;
        Ok((user.to_string(), ap))
    }
}

fn split_account_paths(s: &str) -> Option<(&str, &str)> {
    let i = s.find("@/")?;
    Some((&s[0..i], &s[i + 1..]))
}

fn split_rules(rules: &[&str]) -> Vec<String> {
    let mut output = vec![];
    for rule in rules {
        let parts: Vec<&str> = rule.split('|').collect();
        let mut rules_list = vec![];
        let mut concated_part = String::new();
        for (i, part) in parts.iter().enumerate() {
            if part.contains("@/") {
                concated_part.push_str(part);
                let mut concated_part_tmp = String::new();
                std::mem::swap(&mut concated_part_tmp, &mut concated_part);
                rules_list.push(concated_part_tmp);
                continue;
            }
            concated_part.push_str(part);
            if i < parts.len() - 1 {
                concated_part.push('|');
            }
        }
        if !concated_part.is_empty() {
            rules_list.push(concated_part)
        }
        output.extend(rules_list);
    }
    output
}
