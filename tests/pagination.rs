mod fixtures;
mod utils;

use fixtures::{server, Error, TestServer};
use rstest::rstest;
use serde_json::Value;

fn get_json(url: &str) -> Result<Value, Error> {
    let resp = reqwest::blocking::get(url)?;
    assert_eq!(resp.status(), 200, "GET {url}");
    Ok(serde_json::from_str(&resp.text()?)?)
}

fn get_index_data(url: &str) -> Result<Value, Error> {
    let resp = reqwest::blocking::get(url)?;
    assert_eq!(resp.status(), 200, "GET {url}");
    let text = resp.text()?;
    utils::retrieve_json(&text).ok_or_else(|| "missing index data".into())
}

fn names(data: &Value) -> Vec<String> {
    data["paths"]
        .as_array()
        .expect("paths array")
        .iter()
        .map(|item| item["name"].as_str().expect("name").to_string())
        .collect()
}

fn make_files(server: &TestServer, dir: &str, count: usize) -> Result<(), Error> {
    let path = server.path().join(dir);
    std::fs::create_dir_all(&path)?;
    for i in 0..count {
        std::fs::write(path.join(format!("file-{i:04}.txt")), format!("{i}"))?;
    }
    Ok(())
}

#[rstest]
fn json_listing_is_unlimited_by_default(server: TestServer) -> Result<(), Error> {
    make_files(&server, "paged", 25)?;
    let data = get_json(&format!("{}paged/?json", server.url()))?;
    assert_eq!(data["paths"].as_array().unwrap().len(), 25);
    assert_eq!(data["page"]["offset"], 0);
    assert!(data["page"]["limit"].is_null());
    assert_eq!(data["page"]["total"], 25);
    assert!(data["page"]["next"].is_null());
    Ok(())
}

#[rstest]
fn page_boundaries(server: TestServer) -> Result<(), Error> {
    make_files(&server, "paged", 25)?;
    let url = format!("{}paged/?json", server.url());

    let first = get_json(&format!("{url}&limit=10"))?;
    assert_eq!(first["paths"].as_array().unwrap().len(), 10);
    assert_eq!(first["page"]["offset"], 0);
    assert_eq!(first["page"]["limit"], 10);
    assert_eq!(first["page"]["total"], 25);
    assert_eq!(first["page"]["next"], 10);

    let second = get_json(&format!("{url}&limit=10&offset=10"))?;
    assert_eq!(second["paths"].as_array().unwrap().len(), 10);
    assert_eq!(second["page"]["offset"], 10);
    assert_eq!(second["page"]["next"], 20);

    let last = get_json(&format!("{url}&limit=10&offset=20"))?;
    assert_eq!(last["paths"].as_array().unwrap().len(), 5);
    assert_eq!(last["page"]["offset"], 20);
    assert!(last["page"]["next"].is_null());

    // An offset past the end yields an empty page, not an error.
    let past = get_json(&format!("{url}&limit=10&offset=999"))?;
    assert!(past["paths"].as_array().unwrap().is_empty());
    assert_eq!(past["page"]["offset"], 25);
    assert!(past["page"]["next"].is_null());

    // A zero limit is valid but has no next page.
    let zero = get_json(&format!("{url}&limit=0"))?;
    assert!(zero["paths"].as_array().unwrap().is_empty());
    assert!(zero["page"]["next"].is_null());

    // A limit larger than the listing is capped by the total.
    let all = get_json(&format!("{url}&limit=1000"))?;
    assert_eq!(all["paths"].as_array().unwrap().len(), 25);
    assert!(all["page"]["next"].is_null());
    Ok(())
}

#[rstest]
fn sorted_pagination_is_stable(server: TestServer) -> Result<(), Error> {
    make_files(&server, "paged", 25)?;
    let base = format!("{}paged/?json", server.url());

    for sort in ["name", "mtime", "size"] {
        for order in ["asc", "desc"] {
            let full = names(&get_json(&format!("{base}&sort={sort}&order={order}"))?);
            assert_eq!(full.len(), 25);

            let mut paged = vec![];
            let mut offset = 0;
            loop {
                let data = get_json(&format!(
                    "{base}&sort={sort}&order={order}&limit=7&offset={offset}"
                ))?;
                paged.extend(names(&data));
                match data["page"]["next"].as_u64() {
                    Some(next) => offset = next as usize,
                    None => break,
                }
            }
            assert_eq!(paged, full, "sort={sort} order={order}");
        }
    }
    Ok(())
}

#[rstest]
#[case("limit=-1")]
#[case("limit=abc")]
#[case("limit=")]
#[case("offset=-1")]
#[case("offset=abc")]
#[case("limit=184467440737095516160")]
fn invalid_pagination_is_rejected(server: TestServer, #[case] query: &str) -> Result<(), Error> {
    let resp = reqwest::blocking::get(format!("{}?json&{query}", server.url()))?;
    assert_eq!(resp.status(), 400);
    assert_eq!(
        resp.headers()
            .get("x-duck-fs-error-code")
            .and_then(|v| v.to_str().ok()),
        Some("invalid-page")
    );
    Ok(())
}

#[rstest]
fn html_index_is_paginated_by_default(server: TestServer) -> Result<(), Error> {
    make_files(&server, "paged", 205)?;

    let data = get_index_data(&format!("{}paged/", server.url()))?;
    assert_eq!(data["paths"].as_array().unwrap().len(), 200);
    assert_eq!(data["page"]["limit"], 200);
    assert_eq!(data["page"]["total"], 205);
    assert_eq!(data["page"]["next"], 200);

    let rest = get_json(&format!("{}paged/?json&limit=200&offset=200", server.url()))?;
    assert_eq!(rest["paths"].as_array().unwrap().len(), 5);
    assert!(rest["page"]["next"].is_null());

    // No-script and JSON output keep the unlimited default.
    let all = get_json(&format!("{}paged/?json", server.url()))?;
    assert_eq!(all["paths"].as_array().unwrap().len(), 205);
    let resp = reqwest::blocking::get(format!("{}paged/?noscript", server.url()))?;
    let text = resp.text()?;
    assert!(text.contains("file-0000.txt"));
    assert!(text.contains("file-0204.txt"));
    Ok(())
}

#[rstest]
fn explicit_page_size_wins_on_html_index(server: TestServer) -> Result<(), Error> {
    make_files(&server, "paged", 25)?;
    let data = get_index_data(&format!("{}paged/?limit=5&offset=5", server.url()))?;
    assert_eq!(data["paths"].as_array().unwrap().len(), 5);
    assert_eq!(data["page"]["limit"], 5);
    assert_eq!(data["page"]["offset"], 5);
    assert_eq!(data["page"]["next"], 10);
    Ok(())
}

#[rstest]
fn simple_listing_respects_pagination(server: TestServer) -> Result<(), Error> {
    make_files(&server, "paged", 10)?;
    let resp = reqwest::blocking::get(format!("{}paged/?simple&limit=3&offset=1", server.url()))?;
    let text = resp.text()?;
    assert_eq!(text.lines().count(), 3);
    Ok(())
}
