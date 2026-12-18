mod fixtures;
mod utils;

use fixtures::{server, Error, TestServer};
use reqwest::StatusCode;
use rstest::rstest;
use serde_json::{json, Value};
use std::thread::sleep;
use std::time::{Duration, Instant};

fn tasks_url(server: &TestServer) -> String {
    format!("{}__duck-fs__/tasks", server.url())
}

fn create_task(
    server: &TestServer,
    action: &str,
    source: &str,
    destination: &str,
) -> Result<reqwest::blocking::Response, Error> {
    let body = serde_json::to_string(&json!({
        "action": action,
        "source": source,
        "destination": destination,
    }))?;
    Ok(reqwest::blocking::Client::new()
        .post(tasks_url(server))
        .header("Content-Type", "application/json")
        .body(body)
        .send()?)
}

fn wait_task(server: &TestServer, id: u64) -> Result<Value, Error> {
    let url = format!("{}/{}", tasks_url(server), id);
    let start = Instant::now();
    loop {
        let text = reqwest::blocking::get(&url)?.text()?;
        let value: Value = serde_json::from_str(&text)?;
        let status = value["status"].as_str().unwrap_or_default();
        if matches!(status, "completed" | "failed" | "canceled") {
            return Ok(value);
        }
        if start.elapsed() > Duration::from_secs(10) {
            panic!("task {id} did not finish: {value}");
        }
        sleep(Duration::from_millis(50));
    }
}

fn create_and_wait(
    server: &TestServer,
    action: &str,
    source: &str,
    destination: &str,
) -> Result<Value, Error> {
    let resp = create_task(server, action, source, destination)?;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let text = resp.text()?;
    let created: Value = serde_json::from_str(&text)?;
    let id = created["id"].as_u64().expect("task id");
    loop {
        let finished = wait_task(server, id)?;
        if finished["status"] == "completed" {
            assert_eq!(finished["source"], source);
            assert_eq!(finished["destination"], destination);
            let engine = finished["engine"].as_str().unwrap_or_default();
            assert!(matches!(engine, "rsync" | "internal" | "rename"));
            return Ok(finished);
        }
        return Ok(finished);
    }
}

#[rstest]
fn task_copy_file(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let finished = create_and_wait(&server, "copy", "/test.txt", "/copied.txt")?;
    assert_eq!(finished["status"], "completed");
    let text = reqwest::blocking::get(format!("{}copied.txt", server.url()))?.text()?;
    assert_eq!(text, "This is test.txt");
    assert!(server.path().join("test.txt").exists());
    Ok(())
}

#[rstest]
fn task_copy_dir(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let finished = create_and_wait(&server, "copy", "/dir1", "/dir1-copy")?;
    assert_eq!(finished["status"], "completed");
    assert!(server.path().join("dir1-copy/test.txt").exists());
    assert!(server.path().join("dir1-copy/index.html").exists());
    assert!(server.path().join("dir1/test.txt").exists());
    Ok(())
}

#[rstest]
fn task_move_file(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let finished = create_and_wait(&server, "move", "/test.txt", "/moved.txt")?;
    assert_eq!(finished["status"], "completed");
    assert!(!server.path().join("test.txt").exists());
    let text = reqwest::blocking::get(format!("{}moved.txt", server.url()))?.text()?;
    assert_eq!(text, "This is test.txt");
    Ok(())
}

#[rstest]
fn task_move_dir(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let finished = create_and_wait(&server, "move", "/dir1", "/dir1-moved")?;
    assert_eq!(finished["status"], "completed");
    assert!(!server.path().join("dir1").exists());
    assert!(server.path().join("dir1-moved/test.txt").exists());
    Ok(())
}

#[rstest]
fn task_move_creates_parent(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let finished = create_and_wait(&server, "move", "/test.txt", "/nested/dir/moved.txt")?;
    assert_eq!(finished["status"], "completed");
    assert!(!server.path().join("test.txt").exists());
    assert!(server.path().join("nested/dir/moved.txt").exists());
    Ok(())
}

