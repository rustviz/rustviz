//! A match can take the arm when the final operand was never read.
use super::{brief_conditions::edit, render_source, replay, review_paths::at, Document};

fn code(condition: &str) -> String {
    format!(
        r#"fn test(left: bool, right: bool, other: bool, value: Option<String>) {{
    match value {{
        Some(ref x) if {condition} => {{
            std::hint::black_box(x);
        }}
        rest => drop(rest),
    }}
}}
"#
    )
}

fn check(source: &str, heading: &str, kind: &str, arm: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), "condition", source, false);
    let doc = Document::parse(&svg).unwrap();
    let rows = audit["records"].as_array().unwrap();
    let id = "value@L3:dot:conditional_release";
    let mark = at(&doc, id);
    let phrase=format!("{heading}the {kind} borrow of the String in value ends here. It continues into the {arm} if the guard succeeds.");
    for attr in [replay::TEXT, replay::BRIEF] {
        assert_eq!(mark.attribute(attr), Some(phrase.as_str()), "{source}");
    }
    let (i, r) = rows
        .iter()
        .enumerate()
        .find(|(_, r)| r["mark"] == id && r["fact"]["kind"] == "End")
        .unwrap();
    let g = &r["contrast"]["guard"];
    assert!(g["tests"].as_array().unwrap().len() >= 2);
    assert_eq!(g["line"], 3);
    let linked = rows
        .iter()
        .find(|v| v["fact"]["label"]["GuardContinuation"]["release"] == r["id"])
        .unwrap();
    for style in ["explain", "brief"] {
        assert_eq!(
            format!(
                "{} {}",
                r[style].as_str().unwrap(),
                linked[style].as_str().unwrap()
            ),
            phrase
        );
    }
    for field in ["tests", "view", "line", "successes", "entry", "retire"] {
        let mut bad = rows.clone();
        bad[i]["contrast"]["guard"][field] = serde_json::Value::Null;
        assert_eq!(
            replay::audit(&doc, &svg, &bad, &bad),
            Err("different guard binding ends"),
            "{field}"
        );
    }
}

#[test]
fn right_failure_requires_an_evaluated_right_operand() {
    let src = code("left || right");
    // bb3's true edge enters the body without visiting bb5. The
    // borrow must still protect the payload when right is false.
    edit(
        &src,
        "std::hint::black_box(x);",
        "if !right { drop(value); } std::hint::black_box(x);",
        Some("E0505"),
    );
    edit(
        &src,
        "std::hint::black_box(x);",
        "if !right { let _ = &value; } std::hint::black_box(x);",
        None,
    );
    check(
        &src,
        "When left is false and right is false, ",
        "immutable",
        "first arm",
    );
    check(
        &code("right || left"),
        "When right is false and left is false, ",
        "immutable",
        "first arm",
    );
}

#[test]
fn disjunction_uses_the_actual_switch_polarities() {
    for (cond, lead) in [
        ("!left || right", "When left is true and right is false, "),
        ("left || !right", "When left is false and right is true, "),
    ] {
        check(&code(cond), lead, "immutable", "first arm");
    }
}

#[test]
fn a_single_release_can_cover_a_compound_guard_failure() {
    for cond in [
        "left || right || other",
        "left && right || other",
        "left == other || right",
        "left || right == other",
        "left || left",
    ] {
        check(
            &code(cond),
            "If the guard fails on L3, ",
            "immutable",
            "first arm",
        );
    }
}

