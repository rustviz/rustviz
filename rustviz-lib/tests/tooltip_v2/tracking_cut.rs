//! The normal end of an actual loan, distinct from the later Drop.
//! Check the final joined mark as well as rustc's precise edge.
use super::*;

fn cut(
    svg: &str,
    records: &[Value],
    id: &str,
    long: &str,
    short: &str,
    edges: &[(&str, &str, &str)],
) {
    let doc = Document::parse(svg).unwrap();
    let glyphs = doc
        .descendants()
        .filter(|n| n.attribute("data-rv-id") == Some(id))
        .collect::<Vec<_>>();
    let [mark] = glyphs.as_slice() else {
        panic!("{id} has {} targets", glyphs.len())
    };
    for (attr, words) in [(replay::TEXT, long), (replay::BRIEF, short)] {
        let text = mark.attribute(attr).unwrap();
        assert_eq!(
            text.matches(words).count(),
            1,
            "{id} missing {words} in {text}"
        );
    }
    let claims = records
        .iter()
        .filter(|r| r["mark"] == id && r["tracking_cut"].is_object())
        .collect::<Vec<_>>();
    let [claim] = claims.as_slice() else {
        panic!("{} claims for {id}", claims.len())
    };
    let rows = claim["tracking_cut"]["loans"].as_array().unwrap();
    assert_eq!(rows.len(), edges.len());
    for (r, (issue, from, to)) in rows.iter().zip(edges) {
        assert_eq!(r["issue"], *issue);
        assert_eq!(r["from"], *from);
        assert_eq!(r["to"], *to);
        assert!(r["index"].is_u64());
        assert!(r["region"].is_u64());
    }
}

#[test]
fn call_result_is_the_borrowed_input_not_the_output() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "anonymous_fnparam");
    cut(
        &svg,
        &r,
        "inc_by_ref>c@L3:arrow:copy",
        "inc_by_ref borrows five’s result immutably until the call returns. c receives the value returned by inc_by_ref.",
        "inc_by_ref borrows five’s result immutably for the call. c gets inc_by_ref’s result.",
        &[("bb3[0]", "bb3[2]", "bb4[0]")],
    );
}

#[test]
fn two_result_lifetimes_can_end_before_either_vec_drops() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "borrow_through_aggregate_1340");
    cut(
        &svg,
        &r,
        "(temporary)@L146:dot:temporary_drop",
        "first_res borrows this temporary immutably until the call returns. Rust drops this temporary here.",
        "first_res borrows this temporary immutably for the call. This temporary dropped.",
        &[("bb8[0]", "bb8[2]", "bb9[0]")],
    );
    cut(
        &svg,
        &r,
        "(temporary_3)@L149:dot:temporary_drop",
        "head borrows this temporary immutably until the call returns. Rust drops this temporary here.",
        "head borrows this temporary immutably for the call. This temporary dropped.",
        &[("bb16[0]", "bb16[2]", "bb17[0]")],
    );
}

#[test]
fn two_equal_makers_in_one_call_retain_argument_order() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "fx5_try_in_heads");
    for (id, pos, issue) in [
        ("(temporary)@L20:dot:temporary_drop", 1, "bb3[1]"),
        ("(temporary_2)@L20:dot:temporary_drop", 2, "bb6[1]"),
    ] {
        cut(
            &svg,
            &r,
            id,
            &format!(
                "f borrows this temporary immutably as argument {pos} until the call returns. Rust drops this temporary here."
            ),
            &format!(
                "f borrows this temporary immutably as argument {pos} for the call. This temporary dropped."
            ),
            &[(issue, "bb6[3]", "bb7[0]")],
        );
    }
}

#[test]
fn explicit_mutable_argument_has_a_two_phase_reborrow() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "for_head_moved_1129_1164");
    cut(
        &svg,
        &r,
        "(temporary)@b16_p2@L51:dot:temporary_drop",
        "param_ref borrows this temporary mutably until the call returns. Rust drops this temporary here.",
        "param_ref borrows this temporary mutably for the call. This temporary dropped.",
        &[("bb4[1]", "bb4[3]", "bb5[0]")],
    );
}

#[test]
fn a_temporary_and_the_reference_to_it_are_distinct_loans() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "rv3_facts_review_1850");
    cut(
        &svg,
        &r,
        "(temporary)@L88:dot:acquire+temporary_drop",
        "This temporary now owns a P. The immutable borrows of this temporary and its reference end when double_ref returns. Rust drops this temporary here.",
        "This temporary owns a new P. The immutable borrows of this temporary and its reference end when double_ref returns. This temporary dropped.",
        &[
            ("bb21[1]", "bb21[4]", "bb22[0]"),
            ("bb21[2]", "bb21[4]", "bb22[0]"),
        ],
    );
}

