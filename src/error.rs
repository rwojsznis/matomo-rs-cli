//! Errors, their exit codes, and the one JSON line that reports them
//! (decision 5).
//!
//! An agent branches on `kind` and the exit code, so the mapping from a
//! failure to a kind is the contract: `api` means Matomo answered, so a retry
//! gets the same answer; `auth` means a person must fix the token;
//! `transport`, `timeout` and `decode` mean no usable answer came back;
//! `config` means nothing was sent.

use crate::api::ApiRequest;
use crate::cli::exit::ExitStatus;
use serde_json::{Map, Value, json};

/// The longest non-JSON error body kept in the error line. An HTML error page
/// from a proxy is noise after the first few lines.
const BODY_LIMIT: usize = 4096;

/// Where a token comes from, for every token problem.
pub const NEW_TOKEN: &str = "Make a token in Matomo under Administration > Personal > \
                             Security > Auth tokens (view access to the sites is enough), \
                             and set MATOMO_TOKEN_AUTH or pass --token-auth.";

/// What went wrong, and the request it went wrong for.
///
/// Boxed, because every fallible function returns it, and the unboxed size (a
/// JSON body and the request) would make each `Result` that large.
#[derive(Debug)]
pub struct Error(Box<Inner>);

#[derive(Debug)]
struct Inner {
    kind: Kind,
    message: String,
    /// What to do about it, for an agent to act on.
    hint: Option<String>,
    /// The HTTP status, when Matomo answered.
    status: Option<u16>,
    /// The parsed body when it is JSON, otherwise the text, cut to 4 KiB.
    body: Option<Value>,
    /// The request this error belongs to, as `--dry-run` prints it.
    request: Option<Value>,
}

/// The `kind` in the JSON line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Matomo answered with an error.
    Api,
    /// No token, or Matomo refused it.
    Auth,
    /// The command line or the configuration. Nothing was sent.
    Config,
    /// Connect, TLS, or any other failure before a response came back.
    Transport,
    /// No response within `--timeout`.
    Timeout,
    /// A 2xx response whose body is not JSON.
    Decode,
}

impl Kind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Api => "api",
            Kind::Auth => "auth",
            Kind::Config => "config",
            Kind::Transport => "transport",
            Kind::Timeout => "timeout",
            Kind::Decode => "decode",
        }
    }

    #[must_use]
    pub fn exit_status(self) -> ExitStatus {
        match self {
            Kind::Api => ExitStatus::Api,
            Kind::Auth => ExitStatus::Auth,
            Kind::Config => ExitStatus::Usage,
            Kind::Transport | Kind::Timeout | Kind::Decode => ExitStatus::Transport,
        }
    }
}

