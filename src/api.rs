//! The Matomo API methods the CLI may call, and the requests it builds
//! (decision 1).
//!
//! Matomo has one endpoint, `index.php?module=API&method=Module.action`, and
//! the HTTP method does not tell a read from a write: the API method does.
//! So the guarantee is on the method name. `ApiRequest` has no public
//! constructor: the only way to get one is `Api::request`, which takes a
//! `ReadMethod` (only `ReadMethod::parse` makes one) and checks every
//! parameter name.

use crate::error::Error;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use url::Url;

/// The action prefixes Matomo gives to methods that only read: `get` for data,
/// `is`, `has`, `can` and `does` for yes/no questions. Writes are `add…`,
/// `set…`, `update…`, `delete…`, `create…`, `invite…`, `run…` and so on.
pub const READ_PREFIXES: [&str; 5] = ["get", "is", "has", "can", "does"];

/// Read-named methods that are refused anyway, and why.
pub const DENIED: [(&str, &str); 2] = [
    (
        "API.getBulkRequest",
        "it runs a list of other methods, writes included",
    ),
    ("UsersManager.getTokenAuth", "it returns a credential"),
];

/// Parameters the CLI sets itself, or that would break decision 1 or 3:
/// the routing (`module`, `action`, `method`), the output (`format`, and
/// `callback`/`jsoncallback`, which wrap the JSON in JSONP), and the token,
/// which travels in the POST body only (decision 6).
pub const RESERVED: [&str; 8] = [
    "module",
    "action",
    "method",
    "format",
    "token_auth",
    "force_api_session",
    "callback",
    "jsoncallback",
];

/// An API method that passed the read rule of decision 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadMethod(String);

