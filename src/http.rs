//! The one HTTP client (decision 2): the token in the POST body, a timeout,
//! retries on 429 and gateway errors (decision 11), and the `--verbose` lines
//! (decision 7).

use crate::api::ApiRequest;
use crate::errln;
use crate::error::{Error, describe, is_error_body};
use crate::output::warn;
use serde_json::{Value, json};
use std::fmt;
use std::time::{Duration, Instant};

/// The statuses worth a retry: rate limiting, and a proxy or load balancer
/// that lost Matomo for a moment. A 500 is not here: from Matomo it is
/// mostly a PHP error, and the same request fails the same way.
const RETRY_STATUSES: [u16; 4] = [429, 502, 503, 504];
/// The first backoff; it doubles on each retry.
const RETRY_BASE: Duration = Duration::from_millis(500);
/// The longest `Retry-After` we wait for.
const RETRY_AFTER_MAX: u64 = 60;
/// ureq's default body limit is 10 MiB. A flat report with
/// `--filter-limit -1` can pass that.
const BODY_MAX: u64 = 512 * 1024 * 1024;

/// The `token_auth`. Its `Debug` hides it, and it has no `Display`
/// (decision 6).
pub struct Token(String);

impl Token {
    #[must_use]
    pub fn new(value: String) -> Self {
        Token(value)
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(..)")
    }
}

pub struct Http {
    agent: ureq::Agent,
    timeout: Duration,
    retries: u32,
    verbose: bool,
}

impl fmt::Debug for Http {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Http")
            .field("timeout", &self.timeout)
            .field("retries", &self.retries)
            .field("verbose", &self.verbose)
            .finish_non_exhaustive()
    }
}

/// One answer: the status, `Retry-After` in seconds, and the body.
struct Answer {
    status: u16,
    retry_after: Option<u64>,
    body: Vec<u8>,
}

