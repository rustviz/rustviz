//! A second sentence can select a different outcome from the next use.
use super::{
    replay,
    review_paths::{at, inspect},
};

#[test]
fn loop_exit_separates_the_last_use_from_the_later_length_call() {
    for (name, src, id) in [
        (
            "first",
            include_str!("../../../rustviz-plugin/tests/book/c4_07_first_word_loop.rs"),
            "s@b3_p0@L5:dot:change#occ-3-177",
        ),
        (
            "slice",
            include_str!("../../../rustviz-plugin/tests/book/c4_09_first_word_str.rs"),
            "s@L5:dot:static_lend+hold_end+exit_path_scope_end",
        ),
    ] {
        inspect(name, src, |doc| {
            for attr in [replay::TEXT, replay::BRIEF] {
                let s = at(doc, id).attribute(attr).unwrap();
                assert_eq!(s.matches("When item == b").count(), 2, "{s}");
                assert!(s.contains("direct use"), "{s}");
            }
        });
    }
    inspect(
        "parse",
        include_str!("../../../rustviz-plugin/tests/book/x15_question_in_main_style.rs"),
        |doc| {
            for attr in [replay::TEXT, replay::BRIEF] {
                let words = at(
                    doc,
                    "b@L5:dot:static_lend+hold_end+static_reacquire+ref_go_out_of_scope",
                )
                .attribute(attr)
                .unwrap();
                assert_eq!(words.matches("When ? succeeds").count(), 1, "{words}");
                assert!(
                    words.contains(". The immutable reborrow through b ends"),
                    "{words}"
                );
            }
        },
    );
}

#[test]
fn a_copy_receipt_identifies_its_selected_input() {
    inspect(
        "input",
        include_str!("../../../rustviz-plugin/tests/aggregate_hold_end_1941.rs"),
        |doc| {
            for attr in [replay::TEXT, replay::BRIEF] {
                let words = at(doc, "selected@L78:dot:copy+acquire")
                    .attribute(attr)
                    .unwrap();
                assert_eq!(words.matches("When flag is true, ").count(), 2, "{words}");
                assert!(words.contains("ra"), "{words}");
            }
        },
    );
}

#[test]
fn two_method_invocations_have_distinct_outcomes() {
    inspect(
        "again",
        include_str!("../../../rustviz-plugin/tests/edition2024/let_chain_join_before_if_1460.rs"),
        |doc| {
            for id in [
                "o@L22:dot:move",
                "o>x3@L22:arrow:move",
                "x3@L22:dot:acquire+static_lend+static_reacquire",
                "x3@L22:call:pass_by_static_reference",
            ] {
                for attr in [replay::TEXT, replay::BRIEF] {
                    let words = at(doc, id).attribute(attr).unwrap();
                    assert!(words.starts_with("In the else-if branch, when o matches Some, ")||
                    words.starts_with("When o.is_some() on L20 is false, o.is_some() on L21 is true and o matches Some, ")," {id} {words}");
                    assert!(!words.contains("is false and o.is_some()"), "{words}");
                }
            }
        },
    );
}

#[test]
fn a_release_on_the_selected_string_pattern_cannot_cover_the_wildcard() {
    let src = include_str!(
        "../../../rustviz-plugin/tests/edition2024/progen_1906_1127_46_invalid_state.rs"
    );
    inspect("reacquire", src, |doc| {
        for attr in [replay::TEXT, replay::BRIEF] {
            let words = at(doc, "s3@L21:dot:mutable_reacquire+branch")
                .attribute(attr)
                .unwrap();
            assert!(
                words.starts_with("In the ")
                    && words.contains("hi")
                    && words.contains("ab")
                    && words.contains(" arm, "),
                "{words}"
            );
            assert!(
                words.contains("mutable borrow of s3 created for m ends"),
                "{words}"
            );
        }
    });
}

pub(super) const TWO: &str = "fn go(slot: Option<String>, gate: Option<bool>) -> Option<String> {
    match slot {
        Some(x) => { gate?; gate?; Some(x) },
        _ => None,
    }
}
";

#[test]
fn two_questions_on_the_same_row_have_two_different_returns() {
    inspect("twice", TWO, |doc| {
        for attr in [replay::TEXT, replay::BRIEF] {
            let s = at(doc, "x@L3:dot:acquire+move+owner_go_out_of_scope")
                .attribute(attr)
                .unwrap();
            for prefix in [
                "When matching Some and the first ? fails, ",
                "When matching Some, the first ? succeeds and the second ? fails, ",
                "When matching Some and both ? operators succeed, ",
            ] {
                assert!(s.contains(prefix), "{s}");
            }
            assert_eq!(
                s.matches(if attr == replay::TEXT {
                    "Its resource is dropped."
                } else {
                    "Resource dropped."
                })
                .count(),
                2,
                "{s}"
            );
            assert!(!s.contains("On this path"), "{s}");
            let gate = at(doc, "gate@L3:dot:duplicate+owner_go_out_of_scope")
                .attribute(attr)
                .unwrap();
            assert!(gate.contains("the first ? succeeds, "), "{gate}");
            assert!(gate.contains("both ? operators succeed, "), "{gate}");
        }
    });
}

#[test]
fn a_return_from_the_guarded_arm_has_its_own_end() {
    let source = "fn check(left: bool, right: bool, other: bool, value: Option<String>) {
    match value {
        Some(ref x) if left || right => {
            if other { return; } std::hint::black_box(x);
        }
        rest => drop(rest),
    }
}
fn test(x: bool)->bool {x}
";
    inspect("three_ends", source, |doc| {
        for attr in [replay::TEXT, replay::BRIEF] {
            let words = at(doc, "x@b3_p0@L5:dot:ref_go_out_of_scope")
                .attribute(attr)
                .unwrap();
            let verb = if attr == replay::TEXT {
                "goes out of scope"
            } else {
                "leaves scope"
            };
            for claim in [
                format!("If the guard fails on L3, x {verb} then."),
                format!("If the guard succeeds and other is false, x {verb} here."),
            ] {
                assert!(words.contains(&claim), "{words}")
            }
            let early = at(
                doc,
                "x@b3_p0@L4:dot:duplicate+static_die+ref_go_out_of_scope",
            )
            .attribute(attr)
            .unwrap();
            assert!(
                early.contains(&format!("In the if other branch, x {verb}.")),
                "{early}"
            );
        }
    })
}
