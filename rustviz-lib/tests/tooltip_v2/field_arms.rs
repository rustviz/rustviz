//! The two outward lanes of an or-pattern and the incoming lane of a
//! later arm have different move cuts. Check the two rails and the hit
//! polygon, including both pieces of a bent stroke.
use super::*;

fn check_piece(doc: &Document<'_>, id: &str, bevel: bool, words: Option<(&str, &str)>) {
    pieces(doc, id, bevel, words, words);
}

fn pieces(
    doc: &Document<'_>,
    id: &str,
    bevel: bool,
    center: Option<(&str, &str)>,
    sides: Option<(&str, &str)>,
) {
    let state = id.rsplit_once(':').unwrap().1.split('#').next().unwrap();
    let unavailable = state == "full_privilege_uninit";
    let mut parts = vec!["", "/side1", "/side2"];
    if bevel {
        parts.extend(["/bevel1", "/bevel2"]);
    }
    for part in parts {
        let words = if part.is_empty() { center } else { sides };
        let label = format!("{id}{part}");
        let mut parts = doc
            .descendants()
            .filter(|n| n.attribute("data-rv-id") == Some(&label));
        let n = parts.next().unwrap_or_else(|| panic!("missing {label}"));
        assert!(parts.next().is_none(), "duplicate {label}");
        assert_eq!(n.attribute("data-rv-state"), Some(state), "{label}");
        let style = n.attribute("style").unwrap();
        if part.is_empty() {
            assert!(
                n.has_tag_name("polygon") && n.has_attribute("points"),
                "{label}"
            );
            assert!(style.contains("pointer-events:fill"), "{label}");
        } else {
            let dash = if unavailable { "4 4" } else { "none" };
            assert!(
                style.contains(&format!("stroke-dasharray: {dash};")),
                "{label} {style}"
            );
        }
        let target = n
            .attribute("class")
            .unwrap()
            .split_whitespace()
            .any(|v| v == "tooltip-trigger");
        assert_eq!(target, words.is_some(), "{label}");
        for (attr, text) in [
            (replay::TEXT, words.map(|s| s.0)),
            (replay::BRIEF, words.map(|s| s.1)),
        ] {
            assert_eq!(n.attribute(attr), text, "{label}");
        }
    }
}

fn possible(doc: &Document<'_>, place: &str, payload: &str, row: &str, bend: bool) {
    let id = format!("{place}@L{row}:branch_line:full_privilege_uninit");
    let long =
        format!("The {payload} {place} may have been moved out. You can’t use {place} as a whole.");
    let short = format!("Possible move of the {payload} {place}. No whole use of {place}.");
    let words = Some((long.as_str(), short.as_str()));
    check_piece(doc, &id, bend, words);
    if bend {
        check_piece(doc, &format!("{id}#2"), false, words);
    }
}

fn guarded(fixture: &str, source: &str, payload: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), fixture, source, false);
    let doc = Document::parse(&svg).unwrap();
    for slot in [0, 1] {
        let field = format!("pair.{slot}");
        possible(&doc, &field, payload, "4-5", false);
        let id = format!("{field}@L4-5:branch_line:full_privilege_uninit");
        let record = audit["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["mark"] == id)
            .unwrap();
        assert_eq!(
            record["fact"]["access"]["PartMoved"]["missing"]["id"]["projection"],
            json!([{"field":slot},{"downcast":1},{"field":0}])
        );
    }
}

#[test]
fn guarded_string_alternatives() {
    // Either field read is E0382 on success. Both are readable in the guard.
    guarded("arm_string", STRING, "String in");
}

#[test]
fn guarded_box_alternatives() {
    guarded("arm_box", BOXED, "Some part of");
}

#[test]
fn early_none_keeps_both_possible_moves_on_the_residual_path() {
    // The residual branch does not restore either field. Each
    // payload moved on one incoming alternative before bb16[4].
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "arm_residual", EARLY, false);
    let doc = Document::parse(&svg).unwrap();
    for field in ["pair.0", "pair.1"] {
        let long = format!("The String in {field} may have been moved out. You can’t use {field} as a whole.");
        let short = format!("Possible move of the String in {field}. No whole use of {field}.");
        pieces(
            &doc,
            &format!("{field}@L5:branch_line:full_privilege_uninit"),
            false,
            Some((&long, &short)),
            None,
        );
        possible(&doc, field, "String in", "5-7", false);
    }
}

