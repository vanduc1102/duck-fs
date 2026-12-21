use super::digest::{
    create_nonce, to_headermap, validate_nonce, DIGEST_AUTH_TIMEOUT, NONCESTARTHASH, NONCE_LEN,
    REALM,
};
use super::path_resolve::could_alias;
#[cfg(unix)]
use super::path_resolve::{resolve_target_rel, ResolvedTarget};
use super::*;

#[test]
fn test_split_account_paths() {
    assert_eq!(
        split_account_paths("user:pass@/:rw"),
        Some(("user:pass", "/:rw"))
    );
    assert_eq!(
        split_account_paths("user:pass@@/:rw"),
        Some(("user:pass@", "/:rw"))
    );
    assert_eq!(
        split_account_paths("user:pass@1@/:rw"),
        Some(("user:pass@1", "/:rw"))
    );
}

#[test]
fn test_compact_split_rules() {
    assert_eq!(
        split_rules(&["user1:pass1@/:rw|user2:pass2@/:rw"]),
        ["user1:pass1@/:rw", "user2:pass2@/:rw"]
    );
    assert_eq!(
        split_rules(&["user1:pa|ss1@/:rw|user2:pa|ss2@/:rw"]),
        ["user1:pa|ss1@/:rw", "user2:pa|ss2@/:rw"]
    );
    assert_eq!(
        split_rules(&["user1:pa|ss1@/:rw|@/"]),
        ["user1:pa|ss1@/:rw", "@/"]
    );
}

#[tokio::test]
async fn test_access_paths() {
    let mut paths = AccessPaths::default();
    paths.add("/dir1", AccessPerm::ReadWrite);
    paths.add("/dir2/dir21", AccessPerm::ReadWrite);
    paths.add("/dir2/dir21/dir211", AccessPerm::ReadOnly);
    paths.add("/dir2/dir22", AccessPerm::ReadOnly);
    paths.add("/dir2/dir22/dir221", AccessPerm::ReadWrite);
    paths.add("/dir2/dir23/dir231", AccessPerm::ReadWrite);
    assert_eq!(
        paths.entry_paths(Path::new("/tmp")),
        [
            "/tmp/dir1",
            "/tmp/dir2/dir21",
            "/tmp/dir2/dir22",
            "/tmp/dir2/dir23/dir231",
        ]
        .iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>()
    );
    assert_eq!(
        paths
            .find("dir2", None)
            .await
            .map(|v| v.entry_paths(Path::new("/tmp/dir2"))),
        Some(
            [
                "/tmp/dir2/dir21",
                "/tmp/dir2/dir22",
                "/tmp/dir2/dir23/dir231"
            ]
            .iter()
            .map(PathBuf::from)
            .collect::<Vec<_>>()
        )
    );
    assert_eq!(
        paths.find("dir1/file", None).await,
        Some(AccessPaths::new(AccessPerm::ReadWrite))
    );
    assert_eq!(
        paths.find("dir2/dir21/file", None).await,
        Some(AccessPaths::new(AccessPerm::ReadWrite))
    );
    assert_eq!(
        paths.find("dir2/dir21/dir211/file", None).await,
        Some(AccessPaths::new(AccessPerm::ReadOnly))
    );
    assert_eq!(
        paths.find("dir2/dir22/file", None).await,
        Some(AccessPaths::new(AccessPerm::ReadOnly))
    );
    assert_eq!(
        paths.find("dir2/dir22/dir221/file", None).await,
        Some(AccessPaths::new(AccessPerm::ReadWrite))
    );
    assert_eq!(paths.find("dir2/dir23/file", None).await, None);
    assert_eq!(
        paths.find("dir2/dir23//dir231/file", None).await,
        Some(AccessPaths::new(AccessPerm::ReadWrite))
    );
}

