//! Distinguish unconditional destruction from a guarded cleanup at
//! the same source exit. Exercise the actual tooltip listener.
use super::{
    replay,
    review_paths::{at, inspect},
};
fn check(tag: &str, source: &str, cases: &[(&str, usize, &str)]) {
    inspect(tag, source, |doc| {
        for &(key, want, words) in cases {
            let dot = at(doc, key);
            let count = |name: &str| {
                dot.descendants()
                    .filter(|n| n.tag_name().name() == name)
                    .count()
            };
            assert_eq!(count("circle"), 1, "{key}");
            assert_eq!(count("polygon"), want, "{key}");
            assert_eq!(
                dot.descendants()
                    .filter(|n| n
                        .attribute("style")
                        .is_some_and(|s| s.contains("--rv-drop-notch")))
                    .count(),
                want,
                "{key}"
            );
            for a in [replay::TEXT, replay::BRIEF] {
                assert!(!dot.attribute(a).unwrap().is_empty());
            }
            let text = dot.attribute(replay::TEXT).unwrap();
            assert!(text.contains(words), "{key} {text}");
        }
    })
}
#[test]
fn a_remaining_field_may_require_no_destruction() {
    // p.b unconditionally moved, p.a conditionally moved. The only
    // destructor of a field on exit is reached through its flag.
    check(
        "partial_dots",
        include_str!("../../../rustviz-plugin/tests/fields_maybe_all_moved_1583.rs"),
        &[
            ("p@L18:dot:owner_go_out_of_scope", 0, "only if"),
            ("x@L50:dot:owner_go_out_of_scope", 0, "x.b only if"),
            ("z@L65:dot:owner_go_out_of_scope", 0, "only if"),
        ],
    );
}
#[test]
fn matching_a_variant_does_not_prove_its_payload_is_left() {
    // The Some arm may have consumed the payload. None has no fields.
    // The runtime test branches on both the tag and the payload flag.
    check(
        "guarded_dots",
        r#"pub fn f(t: Option<String>, b: bool) {
    match t {
        Some(x) if {
            drop(&x);
            b
        } => drop(x),
        _ => (),
    }
}
"#,
        &[("t@L9:dot:owner_go_out_of_scope", 0, "only if")],
    );
}
#[test]
fn a_field_matched_as_none_leaves_nothing_to_drop() {
    // One pattern moves a.0 and has seen None in a.1; the other the reverse.
    check(
        "either_field",
        r#"fn combine(a: (Option<String>, Option<String>), b: Option<String>) -> usize {
    if let (Some(x), None) | (None, Some(x)) = a && let Some(y) = b {
        x.len() + y.len()
    } else {
        0
    }
}
"#,
        &[(
            "a@L7:dot:owner_go_out_of_scope",
            0,
            "Rust checks which parts of a still need dropping.",
        )],
    );
    // Control: nothing is known of a.1.
    check(
        "other_field",
        r#"fn f(a: (Option<String>, Option<String>)) -> usize {
    if let (Some(x), _) = a {
        x.len()
    } else {
        0
    }
}
"#,
        &[("a@L7:dot:owner_go_out_of_scope", 1, "")],
    );
}

#[test]
fn the_same_variant_can_arrive_with_or_without_a_payload() {
    check(
        "same_tag",
        r#"fn f(k: u8) {
    let o = Some(String::from("a"));
    match k {
        1 => {
            if let Some(s) = o {
                println!("{}", s);
            }
        }
        _ => {}
    }
}
fn main() { f(1); }
"#,
        &[("o@L11:dot:owner_go_out_of_scope", 0, "only if")],
    );
}
#[test]
fn early_return_runs_the_box_destructor_despite_the_empty_pointee() {
    check(
        "allocation_exit",
        include_str!("../../../rustviz-plugin/tests/box_zst_drop_1608.rs"),
        &[
            ("pending@L26:dot:owner_go_out_of_scope", 1, "Box destructor"),
            ("pending@L28:dot:owner_go_out_of_scope", 1, "Box destructor"),
        ],
    );
}
#[test]
fn testing_the_discriminant_after_a_mutable_call_supersedes_the_initializer() {
    // The call can replace o. The new shared read of its tag is
    // enough on the failing edge of the let. The other leg retains Some.
    check(
        "after_mut",
        include_str!("../../../rustviz-plugin/tests/let_else_borrow_end_1408.rs"),
        &[
            (
                "o@b6_p1@L19:dot:owner_go_out_of_scope",
                0,
                "None has no fields to drop.",
            ),
            (
                "o@b6_p1@L21:dot:owner_go_out_of_scope",
                1,
                "Its resource is dropped.",
            ),
        ],
    );
}

