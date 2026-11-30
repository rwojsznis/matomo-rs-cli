//! `live`: visits, counters and profiles.

mod common;

use common::assert_call;

const VISITS: &str = r#"[{"idVisit":1,"visitorId":"4e4f3f5a6b7c8d9e","actionDetails":[]}]"#;

#[test]
fn visits_sends_only_the_site_by_default() {
    assert_call(
        &["live", "visits", "--id-site", "1"],
        "Live.getLastVisitsDetails",
        "idSite=1",
        VISITS,
    );
}

#[test]
fn visits_sends_every_flag_in_signature_order() {
    assert_call(
        &[
            "live",
            "visits",
            "--filter-offset",
            "20",
            "--filter-limit",
            "10",
            "--do-not-fetch-actions",
            "--flat",
            "--min-timestamp",
            "1764500000",
            "--segment",
            "visitorType==returning",
            "--date",
            "today",
            "--period",
            "day",
            "--id-site",
            "1",
        ],
        "Live.getLastVisitsDetails",
        "idSite=1&period=day&date=today&segment=visitorType%3D%3Dreturning\
         &minTimestamp=1764500000&flat=1&doNotFetchActions=1&filter_limit=10&filter_offset=20",
        VISITS,
    );
}

#[test]
fn counters_sends_the_window_and_the_segment() {
    assert_call(
        &[
            "live",
            "counters",
            "--id-site",
            "1",
            "--last-minutes",
            "30",
            "--segment",
            "deviceType==smartphone",
        ],
        "Live.getCounters",
        "idSite=1&lastMinutes=30&segment=deviceType%3D%3Dsmartphone",
        r#"[{"visits":12,"actions":40,"visitors":11,"visitsConverted":2}]"#,
    );
}

#[test]
fn profile_sends_the_visitor_when_given() {
    let profile = r#"{"totalVisits":3,"lastVisits":[]}"#;
    assert_call(
        &["live", "profile", "--id-site", "1"],
        "Live.getVisitorProfile",
        "idSite=1",
        profile,
    );
    assert_call(
        &[
            "live",
            "profile",
            "--id-site",
            "1",
            "--visitor-id",
            "4e4f3f5a6b7c8d9e",
            "--segment",
            "countryCode==ch",
            "--limit-visits",
            "5",
        ],
        "Live.getVisitorProfile",
        "idSite=1&visitorId=4e4f3f5a6b7c8d9e&segment=countryCode%3D%3Dch&limitVisits=5",
        profile,
    );
}