#[rstest]
fn task_copy_overwrites_existing(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let finished = create_and_wait(&server, "copy", "/test.txt", "/index.html")?;
    assert_eq!(finished["status"], "completed");
    let text = reqwest::blocking::get(format!("{}index.html", server.url()))?.text()?;
    assert_eq!(text, "This is test.txt");
    Ok(())
}

#[rstest]
fn task_list_and_detail(
    #[with(&["--path-prefix", "xyz", "-A"])] server: TestServer,
) -> Result<(), Error> {
    let body = serde_json::to_string(&json!({
        "action": "copy",
        "source": "/test.txt",
        "destination": "/prefixed.txt",
    }))?;
    let resp = reqwest::blocking::Client::new()
        .post(format!("{}xyz/__duck-fs__/tasks", server.url()))
        .header("Content-Type", "application/json")
        .body(body)
        .send()?;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let created: Value = serde_json::from_str(&resp.text()?)?;
    let id = created["id"].as_u64().unwrap();
    let text = reqwest::blocking::get(format!("{}xyz/__duck-fs__/tasks", server.url()))?.text()?;
    let tasks: Value = serde_json::from_str(&text)?;
    assert!(tasks.as_array().unwrap().iter().any(|v| v["id"] == id));
    let detail =
        reqwest::blocking::get(format!("{}xyz/__duck-fs__/tasks/{id}", server.url()))?.text()?;
    let detail: Value = serde_json::from_str(&detail)?;
    assert_eq!(detail["id"], id);
    // Wait for the task before the server is stopped so file handles close.
    let mut status = detail["status"].as_str().unwrap_or_default().to_string();
    let start = Instant::now();
    while !matches!(status.as_str(), "completed" | "failed" | "canceled") {
        if start.elapsed() > Duration::from_secs(10) {
            panic!("task did not finish");
        }
        sleep(Duration::from_millis(50));
        let text =
            reqwest::blocking::get(format!("{}xyz/__duck-fs__/tasks/{id}", server.url()))?.text()?;
        let detail: Value = serde_json::from_str(&text)?;
        status = detail["status"].as_str().unwrap_or_default().to_string();
    }
    assert_eq!(status, "completed");
    assert!(server.path().join("prefixed.txt").exists());
    Ok(())
}

#[rstest]
fn task_not_allowed(server: TestServer) -> Result<(), Error> {
    let resp = create_task(&server, "copy", "/test.txt", "/copied.txt")?;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "upload-disabled"
    );
    Ok(())
}

#[rstest]
fn task_move_requires_delete(#[with(&["--allow-upload"])] server: TestServer) -> Result<(), Error> {
    let resp = create_task(&server, "move", "/test.txt", "/moved.txt")?;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "delete-disabled"
    );
    Ok(())
}

#[rstest]
fn task_invalid_requests(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let resp = create_task(&server, "copy", "/test.txt", "/test.txt")?;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "invalid-task"
    );

    let resp = create_task(&server, "copy", "/dir1", "/dir1/nested")?;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "invalid-task"
    );

    let resp = create_task(&server, "copy", "/missing", "/dest")?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    let resp = create_task(&server, "copy", "/../escape", "/dest")?;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "invalid-path"
    );

    let resp = reqwest::blocking::Client::new()
        .post(tasks_url(&server))
        .header("Content-Type", "application/json")
        .body("{not json")
        .send()?;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "invalid-task"
    );

    let resp = reqwest::blocking::Client::new()
        .post(format!("{}/999/cancel", tasks_url(&server)))
        .send()?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "task-not-found"
    );

    let resp = reqwest::blocking::get(format!("{}/999", tasks_url(&server)))?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "task-not-found"
    );
    Ok(())
}