#[test]
fn a_moved_value_on_one_break_removes_the_notch() {
    check(
        "two_breaks",
        r#"fn f(a: bool, b: bool) {
    let s = String::from("a");
    'outer: loop {
        loop {
            if a {
                drop(s);
                break 'outer;
            }
            if b {
                break 'outer;
            }
        }
    }
}
fn main() { f(true, false); }
"#,
        &[(
            "s@L14:dot:owner_go_out_of_scope",
            0,
            "Rust checks a drop flag",
        )],
    );
    check(
        "in_loop",
        include_str!("../../../rustviz-plugin/tests/break_out_after_move_1156.rs"),
        &[(
            "m@L31:dot:owner_go_out_of_scope",
            0,
            "drops m only if it still holds a value.",
        )],
    );
}
#[test]
fn a_flag_on_a_pattern_field_is_conditional() {
    check(
        "or_guard",
        r##"// combo: guard + or_pat: a guard attached to an or-pattern borrows the bound variable on each alternative before any move in the arm body
fn pick_pair(pair: (Option<String>, Option<String>), min: usize) -> String {
    match pair {
        (Some(s), None) | (None, Some(s)) if s.len() >= min => s,
        (Some(a), Some(b)) => format!("{a}+{b}"),
        _ => String::new(),
    }
}

fn main() {
    let _ = pick_pair((Some(String::from("hi")), None), 5);
}
"##,
        &[
            ("pair.0@L8:dot:owner_go_out_of_scope", 0, "drop flag"),
            ("pair.1@L8:dot:owner_go_out_of_scope", 0, "drop flag"),
        ],
    );
}
#[test]
fn both_exits_destroy_the_allocation() {
    check(
        "struct_box",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1711_struct_inner_moves.rs"),
        &[
            (
                "p@b11_p3.q@L29:dot:owner_go_out_of_scope",
                1,
                "Rust runs the Box destructor for p.q here.",
            ),
            (
                "p@b11_p3.q@L31:dot:owner_go_out_of_scope",
                1,
                "Rust runs the Box destructor for p.q here.",
            ),
            (
                "p@b11_p3@L29:dot:owner_go_out_of_scope",
                1,
                "Rust drops p.a[1] and p.z.",
            ),
        ],
    );
}
#[test]
fn a_conditional_exit_gets_a_notch_only_on_its_own_lane() {
    check(
        "branch_move",
        include_str!("../../../rustviz-plugin/tests/break_field_out_1280.rs"),
        &[
            (
                "m@L48:dot:exit_path_move+exit_path_drop",
                1,
                "Rust drops m.bio.",
            ),
            (
                "l@L14:dot:exit_path_move+exit_path_drop",
                1,
                "Rust drops l.bio.",
            ),
        ],
    );
}
#[test]
fn a_whole_local_is_a_resource_on_a_proved_drop() {
    check(
        "local_end",
        include_str!("../../../rustviz-plugin/tests/branch_value_local_994.rs"),
        &[("h@L22:dot:owner_go_out_of_scope", 1, "Rust drops h here.")],
    );
}

#[test]
fn complementary_flags_and_exhausted_fields() {
    check(
        "may_be_empty",
        include_str!("../../../rustviz-plugin/tests/loop_struct_line_1031.rs"),
        &[("y@L115:dot:owner_go_out_of_scope", 0, "checks a drop flag")],
    );
    check(
        "always_two",
        r#"fn f(k: u8) {
    let t = (String::new(), String::new(), String::new());
    match k {
        0 => drop(t.0),
        1 => drop(t.1),
        2 => drop(t.2),
        _ => {}
    }
}
fn main() { f(0); }
"#,
        &[("t@L9:dot:owner_go_out_of_scope", 1, "checks a drop flag")],
    );
}
#[test]
fn the_surviving_array_element_has_a_destructor() {
    check(
        "array_parent",
        r#"fn inspect(rows: [(u8, String); 2]) -> (u8, String) {
    match rows {
        [(lvl @ 1..=3, msg), (_, _)] => (lvl, msg),
        [(lvl, _), (_, ref msg)] => (lvl, msg.clone()),
    }
}
fn main() {
    let _ = inspect([(2, String::from("warn")), (9, String::from("err"))]);
}
"#,
        &[(
            "rows@L6:dot:owner_go_out_of_scope",
            1,
            "Rust drops rows[1].",
        )],
    );
    inspect(
        "array_member",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1711_struct_inner_moves.rs"),
        |doc| {
            for key in [
                "p@b9_p1.a@L17:dot:owner_go_out_of_scope",
                "p@b11_p3.a@L29:dot:owner_go_out_of_scope",
                "p@b11_p3.a@L31:dot:owner_go_out_of_scope",
            ] {
                assert_eq!(
                    at(doc, key)
                        .descendants()
                        .filter(|n| n.tag_name().name() == "polygon")
                        .count(),
                    1,
                    "{key}"
                );
            }
        },
    )
}
#[test]
fn the_second_break_always_drops_its_sibling() {
    check(
        "two_partial_breaks",
        include_str!("../../../rustviz-plugin/tests/p4_loop_review.rs"),
        &[
            ("pair@L113:dot:exit_path_drop", 1, "Rust drops pair.1."),
            (
                "pair@L116:dot:owner_go_out_of_scope",
                1,
                "Rust drops pair.1.",
            ),
        ],
    );
}

