//! `sites`: method, query and token for each leaf.

mod common;

use common::{assert_call, run_api};
use httptest::Server;

const SITES: &str = r#"[{"idsite":1,"name":"Shop","main_url":"https://shop.example.com"},{"idsite":3,"name":"Blog","main_url":"https://blog.example.com"}]"#;

#[test]
fn list_sends_no_params_and_jsonl_prints_one_site_per_line() {
    assert_call(
        &["sites", "list"],
        "SitesManager.getSitesWithAtLeastViewAccess",
        "",
        SITES,
    );
    let out = assert_call(
        &["sites", "list", "--limit", "1"],
        "SitesManager.getSitesWithAtLeastViewAccess",
        "limit=1",
        SITES,
    );
    assert!(
        out.stdout.starts_with("[\n  {\n    \"idsite\": 1,"),
        "{}",
        out.stdout
    );

    let server = Server::run();
    server.expect(
        common::expect_api("SitesManager.getSitesWithAtLeastViewAccess", "")
            .respond_with(httptest::responders::status_code(200).body(SITES)),
    );
    let lines = run_api(&server, &["sites", "list", "--format", "jsonl"]).json_lines();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1]["name"], "Blog");
}

#[test]
fn get_and_urls_send_the_site_id() {
    assert_call(
        &["sites", "get", "3"],
        "SitesManager.getSiteFromId",
        "idSite=3",
        r#"{"idsite":3,"name":"Blog"}"#,
    );
    assert_call(
        &["sites", "urls", "3"],
        "SitesManager.getSiteUrlsFromId",
        "idSite=3",
        r#"["https://blog.example.com","https://www.blog.example.com"]"#,
    );
}

#[test]
fn search_sends_the_pattern_and_the_limit() {
    assert_call(
        &["sites", "search", "blog example", "--limit", "5"],
        "SitesManager.getPatternMatchSites",
        "pattern=blog+example&limit=5",
        r#"[{"idsite":3}]"#,
    );
}

#[test]
fn a_site_id_must_be_a_positive_number() {
    // No expectations: a request would fail the test when `server` drops.
    let server = Server::run();
    for bad in ["0", "-1", "x"] {
        let out = run_api(&server, &["sites", "get", bad]);
        assert_eq!(out.code, 2, "{bad}: {out:?}");
        assert_eq!(out.stdout, "");
    }
}
