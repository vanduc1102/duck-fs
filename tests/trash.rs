mod fixtures;
mod utils;

use fixtures::{server, Error, TestServer};
use reqwest::StatusCode;
use rstest::rstest;
use serde_json::Value;

fn trash_url(server: &TestServer) -> String {
    format!("{}__duck-fs__/trash", server.url())
}

fn delete(
    client: &reqwest::blocking::Client,
    server: &TestServer,
    path: &str,
) -> Result<reqwest::blocking::Response, Error> {
    Ok(client
        .delete(format!("{}{}", server.url(), path.trim_start_matches('/')))
        .send()?)
}

fn list(client: &reqwest::blocking::Client, server: &TestServer) -> Result<Vec<Value>, Error> {
    let resp = client.get(trash_url(server)).send()?;
    assert_eq!(resp.status(), StatusCode::OK);
    Ok(serde_json::from_str(&resp.text()?)?)
}

fn list_auth(
    client: &reqwest::blocking::Client,
    server: &TestServer,
    user: &str,
    pass: &str,
) -> Result<Vec<Value>, Error> {
    let resp = client
        .get(trash_url(server))
        .basic_auth(user, Some(pass))
        .send()?;
    assert_eq!(resp.status(), StatusCode::OK, "list as {user}");
    Ok(serde_json::from_str(&resp.text()?)?)
}

fn restore(
    client: &reqwest::blocking::Client,
    server: &TestServer,
    id: &str,
) -> Result<reqwest::blocking::Response, Error> {
    Ok(client
        .post(format!("{}/{id}/restore", trash_url(server)))
        .send()?)
}

fn restore_auth(
    client: &reqwest::blocking::Client,
    server: &TestServer,
    id: &str,
    user: &str,
    pass: &str,
) -> Result<reqwest::blocking::Response, Error> {
    Ok(client
        .post(format!("{}/{id}/restore", trash_url(server)))
        .basic_auth(user, Some(pass))
        .send()?)
}

fn entry_id(entries: &[Value]) -> String {
    entries[0]["id"]
        .as_str()
        .expect("trash entry id")
        .to_string()
}

fn error_code(resp: &reqwest::blocking::Response) -> String {
    resp.headers()
        .get("x-duck-fs-error-code")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string()
}

#[rstest]
fn trash_delete_then_restore(#[with(&["-A", "--trash"])] server: TestServer) -> Result<(), Error> {
    let client = reqwest::blocking::Client::new();
    let resp = delete(&client, &server, "/test.txt")?;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert!(!server.path().join("test.txt").exists());

    let entries = list(&client, &server)?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["path"], "/test.txt");
    assert_eq!(entries[0]["kind"], "file");
    assert_eq!(entries[0]["user"], Value::Null);
    assert_eq!(entries[0]["can_restore"], true);
    let id = entry_id(&entries);

    let resp = restore(&client, &server, &id)?;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        std::fs::read_to_string(server.path().join("test.txt"))?,
        "This is test.txt"
    );
    assert!(list(&client, &server)?.is_empty());
    Ok(())
}

#[rstest]
fn trash_delete_dir_then_restore(
    #[with(&["-A", "--trash"])] server: TestServer,
) -> Result<(), Error> {
    let client = reqwest::blocking::Client::new();
    let resp = delete(&client, &server, "/dir1")?;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert!(!server.path().join("dir1").exists());

    let entries = list(&client, &server)?;
    assert_eq!(entries[0]["path"], "/dir1");
    assert_eq!(entries[0]["kind"], "dir");
    let id = entry_id(&entries);

    let resp = restore(&client, &server, &id)?;
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(server.path().join("dir1/test.txt").exists());
    assert!(list(&client, &server)?.is_empty());
    Ok(())
}

#[rstest]
fn trash_restore_refuses_occupied(
    #[with(&["-A", "--trash"])] server: TestServer,
) -> Result<(), Error> {
    let client = reqwest::blocking::Client::new();
    delete(&client, &server, "/test.txt")?;
    let id = entry_id(&list(&client, &server)?);
    std::fs::write(server.path().join("test.txt"), "new content")?;

    let resp = restore(&client, &server, &id)?;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    assert_eq!(error_code(&resp), "trash-occupied");
    assert_eq!(
        std::fs::read_to_string(server.path().join("test.txt"))?,
        "new content"
    );
    assert_eq!(list(&client, &server)?.len(), 1);
    Ok(())
}

