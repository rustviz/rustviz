//! The contrast is about two immediate successors of one test. A
//! short-circuiting condition can join them again on the same else.
use super::*;

fn split(svg: &str, id: &str, test: usize, how: &str, name: &str) {
    let doc = Document::parse(svg).unwrap();
    let expected=format!("At the test on L{test}, the {how} borrow of {name} ends for None. For Some it lasts past that test.");
    let node = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id").is_some_and(|s| s.starts_with(id)))
        .unwrap_or_else(|| panic!("missing {id}"));
    for style in [replay::TEXT, replay::BRIEF] {
        let actual = node.attribute(style).unwrap();
        assert!(actual.contains(&expected), "{id} {style} {actual}");
        assert!(
            !actual.contains("continues for Some"),
            "{id} {style} {actual}"
        );
    }
}

#[test]
fn some_can_reach_the_same_skip_leg_as_none() {
    // On Some, y reaches len, then the comparison can be false.
    // On that path, map can move b after the if, as on None.
    let src = r#"pub fn f(a: Option<String>, b: Option<String>) -> usize {
    if let Some(x) = a && let Some(y) = &b && x.len() > y.len() {
        return x.len();
    }
    b.map(|s| s.len()).unwrap_or(0)
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "chain_two_patterns", src, false);
    split(&svg, "b@L4:dot:static_reacquire", 2, "immutable", "b");
}

#[test]
fn reference_moved_into_a_later_operand_is_dead_by_else() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "edition2024/chain_block_moves_ref_1262");
    split(
        &svg,
        "v@b5_p1@L21:dot:mutable_reacquire",
        19,
        "mutable",
        "v",
    );
}

#[test]
fn reference_test_before_a_later_check() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(
        dir.path(),
        "geometry_1907/rv3_1907_1127_05_line_through_fork",
    );
    split(&svg, "o@L6:dot:static_reacquire", 5, "immutable", "o");
}

#[test]
fn reference_test_before_two_later_checks() {
    let dir = tempfile::tempdir().unwrap();
    let src = r#"fn run(o: Option<String>, flag: bool) -> Option<usize> {
    if let Some(x) = &o && x.len() > 1 && flag {
        let Some(x2) = o else { return None; };
    } else {
        println!("no");
    }
    Some(0)
}
"#;
    let (svg, _) = render_source(dir.path(), "two_later_checks", src, false);
    split(&svg, "o@L4:dot:static_reacquire", 2, "immutable", "o");
}

#[test]
fn an_unnamed_borrow_that_ends_beside_another_is_not_told() {
    // r borrows o until the else branch. The borrow that ends for None
    // is the one the pattern takes, and has no name.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "geometry_1907/rv3_1907_2711_07_arrow_along_leg");
    let doc = Document::parse(&svg).unwrap();
    for n in doc.descendants().filter(|n| n.attribute("data-rv-id")
        .is_some_and(|s| s.starts_with("o@L6:dot"))) {
        let text = n.attribute(replay::TEXT).unwrap_or_default();
        assert!(!text.contains("borrow of o ends"), "{text}");
    }
}

#[test]
fn final_pattern_after_a_comparison_can_be_skipped_entirely() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "edition2024/progen_1906_2711_remaining_03");
    split(&svg, "v@L3:dot:static_reacquire", 2, "immutable", "v");
}