impl ReadMethod {
    /// Accepts `Module.action` where the action starts with one of
    /// `READ_PREFIXES` at a camelCase boundary (`get`, `getVisits`; not
    /// `getaway`), and is not in `DENIED`.
    ///
    /// # Errors
    ///
    /// A `config` error for anything else.
    pub fn parse(value: &str) -> Result<ReadMethod, Error> {
        let Some((_, action)) = value
            .split_once('.')
            .filter(|(module, action)| is_name(module) && is_name(action))
        else {
            return Err(Error::config(format!(
                "{value:?} is not an API method: write it as Module.action, for example \
                 VisitsSummary.get"
            )));
        };
        if !is_read(action) {
            return Err(Error::config(format!(
                "{value} is not a read method: matomo-cli calls only methods whose action \
                 starts with {} (decision 1)",
                READ_PREFIXES.join(", ")
            ))
            .with_hint("matomo-cli only reads. Change Matomo in its web interface."));
        }
        // PHP finds classes and methods whatever their case.
        if let Some((_, why)) = DENIED
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(value))
        {
            return Err(Error::config(format!("{value} is refused: {why}")));
        }
        Ok(ReadMethod(value.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A module or action name: what a PHP class or method name can hold.
fn is_name(value: &str) -> bool {
    value.starts_with(|c: char| c.is_ascii_alphabetic())
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_read(action: &str) -> bool {
    READ_PREFIXES.iter().any(|prefix| {
        action.strip_prefix(prefix).is_some_and(|rest| {
            rest.is_empty() || rest.starts_with(|c: char| c.is_ascii_uppercase())
        })
    })
}

/// A parameter name PHP reads as written: a name, then any `[...]` keys.
///
/// PHP rewrites other names: it drops leading spaces and turns `.`, ` ` and
/// a stray `[` into `_`. So `" method"` would arrive as a second `method`,
/// which wins, and `token.auth` as `token_auth`. Only names that PHP leaves
/// alone can be checked against `RESERVED`.
fn is_param_name(key: &str) -> bool {
    let (name, mut rest) = key.split_at(key.find('[').unwrap_or(key.len()));
    if !(name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
    {
        return false;
    }
    while !rest.is_empty() {
        let Some((_, after)) = rest
            .strip_prefix('[')
            .and_then(|inner| inner.split_once(']'))
            .filter(|(index, _)| index.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        else {
            return false;
        };
        rest = after;
    }
    true
}

/// The parameters of one request, in the order they are sent: the order of
/// the method's PHP signature, then the generic filters, then `--param`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Params(Vec<(String, String)>);

impl Params {
    #[must_use]
    pub fn new() -> Self {
        Params::default()
    }

    #[must_use]
    pub fn add(mut self, key: &str, value: &(impl ToString + ?Sized)) -> Self {
        self.0.push((key.to_owned(), value.to_string()));
        self
    }

    /// Adds the parameter only when it has a value.
    #[must_use]
    pub fn opt(self, key: &str, value: Option<impl ToString>) -> Self {
        match value {
            Some(value) => self.add(key, &value),
            None => self,
        }
    }

    /// A bare boolean flag: sent as `1` when on, left out when off.
    #[must_use]
    pub fn flag(self, key: &str, on: bool) -> Self {
        if on { self.add(key, "1") } else { self }
    }

    /// The `--param KEY=VALUE` pairs, after everything else.
    #[must_use]
    pub fn extra(mut self, pairs: &[(String, String)]) -> Self {
        self.0.extend_from_slice(pairs);
        self
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Every name is plain, none is reserved, and none is given twice (PHP
    /// keeps the last one); `name[]` builds a list, so it may repeat. A
    /// method named by `apiModule` and `apiAction` (`API.getProcessedReport`,
    /// `API.getRowEvolution`, `ImageGraph.get`...) must read too.
    fn check(&self) -> Result<(), Error> {
        let mut seen = BTreeSet::new();
        for (key, _) in &self.0 {
            if !is_param_name(key) {
                return Err(Error::config(format!(
                    "{key:?} is not a parameter name: use letters, digits and _, then any \
                     [...] keys"
                )));
            }
            let name = key.split('[').next().unwrap_or_default();
            if RESERVED.contains(&name) {
                return Err(Error::config(format!(
                    "{name} is set by matomo-cli itself; leave it out"
                )));
            }
            if !key.ends_with("[]") && !seen.insert(key.as_str()) {
                return Err(Error::config(format!(
                    "{key} is given twice; Matomo would read only the last one"
                )));
            }
        }
        match (self.get("apiModule"), self.get("apiAction")) {
            (None, None) => Ok(()),
            (Some(module), Some(action)) => ReadMethod::parse(&format!("{module}.{action}"))
                .map(drop)
                .map_err(|e| Error::config(format!("apiModule and apiAction: {}", e.message()))),
            _ => Err(Error::config(
                "apiModule and apiAction go together: give both, or neither",
            )),
        }
    }
}

/// Checks `--url` once, before anything is sent, and turns it into the API
/// endpoint: the Matomo root gets `index.php`; a path that already ends in
/// `.php` is kept.
///
/// # Errors
///
/// A `config` error when the value does not parse, its scheme is not http or
/// https, or it holds a user, a password, a query or a fragment. The value
/// is not repeated in the message: it could hold a password.
pub fn parse_url(value: &str) -> Result<Url, Error> {
    let mut url =
        Url::parse(value).map_err(|e| Error::config(format!("--url is not a URL: {e}")))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Error::config(
            "--url must not hold a user name or a password: they would show in --dry-run \
             and in errors",
        ));
    }
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Error::config("--url must be an http or https URL"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(Error::config(
            "--url must not have a query or a fragment: give the Matomo root, like \
             https://example.matomo.cloud/",
        ));
    }
    let is_php = std::path::Path::new(url.path())
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("php"));
    if !is_php {
        let root = url.path().trim_end_matches('/').to_owned();
        url.set_path(&format!("{root}/index.php"));
    }
    Ok(url)
}

/// Builds the requests, against the endpoint from `parse_url`.
#[derive(Debug, Clone)]
pub struct Api {
    endpoint: Url,
}

impl Api {
    #[must_use]
    pub fn new(endpoint: Url) -> Self {
        Api { endpoint }
    }

    /// The request for `method` with `params`, all in the URL query. The
    /// token is not part of it: `Http` adds it to the POST body.
    ///
    /// # Errors
    ///
    /// A `config` error when a parameter name is not plain, is reserved, or
    /// is given twice, or `apiModule`/`apiAction` name a method that does
    /// not read.
    pub fn request(&self, method: &ReadMethod, params: &Params) -> Result<ApiRequest, Error> {
        params.check()?;
        let mut url = self.endpoint.clone();
        url.query_pairs_mut()
            .append_pair("module", "API")
            .append_pair("method", method.as_str())
            .append_pair("format", "JSON")
            .extend_pairs(&params.0);
        Ok(ApiRequest {
            method: method.clone(),
            url,
        })
    }
}

/// A request for one read method, ready to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiRequest {
    method: ReadMethod,
    url: Url,
}

impl ApiRequest {
    #[must_use]
    pub fn method(&self) -> &ReadMethod {
        &self.method
    }

    #[must_use]
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// `{"method", "url"}`, for `--dry-run`, `--verbose` and errors.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({"method": self.method.as_str(), "url": self.url.as_str()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Kind;

    fn api() -> Api {
        Api::new(parse_url("https://example.matomo.cloud").unwrap())
    }

    fn method(name: &str) -> ReadMethod {
        ReadMethod::parse(name).unwrap()
    }

    fn refused(name: &str) -> String {
        let error = ReadMethod::parse(name).unwrap_err();
        assert_eq!(error.kind(), Kind::Config, "{name}");
        error.message().to_owned()
    }

    #[test]
    fn methods_that_read_pass() {
        for name in [
            "VisitsSummary.get",
            "Actions.getPageUrls",
            "API.getMatomoVersion",
            "Live.isVisitorProfileEnabled",
            "UsersManager.hasSuperUserAccess",
            "Insights.canGenerateInsights",
            "CustomJsTracker.doesIncludePluginTrackersAutomatically",
            "My_Plugin.getX",
        ] {
            assert_eq!(method(name).as_str(), name);
        }
    }

    #[test]
    fn methods_that_write_are_refused() {
        for name in [
            "Annotations.deleteAll",
            "SitesManager.updateSite",
            "SitesManager.setSiteAliasUrls",
            "UsersManager.inviteUser",
            "Goals.runGoalRecommendationScan",
            "UsersManager.generateInviteLink",
            "Login.unblockBruteForceIPs",
            "Foo.getaway",
            "Foo.island",
            "Foo.GetX",
            "Foo.Get",
        ] {
            assert!(refused(name).contains("not a read method"), "{name}");
        }
        assert_eq!(
            ReadMethod::parse("Annotations.deleteAll")
                .unwrap_err()
                .hint(),
            Some("matomo-cli only reads. Change Matomo in its web interface.")
        );
    }

    #[test]
    fn read_named_methods_that_can_write_or_leak_are_refused_in_any_case() {
        for name in [
            "API.getBulkRequest",
            "api.getBulkRequest",
            "API.getBulkrequest",
            "UsersManager.getTokenAuth",
        ] {
            assert!(refused(name).contains("is refused"), "{name}");
        }
    }

    #[test]
    fn a_method_must_be_module_dot_action() {
        for name in [
            "",
            "VisitsSummary",
            "VisitsSummary.",
            ".get",
            "A.b.getX",
            "1Module.get",
            "Module.get-x",
            "Module.get X",
            "Module.get&method=Annotations.deleteAll",
        ] {
            assert!(refused(name).contains("Module.action"), "{name:?}");
        }
    }

    #[test]
    fn the_url_carries_the_method_the_format_and_the_params_in_order() {
        let request = api()
            .request(
                &method("Actions.getPageUrls"),
                &Params::new()
                    .add("idSite", &3)
                    .add("period", "day")
                    .add("date", "2026-11-01,2026-11-03")
                    .opt("segment", Some("browserCode==FF;countryCode==de"))
                    .opt("label", None::<&str>)
                    .flag("flat", true)
                    .flag("expanded", false)
                    .extra(&[("compareDates[]".into(), "a b".into())]),
            )
            .unwrap();
        assert_eq!(
            request.url().as_str(),
            "https://example.matomo.cloud/index.php?module=API&method=Actions.getPageUrls\
             &format=JSON&idSite=3&period=day&date=2026-11-01%2C2026-11-03\
             &segment=browserCode%3D%3DFF%3BcountryCode%3D%3Dde&flat=1&compareDates%5B%5D=a+b"
        );
        assert_eq!(request.method().as_str(), "Actions.getPageUrls");
        assert_eq!(
            request.to_json(),
            json!({"method": "Actions.getPageUrls", "url": request.url().as_str()})
        );
    }

    #[test]
    fn a_value_cannot_add_a_parameter() {
        let request = api()
            .request(
                &method("VisitsSummary.get"),
                &Params::new().add("segment", "x&method=Annotations.deleteAll"),
            )
            .unwrap();
        let methods: Vec<_> = request
            .url()
            .query_pairs()
            .filter(|(k, _)| k == "method")
            .collect();
        assert_eq!(methods.len(), 1);
    }

    fn param_error(pairs: &[(&str, &str)]) -> String {
        let params = pairs
            .iter()
            .fold(Params::new(), |params, (k, v)| params.add(k, v));
        let error = api()
            .request(&method("VisitsSummary.get"), &params)
            .unwrap_err();
        assert_eq!(error.kind(), Kind::Config);
        error.message().to_owned()
    }

    #[test]
    fn reserved_names_are_refused_with_or_without_brackets() {
        for key in RESERVED {
            assert!(
                param_error(&[(key, "x")]).contains("set by matomo-cli"),
                "{key}"
            );
        }
        assert!(param_error(&[("token_auth[]", "x")]).contains("set by matomo-cli"));
        assert!(param_error(&[("method[a]", "x")]).contains("set by matomo-cli"));
    }

    #[test]
    fn names_php_would_rewrite_are_refused() {
        for key in [
            " method",
            "token.auth",
            "token auth",
            "token[auth",
            "",
            "1x",
            "a[b]c",
            "a[b-c]",
            "a]",
            "é",
        ] {
            assert!(
                param_error(&[(key, "x")]).contains("not a parameter name"),
                "{key:?}"
            );
        }
        for key in ["idSite", "_x", "apiParameters[idGoal]", "a[]", "a[0][b]"] {
            assert!(is_param_name(key), "{key}");
        }
    }

    #[test]
    fn a_name_given_twice_is_refused_unless_it_builds_a_list() {
        assert!(param_error(&[("period", "day"), ("period", "month")]).contains("given twice"));
        assert!(param_error(&[("a[0]", "1"), ("a[0]", "2")]).contains("given twice"));
        api()
            .request(
                &method("VisitsSummary.get"),
                &Params::new()
                    .add("compareSegments[]", "a")
                    .add("compareSegments[]", "b"),
            )
            .unwrap();
    }

    #[test]
    fn api_module_and_action_must_name_a_read_method() {
        let ok = Params::new()
            .add("apiModule", "Actions")
            .add("apiAction", "getPageUrls");
        api()
            .request(&method("API.getProcessedReport"), &ok)
            .unwrap();
        assert!(
            param_error(&[("apiModule", "Annotations"), ("apiAction", "deleteAll")])
                .starts_with("apiModule and apiAction: Annotations.deleteAll is not a read method")
        );
        assert!(
            param_error(&[("apiModule", "API"), ("apiAction", "getBulkRequest")])
                .contains("is refused")
        );
        assert!(param_error(&[("apiModule", "Actions")]).contains("go together"));
        assert!(param_error(&[("apiAction", "getPageUrls")]).contains("go together"));
    }

    #[test]
    fn the_url_gets_index_php_unless_it_names_a_php_file() {
        let cases = [
            (
                "https://example.matomo.cloud",
                "https://example.matomo.cloud/index.php",
            ),
            (
                "https://example.matomo.cloud/",
                "https://example.matomo.cloud/index.php",
            ),
            (
                "http://127.0.0.1:1/matomo",
                "http://127.0.0.1:1/matomo/index.php",
            ),
            ("http://host/matomo/", "http://host/matomo/index.php"),
            (
                "https://host/matomo/index.php",
                "https://host/matomo/index.php",
            ),
        ];
        for (given, want) in cases {
            assert_eq!(parse_url(given).unwrap().as_str(), want, "{given}");
        }
    }

    #[test]
    fn a_bad_url_is_a_config_error_that_does_not_repeat_it() {
        let cases = [
            ("not a url", "not a URL"),
            ("ftp://host/", "http or https"),
            ("mailto:a@b", "http or https"),
            ("https://user:secret@host/", "user name or a password"),
            ("ftp://user:secret@host/", "user name or a password"),
            ("https://user@host/", "user name or a password"),
            ("https://host/?idSite=1", "query or a fragment"),
            ("https://host/#x", "query or a fragment"),
        ];
        for (given, needle) in cases {
            let error = parse_url(given).unwrap_err();
            assert_eq!(error.kind(), Kind::Config, "{given}");
            assert!(
                error.message().contains(needle),
                "{given}: {}",
                error.message()
            );
            assert!(!error.message().contains("secret"), "{given}");
        }
    }
}
