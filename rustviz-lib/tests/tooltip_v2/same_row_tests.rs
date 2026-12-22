//! The borrow used to test a second pattern starts on success of the
//! FIRST switch. Give the reader its name, also on the copied arrow.
use super::{render, render_panels, replay, Document};
use serde_json::Value;

fn starts(rows: &[Value], target: &str, split: &str, heading: &str, subject: &str) {
    let proof = rows
        .iter()
        .find(|p| {
            p["fact"]["kind"] == "Borrow"
                && p["fact"]["loan"]["source"]["name"] == target
                && p["arm"]
                    .as_str()
                    .is_some_and(|edge| edge.starts_with(split))
                && p["explain"].as_str().unwrap().contains("starts here")
        })
        .unwrap_or_else(|| panic!("no guarded borrow of {target} at {split}"));
    let id = &proof["id"];
    for r in rows
        .iter()
        .filter(|r| &r["id"] == id || &r["fact"]["label"]["Related"]["original"] == id)
    {
        for style in ["explain", "brief"] {
            assert!(
                r[style].as_str().unwrap().starts_with(heading),
                "{}",
                r[style]
            );
        }
    }
    let cue = &proof["cue"];
    let single = if let Some(terms) = cue["All"].as_array() {
        &terms.last().unwrap()[2]
    } else {
        cue
    };
    let test = &single["Enum"]["tested"];
    assert_eq!(test["place"]["name"], subject);
    assert_eq!(test["split"], split);
    assert_ne!(test["other"], test["split"]);
}

#[test]
fn the_copied_gate_precedes_the_borrowed_pattern() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "edition2024/if_let_chain_copy_first");
    // bb2[6] tests y (_3), bb4[3] creates &_1 and only
    // bb4[5] reads the discriminant through that new borrow.
    starts(&rows, "x", "bb2[7]", "When y matches Some, ", "y");
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
    for mark in ["x@L13:dot:static_lend", "x>a@L13:arrow:static_borrow"] {
        let n = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(mark))
            .unwrap();
        for k in [replay::TEXT, replay::BRIEF] {
            assert!(n.attribute(k).unwrap().contains("When y matches Some, "));
        }
    }
    let changed = svg.replace("When y matches Some, ", "When x matches Some, ");
    assert_ne!(svg, changed);
    assert!(replay::audit(&doc, &changed, &rows, &rows).is_err());
}

#[test]
fn borrowed_first_pattern_under_an_else_if() {
    // bb8 reads (*_10), with _10 = &_1. The earlier Boolean
    // in bb4 must also stay in the condition for borrowing y.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "edition2024/else_if_let_chain_two_bindings");
    starts(
        &rows,
        "y",
        "bb8[4]",
        "When c is false and x matches Some, ",
        "x",
    );
}

#[test]
fn a_mutable_second_pattern_still_depends_on_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "edition2024/if_let_chain_else_write_through");
    for t in ["x", "y"] {
        starts(&rows, t, "bb2[4]", "When o matches Some, ", "o");
    }
}

#[test]
fn move_from_first_then_test_another_option() {
    let dir = tempfile::tempdir().unwrap();
    let (_, log) = render_panels(
        dir.path(),
        "chain_moves_first",
        r#"pub fn f(a: Option<String>, b: Option<String>) -> usize {
    if let Some(x) = a && let Some(y) = &b && x.len() > y.len() {
        return x.len();
    }
    b.map(|s| s.len()).unwrap_or(0)
}
"#,
        false,
    );
    starts(
        log["records"].as_array().unwrap(),
        "b",
        "bb0[3]",
        "When a matches Some, ",
        "a",
    );
}

