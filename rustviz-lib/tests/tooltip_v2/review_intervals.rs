//! Accepted and rejected borrows inside and outside the corresponding
//! expressions are replayed by review83-probes.py. Pin the displayed gap
//! in both hover styles, including the surviving lead-in to a call.
use super::{
    replay,
    review_paths::{at, inspect},
};

fn capture(source: &str, name: &str, mark: &str, who: &str) {
    inspect(name, source, |doc| {
        let gap = at(doc, mark);
        for attr in [replay::TEXT, replay::BRIEF] {
            let words = gap.attribute(attr).unwrap();
            assert!(
                words.to_lowercase().contains("closure")
                    && words.contains(who)
                    && words.contains("outside the closure"),
                "{words}"
            );
        }
    });
}

#[test]
fn mutable_capture_through_a_reference() {
    // capin's &mut *s is accepted, capout's push_str fails E0501.
    capture(
        CAPREF,
        "capref",
        "s@L3-4:line:revoked_privilege",
        "reborrows *s mutably on L2",
    );
}

#[test]
fn shadow_after_the_closure_body() {
    // Before the inner shadow, &mut a in the closure is accepted.
    capture(
        SHADOWCAP,
        "shadowcap",
        "a@L3-8:line:revoked_privilege",
        "borrows a from L1 mutably on L2",
    );
}

#[test]
fn mutable_capture_through_two_references() {
    // In the outer MIR, _4 = &mut (**_2) is moved into the closure.
    // The body itself calls String::push through that captured reference.
    capture(
        MUTINNER,
        "mutinner",
        "x@L4-6:line:revoked_privilege",
        "borrows **x mutably on L3",
    );
}

const MIXED: &str = r#"struct Pair {
    a: String,
    b: String,
}

fn append_b_to_a(bb: &mut Box<Box<Pair>>) {
    match ***bb {
        Pair { ref mut a, ref b } => {
            a.push_str(b);
        }
    }
}
"#;

const DISJOINT: &str = r#"struct Pair {
    a: String,
    b: String,
}

fn merge(bb: &mut Box<Box<Pair>>) {
    let ra = &mut bb.a;
    let rb = &mut bb.b;
    ra.push_str(rb);
    rb.clear();
}
"#;

#[test]
fn the_loan_of_one_field_still_allows_reading_the_other() {
    // Before push_str, reading bb.a and &***bb fails E0502. Reading
    // bb.b succeeds and bb.b.clear() fails E0502.
    inspect("mixed", MIXED, |doc| {
        let row = at(doc, "bb@L8-9:line:revoked_privilege");
        dotted_field(row);
        assert_eq!(row.attribute(replay::TEXT), Some(
            "bb holds a mutable reference here. Through bb, you can’t use mutably borrowed bb.a, assign to immutably borrowed bb.b or borrow the whole target."));
        assert_eq!(row.attribute(replay::BRIEF), Some(
            "bb holds a mutable reference. Through bb, no use of mutably borrowed bb.a, assignment to immutably borrowed bb.b or borrow of the whole target."));
        let before = at(doc, "bb@L7-8:line:full_privilege");
        assert_eq!(
            before.attribute(replay::TEXT),
            Some("bb holds a mutable reference here.")
        );
        assert_eq!(
            before.attribute(replay::BRIEF),
            Some("bb holds a mutable reference.")
        );
    });
}

#[test]
fn the_first_reborrow_ends_while_the_second_stays_live() {
    // ra is used for the last time at push_str. Reading bb.a becomes
    // possible immediately, though bb.b is still borrowed by rb.
    inspect("disjoint", DISJOINT, |doc| {
        for (gap, field) in [("7-8", "bb.a"), ("9-10", "bb.b")] {
            let row = at(doc, &format!("bb@L{gap}:line:revoked_privilege"));
            dotted_field(row);
            assert_eq!(row.attribute(replay::TEXT).unwrap(), format!(
                "bb holds a mutable reference here. While {field} is mutably borrowed, you can’t use {field} through bb or borrow the whole target."));
            assert_eq!(row.attribute(replay::BRIEF).unwrap(), format!(
                "bb holds a mutable reference. Mutable borrow of {field}. No use of {field} through bb or borrow of the whole target."));
        }
        let both = at(doc, "bb@L8-9:line:revoked_privilege");
        assert_eq!(both.attribute(replay::TEXT), Some(
            "bb holds a mutable reference here. While bb.a and bb.b are mutably borrowed, you can’t use either through bb or borrow the whole target."));
        assert_eq!(both.attribute(replay::BRIEF), Some(
            "bb holds a mutable reference. Mutable borrows of bb.a and bb.b. No use of either through bb or borrow of the whole target."));
        dotted_field(both);
    });
}