#[tokio::test]
async fn test_has_stricter_descendant() {
    let mut paths = AccessPaths::default();
    paths.add("/", AccessPerm::ReadWrite);
    paths.add("/dir1", AccessPerm::ReadWrite);
    paths.add("/dir1/protected", AccessPerm::ReadOnly);
    paths.add("/dir1/open", AccessPerm::ReadWrite);
    paths.add("/dir2/deep/protected", AccessPerm::ReadOnly);

    let guarded = paths.guard("", &Method::DELETE, None).await.unwrap();
    // A stricter rule below a writable path must be found.
    assert!(guarded.has_stricter_descendant(AccessPerm::ReadWrite));

    let guarded = paths.guard("dir1", &Method::DELETE, None).await.unwrap();
    assert!(guarded.has_stricter_descendant(AccessPerm::ReadWrite));

    // Intermediate index-only nodes inherit the writable permission.
    let guarded = paths.guard("dir2", &Method::DELETE, None).await.unwrap();
    assert!(guarded.has_stricter_descendant(AccessPerm::ReadWrite));

    // Nothing stricter below a fully writable path.
    let guarded = paths
        .guard("dir1/open", &Method::DELETE, None)
        .await
        .unwrap();
    assert!(!guarded.has_stricter_descendant(AccessPerm::ReadWrite));

    // A path without configured rules has nothing to protect.
    let guarded = paths.guard("unknown", &Method::DELETE, None).await.unwrap();
    assert!(!guarded.has_stricter_descendant(AccessPerm::ReadWrite));

    // Read-only requests are not affected by read-only descendants.
    let guarded = paths.guard("dir1", &Method::GET, None).await.unwrap();
    assert!(!guarded.has_stricter_descendant(AccessPerm::ReadOnly));
}

#[tokio::test]
async fn test_entry_access() {
    let mut paths = AccessPaths::default();
    paths.add("/", AccessPerm::ReadWrite);
    paths.add("/dir1", AccessPerm::ReadOnly);
    paths.add("/dir2/protected", AccessPerm::ReadOnly);
    paths.add("/dir3/open", AccessPerm::ReadWrite);
    paths.add("/dir4", AccessPerm::ReadOnly);
    paths.add("/dir4/open", AccessPerm::ReadWrite);

    assert_eq!(
        paths.entry_access("dir1", &[], None).await,
        EntryAccess {
            perm: AccessPerm::ReadOnly,
            restricted: false
        }
    );
    // A writable directory with a read-only descendant cannot be removed.
    assert_eq!(
        paths.entry_access("dir2", &[], None).await,
        EntryAccess {
            perm: AccessPerm::ReadWrite,
            restricted: true
        }
    );
    // Intermediate index-only nodes inherit their parent's permission.
    assert_eq!(
        paths.entry_access("dir3", &[], None).await,
        EntryAccess {
            perm: AccessPerm::ReadWrite,
            restricted: false
        }
    );
    assert_eq!(
        paths.entry_access("unknown", &[], None).await,
        EntryAccess {
            perm: AccessPerm::ReadWrite,
            restricted: false
        }
    );

    // Direct children resolve from the guarded node, including a writable
    // child below a read-only parent.
    let guarded = paths.guard("dir2", &Method::GET, None).await.unwrap();
    assert_eq!(
        guarded.entry_access("protected", &["dir2"], None).await,
        EntryAccess {
            perm: AccessPerm::ReadOnly,
            restricted: false
        }
    );
    let guarded = paths.guard("dir4", &Method::GET, None).await.unwrap();
    assert_eq!(
        guarded.entry_access("open", &["dir4"], None).await,
        EntryAccess {
            perm: AccessPerm::ReadWrite,
            restricted: false
        }
    );
}

