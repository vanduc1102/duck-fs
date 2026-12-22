mod fixtures;
mod utils;

use chrono::{DateTime, Duration};
use fixtures::{server, Error, TestServer, FILES};
use reqwest::header::{ETAG, IF_MATCH, IF_NONE_MATCH, IF_UNMODIFIED_SINCE, LAST_MODIFIED};
use rstest::rstest;
use xml::escape::escape_str_pcdata;

fn file_etag(server: &TestServer, name: &str) -> Result<String, Error> {
    let resp = fetch!(b"HEAD", format!("{}{}", server.url(), name)).send()?;
    Ok(resp
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .expect("Received no valid etag header")
        .to_owned())
}

fn file_last_modified(server: &TestServer, name: &str) -> Result<String, Error> {
    let resp = fetch!(b"HEAD", format!("{}{}", server.url(), name)).send()?;
    Ok(resp
        .headers()
        .get(LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .expect("Received no valid last modified header")
        .to_owned())
}

#[rstest]
fn propfind_dir(server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPFIND", format!("{}dir1", server.url())).send()?;
    assert_eq!(resp.status(), 207);
    let body = resp.text()?;
    assert!(body.contains("<D:href>/dir1/</D:href>"));
    assert!(body.contains("<D:displayname>dir1</D:displayname>"));
    for f in FILES {
        assert!(body.contains(&format!("<D:href>/dir1/{}</D:href>", utils::encode_uri(f))));
        assert!(body.contains(&format!(
            "<D:displayname>{}</D:displayname>",
            escape_str_pcdata(f)
        )));
    }
    Ok(())
}

#[rstest]
fn propfind_dir_depth0(server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPFIND", format!("{}dir1", server.url()))
        .header("depth", "0")
        .send()?;
    assert_eq!(resp.status(), 207);
    let body = resp.text()?;
    assert!(body.contains("<D:href>/dir1/</D:href>"));
    assert!(body.contains("<D:displayname>dir1</D:displayname>"));
    assert_eq!(
        body.lines()
            .filter(|v| *v == "<D:status>HTTP/1.1 200 OK</D:status>")
            .count(),
        1
    );
    Ok(())
}

#[rstest]
fn propfind_dir_depth2(server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPFIND", format!("{}dir1", server.url()))
        .header("depth", "2")
        .send()?;
    assert_eq!(resp.status(), 400);
    let body = resp.text()?;
    assert_eq!(body, "Invalid depth: only 0 and 1 are allowed.");
    Ok(())
}

#[rstest]
fn propfind_dir_depth_infinity(server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPFIND", format!("{}dir1", server.url()))
        .header("depth", "infinity")
        .send()?;
    assert_eq!(resp.status(), 403);
    assert_eq!(
        resp.headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok()),
        Some("application/xml; charset=utf-8")
    );
    let body = resp.text()?;
    assert!(body.contains("<D:propfind-finite-depth/>"));
    Ok(())
}

#[rstest]
fn propfind_404(server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPFIND", format!("{}404", server.url())).send()?;
    assert_eq!(resp.status(), 404);
    Ok(())
}

#[rstest]
fn propfind_double_slash(server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPFIND", server.url()).send()?;
    assert_eq!(resp.status(), 207);
    Ok(())
}

#[rstest]
fn propfind_file(server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPFIND", format!("{}test.html", server.url())).send()?;
    assert_eq!(resp.status(), 207);
    let body = resp.text()?;
    assert!(body.contains("<D:href>/test.html</D:href>"));
    assert!(body.contains("<D:displayname>test.html</D:displayname>"));
    assert_eq!(
        body.lines()
            .filter(|v| *v == "<D:status>HTTP/1.1 200 OK</D:status>")
            .count(),
        1
    );
    Ok(())
}

#[rstest]
fn propfind_file_getetag(server: TestServer) -> Result<(), Error> {
    let etag = file_etag(&server, "test.html")?;
    let resp = fetch!(b"PROPFIND", format!("{}test.html", server.url()))
        .header("depth", "0")
        .send()?;
    assert_eq!(resp.status(), 207);
    let body = resp.text()?;
    assert!(body.contains(&format!("<D:getetag>{etag}</D:getetag>")));
    Ok(())
}