#[rstest]
fn trash_purge_one(#[with(&["-A", "--trash"])] server: TestServer) -> Result<(), Error> {
    let client = reqwest::blocking::Client::new();
    delete(&client, &server, "/test.txt")?;
    let id = entry_id(&list(&client, &server)?);

    let resp = client
        .delete(format!("{}/{id}", trash_url(&server)))
        .send()?;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert!(list(&client, &server)?.is_empty());
    assert!(!server.path().join("test.txt").exists());
    Ok(())
}

#[rstest]
fn trash_empty(#[with(&["-A", "--trash"])] server: TestServer) -> Result<(), Error> {
    let client = reqwest::blocking::Client::new();
    delete(&client, &server, "/test.txt")?;
    delete(&client, &server, "/dir1")?;
    assert_eq!(list(&client, &server)?.len(), 2);

    let resp = client.delete(trash_url(&server)).send()?;
    assert_eq!(resp.status(), StatusCode::OK);
    let result: Value = serde_json::from_str(&resp.text()?)?;
    assert_eq!(result["deleted"], 2);
    assert!(list(&client, &server)?.is_empty());
    assert!(!server.path().join("test.txt").exists());
    assert!(!server.path().join("dir1").exists());
    Ok(())
}

#[rstest]
fn trash_disabled_keeps_hard_delete(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let client = reqwest::blocking::Client::new();
    let resp = delete(&client, &server, "/test.txt")?;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert!(!server.path().join("test.txt").exists());

    let resp = client.get(trash_url(&server)).send()?;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert_eq!(error_code(&resp), "trash-disabled");
    assert!(!server.path().join("__duck-fs__").exists());
    Ok(())
}

#[rstest]
fn trash_internal_path_not_served(
    #[with(&["-A", "--trash"])] server: TestServer,
) -> Result<(), Error> {
    let client = reqwest::blocking::Client::new();
    delete(&client, &server, "/test.txt")?;
    assert!(server.path().join("__duck-fs__/.trash").is_dir());

    for path in [
        "__duck-fs__/",
        "__duck-fs__/.trash",
        "__duck-fs__/.trash/",
        "__duck-fs__/.trash/manifest.json",
    ] {
        let resp = client.get(format!("{}{path}", server.url())).send()?;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND, "GET {path}");
    }

    let resp = client
        .put(format!("{}__duck-fs__/.trash/new", server.url()))
        .body("x")
        .send()?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let resp = client
        .delete(format!("{}__duck-fs__/.trash", server.url()))
        .send()?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // WebDAV copy/move destinations cannot enter the reserved namespace.
    let resp = client
        .request(
            reqwest::Method::from_bytes(b"COPY")?,
            format!("{}index.html", server.url()),
        )
        .header(
            "Destination",
            format!("{}__duck-fs__/.trash/x", server.url()),
        )
        .send()?;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&resp), "invalid-destination");

    // Background tasks cannot target it either.
    let body = serde_json::json!({
        "action": "copy",
        "source": "/index.html",
        "destination": "/__duck-fs__/.trash/x",
    });
    let resp = client
        .post(format!("{}__duck-fs__/tasks", server.url()))
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()?;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(error_code(&resp), "invalid-destination");

    // The reserved directory is also hidden from listings and search.
    let resp = client.get(format!("{}?json", server.url())).send()?;
    let data: Value = serde_json::from_str(&resp.text()?)?;
    let names: Vec<&str> = data["paths"]
        .as_array()
        .expect("paths")
        .iter()
        .filter_map(|item| item["name"].as_str())
        .collect();
    assert!(!names.contains(&"__duck-fs__"));

    let resp = client
        .get(format!("{}?q=payload&json", server.url()))
        .send()?;
    let data: Value = serde_json::from_str(&resp.text()?)?;
    assert!(data["paths"].as_array().expect("paths").is_empty());
    Ok(())
}