#[test]
fn a_selected_continue_bypasses_the_move_in_the_other_arm() {
    check(
        "continue_drop",
        r#"// a shared cleanup used by three distinct continues
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => continue,
            Some(ref s) if s.len() > 4 => s.clone(),
            Some(_) => continue,
            None => continue,
        };
        out.push(s);
    }
    out
}
fn main() {let _=collect_long(vec![Some(String::from("abcd"))]);}
"#,
        &[(
            "item@L8:dot:exit_path_drop",
            1,
            "Rust drops the String in item.",
        )],
    );
}
#[test]
fn an_early_drop_is_not_a_field_flag_at_the_end() {
    inspect(
        "independent_drops",
        include_str!("../../../rustviz-plugin/tests/early_return_field_1141.rs"),
        |doc| {
            let early = at(doc, "e@L43:dot:exit_path_drop");
            assert!(early
                .attribute("data-rv-effect")
                .unwrap()
                .contains("Drop@bb8[3]^"));
            for name in ["name", "bio"] {
                let k = format!("e.{name}@L46:dot:owner_go_out_of_scope");
                let n = at(doc, &k);
                assert_eq!(n.attribute("data-rv-effect"), Some("Drop@bb10[0]/_3"));
                assert!(n
                    .attribute(replay::TEXT)
                    .unwrap()
                    .contains(&format!("Rust drops e.{name} as part of e.")));
                assert!(n
                    .attribute(replay::BRIEF)
                    .unwrap()
                    .contains(&format!("e.{name} dropped with e.")));
                assert!(early
                    .attribute(replay::TEXT)
                    .unwrap()
                    .contains(&format!("Rust drops e.{name}.")));
            }
            let late = at(doc, "e@L46:dot:owner_go_out_of_scope");
            assert_eq!(late.attribute("data-rv-effect"), Some("Drop@bb10[0]/_3"));
            for attr in [replay::TEXT, replay::BRIEF] {
                assert!(!late.attribute(attr).unwrap().contains("if it still holds"));
            }
        },
    );
}
#[test]
fn an_implicit_failure_exit_on_a_shared_receipt_is_plain() {
    inspect(
        "macro_acquire",
        r#"macro_rules! check { ($x:expr) => { $x? }; }
fn test(a: Option<String>, b: Option<String>) -> Option<usize> {
    if let Some(s) = a && check!(b).is_empty() {
        Some(s.len())
    } else {
        None
    }
}
"#,
        |doc| {
            // The receipt at acquisition stays plain. Only the separate
            // failure end drops the String just moved out of Some.
            let dot = at(doc, "s@L3:dot:acquire+exit_path_drop");
            let centres: Vec<_> = dot
                .descendants()
                .filter(|n| n.has_tag_name("circle"))
                .map(|n| {
                    let coord = |a: &str| n.attribute(a).unwrap().parse::<i64>().unwrap();
                    (coord("cx"), coord("cy"))
                })
                .collect();
            let &[(u, v), (x, y)] = centres.as_slice() else {
                panic!("expected a shared acquisition and an isolated drop");
            };
            assert!((u - x).pow(2) + (v - y).pow(2) >= 14 * 14);
            let mut triangles = dot.descendants().filter(|n| n.has_tag_name("polygon"));
            let notch = triangles.next().unwrap();
            assert!(triangles.next().is_none());
            assert_eq!(
                notch.attribute("points").unwrap(),
                format!("{},{} {},{} {},{}", x - 3, y - 1, x + 3, y - 1, x, y + 3)
            );
            assert_eq!(
                dot.descendants()
                    .filter(|n| n
                        .attribute("style")
                        .is_some_and(|s| s.contains("--rv-drop-notch")))
                    .collect::<Vec<_>>(),
                [notch]
            );
            assert!(!dot.attribute(replay::BRIEF).unwrap().is_empty());
            let text = dot.attribute(replay::TEXT).unwrap();
            assert!(text.contains("? fails") && text.contains("Its resource is dropped."));
        },
    );
}
#[test]
fn the_old_variant_can_be_known_empty_inside_a_loop() {
    check(
        "found_empty",
        r#"fn main() {
    let mut queue = vec![String::from("a"), String::from("b")];
    let mut found = None;
    while let Some(item) = queue.pop() {
        if item == "a" {
            found = Some(item);
            break;
        }
        println!("skip {item}");
    }
    println!("{:?} {}", found, queue.len());
}
"#,
        &[(
            "found@L6:dot:owner_drop_at_reassign+acquire",
            0,
            "found gets a new value. It held None, so there is nothing to drop.",
        )],
    );
}
#[test]
fn an_indexed_drop_keeps_the_call_before_the_write() {
    inspect(
        "index_drop",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1642_projected_branch_writes.rs"),
        |doc| {
            for line in [24, 26] {
                let key =
                    format!("values@L{line}:dot:mutable_lend+mutable_reacquire+write_through_ref");
                let n = at(doc, &key);
                assert_eq!(
                    n.descendants()
                        .filter(|s| s.tag_name().name() == "polygon")
                        .count(),
                    1
                );
                for attr in [replay::TEXT, replay::BRIEF] {
                    assert!(n.attribute(attr).unwrap().contains("old element of values"))
                }
                let call = at(
                    doc,
                    &format!("values@L{line}:call:pass_by_mutable_reference"),
                );
                let before = call.attribute("data-rv-before").unwrap();
                assert_eq!(
                    n.attribute("data-rv-proofs")
                        .unwrap()
                        .split_whitespace()
                        .nth(1)
                        .unwrap()
                        .split(':')
                        .next(),
                    Some(before)
                );
            }
        },
    );
}
#[test]
fn a_guarded_temporary_is_not_always_present() {
    check(
        "may_skip_temp",
        include_str!("../../../rustviz-plugin/tests/branch_extended_temp_1397.rs"),
        &[(
            "(temporary)@b9_p0@L32:dot:temporary_drop",
            0,
            "only if it still holds a value",
        )],
    );
}
#[test]
fn a_replaced_box_still_releases_its_allocation() {
    check(
        "box_replace",
        include_str!("../../../rustviz-plugin/tests/box_zst_drop_1608.rs"),
        &[(
            "old@L16:dot:owner_drop_at_reassign+acquire",
            1,
            "Box destructor",
        )],
    );
}