#[rstest]
fn propfind_dir_getetag(server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPFIND", format!("{}dir1", server.url())).send()?;
    assert_eq!(resp.status(), 207);
    let body = resp.text()?;

    for name in ["dir1/test.txt", "dir1/test.html", "dir1/index.html"] {
        let etag = file_etag(&server, name)?;
        assert!(
            body.contains(&format!("<D:getetag>{etag}</D:getetag>")),
            "missing getetag for {name}"
        );
    }
    Ok(())
}

#[rstest]
fn propfind_getetag_if_match(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPFIND", format!("{}test.txt", server.url()))
        .header("depth", "0")
        .send()?;
    assert_eq!(resp.status(), 207);
    let body = resp.text()?;
    let etag = body
        .split("<D:getetag>")
        .nth(1)
        .and_then(|v| v.split("</D:getetag>").next())
        .expect("PROPFIND response has no getetag");

    let resp = fetch!(b"PUT", format!("{}test.txt", server.url()))
        .header(IF_MATCH, etag)
        .body("changed")
        .send()?;
    assert_eq!(resp.status(), 201);

    let new_etag = file_etag(&server, "test.txt")?;
    assert_ne!(etag, new_etag.as_str());
    Ok(())
}

#[rstest]
fn proppatch_file(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPPATCH", format!("{}test.html", server.url())).send()?;
    assert_eq!(resp.status(), 207);
    let body = resp.text()?;
    assert!(body.contains("<D:href>/test.html</D:href>"));
    Ok(())
}

#[rstest]
fn proppatch_404(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPPATCH", format!("{}404", server.url())).send()?;
    assert_eq!(resp.status(), 404);
    Ok(())
}

#[rstest]
fn mkcol_dir(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"MKCOL", format!("{}newdir", server.url())).send()?;
    assert_eq!(resp.status(), 201);
    Ok(())
}

#[rstest]
fn mkcol_not_allow_upload(server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"MKCOL", format!("{}newdir", server.url())).send()?;
    assert_eq!(resp.status(), 403);
    Ok(())
}

#[rstest]
fn mkcol_already_exists(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"MKCOL", format!("{}dir1", server.url())).send()?;
    assert_eq!(resp.status(), 405);
    Ok(())
}

#[rstest]
fn copy_file(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let new_url = format!("{}test2.html", server.url());
    let resp = fetch!(b"COPY", format!("{}test.html", server.url()))
        .header("Destination", &new_url)
        .send()?;
    assert_eq!(resp.status(), 204);
    let resp = reqwest::blocking::get(new_url)?;
    assert_eq!(resp.status(), 200);
    Ok(())
}

#[rstest]
fn copy_not_allow_upload(server: TestServer) -> Result<(), Error> {
    let new_url = format!("{}test2.html", server.url());
    let resp = fetch!(b"COPY", format!("{}test.html", server.url()))
        .header("Destination", &new_url)
        .send()?;
    assert_eq!(resp.status(), 403);
    Ok(())
}

#[rstest]
fn copy_no_overwrite_without_delete(
    #[with(&["--allow-upload"])] server: TestServer,
) -> Result<(), Error> {
    let dest_url = format!("{}test.html", server.url());
    let resp = fetch!(b"COPY", format!("{}test.txt", server.url()))
        .header("Destination", &dest_url)
        .send()?;
    assert_eq!(resp.status(), 403);
    let resp = reqwest::blocking::get(dest_url)?;
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text()?, "This is test.html");
    Ok(())
}

#[rstest]
fn copy_overwrite_false(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let dest_url = format!("{}test.html", server.url());
    let resp = fetch!(b"COPY", format!("{}test.txt", server.url()))
        .header("Destination", &dest_url)
        .header("Overwrite", "F")
        .send()?;
    assert_eq!(resp.status(), 412);
    let resp = reqwest::blocking::get(dest_url)?;
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text()?, "This is test.html");
    Ok(())
}

