//! In-memory WebDAV write locks (RFC 4918).
//!
//! Locks live in a table keyed by the normalized, root-relative request path
//! and are dropped when the process exits: **locks are lost on restart**. There
//! is no persistent lock store, so clients must re-lock resources after the
//! server restarts.

use super::*;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Timeout used when the client does not ask for one.
pub(super) const DEFAULT_LOCK_TIMEOUT: Duration = Duration::from_secs(3600);
/// Upper bound for a lock timeout, also used for `Timeout: Infinite`.
pub(super) const MAX_LOCK_TIMEOUT: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// How deep a lock reaches below its root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LockDepth {
    Zero,
    Infinity,
}

impl LockDepth {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            LockDepth::Zero => "0",
            LockDepth::Infinity => "infinity",
        }
    }
}

/// A single granted write lock.
#[derive(Debug, Clone)]
pub(super) struct WebdavLock {
    pub(super) token: String,
    pub(super) owner: Option<String>,
    pub(super) depth: LockDepth,
    pub(super) timeout: Duration,
    pub(super) root: String,
    created: Instant,
}

impl WebdavLock {
    pub(super) fn new(
        root: String,
        owner: Option<String>,
        depth: LockDepth,
        timeout: Duration,
    ) -> Self {
        Self {
            token: format!("opaquelocktoken:{}", Uuid::new_v4()),
            owner,
            depth,
            timeout,
            root,
            created: Instant::now(),
        }
    }

    /// Time left before the lock expires.
    pub(super) fn remaining(&self) -> Duration {
        self.timeout.saturating_sub(self.created.elapsed())
    }

    fn is_expired(&self) -> bool {
        self.created.elapsed() >= self.timeout
    }

    /// Whether this lock protects `path` for a write to it.
    fn covers(&self, path: &str) -> bool {
        if self.root == path {
            return true;
        }
        self.depth == LockDepth::Infinity && is_within(path, &self.root)
    }

    /// Whether a write to `path` touches this lock's root (used when a whole
    /// subtree is deleted or moved).
    fn within(&self, path: &str) -> bool {
        is_within(&self.root, path)
    }
}

/// Whether `path` is `ancestor` or below it.
fn is_within(path: &str, ancestor: &str) -> bool {
    if ancestor.is_empty() {
        return !path.is_empty();
    }
    path.len() > ancestor.len()
        && path.starts_with(ancestor)
        && path.as_bytes()[ancestor.len()] == b'/'
}

/// Shared lock table. Every request handler sees the same instance through
/// `Arc<Server>`.
#[derive(Default)]
pub(super) struct LockManager {
    locks: Mutex<HashMap<String, WebdavLock>>,
}