#[test]
fn a_field_claim_cannot_swap_the_two_loan_sources() {
    use super::{render_source, Document};
    let dir = tempfile::tempdir().unwrap();
    let (panel, audit) = render_source(dir.path(), "mixed", MIXED, true);
    let doc = Document::parse(&panel).unwrap();
    let records = audit["records"].as_array().unwrap();
    let i = records
        .iter()
        .position(|r| r["mark"] == "bb@L8-9:line:revoked_privilege")
        .unwrap();
    let info = &records[i]["field_borrows"];
    let loans = info["loans"].as_array().unwrap();
    assert_eq!(loans.len(), 2);
    assert_ne!(loans[0]["index"], loans[1]["index"]);
    assert!(!info["cuts"].as_array().unwrap().is_empty());
    assert_eq!(replay::audit(&doc, &panel, records, records), Ok(()));
    let row = at(&doc, "bb@L8-9:line:revoked_privilege");
    dotted_field(row);
    for (from, to) in [
        ("class=\"lent\"", "class=\"solid\""),
        ("pointer-events:stroke", "pointer-events:none"),
        (";p=own.01110", ";p=own.00110"),
    ] {
        let mut changed = panel.clone();
        let part = &panel[row.range()];
        assert!(part.contains(from), "{from}");
        changed.replace_range(row.range(), &part.replacen(from, to, 1));
        let modified = Document::parse(&changed).unwrap();
        assert_eq!(
            replay::audit(&modified, &changed, records, records),
            Err("field borrow does not support its restriction"),
            "{from}"
        );
    }
    for key in ["index", "region", "issue", "source", "kind"] {
        let mut bad = records.to_vec();
        bad[i]["field_borrows"]["loans"][0][key] = loans[1][key].clone();
        assert_eq!(
            replay::audit(&doc, &panel, &bad, &bad),
            Err("field borrow does not support its restriction"),
            "{key}"
        );
    }
}

#[test]
fn a_returned_owner_keeps_its_hit_target_and_solid_style() {
    use super::{render_source, Document};
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), "twophase", TWOPHASE, true);
    let doc = Document::parse(&svg).unwrap();
    let records = audit["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
    for range in ["8-9", "9-10"] {
        let id = format!("v@L{range}:line:full_privilege");
        let point = at(&doc, &id);
        let i = records.iter().position(|r| r["mark"] == id).unwrap();
        assert!(records[i]["owner_after_call"].is_string());
        let mut bad = records.to_vec();
        bad[i]["owner_after_call"] = records[i]["completed_method"]["call"].clone();
        assert_eq!(
            replay::audit(&doc, &svg, &bad, &bad),
            Err("wrong ownership after return")
        );
        for (from, to) in [
            (r#"class="solid""#, r#"class="hollow""#),
            ("pointer-events:fill", "pointer-events:none"),
            (r#"data-rv-var="v""#, r#"data-rv-var="another""#),
            (r#"data-rv-line-end=""#, r#"data-rv-line-end="1"#),
            (";h=1;", ";h=2;"),
            (";b=3;", ";b=4;"),
            (";p=own.000n0", ";p=own.000n1"),
        ] {
            let mut changed = svg.clone();
            let piece = svg[point.range()].replacen(from, to, 1);
            changed.replace_range(point.range(), &piece);
            assert_ne!(changed, svg);
            let poisoned = Document::parse(&changed).unwrap();
            assert_eq!(
                replay::audit(&poisoned, &changed, records, records),
                Err("wrong ownership after return"),
                "{from}"
            );
        }
    }
}

fn after(method: &str, line: usize, range: &str) {
    inspect("twophase", TWOPHASE, |doc| {
        // Before the call returns, both rails encode a pending loan.
        // On its normal successor the mutable owner is free again.
        let point = at(doc, &format!("v@L{range}:line:full_privilege"));
        assert_eq!(point.attribute("data-rv-state"), Some("full_privilege"));
        assert!(point
            .attribute("data-rv-mark")
            .unwrap()
            .ends_with(";p=own.000n0"));
        let inside: Vec<_> = point.children().filter(|e| e.is_element()).collect();
        assert_eq!(inside.len(), 2);
        assert_eq!(inside[0].attribute("class"), Some("solid"));
        assert_eq!(inside[1].tag_name().name(), "polygon");
        assert!(inside[1]
            .attribute("style")
            .unwrap()
            .contains("pointer-events:fill"));
        assert!(point
            .attribute("class")
            .unwrap()
            .contains("tooltip-trigger"));
        assert!(!doc
            .descendants()
            .any(|e| e.attribute("data-rv-id")
                == Some(&format!("v@L{range}:line:partial_privilege"))));
        let words = point.attribute(replay::TEXT).unwrap();
        assert!(
            words.starts_with(&format!(
                "L{line}’s {method} has returned, ending its mutable borrow of v."
            )),
            "{words}"
        );
        assert_eq!(
            point.attribute(replay::BRIEF).unwrap(),
            format!("{method} returned. L{line}’s mutable borrow of v ended.")
        );
        for gap in ["2-3", "7-8"] {
            let point = at(doc, &format!("v@L{gap}:line:partial_privilege"));
            for attr in [replay::TEXT, replay::BRIEF] {
                let words = point.attribute(attr).unwrap();
                assert!(
                    words.contains("planned mutable borrow")
                        && words.contains("borrow it mutably")
                        && !words.contains("returned"),
                    "{words}"
                );
            }
        }
    });
}

#[test]
fn push_return_ends_the_restriction() {
    // Reborrowing v inside the argument fails E0499. After push it succeeds.
    after("push", 2, "8-9");
}

#[test]
fn clear_return_ends_the_restriction() {
    // Reborrowing v after clear succeeds too. The nearby point of
    // reservation predates activation so cannot describe this gap alone.
    after("clear", 9, "9-10");
}

const CAPREF: &str = r#"fn f(s: &mut String) {
    let mut t = || {
        let n = s.len();
        s.clear();
    };
    t();
    s.push('a');
}
"#;

const SHADOWCAP: &str = r#"fn f(mut a: String) {
    let mut run = || {
        a.clear();
        let a = "hi";
        let n = a.len();
    };
    let a = "abc";
    run();
    let y = a.len();
}
"#;

const TWOPHASE: &str = r#"fn f(mut v: Vec<usize>, c: bool) {
    v.push(
        if c {
            v.len()
        } else {
            v.capacity()
        }
    );
    v.clear();
}
"#;