#[rstest]
fn copy_file_404(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let new_url = format!("{}test2.html", server.url());
    let resp = fetch!(b"COPY", format!("{}404", server.url()))
        .header("Destination", &new_url)
        .send()?;
    assert_eq!(resp.status(), 404);
    Ok(())
}

#[rstest]
fn copy_dir(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let dest_url = format!("{}dir1-copy", server.url());
    let resp = fetch!(b"COPY", format!("{}dir1", server.url()))
        .header("Destination", &dest_url)
        .header("Depth", "infinity")
        .send()?;
    assert_eq!(resp.status(), 204);

    let resp = reqwest::blocking::get(format!("{dest_url}/test.txt"))?;
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text()?, "This is dir1/test.txt");
    assert!(server.path().join("dir1-copy/index.html").exists());
    // The source collection is left untouched.
    assert!(server.path().join("dir1/test.txt").exists());
    Ok(())
}

#[rstest]
fn copy_dir_depth0(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"COPY", format!("{}dir1", server.url()))
        .header("Destination", format!("{}dir1-copy", server.url()))
        .header("Depth", "0")
        .send()?;
    assert_eq!(resp.status(), 204);

    let entries = std::fs::read_dir(server.path().join("dir1-copy"))?.count();
    assert_eq!(entries, 0);
    assert!(server.path().join("dir1/test.txt").exists());
    Ok(())
}

#[rstest]
fn copy_dir_invalid_depth(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"COPY", format!("{}dir1", server.url()))
        .header("Destination", format!("{}dir1-copy", server.url()))
        .header("Depth", "1")
        .send()?;
    assert_eq!(resp.status(), 400);
    assert!(!server.path().join("dir1-copy").exists());
    Ok(())
}

#[rstest]
fn copy_dir_overwrite_false(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    std::fs::create_dir_all(server.path().join("dir1-copy"))?;
    std::fs::write(server.path().join("dir1-copy/keep.txt"), "keep")?;

    let resp = fetch!(b"COPY", format!("{}dir1", server.url()))
        .header("Destination", format!("{}dir1-copy", server.url()))
        .header("Overwrite", "F")
        .send()?;
    assert_eq!(resp.status(), 412);
    assert!(server.path().join("dir1-copy/keep.txt").exists());
    assert!(!server.path().join("dir1-copy/test.txt").exists());
    Ok(())
}

#[rstest]
fn copy_dir_overwrite_true(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    std::fs::create_dir_all(server.path().join("dir1-copy"))?;
    std::fs::write(server.path().join("dir1-copy/keep.txt"), "keep")?;

    let resp = fetch!(b"COPY", format!("{}dir1", server.url()))
        .header("Destination", format!("{}dir1-copy", server.url()))
        .header("Overwrite", "T")
        .send()?;
    assert_eq!(resp.status(), 204);
    // The destination is replaced, not merged.
    assert!(!server.path().join("dir1-copy/keep.txt").exists());
    assert!(server.path().join("dir1-copy/test.txt").exists());
    Ok(())
}

#[rstest]
fn copy_dir_overwrite_without_delete(
    #[with(&["--allow-upload"])] server: TestServer,
) -> Result<(), Error> {
    std::fs::create_dir_all(server.path().join("dir1-copy"))?;
    let resp = fetch!(b"COPY", format!("{}dir1", server.url()))
        .header("Destination", format!("{}dir1-copy", server.url()))
        .send()?;
    assert_eq!(resp.status(), 403);
    Ok(())
}

#[rstest]
fn copy_dir_destination_is_file(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    std::fs::write(server.path().join("dir1-copy"), "old")?;
    let resp = fetch!(b"COPY", format!("{}dir1", server.url()))
        .header("Destination", format!("{}dir1-copy", server.url()))
        .send()?;
    assert_eq!(resp.status(), 204);
    assert!(server.path().join("dir1-copy").is_dir());
    assert!(server.path().join("dir1-copy/test.txt").exists());
    Ok(())
}

#[rstest]
fn copy_dir_into_itself(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"COPY", format!("{}dir1", server.url()))
        .header("Destination", format!("{}dir1/nested", server.url()))
        .send()?;
    assert_eq!(resp.status(), 400);
    assert!(!server.path().join("dir1/nested").exists());
    Ok(())
}

