//! Smoke tests against a real Matomo. Opt-in: every test is `#[ignore]`, CI
//! never runs them, and each one skips when `MATOMO_LIVE_ID_SITE` is not set.
//!
//! They read `MATOMO_URL` and `MATOMO_TOKEN_AUTH` from your environment. Set
//! them and `MATOMO_LIVE_ID_SITE` (a site the token can view) in
//! `mise.local.toml` (from `mise.local.toml.example`), then:
//!
//! ```bash
//! mise exec -- cargo test --test live -- --ignored
//! ```
//!
//! They are safe on a production instance: every command reads
//! (decision 1), and the requests ask for a few rows.

use serde_json::Value;
use std::process::Command;

/// Runs the command with the developer's own environment, and returns the
/// parsed stdout. `None` when `MATOMO_LIVE_ID_SITE` is not set.
fn live(args: &[&str]) -> Option<Value> {
    let Ok(site) = std::env::var("MATOMO_LIVE_ID_SITE") else {
        eprintln!("skipped: set MATOMO_LIVE_ID_SITE to run this test");
        return None;
    };
    let out = Command::new(env!("CARGO_BIN_EXE_matomo-cli"))
        .args(args)
        .env("MATOMO_ID_SITE", site)
        .output()
        .unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}: {stderr}");
    Some(serde_json::from_slice(&out.stdout).unwrap())
}

fn live_site() -> u64 {
    std::env::var("MATOMO_LIVE_ID_SITE")
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
#[ignore = "live: needs MATOMO_URL, MATOMO_TOKEN_AUTH and MATOMO_LIVE_ID_SITE"]
fn matomo_version() {
    if let Some(version) = live(&["matomo-version"]) {
        assert!(version["value"].is_string(), "{version}");
    }
}

#[test]
#[ignore = "live: needs MATOMO_URL, MATOMO_TOKEN_AUTH and MATOMO_LIVE_ID_SITE"]
fn sites_list_holds_the_live_site() {
    if let Some(sites) = live(&["sites", "list"]) {
        let ids: Vec<u64> = sites
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|s| s["idsite"].as_u64())
            .collect();
        assert!(ids.contains(&live_site()), "{ids:?}");
    }
}

#[test]
#[ignore = "live: needs MATOMO_URL, MATOMO_TOKEN_AUTH and MATOMO_LIVE_ID_SITE"]
fn the_report_catalog_names_visits_summary() {
    if let Some(reports) = live(&["reports", "list", "--hide-metrics-doc"]) {
        assert!(
            reports
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["module"] == "VisitsSummary" && r["action"] == "get"),
            "{reports}"
        );
    }
}

#[test]
#[ignore = "live: needs MATOMO_URL, MATOMO_TOKEN_AUTH and MATOMO_LIVE_ID_SITE"]
fn a_report_per_day_is_keyed_by_date() {
    if let Some(visits) = live(&[
        "report",
        "VisitsSummary.getVisits",
        "--period",
        "day",
        "--date",
        "last3",
    ]) {
        assert_eq!(visits.as_object().unwrap().len(), 3, "{visits}");
    }
}

#[test]
#[ignore = "live: needs MATOMO_URL, MATOMO_TOKEN_AUTH and MATOMO_LIVE_ID_SITE"]
fn a_flat_report_honours_the_limit() {
    if let Some(rows) = live(&[
        "report",
        "Actions.getPageUrls",
        "--period",
        "month",
        "--date",
        "today",
        "--flat",
        "--filter-limit",
        "3",
    ]) {
        assert!(rows.as_array().unwrap().len() <= 3, "{rows}");
    }
}

#[test]
#[ignore = "live: needs MATOMO_URL, MATOMO_TOKEN_AUTH and MATOMO_LIVE_ID_SITE"]
fn live_counters_and_segments() {
    if let Some(counters) = live(&["live", "counters", "--last-minutes", "30"]) {
        assert!(counters[0]["visits"].is_number(), "{counters}");
    }
    if let Some(segments) = live(&["segments", "metadata"]) {
        assert_ne!(segments, serde_json::json!([]), "no segment names");
    }
    if let Some(goals) = live(&["goals", "list"]) {
        assert!(goals.is_array() || goals.is_object(), "{goals}");
    }
}