const MUTINNER: &str = r#"fn f(mut n: &mut String) {
    let x = &mut n;
    let mut t = || {
        x.push('x');
    };
    t();
    n.clear();
}
"#;

// The loan can end on the true switch out of the first comparison
// or on return from the second call, regardless of its result.
#[test]
fn failed_first_literal_test_reaches_a_different_comparison() {
    inspect(
        "i95tests",
        r#"fn compare(s: String) {
    match s.as_str() {
        "hi" | "ab" => {}
        _ => {}
    }
}
"#,
        |doc| {
            for key in [replay::TEXT, replay::BRIEF] {
                let a = at(doc, "s@L3:dot:conditional_release")
                    .attribute(key)
                    .unwrap();
                let b = at(doc, "s@L3:dot:static_reacquire+branch")
                    .attribute(key)
                    .unwrap();
                assert_eq!(
                    a,
                    r#"The immutable borrow of s ends if &quot;hi&quot; matches and continues to the comparison with &quot;ab&quot; otherwise."#
                );
                assert_eq!(
                    b,
                    r#"When &quot;hi&quot; does not match, the immutable borrow of s ends when the comparison with &quot;ab&quot; returns."#
                );
            }
        },
    );
}

// A bend has one visible center stroke and independent pointer
// targets on the two edges. Check the center even from an edge.
pub(super) fn dotted_field(q: roxmltree::Node<'_, '_>) {
    let name = q.attribute("data-rv-id").unwrap();
    let stem = name.split('/').next().unwrap();
    let doc = q.document();
    assert_eq!(q.attribute("data-rv-state"), Some("revoked_privilege"), "{name}");
    let old = stem.replace(":revoked_privilege", ":full_privilege");
    assert_ne!(stem, old);
    assert!(!doc.descendants().any(|n| n.attribute("data-rv-id") == Some(&old)), "{old}");
    let side = format!("{stem}/side1");
    let ink = if q.attribute("data-rv-kind") == Some("branch_line") {
        let side = at(doc, &side);
        assert_eq!(side.attribute("data-rv-mark"), at(doc, stem).attribute("data-rv-mark"));
        side
    } else {
        q
    };
    let rails: Vec<_> = ink.children().filter(|n| n.has_tag_name("line")).collect();
    assert_eq!(rails.len(), 1, "{name}");
    assert_eq!(rails[0].attribute("class"), Some("lent"));
    assert_eq!(rails[0].attribute("style"), Some("pointer-events:none"));
    assert!(ink.children().any(|n| n.has_tag_name("path") &&
        n.attribute("style").is_some_and(|s| s.contains("pointer-events:stroke"))));
}