impl Error {
    #[must_use]
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Error(Box::new(Inner {
            kind,
            message: message.into(),
            hint: None,
            status: None,
            body: None,
            request: None,
        }))
    }

    #[must_use]
    pub fn config(message: impl Into<String>) -> Self {
        Error::new(Kind::Config, message)
    }

    #[must_use]
    pub fn auth(message: impl Into<String>) -> Self {
        Error::new(Kind::Auth, message).with_hint(NEW_TOKEN)
    }

    #[must_use]
    pub fn transport(message: impl Into<String>) -> Self {
        Error::new(Kind::Transport, message)
    }

    #[must_use]
    pub fn decode(message: impl Into<String>) -> Self {
        Error::new(Kind::Decode, message)
    }

    #[must_use]
    pub fn timeout(seconds: u64) -> Self {
        Error::new(Kind::Timeout, format!("no response within {seconds} s"))
    }

    #[must_use]
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.0.hint = Some(hint.into());
        self
    }

    /// An error answer from Matomo: a non-2xx status, or a 2xx whose body is
    /// `{"result": "error", "message": "..."}` (see `is_error_body`). Matomo
    /// has no error codes, so the kind and the hint come from the message.
    /// A refused token is an `auth` error: only a new token helps.
    #[must_use]
    pub fn api(status: u16, body: &[u8]) -> Self {
        let body = body_value(body);
        let message = body
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let lower = message.as_deref().unwrap_or("").to_ascii_lowercase();
        // A 401 without Matomo's own message comes from a proxy in front of
        // it, and a person must deal with that too.
        let kind =
            if lower.contains("unable to authenticate") || (status == 401 && message.is_none()) {
                Kind::Auth
            } else {
                Kind::Api
            };
        let summary = match &message {
            Some(message) => format!("Matomo error: {message}"),
            None => format!("Matomo returned HTTP {status} without an error message"),
        };
        Error(Box::new(Inner {
            kind,
            hint: api_hint(kind, status, &lower, body.is_string()),
            message: summary,
            status: Some(status),
            body: Some(body),
            request: None,
        }))
    }

    /// Records the request this error belongs to. The first one wins.
    #[must_use]
    pub fn at(mut self, request: &ApiRequest) -> Self {
        if self.0.request.is_none() {
            self.0.request = Some(request.to_json());
        }
        self
    }

    #[must_use]
    pub fn kind(&self) -> Kind {
        self.0.kind
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.0.message
    }

    #[must_use]
    pub fn hint(&self) -> Option<&str> {
        self.0.hint.as_deref()
    }

    #[must_use]
    pub fn exit_status(&self) -> ExitStatus {
        self.0.kind.exit_status()
    }

    /// `{"error": {...}}`, in the key order of decision 5.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let inner = &self.0;
        let mut error = Map::new();
        error.insert("kind".into(), inner.kind.as_str().into());
        error.insert("message".into(), inner.message.clone().into());
        if let Some(hint) = &inner.hint {
            error.insert("hint".into(), hint.clone().into());
        }
        if let Some(status) = inner.status {
            error.insert("status".into(), status.into());
        }
        if let Some(body) = &inner.body {
            error.insert("body".into(), body.clone());
        }
        if let Some(request) = &inner.request {
            error.insert("request".into(), request.clone());
        }
        json!({ "error": error })
    }
}

/// Whether a 2xx body is Matomo's error object. Matomo 6 sends most errors
/// with a 4xx status, but a bad `period`, `date` or `segment` still comes
/// back as 200, and so does every error of older versions.
#[must_use]
pub fn is_error_body(value: &Value) -> bool {
    value.get("result").and_then(Value::as_str) == Some("error")
}

/// What to do about the errors an agent can act on. `message` is lowercase.
fn api_hint(kind: Kind, status: u16, message: &str, not_json: bool) -> Option<String> {
    let hint = if kind == Kind::Auth {
        format!("Matomo refused the token: it is wrong, expired, or deleted. {NEW_TOKEN}")
    } else if message.contains("you can't access this resource") {
        "The token's user lacks this access. `matomo-cli sites list` lists the sites it can \
         view; some methods need admin or super user access."
            .to_owned()
    } else if message.contains("plugin") && message.contains("was not found") {
        "No such module: names are case-sensitive (VisitsSummary, not visitsSummary), and \
         the plugin may be off on this Matomo. `matomo-cli reports list` lists the report \
         methods."
            .to_owned()
    } else if message.contains("does not exist or is not available") {
        "No such method in that module: names are case-sensitive. `matomo-cli reports list` \
         lists the report methods."
            .to_owned()
    } else if message.contains("please specify a value for") {
        "A required parameter is missing; the message names it. Give it with its flag, or \
         with --param NAME=VALUE (`matomo-cli commands` lists the flags)."
            .to_owned()
    } else if message.contains("date format must be") {
        "Use YYYY-MM-DD, today, yesterday, lastN, previousN, or a range \
         YYYY-MM-DD,YYYY-MM-DD."
            .to_owned()
    } else if message.contains("segment") && message.contains("not a supported segment") {
        "`matomo-cli segments metadata --id-site ID` lists the segment names; a definition \
         looks like browserCode==FF;countryCode==de."
            .to_owned()
    } else if message.contains("not yet been created in the segment editor") {
        // Matomo Cloud, and any Matomo with browser archiving of segments off.
        "This Matomo reports only on stored segments: use a `definition` from `matomo-cli \
         segments list`, or ask an admin to store the segment. `matomo-cli live visits \
         --segment ...` takes any definition and shows which visits match."
            .to_owned()
    } else if message.contains("segment") && message.contains("not yet been processed") {
        "Matomo has not archived this stored segment for this period yet; that takes up to \
         a few hours. Ask for an earlier period, or use `matomo-cli live visits --segment \
         ...` for the raw visits."
            .to_owned()
    } else if status == 429 {
        "Matomo is rate-limiting this token: wait, then retry, or ask for less.".to_owned()
    } else if not_json {
        "The answer is not Matomo's JSON: check that --url (MATOMO_URL) is the Matomo root, \
         like https://example.matomo.cloud/."
            .to_owned()
    } else {
        return None;
    };
    Some(hint)
}