#[test]
fn two_fields_are_separate_subjects() {
    let dir = tempfile::tempdir().unwrap();
    let (_, log) = render_panels(
        dir.path(),
        "chain_two_fields",
        r#"pub struct Pair { pub y: Option<u32>, pub x: Option<String> }
pub fn check(p: Pair) {
    if let Some(b) = p.y && let Some(a) = &p.x {
        println!("{b}: {a}");
    }
}
"#,
        false,
    );
    starts(
        log["records"].as_array().unwrap(),
        "p.x",
        "bb0[2]",
        "When p.y matches Some, ",
        "p.y",
    );
}

#[test]
fn the_heading_is_derived_from_the_selected_variant() {
    let dir = tempfile::tempdir().unwrap();
    let (_, log) = render_panels(
        dir.path(),
        "chain_result",
        r#"pub fn check(gate: Result<i32, bool>, slot: Result<String, ()>) {
    if let Ok(t) = gate && let Ok(x) = &slot {
        println!("{t} {x}");
    }
}
"#,
        false,
    );
    starts(
        log["records"].as_array().unwrap(),
        "slot",
        "bb0[2]",
        "When gate matches Ok, ",
        "gate",
    );
}

#[test]
fn the_same_subject_has_one_explanation_for_a_shared_end() {
    // _3 is bound only on the Some edge of bb0. bb2 tests &_1. The
    // StorageDead(_3) on either edge uses exactly the same closing
    // brace. In particular, y cannot be both Some and None here.
    let dir = tempfile::tempdir().unwrap();
    let (panels, log) = render_panels(
        dir.path(),
        "chain_one_subject",
        r#"pub fn check(y: Option<u32>) {
    if let Some(n) = y && let Some(r) = &y {
        println!("{n}: {r}");
    }
}
"#,
        false,
    );
    let svg = panels["timeline_panel"].as_str().unwrap();
    let doc = Document::parse(svg).unwrap();
    let rows = log["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, svg, rows, rows), Ok(()));
    let on_brace = |p: &&Value| p["mark"] == "n@L4:dot:owner_go_out_of_scope";
    let mut ends: Vec<_> = rows
        .iter()
        .filter(on_brace)
        .map(|p| p["witness"].as_str().unwrap())
        .collect();
    ends.sort_unstable();
    assert_eq!(ends, ["Point(At(bb8[9]))", "Point(At(bb9[1]))"]);
    let index = rows
        .iter()
        .position(|r| r["phrase"]["SharedPattern"].is_object())
        .unwrap();
    for (field, replacement) in [("bind", "bb2[3]"), ("subject", "n"), ("test", "bb2[6]")] {
        let mut fake = rows.clone();
        fake[index]["phrase"]["SharedPattern"][field] = Value::from(replacement);
        assert!(replay::audit(&doc, svg, &fake, &fake).is_err());
    }
    let mut duplicate = rows.clone();
    duplicate[index + 1]["arm"] = rows[index]["arm"].clone();
    assert!(replay::audit(&doc, svg, &duplicate, &duplicate).is_err());
    let dot = doc
        .descendants()
        .find(|p| p.attribute("data-rv-id") == Some("n@L4:dot:owner_go_out_of_scope"))
        .unwrap();
    for k in [replay::TEXT, replay::BRIEF] {
        let words = dot.attribute(k).unwrap();
        assert!(words.starts_with("When y matches Some, n "), "{words}");
        assert_eq!(words.matches("scope").count(), 1, "{words}");
        assert!(!words.contains("None"), "{words}");
        for n in doc.descendants() {
            if let Some(t) = n.attribute(k) {
                assert!(!t.contains("y matches Some and y matches"), "{t}");
            }
        }
        assert!(doc
            .descendants()
            .any(|n| n.attribute("data-rv-var") == Some("r")
                && n.attribute(k)
                    .is_some_and(|t| t.starts_with("When both tests of y match Some, "))));
    }
}