fn field_limit(doc: &roxmltree::Document<'_>, mark: &str, holder: &str, field: &str) {
    let q = at(doc, mark);
    let member = format!("{holder}.{field}");
    assert_eq!(q.attribute(replay::TEXT).unwrap(), format!(
        "{holder} holds a mutable reference here. While {member} is mutably borrowed, you can’t use {member} through {holder} or borrow the whole target."));
    assert_eq!(q.attribute(replay::BRIEF).unwrap(), format!(
        "{holder} holds a mutable reference. Mutable borrow of {member}. No use of {member} through {holder} or borrow of the whole target."));
    dotted_field(q);
}

#[test]
fn reassigning_the_parameter_after_the_field_loan() {
    // r still holds the first argument at the first two gaps.
    // Its later assignment to next is after part is last used.
    let source = include_str!("../../../rustviz-plugin/tests/p4_reference_segments.rs");
    inspect("ref_segments", source, |doc| {
        for gap in ["6-7", "7-8"] {
            field_limit(
                doc,
                &format!("r@b6_p0@L{gap}:line:revoked_privilege"),
                "r",
                "left",
            );
        }
        for gap in ["5-6", "8-9"] {
            let row = at(doc, &format!("r@b6_p0@L{gap}:line:full_privilege"));
            assert_eq!(
                row.attribute(replay::TEXT),
                Some("r holds a mutable reference here.")
            );
            assert_eq!(
                row.attribute(replay::BRIEF),
                Some("r holds a mutable reference.")
            );
        }
        for suffix in ["", "/side1", "/side2"] {
            field_limit(
                doc,
                &format!("r@b12_p3@L29-30:branch_line:revoked_privilege{suffix}"),
                "r",
                "left",
            );
        }
    });
}

#[test]
fn returning_the_reborrow_keeps_the_original_field_restricted() {
    let source = include_str!("../../../rustviz-plugin/tests/rv3_call_relationships.rs");
    inspect("field_return", source, |doc| {
        field_limit(doc, "pair@b3_p0@L5-7:line:revoked_privilege", "pair", "left");
    });
}

#[test]
fn mutable_item_loan_on_the_some_path() {
    let source = include_str!("../../../rustviz-plugin/tests/field_borrow_through_ref_1073.rs");
    inspect("some_item", source, |doc| {
        for suffix in ["", "/side1", "/side2"] {
            field_limit(
                doc,
                &format!("self@b10_p3@L35-36:branch_line:revoked_privilege{suffix}"),
                "self",
                "items",
            );
        }
        field_limit(
            doc,
            "self@b7_p0@L14-16:line:revoked_privilege",
            "self",
            "items",
        );
    });
}

#[test]
fn both_field_loans_on_the_selected_path() {
    let source = include_str!("../../../rustviz-plugin/tests/two_field_borrow_through_ref_1080.rs");
    inspect("some_two", source, |doc| {
        for suffix in ["", "/side1", "/side2"] {
            let q = at(
                doc,
                &format!("self@b17_p5@L59-60:branch_line:revoked_privilege{suffix}"),
            );
            dotted_field(q);
            assert_eq!(q.attribute(replay::TEXT),Some(
                "self holds a mutable reference here. While self.items and self.other are mutably borrowed, you can’t use either through self or borrow the whole target."));
            assert_eq!(q.attribute(replay::BRIEF),Some(
                "self holds a mutable reference. Mutable borrows of self.items and self.other. No use of either through self or borrow of the whole target."));
        }
    });
}

#[test]
fn the_two_segments_entering_the_discount_branch_agree() {
    let source = include_str!("../../../rustviz-plugin/tests/shapes/v13_s39_big150.rs");
    inspect("discount_loop", source, |doc| {
        for suffix in ["", "#2", "/side2"] {
            field_limit(
                doc,
                &format!("self@b13_p3@L54-55:branch_line:revoked_privilege{suffix}"),
                "self",
                "items",
            );
        }
    });
}

#[test]
fn the_cursor_loan_outlasts_the_implicit_unit_at_the_loop_brace() {
    let source = r#"enum Link {
    More(Box<Node>),
    End,
}

struct Node {
    tag: String,
    next: Link,
}

fn append_exclaim(head: &mut Link) {
    let mut cur = head;
    while let Link::More(node) = cur {
        node.tag.push('!');
        cur = &mut node.next;
    }
}
"#;
    inspect("cursor", source, |doc| {
        field_limit(doc, "node@L15-16:line:revoked_privilege", "node", "next");
        assert_eq!(
            at(doc, "node@L14-15:line:full_privilege").attribute(replay::TEXT),
            Some("node holds a mutable reference here.")
        );
    });
}

