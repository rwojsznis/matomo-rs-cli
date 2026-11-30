//! `goals`, `segments`, `annotations` and `matomo-version`.

mod common;

use common::assert_call;

#[test]
fn goals_list_and_get() {
    let goals = r#"[{"idsite":1,"idgoal":2,"name":"Sign-up","match_attribute":"url"}]"#;
    assert_call(
        &["goals", "list", "--id-site", "1"],
        "Goals.getGoals",
        "idSite=1",
        goals,
    );
    assert_call(
        &["goals", "list", "--id-site", "1", "--order-by-name"],
        "Goals.getGoals",
        "idSite=1&orderByName=1",
        goals,
    );
    assert_call(
        &["goals", "get", "2", "--id-site", "1"],
        "Goals.getGoal",
        "idSite=1&idGoal=2",
        r#"{"idgoal":2,"name":"Sign-up"}"#,
    );
}

/// Matomo answers a method that returns nothing with a success object. It
/// is not an error, and it is printed as is.
#[test]
fn matomos_success_object_is_printed_as_is() {
    assert_call(
        &["goals", "get", "99", "--id-site", "1"],
        "Goals.getGoal",
        "idSite=1&idGoal=99",
        r#"{"result":"success","message":"ok"}"#,
    );
}

#[test]
fn segments_list_metadata_and_values() {
    let stored = r#"[{"idsegment":3,"name":"Firefox","definition":"browserCode==FF"}]"#;
    assert_call(&["segments", "list"], "SegmentEditor.getAll", "", stored);
    assert_call(
        &["segments", "list", "--id-site", "1"],
        "SegmentEditor.getAll",
        "idSite=1",
        stored,
    );
    assert_call(
        &["segments", "metadata", "--id-site", "1"],
        "API.getSegmentsMetadata",
        "idSites=1",
        r#"[{"type":"dimension","category":"Visitors","name":"Browser code","segment":"browserCode"}]"#,
    );
    assert_call(
        &["segments", "values", "browserCode", "--id-site", "1"],
        "API.getSuggestedValuesForSegment",
        "segmentName=browserCode&idSite=1",
        r#"["CH","FF","SF"]"#,
    );
}

#[test]
fn annotations_list_with_and_without_a_window() {
    assert_call(
        &["annotations", "list", "--id-site", "1"],
        "Annotations.getAll",
        "idSite=1",
        r#"{"1":[]}"#,
    );
    assert_call(
        &[
            "annotations",
            "list",
            "--id-site",
            "1",
            "--date",
            "today",
            "--period",
            "month",
            "--last-n",
            "12",
        ],
        "Annotations.getAll",
        "idSite=1&date=today&period=month&lastN=12",
        r#"{"1":[{"date":"2026-11-02","note":"Launch","starred":1}]}"#,
    );
}

#[test]
fn matomo_version() {
    assert_call(
        &["matomo-version"],
        "API.getMatomoVersion",
        "",
        r#"{"value":"6.1.0"}"#,
    );
}
