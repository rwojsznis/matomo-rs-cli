//! Every error path: one JSON line on stderr, nothing on stdout, the exit code
//! of decision 5, and never the token (decision 6).

mod common;

use common::{Run, SENTINEL_TOKEN, assert_no_secret, expect_api, run, run_api, url};
use httptest::Server;
use httptest::responders::{delay_and_then, status_code};
use serde_json::json;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

fn version(server: &Server, extra: &[&str]) -> Run {
    let mut args = vec!["matomo-version"];
    args.extend_from_slice(extra);
    run_api(server, &args)
}

/// The checks every error shares.
fn assert_error(out: &Run, code: i32, kind: &str) -> serde_json::Value {
    assert_eq!(out.code, code, "{out:?}");
    assert_eq!(out.stdout, "", "an error prints nothing on stdout");
    assert_no_secret(out, &[]);
    let error = out.error();
    assert_eq!(error["kind"], kind, "{error}");
    assert!(error["message"].is_string(), "{error}");
    error
}

fn matomo_error(message: &str) -> String {
    json!({"result": "error", "message": message}).to_string()
}

/// Expects one `API.getMatomoVersion` that answers `status` and `body`.
fn answering(status: u16, body: String) -> Server {
    let server = Server::run();
    server.expect(
        expect_api("API.getMatomoVersion", "").respond_with(status_code(status).body(body)),
    );
    server
}

#[test]
fn a_refused_token_is_an_auth_error_with_exit_4() {
    let server = answering(
        401,
        matomo_error(
            "Unable to authenticate with the provided token. It is either invalid or expired.",
        ),
    );
    let out = version(&server, &[]);
    let error = assert_error(&out, 4, "auth");
    assert_eq!(out.stderr.lines().count(), 1);
    assert_eq!(error["status"], 401);
    assert_eq!(error["body"]["result"], "error");
    assert!(
        error["hint"].as_str().unwrap().contains("Auth tokens"),
        "{error}"
    );
    assert_eq!(
        error["request"],
        json!({
            "method": "API.getMatomoVersion",
            "url": format!("{}index.php?module=API&method=API.getMatomoVersion&format=JSON", url(&server)),
        })
    );
}

#[test]
fn no_access_to_a_site_is_an_api_error_with_a_hint() {
    let server = Server::run();
    server.expect(
        expect_api("SitesManager.getSiteFromId", "idSite=1")
            .respond_with(status_code(401).body(matomo_error(
            "You can't access this resource as it requires 'view' access for the website id = 1.",
        ))),
    );
    let error = assert_error(&run_api(&server, &["sites", "get", "1"]), 1, "api");
    assert!(
        error["hint"].as_str().unwrap().contains("sites list"),
        "{error}"
    );
}

#[test]
fn an_error_body_with_status_200_is_still_an_error() {
    let server = Server::run();
    server.expect(
        expect_api(
            "VisitsSummary.get",
            "idSite=1&period=day&date=2026-13-01",
        )
        .respond_with(status_code(200).body(matomo_error(
            "Date format must be: YYYY-MM-DD, or 'today' or 'yesterday' or any keyword supported by the strtotime function",
        ))),
    );
    let out = run_api(
        &server,
        &[
            "report",
            "VisitsSummary.get",
            "--id-site",
            "1",
            "--period",
            "day",
            "--date",
            "2026-13-01",
        ],
    );
    let error = assert_error(&out, 1, "api");
    assert_eq!(error["status"], 200);
    assert!(
        error["hint"].as_str().unwrap().contains("previousN"),
        "{error}"
    );
}

#[test]
fn a_page_that_is_not_matomo_says_to_check_the_url() {
    let error = assert_error(
        &version(&answering(404, "<html>Not Found</html>".into()), &[]),
        1,
        "api",
    );
    assert_eq!(error["body"], "<html>Not Found</html>");
    assert!(
        error["hint"].as_str().unwrap().contains("Matomo root"),
        "{error}"
    );

    let error = assert_error(
        &version(&answering(200, "<html>Welcome</html>".into()), &[]),
        3,
        "decode",
    );
    assert!(
        error["hint"].as_str().unwrap().contains("Matomo root"),
        "{error}"
    );
}

