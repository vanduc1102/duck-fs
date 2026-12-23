//! Prometheus metrics endpoint.

mod fixtures;
mod utils;

use fixtures::{server, Error, TestServer};
use reqwest::StatusCode;
use rstest::rstest;
use serde_json::json;
use std::thread::sleep;
use std::time::{Duration, Instant};

const METRICS_PATH: &str = "__duck-fs__/metrics";
const TASKS_PATH: &str = "__duck-fs__/tasks";

fn metrics_url(server: &TestServer) -> String {
    format!("{}{METRICS_PATH}", server.url())
}

fn scrape(server: &TestServer) -> Result<String, Error> {
    let resp = reqwest::blocking::get(metrics_url(server))?;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get("content-type").unwrap(),
        "text/plain; version=0.0.4; charset=utf-8"
    );
    Ok(resp.text()?)
}

/// Value of one sample; a missing sample counts as zero.
fn sample(text: &str, name: &str, labels: &str) -> f64 {
    let prefix = if labels.is_empty() {
        name.to_string()
    } else {
        format!("{name}{{{labels}}}")
    };
    text.lines()
        .find_map(|line| {
            let rest = line.strip_prefix(&prefix)?;
            if labels.is_empty() && !rest.starts_with(' ') {
                return None;
            }
            rest.trim().parse().ok()
        })
        .unwrap_or(0.0)
}

#[rstest]
fn metrics_format(server: TestServer) -> Result<(), Error> {
    let text = scrape(&server)?;
    for family in [
        "duck_fs_build_info",
        "duck_fs_uptime_seconds",
        "duck_fs_http_requests_total",
        "duck_fs_http_response_bytes_total",
        "duck_fs_active_connections",
        "duck_fs_uploads_in_progress",
        "duck_fs_tasks",
    ] {
        assert!(
            text.contains(&format!("# TYPE {family} ")),
            "missing TYPE for {family}"
        );
    }
    assert!(text.contains(&format!(
        "duck_fs_build_info{{version=\"{}\"}} 1",
        env!("CARGO_PKG_VERSION")
    )));
    // The connection serving this scrape is active while the body is built.
    assert!(sample(&text, "duck_fs_active_connections", "") >= 1.0);
    assert!(text.contains("duck_fs_tasks{status=\"queued\",action=\"copy\"} 0"));
    Ok(())
}

#[rstest]
fn metrics_counters_increase(server: TestServer) -> Result<(), Error> {
    let before = scrape(&server)?;
    let get_ok_before = sample(
        &before,
        "duck_fs_http_requests_total",
        r#"method="GET",status="2xx""#,
    );
    let bytes_before = sample(&before, "duck_fs_http_response_bytes_total", "");

    let body = reqwest::blocking::get(format!("{}test.txt", server.url()))?.text()?;
    assert_eq!(body, "This is test.txt");
    let missing = reqwest::blocking::get(format!("{}no-such-file.txt", server.url()))?;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    let after = scrape(&server)?;
    let get_ok_after = sample(
        &after,
        "duck_fs_http_requests_total",
        r#"method="GET",status="2xx""#,
    );
    let get_missing = sample(
        &after,
        "duck_fs_http_requests_total",
        r#"method="GET",status="4xx""#,
    );
    let bytes_after = sample(&after, "duck_fs_http_response_bytes_total", "");

    // The first scrape, the file download and this second scrape.
    assert!(
        get_ok_after >= get_ok_before + 2.0,
        "GET 2xx did not increase: {get_ok_before} -> {get_ok_after}"
    );
    assert!(get_missing >= 1.0, "GET 4xx was not recorded");
    assert!(
        bytes_after > bytes_before,
        "response bytes did not increase: {bytes_before} -> {bytes_after}"
    );
    Ok(())
}

#[rstest]
fn metrics_report_tasks(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let body = serde_json::to_string(&json!({
        "action": "copy",
        "source": "/test.txt",
        "destination": "/metrics-copy.txt",
    }))?;
    let resp = reqwest::blocking::Client::new()
        .post(format!("{}{TASKS_PATH}", server.url()))
        .header("Content-Type", "application/json")
        .body(body)
        .send()?;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let created: serde_json::Value = serde_json::from_str(&resp.text()?)?;
    let id = created["id"].as_u64().expect("task id");

    let start = Instant::now();
    loop {
        let text = reqwest::blocking::get(format!("{}{TASKS_PATH}/{id}", server.url()))?.text()?;
        let value: serde_json::Value = serde_json::from_str(&text)?;
        match value["status"].as_str().unwrap_or_default() {
            "completed" => break,
            "failed" | "canceled" => panic!("task {id} did not complete: {value}"),
            _ => {}
        }
        assert!(
            start.elapsed() <= Duration::from_secs(10),
            "task {id} timed out"
        );
        sleep(Duration::from_millis(50));
    }

    let text = scrape(&server)?;
    assert!(
        sample(
            &text,
            "duck_fs_tasks",
            r#"status="completed",action="copy""#
        ) >= 1.0
    );
    Ok(())
}

#[rstest]
fn metrics_require_auth(
    #[with(&["--auth", "user:pass@/:rw"])] server: TestServer,
) -> Result<(), Error> {
    let resp = reqwest::blocking::get(metrics_url(&server))?;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    let resp = reqwest::blocking::Client::new()
        .get(metrics_url(&server))
        .basic_auth("user", Some("pass"))
        .send()?;
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp.text()?.contains("duck_fs_build_info"));
    Ok(())
}

#[rstest]
fn metrics_require_read_permission(
    #[with(&["--auth", "alice:alice@/dir1:rw"])] server: TestServer,
) -> Result<(), Error> {
    let resp = reqwest::blocking::Client::new()
        .get(metrics_url(&server))
        .basic_auth("alice", Some("alice"))
        .send()?;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    Ok(())
}

#[rstest]
fn metrics_can_be_disabled(#[with(&["--no-metrics"])] server: TestServer) -> Result<(), Error> {
    let resp = reqwest::blocking::get(metrics_url(&server))?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    Ok(())
}

#[rstest]
fn path_prefix_metrics(#[with(&["--path-prefix", "xyz"])] server: TestServer) -> Result<(), Error> {
    let resp = reqwest::blocking::get(format!("{}xyz/{METRICS_PATH}", server.url()))?;
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp.text()?.contains("duck_fs_build_info"));
    Ok(())
}
