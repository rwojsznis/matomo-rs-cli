//! A reader that quits early (`| head`) closes the pipe.
//!
//! Rust ignores `SIGPIPE`, so the failed write comes back as an error and
//! `println!` panics on it. That is not a failure: the output simply has
//! nowhere left to go.

mod common;

use common::{SENTINEL_TOKEN, cli, expect_api, url};
use httptest::Server;
use httptest::responders::status_code;
use std::io::Read;
use std::process::Stdio;

/// Runs the binary with its stdout already closed, and checks that it exits 0
/// without a panic.
fn closed_stdout(server: &Server, args: &[&str]) {
    let mut child = cli()
        .args(args)
        .args(["--url", &url(server)])
        .env("MATOMO_TOKEN_AUTH", SENTINEL_TOKEN)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    drop(child.stdout.take());
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .expect("stderr is piped")
        .read_to_string(&mut stderr)
        .expect("stderr reads");
    let status = child.wait().expect("the child exits");

    assert!(
        !stderr.contains("panicked"),
        "panicked on a closed pipe:\n{stderr}"
    );
    assert_eq!(status.code(), Some(0), "{stderr}");
}

#[test]
fn a_closed_stdout_is_not_a_panic_in_json_or_jsonl() {
    // More than a pipe buffer, so the writes fail rather than fill it.
    let rows: Vec<String> = (0..20_000)
        .map(|i| format!(r#"{{"label":"/page/{i}","nb_visits":{i}}}"#))
        .collect();
    let body = format!("[{}]", rows.join(","));
    let server = Server::run();
    server.expect(
        expect_api(
            "Actions.getPageUrls",
            "idSite=1&period=month&date=today&flat=1&filter_limit=-1",
        )
        .times(2)
        .respond_with(status_code(200).body(body)),
    );
    let args = [
        "report",
        "Actions.getPageUrls",
        "--id-site",
        "1",
        "--period",
        "month",
        "--date",
        "today",
        "--flat",
        "--filter-limit",
        "-1",
    ];
    closed_stdout(&server, &args);
    let mut jsonl = args.to_vec();
    jsonl.extend(["--format", "jsonl"]);
    closed_stdout(&server, &jsonl);
}
