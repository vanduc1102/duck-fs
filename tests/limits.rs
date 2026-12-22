//! Resource limits: concurrent connections and upload size.

mod fixtures;
mod utils;

use fixtures::{server, Error, TestServer};
use rstest::rstest;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[rstest]
fn put_file_rejected_over_upload_limit(
    #[with(&["--allow-upload", "--max-upload-size", "4"])] server: TestServer,
) -> Result<(), Error> {
    let url = format!("{}file1", server.url());
    let resp = fetch!(b"PUT", &url).body(b"abcde".to_vec()).send()?;
    assert_eq!(resp.status(), 413);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "upload-too-large"
    );
    assert!(!server.path().join("file1").exists());

    // At the limit is still accepted.
    let resp = fetch!(b"PUT", &url).body(b"abcd".to_vec()).send()?;
    assert_eq!(resp.status(), 201);
    assert_eq!(
        std::fs::read_to_string(server.path().join("file1"))?,
        "abcd"
    );
    Ok(())
}

#[rstest]
fn patch_file_rejected_over_upload_limit(
    #[with(&["--allow-upload", "--max-upload-size", "4"])] server: TestServer,
) -> Result<(), Error> {
    let url = format!("{}file1", server.url());
    let resp = fetch!(b"PUT", &url).body(b"abcd".to_vec()).send()?;
    assert_eq!(resp.status(), 201);

    let resp = fetch!(b"PATCH", &url)
        .header("X-Update-Range", "append")
        .body(b"e".to_vec())
        .send()?;
    assert_eq!(resp.status(), 413);
    assert_eq!(
        resp.headers().get("x-duck-fs-error-code").unwrap(),
        "upload-too-large"
    );
    // A resumed upload keeps its data so the client can retry.
    assert_eq!(
        std::fs::read_to_string(server.path().join("file1"))?,
        "abcd"
    );
    Ok(())
}

#[rstest]
fn put_file_rejected_while_streaming_over_upload_limit(
    #[with(&["--allow-upload", "--max-upload-size", "4"])] server: TestServer,
) -> Result<(), Error> {
    // A chunked body has no content-length, so the cap can only be enforced
    // while reading the stream.
    let mut stream = TcpStream::connect(("127.0.0.1", server.port()))?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.write_all(
        b"PUT /chunked.bin HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nabcde\r\n0\r\n\r\n",
    )?;

    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte)?;
        head.push(byte[0]);
    }
    let head = String::from_utf8(head)?;
    assert!(head.starts_with("HTTP/1.1 413"), "{head}");
    assert!(
        head.to_lowercase()
            .contains("x-duck-fs-error-code: upload-too-large"),
        "{head}"
    );
    assert!(!server.path().join("chunked.bin").exists());
    Ok(())
}

#[rstest]
fn max_connections_makes_excess_wait(
    #[with(&["--max-connections", "1"])] server: TestServer,
) -> Result<(), Error> {
    let addr = ("127.0.0.1", server.port());
    // The first, idle connection keeps the only slot.
    let first = TcpStream::connect(addr)?;
    std::thread::sleep(Duration::from_millis(300));

    let mut second = TcpStream::connect(addr)?;
    second.set_read_timeout(Some(Duration::from_millis(500)))?;
    second.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut byte = [0u8; 1];
    assert!(
        second.read(&mut byte).is_err(),
        "second connection was served while the first held the only slot"
    );

    drop(first);

    second.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut response = Vec::new();
    second.read_to_end(&mut response)?;
    assert!(
        response.starts_with(b"HTTP/1.1 200"),
        "unexpected response: {}",
        String::from_utf8_lossy(&response[..response.len().min(200)])
    );
    Ok(())
}