#[test]
fn the_local_holder_can_end_before_the_loan_of_its_field() {
    let source = include_str!("../../../rustviz-plugin/tests/vfix2_block_reborrow_base_dies.rs");
    inspect("q_dies", source, |doc| {
        field_limit(doc, "q@L12-13:line:revoked_privilege", "q", "x");
    });
}

// The guarded reference exists during the guard. Its last use and
// its retirement on failure both precede entry to the wildcard arm.
#[test]
fn a_failed_guard_does_not_introduce_a_reference_in_the_wildcard_arm() {
    let source = r#"struct Guard(String);
impl Drop for Guard {
    fn drop(&mut self) {}
}
fn make() -> Guard {
    Guard(String::from("tmp"))
}
fn mark(_x: u8) {}

fn main() {
    let n = match make() {
        Guard(ref mut s) if !s.is_empty() => {
            s.push('!');
            mark(1);
            s.len()
        }
        _ => 0,
    };
    mark(2);
    let _ = n;
}
"#;
    inspect("guard_alias", source, |doc| {
        for part in ["/side1", "/side2", ""] {
            let no = at(doc, &format!("s@L12:branch_line:full_privilege#2{part}"));
            for attr in [replay::TEXT, replay::BRIEF] {
                let yes = at(doc, &format!("s@L12:branch_line:full_privilege{part}"));
                assert_eq!(
                    yes.attribute(attr),
                    Some("This line tracks s in match arm 1.")
                );
            }
            assert_eq!(
                no.attribute(replay::TEXT),
                Some("If the guard fails on L12, s goes out of scope then.")
            );
            assert_eq!(
                no.attribute(replay::BRIEF),
                Some("If the guard fails on L12, s leaves scope then.")
            );
        }
        let no = at(doc, "s@L16:dot:ref_go_out_of_scope#2");
        let yes = at(doc, "s@L16:dot:ref_go_out_of_scope");
        assert_eq!(
            no.attribute(replay::TEXT),
            Some("If the guard fails on L12, s goes out of scope then.")
        );
        assert_eq!(
            no.attribute(replay::BRIEF),
            Some("If the guard fails on L12, s leaves scope then.")
        );
        assert_eq!(
            yes.attribute(replay::TEXT),
            Some("On this path, s goes out of scope.")
        );
        assert_eq!(
            yes.attribute(replay::BRIEF),
            Some("On this path, s leaves scope.")
        );
    });
}

// The three arm-local bindings share a physical axis. Neither of
// the other two is in scope on the exit that moves the final value.
#[test]
fn an_arm_local_does_not_run_along_the_latch_after_break() {
    let source = r#"enum Phase {
    Start(String),
    Middle(String),
    Finish(String),
}

fn drive(mut phase: Phase) -> String {
    loop {
        match phase {
            Phase::Start(mut s) => {
                s.push_str("->mid");
                phase = Phase::Middle(s);
            }
            Phase::Middle(mut s) => {
                s.push_str("->fin");
                phase = Phase::Finish(s);
            }
            Phase::Finish(s) => break s,
        }
    }
}

fn main() {
    let _ = drive(Phase::Start(String::from("go")));
}
"#;
    inspect("arm_latch", source, |doc| {
        let end = at(doc, "s@L18:dot:acquire+move+owner_go_out_of_scope");
        assert!(end
            .attribute(replay::TEXT)
            .unwrap()
            .contains("s goes out of scope."));
        assert!(end
            .attribute(replay::BRIEF)
            .unwrap()
            .contains("s leaves scope."));
        let axis = end.attribute("data-hash").unwrap();
        let last = end.attribute("cy").unwrap().parse::<f64>().unwrap();
        for row in [10, 11, 14, 15] {
            let mark = at(doc, &format!("s@L{row}-{}:line:full_privilege", row + 1));
            assert_eq!(mark.attribute("data-hash"), Some(axis));
        }
        assert!(
            doc.descendants().all(|n| {
                n.attribute("data-hash") != Some(axis)
                    || n.attribute("data-rv-kind") != Some("line")
                    || n.attribute("y2")
                        .is_some_and(|v| v.parse::<f64>().unwrap() <= last)
            }),
            "binding painted after its last scope end"
        );
    });
}