impl Http {
    #[must_use]
    pub fn new(timeout: Duration, retries: u32, verbose: bool, user_agent: &str) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .user_agent(user_agent)
            .build();
        Http {
            agent: ureq::Agent::new_with_config(config),
            timeout,
            retries,
            verbose,
        }
    }

    /// Sends one request and returns the JSON of its answer. A 429 or a
    /// gateway error is retried up to `--retries` times, after `Retry-After`
    /// or an exponential backoff.
    ///
    /// # Errors
    ///
    /// `api` (or `auth`) for a non-2xx answer or a 2xx with Matomo's error
    /// body; `transport`, `timeout` or `decode` otherwise. The error carries
    /// the request.
    pub fn send(&self, request: &ApiRequest, token: &Token) -> Result<Value, Error> {
        let mut attempt = 0;
        loop {
            let answer = self.logged(request, token).map_err(|e| e.at(request))?;
            if (200..300).contains(&answer.status) {
                let value: Value = serde_json::from_slice(&answer.body).map_err(|e| {
                    Error::decode(format!("the response is not JSON: {e}"))
                        .with_hint(
                            "Check that --url (MATOMO_URL) is the Matomo root: something \
                             answered, but not with Matomo's JSON.",
                        )
                        .at(request)
                })?;
                if is_error_body(&value) {
                    return Err(Error::api(answer.status, &answer.body).at(request));
                }
                return Ok(value);
            }
            if attempt < self.retries && RETRY_STATUSES.contains(&answer.status) {
                let delay = answer
                    .retry_after
                    .map_or(RETRY_BASE * 2_u32.pow(attempt), |s| {
                        Duration::from_secs(s.min(RETRY_AFTER_MAX))
                    });
                attempt += 1;
                warn(
                    "retry",
                    &format!(
                        "{} answered {}; retry {attempt} of {} in {:.1} s",
                        request.method().as_str(),
                        answer.status,
                        self.retries,
                        delay.as_secs_f64()
                    ),
                );
                std::thread::sleep(delay);
                continue;
            }
            return Err(Error::api(answer.status, &answer.body).at(request));
        }
    }

    /// One attempt, between its two `--verbose` lines.
    fn logged(&self, request: &ApiRequest, token: &Token) -> Result<Answer, Error> {
        if self.verbose {
            errln!("{}", json!({"request": request.to_json()}));
        }
        let started = Instant::now();
        let result = self.attempt(request, token);
        if self.verbose {
            let status = match &result {
                Ok(answer) => json!(answer.status),
                Err(error) => json!(error.kind().as_str()),
            };
            let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            errln!("{}", json!({"response": {"status": status, "ms": ms}}));
        }
        result
    }

    /// A POST, because Matomo accepts a token that is limited to secure
    /// requests only in the body or a header, never in the URL (decision 6).
    /// The body holds the token and nothing else.
    fn attempt(&self, request: &ApiRequest, token: &Token) -> Result<Answer, Error> {
        let mut response = self
            .agent
            .post(request.url().as_str())
            .header("Accept", "application/json")
            .send_form([("token_auth", token.0.as_str())])
            .map_err(|e| self.failure(&e))?;
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse().ok());
        let body = response
            .body_mut()
            .with_config()
            .limit(BODY_MAX)
            .read_to_vec()
            .map_err(|e| self.failure(&e))?;
        Ok(Answer {
            status,
            retry_after,
            body,
        })
    }

    /// ureq's messages name the URL, never the body, so no token.
    fn failure(&self, error: &ureq::Error) -> Error {
        match error {
            ureq::Error::Timeout(_) => Error::timeout(self.timeout.as_secs()),
            other => Error::transport(describe(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Api, Params, ReadMethod, parse_url};
    use crate::error::Kind;
    use httptest::matchers::request;
    use httptest::responders::status_code;
    use httptest::{Expectation, Server, all_of};

    fn http(retries: u32) -> Http {
        Http::new(Duration::from_secs(5), retries, false, "matomo-cli/test")
    }

    fn version(server: &Server) -> ApiRequest {
        Api::new(parse_url(&server.url_str("/")).unwrap())
            .request(
                &ReadMethod::parse("API.getMatomoVersion").unwrap(),
                &Params::new(),
            )
            .unwrap()
    }

    fn token() -> Token {
        Token::new("t0ken".into())
    }

    #[test]
    fn the_token_is_the_whole_post_body() {
        let server = Server::run();
        server.expect(
            Expectation::matching(all_of![
                request::method_path("POST", "/index.php"),
                request::query("module=API&method=API.getMatomoVersion&format=JSON"),
                request::body("token_auth=t0ken"),
            ])
            .respond_with(status_code(200).body(r#"{"value":"6.1.0"}"#)),
        );
        let value = http(0).send(&version(&server), &token()).unwrap();
        assert_eq!(value, json!({"value": "6.1.0"}));
    }

    #[test]
    fn a_retry_after_is_honoured() {
        let server = Server::run();
        server.expect(
            Expectation::matching(request::method_path("POST", "/index.php"))
                .times(2)
                .respond_with(httptest::cycle![
                    status_code(429).insert_header("Retry-After", "0"),
                    status_code(200).body("[]"),
                ]),
        );
        let started = Instant::now();
        let value = http(1).send(&version(&server), &token()).unwrap();
        assert_eq!(value, json!([]));
        assert!(
            started.elapsed() < RETRY_BASE,
            "Retry-After: 0 means no wait"
        );
    }

    #[test]
    fn retries_run_out_and_a_500_is_not_retried() {
        for status in [503, 500] {
            let server = Server::run();
            server.expect(
                Expectation::matching(request::method_path("POST", "/index.php"))
                    .times(1)
                    .respond_with(status_code(status)),
            );
            let retries = if status == 500 { 2 } else { 0 };
            let error = http(retries).send(&version(&server), &token()).unwrap_err();
            assert_eq!(error.kind(), Kind::Api);
            assert_eq!(error.to_json()["error"]["status"], status);
        }
    }

    #[test]
    fn debug_shows_neither_token_nor_agent() {
        assert_eq!(format!("{:?}", token()), "Token(..)");
        let debug = format!("{:?}", http(2));
        assert!(debug.contains("retries: 2"), "{debug}");
    }
}
