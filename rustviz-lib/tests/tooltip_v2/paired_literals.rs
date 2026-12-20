//! The successful first comparison releases a loan on its switch
//! edge. The failed test passes it to the second call. That call's
//! return releases it before the second result is inspected.
use super::*;

fn check_dot(svg: &str, key: &str, clauses: &[&str]) {
    let doc = Document::parse(svg).unwrap();
    let mut dots = doc.descendants().filter(|n| {
        n.attribute("data-rv-id") == Some(key) && n.attribute("data-rv-kind") == Some("dot")
    });
    let dot = dots.next().unwrap_or_else(|| panic!("missing {key}"));
    assert!(dots.next().is_none(), "duplicate {key}");
    for attr in [replay::TEXT, replay::BRIEF] {
        let text = dot.attribute(attr).unwrap().replace("&quot;", "\"");
        let mut rest = text.as_str();
        for clause in clauses {
            rest = rest
                .split_once(clause)
                .unwrap_or_else(|| {
                    panic!("{key} {attr}: {clause:?} missing or out of order in {text}")
                })
                .1;
        }
        for vague in [
            "the comparison is true",
            "the comparison is false",
            "when eq returns",
        ] {
            assert!(!text.contains(vague), "{key} {attr}: {text}");
        }
    }
}

#[test]
fn comparisons_and_direct_parameter_use_have_distinct_limits() {
    let (svg, _) = render(
        tempfile::tempdir().unwrap().path(),
        "geometry_1907/rv3_1907_1127_16_line_starts_nowhere",
    );
    check_dot(
        &svg,
        "r@L15:dot:hold_end+static_reacquire",
        &[
            r#"The immutable reborrow through r ends if "hi" matches and continues to the comparison with "ab" otherwise."#,
            r#"When "hi" matches, "#,
            "direct",
        ],
    );
    check_dot(
        &svg,
        "r@L15:dot:hold_end+static_reacquire+branch",
        &[
            r#"When "hi" does not match, the immutable reborrow through r ends when the comparison with "ab" returns."#,
            "direct",
        ],
    );
}

#[test]
fn recorded_input_of_downgrade_keeps_its_own_mutable_loan() {
    let (svg, _) = render(
        tempfile::tempdir().unwrap().path(),
        "known_bugs/1578_match_scrutinee_ref_repointed",
    );
    check_dot(
        &svg,
        "s@b6_p3@L43:dot:mutable_reacquire",
        &[
            r#"The mutable borrow of s ends if "hi" matches and continues to the comparison with "ab" otherwise."#,
        ],
    );
    check_dot(
        &svg,
        "s@b6_p3@L43:dot:mutable_reacquire+branch",
        &[
            r#"When "hi" does not match, the mutable borrow of s ends when the comparison with "ab" returns."#,
        ],
    );
}

#[test]
fn one_mark_distinguishes_both_cuts_without_releasing_the_source() {
    let (svg, _) = render_source(
        tempfile::tempdir().unwrap().path(),
        "use_later",
        r#"fn longest<'a>(a: &'a String, b: &'a String) -> &'a String {
    if a.len() > b.len() { a } else { b }
}
fn use_later(s: String, t: String) {
    let r = longest(&s, &t);
    match r.as_str() {
        "a" | "b" => {}
        _ => {}
    }
    println!("{}", r);
}"#,
        false,
    );
    check_dot(
        &svg,
        "r@L7:dot:static_reacquire+conditional_release",
        &[
            r#"The immutable reborrow through r ends if "a" matches. Otherwise it ends when the comparison with "b" returns."#,
        ],
    );
}

#[test]
fn holder_boundary_depends_on_both_misses() {
    let (svg, _) = render_source(
        tempfile::tempdir().unwrap().path(),
        "holder",
        r#"fn use_again(mut s: String) {
    let r = &s;
    match r.as_str() {
        "one" | "two" => { let n = r.len(); }
        _ => s.push_str("changed"),
    }
}"#,
        false,
    );
    check_dot(
        &svg,
        "r@L4:dot:static_reacquire+static_lend+conditional_release",
        &[
            r#"The immutable reborrow through r ends if "one" matches and continues to the comparison with "two" otherwise."#,
            r#"When "one" does not match, the immutable reborrow through r ends when the comparison with "two" returns."#,
            "len",
            r#"When neither "one" nor "two" matches, "#,
            "direct uses of the current reference in r",
        ],
    );
}

#[test]
fn outer_condition_remains_on_both_literal_outcomes() {
    let (svg, _) = render_source(
        tempfile::tempdir().unwrap().path(),
        "outer",
        r#"fn write(mut b: Box<String>, condition: bool) {
    if condition {
        match b.as_str() {
            "foo" | "bar" => b.push_str("abc"),
            _ => println!("{}", b),
        }
    }
}"#,
        false,
    );
    check_dot(
        &svg,
        "b@L4:dot:mutable_lend+conditional_release",
        &[
            r#"When condition is true, the immutable borrow of *b ends if "foo" matches and continues to the comparison with "bar" otherwise."#,
            "push_str",
        ],
    );
    check_dot(
        &svg,
        "b@L4:dot:static_reacquire+branch",
        &[
            r#"When condition is true and "foo" does not match, the immutable borrow of *b ends when the comparison with "bar" returns."#,
        ],
    );
}