impl LockManager {
    pub(super) fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, WebdavLock>> {
        self.locks.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn purge(locks: &mut HashMap<String, WebdavLock>) {
        locks.retain(|_, lock| !lock.is_expired());
    }

    /// The lock rooted exactly at `path`, if it is still valid.
    pub(super) fn get(&self, path: &str) -> Option<WebdavLock> {
        let mut locks = self.lock();
        Self::purge(&mut locks);
        locks.get(path).cloned()
    }

    /// Store a new lock.
    pub(super) fn insert(&self, lock: WebdavLock) {
        self.lock().insert(lock.root.clone(), lock);
    }

    /// Extend the lock at `path` when `token` matches it.
    pub(super) fn refresh(
        &self,
        path: &str,
        token: &str,
        timeout: Option<Duration>,
    ) -> Option<WebdavLock> {
        let mut locks = self.lock();
        Self::purge(&mut locks);
        let lock = locks.get_mut(path)?;
        if lock.token != token {
            return None;
        }
        lock.timeout = timeout.unwrap_or(lock.timeout);
        lock.created = Instant::now();
        Some(lock.clone())
    }

    /// Remove the lock at `path` when `token` matches it.
    pub(super) fn remove(&self, path: &str, token: &str) -> bool {
        let mut locks = self.lock();
        Self::purge(&mut locks);
        match locks.get(path) {
            Some(lock) if lock.token == token => locks.remove(path).is_some(),
            _ => false,
        }
    }

    /// Drop the locks rooted at `path` or below it, after a successful delete.
    pub(super) fn remove_subtree(&self, path: &str) {
        let mut locks = self.lock();
        Self::purge(&mut locks);
        locks.retain(|root, _| root != path && !is_within(root, path));
    }

    /// Re-root locks at `path` (or below it) under `to`, after a successful
    /// move, so the client keeps the tokens it already holds.
    pub(super) fn move_subtree(&self, from: &str, to: &str) {
        let mut locks = self.lock();
        Self::purge(&mut locks);
        let moved: Vec<WebdavLock> = locks
            .values()
            .filter(|lock| lock.root == from || is_within(&lock.root, from))
            .cloned()
            .collect();
        for mut lock in moved {
            locks.remove(&lock.root);
            lock.root = format!("{}{}", to, lock.root.strip_prefix(from).unwrap_or_default());
            locks.insert(lock.root.clone(), lock);
        }
    }

    /// Locks that protect a write to `path` and whose token is not asserted by
    /// the `If` header.
    ///
    /// `recursive` additionally considers locks on descendants, for operations
    /// that replace or remove a whole subtree (`DELETE`, `MOVE`).
    pub(super) fn conflicts(
        &self,
        path: &str,
        if_header: Option<&IfHeader>,
        recursive: bool,
    ) -> Vec<WebdavLock> {
        let submitted = if_header.map(IfHeader::positive_tokens).unwrap_or_default();
        let mut locks = self.lock();
        Self::purge(&mut locks);
        locks
            .values()
            .filter(|lock| lock.covers(path) || (recursive && lock.within(path)))
            .filter(|lock| {
                !submitted
                    .iter()
                    .any(|token| token.token == lock.token && token.applies_to(&lock.root, path))
            })
            .cloned()
            .collect()
    }
}

/// Parse a `Timeout` request header (`Second-3600`, `Infinite`, ...).
pub(super) fn parse_lock_timeout(headers: &HeaderMap<HeaderValue>) -> Option<Duration> {
    let value = headers.get("timeout")?.to_str().ok()?;
    for part in value.split(',') {
        let part = part.trim();
        if let Some(seconds) = part
            .strip_prefix("Second-")
            .and_then(|v| v.parse::<u64>().ok())
        {
            let seconds = seconds.max(1);
            return Some(Duration::from_secs(seconds).min(MAX_LOCK_TIMEOUT));
        }
        if part.eq_ignore_ascii_case("Infinite") {
            return Some(MAX_LOCK_TIMEOUT);
        }
    }
    None
}

/// A parsed `If` request header (RFC 4918 section 10.4).
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct IfHeader {
    lists: Vec<IfList>,
}

#[derive(Debug, PartialEq, Eq)]
struct IfList {
    /// Resource tagged before the list (`</path> (<token>)`), if any.
    resource: Option<String>,
    conditions: Vec<IfCondition>,
}

#[derive(Debug, PartialEq, Eq)]
enum IfCondition {
    Token(String),
    NotToken(String),
    ETag(String),
    NotETag(String),
}

impl IfHeader {
    /// Parse an `If` header value. Returns `None` when it is malformed.
    pub(super) fn parse(value: &str) -> Option<Self> {
        let mut rest = value.trim();
        let mut lists = Vec::new();
        let mut resource: Option<String> = None;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('<') {
                let end = after.find('>')?;
                resource = Some(after[..end].trim().to_string());
                rest = after[end + 1..].trim_start();
            } else {
                let after = rest.strip_prefix('(')?;
                let (inner, tail) = take_list(after)?;
                // A resource tag applies to every list of its tagged-list until
                // the next tag (RFC 4918 section 10.4).
                lists.push(IfList {
                    resource: resource.clone(),
                    conditions: parse_if_conditions(inner)?,
                });
                rest = tail.trim_start();
            }
        }
        (!lists.is_empty()).then_some(Self { lists })
    }

    /// Lock tokens asserted positively by the header. `Not` conditions and
    /// entity tags do not count.
    pub(super) fn positive_tokens(&self) -> Vec<IfToken> {
        self.lists
            .iter()
            .flat_map(|list| {
                list.conditions
                    .iter()
                    .filter_map(|condition| match condition {
                        IfCondition::Token(token) => Some(IfToken {
                            token: token.clone(),
                            path: list.resource.as_deref().map(resource_path),
                        }),
                        _ => None,
                    })
            })
            .collect()
    }
}

/// A positively asserted lock token and the resource it was tagged for.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct IfToken {
    pub(super) token: String,
    /// Tagged resource as a root-relative path; `None` for untagged lists.
    path: Option<String>,
}

impl IfToken {
    /// Whether this assertion can satisfy a lock rooted at `lock_root` during
    /// a write to `path`.
    ///
    /// Untagged lists apply to the request URI. Tagged lists are accepted when
    /// the tag names the locked resource, the resource being written, or a
    /// collection above either of them; clients tag lists with both the lock
    /// root and the request URL depending on the operation.
    fn applies_to(&self, lock_root: &str, path: &str) -> bool {
        let tag = match &self.path {
            Some(tag) => tag.as_str(),
            None => return true,
        };
        related(tag, lock_root) || related(tag, path)
    }
}