#[test]
fn binding_and_drop_on_one_dot_share_the_whole_destructor() {
    check(
        "one_line_case",
        include_str!("../../../rustviz-plugin/tests/pattern_struct_fields_scope.rs"),
        &[
            (
                "y.name@L11:dot:acquire+owner_go_out_of_scope",
                1,
                "into y.name",
            ),
            (
                "y@L11:dot:acquire+owner_go_out_of_scope",
                1,
                "Its resource is dropped.",
            ),
        ],
    );
}
#[test]
fn some_arrivals_can_empty_both_fields() {
    check(
        "two_empty",
        include_str!("../../../rustviz-plugin/tests/scope_drop_review.rs"),
        &[
            (
                "p@b17_p0@L32:dot:owner_go_out_of_scope",
                0,
                "if p.answer is Err",
            ),
            (
                "p@b17_p0.answer@L32:dot:owner_go_out_of_scope",
                0,
                "goes out of scope",
            ),
        ],
    );
}
#[test]
fn matching_err_moves_the_only_owned_value() {
    check(
        "one_remaining",
        r#"fn f(r: Result<String, String>) -> String {
    match r {
        Ok(_) => String::new(),
        Err(e) => e,
    }
}
"#,
        &[("r@L6:dot:owner_go_out_of_scope", 0, "if r is Ok")],
    );
}
#[test]
fn a_different_question_leaves_the_whole_option_initialized() {
    check(
        "unknown_option",
        r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    let _ = c?;
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
"#,
        &[("a@L2:dot:exit_path_drop", 1, "variant")],
    );
}
#[test]
fn a_returning_guard_can_consume_the_old_value() {
    check(
        "guarding",
        include_str!("../../../rustviz-plugin/tests/match_guard_move_then_reassign_247.rs"),
        &[(
            "s@b4_p1@L8:dot:owner_drop_at_reassign+acquire",
            0,
            "only if it still holds a value",
        )],
    );
}