#[test]
fn the_failed_second_pattern_keeps_all_three_tests() {
    // The bb10 -> bb15 edge means the later test of y failed.
    // Earlier, c selected the else branch and x provided the value of a.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "edition2024/else_if_let_chain_two_bindings");
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
    let heading = "When c is false, x matches Some and y matches None, ";
    for (mark, witness) in [
        ("x@L14:dot:static_reacquire", "Edge(bb10[6], bb15[0])"),
        (
            "a@L14:dot:static_borrow+acquire+static_die",
            "Edge(bb10[6], bb15[0])",
        ),
        ("a@L17:dot:ref_go_out_of_scope", "Point(At(bb15[1]))"),
    ] {
        let proof = rows
            .iter()
            .find(|r| r["mark"] == mark && r["witness"] == witness)
            .unwrap();
        for style in ["explain", "brief"] {
            assert!(
                proof[style].as_str().unwrap().starts_with(heading),
                "{}",
                proof[style]
            );
        }
        let dot = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(mark))
            .unwrap();
        for k in [replay::TEXT, replay::BRIEF] {
            assert!(dot.attribute(k).unwrap().contains(heading));
        }
    }
}

fn paired_words(name: &str, src: &str, heads: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let (panels, log) = render_panels(dir.path(), name, src, false);
    let svg = panels["timeline_panel"].as_str().unwrap();
    let doc = Document::parse(svg).unwrap();
    let rows = log["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, svg, rows, rows), Ok(()));
    for k in [replay::TEXT, replay::BRIEF] {
        for head in heads {
            assert!(
                doc.descendants()
                    .any(|p| p.attribute(k).is_some_and(|t| t.contains(head))),
                "{name}: {k} {head}"
            );
        }
        for t in doc.descendants().filter_map(|p| p.attribute(k)) {
            for wrong in [
                "y matches Some and y matches",
                "m and gate match Some and m matches",
                "When Rust matches Some,",
                "When matching Some and",
            ] {
                assert!(!t.contains(wrong), "{name}: {k} {t}");
            }
        }
    }
}

#[test]
fn a_loop_keeps_the_two_tests_of_one_value() {
    paired_words(
        "peer_same_break",
        r#"pub fn check(y:Option<u32>, flags:&[bool]) {
    for c in flags {
        if let Some(n) = y && let Some(r) = &y {
            if *c { break; }
            println!("{n} {r}");
        }
    }
}
"#,
        &[
            "On each pass where both tests of y match Some, ",
            "On each pass where the second test of y doesn't match, ",
        ],
    );
}

#[test]
fn an_outer_test_can_precede_testing_the_same_value_twice() {
    paired_words(
        "peer_nested",
        r#"pub fn check(m: Option<u32>, gate:bool) {
    if gate { return; } else if let Some(a) = m && let Some(b) = &m {
        println!("{a} {b}");
    }
}
"#,
        &["When gate is false and m matches Some twice, "],
    );
}

#[test]
fn one_condition_can_separate_two_tests_of_a_value() {
    paired_words(
        "peer_third",
        r#"pub fn check(m: Option<u32>, gate:Option<i32>) {
    if let Some(a) = m && let Some(b) = gate && let Some(c) = &m {
        println!("{a} {b} {c}");
    }
}
"#,
        &["When gate matches Some but m’s second test fails, "],
    );
}

#[test]
fn a_second_pattern_can_depend_on_a_call() {
    paired_words(
        "peer_call1",
        r#"pub fn accept(g: fn()->Option<u8>, j: Option<String>) {
    if let Some(n) = g() && let Some(s) = &j {
        println!("{n} {s}");
    }
}
"#,
        &["When g() returns Some, "],
    );
}

#[test]
fn a_pair_of_method_calls_reports_which_result_was_tested() {
    paired_words(
        "peer_unnamed",
        r#"pub fn check(p: &Option<String>, q: &Option<String>) {
    if let Some(x) = p.as_ref() && let Some(y) = q.as_ref() {
        println!("{x} {y}");
    }
}
"#,
        &[
            "When p.as_ref() returns Some, ",
            "When p.as_ref() returns Some and q.as_ref() returns None, ",
        ],
    );
}