#[rstest]
fn trash_owner_isolation(
    #[with(&[
        "-A",
        "--trash",
        "-a",
        "alice:pass1@/:rw",
        "-a",
        "bob:pass2@/:rw"
    ])]
    server: TestServer,
) -> Result<(), Error> {
    let alice = reqwest::blocking::Client::new();
    let bob = reqwest::blocking::Client::new();
    let resp = alice
        .delete(format!("{}test.txt", server.url()))
        .basic_auth("alice", Some("pass1"))
        .send()?;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    let alice_entries = list_auth(&alice, &server, "alice", "pass1")?;
    assert_eq!(alice_entries.len(), 1);
    let id = entry_id(&alice_entries);
    let bob_entries = list_auth(&bob, &server, "bob", "pass2")?;
    assert!(bob_entries.is_empty());

    let resp = restore_auth(&bob, &server, &id, "bob", "pass2")?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(error_code(&resp), "trash-not-found");
    let resp = bob
        .delete(format!("{}/{id}", trash_url(&server)))
        .basic_auth("bob", Some("pass2"))
        .send()?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    let resp = restore_auth(&alice, &server, &id, "alice", "pass1")?;
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(server.path().join("test.txt").exists());
    Ok(())
}

#[rstest]
fn trash_api_requires_auth(
    #[with(&["-A", "-a", "user:pass@/:rw"])] server: TestServer,
) -> Result<(), Error> {
    let resp = reqwest::blocking::get(trash_url(&server))?;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    Ok(())
}

#[cfg(unix)]
#[rstest]
fn trash_restore_refused_without_write_access(
    #[with(&["-A", "--trash", "-a", "user:pass@/:rw,/protected:ro"])] server: TestServer,
) -> Result<(), Error> {
    let client = reqwest::blocking::Client::new();
    let resp = client
        .delete(format!("{}dir1/test.txt", server.url()))
        .basic_auth("user", Some("pass"))
        .send()?;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Swap the original directory for a link to a read-only target, so the
    // stored path no longer grants write access.
    std::fs::remove_dir_all(server.path().join("dir1"))?;
    std::fs::create_dir_all(server.path().join("protected"))?;
    std::os::unix::fs::symlink("protected", server.path().join("dir1"))?;

    let entries = list_auth(&client, &server, "user", "pass")?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["can_restore"], false);
    let id = entry_id(&entries);

    let resp = client
        .post(format!("{}/{id}/restore", trash_url(&server)))
        .basic_auth("user", Some("pass"))
        .send()?;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert!(!server.path().join("protected/test.txt").exists());
    Ok(())
}

#[rstest]
fn trash_delete_keeps_readonly_descendant_check(
    #[with(&["-A", "--trash", "-a", "user:pass@/:rw,/dir1/sub:ro"])] server: TestServer,
) -> Result<(), Error> {
    let client = reqwest::blocking::Client::new();
    std::fs::create_dir_all(server.path().join("dir1/sub"))?;
    std::fs::write(server.path().join("dir1/sub/keep.txt"), "keep")?;

    let resp = client
        .delete(format!("{}dir1", server.url()))
        .basic_auth("user", Some("pass"))
        .send()?;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert_eq!(error_code(&resp), "readonly-descendant");
    assert!(server.path().join("dir1/sub/keep.txt").exists());

    let entries = list_auth(&client, &server, "user", "pass")?;
    assert!(entries.is_empty());
    Ok(())
}

#[rstest]
fn trash_cleanup_still_hard_deletes(
    #[with(&["-A", "--trash"])] server: TestServer,
) -> Result<(), Error> {
    let client = reqwest::blocking::Client::new();
    std::fs::write(server.path().join(".DS_Store"), "junk")?;
    let resp = client
        .post(format!("{}?cleanup=macos", server.url()))
        .send()?;
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(!server.path().join(".DS_Store").exists());
    assert!(list(&client, &server)?.is_empty());
    Ok(())
}

#[rstest]
fn trash_hidden_even_without_entries(
    #[with(&["-A", "--trash"])] server: TestServer,
) -> Result<(), Error> {
    std::fs::create_dir_all(server.path().join("__duck-fs__/manual"))?;
    std::fs::write(
        server.path().join("__duck-fs__/manual/secret.txt"),
        "secret",
    )?;
    let resp = reqwest::blocking::get(format!("{}?json", server.url()))?;
    let data: Value = serde_json::from_str(&resp.text()?)?;
    assert!(data["paths"]
        .as_array()
        .expect("paths")
        .iter()
        .all(|item| item["name"].as_str() != Some("__duck-fs__")));
    let resp = reqwest::blocking::get(format!("{}__duck-fs__/manual/secret.txt", server.url()))?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    Ok(())
}