#[test]
fn a_returned_option_still_needs_drop_by_type() {
    // A call returns Option<String> into _4. The whole temporary is
    // dropped at bb4[3] but no test establishes a Some payload.
    check(
        "unused_insert",
        include_str!("../../../rustviz-plugin/tests/book/c8_13_hashmap_moves_keys.rs"),
        &[(
            "(temporary)@L7:dot:acquire+temporary_drop",
            1,
            "Rust drops this temporary here.",
        )],
    );
}
#[test]
fn a_shared_match_does_not_empty_a_constructed_some() {
    check(
        "shared_match",
        include_str!("../../../rustviz-plugin/tests/book/c6_05_match_on_ref.rs"),
        &[(
            "opt@L8:dot:owner_go_out_of_scope",
            1,
            "Its resource is dropped.",
        )],
    );
}
#[test]
fn a_fallible_call_drops_its_result_by_type() {
    // check returns Result<i32,String>. Neither a Copy Ok payload
    // nor the presence of a whole-value destructor proves an Err.
    check(
        "fallible",
        include_str!("../../../rustviz-plugin/tests/book/c9_05_early_err_return.rs"),
        &[(
            "r@L11:dot:owner_go_out_of_scope",
            1,
            "r goes out of scope. Its resource is dropped.",
        )],
    );
}
#[test]
fn a_nested_tuple_can_lose_its_only_string() {
    check(
        "partial_nested",
        include_str!("../../../rustviz-plugin/tests/partial_move_one_arm_tuple.rs"),
        &[(
            "t.1@L12:dot:owner_go_out_of_scope",
            0,
            "goes out of scope with t",
        )],
    );
}
#[test]
fn the_other_variant_has_no_remaining_sibling() {
    check(
        "other_variant",
        r#"#[derive(Debug)]
enum Choice { Both(String, String), Other(String) }
impl Choice {
    fn consume(self) -> String {
        match self { Choice::Both(x, _) | Choice::Other(x) => x }
    }
}
"#,
        &[(
            "self@L6:dot:owner_go_out_of_scope",
            0,
            "which parts of self",
        )],
    );
}

// A move from the result and the drop of its other fields can share
// one dot. Compare fixed products with successful and failed takes
// from variants on the same source line.
#[test]
fn residual_after_named_and_index_projections() {
    check(
        "residual_after_named_and_index_projections",
        include_str!("../../../rustviz-plugin/tests/temporary_let_else_update_matched_field.rs"),
        &[
            (
                "(temporary)@L69:dot:acquire+move+temporary_drop",
                0,
                "When Rust matches Err",
            ),
            (
                "(temporary_4)@L74:dot:acquire+move+temporary_drop",
                1,
                "drops the remaining initialized fields",
            ),
            (
                "(temporary_8)@L87:dot:acquire+move+temporary_drop",
                1,
                "Rust drops the initialized fields",
            ),
            (
                "(temporary_9)@L88:dot:acquire+move+temporary_drop",
                1,
                "drops the remaining initialized fields",
            ),
            (
                "(temporary_10)@L89:dot:acquire+move+temporary_drop",
                1,
                "drops the remaining initialized parts",
            ),
        ],
    );
}
#[test]
fn projection_from_return_in_a_scrutinee() {
    check(
        "projection_from_return_in_a_scrutinee",
        include_str!("../../../rustviz-plugin/tests/tuple_scrutinee_call_field_1350.rs"),
        &[(
            "(temporary_5)@L18:dot:acquire+move+temporary_drop",
            1,
            "drops the remaining initialized fields",
        )],
    );
}
#[test]
fn projection_after_a_let_chain() {
    check(
        "projection_after_a_let_chain",
        include_str!(
            "../../../rustviz-plugin/tests/edition2024/temporary_let_chain_partly_moved.rs"
        ),
        &[(
            "(temporary_3)@L25:dot:acquire+move+temporary_drop",
            0,
            "matching Err",
        )],
    );
}
#[test]
fn an_empty_tag_can_skip_the_remaining_element() {
    check(
        "an_empty_tag_can_skip_the_remaining_element",
        include_str!("../../../rustviz-plugin/tests/let_else_temp_fork_1481.rs"),
        &[(
            "(temporary)@b10_p1@L18:dot:acquire+move+temporary_drop",
            0,
            "Rust checks which parts",
        )],
    );
}
#[test]
fn ignored_element_of_new_pair() {
    check(
        "ignored_element_of_new_pair",
        r#"
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn mark(_x: u8) {}

fn main() {
    let mut x = Guard(0);
    (_, x) = (Guard(1), Guard(2));
    mark(1);
    drop(x);
}
"#,
        &[(
            "(temporary)@L11:dot:acquire+move+temporary_drop",
            1,
            "drops the remaining initialized fields",
        )],
    );
}
#[test]
fn overridden_field_of_new_pair() {
    check(
        "overridden_field_of_new_pair",
        r#"
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

struct Pair {
    a: Guard,
    b: Guard,
}

fn make_pair() -> Pair {
    Pair { a: Guard(1), b: Guard(2) }
}

fn mark(_x: u8) {}

fn main() {
    let p = Pair { a: Guard(10), ..make_pair() };
    mark(1);
    let _ = (p.a.0, p.b.0);
}
"#,
        &[(
            "(temporary)@L19:dot:acquire+move+temporary_drop",
            1,
            "drops the remaining initialized fields",
        )],
    );
}
#[test]
fn two_fields_of_a_tuple_remain() {
    check(
        "two_fields_of_a_tuple_remain",
        r#"fn make() -> String { "fresh".to_owned() }
fn main() {
    let a = make();
    let b = make();
    let c = make();
    let n = [a, b, c].len();
    let x = make();
    let y = make();
    let z = make();
    let s = (y, x, z).1;
    println!("{s} {n}");
}
"#,
        &[(
            "(temporary_2)@L10:dot:acquire+move+temporary_drop",
            1,
            "drops the remaining initialized fields",
        )],
    );
}