#[rstest]
fn copy_file_over_existing_dir(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    std::fs::create_dir_all(server.path().join("test2.html"))?;
    std::fs::write(server.path().join("test2.html/keep.txt"), "keep")?;
    let resp = fetch!(b"COPY", format!("{}test.html", server.url()))
        .header("Destination", format!("{}test2.html", server.url()))
        .send()?;
    assert_eq!(resp.status(), 204);
    let resp = reqwest::blocking::get(format!("{}test2.html", server.url()))?;
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text()?, "This is test.html");
    Ok(())
}

#[rstest]
fn copy_dir_permission_denied_destination(
    #[with(&["-A", "--auth", "user:pass@/dir1:rw"])] server: TestServer,
) -> Result<(), Error> {
    let resp = fetch!(b"COPY", format!("{}dir1", server.url()))
        .basic_auth("user", Some("pass"))
        .header("Destination", format!("{}dir1-copy", server.url()))
        .send()?;
    assert_eq!(resp.status(), 403);
    assert!(!server.path().join("dir1-copy").exists());
    Ok(())
}

#[rstest]
fn copy_dir_permission_denied_entry(
    #[with(&["-A", "--auth", "user:pass@/:rw,/dir1:rw,/dir1-copy/test.txt:ro"])] server: TestServer,
) -> Result<(), Error> {
    let resp = fetch!(b"COPY", format!("{}dir1", server.url()))
        .basic_auth("user", Some("pass"))
        .header("Destination", format!("{}dir1-copy", server.url()))
        .send()?;
    assert_eq!(resp.status(), 403);
    assert!(!server.path().join("dir1-copy").exists());
    Ok(())
}

#[rstest]
fn copy_dir_overwrite_denied_with_restricted_child(
    #[with(&["-A", "--auth", "user:pass@/:rw,/dir1:rw,/dir1-copy/secret:ro"])] server: TestServer,
) -> Result<(), Error> {
    std::fs::create_dir_all(server.path().join("dir1-copy/secret"))?;
    std::fs::write(server.path().join("dir1-copy/secret/keep.txt"), "keep")?;

    let resp = fetch!(b"COPY", format!("{}dir1", server.url()))
        .basic_auth("user", Some("pass"))
        .header("Destination", format!("{}dir1-copy", server.url()))
        .send()?;
    assert_eq!(resp.status(), 403);
    assert_eq!(
        resp.headers()
            .get("x-duck-fs-error-code")
            .and_then(|v| v.to_str().ok()),
        Some("readonly-descendant")
    );
    assert!(server.path().join("dir1-copy/secret/keep.txt").exists());
    Ok(())
}

