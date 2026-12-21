mod fixtures;
mod utils;

use fixtures::{server, Error, TestServer};
use rstest::rstest;
use serde_json::Value;

fn error_code(resp: &reqwest::blocking::Response) -> Option<&str> {
    resp.headers()
        .get("x-duck-fs-error-code")
        .and_then(|v| v.to_str().ok())
}

fn search_json(server: &TestServer, query: &str) -> Result<Value, Error> {
    let resp = reqwest::blocking::get(format!("{}{}", server.url(), query))?;
    assert_eq!(resp.status(), 200, "unexpected status for {query}");
    Ok(serde_json::from_str(&resp.text()?)?)
}

fn path_names(json: &Value) -> Vec<String> {
    json["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap().to_string())
        .collect()
}

#[rstest]
fn search_substring_is_default(
    #[with(&["--allow-search"])] server: TestServer,
) -> Result<(), Error> {
    let default = search_json(&server, "?q=test.html&json")?;
    let explicit = search_json(&server, "?q=test.html&qmode=substr&json")?;
    assert_eq!(default["paths"], explicit["paths"]);
    assert_eq!(default["search"]["mode"], "substr");

    let names = path_names(&default);
    assert!(names.contains(&"test.html".to_string()));
    assert!(names.contains(&"dir1/test.html".to_string()));
    assert!(names.iter().all(|name| name.contains("test.html")));

    // The default mode is a case-insensitive substring.
    let upper = search_json(&server, "?q=TEST.HTML&json")?;
    assert_eq!(path_names(&upper).len(), names.len());
    Ok(())
}

#[rstest]
fn search_glob(#[with(&["--allow-search"])] server: TestServer) -> Result<(), Error> {
    let json = search_json(&server, "?q=*.html&qmode=glob&json")?;
    assert_eq!(json["search"]["mode"], "glob");
    let names = path_names(&json);
    assert!(names.contains(&"test.html".to_string()));
    assert!(names.contains(&"dir1/index.html".to_string()));
    assert!(names.iter().all(|name| name.ends_with(".html")));

    // Glob matching is case-insensitive too.
    let upper = search_json(&server, "?q=*.HTML&qmode=glob&json")?;
    assert_eq!(path_names(&upper), names);

    // Patterns are matched against the path relative to the search root.
    let json = search_json(&server, "?q=dir2/*.html&qmode=glob&json")?;
    let names = path_names(&json);
    assert!(!names.is_empty());
    assert!(names.iter().all(|name| name.starts_with("dir2/")));
    Ok(())
}

#[rstest]
fn search_regex(#[with(&["--allow-search"])] server: TestServer) -> Result<(), Error> {
    let json = search_json(&server, "?q=^dir2/.*[.]html$&qmode=regex&json")?;
    assert_eq!(json["search"]["mode"], "regex");
    let names = path_names(&json);
    assert!(!names.is_empty());
    assert!(names
        .iter()
        .all(|name| name.starts_with("dir2/") && name.ends_with(".html")));

    // Anchors see the whole relative path, not only the file name.
    let json = search_json(&server, "?q=^index[.]html$&qmode=regex&json")?;
    assert_eq!(path_names(&json), vec!["index.html".to_string()]);
    Ok(())
}

#[rstest]
#[case("?q=%5B&qmode=glob")]
#[case("?q=(&qmode=regex")]
#[case("?q=test&qmode=bogus")]
#[case("?q=test&limit=abc")]
#[case("?q=test&limit=0")]
fn search_invalid_query(
    #[case] query: &str,
    #[with(&["--allow-search"])] server: TestServer,
) -> Result<(), Error> {
    let resp = reqwest::blocking::get(format!("{}{}", server.url(), query))?;
    assert_eq!(resp.status(), 400, "expected a 400 for {query}");
    assert_eq!(
        error_code(&resp),
        Some("invalid-search"),
        "missing error code for {query}"
    );
    Ok(())
}

#[rstest]
fn search_limit_truncates(#[with(&["--allow-search"])] server: TestServer) -> Result<(), Error> {
    let json = search_json(&server, "?q=.html&limit=2&json")?;
    assert_eq!(path_names(&json).len(), 2);
    assert_eq!(json["search"]["limit"], 2);
    assert_eq!(json["search"]["truncated"], true);

    let resp = reqwest::blocking::get(format!("{}?q=.html&limit=2&simple", server.url()))?;
    assert_eq!(resp.status(), 200);
    assert_eq!(
        resp.headers()
            .get("x-duck-fs-search-truncated")
            .and_then(|v| v.to_str().ok()),
        Some("true")
    );
    assert_eq!(resp.text()?.trim().lines().count(), 2);

    let resp = reqwest::blocking::get(format!("{}?q=.html&limit=2&noscript", server.url()))?;
    assert!(resp.text()?.contains("Showing the first 2 results"));
    Ok(())
}

#[rstest]
fn search_limit_not_reached(#[with(&["--allow-search"])] server: TestServer) -> Result<(), Error> {
    // The default limit is reported even when it is not reached.
    let json = search_json(&server, "?q=index.html&json")?;
    assert_eq!(json["search"]["limit"], 1000);
    assert_eq!(json["search"]["truncated"], false);

    let json = search_json(&server, "?q=index.html&limit=5000&json")?;
    assert_eq!(json["search"]["limit"], 5000);
    assert_eq!(json["search"]["truncated"], false);
    Ok(())
}

#[rstest]
fn search_hidden_entries_default(
    #[with(&["--allow-search"])] server: TestServer,
) -> Result<(), Error> {
    let json = search_json(&server, "?q=index.html&json")?;
    assert!(path_names(&json).contains(&".git/index.html".to_string()));
    Ok(())
}

#[rstest]
fn search_hidden_entries_excluded(
    #[with(&["--allow-search", "--hidden", ".git"])] server: TestServer,
) -> Result<(), Error> {
    let json = search_json(&server, "?q=**/index.html&qmode=glob&json")?;
    let names = path_names(&json);
    assert!(!names.is_empty());
    assert!(names.iter().all(|name| !name.starts_with(".git/")));
    Ok(())
}

#[rstest]
fn search_respects_access_rules(
    #[with(&["--auth", "user:pass@/dir1:rw,/dir2:rw", "-A"])] server: TestServer,
) -> Result<(), Error> {
    let resp = fetch!(b"GET", format!("{}?q=test.html&json", server.url()))
        .basic_auth("user", Some("pass"))
        .send()?;
    assert_eq!(resp.status(), 200);
    let json: Value = serde_json::from_str(&resp.text()?)?;
    let names = path_names(&json);
    assert!(!names.is_empty());
    assert!(names
        .iter()
        .all(|name| name.starts_with("dir1/") || name.starts_with("dir2/")));
    Ok(())
}