fn visible_replacement(doc: &roxmltree::Document<'_>, key: &str, call: &str) {
    let target = at(doc, key);
    let f = at(doc, call);
    let dot = target
        .descendants()
        .find(|n| n.has_tag_name("circle"))
        .unwrap();
    assert!(target.descendants().any(|n| n.has_tag_name("polygon")));
    assert!(f.has_tag_name("use"));
    assert_eq!(f.attribute("y"), dot.attribute("cy"));
    let x: i64 = dot.attribute("cx").unwrap().parse().unwrap();
    assert_eq!(f.attribute("x").unwrap().parse::<i64>().unwrap(), x + 12);
    assert!(f.has_attribute("data-rv-before"));
    assert_eq!(
        target.attribute("data-rv-loan"),
        f.attribute("data-rv-loan")
    );
    for style in [replay::TEXT, replay::BRIEF] {
        assert!(target.attribute(style).unwrap().contains("old element"));
        assert!(!f.attribute(style).unwrap().is_empty());
    }
}

#[test]
fn both_index_arms_leave_the_replacement_visible() {
    inspect(
        "index_icons",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1642_projected_branch_writes.rs"),
        |doc| {
            for line in [24, 26] {
                visible_replacement(
                    doc,
                    &format!("values@L{line}:dot:mutable_lend+mutable_reacquire+write_through_ref"),
                    &format!("values@L{line}:call:pass_by_mutable_reference"),
                );
            }
        },
    );
}

#[test]
fn residual_has_a_different_dot_from_index_replacement() {
    inspect(
        "try_icon",
        include_str!("../../../rustviz-plugin/tests/try_reassign_1151.rs"),
        |doc| {
            let key = "v@L43:dot:mutable_lend+mutable_reacquire+branch+write_through_ref";
            let write = at(doc, key);
            let failure = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-id")
                        .is_some_and(|id| id.starts_with("v@L43:dot:") && id != key)
                        && n.attribute(replay::TEXT)
                            .is_some_and(|s| s.contains("early exit"))
                })
                .unwrap();
            for style in [replay::TEXT, replay::BRIEF] {
                assert!(write.attribute(style).unwrap().contains("succeeds"));
                assert!(!write.attribute(style).unwrap().contains("early exit"));
                assert!(!failure.attribute(style).unwrap().contains("old element"));
            }
            visible_replacement(doc, key, "v@L43:call:pass_by_mutable_reference");
        },
    );
}

#[test]
fn empty_match_before_a_mutable_binding() {
    check(
        "direct_option",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1581_letelse_ref_mut_then_if.rs"),
        &[
            (
                "opt@L3:dot:exit_path_scope_end",
                0,
                "None has no fields to drop.",
            ),
            (
                "opt@L6:dot:owner_go_out_of_scope",
                1,
                "Its resource is dropped.",
            ),
        ],
    );
}

#[test]
fn discriminant_through_a_fresh_exclusive_reference_before_nested_return() {
    check(
        "exclusive_option",
        include_str!("../../../rustviz-plugin/tests/let_else_nested_exit_1500.rs"),
        &[
            ("p@L16:dot:exit_path_drop", 0, "None has no fields to drop."),
            (
                "p@L19:dot:owner_go_out_of_scope",
                0,
                "None has no fields to drop.",
            ),
            (
                "p@L23:dot:owner_go_out_of_scope",
                1,
                "Its resource is dropped.",
            ),
        ],
    );
}

