//! Configuration reload on SIGHUP (Unix only).

#![cfg(unix)]

mod fixtures;

use fixtures::{port, tmpdir, wait_for_port, Error, Port, TestServer};
use rstest::rstest;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

fn simple_paths(server: &TestServer) -> Result<Vec<String>, Error> {
    let resp = reqwest::blocking::get(format!("{}?simple", server.url()))?;
    assert_eq!(resp.status(), 200);
    Ok(resp.text()?.lines().map(|line| line.to_string()).collect())
}

#[rstest]
fn reload_hidden_patterns_on_sighup(tmpdir: assert_fs::TempDir, port: Port) -> Result<(), Error> {
    let config_path = tmpdir.path().join("config.yaml");
    std::fs::write(&config_path, "hidden:\n  - dir1\n")?;
    let child = Command::new(assert_cmd::cargo::cargo_bin!())
        .arg(tmpdir.path())
        .arg("-p")
        .arg(port.to_string())
        .args(["--config", &config_path.to_string_lossy()])
        .stdout(Stdio::null())
        .spawn()?;
    wait_for_port(&port);
    let server = TestServer::new(port, tmpdir, child, false);

    let paths = simple_paths(&server)?;
    assert!(!paths.iter().any(|path| path == "dir1/"));
    assert!(paths.iter().any(|path| path == "dir2/"));

    std::fs::write(&config_path, "hidden:\n  - dir2\n")?;
    let status = Command::new("kill")
        .args(["-HUP", &server.pid().to_string()])
        .status()?;
    assert!(status.success());

    let start = Instant::now();
    loop {
        let paths = simple_paths(&server)?;
        if paths.iter().any(|path| path == "dir1/") && !paths.iter().any(|path| path == "dir2/") {
            break;
        }
        if start.elapsed() > Duration::from_secs(10) {
            panic!("configuration was not reloaded after SIGHUP");
        }
        sleep(Duration::from_millis(100));
    }
    Ok(())
}
