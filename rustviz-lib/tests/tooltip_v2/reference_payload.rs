//! The moved thing is the reference. The caller still owns the String.
use super::*;

#[test]
fn as_mut_supplies_a_reference_without_moving_the_string() {
    let src = r#"pub fn f() {
    let mut opt = Some(String::from("a"));
    match &mut opt {
        Some(x) => x.push('!'),
        None => {}
    }
    if let Some(y) = opt.as_mut() {
        *y = String::from("z");
    }
    println!("{:?}", opt);
}
"#;
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "as_mut_reference", src, false);
    let doc = Document::parse(&svg).unwrap();
    let arrow = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some("as_mut>y@L7:arrow:move"))
        .unwrap();
    assert_eq!(
        arrow.attribute(replay::TEXT).unwrap(),
        "On this path, y receives the mutable reference moved from the payload of as_mut’s result."
    );
    assert_eq!(
        arrow.attribute(replay::BRIEF).unwrap(),
        "On this path, move from the payload in as_mut’s result to y."
    );
    assert!(!svg.contains("y receives ownership of the payload"));
}

#[test]
fn split_at_mut_moves_two_references_and_preserves_field_order() {
    check("shapes/v13_s20_split_at_mut", &[
        ("split_at_mut>left@L5:arrow:move",
            "left gets the mutable reference moved from the first field of split_at_mut’s result.",
            "Move from the first field of split_at_mut’s result to left."),
        ("split_at_mut>right@L5:arrow:move",
            "right gets the mutable reference moved from the second field of split_at_mut’s result.",
            "Move from the second field of split_at_mut’s result to right."),
    ], &["gets ownership of the first field", "gets ownership of the second field"]);
}

#[test]
fn string_owner_is_distinct_from_a_ref_pattern_in_another_body() {
    check(
        "let_else_temp_fork_1481",
        &[
            (
                "(temporary)@b10_p1>b@b10_p0@L18:arrow:move",
                "b receives ownership of the first field of the payload from opt_pair’s result.",
                "move from the first field of the payload in opt_pair’s result to b.",
            ),
            (
                "(temporary)@b11_p2>b@b11_p1@L26:arrow:move",
                "b receives ownership of the first field of the payload from first’s result.",
                "move from the first field of the payload in first’s result to b.",
            ),
        ],
        &[],
    );
}
