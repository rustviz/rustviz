//! The path selecting an epilogue and the path selecting its return
//! value are independent decisions. Both arms can share a scope dot.
use super::*;

fn guarded(fixture: &str, row: usize, locals: [&str; 2], storage: bool) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, records) = render(dir.path(), fixture);
    let doc = Document::parse(&svg).unwrap();
    for local in locals {
        let mark = format!("{local}@L{row}:dot:owner_go_out_of_scope");
        let node = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(&mark))
            .unwrap();
        let explain = node.attribute(replay::TEXT).unwrap();
        let brief = node.attribute(replay::BRIEF).unwrap();
        let first = format!("When c is false, {local} goes out of scope.");
        assert!(
            explain.contains(&format!("{first} Its resource is dropped.")),
            "{explain}"
        );
        assert!(
            brief.contains(&format!("{first} Resource dropped.")),
            "{brief}"
        );
        assert!(explain.contains(&format!(
            "When c is true, Rust checks a drop flag and drops {local} only if it still holds a value."
        )), "{fixture} {mark} {explain}");
        assert!(
            brief.contains(&format!("When c is true, {local} dropped if initialized.")),
            "{fixture} {mark} {brief}"
        );
        let rows: Vec<_> = records.iter().filter(|r| r["mark"] == mark).collect();
        let drop = rows.iter().find(|r| r["fact"]["flag"] == true).unwrap();
        let direct = rows.iter().find(|r| r["fact"]["flag"] == false).unwrap();
        assert_eq!(drop["cue"]["Boolean"]["value"], true);
        assert_eq!(direct["cue"]["Boolean"]["value"], false);
        assert_eq!(
            drop["cue"]["Boolean"]["tested"],
            direct["cue"]["Boolean"]["tested"]
        );
        assert_ne!(drop["arm"], direct["arm"]);
        if storage {
            assert!(
                explain.contains(&format!("When c is true, {local} goes out of scope.")),
                "{explain}"
            );
            assert!(
                brief.contains(&format!("When c is true, {local} leaves scope.")),
                "{brief}"
            );
            assert!(rows.iter().any(|r| r["fact"]["kind"] == "StorageEnd"
                && r["arm"] == drop["arm"]
                && r["cue"] == drop["cue"]
                && r["fact"]["place"] == drop["fact"]["place"]));
        }
    }
}

#[test]
fn break_from_a_value_choice_preserves_the_outer_test() {
    // g: bb2 -> bb7 drops b then a and repeats. bb2 -> bb3 tests
    // d, moves exactly one into _3 and joins at bb6. Drops _6,
    // _5 and StorageDead for each are on this second exit too.
    guarded("vfix14a2_nc5_break_if_value", 11, ["a", "b"], true);
}

#[test]
fn break_with_two_strings_preserves_the_guard() {
    guarded("rv3_issues/1794_break_value_if_drops", 6, ["a", "b"], true);
}

#[test]
fn return_from_a_value_choice_preserves_the_outer_test() {
    // pick: bb0 -> bb1 selects the bb2/bb3 diamond. The two drops
    // at bb4 and bb8 have separate flags. bb0 -> bb5 consumes neither.
    guarded("return_if_in_branch", 9, ["p", "q"], false);
}

#[test]
fn fallthrough_and_conditional_early_return_have_different_drops() {
    guarded("return_if_value", 17, ["p", "q"], false);
    // The separate storage ends on the return line already have
    // narrower evidence than the outer switch alone.
    check(
        "return_if_value",
        &[
            (
                "p@L14:dot:",
                "On the return at L14, p goes out of scope.",
                "On the return at L14, p leaves scope.",
            ),
            (
                "q@L14:dot:",
                "On the return at L14, q goes out of scope.",
                "On the return at L14, q leaves scope.",
            ),
        ],
        &[],
    );
}

#[test]
fn next_over_an_option_has_at_most_one_item() {
    // bb1: _6 = <&mut Option<Vec<String>> as IntoIterator>::into_iter(_7).
    // _8 = move _6. next(&mut _8) takes the Some path to bb8. The
    // loan of _3 ends on the normal push edge bb11 -> bb12.
    let full = "When stop is true, the mutable borrow of o ends when push returns.";
    let short = "When stop is true, the mutable borrow of o ends on return from push.";
    check(
        "edition2024/progen_1906_review_iterator_break",
        &[
            ("o@L5:dot:mutable_reacquire", full, short),
            ("e>o@L5:arrow:mutable_die", full, short),
            (
                "e@L8:dot:",
                "When stop is false, this is the last direct use of the reference in e.",
                "When stop is false, last direct use of e.",
            ),
            (
                "o@L9:dot:",
                "When the loop runs out of items, the mutable borrow of o ends here.",
                "When the loop runs out of items, the mutable borrow of o ends.",
            ),
        ],
        &["On each pass where stop"],
    );
}