#[test]
fn a_503_is_retried_with_a_warning() {
    let server = Server::run();
    server.expect(
        expect_api("API.getMatomoVersion", "")
            .times(2)
            .respond_with(httptest::cycle![
                status_code(503),
                status_code(200).body(r#"{"value":"6.1.0"}"#),
            ]),
    );
    let out = version(&server, &["--retries", "1"]);
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(out.warnings(), ["retry"]);
    assert_eq!(out.json(), json!({"value": "6.1.0"}));
    assert_no_secret(&out, &[]);
}

#[test]
fn retries_run_out_into_the_last_error() {
    let server = Server::run();
    server.expect(
        expect_api("API.getMatomoVersion", "")
            .times(1)
            .respond_with(status_code(429).body(matomo_error("Too many requests"))),
    );
    let error = assert_error(&version(&server, &["--retries", "0"]), 1, "api");
    assert!(
        error["hint"].as_str().unwrap().contains("rate-limiting"),
        "{error}"
    );
}

#[test]
fn no_answer_within_the_timeout_is_a_timeout_error() {
    let server = Server::run();
    server.expect(
        expect_api("API.getMatomoVersion", "")
            .respond_with(delay_and_then(Duration::from_secs(3), status_code(200))),
    );
    let error = assert_error(&version(&server, &["--timeout", "1"]), 3, "timeout");
    assert_eq!(error["message"], "no response within 1 s");
}

#[test]
fn a_refused_connection_is_a_transport_error() {
    // Nothing listens on port 1.
    let out = run(
        &["matomo-version", "--url", "http://127.0.0.1:1/"],
        &[("MATOMO_TOKEN_AUTH", SENTINEL_TOKEN)],
    );
    let error = assert_error(&out, 3, "transport");
    assert_eq!(
        error["request"]["url"],
        "http://127.0.0.1:1/index.php?module=API&method=API.getMatomoVersion&format=JSON"
    );
}

#[test]
fn a_body_cut_short_is_a_transport_error() {
    // httptest always sends the whole body, so this server is a raw socket:
    // it promises 100 bytes, sends one, and closes the connection.
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let port = listener.local_addr().expect("a bound port").port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("one connection");
        let mut request = Vec::new();
        let mut byte = [0_u8];
        while !request.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).expect("the request reads");
            request.push(byte[0]);
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{")
            .expect("the answer writes");
    });
    let base = format!("http://127.0.0.1:{port}/");

    let out = run(
        &["matomo-version", "--url", &base],
        &[("MATOMO_TOKEN_AUTH", SENTINEL_TOKEN)],
    );

    server.join().expect("the server thread ends");
    assert_error(&out, 3, "transport");
}

#[test]
fn a_missing_or_bad_url_is_a_config_error_that_sends_nothing() {
    let cases: [(&[&str], &str); 4] = [
        (&["matomo-version"], "MATOMO_URL"),
        (
            &["matomo-version", "--url", "ftp://example.com/"],
            "http or https",
        ),
        (
            &[
                "matomo-version",
                "--url",
                "https://admin:hunter2@example.com/",
            ],
            "password",
        ),
        (
            &["matomo-version", "--url", "https://example.com/?idSite=1"],
            "query",
        ),
    ];
    for (args, needle) in cases {
        let out = run(args, &[("MATOMO_TOKEN_AUTH", SENTINEL_TOKEN)]);
        let error = assert_error(&out, 2, "config");
        assert!(
            error["message"].as_str().unwrap().contains(needle),
            "{error}"
        );
        assert_no_secret(&out, &["hunter2"]);
    }
}

#[test]
fn no_token_is_an_auth_error_that_says_where_to_get_one() {
    // No expectations: a request would fail the test when `server` drops.
    let server = Server::run();
    for env in [&[][..], &[("MATOMO_TOKEN_AUTH", "")]] {
        let out = run(&["matomo-version", "--url", &url(&server)], env);
        let error = assert_error(&out, 4, "auth");
        assert!(
            error["hint"]
                .as_str()
                .unwrap()
                .contains("MATOMO_TOKEN_AUTH"),
            "{error}"
        );
        assert_eq!(error["request"]["method"], "API.getMatomoVersion");
    }
}

#[test]
fn the_token_flag_works_and_stays_out_of_the_output() {
    let server = answering(200, r#"{"value":"6.1.0"}"#.into());
    let out = run(
        &[
            "matomo-version",
            "--url",
            &url(&server),
            "--token-auth",
            SENTINEL_TOKEN,
            "--verbose",
        ],
        &[],
    );
    assert_eq!(out.code, 0, "{out:?}");
    assert_no_secret(&out, &[]);
}

#[test]
fn verbose_logs_each_request_and_response_as_json() {
    let server = answering(200, r#"{"value":"6.1.0"}"#.into());
    let out = version(&server, &["--verbose"]);
    assert_eq!(out.code, 0, "{out:?}");
    let lines = out.stderr_lines();
    assert_eq!(lines.len(), 2, "{out:?}");
    assert_eq!(lines[0]["request"]["method"], "API.getMatomoVersion");
    assert_eq!(lines[1]["response"]["status"], 200);
    assert!(lines[1]["response"]["ms"].is_u64());
    assert_no_secret(&out, &[]);

    let refused = run(
        &[
            "matomo-version",
            "--verbose",
            "--url",
            "http://127.0.0.1:1/",
        ],
        &[("MATOMO_TOKEN_AUTH", SENTINEL_TOKEN)],
    );
    assert_eq!(refused.stderr_lines()[1]["response"]["status"], "transport");
}

#[test]
fn dry_run_needs_no_token_and_prints_the_request() {
    let out = run(
        &[
            "sites",
            "get",
            "3",
            "--dry-run",
            "--url",
            "https://example.matomo.cloud",
        ],
        &[],
    );
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(
        out.json(),
        json!({
            "method": "SitesManager.getSiteFromId",
            "url": "https://example.matomo.cloud/index.php?module=API&method=SitesManager.getSiteFromId&format=JSON&idSite=3"
        })
    );
    let line = run(
        &[
            "sites",
            "get",
            "3",
            "--dry-run",
            "--format",
            "jsonl",
            "--url",
            "https://example.matomo.cloud",
        ],
        &[("MATOMO_TOKEN_AUTH", SENTINEL_TOKEN)],
    );
    assert_eq!(line.json_lines().len(), 1);
    assert_no_secret(&line, &[]);
}
