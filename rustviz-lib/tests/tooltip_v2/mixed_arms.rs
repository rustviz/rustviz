//! An outer arm can have several normal exits. The move in the inner
//! pattern justifies a whole-use denial, but only on one of the exits.
use super::*;

fn check(
    source: &str,
    fixture: &str,
    slot: &str,
    index: usize,
    rows: &str,
    payload: &str,
    mixed: bool,
) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), fixture, source, false);
    let doc = Document::parse(&svg).unwrap();
    let (long, short) = if mixed {
        (
            format!(
                "The {payload} {slot} may have been moved out. You can’t use {slot} as a whole."
            ),
            format!("Possible move of the {payload} {slot}. No whole use of {slot}."),
        )
    } else {
        (
            format!("The {payload} {slot} was moved out, so you can’t use {slot} as a whole."),
            format!("The {payload} {slot} moved out. No whole use of {slot}."),
        )
    };
    for bend in ["", "#2"] {
        let id = format!("{slot}@L{rows}:branch_line:full_privilege_uninit{bend}");
        for suffix in ["", "/line"] {
            let mark = format!("{id}{suffix}");
            let mut nodes = doc
                .descendants()
                .filter(|n| n.attribute("data-rv-id") == Some(mark.as_str()));
            let n = nodes.next().unwrap_or_else(|| panic!("missing {mark}"));
            assert!(nodes.next().is_none(), "duplicate {mark}");
            assert_eq!(n.attribute(replay::TEXT), Some(long.as_str()), "{mark}");
            assert_eq!(n.attribute(replay::BRIEF), Some(short.as_str()), "{mark}");
            let style = n.attribute("style").unwrap();
            if suffix.is_empty() {
                assert!(n.has_tag_name("polygon") && style.contains("pointer-events:fill"));
            } else {
                assert!(n.has_tag_name("line") && style.contains("stroke-dasharray: 4 4"));
            }
            let r = audit["records"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["mark"] == mark)
                .unwrap();
            let visits = r["witness"].as_str().unwrap();
            let count = if mixed { 2 } else { 1 };
            assert_eq!(
                visits.matches("Point(Before(").count(),
                count,
                "{mark} {visits}"
            );
            if suffix.is_empty() {
                let name = if mixed { "PartMoved" } else { "Partial" };
                let f = &r["fact"];
                assert_eq!(f["span"]["samples"], count);
                assert_eq!(f["place"]["id"]["projection"], json!([{"field":index}]));
                assert_eq!(
                    f["access"][name]["missing"]["id"]["projection"],
                    json!([{"field":index},{"downcast":1},{"field":0}])
                );
                assert_eq!(f["readable_fields"], json!([]));
            }
        }
    }
}

#[test]
fn inner_none_reaches_the_same_outer_arm_as_the_move() {
    // &pair.0 succeeds in None and fails with E0382 in Some and after
    // the inner conditional. &pair.1 is still legal at all three cuts.
    check(
        include_str!("../../../rustviz-plugin/tests/p4_join_review.rs"),
        "p4_join_review",
        "pair.0",
        0,
        "38-39",
        "String in",
        true,
    );
}

#[test]
fn else_arm_does_not_inherit_one_inner_result() {
    check(
        r#"fn run(mut pair: (String, Option<String>), outer: bool) {
    if outer {
        pair.0.push('?');
    } else {
        if let Some(s) = pair.1 { drop(s); }
    }
    pair.0.push('!');
}"#,
        "mixed_else",
        "pair.1",
        1,
        "5-6",
        "String in",
        true,
    );
}

#[test]
fn named_box_field_tracks_both_exits() {
    check(
        r#"struct Job { task: Option<Box<i32>>, owner: String }
fn run(mut job: Job, outer: bool) {
    if outer {
        if let Some(t) = job.task { drop(t); }
    }
    job.owner.push('!');
}"#,
        "mixed_named",
        "job.task",
        0,
        "4-5",
        "Some part of",
        true,
    );
}

#[test]
fn tail_match_has_distinct_result_spans() {
    check(
        r#"fn run(mut pair: (Option<String>, String), outer: bool) {
    if outer {
        match pair.0 { Some(word) => drop(word), None => () }
    }
    pair.1.push('!');
}"#,
        "mixed_tail",
        "pair.0",
        0,
        "3-4",
        "String in",
        true,
    );
}

#[test]
fn returning_inner_arm_does_not_reach_the_join() {
    // Only Some reaches the outer arm's end. The outer false branch
    // reaches the join separately and is not part of this stroke.
    check(
        r#"fn run(mut pair: (Option<String>, String), outer: bool) {
    if outer {
        if let Some(s) = pair.0 { drop(s); } else { return; }
    }
    pair.1.push('!');
}"#,
        "inner_returns",
        "pair.0",
        0,
        "3-4",
        "String in",
        false,
    );
}