#[rstest]
fn copy_dir_large_runs_as_task(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let src = server.path().join("large");
    std::fs::create_dir_all(&src)?;
    // More entries than an inline copy accepts.
    for i in 0..=1000 {
        std::fs::write(src.join(format!("f{i}.txt")), "x")?;
    }

    let resp = fetch!(b"COPY", format!("{}large", server.url()))
        .header("Destination", format!("{}large-copy", server.url()))
        .send()?;
    assert_eq!(resp.status(), 202);
    let created: serde_json::Value = serde_json::from_str(&resp.text()?)?;
    let id = created["id"].as_u64().expect("task id");

    let task_url = format!("{}__duck-fs__/tasks/{}", server.url(), id);
    let start = std::time::Instant::now();
    loop {
        let value: serde_json::Value =
            serde_json::from_str(&reqwest::blocking::get(&task_url)?.text()?)?;
        match value["status"].as_str().unwrap_or_default() {
            "completed" => break,
            "failed" | "canceled" => panic!("task failed: {value}"),
            _ => {}
        }
        if start.elapsed() > std::time::Duration::from_secs(10) {
            panic!("task did not finish: {value}");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(
        std::fs::read_dir(server.path().join("large-copy"))?.count(),
        1001
    );
    Ok(())
}

#[rstest]
fn move_file(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let origin_url = format!("{}test.html", server.url());
    let new_url = format!("{}test2.html", server.url());
    let resp = fetch!(b"MOVE", &origin_url)
        .header("Destination", &new_url)
        .send()?;
    assert_eq!(resp.status(), 204);
    let resp = reqwest::blocking::get(new_url)?;
    assert_eq!(resp.status(), 200);
    let resp = reqwest::blocking::get(origin_url)?;
    assert_eq!(resp.status(), 404);
    Ok(())
}

#[rstest]
fn move_not_allow_upload(#[with(&["--allow-delete"])] server: TestServer) -> Result<(), Error> {
    let origin_url = format!("{}test.html", server.url());
    let new_url = format!("{}test2.html", server.url());
    let resp = fetch!(b"MOVE", &origin_url)
        .header("Destination", &new_url)
        .send()?;
    assert_eq!(resp.status(), 403);
    Ok(())
}

#[rstest]
fn move_not_allow_delete(#[with(&["--allow-upload"])] server: TestServer) -> Result<(), Error> {
    let origin_url = format!("{}test.html", server.url());
    let new_url = format!("{}test2.html", server.url());
    let resp = fetch!(b"MOVE", &origin_url)
        .header("Destination", &new_url)
        .send()?;
    assert_eq!(resp.status(), 403);
    Ok(())
}

#[rstest]
fn move_overwrite_false(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let dest_url = format!("{}index.html", server.url());
    let resp = fetch!(b"MOVE", format!("{}test.txt", server.url()))
        .header("Destination", &dest_url)
        .header("Overwrite", "F")
        .send()?;
    assert_eq!(resp.status(), 412);
    let resp = reqwest::blocking::get(&dest_url)?;
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text()?, "This is index.html");
    let resp = reqwest::blocking::get(format!("{}test.txt", server.url()))?;
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text()?, "This is test.txt");
    Ok(())
}

#[rstest]
fn move_overwrite_false_missing_destination(
    #[with(&["-A"])] server: TestServer,
) -> Result<(), Error> {
    let new_url = format!("{}test2.html", server.url());
    let resp = fetch!(b"MOVE", format!("{}test.html", server.url()))
        .header("Destination", &new_url)
        .header("Overwrite", "F")
        .send()?;
    assert_eq!(resp.status(), 204);
    let resp = reqwest::blocking::get(new_url)?;
    assert_eq!(resp.status(), 200);
    let resp = reqwest::blocking::get(format!("{}test.html", server.url()))?;
    assert_eq!(resp.status(), 404);
    Ok(())
}

#[rstest]
fn move_file_404(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let new_url = format!("{}test2.html", server.url());
    let resp = fetch!(b"MOVE", format!("{}404", server.url()))
        .header("Destination", &new_url)
        .send()?;
    assert_eq!(resp.status(), 404);
    Ok(())
}

const LOCKINFO: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<D:lockinfo xmlns:D="DAV:">
  <D:lockscope><D:exclusive/></D:lockscope>
  <D:locktype><D:write/></D:locktype>
  <D:owner><D:href>duck-fs tests</D:href></D:owner>
</D:lockinfo>"#;

fn lock(
    server: &TestServer,
    path: &str,
    if_header: Option<&str>,
    timeout: Option<&str>,
    depth: Option<&str>,
) -> Result<reqwest::blocking::Response, Error> {
    let mut req = fetch!(b"LOCK", format!("{}{}", server.url(), path));
    if let Some(value) = if_header {
        req = req.header("If", value);
    }
    if let Some(value) = timeout {
        req = req.header("Timeout", value);
    }
    if let Some(value) = depth {
        req = req.header("Depth", value);
    }
    Ok(req.body(LOCKINFO).send()?)
}

fn lock_token(resp: &reqwest::blocking::Response) -> String {
    resp.headers()
        .get("lock-token")
        .and_then(|value| value.to_str().ok())
        .expect("missing Lock-Token header")
        .trim_start_matches('<')
        .trim_end_matches('>')
        .to_string()
}

