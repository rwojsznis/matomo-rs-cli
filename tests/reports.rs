//! `report` and `reports list`: the flags, their order on the wire, and
//! Matomo's JSON passed through unchanged (decision 3).

mod common;

use common::{SENTINEL_TOKEN, assert_call, dry_run, expect_api, run, run_api, url};
use httptest::Server;
use httptest::responders::status_code;

#[test]
fn reports_list_sends_id_sites_and_the_optional_flags() {
    assert_call(
        &["reports", "list", "--id-site", "1"],
        "API.getReportMetadata",
        "idSites=1",
        r#"[{"module":"VisitsSummary","action":"get","name":"Visits Summary"}]"#,
    );
    assert_call(
        &[
            "reports",
            "list",
            "--id-site",
            "1,2",
            "--period",
            "day",
            "--date",
            "yesterday",
            "--hide-metrics-doc",
            "--show-subtable-reports",
        ],
        "API.getReportMetadata",
        "idSites=1%2C2&period=day&date=yesterday&hideMetricsDoc=1&showSubtableReports=1",
        "[]",
    );
}

#[test]
fn a_period_needs_a_date_and_a_date_needs_a_period() {
    for args in [
        &["reports", "list", "--id-site", "1", "--period", "day"][..],
        &["reports", "list", "--id-site", "1", "--date", "today"],
        &["live", "visits", "--id-site", "1", "--period", "day"],
        &["live", "visits", "--id-site", "1", "--date", "today"],
    ] {
        let out = run(args, &[]);
        assert_eq!(out.code, 2, "{args:?}: {out:?}");
    }
}

#[test]
fn report_sends_site_period_and_date() {
    assert_call(
        &[
            "report",
            "VisitsSummary.get",
            "--id-site",
            "1",
            "--period",
            "day",
            "--date",
            "yesterday",
        ],
        "VisitsSummary.get",
        "idSite=1&period=day&date=yesterday",
        r#"{"nb_visits":12,"nb_actions":30,"bounce_rate":"45%"}"#,
    );
}

#[test]
fn report_sends_every_filter_in_a_fixed_order_then_the_params() {
    let request = dry_run(&[
        "report",
        "Actions.getPageUrls",
        "--param",
        "depth=2",
        "--format-metrics",
        "0",
        "--hide-columns",
        "nb_hits",
        "--show-columns",
        "nb_visits,label",
        "--label",
        "blog > 2026",
        "--filter-column",
        "label",
        "--filter-pattern",
        "^/blog",
        "--filter-sort-order",
        "desc",
        "--filter-sort-column",
        "nb_visits",
        "--filter-offset",
        "20",
        "--filter-limit",
        "-1",
        "--flat",
        "--expanded",
        "--id-subtable",
        "7",
        "--segment",
        "browserCode==FF;countryCode==de",
        "--date",
        "2026-11-01,2026-11-30",
        "--period",
        "range",
        "--id-site",
        "all",
        "-p",
        "compareDates[]=2026-10-01,2026-10-31",
    ]);
    assert_eq!(request["method"], "Actions.getPageUrls");
    assert_eq!(
        request["url"],
        "https://example.matomo.cloud/index.php?module=API&method=Actions.getPageUrls&format=JSON\
         &idSite=all&period=range&date=2026-11-01%2C2026-11-30\
         &segment=browserCode%3D%3DFF%3BcountryCode%3D%3Dde&idSubtable=7&expanded=1&flat=1\
         &filter_limit=-1&filter_offset=20&filter_sort_column=nb_visits&filter_sort_order=desc\
         &filter_pattern=%5E%2Fblog&filter_column=label&label=blog+%3E+2026\
         &showColumns=nb_visits%2Clabel&hideColumns=nb_hits&format_metrics=0\
         &depth=2&compareDates%5B%5D=2026-10-01%2C2026-10-31"
    );
}

