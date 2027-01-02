//! These changes keep the hover and its list of items identical.
//! Require the visit comparison to fail before the wording comparison.
use super::*;

fn refuse(example: &str, changes: &[(&str, &str)]) {
    with_compiler(example, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for &(before, after) in changes {
            let mut p = draft();
            assert!(p.timeline_panel.contains(before), "{before}");
            p.timeline_panel = p.timeline_panel.replace(before, after);
            Document::parse(&p.timeline_panel).unwrap();
            let err = publish(tcx, &file, &records, p).unwrap_err();
            assert!(
                format!("{err:#}").contains("drop statement and visits"),
                "{before}: {err:#}"
            );
        }
    });
}

#[test]
fn certainty_and_prior_possession_at_this_dot() {
    refuse(
        "21/successive",
        &[
            (
                "If s still owns a String, that String is dropped first.",
                "The String that s owned is dropped here.",
            ),
            (
                "If s still owns a String, that String is dropped first.",
                "If s still owns a String, that String is dropped here.",
            ),
            (
                "If it still owns a String, that String is dropped here.",
                "The String it owns is dropped here.",
            ),
            ("If it still owns a String", "If it owns a String"),
        ],
    );
    refuse(
        "29/may_have_one",
        &[("If s owns a String", "If s still owns a String")],
    );
}

#[test]
fn a_vacant_exit_rules_out_a_definite_move() {
    refuse(
        "21/causes",
        &[
            (
                "Its String may have moved on L19.",
                "Its String moved on L19.",
            ),
            (
                "Its String may have moved on L19.",
                "Its String may have moved on L18.",
            ),
            (
                "Its String moved on L26 or L28.",
                "Its String moved on L26.",
            ),
            (
                "Its String moved on L26 or L28.",
                "Its String may have moved on L26 or L28.",
            ),
        ],
    );
}

#[test]
fn an_exit_can_be_missing_only_its_replacement() {
    refuse(
        "71/after_a_move",
        &[
            (
                "s moved on L7. If it has a new value, that value is dropped here.",
                "If it still owns a String, that String is dropped here.",
            ),
            (
                "s moved on L7. If it has a new value, that value is dropped here.",
                "s moved on L7. The new value is dropped here.",
            ),
        ],
    );
    refuse(
        "71/a_ticket",
        &[(
            "pass goes out of scope. pass moved on L8 and may not have a new value.",
            "pass goes out of scope. Its value may have moved on L8.",
        )],
    );
}
