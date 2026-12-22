//! The inactive part of a selected arm may have the column's
//! colour. The words should explain its position or the bypass.
use super::{replay, review_paths::inspect};

fn paths(name: &str, source: &str, legs: &[(&str, &str)]) {
    inspect(name, source, |doc| {
        for &(lane, expected) in legs {
            let mut seen = 0;
            for node in doc.descendants().filter(|n| {
                n.attribute("data-rv-leg") == Some(lane)
                    && n.attribute("data-rv-state")
                        .is_some_and(|s| s.ends_with("_gray"))
                    && n.has_attribute(replay::TEXT)
            }) {
                for key in [replay::TEXT, replay::BRIEF] {
                    assert_eq!(
                        node.attribute(key),
                        Some(expected),
                        "{lane} {:?}",
                        node.attribute("data-rv-id")
                    );
                }
                seen += 1;
            }
            assert!(seen >= 2, "{lane} {seen}");
        }
    });
}
#[test]
fn in_a_match_the_label_names_the_selected_arm() {
    paths(
        "outside_arms",
        include_str!("../../../rustviz-plugin/tests/book/c6_04_match_moves_string.rs"),
        &[
            ("14.0", "This line skips code outside the Some(s) arm."),
            ("14.1", "This line skips code outside the None arm."),
        ],
    );
}
#[test]
fn the_two_lanes_skip_opposite_branches() {
    paths(
        "outside_if",
        include_str!("../../../rustviz-plugin/tests/book/c6_07_if_let_else_string.rs"),
        &[
            ("18.0", "This path skips the else branch."),
            ("18.1", "This path skips the if body."),
        ],
    );
}
#[test]
fn a_false_while_test_bypasses_the_body() {
    paths(
        "outside_loop",
        include_str!("../../../rustviz-plugin/tests/book/m_14_while_counter.rs"),
        &[("6.1", "This path skips the loop body.")],
    );
}
#[test]
fn an_entire_continue_arm_can_have_no_drawn_action() {
    let source = r#"
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => continue,
            Some(s) if s.len() > 4 => s,
            Some(_) => continue,
            None => continue,
        };
        out.push(s);
    }
    out
}
"#;
    // The None arm can read item all the way to the jump. Its
    // discriminant edge leads back to next without reaching push.
    super::brief_conditions::edit(
        source,
        "None => continue,",
        "None => { let _: &Option<String> = &item; continue },",
        None,
    );
    inspect("crossing_continue", source, |doc| {
        let mut counts = [0, 0, 0];
        for n in doc.descendants().filter(|n| {
            n.attribute("data-rv-leg") == Some("25.3") && n.has_attribute(replay::TEXT)
        }) {
            assert_eq!(n.attribute("data-rv-var"), Some("item"));
            let (i, state, text) = match (n.attribute("data-rv-line"), n.attribute("data-rv-line-end")) {
                // None skips all three Some rows. Only the approach to
                // continue runs here. The read above is still valid on it.
                (Some("5"), Some("8")) => (0, "full_privilege_gray", "This line skips code outside the None arm."),
                (Some("8"), Some("9")) => (1, "full_privilege", "This line tracks item in the None arm."),
                // item is still there at the jump, and goes round to the brace
                // where its scope ends. (rustc takes the same read before it.)
                (Some("9"), Some("12")) => (2, "full_privilege", "This line tracks item in the None arm."),
                rows => panic!("unexpected segment {rows:?}"),
            };
            assert_eq!(n.attribute("data-rv-state"), Some(state));
            for key in [replay::TEXT, replay::BRIEF] {
                assert_eq!(n.attribute(key), Some(text));
            }
            counts[i] += 1;
        }
        // The first piece includes a shoulder. The middle has only two rails and
        // their group. The way round has three such pieces.
        assert_eq!(counts, [6, 3, 9]);
    });
}