#[test]
fn show_receives_a_slice_and_the_string_stays_borrowed_through_it() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "extended_temporary");
    let end = "The immutable borrow of this temporary ends when show returns.";
    cut(
        &svg,
        &r,
        "(temporary_4)@L20:dot:acquire+temporary_drop",
        &format!(
            "s in show receives an immutable reborrow of the resulting slice. {end} Rust drops this temporary here."
        ),
        &format!(
            "Immutable reborrow of the resulting slice for s in show. {end} This temporary dropped."
        ),
        &[("bb9[0]", "bb10[2]", "bb11[0]")],
    );
}

#[test]
fn array_elements_precede_the_borrow_and_drop_follows_it() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "temporary_drop_macros_literals");
    cut(
        &svg,
        &r,
        "(temporary_6)@L20:dot:acquire+temporary_drop",
        "element 1 of this temporary now owns a String moved from make’s result. len borrows this temporary immutably until the call returns. Rust drops this temporary here.",
        "element 1 of this temporary gets a String from make (moved). len borrows this temporary immutably for the call. This temporary dropped.",
        &[("bb23[1]", "bb25[2]", "bb26[0]")],
    );
}

#[test]
fn discard_ends_the_loan_without_dropping_the_extended_string() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "rv3_facts_review_1833");
    let end = "The immutable borrow of this temporary ends at let _.";
    cut(
        &svg,
        &r,
        "String::from>(temporary)@b55_p1@L246:arrow:move",
        &format!("This temporary receives the value returned by String::from. {end}"),
        &format!("This temporary holds String::from’s result. {end}"),
        &[("bb1[0]", "bb1[1]", "bb1[2]")],
    );
}

#[test]
fn success_payload_is_the_receiver_before_replacement() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "known_bugs/1736_try_call_arguments");
    cut(
        &svg,
        &r,
        "to_string>text@L16:arrow:move",
        "After two ? operations succeed, to_string borrows the ? result immutably for the call. The replacement String returned by to_string moves to text.",
        "After two ? operations succeed, to_string borrows the ? result immutably for the call. Move from to_string’s result to text as a replacement.",
        &[("bb14[4]", "bb14[5]", "bb17[0]")],
    );
}

#[test]
fn comparison_borrows_two_separate_tuple_operands() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "rv3_mf2_staging_occurrences");
    cut(
        &svg,
        &r,
        "eq>caller@L29:arrow:copy",
        "eq borrows both temporary tuples immutably until the call returns. The call to eq supplies this function’s return value.",
        "eq borrows both temporary tuples immutably for the call. eq’s result is returned.",
        &[
            ("bb7[0]", "bb7[12]", "bb8[0]"),
            ("bb7[9]", "bb7[12]", "bb8[0]"),
        ],
    );
}

#[test]
fn guard_ends_on_rejection_or_after_the_final_binding_check() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "ctor_scrutinee_807");
    cut(
        &svg,
        &r,
        "k@L42:dot:acquire+move+owner_go_out_of_scope",
        "In the Some arm, Rust borrows the value matched by k immutably until the guard ends. You can’t move or reassign k during the guard.",
        "In the Some arm, the immutable borrow of k’s matched value ends with the guard. No move or reassignment during the guard.",
        &[
            ("bb4[1]", "bb5[2]", "bb7[0]"),
            ("bb4[1]", "bb6[3]", "bb6[4]"),
        ],
    );
}

#[test]
fn identical_inner_calls_name_their_argument_positions() {
    let d = tempfile::tempdir().unwrap();
    let (svg, records) = render(d.path(), "fx2_ver9_wording");
    let doc = Document::parse(&svg).unwrap();
    for (mark, pos, issue) in [
        (
            "String::from>(temporary)@b17_p3@L79:arrow:move",
            1,
            "bb10[0]",
        ),
        (
            "String::from>(temporary_2)@b17_p1@L79:arrow:move",
            2,
            "bb11[0]",
        ),
    ] {
        let n = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(mark))
            .unwrap();
        assert_eq!(
            n.attribute(replay::TEXT).unwrap(),
            format!(
                "This temporary receives the value returned by String::from. comparison receives an immutable reference to this temporary as argument {pos}. This borrow ends when comparison returns."
            )
        );
        assert_eq!(
            n.attribute(replay::BRIEF).unwrap(),
            format!(
                "This temporary holds String::from’s result. comparison borrows it immutably as argument {pos} for the call."
            )
        );
        let p = records
            .iter()
            .find(|p| p["mark"] == mark && p["show_temporary_position"] == true)
            .unwrap();
        assert_eq!(p["interval"]["limit"]["Argument"]["argument"], pos);
        assert_eq!(p["interval"]["issue"], issue);
    }
}