#[cfg(unix)]
#[tokio::test]
async fn test_resolve_target_rel() {
    use assert_fs::prelude::*;
    use std::os::unix::fs::symlink;

    let dir = assert_fs::TempDir::new().unwrap();
    dir.child("public/locked/secret.txt")
        .write_str("x")
        .unwrap();
    dir.child("private/secret.txt").write_str("x").unwrap();
    dir.child("deep/inner").create_dir_all().unwrap();
    let outside = assert_fs::TempDir::new().unwrap();
    outside.child("secret.txt").write_str("x").unwrap();
    symlink("locked", dir.path().join("public/linkdir")).unwrap();
    symlink("locked/secret.txt", dir.path().join("public/linkfile")).unwrap();
    symlink("locked/notyet.txt", dir.path().join("public/dangling")).unwrap();
    symlink("../private/secret.txt", dir.path().join("public/inside")).unwrap();
    symlink(outside.path(), dir.path().join("public/escape")).unwrap();
    // A dangling link whose target text traverses another link must resolve
    // through that link instead of falling back to the link text.
    symlink("../private", dir.path().join("public/aliasdir")).unwrap();
    symlink(
        "aliasdir/notyet.txt",
        dir.path().join("public/deep-dangling"),
    )
    .unwrap();
    symlink(
        "escape/notyet.txt",
        dir.path().join("public/escape-dangling"),
    )
    .unwrap();
    // `..` after a link is resolved against the link's target, not against
    // the link text.
    symlink("../deep/inner", dir.path().join("public/to-deep")).unwrap();
    symlink(
        "to-deep/../missing.txt",
        dir.path().join("public/dotdot-dangling"),
    )
    .unwrap();
    // A link loop cannot be resolved and must not be authorized.
    symlink("loop-b", dir.path().join("public/loop-a")).unwrap();
    symlink("loop-a", dir.path().join("public/loop-b")).unwrap();
    let root = tokio::fs::canonicalize(dir.path()).await.unwrap();

    let cases = [
        (
            "public/linkdir",
            ResolvedTarget::Inside("public/locked".into()),
        ),
        (
            "public/linkfile",
            ResolvedTarget::Inside("public/locked/secret.txt".into()),
        ),
        (
            "public/dangling",
            ResolvedTarget::Inside("public/locked/notyet.txt".into()),
        ),
        (
            "public/deep-dangling",
            ResolvedTarget::Inside("private/notyet.txt".into()),
        ),
        (
            "public/dotdot-dangling",
            ResolvedTarget::Inside("deep/missing.txt".into()),
        ),
        ("public/escape-dangling", ResolvedTarget::Outside),
        (
            "public/inside",
            ResolvedTarget::Inside("private/secret.txt".into()),
        ),
        (
            "public/new.txt",
            ResolvedTarget::Inside("public/new.txt".into()),
        ),
        (
            "public/missing/deep.txt",
            ResolvedTarget::Inside("public/missing/deep.txt".into()),
        ),
        ("public/escape", ResolvedTarget::Outside),
        ("public/loop-a", ResolvedTarget::Unresolved),
    ];
    for (path, expected) in cases {
        assert_eq!(resolve_target_rel(path, &root).await, expected, "{path}");
    }
}

#[test]
fn test_could_alias() {
    // case variants and alias-shaped names need the filesystem to decide
    assert!(could_alias("TEST.TXT", "test.txt"));
    assert!(could_alias("Dir1", "dir1"));
    assert!(could_alias("test.txt::$DATA", "test.txt"));
    assert!(could_alias("test.txt.", "test.txt"));
    assert!(could_alias("test.txt ", "test.txt"));
    assert!(could_alias("SUPERS~1", "supersecretstorage"));
    assert!(could_alias("supersecretstorage", "SUPERS~1"));
    assert!(could_alias("café", "cafe\u{301}"));
    // plain ASCII names that differ by more than case never alias
    assert!(!could_alias("other.txt", "test.txt"));
    assert!(!could_alias("test.txt.bak", "test.txt"));
}

#[tokio::test]
async fn test_find_alias() {
    use assert_fs::prelude::*;
    let dir = assert_fs::TempDir::new().unwrap();
    dir.child("dir1/test.txt").write_str("x").unwrap();
    dir.child("dir1/other.txt").write_str("x").unwrap();
    dir.child("Protected/file.txt").write_str("x").unwrap();

    let mut paths = AccessPaths::default();
    paths.add("/", AccessPerm::ReadWrite);
    paths.add("/dir1/test.txt", AccessPerm::ReadOnly);
    paths.add("/Protected", AccessPerm::ReadOnly);

    let root = Some(dir.path());
    // exact spellings
    assert_eq!(
        paths.find("dir1/test.txt", root).await,
        Some(AccessPaths::new(AccessPerm::ReadOnly))
    );
    // an unrelated sibling still inherits the parent permission
    assert_eq!(
        paths.find("dir1/other.txt", root).await,
        Some(AccessPaths::new(AccessPerm::ReadWrite))
    );

    // an alias of a configured name resolves to the configured rule when the
    // backing filesystem itself folds the names together
    let folds_case = dir.path().join("DIR1").is_dir();
    let protected = if folds_case {
        Some(AccessPaths::new(AccessPerm::ReadOnly))
    } else {
        Some(AccessPaths::new(AccessPerm::ReadWrite))
    };
    assert_eq!(paths.find("dir1/TEST.TXT", root).await, protected);
    assert_eq!(paths.find("DIR1/test.txt", root).await, protected);
    assert_eq!(paths.find("PROTECTED/file.txt", root).await, protected);
}