#[test]
fn the_result_of_next_alone_does_not_limit_a_loop_to_one_item() {
    let source = include_str!(
        "../../../rustviz-plugin/tests/edition2024/progen_1906_review_iterator_break.rs"
    )
    .replace("Option<Vec<String>>", "Vec<Vec<String>>")
    .replace("o.take();", "o.clear();");
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "vec_passes", &source, false);
    let doc = Document::parse(&svg).unwrap();
    assert!(doc.descendants().any(|n| n
        .attribute("data-rv-id")
        .is_some_and(|id| id.starts_with("e@L8:dot:"))
        && [replay::TEXT, replay::BRIEF].into_iter().all(|style| n
            .attribute(style)
            .is_some_and(|text| text.contains("On each pass where stop is false, ")))));
}

#[test]
fn active_variant_explains_its_own_drop_free_fields() {
    // _4 takes home = IpAddr::V4(...). V4 consists of u8s. IpAddr
    // as a type needs drop because V6 contains a String.
    check(
        "c6_01_enum_data",
        &[
            (
                "_a@L11:dot:",
                "_a goes out of scope. No field of V4 needs dropping.",
                "_a goes out of scope. No field of V4 needs dropping.",
            ),
            (
                "_b@L11:dot:",
                "_b goes out of scope. Its resource is dropped.",
                "_b goes out of scope. Resource dropped.",
            ),
        ],
        &[
            "Its value is dropped.", "Value dropped.",
            "_a goes out of scope. Its resource is dropped.",
            "_a goes out of scope. Resource dropped.",
        ],
    );
}

#[test]
fn a_generic_operand_need_not_own_a_resource() {
    // The same MIR Drop of b runs on an early exit for both
    // instantiations. Its fields only need drop in the second.
    assert!(!std::mem::needs_drop::<Option<u8>>());
    assert!(std::mem::needs_drop::<Option<String>>());
    let src = r#"fn pair<T>(a: Option<T>, b: Option<T>) -> Option<(T,T)> {
    let left = a?;
    let right = b?;
    Some((left, right))
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "generic_pair", src, false);
    let doc = Document::parse(&svg).unwrap();
    let dot = doc
        .descendants()
        .find(|n| {
            n.attribute("data-rv-id")
                .is_some_and(|id| id.starts_with("b@L2:dot:exit_path_drop"))
        })
        .unwrap();
    let full = dot.attribute(replay::TEXT).unwrap();
    let short = dot.attribute(replay::BRIEF).unwrap();
    assert!(
        full.contains(
            "When ? takes the early exit, b’s value is dropped when the function returns."
        ),
        "{full}"
    );
    assert!(
        short.contains("When ? takes the early exit, b dropped on return."),
        "{short}"
    );
    assert!(!full.contains("resource") && !short.contains("resource"));
}

#[test]
fn a_guard_start_must_not_sit_on_the_none_arm() {
    let dir = tempfile::tempdir().unwrap();
    let src = r#"struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}
fn check(boom: bool) -> bool {
    if boom { panic!() }
    true
}
fn run(opt: Option<Guard>, boom: bool) -> u8 {
    match opt {
        Some(g) if check(boom) => g.0,
        None => { let _ = &opt; 0 }, _ => 0,
    }
}
fn main() { let _ = run(Some(Guard(1)), false); }
"#;
    let (svg, records) = render_source(dir.path(), "guard_attempt_axis", src, false);
    let doc = Document::parse(&svg).unwrap();
    let dots: Vec<_> = doc
        .descendants()
        .filter(|n| {
            n.attribute("data-rv-kind") == Some("dot")
                && n.attribute("data-rv-var") == Some("opt")
                && n.attribute("data-rv-line") == Some("11")
        })
        .collect();
    let success = dots
        .iter()
        .find(|n| n.attribute(replay::TEXT).is_some_and(|s| s.contains("If the guard succeeds")))
        .unwrap();
    let full = success.attribute(replay::TEXT).unwrap();
    let brief = success.attribute(replay::BRIEF).unwrap();
    // The loan starts on entering Some. Releasing it and moving the
    // payload also require success, even on this shared dot.
    assert_eq!(full, concat!(
        "In the Some arm, the guard’s immutable borrow of the Some part of opt for g prevents reassignment. ",
        "If the guard succeeds, the immutable borrow of the Some part of opt ends here. ",
        "If the guard succeeds, moving the Some part of opt out means you can’t use opt as a whole."
    ));
    assert_eq!(brief, concat!(
        "In the Some arm, the guard borrows the Some part of opt immutably for g, preventing reassignment. ",
        "If the guard succeeds, the immutable borrow of the Some part of opt ends. ",
        "If the guard succeeds, the Some part of opt moved out. You can’t use opt as a whole."
    ));
    assert_eq!(dots.len(), 2, "{svg}");
    let id = success.attribute("data-rv-id").unwrap();
    let placed: Vec<_> = records["records"].as_array().unwrap().iter().filter(|r| r["mark"] == id).collect();
    assert_eq!(placed.len(), 3);
    assert_eq!(placed[0]["fact"]["kind"], "Borrow");
    assert_eq!(placed[1]["fact"]["kind"], "End");
    let loan = &placed[0]["fact"]["loan"];
    assert!(loan["index"].is_number());
    assert_eq!(loan["index"], placed[1]["fact"]["loan"]["index"]);
    assert_eq!(placed[2]["fact"]["part"]["id"], loan["source"]["id"]);
}