/// Whether one path is the other or below it.
fn related(a: &str, b: &str) -> bool {
    a == b || is_within(a, b) || is_within(b, a)
}

/// Normalize a tagged resource (`/dir/file.txt`, a full URI, ...) to the
/// root-relative form used as lock keys.
fn resource_path(resource: &str) -> String {
    let path = match resource.parse::<Uri>() {
        Ok(uri) => uri.path().to_string(),
        Err(_) => resource.to_string(),
    };
    let path = path.trim_matches('/').to_string();
    decode_uri(&path)
        .map(|path| path.into_owned())
        .unwrap_or(path)
}

/// Split the inside of a list from the rest of the header, stopping at the
/// matching `)` (a `)` inside an entity tag does not end the list).
fn take_list(input: &str) -> Option<(&str, &str)> {
    let mut in_etag = false;
    for (index, ch) in input.char_indices() {
        match ch {
            '[' => in_etag = true,
            ']' => in_etag = false,
            ')' if !in_etag => return Some((&input[..index], &input[index + 1..])),
            _ => {}
        }
    }
    None
}

fn parse_if_conditions(mut input: &str) -> Option<Vec<IfCondition>> {
    let mut conditions = Vec::new();
    loop {
        input = input.trim_start();
        if input.is_empty() {
            break;
        }
        let (negated, rest) = match strip_not(input) {
            Some(rest) => (true, rest.trim_start()),
            None => (false, input),
        };
        if let Some(after) = rest.strip_prefix('<') {
            let end = after.find('>')?;
            let token = after[..end].trim().to_string();
            conditions.push(if negated {
                IfCondition::NotToken(token)
            } else {
                IfCondition::Token(token)
            });
            input = &after[end + 1..];
        } else {
            let after = rest.strip_prefix('[')?;
            let end = after.find(']')?;
            let etag = after[..end].trim().to_string();
            conditions.push(if negated {
                IfCondition::NotETag(etag)
            } else {
                IfCondition::ETag(etag)
            });
            input = &after[end + 1..];
        }
    }
    (!conditions.is_empty()).then_some(conditions)
}

/// Strip a leading `Not` keyword, returning the remainder.
fn strip_not(input: &str) -> Option<&str> {
    let head = input.get(..3)?;
    if !head.eq_ignore_ascii_case("Not") {
        return None;
    }
    let rest = &input[3..];
    match rest.chars().next() {
        None => Some(rest),
        Some(ch) if ch.is_whitespace() || ch == '<' || ch == '[' => Some(rest),
        _ => None,
    }
}