fn body_value(body: &[u8]) -> Value {
    if let Ok(value) = serde_json::from_slice(body) {
        return value;
    }
    let text = String::from_utf8_lossy(body);
    let mut end = text.len().min(BODY_LIMIT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Value::String(text[..end].to_owned())
}

/// An error and its sources, joined with `": "`. A source whose text the
/// message already holds is skipped: many errors repeat their source in their
/// own `Display`.
#[must_use]
pub fn describe(error: &dyn std::error::Error) -> String {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let text = cause.to_string();
        if !message.contains(&text) {
            message.push_str(": ");
            message.push_str(&text);
        }
        source = cause.source();
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Api, Params, ReadMethod, parse_url};

    fn matomo(status: u16, message: &str) -> Error {
        let body = json!({"result": "error", "message": message});
        Error::api(status, body.to_string().as_bytes())
    }

    fn request() -> ApiRequest {
        Api::new(parse_url("https://example.matomo.cloud/").unwrap())
            .request(
                &ReadMethod::parse("API.getMatomoVersion").unwrap(),
                &Params::new(),
            )
            .unwrap()
    }

    #[test]
    fn each_kind_has_the_exit_code_of_decision_5() {
        let cases = [
            (Kind::Api, "api", ExitStatus::Api),
            (Kind::Auth, "auth", ExitStatus::Auth),
            (Kind::Config, "config", ExitStatus::Usage),
            (Kind::Transport, "transport", ExitStatus::Transport),
            (Kind::Timeout, "timeout", ExitStatus::Transport),
            (Kind::Decode, "decode", ExitStatus::Transport),
        ];
        for (kind, name, status) in cases {
            assert_eq!(kind.as_str(), name);
            assert_eq!(Error::new(kind, "x").exit_status(), status, "{name}");
        }
    }

    #[test]
    fn an_api_error_line_has_status_body_and_request() {
        let error = matomo(400, "Please specify a value for 'period'.")
            .at(&request())
            .at(&request());
        assert_eq!(
            error.to_json().to_string(),
            r#"{"error":{"kind":"api","message":"Matomo error: Please specify a value for 'period'.","hint":"A required parameter is missing; the message names it. Give it with its flag, or with --param NAME=VALUE (`matomo-cli commands` lists the flags).","status":400,"body":{"result":"error","message":"Please specify a value for 'period'."},"request":{"method":"API.getMatomoVersion","url":"https://example.matomo.cloud/index.php?module=API&method=API.getMatomoVersion&format=JSON"}}}"#
        );
    }

    #[test]
    fn a_refused_token_is_an_auth_error() {
        let error = matomo(
            401,
            "Unable to authenticate with the provided token. It is either invalid or expired.",
        );
        assert_eq!(error.kind(), Kind::Auth);
        assert_eq!(error.exit_status(), ExitStatus::Auth);
        assert!(error.hint().unwrap().contains("Auth tokens"));
        let proxy = Error::api(401, b"<html>401 Authorization Required</html>");
        assert_eq!(proxy.kind(), Kind::Auth);
        assert_eq!(
            proxy.message(),
            "Matomo returned HTTP 401 without an error message"
        );
    }

    #[test]
    fn missing_access_is_an_api_error_with_a_hint() {
        let error = matomo(
            401,
            "You can't access this resource as it requires 'view' access for the website id = 1.",
        );
        assert_eq!(error.kind(), Kind::Api);
        assert!(error.hint().unwrap().contains("sites list"));
    }

    #[test]
    fn known_api_errors_have_a_hint() {
        let cases = [
            (
                matomo(404, "The plugin visitsSummary was not found."),
                "case-sensitive",
            ),
            (
                matomo(
                    400,
                    "The method 'nope' does not exist or is not available in the module 'x'.",
                ),
                "No such method",
            ),
            (
                matomo(200, "Date format must be: YYYY-MM-DD, or 'today'"),
                "previousN",
            ),
            (
                matomo(200, "Segment 'nope' is not a supported segment."),
                "segments metadata",
            ),
            (
                matomo(
                    400,
                    "The Segment you requested has not yet been created in the Segment Editor \
                     and so the report data has not been pre-processed.",
                ),
                "segments list",
            ),
            (
                matomo(
                    400,
                    "These reports have no data, because the Segment you requested (Mobile \
                     visitors) has not yet been processed by the system.",
                ),
                "earlier period",
            ),
            (matomo(429, "Too many requests"), "rate-limiting"),
            (Error::api(404, b"<html>Not Found</html>"), "Matomo root"),
        ];
        for (error, needle) in cases {
            let hint = error.hint().unwrap();
            assert!(hint.contains(needle), "{needle}: {hint}");
            assert_eq!(error.kind(), Kind::Api, "{needle}");
        }
        assert_eq!(matomo(400, "Something else.").hint(), None);
        assert_eq!(Error::api(500, b"{}").hint(), None);
    }

    #[test]
    fn the_error_body_is_recognised_only_by_its_result() {
        assert!(is_error_body(&json!({"result": "error", "message": "m"})));
        assert!(!is_error_body(
            &json!({"result": "success", "message": "ok"})
        ));
        assert!(!is_error_body(&json!([{"result": "error"}])));
        assert!(!is_error_body(&json!({"value": "6.1.0"})));
    }

    #[test]
    fn other_kinds_have_no_status_and_request_only_when_one_was_built() {
        assert_eq!(
            Error::config("bad").to_json(),
            json!({"error": {"kind": "config", "message": "bad"}})
        );
        assert_eq!(
            Error::timeout(30).at(&request()).to_json(),
            json!({"error": {
                "kind": "timeout",
                "message": "no response within 30 s",
                "request": {
                    "method": "API.getMatomoVersion",
                    "url": "https://example.matomo.cloud/index.php?module=API&method=API.getMatomoVersion&format=JSON"
                }
            }})
        );
        assert_eq!(Error::decode("x").kind(), Kind::Decode);
        assert_eq!(Error::transport("x").kind(), Kind::Transport);
        assert_eq!(Error::auth("x").hint(), Some(NEW_TOKEN));
    }

    #[test]
    fn a_body_that_is_not_json_is_cut_on_a_char_boundary() {
        // 3-byte characters: 4096 is not a boundary, 4095 is.
        let body = "€".repeat(2000);
        let kept = body_value(body.as_bytes());
        assert_eq!(kept.as_str().unwrap().len(), 4095);
        assert_eq!(body_value(b"short"), json!("short"));
        assert_eq!(body_value(b"\xff"), json!("\u{fffd}"));
    }

    #[test]
    fn describe_joins_the_sources_without_repeating_them() {
        #[derive(Debug)]
        struct Layer(&'static str, Option<Box<Layer>>);
        impl std::fmt::Display for Layer {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.0)
            }
        }
        impl std::error::Error for Layer {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                self.1.as_deref().map(|l| l as _)
            }
        }
        let error = Layer(
            "io: connect failed",
            Some(Box::new(Layer(
                "connect failed",
                Some(Box::new(Layer("Connection refused", None))),
            ))),
        );
        assert_eq!(describe(&error), "io: connect failed: Connection refused");
    }
}
