//! Two ends can account for every path that binds the local without
//! accounting for the short circuit before the binding.
use super::*;

fn check(fixture: &str, marker: &str, prefix: &str, switch: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, records) = render(dir.path(), fixture);
    let doc = Document::parse(&svg).unwrap();
    let mut sites = records
        .iter()
        .filter(|r| r["mark"] == marker && r["fact"]["kind"] == "StorageEnd");
    let proof = sites.next().unwrap();
    assert!(sites.next().is_none());
    assert_eq!(proof["fact"]["initialized"], true);
    let witness = proof["witness"].as_str().unwrap();
    assert!(witness.starts_with("Union("));
    assert_eq!(witness.matches("Point(At(").count(), 2);
    let evidence = proof["evidence"].as_str().unwrap();
    if prefix.is_empty() {
        assert!(!evidence.contains("bypasses binding"));
    } else {
        assert!(evidence.ends_with(switch), "{evidence}");
    }
    let name = proof["fact"]["place"]["name"].as_str().unwrap();
    let mark = review_paths::at(&doc, marker);
    for (attr, end) in [
        (replay::TEXT, "goes out of scope."),
        (replay::BRIEF, "leaves scope."),
    ] {
        assert_eq!(
            mark.attribute(attr),
            Some(format!("{prefix}{name} {end}").as_str()),
            "{marker}"
        );
    }
}

#[test]
fn gate_before_an_irrefutable_reference_can_skip_it() {
    check(
        "rv3_issues/1803_letchain_bool_between_refs",
        "b@L5:dot:ref_go_out_of_scope",
        "If b is bound, ",
        "bb1[4] → bb10 bypasses binding at bb3[1]",
    );
}

#[test]
fn earlier_short_circuit_can_skip_the_second_payload() {
    check(
        "edition2024/chain_last_use_borrow_end_1279",
        "y@L47:dot:owner_go_out_of_scope",
        "If y is bound, ",
        "bb0[9] → bb13 bypasses binding at bb4[1]",
    );
}

#[test]
fn later_move_does_not_imply_the_binding_happened_on_every_path() {
    check(
        "edition2024/join_write_review",
        "x@L7:dot:owner_go_out_of_scope",
        "If x is bound, ",
        "bb1[9] → bb19 bypasses binding at bb7[1]",
    );
}

#[test]
fn guard_before_a_reference_and_after_another_test() {
    check(
        "edition2024/let_chain_use_before_end_1424",
        "_y4@L33:dot:ref_go_out_of_scope",
        "If _y4 is bound, ",
        "bb6[8] → bb16 bypasses binding at bb11[1]",
    );
}

#[test]
fn the_only_let_at_the_start_has_no_earlier_condition() {
    check(
        "edition2024/let_chain_use_before_end_1424",
        "_y1@L10:dot:ref_go_out_of_scope",
        "",
        "",
    );
}