/// Write a `423 Locked` response naming the lock root that was not submitted.
pub(super) fn respond_locked(res: &mut Response, root: &str) {
    *res.status_mut() = StatusCode::LOCKED;
    res.headers_mut().insert(
        "content-type",
        HeaderValue::from_static("application/xml; charset=utf-8"),
    );
    *res.body_mut() = body_full(format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<D:error xmlns:D="DAV:"><D:lock-token-submitted><D:href>{}</D:href></D:lock-token-submitted></D:error>"#,
        escape_str_pcdata(root)
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(value: &str) -> String {
        format!("opaquelocktoken:{value}")
    }

    fn if_header(value: &str) -> IfHeader {
        IfHeader::parse(value).expect("If header should parse")
    }

    fn tokens(header: &IfHeader) -> Vec<String> {
        header
            .positive_tokens()
            .into_iter()
            .map(|token| token.token)
            .collect()
    }

    #[test]
    fn parse_untagged_if() {
        let header = if_header("(<opaquelocktoken:a>)");
        assert_eq!(tokens(&header), vec![token("a")]);
    }

    #[test]
    fn parse_tagged_if() {
        let header = if_header("</dir/file.txt> (<opaquelocktoken:a>) (Not <opaquelocktoken:b>)");
        assert_eq!(header.lists.len(), 2);
        assert_eq!(header.lists[0].resource.as_deref(), Some("/dir/file.txt"));
        assert_eq!(header.lists[1].resource.as_deref(), Some("/dir/file.txt"));
        assert_eq!(tokens(&header), vec![token("a")]);
    }

    #[test]
    fn parse_if_with_etag() {
        let header = if_header(r#"</f> (["etag"]) (Not ["other"]) (<opaquelocktoken:a>)"#);
        assert_eq!(tokens(&header), vec![token("a")]);
    }

    #[test]
    fn parse_invalid_if() {
        assert!(IfHeader::parse("<not-a-list>").is_none());
        assert!(IfHeader::parse("(garbage)").is_none());
        assert!(IfHeader::parse("(<token>").is_none());
    }

    #[test]
    fn conflicts_exact_and_infinity() {
        let manager = LockManager::new();
        let lock = WebdavLock::new(
            "dir".to_string(),
            None,
            LockDepth::Infinity,
            DEFAULT_LOCK_TIMEOUT,
        );
        let lock_token = lock.token.clone();
        manager.insert(lock);

        assert_eq!(manager.conflicts("dir", None, false).len(), 1);
        assert_eq!(manager.conflicts("dir/file.txt", None, false).len(), 1);
        assert_eq!(manager.conflicts("dir2", None, false).len(), 0);
        assert_eq!(manager.conflicts("dir2/file.txt", None, false).len(), 0);

        let submitted = if_header(&format!("(<{lock_token}>)"));
        assert!(manager
            .conflicts("dir/file.txt", Some(&submitted), false)
            .is_empty());

        let wrong = if_header("(<opaquelocktoken:wrong>)");
        assert_eq!(
            manager.conflicts("dir/file.txt", Some(&wrong), false).len(),
            1
        );

        let unrelated = if_header(&format!("</other> (<{lock_token}>)"));
        assert_eq!(
            manager
                .conflicts("dir/file.txt", Some(&unrelated), false)
                .len(),
            1
        );
        let tagged_root = if_header(&format!("</dir> (<{lock_token}>)"));
        assert!(manager
            .conflicts("dir/file.txt", Some(&tagged_root), false)
            .is_empty());
        let tagged_uri = if_header(&format!("<http://localhost/dir/file.txt> (<{lock_token}>)"));
        assert!(manager
            .conflicts("dir/file.txt", Some(&tagged_uri), false)
            .is_empty());
    }

    #[test]
    fn depth_zero_does_not_cover_children() {
        let manager = LockManager::new();
        manager.insert(WebdavLock::new(
            "dir".to_string(),
            None,
            LockDepth::Zero,
            DEFAULT_LOCK_TIMEOUT,
        ));
        assert_eq!(manager.conflicts("dir", None, false).len(), 1);
        assert_eq!(manager.conflicts("dir/file.txt", None, false).len(), 0);
    }

    #[test]
    fn recursive_check_sees_descendant_locks() {
        let manager = LockManager::new();
        manager.insert(WebdavLock::new(
            "dir/file.txt".to_string(),
            None,
            LockDepth::Zero,
            DEFAULT_LOCK_TIMEOUT,
        ));
        assert_eq!(manager.conflicts("dir", None, false).len(), 0);
        assert_eq!(manager.conflicts("dir", None, true).len(), 1);
    }

    #[test]
    fn expired_locks_are_ignored() {
        let manager = LockManager::new();
        manager.insert(WebdavLock::new(
            "file.txt".to_string(),
            None,
            LockDepth::Zero,
            Duration::from_millis(1),
        ));
        std::thread::sleep(Duration::from_millis(10));
        assert_eq!(manager.conflicts("file.txt", None, false).len(), 0);
        assert!(manager.get("file.txt").is_none());
    }

    #[test]
    fn refresh_and_remove_require_the_token() {
        let manager = LockManager::new();
        let lock = WebdavLock::new(
            "file.txt".to_string(),
            Some("<D:href>owner</D:href>".to_string()),
            LockDepth::Zero,
            DEFAULT_LOCK_TIMEOUT,
        );
        let lock_token = lock.token.clone();
        manager.insert(lock);

        assert!(manager
            .refresh("file.txt", "opaquelocktoken:other", None)
            .is_none());
        assert!(manager
            .refresh("file.txt", &lock_token, Some(Duration::from_secs(60)))
            .is_some());
        assert!(!manager.remove("file.txt", "opaquelocktoken:other"));
        assert!(manager.remove("file.txt", &lock_token));
        assert!(manager.get("file.txt").is_none());
    }

    #[test]
    fn parse_timeout_header() {
        let mut headers = HeaderMap::new();
        assert!(parse_lock_timeout(&headers).is_none());
        headers.insert("timeout", HeaderValue::from_static("Second-120"));
        assert_eq!(parse_lock_timeout(&headers), Some(Duration::from_secs(120)));
        headers.insert("timeout", HeaderValue::from_static("Infinite"));
        assert_eq!(parse_lock_timeout(&headers), Some(MAX_LOCK_TIMEOUT));
        headers.insert("timeout", HeaderValue::from_static("Second-120, Infinite"));
        assert_eq!(parse_lock_timeout(&headers), Some(Duration::from_secs(120)));
    }
}