#[rstest]
fn lock_file(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = lock(&server, "test.html", None, None, None)?;
    assert_eq!(resp.status(), 200);
    let token = lock_token(&resp);
    assert!(token.starts_with("opaquelocktoken:"));
    let body = resp.text()?;
    assert!(body.contains(&format!(
        "<D:locktoken><D:href>{token}</D:href></D:locktoken>"
    )));
    assert!(body.contains("<D:lockroot><D:href>/test.html</D:href></D:lockroot>"));
    assert!(body.contains("<D:depth>0</D:depth>"));
    assert!(body.contains("<D:owner><D:href>duck-fs tests</D:href></D:owner>"));
    Ok(())
}

#[rstest]
fn lock_missing_creates_lock_null(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = lock(&server, "new.txt", None, None, None)?;
    assert_eq!(resp.status(), 201);
    assert!(!lock_token(&resp).is_empty());
    let resp = reqwest::blocking::get(format!("{}new.txt", server.url()))?;
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text()?, "");
    Ok(())
}

#[rstest]
fn lock_conflict(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = lock(&server, "test.html", None, None, None)?;
    assert_eq!(resp.status(), 200);
    let resp = lock(&server, "test.html", None, None, None)?;
    assert_eq!(resp.status(), 423);

    // A depth-infinity collection lock covers its children.
    let resp = lock(&server, "dir1", None, None, Some("infinity"))?;
    assert_eq!(resp.status(), 200);
    let resp = lock(&server, "dir1/test.txt", None, None, None)?;
    assert_eq!(resp.status(), 423);
    Ok(())
}

#[rstest]
fn lock_refresh_unlock_and_if_header(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let url = format!("{}test.html", server.url());
    let resp = lock(&server, "test.html", None, None, None)?;
    assert_eq!(resp.status(), 200);
    let token = lock_token(&resp);
    let _ = resp.text()?;

    // Refresh: the If header carries the token and the body is empty.
    let resp = fetch!(b"LOCK", &url)
        .header("If", format!("(<{token}>)"))
        .send()?;
    assert_eq!(resp.status(), 200);
    assert!(resp.headers().get("lock-token").is_none());
    assert!(resp.text()?.contains(&token));

    // Writes without the token are refused.
    let resp = fetch!(b"PUT", &url).body("changed").send()?;
    assert_eq!(resp.status(), 423);
    let resp = fetch!(b"PUT", &url)
        .header("If", "(<opaquelocktoken:wrong>)")
        .body("changed")
        .send()?;
    assert_eq!(resp.status(), 423);

    // Tagged If form.
    let resp = fetch!(b"PUT", &url)
        .header("If", format!("</test.html> (<{token}>)"))
        .body("changed")
        .send()?;
    assert_eq!(resp.status(), 201);

    // UNLOCK only accepts the matching token.
    let resp = fetch!(b"UNLOCK", &url)
        .header("Lock-Token", "<opaquelocktoken:wrong>")
        .send()?;
    assert_eq!(resp.status(), 409);
    let resp = fetch!(b"UNLOCK", &url)
        .header("Lock-Token", format!("<{token}>"))
        .send()?;
    assert_eq!(resp.status(), 204);

    // No lock left: writes proceed.
    let resp = fetch!(b"PUT", &url).body("changed again").send()?;
    assert_eq!(resp.status(), 201);
    Ok(())
}

#[rstest]
fn unlock_without_lock(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"UNLOCK", format!("{}test.html", server.url()))
        .header("Lock-Token", "<opaquelocktoken:missing>")
        .send()?;
    assert_eq!(resp.status(), 409);
    Ok(())
}

#[rstest]
fn lock_expiry(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let url = format!("{}test.txt", server.url());
    let resp = lock(&server, "test.txt", None, Some("Second-1"), None)?;
    assert_eq!(resp.status(), 200);
    let resp = fetch!(b"PUT", &url).body("blocked").send()?;
    assert_eq!(resp.status(), 423);

    std::thread::sleep(std::time::Duration::from_millis(1500));

    let resp = fetch!(b"PUT", &url).body("allowed").send()?;
    assert_eq!(resp.status(), 201);
    Ok(())
}