#[test]
fn test_to_headermap() {
    let map = to_headermap(br#"username="user", realm="DUCK-FS", nonce="abc""#).unwrap();
    assert_eq!(map.get(b"username".as_ref()), Some(&b"user".as_ref()));
    assert_eq!(map.get(b"realm".as_ref()), Some(&b"DUCK-FS".as_ref()));
    assert_eq!(map.get(b"nonce".as_ref()), Some(&b"abc".as_ref()));
}

#[test]
fn test_to_headermap_malformed_no_panic() {
    for header in [
        &b"a=\""[..],
        b"a==,",
        b"a=",
        b"=,",
        b"a=\"b",
        b"a=\"\"",
        b"a=\"b\",",
        b"a=\"b\" , c",
        b" , =, \"",
        b"",
        b",",
        b"\"",
    ] {
        // must not panic; the caller treats Err as invalid credentials
        let _ = to_headermap(header);
    }
}

#[test]
fn test_validate_nonce_no_panic() {
    // a multi-byte UTF-8 char straddling the byte-8 boundary must not panic
    let mut nonce = b"0000000".to_vec();
    nonce.extend_from_slice("é".as_bytes());
    nonce.extend_from_slice(&[b'A'; NONCE_LEN - 9]);
    assert_eq!(nonce.len(), NONCE_LEN);
    assert!(validate_nonce(&nonce).is_err());

    assert!(validate_nonce(b"short").is_err());
    assert!(validate_nonce(&[0xff; NONCE_LEN]).is_err());

    // a freshly created nonce still validates
    let nonce = create_nonce().unwrap();
    assert!(matches!(validate_nonce(nonce.as_bytes()), Ok(true)));

    // nonces minted back to back must differ, even within the same second
    assert_ne!(nonce, create_nonce().unwrap());
}

/// Mint a valid nonce whose timestamp is `offset` seconds in the past.
/// Tests use distinct offsets so they do not share replay state.
fn nonce_with_offset(offset: u32) -> String {
    let secs = (unix_now().as_secs() as u32).saturating_sub(offset);
    let random = offset as u64 + 1;
    let mut h = NONCESTARTHASH.clone();
    h.consume(secs.to_be_bytes());
    h.consume(random.to_be_bytes());
    let n = format!("{:08x}{:016x}{:032x}", secs, random, h.finalize());
    n[..NONCE_LEN].to_string()
}

fn digest_authorization(user: &str, pass: &str, nonce: &str, uri: &str, nc: &str) -> HeaderValue {
    let mut ha1 = Context::new();
    ha1.consume(format!("{user}:{REALM}:{pass}").as_bytes());
    let ha1 = format!("{:x}", ha1.finalize());
    let mut ha2 = Context::new();
    ha2.consume(b"GET:");
    ha2.consume(uri.as_bytes());
    let ha2 = format!("{:x}", ha2.finalize());
    let cnonce = "0123456789abcdef";
    let mut resp = Context::new();
    resp.consume(ha1.as_bytes());
    resp.consume(b":");
    resp.consume(nonce.as_bytes());
    resp.consume(b":");
    resp.consume(nc.as_bytes());
    resp.consume(b":");
    resp.consume(cnonce.as_bytes());
    resp.consume(b":auth:");
    resp.consume(ha2.as_bytes());
    let response = format!("{:x}", resp.finalize());
    HeaderValue::from_str(&format!(
            "Digest username=\"{user}\", realm=\"{REALM}\", nonce=\"{nonce}\", uri=\"{uri}\", response=\"{response}\", qop=auth, nc={nc}, cnonce=\"{cnonce}\""
        ))
        .unwrap()
}

#[test]
fn test_digest_binds_uri_to_request_target() {
    let user = "uri-user";
    let nonce = nonce_with_offset(10);
    let auth = digest_authorization(user, "pass", &nonce, "/public/hello.txt", "00000001");
    assert_eq!(
        check_auth(&auth, "GET", "/public/hello.txt", user, "pass"),
        AuthResult::Valid
    );
    // the same header must not authenticate a different resource
    assert_eq!(
        check_auth(&auth, "GET", "/private/secret.txt", user, "pass"),
        AuthResult::Invalid
    );
}

#[test]
fn test_digest_binds_query_to_request_target() {
    let user = "query-user";
    let nonce = nonce_with_offset(20);
    let auth = digest_authorization(user, "pass", &nonce, "/dir/?simple", "00000001");
    assert_eq!(
        check_auth(&auth, "GET", "/dir/?simple", user, "pass"),
        AuthResult::Valid
    );
    // query flags such as ?zip must be covered by the digest too
    assert_eq!(
        check_auth(&auth, "GET", "/dir/?zip", user, "pass"),
        AuthResult::Invalid
    );
}

#[test]
fn test_digest_replay_is_rejected() {
    let user = "replay-user";
    let nonce = nonce_with_offset(30);
    let auth = digest_authorization(user, "pass", &nonce, "/file.txt", "00000001");
    assert_eq!(
        check_auth(&auth, "GET", "/file.txt", user, "pass"),
        AuthResult::Valid
    );
    // replaying the exact same header must fail
    assert_eq!(
        check_auth(&auth, "GET", "/file.txt", user, "pass"),
        AuthResult::Invalid
    );
    // a higher nonce count is accepted
    let next = digest_authorization(user, "pass", &nonce, "/file.txt", "00000002");
    assert_eq!(
        check_auth(&next, "GET", "/file.txt", user, "pass"),
        AuthResult::Valid
    );
    // and going backwards is a replay
    let older = digest_authorization(user, "pass", &nonce, "/file.txt", "00000001");
    assert_eq!(
        check_auth(&older, "GET", "/file.txt", user, "pass"),
        AuthResult::Invalid
    );
    // malformed / non-8-digit counts are rejected
    let malformed = digest_authorization(user, "pass", &nonce, "/file.txt", "000003");
    assert_eq!(
        check_auth(&malformed, "GET", "/file.txt", user, "pass"),
        AuthResult::Invalid
    );
}

#[test]
fn test_digest_nonce_count_is_per_user() {
    let nonce = nonce_with_offset(40);
    let alice = digest_authorization("alice", "pass", &nonce, "/file.txt", "00000001");
    let bob = digest_authorization("bob", "pass", &nonce, "/file.txt", "00000001");
    assert_eq!(
        check_auth(&alice, "GET", "/file.txt", "alice", "pass"),
        AuthResult::Valid
    );
    assert_eq!(
        check_auth(&bob, "GET", "/file.txt", "bob", "pass"),
        AuthResult::Valid
    );
}

#[test]
fn test_digest_expired_nonce_is_stale() {
    let user = "stale-user";
    let nonce = nonce_with_offset(DIGEST_AUTH_TIMEOUT + 60);
    let auth = digest_authorization(user, "pass", &nonce, "/file.txt", "00000001");
    assert_eq!(
        check_auth(&auth, "GET", "/file.txt", user, "pass"),
        AuthResult::Stale
    );

    // Only a valid digest gets the stale hint.
    let wrong_pass = digest_authorization(user, "wrong", &nonce, "/file.txt", "00000001");
    assert_eq!(
        check_auth(&wrong_pass, "GET", "/file.txt", user, "pass"),
        AuthResult::Invalid
    );
    let wrong_uri = digest_authorization(user, "pass", &nonce, "/other.txt", "00000001");
    assert_eq!(
        check_auth(&wrong_uri, "GET", "/file.txt", user, "pass"),
        AuthResult::Invalid
    );

    // A forged nonce must never be reported as stale.
    let mut tampered = nonce.into_bytes();
    let last = tampered.last_mut().unwrap();
    *last = if *last == b'0' { b'1' } else { b'0' };
    let tampered = std::str::from_utf8(&tampered).unwrap().to_string();
    let forged = digest_authorization(user, "pass", &tampered, "/file.txt", "00000001");
    assert_eq!(
        check_auth(&forged, "GET", "/file.txt", user, "pass"),
        AuthResult::Invalid
    );
}

#[test]
fn test_www_authenticate_stale_flag() {
    let args = Args::default();

    let mut res = Response::default();
    www_authenticate(&mut res, &args, true).unwrap();
    let challenges: Vec<&str> = res
        .headers()
        .get_all(WWW_AUTHENTICATE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    assert!(challenges.iter().any(|v| v.contains("stale=true")));

    let mut res = Response::default();
    www_authenticate(&mut res, &args, false).unwrap();
    let challenges: Vec<&str> = res
        .headers()
        .get_all(WWW_AUTHENTICATE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    assert!(challenges.iter().all(|v| !v.contains("stale=true")));
}
