//! The arm exits before the common entry. Check each field by its
//! own MovePath. The or-pattern control moves one field, never both.
use super::*;

fn marked(doc: &Document<'_>, id: &str, long: &str, short: &str) {
    let mut count = 0;
    for n in doc.descendants().filter(|n| {
        n.attribute("data-rv-id").is_some_and(|s| {
            s.strip_prefix(id)
                .is_some_and(|suffix| suffix.is_empty() || suffix == "#2")
        })
    }) {
        count += 1;
        assert_eq!(n.attribute(replay::TEXT).unwrap(), long, "{id}");
        assert_eq!(n.attribute(replay::BRIEF).unwrap(), short, "{id}");
    }
    assert!(count > 0, "missing {id}");
}

fn guarded_tuple(fixture: &str, row: usize) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, records) = render(dir.path(), fixture);
    let doc = Document::parse(&svg).unwrap();
    let id = format!("t.1@L{row}-{}:branch_line:full_privilege", row + 1);
    marked(
        &doc,
        &id,
        "t.1.1 was moved out, so you can’t use t.1 as a whole. You can still read t.1.0.",
        "t.1.1 moved out. t.1.0 still usable.",
    );
    let record = records.iter().find(|r| r["mark"] == id).unwrap();
    let field = &record["fact"]["access"]["Partial"]["missing"];
    assert_eq!(field["name"], "t.1.1");
    assert_eq!(field["id"]["projection"].as_array().unwrap().len(), 2);
    assert!(record["witness"]
        .as_str()
        .unwrap()
        .starts_with("Union([Point(Before("));
}

#[test]
fn selected_guard_moves_the_nested_field() {
    // bb7 switches on n. bb8 consumes t.0 and t.1.1. Only the
    // guard-success leg reaches the Goto from bb15 into bb16.
    guarded_tuple("partial_move_one_arm_tuple", 9);
}

#[test]
fn the_same_guard_after_a_previous_match_has_its_own_field_path() {
    guarded_tuple("match_tuple_literal_moves", 11);
}

fn option(field: usize, line: usize, payload: &str, definite: bool, doc: &Document<'_>) {
    let place = format!("pair.{field}");
    let id = format!(
        "{place}@L{line}-{}:branch_line:full_privilege_uninit",
        line + 1
    );
    if definite {
        marked(
            doc,
            &id,
            &format!("The {payload} {place} was moved out, so you can’t use {place} as a whole."),
            &format!("The {payload} {place} moved out. No whole use of {place}."),
        );
    } else {
        marked(
            doc,
            &id,
            &format!(
                "The {payload} {place} may have been moved out. You can’t use {place} as a whole."
            ),
            &format!("Possible move of the {payload} {place}. No whole use of {place}."),
        );
    }
}

#[test]
fn both_strings_move_on_the_second_leg_only() {
    review_paths::inspect("pair_or", PAIR_OR, |doc| {
        option(1, 4, "String in", false, doc);
        option(0, 5, "String in", true, doc);
        option(1, 5, "String in", true, doc);
    });
}

#[test]
fn a_guard_with_its_own_match_does_not_merge_outer_arms() {
    review_paths::inspect("nested_guard", NESTED_GUARD, |doc| {
        for (field, row) in [(0, 4), (1, 4), (0, 5), (1, 6)] {
            option(field, row, "String in", true, doc);
        }
    });
}

#[test]
fn the_box_payload_only_moves_on_the_selected_leg() {
    review_paths::inspect("boxed_or", BOXED_OR, |doc| {
        option(1, 4, "Some part of", false, doc);
        option(0, 5, "Some part of", true, doc);
    });
}

const PAIR_OR: &str = r#"// guard_on_or_pattern_runs_per_alt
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

const NESTED_GUARD: &str = r#"// nested_match_inside_guard_expr
fn select(pair: (Option<String>, Option<String>)) -> String {
    match pair {
        (Some(a), Some(b)) if match b.as_str() { "skip" => false, _ => !a.is_empty() } => a,
        (Some(a), _) => a,
        (_, Some(b)) => b,
        (None, None) => String::new(),
    }
}

fn main() {
    let _ = select((Some(String::from("x")), Some(String::from("skip"))));
}
"#;

const BOXED_OR: &str = r#"// option_box_or_pat_with_guard_on_pair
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
