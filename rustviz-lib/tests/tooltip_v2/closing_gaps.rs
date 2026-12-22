use super::{
    replay,
    review_paths::{at, inspect},
};

fn check(name: &str, source: &str, marks: &[(&str, &str)]) {
    inspect(name, source, |doc| {
        for &(label, x) in marks {
            let target = at(doc, &format!("{label}:line:full_privilege_uninit"));
            assert_eq!(target.attribute(replay::TEXT),Some(format!("{x} may have been moved out on an earlier path, so you can’t read it here.").as_str()));
            assert_eq!(
                target.attribute(replay::BRIEF),
                Some(format!("{x} may have moved. No read here.").as_str())
            );
        }
    })
}
#[test]
fn after_two_distinct_breaks() {
    check(
        "breaks",
        include_str!("../../../rustviz-plugin/tests/loop_break_after_move.rs"),
        &[("w@L59-60", "After the loop, w")],
    )
}
#[test]
fn final_statement_does_not_always_move_the_local() {
    check(
        "maybe",
        include_str!("../../../rustviz-plugin/tests/break_out_after_move_1156.rs"),
        &[("m@L30-31", "m")],
    )
}
#[test]
fn shared_column_identifies_one_live_name() {
    check(
        "shared",
        include_str!("../../../rustviz-plugin/tests/shapes/v13_s39_big150.rs"),
        &[("name@b15_p3@L84-85", "name(L79)")],
    )
}
#[test]
fn nested_loops_have_separate_exits() {
    check(
        "nested",
        include_str!("../../../rustviz-plugin/tests/nested_loop_entry_1019.rs"),
        &[
            ("s@b3_p0@L23-24", "s"),
            ("s@b3_p0@L24-25", "s"),
            ("s@b4_p1@L42-43", "s"),
            ("s@b4_p1@L43-44", "s"),
        ],
    )
}
#[test]
fn exit_conditional_temporary() {
    inspect(
        "exit_temp",
        include_str!("../../../rustviz-plugin/tests/exit_maybe_init_1436.rs"),
        |doc| {
            let n = at(doc, "(temporary_2)@L121-122:line:full_privilege_uninit");
            for key in [replay::TEXT, replay::BRIEF] {
                assert_eq!(
                    n.attribute(key),
                    Some("Only some paths create this temporary.")
                );
            }
        },
    );
}
#[test]
fn early_return_from_either_alternative() {
    inspect(
        "early",
        r#"
fn size(pair: (Option<String>,Option<String>))->Option<usize> {
    match pair {
        (Some(s),None) | (None,Some(s)) => {
            let n=s.parse::<usize>().ok()?;
            Some(n)
        }
        _ => None,
    }
}
"#,
        |doc| {
            for x in ["pair.0", "pair.1"] {
                let n = at(doc, &format!("{x}@L5:branch_line:full_privilege_uninit"));
                assert_eq!(n.attribute(replay::TEXT),Some(format!("The String in {x} may have been moved out. You can’t use {x} as a whole.").as_str()));
                assert_eq!(
                    n.attribute(replay::BRIEF),
                    Some(
                        format!("Possible move of the String in {x}. No whole use of {x}.")
                            .as_str()
                    )
                );
            }
        },
    );
}
#[test]
fn loop_item_arrives_after_iterator_setup() {
    inspect(
        "collect_header",
        include_str!(
            "../../../rustviz-plugin/tests/rv3_issues/1692_for_collect_through_shared_ref_b.rs"
        ),
        |doc| {
            for lines in ["4-5", "5-9"] {
                let n = at(doc, &format!("x@L{lines}:line:partial_privilege"));
                for key in [replay::TEXT, replay::BRIEF] {
                    assert_eq!(
                        n.attribute(key),
                        Some("On each pass, x holds an immutable reference.")
                    );
                }
            }
            let n = at(doc, "x@L9-10:line:partial_privilege");
            assert_eq!(
                n.attribute(replay::TEXT),
                Some("x holds an immutable reference here.")
            );
            assert_eq!(
                n.attribute(replay::BRIEF),
                Some("x holds an immutable reference.")
            );
        },
    );
}

const STAGED: &str = r#"fn run(a: bool, b: bool, x: String, y: String) {
    let z = 'out: {
        if b || a { break 'out Some(if a || !b { x } else { y }); }
        None
    };
    drop(z);
}
"#;
#[test]
fn a_shadowed_arm_can_forbid_a_read_without_moving_at_runtime() {
    inspect(
        "shadowed_read",
        include_str!("../../../rustviz-plugin/tests/rv3_shadowed_call_arguments.rs"),
        |doc| {
            let n = at(doc, "owned@L12-13:line:full_privilege_uninit");
            for style in [replay::TEXT, replay::BRIEF] {
                assert_eq!(
                    n.attribute(style),
                    Some("Rust won’t let you read owned here.")
                );
            }
        },
    );
}
#[test]
fn both_moves_are_conditional_but_their_joins_are_distinct() {
    inspect("staged", STAGED, |doc| {
        for (x, heading) in [
            ("x", "In the inner if branch, "),
            ("y", "In the inner else branch, "),
        ] {
            let n = at(doc, &format!("{x}@L3:dot:move+branch_join+break_jump"));
            for key in [replay::TEXT, replay::BRIEF] {
                let text = n.attribute(key).unwrap();
                assert!(text.starts_with(heading), "{text}");
                assert!(text.contains("At the join, "), "{text}");
                assert_eq!(text.matches(heading).count(), 2, "{text}");
            }
        }
    })
}
#[test]
fn both_true_edges_reach_the_same_break() {
    inspect("staged_store", STAGED, |doc| {
        let n = at(doc, "z@L3:dot:staged_init");
        for key in [replay::TEXT, replay::BRIEF] {
            let text = n.attribute(key).unwrap();
            assert!(
                text.starts_with("When b || a is true, z holds the Some variant"),
                "{text}"
            );
            assert!(text.contains("once the let ends on L5."), "{text}");
            assert_eq!(text.matches("When b || a").count(), 1);
        }
    })
}
#[test]
fn the_first_match_covers_both_reference_exits() {
    inspect(
        "first_match",
        r#"fn main() {
    let mut v = vec![String::new()];
    {
        if let Some(x2) = v.first() && v.len() > 1 && let Some(y2) = v.last() {
            let n = 0;
        }
    }
}
"#,
        |doc| {
            let n = at(doc, "x2@L6:dot:ref_go_out_of_scope");
            assert_eq!(
                n.attribute(replay::TEXT),
                Some("When v.first() returns Some, x2 goes out of scope.")
            );
            assert_eq!(
                n.attribute(replay::BRIEF),
                Some("When v.first() returns Some, x2 leaves scope.")
            );
        },
    );
}
