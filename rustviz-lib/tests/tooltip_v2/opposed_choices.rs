//! A checked but infeasible path still has its own moves and loans.
use super::{
    replay,
    review_paths::{at, inspect},
};

fn headed(source: &str, name: &str, id: &str, prefix: &str) {
    inspect(name, source, |doc| {
        let n = at(doc, id);
        for style in [replay::TEXT, replay::BRIEF] {
            let words = n.attribute(style).unwrap();
            assert!(words.starts_with(prefix), "{id} {style} {words}");
        }
    })
}

#[test]
fn the_false_side_of_the_second_test_is_the_else_arm() {
    headed(
        include_str!("../../../rustviz-plugin/tests/closure_in_arm_nested_if_1528.rs"),
        "opposed_closure",
        "c2@b3_p0>s@b3_p0@L11:arrow:static_die",
        "In the inner else branch, ",
    );
}

#[test]
fn a_negated_condition_selects_the_body_on_false() {
    headed(
        include_str!("../../../rustviz-plugin/tests/if_branch_nested_decls.rs"),
        "opposed_if",
        "String::from>z@L7:arrow:move",
        "In the inner if branch, ",
    );
}

#[test]
fn a_call_between_the_choices_does_not_hide_the_conflict() {
    headed(
        include_str!("../../../rustviz-plugin/tests/edition2024/let_chain_join_before_if_1460.rs"),
        "opposed_chain",
        "String::from>p@L81:arrow:move",
        "In the inner if branch, ",
    );
}

#[test]
fn integer_outcomes_can_be_disjoint_even_when_the_limits_differ() {
    headed(
        include_str!("../../../rustviz-plugin/tests/borrow_wording_review_1909.rs"),
        "opposed_numeric",
        "b@b43_p1>caller@L80:arrow:copy",
        "In the inner if branch, ",
    );
}

#[test]
fn an_untaken_move_and_its_receipt_still_describe_their_own_arm() {
    inspect(
        "opposed_break",
        r#"fn run(a: bool, b: bool, x: String, y: String) {
    let z = 'out: {
        if !b { break 'out Some(if b { x } else { y }); }
        None
    };
    drop(z);
}"#,
        |doc| {
            for style in [replay::TEXT, replay::BRIEF] {
                let words = at(doc, "x@L3:dot:move+branch_join+break_jump")
                    .attribute(style)
                    .unwrap();
                assert_eq!(
                    words.matches("In the inner if branch, ").count(),
                    2,
                    "{words}"
                );
                assert!(words.contains("join") && words.contains("move"), "{words}");
                let y = at(doc, "y@L3:dot:move+branch_join+break_jump")
                    .attribute(style)
                    .unwrap();
                assert_eq!(y.matches("In the inner else branch, ").count(), 2, "{y}");
                let z = at(doc, "z@L3:dot:staged_init").attribute(style).unwrap();
                let fields = if style == replay::TEXT {
                    "with 1 field"
                } else {
                    "(1 field)"
                };
                assert_eq!(
                    z,
                    format!(
                    "When b is false, z holds the Some variant {fields} once the let ends on L5. \
                     The String in z comes from moving x or y."
                )
                );
            }
        },
    );
}

#[test]
fn a_comparison_with_a_second_input_can_contradict_an_earlier_one() {
    inspect(
        "opposed_equality",
        r#"fn run(a: bool, b: bool, x: Option<String>, y: Option<String>) {
    let z = 'out: {
        if a != b { break 'out Some(if a == b { x } else { y }); }
        None
    };
    drop(z);
}"#,
        |doc| {
            for style in [replay::TEXT, replay::BRIEF] {
                let x = at(doc, "x@L3:dot:move+branch_join+break_jump")
                    .attribute(style)
                    .unwrap();
                assert_eq!(x.matches("In the inner if branch, ").count(), 2, "{x}");
                let y = at(doc, "y@L3:dot:move+branch_join+break_jump")
                    .attribute(style)
                    .unwrap();
                assert_eq!(y.matches("In the inner else branch, ").count(), 2, "{y}");
                let z = at(doc, "z@L3:dot:staged_init").attribute(style).unwrap();
                let fields = if style == replay::TEXT {
                    "with 1 field"
                } else {
                    "(1 field)"
                };
                assert_eq!(
                    z,
                    format!(
                        "When a != b, z holds the Some variant {fields} once the let ends on L5. \
                     The Some payload of z comes from moving x or y."
                    )
                );
            }
        },
    );
}

#[test]
fn copy_in_a_short_circuit_test_is_before_the_branch() {
    headed(
        r#"fn run(a: bool, b: bool, x: String, y: String) {
    let v = loop {
        if !b { break if b && !a { x } else { y }; }
        return;
    };
    drop(v);
}"#,
        "opposed_operand",
        "a@L3:dot:duplicate+branch_join",
        "On this path, ",
    );
}

#[test]
fn two_distinct_guard_releases_keep_their_actual_failure_edges() {
    inspect(
        "opposed_guard",
        r#"// A nested match with two possible releases on the same row.
fn pick_copy<T: Copy>(pair: (T, String), ok: bool) -> (T, String) {
    if !ok { pair } else { match pair {
        (x @ _, s) if ok && !s.is_empty() => (x, s),
        (x, s) => (x, s),
    } }
}
fn main() {
    let _ = pick_copy((9u32, String::from("ok")), true);
}"#,
        |doc| {
            for subject in ["pair.0", "pair.1"] {
                let id = format!("{subject}@L4:dot:conditional_release");
                for (style, tail) in [(replay::TEXT, " here"), (replay::BRIEF, "")] {
                    let words = at(doc, &id).attribute(style).unwrap();
                    let clause = format!("the immutable borrow of {subject} ends{tail}.");
                    assert_eq!(words,format!("If the guard fails on L4, {clause} When s.is_empty() is true, {clause}"));
                }
            }
        },
    );
}