#[rstest]
fn lock_enforced_on_webdav_methods(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    // DELETE
    let resp = lock(&server, "test.txt", None, None, None)?;
    let token = lock_token(&resp);
    let url = format!("{}test.txt", server.url());
    let resp = fetch!(b"DELETE", &url).send()?;
    assert_eq!(resp.status(), 423);
    let resp = fetch!(b"DELETE", &url)
        .header("If", format!("(<{token}>)"))
        .send()?;
    assert_eq!(resp.status(), 204);

    // COPY destination
    let resp = lock(&server, "test2.html", None, None, None)?;
    let token = lock_token(&resp);
    let dest = format!("{}test2.html", server.url());
    let resp = fetch!(b"COPY", format!("{}test.html", server.url()))
        .header("Destination", &dest)
        .send()?;
    assert_eq!(resp.status(), 423);
    let resp = fetch!(b"COPY", format!("{}test.html", server.url()))
        .header("Destination", &dest)
        .header("If", format!("</test2.html> (<{token}>)"))
        .send()?;
    assert_eq!(resp.status(), 204);

    // MOVE source
    let resp = lock(&server, "index.html", None, None, None)?;
    let token = lock_token(&resp);
    let src = format!("{}index.html", server.url());
    let dest = format!("{}moved.html", server.url());
    let resp = fetch!(b"MOVE", &src).header("Destination", &dest).send()?;
    assert_eq!(resp.status(), 423);
    let resp = fetch!(b"MOVE", &src)
        .header("Destination", &dest)
        .header("If", format!("(<{token}>)"))
        .send()?;
    assert_eq!(resp.status(), 204);

    // MKCOL inside a locked collection
    let resp = lock(&server, "dir1", None, None, Some("infinity"))?;
    let token = lock_token(&resp);
    let resp = fetch!(b"MKCOL", format!("{}dir1/newdir", server.url())).send()?;
    assert_eq!(resp.status(), 423);
    let resp = fetch!(b"MKCOL", format!("{}dir1/newdir", server.url()))
        .header("If", format!("</dir1> (<{token}>)"))
        .send()?;
    assert_eq!(resp.status(), 201);

    // PROPPATCH
    let resp = lock(&server, "test.html", None, None, None)?;
    let token = lock_token(&resp);
    let resp = fetch!(b"PROPPATCH", format!("{}test.html", server.url())).send()?;
    assert_eq!(resp.status(), 423);
    let resp = fetch!(b"PROPPATCH", format!("{}test.html", server.url()))
        .header("If", format!("(<{token}>)"))
        .send()?;
    assert_eq!(resp.status(), 207);
    Ok(())
}

#[rstest]
fn put_if_match(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let url = format!("{}test.txt", server.url());
    let etag = file_etag(&server, "test.txt")?;

    let resp = fetch!(b"PUT", &url)
        .header(IF_MATCH, "\"stale\"")
        .body("changed")
        .send()?;
    assert_eq!(resp.status(), 412);

    let resp = fetch!(b"PUT", &url)
        .header(IF_MATCH, etag.as_str())
        .body("changed")
        .send()?;
    assert_eq!(resp.status(), 201);
    let resp = reqwest::blocking::get(&url)?;
    assert_eq!(resp.text()?, "changed");
    Ok(())
}

#[rstest]
fn put_if_none_match(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let url = format!("{}test.txt", server.url());

    let resp = fetch!(b"PUT", &url)
        .header(IF_NONE_MATCH, "*")
        .body("changed")
        .send()?;
    assert_eq!(resp.status(), 412);

    let new_url = format!("{}new.txt", server.url());
    let resp = fetch!(b"PUT", &new_url)
        .header(IF_NONE_MATCH, "*")
        .body("new")
        .send()?;
    assert_eq!(resp.status(), 201);
    Ok(())
}