// A restriction carried by one arm into the join does not describe
// the path that first releases it or never creates it.
fn free_match_arm(name: &str, source: &str, key: &str, intervals: usize, expected: (&str, &str)) {
    inspect(name, source, |doc| {
        for i in 1..=intervals {
            let suffix = if i == 1 {
                String::new()
            } else {
                format!("#{i}")
            };
            for part in ["", "/line"] {
                let mark = at(
                    doc,
                    &format!("{key}:branch_line:full_privilege{suffix}{part}"),
                );
                assert_eq!(mark.attribute(replay::TEXT), Some(expected.0));
                assert_eq!(mark.attribute(replay::BRIEF), Some(expected.1));
            }
        }
    });
}

#[test]
fn a_repoint_releases_the_original_owner_on_the_selected_arm() {
    free_match_arm(
        "repoint_arm",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1626_repoint_return_let_else.rs"),
        "left@L22-23",
        1,
        ("left owns its String.", "left owns its String."),
    );
}

#[test]
fn the_empty_arm_of_an_or_pattern_releases_its_loan() {
    free_match_arm(
        "empty_arm",
        include_str!(
            "../../../rustviz-plugin/tests/edition2024/progen_1906_1127_46_invalid_state.rs"
        ),
        "s3@L21-22",
        2,
        ("s3 owns its String.", "s3 owns its String."),
    );
}

#[test]
fn the_last_arm_reassigns_a_copy_before_the_join() {
    free_match_arm(
        "copy_arm",
        include_str!("../../../rustviz-plugin/tests/dead_loan_write_796.rs"),
        "m@L60-61",
        2,
        ("m holds an i32 here.", "m holds an i32."),
    );
}

#[test]
fn a_sibling_arms_borrow_is_absent_before_the_merge() {
    free_match_arm(
        "sibling",
        include_str!("../../../rustviz-plugin/tests/mut_lend_move_join_1297.rs"),
        "t@L31-32",
        2,
        ("In the _ arm, t owns its String.", "In the _ arm, t owns its String."),
    );
}

#[test]
fn borrowing_in_one_arm_and_moving_in_another_preserves_the_wildcard_owner() {
    free_match_arm(
        "wildcard",
        include_str!("../../../rustviz-plugin/tests/branch_mut_lend_move_1132.rs"),
        "t@L22-23",
        2,
        ("In the _ arm, t owns its String.", "In the _ arm, t owns its String."),
    );
}

// The legend uses hollow rails for read-only access and a faint
// dotted line while mutably lent. Keep the two original hit targets.
fn loan_connector(
    doc: &roxmltree::Document<'_>,
    prefix: &str,
    lane: &str,
    n: usize,
    exclusive: bool,
    text: &str,
    brief: &str,
) {
    let state = if exclusive {
        "revoked_privilege"
    } else {
        "partial_privilege"
    };
    let prefix = format!("{prefix}:branch_line:");
    let parts: Vec<_> = doc
        .descendants()
        .filter(|p| {
            p.attribute("data-rv-leg") == Some(lane)
                && p.attribute("data-rv-id")
                    .is_some_and(|id| id.starts_with(&prefix))
                && p.attribute(replay::TEXT) == Some(text)
        })
        .collect();
    assert_eq!(parts.len(), 2 * n, "{prefix}");
    for mark in &parts {
        assert_eq!(mark.attribute(replay::BRIEF), Some(brief));
        assert_eq!(mark.attribute("data-rv-state"), Some(state));
        let id = mark.attribute("data-rv-id").unwrap();
        assert!(id.starts_with(&format!("{prefix}{state}")));
        if let Some(center) = id.strip_suffix("/line") {
            let polygon = at(doc, center);
            assert!(polygon.has_tag_name("polygon"));
            assert_eq!(
                mark.attribute("data-rv-mark"),
                polygon.attribute("data-rv-mark")
            );
            let rails: Vec<_> = mark
                .descendants()
                .filter(|q| q.has_tag_name("line"))
                .collect();
            if exclusive {
                assert_eq!(rails.len(), 1);
                assert!(matches!(
                    rails[0].attribute("class"),
                    Some("lent" | "lent tooltip-trigger")
                ));
            } else {
                assert_eq!(rails.len(), 2);
                assert!(rails.iter().all(|n| n.attribute("class") == Some("hollow")));
                assert_ne!(rails[0].attribute("x1"), rails[1].attribute("x1"));
            }
        } else {
            assert!(mark.has_tag_name("polygon"));
            assert!(parts
                .iter()
                .any(|q| q.attribute("data-rv-id") == Some(&format!("{id}/line"))));
        }
    }
}

#[test]
fn a_shared_loan_already_restricts_its_owner_while_entering_the_test() {
    inspect(
        "fork_read",
        include_str!(
            "../../../rustviz-plugin/tests/geometry_1907/rv3_1907_1127_10_arrow_along_leg.rs"
        ),
        |doc| {
            loan_connector(doc,"o@L4","22.0",1,false,
            "While the immutable borrow of o from L4 lasts, you can’t move o, change it or borrow it mutably.",
            "During o’s immutable borrow from L4, you can’t move o, change it or borrow it mutably.");
        },
    );
}