#[test]
fn get_borrows_on_entry_not_only_if_let_else_fails() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "rv3_issues/1816_letelse_receiver_temp");
    cut(
        &svg,
        &r,
        "(temporary)@L5:dot:acquire+branch",
        "get borrows this temporary immutably until the call returns.",
        "get borrows this temporary immutably for the call.",
        &[("bb0[4]", "bb0[5]", "bb3[0]")],
    );
    let doc = Document::parse(&svg).unwrap();
    let drop = doc
        .descendants()
        .find(|m| m.attribute("data-rv-id") == Some("(temporary)@L5:dot:temporary_drop"))
        .unwrap();
    assert_eq!(
        drop.attribute(replay::TEXT),
        Some("When Rust matches None, Rust drops this temporary here.")
    );
    assert_eq!(
        drop.attribute(replay::BRIEF),
        Some("When Rust matches None, this temporary dropped.")
    );
}

#[test]
fn wildcard_can_discard_a_reference_before_the_later_drop() {
    let d = tempfile::tempdir().unwrap();
    let src = r#"// The wildcard discards its reference. The temporary lives to the closing brace.
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn mark(_x: u8) {}

fn main() {
    let _ = &Guard(1);
    mark(1);
    let _keep = &Guard(2);
    mark(2);
}
"#;
    let (svg, side) = render_source(d.path(), "wild_temporary", src, false);
    let records = side["records"].as_array().unwrap();
    cut(
        &svg,
        records,
        "(temporary)@L10:dot:acquire",
        "Rust borrows this temporary immutably until let _ discards the reference.",
        "The immutable borrow of this temporary ends at let _.",
        &[("bb0[3]", "bb0[4]", "bb0[5]")],
    );
    assert_eq!(
        records
            .iter()
            .filter(|r| r["tracking_cut"]["view"] == "Wild")
            .count(),
        1
    );
    assert!(records
        .iter()
        .any(|r| r["mark"] == "(temporary)@L14:dot:temporary_drop"
            && r["explain"] == "Rust drops this temporary here."));
}

#[test]
fn the_temporary_survives_the_method_until_comparison_succeeds() {
    let d = tempfile::tempdir().unwrap();
    let (svg, r) = render(d.path(), "rv3_1954_inline_calls");
    cut(
        &svg,
        &r,
        "inline_try>(temporary_4)@L27:arrow:move",
        "This temporary receives the value returned by inline_try. Rust borrows this temporary immutably until assert_eq! succeeds.",
        "This temporary holds inline_try’s result. Rust borrows this temporary immutably until assert_eq! succeeds.",
        &[("bb14[0]", "bb16[0]", "bb17[0]")],
    );
}

#[test]
fn borrowing_a_ref_guard_has_two_distinct_last_uses() {
    let d = tempfile::tempdir().unwrap();
    let src = r#"// The guard must drop before the else block borrows the cell again.
use std::cell::RefCell;

fn maybe_push(cell: &RefCell<Vec<usize>>) -> usize {
    if let Some(&first) = cell.borrow().first() {
        first
    } else {
        let mut insert = || cell.borrow_mut().push(7);
        insert();
        7
    }
}

fn main() {
    let c = RefCell::new(Vec::new());
    let _ = maybe_push(&c);
}
"#;
    let (svg, side) = render_source(d.path(), "guard_copy", src, false);
    let text = "The immutable borrow of this guard ends at None or after copying through Some’s reference.";
    cut(
        &svg,
        side["records"].as_array().unwrap(),
        "borrow>(temporary)@b4_p0@L5:arrow:move",
        &format!("This temporary receives the value returned by borrow. {text}"),
        &format!("This temporary holds borrow’s result. {text}"),
        &[
            ("bb1[0]", "bb4[3]", "bb7[0]"),
            ("bb1[0]", "bb6[1]", "bb6[2]"),
        ],
    );
}

#[test]
fn a_printed_temporary_without_a_drawing_site_stays_unplaced() {
    let d = tempfile::tempdir().unwrap();
    let (svg, rows) = render(d.path(), "try_no_drop_glue_1137");
    // At L64 the formatter borrows the result of pick at bb6[0].
    // The loan ends on bb9[4] -> bb10[0]. There was no glyph for
    // this call, and ManuallyDrop supplies no destructor dot either.
    let doc = Document::parse(&svg).unwrap();
    assert!(doc.descendants().any(|n| n.attribute("data-rv-kind") == Some("dot")));
    assert!(!doc.descendants().any(|n| n.attribute("data-rv-line") == Some("64")
        && n.attribute("data-rv-id").is_some()));
    assert!(!rows.iter().any(|r| r["mark"].as_str().is_some_and(|s| s.starts_with("pick>@L64:"))));
}

