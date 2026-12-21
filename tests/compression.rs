mod fixtures;
mod utils;

use fixtures::{server, Error, TestServer};
use flate2::read::GzDecoder;
use reqwest::blocking::Response;
use rstest::rstest;
use std::io::Read;

fn get(url: &str, accept_encoding: &str) -> Result<Response, Error> {
    Ok(fetch!(b"GET", url)
        .header("accept-encoding", accept_encoding)
        .send()?)
}

fn header<'a>(resp: &'a Response, name: &str) -> &'a str {
    resp.headers().get(name).unwrap().to_str().unwrap()
}

fn decode_gzip(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let mut decoder = GzDecoder::new(bytes);
    let mut output = vec![];
    decoder.read_to_end(&mut output)?;
    Ok(output)
}

fn decode_brotli(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let mut decoder = brotli::Decompressor::new(bytes, 4096);
    let mut output = vec![];
    decoder.read_to_end(&mut output)?;
    Ok(output)
}

#[rstest]
fn gzip_listing_html(server: TestServer) -> Result<(), Error> {
    let plain = reqwest::blocking::get(server.url())?.text()?;
    let resp = get(server.url().as_str(), "gzip")?;
    assert_eq!(resp.status(), 200);
    assert_eq!(header(&resp, "content-encoding"), "gzip");
    assert!(header(&resp, "vary").contains("Accept-Encoding"));
    assert!(resp.headers().get("content-length").is_none());
    let body = resp.bytes()?;
    assert_eq!(decode_gzip(&body)?, plain.as_bytes());
    Ok(())
}

#[rstest]
fn gzip_listing_json(server: TestServer) -> Result<(), Error> {
    let url = format!("{}?json", server.url());
    let plain = reqwest::blocking::get(&url)?.text()?;
    let resp = get(&url, "gzip")?;
    assert_eq!(resp.status(), 200);
    assert_eq!(header(&resp, "content-encoding"), "gzip");
    let body = resp.bytes()?;
    assert_eq!(decode_gzip(&body)?, plain.as_bytes());
    Ok(())
}

#[rstest]
fn gzip_embedded_asset(server: TestServer) -> Result<(), Error> {
    let url = format!(
        "{}__duck-fs_v{}__/index.js",
        server.url(),
        env!("CARGO_PKG_VERSION")
    );
    let plain = reqwest::blocking::get(&url)?.text()?;
    let resp = get(&url, "gzip")?;
    assert_eq!(resp.status(), 200);
    assert_eq!(header(&resp, "content-encoding"), "gzip");
    assert!(header(&resp, "vary").contains("Accept-Encoding"));
    let body = resp.bytes()?;
    assert_eq!(decode_gzip(&body)?, plain.as_bytes());
    Ok(())
}

#[rstest]
fn gzip_webdav_xml(server: TestServer) -> Result<(), Error> {
    let plain = fetch!(b"PROPFIND", server.url())
        .header("depth", "1")
        .send()?;
    assert_eq!(plain.status(), 207);
    let plain = plain.text()?;

    let resp = fetch!(b"PROPFIND", server.url())
        .header("depth", "1")
        .header("accept-encoding", "gzip")
        .send()?;
    assert_eq!(resp.status(), 207);
    assert_eq!(header(&resp, "content-encoding"), "gzip");
    let body = resp.bytes()?;
    assert_eq!(decode_gzip(&body)?, plain.as_bytes());
    Ok(())
}

#[rstest]
fn brotli_listing_html(server: TestServer) -> Result<(), Error> {
    let plain = reqwest::blocking::get(server.url())?.text()?;
    let resp = get(server.url().as_str(), "gzip, br")?;
    assert_eq!(resp.status(), 200);
    assert_eq!(header(&resp, "content-encoding"), "br");
    let body = resp.bytes()?;
    assert_eq!(decode_brotli(&body)?, plain.as_bytes());
    Ok(())
}

#[rstest]
fn identity_without_accept_encoding(server: TestServer) -> Result<(), Error> {
    for accept_encoding in [None, Some("identity"), Some("zstd"), Some("gzip;q=0")] {
        let mut request = fetch!(b"GET", server.url());
        if let Some(accept_encoding) = accept_encoding {
            request = request.header("accept-encoding", accept_encoding);
        }
        let resp = request.send()?;
        assert_eq!(resp.status(), 200, "accept-encoding: {accept_encoding:?}");
        assert!(
            resp.headers().get("content-encoding").is_none(),
            "accept-encoding: {accept_encoding:?}"
        );
        // The representation could have been encoded for another client.
        assert!(header(&resp, "vary").contains("Accept-Encoding"));
    }
    Ok(())
}

#[rstest]
fn small_response_stays_identity(server: TestServer) -> Result<(), Error> {
    let url = format!("{}__duck-fs__/health", server.url());
    let resp = get(&url, "gzip")?;
    assert_eq!(resp.status(), 200);
    assert!(resp.headers().get("content-encoding").is_none());
    assert_eq!(resp.text()?, r#"{"status":"OK"}"#);
    Ok(())
}

#[rstest]
fn range_response_not_compressed(server: TestServer) -> Result<(), Error> {
    let content = "0123456789".repeat(500);
    std::fs::write(server.path().join("big.txt"), &content)?;
    let url = format!("{}big.txt", server.url());

    // The full representation is compressed...
    let resp = get(&url, "gzip")?;
    assert_eq!(resp.status(), 200);
    assert_eq!(header(&resp, "content-encoding"), "gzip");

    // ...but a partial one is not.
    let resp = fetch!(b"GET", &url)
        .header("range", "bytes=0-99")
        .header("accept-encoding", "gzip")
        .send()?;
    assert_eq!(resp.status(), 206);
    assert!(resp.headers().get("content-encoding").is_none());
    assert_eq!(resp.text()?, &content[..100]);
    Ok(())
}

#[rstest]
fn zip_stream_not_compressed(#[with(&["-A"])] server: TestServer) -> Result<(), Error> {
    let url = format!("{}?zip", server.url());
    let resp = get(&url, "gzip")?;
    assert_eq!(resp.status(), 200);
    assert_eq!(header(&resp, "content-type"), "application/zip");
    assert!(resp.headers().get("content-encoding").is_none());
    Ok(())
}

#[rstest]
fn not_modified_not_compressed(server: TestServer) -> Result<(), Error> {
    let url = format!("{}index.html", server.url());
    let etag = fetch!(b"HEAD", &url)
        .send()?
        .headers()
        .get("etag")
        .unwrap()
        .to_str()?
        .to_string();
    let resp = fetch!(b"GET", &url)
        .header("if-none-match", etag)
        .header("accept-encoding", "gzip")
        .send()?;
    assert_eq!(resp.status(), 304);
    assert!(resp.headers().get("content-encoding").is_none());
    Ok(())
}

#[rstest]
fn no_compress_flag(#[with(&["--no-compress"])] server: TestServer) -> Result<(), Error> {
    let resp = get(server.url().as_str(), "gzip")?;
    assert_eq!(resp.status(), 200);
    assert!(resp.headers().get("content-encoding").is_none());
    assert!(resp.headers().get("vary").is_none());
    Ok(())
}