#[test]
fn the_mutable_loan_lasts_until_its_edge_dot() {
    inspect(
        "fork_write",
        include_str!("../../../rustviz-plugin/tests/edition2024/progen_1906_edge_holders.rs"),
        |doc| {
            loan_connector(
                doc,
                "o@L16",
                "11.0",
                1,
                true,
                "The mutable borrow of o reaches this test, before the paths split.",
                "o’s mutable borrow reaches the test.",
            );
        },
    );
}

#[test]
fn distinct_arms_keep_separate_ids_when_their_lenders_agree() {
    inspect(
        "pair_lenders",
        include_str!("../../../rustviz-plugin/tests/mut_lend_move_join_1297.rs"),
        |doc| {
            loan_connector(
                doc,
                "other@b4_p1@L24-25",
                "28.0",
                2,
                true,
                "While the mutable borrow of other from L23 lasts, you can’t use other directly.",
                "During other’s mutable borrow from L23, you can’t use other directly.",
            );
            let other = at(doc, "other@b4_p1@L24-25:branch_line:revoked_privilege");
            assert_eq!(other.attribute("data-rv-leg"), Some("28.1"));
        },
    );
}

#[test]
fn a_simultaneous_exclusive_loan_limits_the_whole_pair() {
    inspect(
        "pair_fields",
        include_str!("../../../rustviz-plugin/tests/mixed_stored_loans_exit_1884.rs"),
        |doc| {
            loan_connector(
                doc,
                "pair@b4_p1.0@L16",
                "39.0",
                1,
                true,
                "The immutable borrow of pair.0[…].0 reaches this test, before the paths split.",
                "pair.0[…].0’s immutable borrow reaches the test.",
            );
        },
    );
}

#[test]
fn only_the_guard_success_enters_the_arm_with_both_field_loans() {
    inspect(
        "guard_fields",
        r#"// combo: guard + disjoint_fields: a guard reading one field via ref allows the arm body to mutably borrow a disjoint field of the same struct
struct Record {
    key: String,
    val: String,
}

fn update(mut rec: Record) -> Record {
    match rec {
        Record { ref key, ref mut val } if key.starts_with('k') => {
            val.push_str(key);
        }
        _ => {}
    }
    rec
}

fn main() {
    let _ = update(Record { key: String::from("k1"), val: String::from("v") });
}
"#,
        |doc| {
            loan_connector(doc,"rec@L9-10","4.0",2,true,
            "While rec.key is borrowed immutably through key, you can’t move rec as a whole, change rec.key or borrow rec.key mutably.",
            "During rec.key’s immutable borrow, you can’t move all of rec, change rec.key or borrow rec.key mutably.");
        },
    );
}

#[test]
fn the_parameter_is_still_reborrowed_before_the_failed_pattern() {
    inspect(
        "whole_slot",
        include_str!("../../../rustviz-plugin/tests/reference_arm_privileges_1962.rs"),
        |doc| {
            let mut parts = 0;
            let mut centers = 0;
            for n in doc.descendants().filter(|n| {
                n.attribute("data-rv-id")
                    .is_some_and(|v| v.starts_with("r@b4_p1@L24:branch_line:"))
                    && n.attribute("data-rv-mark")
                        .is_some_and(|v| v.contains(";g=16.0;"))
            }) {
                let id = n.attribute("data-rv-id").unwrap();
                assert!(id.contains(":revoked_privilege"));
                assert!(n.attribute("data-rv-mark").unwrap().contains("p=own.00110"));
                assert_eq!(n.attribute("data-rv-state"), Some("revoked_privilege"));
                parts += 1;
                centers += n
                    .descendants()
                    .filter(|t| t.has_tag_name("line") && t.attribute("class") == Some("lent"))
                    .count();
                if id.contains("/bevel") {
                    for key in [replay::TEXT, replay::BRIEF] {
                        assert_eq!(
                            n.attribute(key),
                            Some("This line tracks r in the else branch.")
                        );
                    }
                } else {
                    assert_eq!(
                        n.attribute(replay::TEXT),
                        Some("The mutable borrow of *r reaches this test, before the paths split.")
                    );
                    assert_eq!(
                        n.attribute(replay::BRIEF),
                        Some("*r’s mutable borrow reaches the test.")
                    );
                }
            }
            assert_eq!((parts, centers), (5, 1));
            let resumed = at(doc, "r@b4_p1@L24-25:branch_line:full_privilege");
            assert_eq!(resumed.attribute("data-rv-leg"), Some("16.0"));
        },
    );
}

