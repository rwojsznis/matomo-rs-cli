//! The shared harness: run the real binary against a mock Matomo.

// Each test file compiles this module on its own and uses part of it, so the
// rest is dead code in that file.
#![allow(dead_code)]

use httptest::matchers::{all_of, contains, eq, request};
use httptest::{Expectation, ExpectationBuilder, Server};
use serde_json::Value;
use std::process::Command;

/// A token that must never appear in any output (decision 6).
pub(crate) const SENTINEL_TOKEN: &str = "sentinel-token-7f3a";

/// Every variable the CLI reads, removed so that the developer's own token
/// and settings cannot leak into a test. ureq reads the proxy variables.
const ENV: [&str; 11] = [
    "MATOMO_URL",
    "MATOMO_TOKEN_AUTH",
    "MATOMO_ID_SITE",
    "MATOMO_LIVE_ID_SITE",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
];

/// The binary, with every variable of `ENV` removed.
///
/// Never `env_clear()`: it removes `LLVM_PROFILE_FILE`, and cargo-llvm-cov
/// then loses the coverage of the spawned binary (decision 12).
pub(crate) fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_matomo-cli"));
    for var in ENV {
        cmd.env_remove(var);
    }
    cmd
}

#[derive(Debug)]
pub(crate) struct Run {
    pub(crate) code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Run {
    /// stdout as one JSON value.
    pub(crate) fn json(&self) -> Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {:?}", self.stdout))
    }

    /// Every stdout line as JSON.
    pub(crate) fn json_lines(&self) -> Vec<Value> {
        self.stdout
            .lines()
            .map(|line| {
                serde_json::from_str(line)
                    .unwrap_or_else(|e| panic!("stdout line is not JSON ({e}): {line:?}"))
            })
            .collect()
    }

    /// Every stderr line as JSON. Decision 5: errors, warnings and the
    /// `--verbose` lines are all one JSON value per line.
    pub(crate) fn stderr_lines(&self) -> Vec<Value> {
        self.stderr
            .lines()
            .map(|line| {
                serde_json::from_str(line)
                    .unwrap_or_else(|e| panic!("stderr line is not JSON ({e}): {line:?}"))
            })
            .collect()
    }

    /// The `error` object of the one error line, which comes last.
    pub(crate) fn error(&self) -> Value {
        let lines = self.stderr_lines();
        let last = lines.last().expect("an error line on stderr");
        last.get("error")
            .unwrap_or_else(|| panic!("the last stderr line is not an error: {last}"))
            .clone()
    }

    /// The kinds of the warning lines, in order.
    pub(crate) fn warnings(&self) -> Vec<String> {
        self.stderr_lines()
            .iter()
            .filter_map(|line| line.pointer("/warning/kind"))
            .map(|kind| kind.as_str().unwrap().to_owned())
            .collect()
    }
}

pub(crate) fn run(args: &[&str], env: &[(&str, &str)]) -> Run {
    let mut cmd = cli();
    cmd.args(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("the binary runs");
    Run {
        code: out.status.code().expect("an exit code, not a signal"),
        stdout: String::from_utf8(out.stdout).expect("stdout is UTF-8"),
        stderr: String::from_utf8(out.stderr).expect("stderr is UTF-8"),
    }
}

/// The `--url` for a mock server.
pub(crate) fn url(server: &Server) -> String {
    server.url_str("/")
}

/// Runs against `server` with the sentinel token.
pub(crate) fn run_api(server: &Server, args: &[&str]) -> Run {
    let url = url(server);
    let mut all = args.to_vec();
    all.extend(["--url", &url]);
    run(&all, &[("MATOMO_TOKEN_AUTH", SENTINEL_TOKEN)])
}

/// Runs a `--dry-run` against a URL nothing listens on, and returns the
/// request it prints.
pub(crate) fn dry_run(args: &[&str]) -> Value {
    let mut all = args.to_vec();
    all.extend(["--dry-run", "--url", "https://example.matomo.cloud/"]);
    let out = run(&all, &[]);
    assert_eq!(out.code, 0, "{out:?}");
    out.json()
}

/// Asserts that no secret is in either stream.
pub(crate) fn assert_no_secret(run: &Run, secrets: &[&str]) {
    for secret in secrets.iter().chain(&[SENTINEL_TOKEN]) {
        assert!(
            !run.stdout.contains(secret),
            "stdout has {secret}: {}",
            run.stdout
        );
        assert!(
            !run.stderr.contains(secret),
            "stderr has {secret}: {}",
            run.stderr
        );
    }
}

/// The query string of a request for `method` with `params` (encoded, as on
/// the wire; `""` for none).
pub(crate) fn query(method: &str, params: &str) -> String {
    let mut query = format!("module=API&method={method}&format=JSON");
    if !params.is_empty() {
        query.push('&');
        query.push_str(params);
    }
    query
}

/// Expects one POST of `method` with exactly `params` after the fixed three,
/// and a body that is the sentinel token and nothing else (decision 6).
pub(crate) fn expect_api(method: &str, params: &str) -> ExpectationBuilder {
    Expectation::matching(all_of![
        request::method_path("POST", "/index.php"),
        request::query(eq(query(method, params))),
        request::headers(contains((
            "content-type",
            "application/x-www-form-urlencoded"
        ))),
        request::headers(contains(("accept", "application/json"))),
        request::body(format!("token_auth={SENTINEL_TOKEN}")),
    ])
}

/// Runs `args` against a mock that expects exactly `method` and `params`
/// and answers `body`; asserts exit 0, stdout equal to the body, and no
/// token in the output (decision 12).
pub(crate) fn assert_call(args: &[&str], method: &str, params: &str, body: &str) -> Run {
    let server = Server::run();
    server.expect(
        expect_api(method, params)
            .respond_with(httptest::responders::status_code(200).body(body.to_owned())),
    );
    let out = run_api(&server, args);
    assert_eq!(out.code, 0, "{out:?}");
    let want: Value = serde_json::from_str(body).expect("the mock body is JSON");
    assert_eq!(out.json(), want);
    assert_no_secret(&out, &[]);
    out
}
