//! A statement about the failing guard is not a statement about both arms.
use super::{
    replay,
    review_paths::{at, inspect},
};

#[test]
fn merged_guard_end_does_not_extend_the_failed_limit_to_the_body() {
    let dir = tempfile::tempdir().unwrap();
    let (panel, log) = super::render_source(
        dir.path(),
        "shared_ending",
        r#"pub fn f(mut a: Option<String>, b: bool) {
    match a {
        Some(ref mut x) if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}"#,
        true,
    );
    let doc = roxmltree::Document::parse(&panel).unwrap();
    let proofs = log["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, &panel, proofs, proofs), Ok(()));
    let id = "x@L3:dot:acquire+mutable_borrow+static_lend";
    let acquire = at(&doc, id);
    let end = at(&doc, "x@L8:dot:ref_go_out_of_scope");
    let call = at(&doc, "x@L7:dot:mutable_lend+mutable_die+mutable_reacquire");
    assert_eq!(acquire.attribute(replay::TEXT),Some("In the Some arm, x now holds a mutable reference. In the Some arm, the guard borrows x immutably. You can’t reassign x during the guard. You can’t change *x inside the guard. If the guard fails on L6, there are no more direct uses of the current reference in x."));
    assert_eq!(acquire.attribute(replay::BRIEF),Some("In the Some arm, x gets a mutable reference. In the Some arm, the guard’s immutable borrow prevents reassigning x. You can’t change *x inside the guard. If the guard fails on L6, no more direct uses of the current reference in x."));
    assert_eq!(end.attribute(replay::TEXT), Some("x goes out of scope."));
    assert_eq!(end.attribute(replay::BRIEF), Some("x leaves scope."));
    assert!(call
        .attribute(replay::TEXT)
        .unwrap()
        .contains("last direct use"));
    let i = proofs
        .iter()
        .position(|r| r["mark"] == id && r["fact"]["kind"] == "DirectLimit")
        .unwrap();
    for key in [
        "line",
        "test",
        "acquisition",
        "view",
        "success",
        "failure",
        "no",
        "shared_end",
    ] {
        let mut wrong = proofs.clone();
        let evidence = &mut wrong[i]["guard_departure"];
        assert!(!evidence[key].is_null());
        evidence[key] = if evidence[key].is_number() {
            serde_json::json!(evidence[key].as_u64().unwrap() + 1)
        } else {
            serde_json::json!("bb111[1]")
        };
        assert_eq!(
            replay::audit(&doc, &panel, &wrong, &wrong),
            Err("wrong guard departure"),
            "{key}"
        );
    }
}

#[test]
fn a_cursor_cannot_be_read_through_its_original_reference_during_the_reborrow() {
    inspect(
        "while_reborrow",
        include_str!("../../../rustviz-plugin/tests/vfix2_tree_insert_cursor.rs"),
        |doc| {
            let n = at(doc, "slot@L11-12:branch_line:revoked_privilege");
            for label in [
                "slot@L11-12:branch_line:revoked_privilege/line",
                "slot@L12-13:branch_line:revoked_privilege",
            ] {
                for key in [replay::TEXT, replay::BRIEF] {
                    assert_eq!(n.attribute(key), at(doc, label).attribute(key), "{key}");
                }
            }
            assert_eq!(n.attribute(replay::TEXT),Some("During L11’s mutable borrow through slot, you can’t access the same value through the original reference."));
            assert_eq!(n.attribute(replay::BRIEF),Some("During L11’s mutable borrow, you can’t access the same value through the original slot."));
        },
    );
}

#[test]
fn neither_leg_of_the_or_pattern_can_assume_the_next_read_is_allowed() {
    inspect(
        "while_restricted",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1653_or_pattern_unreachable.rs"),
        |doc| {
            for suffix in ["", "/line", "#2", "#2/line"] {
                let n = at(
                    doc,
                    &format!("loop_pair.1@L50-51:branch_line:full_privilege_uninit{suffix}"),
                );
                assert_eq!(n.attribute(replay::TEXT),Some("loop_pair.1 may have been moved out on an earlier path, so you can’t read it here."));
                assert_eq!(
                    n.attribute(replay::BRIEF),
                    Some("loop_pair.1 may have moved. No read here.")
                );
            }
        },
    );
}