#[test]
fn the_guard_and_kind_belong_to_the_borrowed_pattern() {
    let src = code("left || right");
    let second = src.replace("Some(ref x)", "None => return, Some(ref x)");
    check(
        &second,
        "When left is false and right is false, ",
        "immutable",
        "arm",
    );
    let exclusive = src
        .replace("value: Option", "mut value: Option")
        .replace("ref x", "ref mut x")
        .replace("std::hint::black_box(x);", r#"x.push_str("x");"#);
    edit(
        &exclusive,
        r#"x.push_str("x");"#,
        r#"let f = &value; x.push_str("x"); drop(f);"#,
        Some("E0502"),
    );
    check(
        &exclusive,
        "When left is false and right is false, ",
        "mutable",
        "first arm",
    );
}

fn retirement(source: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), "retirement", source, false);
    let doc = Document::parse(&svg).unwrap();
    let rows = audit["records"].as_array().unwrap();
    let exits: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r["fact"]["kind"] == "StorageEnd" && r["fact"]["place"]["name"] == "x")
        .collect();
    assert_eq!(exits.len(), 2);
    let mark = at(&doc, exits[0].1["mark"].as_str().unwrap());
    for (style, verb) in [
        (replay::TEXT, "goes out of scope"),
        (replay::BRIEF, "leaves scope"),
    ] {
        let words = mark.attribute(style).unwrap();
        for phrase in [
            format!("If the guard fails on L3, x {verb} then."),
            format!("If the guard succeeds, x {verb} here."),
        ] {
            assert_eq!(words.matches(&phrase).count(), 1, "{source} {words}");
        }
    }
    for (i, p) in exits {
        for field in ["mutable", "tests", "view", "failure", "success", "rhs_if"] {
            let mut bad = rows.clone();
            bad[i]["guard_exits"][field] = serde_json::Value::Null;
            assert_eq!(
                replay::audit(&doc, &svg, &bad, &bad),
                Err("different guard binding ends"),
                "{field} {p}"
            );
        }
    }
}

#[test]
fn a_guard_view_is_bound_to_its_own_arm_even_with_another_guard() {
    let src = code("left || right").replace("rest =>", "Some(_) if other => return, rest =>");
    edit(
        &src,
        "if other => return",
        "if other => drop(x)",
        Some("E0425"),
    );
    retirement(&src);
}

#[test]
fn the_matched_binding_retires_on_the_result_of_the_whole_guard() {
    for expr in [
        "left == other || right",
        "left || right || other",
        "!left || right",
        "left || !right",
    ] {
        retirement(&code(expr));
    }
}

#[test]
fn an_exclusive_binding_has_its_own_guard_retirements() {
    let src = code("left || right")
        .replace("value: Option", "mut value: Option")
        .replace("ref x", "ref mut x")
        .replace("std::hint::black_box(x);", r#"x.push_str("x");"#);
    edit(&src, "drop(rest)", "{ drop(x); drop(rest) }", Some("E0425"));
    retirement(&src);
}

#[test]
fn a_guard_can_fail_before_another_guard_is_tested() {
    let src = code("left || right").replace("rest =>", "Some(_) if other => return, rest =>");
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "middle", &src, false);
    let doc = Document::parse(&svg).unwrap();
    let mark = at(&doc, "value@L3:dot:static_lend+static_reacquire");
    for attr in [replay::TEXT, replay::BRIEF] {
        assert!(mark.attribute(attr).unwrap().starts_with("When left is false and right is false, the immutable borrow of the String in value created for x ends"));
    }
}

#[test]
fn separate_guard_failures_name_the_tests_that_reached_them() {
    let src = code("left || right && other");
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), "edges", &src, false);
    let doc = Document::parse(&svg).unwrap();
    let rows = audit["records"].as_array().unwrap();
    for what in ["End", "DirectLimit"] {
        let statements: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r["fact"]["kind"] == what
                    && r["witness"].as_str().unwrap().starts_with("Edge(")
                    && r["mark"].as_str().unwrap().contains("@L3:dot:")
                    && (what == "DirectLimit" || r["fact"]["loan"]["receiver"]["name"] == "x")
            })
            .collect();
        assert_eq!(statements.len(), 2);
        for start in [
            "When left is false and right is false, ",
            "When left is false, right is true and other is false, ",
        ] {
            let (i, p) = statements
                .iter()
                .find(|(_, r)| r["explain"].as_str().unwrap().starts_with(start))
                .unwrap();
            assert!(p["brief"].as_str().unwrap().starts_with(start));
            let mut bad = rows.clone();
            bad[*i]["guard_exits"]["paths"][0][0] = "pass".into();
            assert_eq!(
                replay::audit(&doc, &svg, &bad, &bad),
                Err("different guard binding ends")
            );
        }
    }
}