#[test]
fn the_site_can_come_from_matomo_id_site() {
    let out = run(
        &[
            "report",
            "VisitsSummary.get",
            "--period",
            "day",
            "--date",
            "today",
            "--dry-run",
            "--url",
            "https://example.matomo.cloud/",
        ],
        &[("MATOMO_ID_SITE", "3")],
    );
    assert_eq!(out.code, 0, "{out:?}");
    assert!(
        out.json()["url"].as_str().unwrap().contains("&idSite=3&"),
        "{out:?}"
    );
}

#[test]
fn a_result_per_site_keeps_matomos_key_order() {
    let body = r#"{"3":{"nb_visits":120},"1":{"nb_visits":7}}"#;
    let out = assert_call(
        &[
            "report",
            "VisitsSummary.get",
            "--id-site",
            "3,1",
            "--period",
            "day",
            "--date",
            "yesterday",
        ],
        "VisitsSummary.get",
        "idSite=3%2C1&period=day&date=yesterday",
        body,
    );
    assert!(out.stdout.find("\"3\"").unwrap() < out.stdout.find("\"1\"").unwrap());
}

#[test]
fn jsonl_prints_one_row_per_line_and_an_object_on_one_line() {
    let rows = r#"[{"label":"/a","nb_visits":2},{"label":"/b","nb_visits":1}]"#;
    let server = Server::run();
    server.expect(
        expect_api(
            "Actions.getPageUrls",
            "idSite=1&period=month&date=today&flat=1",
        )
        .respond_with(status_code(200).body(rows)),
    );
    let out = run_api(
        &server,
        &[
            "report",
            "Actions.getPageUrls",
            "--id-site",
            "1",
            "--period",
            "month",
            "--date",
            "today",
            "--flat",
            "--format",
            "jsonl",
        ],
    );
    assert_eq!(out.code, 0, "{out:?}");
    assert_eq!(
        out.stdout,
        "{\"label\":\"/a\",\"nb_visits\":2}\n{\"label\":\"/b\",\"nb_visits\":1}\n"
    );

    let by_date = r#"{"2026-11-29":3,"2026-11-30":5}"#;
    let server = Server::run();
    server.expect(
        expect_api("VisitsSummary.getVisits", "idSite=1&period=day&date=last2")
            .respond_with(status_code(200).body(by_date)),
    );
    let out = run_api(
        &server,
        &[
            "report",
            "VisitsSummary.getVisits",
            "--id-site",
            "1",
            "--period",
            "day",
            "--date",
            "last2",
            "--format",
            "jsonl",
        ],
    );
    assert_eq!(out.stdout, format!("{by_date}\n"));
}

#[test]
fn report_refuses_a_method_that_does_not_read_before_sending() {
    // No expectations: a request would fail the test when `server` drops.
    let server = Server::run();
    let out = run(
        &[
            "report",
            "Annotations.deleteAll",
            "--id-site",
            "1",
            "--period",
            "day",
            "--date",
            "today",
            "--url",
            &url(&server),
        ],
        &[("MATOMO_TOKEN_AUTH", SENTINEL_TOKEN)],
    );
    assert_eq!(out.code, 2, "{out:?}");
    assert_eq!(out.error()["kind"], "config");
}

#[test]
fn report_flags_are_checked_by_the_parser() {
    let base = [
        "report",
        "VisitsSummary.get",
        "--id-site",
        "1",
        "--period",
        "day",
        "--date",
        "today",
    ];
    for extra in [
        &["--filter-limit", "-2"][..],
        &["--filter-offset", "-1"],
        &["--filter-sort-order", "up"],
        &["--format-metrics", "2"],
        &["--period", "dayz"],
        &["--id-site", "0"],
        &["--param", "no-equals-sign"],
    ] {
        let mut args = base.to_vec();
        args.extend_from_slice(extra);
        let out = run(&args, &[]);
        assert_eq!(out.code, 2, "{extra:?}: {out:?}");
    }
    let out = run(
        &[
            "report",
            "VisitsSummary.get",
            "--period",
            "day",
            "--date",
            "today",
        ],
        &[],
    );
    assert_eq!(out.code, 2, "--id-site is required: {out:?}");
    assert!(out.stderr.contains("--id-site <ID>"), "{}", out.stderr);
}