#[test]
fn a_flagged_index_keeps_the_unconditional_sibling() {
    inspect(
        "element_sibling",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1711_struct_inner_moves.rs"),
        |doc| {
            let field = at(doc, "p@b9_p1.a@L17:dot:owner_go_out_of_scope");
            let other = at(doc, "p@b9_p1.q@L17:dot:owner_go_out_of_scope");
            assert!(field.descendants().any(|n| n.has_tag_name("polygon")));
            for style in [replay::TEXT, replay::BRIEF] {
                assert_eq!(
                    field.attribute(style).unwrap(),
                    "Rust drops p.a[0] only if it still holds a value. Rust drops p.a[1]."
                );
                assert!(!other.attribute(style).unwrap().contains("p.a"));
            }
        },
    );
}

// One arrival at the closing brace dropped the value, the other moved it
// into drop. The words name both, so the dot can't have the notch.
#[test]
fn an_arrival_after_a_move_leaves_the_scope_end_plain() {
    check(
        "chain_drop",
        r#"fn main() {
    let word = Some(String::from("hi"));
    if let Some(w) = word
        && w.len() > 1
    {
        drop(w);
    }
}
"#,
        &[(
            "w@L7:dot:owner_go_out_of_scope",
            0,
            " 1, w goes out of scope.",
        )],
    );
    // Control: every arrival drops w.
    check(
        "chain_read",
        r#"fn main() {
    let word = Some(String::from("hi"));
    if let Some(w) = word
        && w.len() > 1
    {
        println!("{w}");
    }
}
"#,
        &[(
            "w@L7:dot:owner_go_out_of_scope",
            1,
            "Its resource is dropped.",
        )],
    );
}

#[test]
fn a_return_with_its_own_mark_is_no_arrival_at_the_brace() {
    // The value leaves on L5, which has its own mark. L9 always drops it.
    check(
        "returned_owner",
        r#"struct Card { name: String, bio: String }
fn pick(c: bool) -> Card {
    let p = Card { name: String::from("n"), bio: String::from("b") };
    if c {
        return p;
    }
    println!("{}", p.name);
    Card { name: String::from("x"), bio: String::from("y") }
}
fn main() {
    println!("{}", pick(true).bio);
}
"#,
        &[("p@L9:dot:owner_go_out_of_scope", 1, "When c is false, p goes")],
    );
}

#[test]
fn an_early_return_without_a_value_keeps_the_notch_at_the_brace() {
    // The `return` and the `?` have marks of their own. Every path that
    // runs on to the brace drops the value.
    check(
        "return_before_value",
        include_str!("../../../rustviz-plugin/tests/join_type_wording.rs"),
        &[("s@b4_p1@L18:dot:owner_go_out_of_scope", 1, "When flag is false, s goes")],
    );
    check(
        "question_after_move",
        r#"fn send(t: String) -> Option<usize> {
    if t.len() > 3 { Some(t.len()) } else { None }
}
fn f(c: bool) -> Option<usize> {
    let s = String::from("abcd");
    if c {
        let n = send(s)?;
        return Some(n);
    }
    println!("{s}");
    None
}
fn main() {
    f(true);
}
"#,
        &[("s@L12:dot:owner_go_out_of_scope", 1, "When c is false, s goes")],
    );
}

#[test]
fn the_fields_of_a_moved_owner_end_plain_with_it() {
    check(
        "moved_owner",
        r#"struct Card { name: String, bio: String }
fn main() {
    let card = Some(Card { name: String::from("n"), bio: String::from("b") });
    if let Some(p) = card
        && p.name.len() > 1
    {
        drop(p);
    }
}
"#,
        &[
            ("p@L8:dot:owner_go_out_of_scope", 0, " 1, p goes out of scope."),
            // Where the test fails, p and its fields are dropped.
            ("p@L8:dot:owner_go_out_of_scope#2", 1, "is false, p goes out of scope."),
            ("p.name@L8:dot:owner_go_out_of_scope", 1, "is false, p.name goes out of scope with p."),
        ],
    );
    // Control: the return takes one field and drops the other.
    check(
        "early_return_field",
        include_str!("../../../rustviz-plugin/tests/early_return_field_1141.rs"),
        &[("p@L11:dot:owner_go_out_of_scope", 1, "p goes out of scope on return at L9")],
    );
}