#[rstest]
fn put_if_unmodified_since(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let url = format!("{}test.txt", server.url());
    let last_modified = file_last_modified(&server, "test.txt")?;
    let modified_at = DateTime::parse_from_rfc2822(&last_modified)?;
    let stale = (modified_at - Duration::days(1))
        .format("%a, %d %b %Y %T GMT")
        .to_string();

    let resp = fetch!(b"PUT", &url)
        .header(IF_UNMODIFIED_SINCE, stale)
        .body("changed")
        .send()?;
    assert_eq!(resp.status(), 412);

    let resp = fetch!(b"PUT", &url)
        .header(IF_UNMODIFIED_SINCE, last_modified)
        .body("changed")
        .send()?;
    assert_eq!(resp.status(), 201);
    Ok(())
}

#[rstest]
fn delete_if_match(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let url = format!("{}test.txt", server.url());
    let etag = file_etag(&server, "test.txt")?;

    let resp = fetch!(b"DELETE", &url)
        .header(IF_MATCH, "\"stale\"")
        .send()?;
    assert_eq!(resp.status(), 412);
    let resp = reqwest::blocking::get(&url)?;
    assert_eq!(resp.status(), 200);

    let resp = fetch!(b"DELETE", &url)
        .header(IF_MATCH, etag.as_str())
        .send()?;
    assert_eq!(resp.status(), 204);
    Ok(())
}

#[rstest]
fn copy_if_match(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let url = format!("{}test.txt", server.url());
    let new_url = format!("{}test2.txt", server.url());
    let etag = file_etag(&server, "test.txt")?;

    let resp = fetch!(b"COPY", &url)
        .header("Destination", &new_url)
        .header(IF_MATCH, "\"stale\"")
        .send()?;
    assert_eq!(resp.status(), 412);
    let resp = reqwest::blocking::get(&new_url)?;
    assert_eq!(resp.status(), 404);

    let resp = fetch!(b"COPY", &url)
        .header("Destination", &new_url)
        .header(IF_MATCH, etag.as_str())
        .send()?;
    assert_eq!(resp.status(), 204);
    Ok(())
}

#[rstest]
fn move_if_match(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let url = format!("{}test.txt", server.url());
    let new_url = format!("{}test2.txt", server.url());
    let etag = file_etag(&server, "test.txt")?;

    let resp = fetch!(b"MOVE", &url)
        .header("Destination", &new_url)
        .header(IF_MATCH, "\"stale\"")
        .send()?;
    assert_eq!(resp.status(), 412);
    let resp = reqwest::blocking::get(&url)?;
    assert_eq!(resp.status(), 200);

    let resp = fetch!(b"MOVE", &url)
        .header("Destination", &new_url)
        .header(IF_MATCH, etag.as_str())
        .send()?;
    assert_eq!(resp.status(), 204);
    Ok(())
}

#[rstest]
fn mkcol_if_match_missing(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"MKCOL", format!("{}newdir", server.url()))
        .header(IF_MATCH, "*")
        .send()?;
    assert_eq!(resp.status(), 412);
    Ok(())
}

#[rstest]
fn mkcol_if_none_match_missing(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"MKCOL", format!("{}newdir", server.url()))
        .header(IF_NONE_MATCH, "*")
        .send()?;
    assert_eq!(resp.status(), 201);
    Ok(())
}

#[rstest]
fn propfind_if_none_match(server: TestServer) -> Result<(), Error> {
    let etag = file_etag(&server, "test.html")?;
    let resp = fetch!(b"PROPFIND", format!("{}test.html", server.url()))
        .header(IF_NONE_MATCH, etag.as_str())
        .send()?;
    assert_eq!(resp.status(), 412);
    Ok(())
}

#[rstest]
fn proppatch_if_match(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = fetch!(b"PROPPATCH", format!("{}test.html", server.url()))
        .header(IF_MATCH, "\"stale\"")
        .send()?;
    assert_eq!(resp.status(), 412);
    Ok(())
}

#[rstest]
fn patch_if_match(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let etag = file_etag(&server, "test.txt")?;
    let resp = fetch!(b"PATCH", format!("{}test.txt", server.url()))
        .header("X-Update-Range", "bytes=0-")
        .header(IF_MATCH, etag.as_str())
        .body("changed")
        .send()?;
    assert_eq!(resp.status(), 204);
    Ok(())
}