#[test]
fn both_possible_origins_are_restricted_at_the_return() {
    inspect(
        "two_origins",
        r#"fn f<'a>(a: &'a mut String, b: &'a mut String, choose: bool) -> &'a mut String {
    let r = if choose {
        let r = &mut *a;
        r
    } else {
        let r = &mut *b;
        r
    };
    r
}
"#,
        |doc| {
            for arg in ["a", "b"] {
                let n = at(doc, &format!("{arg}@L8-9:line:revoked_privilege"));
                assert_eq!(n.attribute(replay::TEXT).unwrap(),format!("While the mutable borrow of *{arg} lasts, you can’t use *{arg} through {arg}."));
                assert_eq!(
                    n.attribute(replay::BRIEF).unwrap(),
                    format!("During *{arg}’s mutable borrow, you can’t use *{arg} through {arg}.")
                );
                let lines: Vec<_> = n.children().filter(|c| c.has_tag_name("line")).collect();
                assert_eq!(lines.len(), 1);
                assert_eq!(lines[0].attribute("class"), Some("lent"));
                assert_eq!(
                    n.children().filter(|c| c.has_tag_name("polygon")).count(),
                    1
                );
            }
        },
    );
}

#[test]
fn crossing_two_references_requires_both_parts_on_the_parent() {
    use super::{render_source, Document};
    let src = include_str!("../../../rustviz-plugin/tests/mixed_stored_loans_exit_1884.rs");
    let dir = tempfile::tempdir().unwrap();
    let (panel, audit) = render_source(dir.path(), "two_fields", src, true);
    let doc = Document::parse(&panel).unwrap();
    let id = "pair@b3_p0@L7-9:line:revoked_privilege";
    let stroke = at(&doc, id);
    for key in [replay::TEXT, replay::BRIEF] {
        let words = stroke.attribute(key).unwrap();
        assert!(words.contains("pair.0[…].0") && words.contains("borrowed immutably")
            && words.contains("pair.0[…].1 mutably")
            && words.contains("as a whole"), "{words}");
    }
    let records = audit["records"].as_array().unwrap();
    let i = records.iter().position(|r| r["mark"] == id).unwrap();
    let pair = &records[i]["simultaneous_loan"];
    assert_eq!(pair[0]["kind"], "Shared");
    assert_eq!(pair[1]["kind"], "Mutable");
    assert_eq!(replay::audit(&doc, &panel, records, records), Ok(()));
    for key in ["index", "issue", "source", "kind"] {
        let mut bad = records.to_vec();
        bad[i]["simultaneous_loan"][1][key] = pair[0][key].clone();
        assert_eq!(replay::audit(&doc, &panel, &bad, &bad),
            Err("different simultaneous borrows"), "{key}");
    }
}

#[test]
fn a_checked_field_move_limits_whole_use_only_after_the_branches_meet() {
    let src = include_str!("../../../rustviz-plugin/tests/known_bugs/1595_struct_arm_parts_moved.rs");
    inspect("checked_field", src, |doc| {
        for suffix in ["", "#2", "#3"] {
            let id = format!("de@L260-262:line:full_privilege{suffix}");
            let n = at(doc, &id);
            let explain = n.attribute(replay::TEXT).unwrap();
            let brief = n.attribute(replay::BRIEF).unwrap();
            assert!(explain.contains("L261") && explain.contains("de.a") && explain.contains("never runs")
                && explain.contains("After the branches meet, you can read de.b but not all of de."), "{explain}");
            assert!(brief.contains("move of de.a on L261 never runs but counts")
                && brief.contains("de.b stays readable, not all of de."), "{brief}");
        }
        // The parent and the sibling stay hollow. Only the moved
        // field becomes unavailable at the end of the if.
        for (id, dashed) in [
            ("de@L262-263:line:full_privilege", false),
            ("de@L263-264:line:full_privilege", false),
            ("de.a@L260-262:line:full_privilege", false),
            ("de.a@L262-264:line:full_privilege_uninit", true),
            ("de.b@L262-263:line:full_privilege", false),
        ] {
            let n = at(doc, id);
            let sides: Vec<_> = n.children().filter(|p| p.has_tag_name("line")).collect();
            assert_eq!(sides.len(), 2, "{id}");
            for side in sides {
                let style = side.attribute("style").unwrap();
                assert!(style.contains(if dashed { "stroke-dasharray: 4 4;" }
                    else { "stroke-dasharray: none;" }), "{id} {style}");
            }
        }
    });
}