// The guard borrows the String mutably, in an arm that can't lead to the
// None arm. The value replaced there is known to be None.
#[test]
fn a_mutable_guard_binding_leaves_the_none_arm_known_empty() {
    let source = |guard: &str, arm: &str| {
        format!(
            r#"fn main() {{
    let mut slot = Some(String::from("draft"));
    let done = false;
    match slot {{
        Some(ref mut text) if {guard} => {{
            text.push_str(" v2");
            println!("{{text}}");
        }}
        Some(_) => println!("done"),
        {arm} => slot = Some(String::from("new")),
    }}
    println!("{{slot:?}}");
}}
"#
        )
    };
    check(
        "guarded_none",
        &source("!done", "None"),
        &[(
            "slot@L10:dot:owner_drop_at_reassign+acquire",
            0,
            "In the None arm",
        )],
    );
    // An earlier borrow whose loan has ended changes nothing either.
    check(
        "borrowed_before",
        r#"fn main() {
    let mut slot = Some(String::from("a"));
    if let Some(s) = slot.as_mut() {
        s.push('b');
    }
    match slot {
        Some(_) => println!("full"),
        None => slot = Some(String::from("c")),
    }
    println!("{slot:?}");
}
"#,
        &[(
            "slot@L8:dot:owner_drop_at_reassign+acquire",
            0,
            "In the None arm",
        )],
    );
    // Control: the other arm replaces a String.
    check(
        "replaced_some",
        r#"fn main() {
    let mut slot = Some(String::from("a"));
    if let Some(s) = slot.as_mut() {
        s.push('b');
    }
    match slot {
        Some(_) => slot = Some(String::from("c")),
        None => println!("empty"),
    }
    println!("{slot:?}");
}
"#,
        &[(
            "slot@L7:dot:owner_drop_at_reassign+acquire",
            1,
            "",
        )],
    );
}

/// The dot's circles and notches, as `(x, y)`.
fn marks(d: &super::Document<'_>, key: &str) -> (Vec<(f64, f64)>, Vec<(f64, f64)>) {
    let dot = at(d, key);
    let circles = dot.descendants().filter(|n| n.has_tag_name("circle"))
        .map(|n| ["cx", "cy"].map(|k| n.attribute(k).unwrap().parse::<f64>().unwrap()).into()).collect();
    let notches = dot.descendants().filter(|n| n.has_tag_name("polygon")).map(|n| {
        let points: Vec<Vec<f64>> = n.attribute("points").unwrap().split_whitespace()
            .map(|p| p.split(',').map(|c| c.parse().unwrap()).collect()).collect();
        let mean = |i: usize| points.iter().map(|p| p[i]).sum::<f64>() / points.len() as f64;
        (mean(0), mean(1))
    }).collect();
    (circles, notches)
}

// An assignment through a Box drops the old value. Nothing leaves, and the
// drop is on the owner's line.
#[test]
fn a_field_replaced_through_a_box_stays_on_the_line() {
    inspect("a_field_replaced_through_a_box", r#"struct Node {
    next: Option<String>,
}
fn main() {
    let mut node = Box::new(Node { next: Some(String::from("a")) });
    node.next = None;
    println!("{:?}", node.next);
}
"#, |d| {
        let (key, start) = ("node@L6:dot:owner_drop_at_reassign", "node@L5:dot:acquire");
        let ((circles, notches), (from, _)) = (marks(d, key), marks(d, start));
        assert_eq!((circles.len(), notches.len()), (1, 1));
        assert_eq!(circles[0].0, from[0].0);
    });
    inspect("a_field_replaced_through_a_box_in_a_loop", r#"struct Node {
    next: Option<Box<Node>>,
}
fn main() {
    let mut list = Some(Box::new(Node { next: None }));
    let mut done = None;
    while let Some(mut node) = list {
        list = node.next.take();
        node.next = done;
        done = Some(node);
    }
    println!("{}", done.is_some());
}
"#, |d| {
        let (key, start) = ("node@L9:dot:owner_drop_at_reassign", "node@L7:dot:acquire");
        let ((circles, notches), (from, _)) = (marks(d, key), marks(d, start));
        assert_eq!((circles.len(), notches.len()), (1, 1));
        assert_eq!(circles[0].0, from[0].0);
    });
}

// Control: the same field of a plain struct has a column of its own.
#[test]
fn a_field_replaced_in_a_struct() {
    check(
        "a_field_replaced_in_a_struct",
        r#"struct Node {
    next: Option<String>,
}
fn main() {
    let mut node = Node { next: Some(String::from("a")) };
    node.next = None;
    println!("{:?}", node.next);
}
"#,
        &[("node.next@L6:dot:owner_drop_at_reassign+acquire", 1, "")],
    );
}