#[rstest]
fn task_auth(
    #[with(&["-A", "--auth", "user:pass@/dir1:rw"])] server: TestServer,
) -> Result<(), Error> {
    let resp = create_task(&server, "copy", "/dir1/test.txt", "/dir1/copied.txt")?;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    let body = serde_json::to_string(&json!({
        "action": "copy",
        "source": "/dir1/test.txt",
        "destination": "/dir1/copied.txt",
    }))?;
    let client = reqwest::blocking::Client::new();
    let resp = client
        .post(tasks_url(&server))
        .basic_auth("user", Some("pass"))
        .header("Content-Type", "application/json")
        .body(body.clone())
        .send()?;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let created: Value = serde_json::from_str(&resp.text()?)?;
    let id = created["id"].as_u64().unwrap();

    let resp = client
        .post(tasks_url(&server))
        .basic_auth("user", Some("pass"))
        .header("Content-Type", "application/json")
        .body(serde_json::to_string(&json!({
            "action": "copy",
            "source": "/test.txt",
            "destination": "/dir1/leak.txt",
        }))?)
        .send()?;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "forbidden"
    );

    let mut status = String::new();
    let start = Instant::now();
    while status != "completed" {
        if start.elapsed() > Duration::from_secs(10) {
            panic!("task did not finish");
        }
        sleep(Duration::from_millis(50));
        let text = client
            .get(format!("{}/{}", tasks_url(&server), id))
            .basic_auth("user", Some("pass"))
            .send()?
            .text()?;
        let value: Value = serde_json::from_str(&text)?;
        status = value["status"].as_str().unwrap_or_default().to_string();
    }
    assert!(server.path().join("dir1/copied.txt").exists());
    Ok(())
}

#[rstest]
fn task_owner_isolation(
    #[with(&[
        "-A",
        "--auth",
        "alice:pass1@/:rw",
        "--auth",
        "bob:pass2@/:rw"
    ])]
    server: TestServer,
) -> Result<(), Error> {
    let alice = reqwest::blocking::Client::new();
    let bob = reqwest::blocking::Client::new();
    let body = serde_json::to_string(&json!({
        "action": "copy",
        "source": "/test.txt",
        "destination": "/alice-copy.txt",
    }))?;
    let resp = alice
        .post(tasks_url(&server))
        .basic_auth("alice", Some("pass1"))
        .header("Content-Type", "application/json")
        .body(body)
        .send()?;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let created: Value = serde_json::from_str(&resp.text()?)?;
    let id = created["id"].as_u64().unwrap();

    let bob_list: Value = serde_json::from_str(
        &bob.get(tasks_url(&server))
            .basic_auth("bob", Some("pass2"))
            .send()?
            .text()?,
    )?;
    assert!(bob_list.as_array().unwrap().iter().all(|v| v["id"] != id));

    let resp = bob
        .get(format!("{}/{id}", tasks_url(&server)))
        .basic_auth("bob", Some("pass2"))
        .send()?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let resp = bob
        .post(format!("{}/{id}/cancel", tasks_url(&server)))
        .basic_auth("bob", Some("pass2"))
        .send()?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    let mut status = String::new();
    let start = Instant::now();
    while status != "completed" {
        if start.elapsed() > Duration::from_secs(10) {
            panic!("task did not finish");
        }
        sleep(Duration::from_millis(50));
        let text = alice
            .get(format!("{}/{id}", tasks_url(&server)))
            .basic_auth("alice", Some("pass1"))
            .send()?
            .text()?;
        let value: Value = serde_json::from_str(&text)?;
        status = value["status"].as_str().unwrap_or_default().to_string();
    }
    assert!(server.path().join("alice-copy.txt").exists());
    Ok(())
}

#[rstest]
fn task_copy_overwrite_requires_delete(
    #[with(&["--allow-upload"])] server: TestServer,
) -> Result<(), Error> {
    let resp = create_task(&server, "copy", "/test.txt", "/index.html")?;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "delete-disabled"
    );
    Ok(())
}