#[test]
fn inner_match_rejoins_before_outer_else_exit() {
    // The Empty arm retains second. Text takes its payload. Reading
    // second succeeds on entry and fails after the inner match.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "arm_nested", NESTED, false);
    let doc = Document::parse(&svg).unwrap();
    possible(&doc, "second", "Text part of", "14-15", true);
    check_piece(
        &doc,
        "second@L10-11:branch_line:full_privilege",
        false,
        Some(("second owns its Boxed.", "second owns its Boxed.")),
    );
}

#[test]
fn inner_match_ending_in_the_move_explains_the_same_restriction() {
    // Arm order must not select one predecessor’s permission.
    let reversed = NESTED.replace(
        "Boxed::Text(s) => s.len(),\n            Boxed::Empty => 0,",
        "Boxed::Empty => 0,\n            Boxed::Text(s) => s.len(),",
    );
    assert_ne!(NESTED, reversed);
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "arm_reversed", &reversed, false);
    let doc = Document::parse(&svg).unwrap();
    possible(&doc, "second", "Text part of", "14-15", true);
}

#[test]
fn failed_guard_releases_before_the_next_payload_move() {
    // Reading the whole item still succeeds in another guard.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "arm_retry", FALLTHROUGH, false);
    let doc = Document::parse(&svg).unwrap();
    let label = "This line tracks item in the Some(s) arm.";
    check_piece(
        &doc,
        "item@L6-7:branch_line:full_privilege",
        false,
        Some((label, label)),
    );
    check_piece(
        &doc,
        "item@L7-8:branch_line:full_privilege_uninit",
        false,
        Some((
            "The String in item was moved out, so you can’t use item as a whole.",
            "The String in item moved out. No whole use of item.",
        )),
    );
}

const STRING: &str = r#"// combo: guard + or_pat: a guard attached to an or-pattern borrows the bound variable on each alternative before any move in the arm body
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
"#;

const BOXED: &str = r#"// combo: option_box + guard + or_pat: matching a pair of Option<Box<String>> with an or-pattern and guard borrows the inner Box in the guard before moving
fn pick_nonempty(pair: (Option<Box<String>>, Option<Box<String>>)) -> Option<Box<String>> {
    match pair {
        (Some(b), None) | (None, Some(b)) if !b.is_empty() => Some(b),
        (Some(a), Some(_)) if !a.is_empty() => Some(a),
        _ => None,
    }
}

fn main() {
    let _ = pick_nonempty((None, Some(Box::new(String::from("ok")))));
}
"#;

const EARLY: &str = r#"// combo: try_op + or_pat: propagating None via ? inside an or-pattern arm drops both the bound payload and any un-bound sibling from the matched variant
fn parse_either(pair: (Option<String>, Option<String>)) -> Option<usize> {
    match pair {
        (Some(s), None) | (None, Some(s)) => {
            let n = s.parse::<usize>().ok()?;
            Some(n)
        }
        _ => None,
    }
}

fn main() {
    let _ = parse_either((None, Some(String::from("12"))));
}
"#;

const NESTED: &str = r#"// combo: user_enum + let_chain: in if let A(x) = e1 && let B(y) = e2, e1 is already moved if e2 fails so e1 is unusable in else
enum Boxed {
    Text(String),
    Empty,
}

fn pair_len(first: Boxed, second: Boxed) -> usize {
    if let Boxed::Text(a) = first && let Boxed::Text(b) = second {
        a.len() + b.len()
    } else {
        match second {
            Boxed::Text(s) => s.len(),
            Boxed::Empty => 0,
        }
    }
}

fn main() {
    let _ = pair_len(Boxed::Text(String::from("hi")), Boxed::Empty);
}
"#;

const FALLTHROUGH: &str = r#"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => continue,
            Some(s) => s,
            None => continue,
        };
        out.push(s);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
"#;
