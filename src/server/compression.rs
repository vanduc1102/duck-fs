use super::*;

use async_compression::tokio::bufread::{BrotliEncoder, GzipEncoder};
use http_body_util::BodyDataStream;
use hyper::body::Body;
use hyper::header::{ACCEPT_RANGES, CONTENT_ENCODING, VARY};
use tokio::io::BufReader;

/// Responses smaller than this are sent as-is: the encoding overhead would
/// outweigh the savings.
const MIN_COMPRESS_SIZE: u64 = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ContentEncoding {
    Brotli,
    Gzip,
}

impl ContentEncoding {
    fn as_str(self) -> &'static str {
        match self {
            Self::Brotli => "br",
            Self::Gzip => "gzip",
        }
    }
}

/// Re-encode a compressible response body for the best encoding the client
/// accepts.
///
/// Runs after the handler has produced the response, so every text response
/// (listings, JSON APIs, WebDAV XML, embedded assets, text files) is covered.
/// `request_has_range` is true when the request carried a `Range` header: a
/// partial representation is never re-encoded.
pub(super) fn compress_response(
    accept_encoding: Option<&HeaderValue>,
    request_has_range: bool,
    res: &mut Response,
) {
    let status = res.status();
    if !status.is_success()
        || status == StatusCode::NO_CONTENT
        || status == StatusCode::PARTIAL_CONTENT
        || request_has_range
    {
        return;
    }
    if res.headers().contains_key(CONTENT_ENCODING) || res.headers().contains_key(CONTENT_RANGE) {
        return;
    }
    let Some(content_type) = res
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
    else {
        return;
    };
    if !is_compressible_content_type(content_type) {
        return;
    }
    // The representation depends on Accept-Encoding even when this client
    // gets the identity encoding, so caches must key on it.
    append_vary_accept_encoding(res.headers_mut());

    let Some(encoding) = accept_encoding
        .and_then(|value| value.to_str().ok())
        .and_then(preferred_encoding)
    else {
        return;
    };

    // A HEAD response advertises the headers of the equivalent GET but has no
    // body to encode.
    let body_size = res.body().size_hint().exact();
    if body_size == Some(0) {
        return;
    }
    let size = body_size.or_else(|| {
        res.headers()
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok())
    });
    if size.is_some_and(|size| size < MIN_COMPRESS_SIZE) {
        return;
    }

    let body = std::mem::replace(res.body_mut(), body_full(""));
    *res.body_mut() = encode_body(body, encoding);
    let headers = res.headers_mut();
    headers.insert(
        CONTENT_ENCODING,
        HeaderValue::from_static(encoding.as_str()),
    );
    // The length and ranges describe the identity representation.
    headers.remove(CONTENT_LENGTH);
    headers.remove(ACCEPT_RANGES);
}

fn is_compressible_content_type(value: &str) -> bool {
    let mime = value
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    mime.starts_with("text/")
        || matches!(
            mime.as_str(),
            "application/json"
                | "application/xml"
                | "application/javascript"
                | "application/x-javascript"
                | "application/ecmascript"
                | "application/xhtml+xml"
                | "image/svg+xml"
        )
}

/// Quality value `accept_encoding` assigns to `encoding`, defaulting to the
/// wildcard entry and then to "not acceptable".
fn encoding_quality(accept_encoding: &str, encoding: &str) -> f32 {
    let mut explicit = None;
    let mut wildcard = None;
    for item in accept_encoding.split(',') {
        let mut parts = item.split(';');
        let name = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        let mut quality = 1.0;
        for param in parts {
            let Some((key, value)) = param.split_once('=') else {
                continue;
            };
            if key.trim().eq_ignore_ascii_case("q") {
                quality = value.trim().parse().unwrap_or(0.0);
            }
        }
        if name == "*" {
            wildcard = Some(quality);
        } else if name == encoding {
            explicit = Some(quality);
        }
    }
    explicit.or(wildcard).unwrap_or(0.0)
}

/// Pick the supported encoding with the highest quality. Brotli is listed
/// first so it wins ties; `gzip` must then be strictly better to replace it.
fn preferred_encoding(accept_encoding: &str) -> Option<ContentEncoding> {
    let mut best: Option<(ContentEncoding, f32)> = None;
    for encoding in [ContentEncoding::Brotli, ContentEncoding::Gzip] {
        let quality = encoding_quality(accept_encoding, encoding.as_str());
        if quality > 0.0 && best.is_none_or(|(_, best_quality)| quality > best_quality) {
            best = Some((encoding, quality));
        }
    }
    best.map(|(encoding, _)| encoding)
}

fn append_vary_accept_encoding(headers: &mut HeaderMap<HeaderValue>) {
    let already_listed = headers.get_all(VARY).iter().any(|value| {
        value.to_str().is_ok_and(|value| {
            value
                .split(',')
                .map(str::trim)
                .any(|name| name == "*" || name.eq_ignore_ascii_case("accept-encoding"))
        })
    });
    if !already_listed {
        headers.append(VARY, HeaderValue::from_static("Accept-Encoding"));
    }
}

fn encode_body(
    body: BoxBody<Bytes, anyhow::Error>,
    encoding: ContentEncoding,
) -> BoxBody<Bytes, anyhow::Error> {
    let reader = StreamReader::new(BodyDataStream::new(body).map_err(io::Error::other));
    match encoding {
        ContentEncoding::Brotli => encode_reader(BrotliEncoder::new(BufReader::new(reader))),
        ContentEncoding::Gzip => encode_reader(GzipEncoder::new(BufReader::new(reader))),
    }
}

fn encode_reader<R>(reader: R) -> BoxBody<Bytes, anyhow::Error>
where
    R: tokio::io::AsyncRead + Send + Sync + 'static,
{
    let stream = ReaderStream::new(reader);
    StreamBody::new(stream.map_ok(Frame::data).map_err(anyhow::Error::new)).boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefer_accepted_encoding() {
        assert_eq!(preferred_encoding("gzip"), Some(ContentEncoding::Gzip));
        assert_eq!(preferred_encoding("br"), Some(ContentEncoding::Brotli));
        assert_eq!(
            preferred_encoding("gzip, br"),
            Some(ContentEncoding::Brotli)
        );
        assert_eq!(
            preferred_encoding("gzip;q=1, br;q=0.5"),
            Some(ContentEncoding::Gzip)
        );
        assert_eq!(preferred_encoding("*"), Some(ContentEncoding::Brotli));
        assert_eq!(
            preferred_encoding("*;q=0.1, gzip;q=0"),
            Some(ContentEncoding::Brotli)
        );
        assert_eq!(preferred_encoding("identity"), None);
        assert_eq!(preferred_encoding("gzip;q=0"), None);
        assert_eq!(preferred_encoding("zstd"), None);
        assert_eq!(preferred_encoding(""), None);
    }

    #[test]
    fn classify_content_types() {
        assert!(is_compressible_content_type("text/html; charset=utf-8"));
        assert!(is_compressible_content_type("text/css; charset=UTF-8"));
        assert!(is_compressible_content_type(
            "application/javascript; charset=UTF-8"
        ));
        assert!(is_compressible_content_type("application/json"));
        assert!(is_compressible_content_type(
            "application/xml; charset=utf-8"
        ));
        assert!(is_compressible_content_type("image/svg+xml"));
        assert!(!is_compressible_content_type("application/zip"));
        assert!(!is_compressible_content_type("image/png"));
        assert!(!is_compressible_content_type("application/octet-stream"));
    }
}
