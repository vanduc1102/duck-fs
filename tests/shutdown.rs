//! Graceful shutdown: in-flight work is drained, and the drain is bounded by
//! `--shutdown-timeout`.

// Sending SIGTERM from a test is Unix-only.
#![cfg(unix)]

mod fixtures;

use fixtures::{server, Error, TestServer};
use rstest::rstest;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

#[cfg(unix)]
fn send_signal(pid: u32, signal: &str) {
    let status = std::process::Command::new("kill")
        .arg(format!("-{signal}"))
        .arg(pid.to_string())
        .status()
        .expect("Couldn't run kill");
    assert!(status.success(), "kill -{signal} {pid} failed");
}

#[cfg(unix)]
#[rstest]
fn shutdown_drains_in_flight_download(mut server: TestServer) -> Result<(), Error> {
    let content = vec![7u8; 16 * 1024 * 1024];
    std::fs::write(server.path().join("big.bin"), &content)?;

    let mut stream = TcpStream::connect(("127.0.0.1", server.port()))?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.write_all(b"GET /big.bin HTTP/1.1\r\nHost: localhost\r\n\r\n")?;

    // Read the headers plus a little of the body: the download is now in
    // flight, but blocked because the client is not reading.
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte)?;
        head.push(byte[0]);
    }
    let head = String::from_utf8(head)?;
    let content_length: usize = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .ok_or_else(|| std::io::Error::other("missing content-length"))?;
    assert_eq!(content_length, content.len());

    let mut received = Vec::new();
    let mut buf = [0u8; 4096];
    let read = stream.read(&mut buf)?;
    received.extend_from_slice(&buf[..read]);

    send_signal(server.pid(), "TERM");

    // The server must finish the response instead of cutting it off.
    while received.len() < content_length {
        let read = stream.read(&mut buf)?;
        assert!(
            read > 0,
            "download was cut off after {} bytes",
            received.len()
        );
        received.extend_from_slice(&buf[..read]);
    }
    assert_eq!(received, content);

    // And exit once the connection is done, well before the timeout.
    let status = server.wait_for_exit(Duration::from_secs(10));
    assert!(status.is_some(), "server did not exit after draining");
    Ok(())
}

#[cfg(unix)]
#[rstest]
fn shutdown_timeout_bounds_stuck_upload(
    #[with(&["--allow-upload", "--shutdown-timeout", "1"])] mut server: TestServer,
) -> Result<(), Error> {
    let mut stream = TcpStream::connect(("127.0.0.1", server.port()))?;
    stream.write_all(
        b"PUT /stuck.bin HTTP/1.1\r\nHost: localhost\r\nContent-Length: 1000000\r\n\r\npartial",
    )?;
    stream.flush()?;
    // Let the request reach the upload handler, which waits for the rest of
    // the body that never arrives.
    std::thread::sleep(Duration::from_millis(300));

    let start = Instant::now();
    send_signal(server.pid(), "TERM");
    let status = server.wait_for_exit(Duration::from_secs(10));
    assert!(
        status.is_some(),
        "server did not exit after the shutdown timeout"
    );
    assert!(
        start.elapsed() < Duration::from_secs(8),
        "shutdown took {:?} despite --shutdown-timeout 1",
        start.elapsed()
    );
    Ok(())
}
