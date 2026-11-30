//! `call`: any read method, any parameter, and every way to slip a write past
//! the read rule refused before a request is sent (decision 1).

mod common;

use common::{SENTINEL_TOKEN, assert_call, assert_no_secret, run, url};
use httptest::Server;

#[test]
fn call_sends_the_params_in_the_order_given() {
    assert_call(
        &[
            "call",
            "API.getProcessedReport",
            "-p",
            "idSite=1",
            "-p",
            "period=day",
            "-p",
            "date=yesterday",
            "-p",
            "apiModule=VisitsSummary",
            "--param",
            "apiAction=get",
        ],
        "API.getProcessedReport",
        "idSite=1&period=day&date=yesterday&apiModule=VisitsSummary&apiAction=get",
        r#"{"metadata":{"name":"Visits Summary"},"reportData":{"nb_visits":12}}"#,
    );
}

#[test]
fn a_list_param_may_repeat() {
    assert_call(
        &[
            "call",
            "VisitsSummary.get",
            "-p",
            "compareSegments[]=browserCode==FF",
            "-p",
            "compareSegments[]=browserCode==CH",
        ],
        "VisitsSummary.get",
        "compareSegments%5B%5D=browserCode%3D%3DFF&compareSegments%5B%5D=browserCode%3D%3DCH",
        "{}",
    );
}

#[test]
fn predicates_read_too() {
    assert_call(
        &["call", "UsersManager.hasSuperUserAccess"],
        "UsersManager.hasSuperUserAccess",
        "",
        r#"{"value":false}"#,
    );
}

#[test]
fn every_way_around_the_read_rule_is_refused_before_sending() {
    // No expectations: a request would fail the test when `server` drops.
    let server = Server::run();
    let url = url(&server);
    let cases: [(&[&str], &str); 11] = [
        (&["Annotations.deleteAll"], "not a read method"),
        (
            &["SitesManager.updateSite", "-p", "idSite=1"],
            "not a read method",
        ),
        (&["API.getBulkRequest", "-p", "urls[0]=x"], "is refused"),
        (&["UsersManager.getTokenAuth"], "is refused"),
        (
            &["VisitsSummary.get", "-p", "method=Annotations.deleteAll"],
            "set by matomo-cli",
        ),
        (
            &["VisitsSummary.get", "-p", " method=Annotations.deleteAll"],
            "not a parameter name",
        ),
        (
            &["VisitsSummary.get", "-p", "token.auth=x"],
            "not a parameter name",
        ),
        (
            &["VisitsSummary.get", "-p", "format=xml"],
            "set by matomo-cli",
        ),
        (
            &["VisitsSummary.get", "-p", "a=1", "-p", "a=2"],
            "given twice",
        ),
        (
            &[
                "API.getRowEvolution",
                "-p",
                "apiModule=Annotations",
                "-p",
                "apiAction=deleteAll",
            ],
            "not a read method",
        ),
        (&["Visits Summary.get"], "Module.action"),
    ];
    for (args, needle) in cases {
        let mut all = vec!["call"];
        all.extend_from_slice(args);
        all.extend(["--url", &url]);
        let out = run(&all, &[("MATOMO_TOKEN_AUTH", SENTINEL_TOKEN)]);
        assert_eq!(out.code, 2, "{args:?}: {out:?}");
        assert_eq!(out.stdout, "", "{args:?}");
        let error = out.error();
        assert_eq!(error["kind"], "config", "{args:?}");
        assert!(
            error["message"].as_str().unwrap().contains(needle),
            "{args:?}: {error}"
        );
        assert!(
            error.get("request").is_none(),
            "{args:?}: nothing was built"
        );
        assert_no_secret(&out, &[]);
    }
}