#[test]
fn guard_commit_follows_negation_and_never_qualifies_the_read_or_failure() {
    let d = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(
        d.path(),
        "negated_guard",
        r#"// Rust switches on is_empty, the operand of !. The false successor commits.
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn make() -> (Guard, String) {
    (Guard(1), String::from("ok"))
}

fn take_early() -> String {
    match make() {
        (_, s) if !s.is_empty() => return s,
        _ => String::new(),
    }
}

fn main() {
    let _ = take_early();
}
"#,
        false,
    );
    let r = side["records"].as_array().unwrap();
    cut(
        &svg,
        r,
        "s@L13:dot:acquire+move+owner_go_out_of_scope",
        "Rust borrows the value matched by s immutably until the guard ends. You can’t move or reassign s during the guard.",
        "The immutable borrow of s’s matched value ends with the guard. No move or reassignment during the guard.",
        &[
            ("bb3[1]", "bb4[0]", "bb5[0]"),
            ("bb3[1]", "bb6[2]", "bb6[3]"),
        ],
    );
    let doc = Document::parse(&svg).unwrap();
    for attr in [replay::TEXT, replay::BRIEF] {
        let caption = |id: &str| {
            doc.descendants()
                .find(|m| m.attribute("data-rv-id") == Some(id))
                .unwrap()
                .attribute(attr)
                .unwrap()
        };
        let cue = "If the guard succeeds, ";
        let view = caption("s@L13:dot:acquire+move+owner_go_out_of_scope");
        assert_eq!(view.matches(cue).count(), 4);
        assert!(
            !view.contains("On this path")
                && !view.contains("If the guard succeeds, Rust borrows")
                && !view.contains("If the guard succeeds, the immutable borrow")
        );
        assert_eq!(
            caption("s>caller@L13:arrow:move"),
            "If the guard succeeds, move from s to the return value."
        );
        assert!(caption("(temporary)@b9_p0>s@L13:arrow:move").starts_with(cue));
        assert!(!caption("String::new>caller@L14:arrow:move").contains(cue));
    }
    let rejected = r
        .iter()
        .filter(|p| p["arm"] == "bb4[0] -> bb5[0]")
        .collect::<Vec<_>>();
    assert!(!rejected.is_empty());
    assert!(rejected
        .iter()
        .all(|p| p["cue"]["GuardCommit"].is_null() && p["fact"]["kind"] != "Store"));
}

#[test]
fn a_mutable_call_keeps_the_original_vector_element_receipt() {
    let d = tempfile::tempdir().unwrap();
    let (svg, rows) = render(d.path(), "chain_writes_1082");
    for (id, pos, issue) in [
        ("(temporary_3)@L24:dot:temporary_drop", 1, "bb32[1]"),
        ("(temporary_4)@L24:dot:temporary_drop", 2, "bb37[1]"),
    ] {
        let first = format!(
            "Before calling moved, String::new()’s result moved into element 0 of the vector borrowed for argument {pos}."
        );
        cut(
            &svg,
            &rows,
            id,
            &format!("{first} The mutable borrow ends when moved returns. Vector dropped."),
            &format!(
                "{first} Vector borrowed mutably until moved returns. This temporary dropped."
            ),
            &[(issue, "bb37[3]", "bb38[0]")],
        );
        for row in rows.iter().filter(|q| q["mark"] == id) {
            assert!(row["evidence"]
                .as_str()
                .unwrap()
                .contains("constructed member"));
            for k in ["explain", "brief"] {
                assert!(row[k].as_str().unwrap().split_whitespace().count() <= 25);
            }
        }
    }
}

#[test]
fn the_input_borrow_ends_before_either_question_drop() {
    let d = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(
        d.path(),
        "input_before_outcomes",
        r#"// Both drops follow the call which produces the input to ?.
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

impl Guard {
    fn check(&self) -> Option<u8> {
        if self.0 > 0 { Some(self.0) } else { None }
    }
}

fn run() -> Option<u8> {
    let n = Guard(1).check()?;
    Some(n + 1)
}

fn main() {
    let _ = run();
}
"#,
        false,
    );
    let r = side["records"].as_array().unwrap();
    let mark = "(temporary)@L14:dot:acquire+temporary_drop+owner_go_out_of_scope";
    cut(&svg, r, mark,
        "check borrows this temporary immutably until the call returns. When ? takes the early exit, Rust drops this temporary here. When ? succeeds, Rust drops this temporary here.",
        "check borrows this temporary immutably for the call. When ? takes the early exit, this temporary dropped. When ? succeeds, this temporary dropped.",
        &[("bb0[6]", "bb0[7]", "bb1[0]")]);
    for (edge, site) in [
        ("bb2[3] -> bb4[0]", "bb7[2]"),
        ("bb2[3] -> bb5[0]", "bb5[5]"),
    ] {
        assert!(r.iter().any(|q| q["mark"] == mark
            && q["arm"] == edge
            && q["witness"] == format!("Point(At({site}))")
            && q["fact"]["kind"] == "Drop"));
    }
}
