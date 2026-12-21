//! On a single physical mark, confirm the words in both styles and
//! the brush actually painted on the visible stroke or terminal.
use super::{
    render_source,
    replay::{BRIEF, TEXT},
};
use roxmltree::{Document, Node};

fn draw(name: &str, source: &str, check: impl FnOnce(&Document<'_>)) {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), name, source, false);
    check(&Document::parse(&svg).unwrap());
}

fn mark<'a, 'i>(doc: &'a Document<'i>, id: &str) -> Node<'a, 'i> {
    let mut found = doc
        .descendants()
        .filter(|n| n.attribute("data-rv-id") == Some(id));
    let node = found.next().unwrap_or_else(|| panic!("missing {id}"));
    assert!(found.next().is_none(), "duplicate {id}");
    node
}

fn words(doc: &Document<'_>, id: &str, f: impl Fn(&str) -> bool) {
    let n = mark(doc, id);
    for attr in [TEXT, BRIEF] {
        let s = n
            .attribute(attr)
            .unwrap_or_else(|| panic!("missing {attr} on {id}"));
        assert!(f(s), "{id} {attr}: {s}");
    }
}

fn notch(doc: &Document<'_>, id: &str, dropped: bool) {
    let n = mark(doc, id);
    let mut circles = n.descendants().filter(|e| e.has_tag_name("circle"));
    let c = circles.next().unwrap();
    assert!(circles.next().is_none());
    assert_eq!(c.attribute("r"), Some("5"));
    let parts = n
        .descendants()
        .filter(|e| {
            e.has_tag_name("polygon")
                && e.attribute("style")
                    .is_some_and(|s| s.contains("var(--rv-drop-notch)"))
        })
        .count();
    assert_eq!(parts, usize::from(dropped), "{id}");
}

// Inspect both painted rails. The transparent pointer target still
// carries the original mark and may still say full_privilege.
fn hollow(doc: &Document<'_>, id: &str) {
    let n = mark(doc, id);
    assert!(
        n.has_tag_name("line") && n.attribute("style").unwrap().contains("stroke:transparent"),
        "{id}"
    );
    let a = n.next_sibling_element().unwrap();
    let b = a.next_sibling_element().unwrap();
    let x = |e: Node<'_, '_>| e.attribute("x1").unwrap().parse::<f64>().unwrap();
    assert_eq!(x(a) + 1.75, x(n));
    assert_eq!(x(b) - 1.75, x(n));
    for e in [a, b] {
        assert_eq!(e.attribute("class"), Some("hollow"));
        assert!(e
            .attribute("style")
            .unwrap()
            .contains("pointer-events:none"));
        for key in ["data-hash", "y1", "y2"] {
            assert_eq!(
                e.attribute(key).unwrap().parse::<f64>(),
                n.attribute(key).unwrap().parse::<f64>()
            );
        }
    }
}

fn blocked(doc: &Document<'_>, id: &str, cause: &str, reason: &str) {
    words(doc, id, |s| s.contains(cause) && s.contains(reason));
    let n = mark(doc, id);
    let paint = doc
        .descendants()
        .filter(|e| {
            e.has_tag_name("line")
                && e.ancestors().any(|p| {
                    p == n
                        || p.attribute("data-rv-id")
                            .and_then(|s| s.strip_prefix(id))
                            .is_some_and(|v| matches!(v, "/line" | "/side1" | "/side2"))
                })
        })
        .collect::<Vec<_>>();
    assert!(!paint.is_empty(), "{id}");
    for line in paint {
        assert!(line.attribute("style").unwrap().contains("4 4"), "{id}");
    }
}

#[test]
fn immutable_enumeration_retains_conflict_through_join() {
    draw(
        "enum_join",
        include_str!("../../../rustviz-plugin/tests/edition2024/normal_fork_ends_1884.rs"),
        |doc| {
            for id in [
                "value@L57-59:line:full_privilege",
                "value@L59-60:line:full_privilege",
            ] {
                blocked(
                    doc,
                    id,
                    "You can’t use value after clear on L58.",
                    "immutably borrowed",
                );
            }
        },
    );
}

#[test]
fn tuple_mutable_borrow_cannot_cross_print() {
    draw(
        "tuple_print",
        include_str!("../../../rustviz-plugin/tests/borrow_through_aggregate_1340.rs"),
        |doc| {
            blocked(
                doc,
                "q6@L110-115:line:full_privilege",
                "You can’t use q6 after println! on L111.",
                "s6 mutably borrowed",
            );
        },
    );
}

#[test]
fn direct_borrow_restricts_vector_on_branch_and_after_join() {
    draw(
        "vector_borrow",
        include_str!(
            "../../../rustviz-plugin/tests/geometry_1907/rv3_1907_2711_29_arrow_along_leg.rs"
        ),
        |doc| {
            for id in [
                "vr@L9-11:branch_line:full_privilege",
                "vr@L9-11:branch_line:full_privilege#2",
                "vr@L11-12:line:full_privilege",
            ] {
                blocked(doc, id, "on L10.", "s2 immutably borrowed");
            }
        },
    );
}

#[test]
fn the_bevel_reaches_the_selected_else_arm() {
    draw(
        "bevel",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1560_three_returns_into_arm_dot.rs"),
        |doc| {
            let id = "s@L10-12:branch_line:partial_privilege_gray#2";
            words(doc, id, |s| s == "This path skips the if body.");
            for part in ["bevel1", "bevel2"] {
                words(doc, &format!("{id}/{part}"), |s| {
                    s == "This line tracks s in the else branch."
                });
            }
        },
    );
}

#[test]
fn outer_if_cannot_read_whole_after_conditional_inner_move() {
    draw(
        "inner_move",
        include_str!(
            "../../../rustviz-plugin/tests/rv3_issues/1694_nested_iflet_other_ref_still_borrows.rs"
        ),
        |doc| {
            words(doc, "s2@L9-10:branch_line:full_privilege_uninit", |s| {
                s.contains("s2 may have moved") || s.contains("s2 may have been moved")
            });
        },
    );
}

#[test]
fn failed_guard_reinitialization_cannot_license_a_read() {
    draw(
        "reinit_guard",
        include_str!("../../../rustviz-plugin/tests/match_guard_assigns_moved_603.rs"),
        |doc| {
            words(doc, "z@L7-8:branch_line:full_privilege_uninit", |s| {
                s.contains("z may have") || s.contains("read z")
            });
        },
    );
}

#[test]
fn matching_none_in_the_loop_carries_no_string() {
    draw(
        "empty_temporary",
        include_str!("../../../rustviz-plugin/tests/edition2024/temporary_let_chain_scrutinee.rs"),
        |doc| {
            // Two distinct circles under the same hit target. Neither
            // the acquisition nor the empty exit destroys a resource.
            let group = mark(doc, "(temporary_4)@L25:dot:acquire+temporary_drop");
            let centres: Vec<_> = group
                .descendants()
                .filter(|n| n.has_tag_name("circle"))
                .map(|n| {
                    assert_eq!(n.attribute("r"), Some("5"));
                    let coord = |k| n.attribute(k).unwrap().parse::<f64>().unwrap();
                    (coord("cx"), coord("cy"))
                })
                .collect();
            assert_eq!(centres.len(), 2);
            assert!(centres[0].0 > centres[1].0 && centres[0].1 < centres[1].1);
            assert!(!group.descendants().any(|n| n.has_tag_name("polygon")));
            notch(doc, "(temporary_4)@L27:dot:temporary_drop", true);
        },
    );
}

#[test]
fn inner_box_readable_sibling() {
    let src = r#"// combo: partial_move + nested_box + reinit_field: moving bb.a out of Box<Box<Pair>> and re-initializing bb.a restores full ownership of the doubly-boxed Pair
struct Pair {
    a: String,
    b: String,
}

fn swap_a(mut bb: Box<Box<Pair>>, fresh: String) -> (String, Box<Box<Pair>>) {
    let old = bb.a;
    bb.a = fresh;
    (old, bb)
}

fn main() {
    let bb = Box::new(Box::new(Pair { a: String::from("1"), b: String::from("2") }));
    let _ = swap_a(bb, String::from("3"));
}
"#;
    draw("inner_box_readable_sibling", src, |doc| {
        hollow(doc, "bb@b6_p0@L8-9:line:full_privilege");
    });
}

#[test]
fn shadowed_partial_inner() {
    let src = r#"// combo: partial_move + shadowing + reinit_field: shadowing a partially moved struct with a new struct of the same name still leaves the outer struct partially moved
struct Pair {
    a: String,
    b: String,
}

fn main() {
    let p = Pair { a: String::from("a1"), b: String::from("b1") };
    let moved = p.a;
    {
        let mut p = Pair { a: String::from("a2"), b: String::from("b2") };
        let t = p.a;
        p.a = t;
        let _whole: Pair = p;
    }
    let _ = (moved.len(), p.b.len());
}
"#;
    draw("shadowed_partial_inner", src, |doc| {
        hollow(doc, "p₂@L12-13:line:full_privilege");
        assert_eq!(
            mark(doc, "p₂@L13-14:line:full_privilege").attribute("class"),
            Some("solid tooltip-trigger")
        );
    });
}

#[test]
fn boxed_unwind_pair() {
    let src = r#"// combo: recursive_enum + panic_unwind: when evaluating the left Box<Expr> panics, the unwind cleanup path drops the un-evaluated right Box<Expr>
enum Expr {
    Val(i32),
    Div(Box<Expr>, Box<Expr>),
}

fn eval(expr: Expr) -> i32 {
    match expr {
        Expr::Val(n) => n,
        Expr::Div(lhs, rhs) => {
            let a = eval(*lhs);
            let b = eval(*rhs);
            if b == 0 {
                panic!("div by zero");
            }
            a / b
        }
    }
}

fn main() {
    let e = Expr::Div(Box::new(Expr::Val(10)), Box::new(Expr::Val(2)));
    let _ = eval(e);
}
"#;
    draw("boxed_unwind_pair", src, |doc| {
        for owner in ["lhs", "rhs"] {
            notch(doc, &format!("{owner}@L14:dot:owner_go_out_of_scope"), true);
        }
    });
}

#[test]
fn release_before_guarded_continue() {
    let src = r#"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match &item {
            Some(s) if s.len() <= 2 => continue,
            Some(s) if s.len() == 3 => s.clone(),
            Some(_) => continue,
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
    draw("release_before_guarded_continue", src, |doc| {
        notch(doc, "item@L6:dot:static_reacquire", true);
        notch(doc, "item@L7:dot:static_reacquire", false);
    });
}

#[test]
fn both_short_circuit_causes() {
    let src = r#"fn run(a: bool, b: bool, s: String) -> Option<usize> {
    let Some(item) = s.lines().next() else { return None };
    if a && b {
        drop(&item);
    }
    Some(s.len())
}
"#;
    draw("both_short_circuit_causes", src, |doc| {
        words(doc, "item@L3:dot:branch", |s| {
            s.contains("a is false")
                && s.contains("a is true and b is false")
                && !s.contains("On this path")
        });
    });
}

#[test]
fn holder_ends_before_integer_leaves_scope() {
    draw(
        "scope_order",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1637_drop_holder_return.rs"),
        |doc| {
            words(
                doc,
                "n@L10:dot:mutable_reacquire+owner_go_out_of_scope",
                |s| {
                    let (head, tail) = s.split_once("Then ").unwrap();
                    head.contains("borrow") && tail.starts_with("n ") && tail.contains("scope")
                },
            );
        },
    );
}

enum Stage {
    Part,
    Pending,
    Binding,
}
use Stage::*;

fn intervals(name: &str, source: &str, spans: &[(&str, Stage)]) {
    draw(name, source, |doc| {
        for (id, kind) in spans {
            let n = mark(doc, id);
            assert_eq!(n.attribute("data-rv-state"), Some("full_privilege_uninit"));
            let actual = (n.attribute(TEXT), n.attribute(BRIEF));
            match kind {
                Part => {
                    assert_eq!(actual, (
                    Some("Part of this temporary was moved out, so you can’t use it as a whole."),
                    Some("Temporary partly moved; can’t use it as a whole.")), "{id}")
                }
                Pending => assert_eq!(
                    actual,
                    (
                        Some("This temporary hasn’t been created yet."),
                        Some("This temporary hasn’t been created yet.")
                    ),
                    "{id}"
                ),
                Binding => {
                    let owner = id.split('@').next().unwrap();
                    let s = format!("{owner} isn’t in scope until its let ends.");
                    assert_eq!(actual, (Some(s.as_str()), Some(s.as_str())), "{id}");
                }
            }
        }
    });
}

#[test]
fn denied_or_pat_tuple_rest_drops_different_positions() {
    intervals(
        "or_pat_tuple_rest_drops_different_positions",
        r#"// combo: or_pat + custom_drop + rest_pat: an or-pattern picking the first or last element of a 3-tuple of Drop values leaves different elements to drop per branch
struct Tag(u8);
impl Drop for Tag {
    fn drop(&mut self) {}
}

fn pick_tag(flag: bool, tup: (Tag, Tag, Tag)) -> Tag {
    match (flag, tup) {
        (true, (t, ..)) | (false, (.., t)) => t,
    }
}

fn main() {
    let _ = pick_tag(true, (Tag(1), Tag(2), Tag(3)));
}
"#,
        &[("(temporary)@b8_p0@L9-10:line:full_privilege_uninit", Part)],
    );
}

#[test]
fn denied_dead_else_987() {
    intervals(
        "dead_else_987",
        include_str!("../../../rustviz-plugin/tests/edition2024/dead_else_987.rs"),
        &[
            ("(temporary)@L20-21:line:full_privilege_uninit", Part),
            ("(temporary)@L21-22:line:full_privilege_uninit", Part),
        ],
    );
}

#[test]
fn denied_dead_else_review_1873() {
    intervals(
        "dead_else_review_1873",
        include_str!("../../../rustviz-plugin/tests/edition2024/dead_else_review_1873.rs"),
        &[
            ("(temporary)@b15_p1@L72-73:line:full_privilege_uninit", Part),
            ("(temporary)@b15_p1@L73-74:line:full_privilege_uninit", Part),
        ],
    );
}

#[test]
fn denied_irrefutable_iflet_literal_981() {
    intervals(
        "irrefutable_iflet_literal_981",
        include_str!("../../../rustviz-plugin/tests/edition2024/irrefutable_iflet_literal_981.rs"),
        &[
            ("(temporary)@b4_p0@L10-11:line:full_privilege_uninit", Part),
            ("(temporary)@b4_p0@L11-12:line:full_privilege_uninit", Part),
            ("(temporary)@b6_p1@L23-24:line:full_privilege_uninit", Part),
            ("(temporary)@b6_p1@L24-25:line:full_privilege_uninit", Part),
            ("(temporary)@b6_p1@L25-26:line:full_privilege_uninit", Part),
            ("(temporary)@b7_p2@L31-32:line:full_privilege_uninit", Part),
            ("(temporary)@b7_p2@L32-33:line:full_privilege_uninit", Part),
            (
                "(temporary)@b10_p4@L58-60:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b10_p4@L58-60:branch_line:full_privilege_uninit#2",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_tuple_let_chain_971() {
    intervals(
        "tuple_let_chain_971",
        include_str!("../../../rustviz-plugin/tests/edition2024/tuple_let_chain_971.rs"),
        &[
            (
                "(temporary)@b7_p4@L42-44:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b7_p4@L42-44:branch_line:full_privilege_uninit#2",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_enum_payload_destructure_temp() {
    intervals(
        "enum_payload_destructure_temp",
        include_str!("../../../rustviz-plugin/tests/enum_payload_destructure_temp.rs"),
        &[
            ("(temporary)@L7-9:branch_line:full_privilege_uninit", Part),
            ("(temporary)@L7-9:branch_line:full_privilege_uninit#2", Part),
        ],
    );
}

#[test]
fn denied_for_destructure_1390() {
    intervals(
        "for_destructure_1390",
        include_str!("../../../rustviz-plugin/tests/for_destructure_1390.rs"),
        &[("(temporary_6)@L26-28:line:full_privilege_uninit", Part)],
    );
}

#[test]
fn denied_for_pattern_rest_drop_1434() {
    intervals(
        "for_pattern_rest_drop_1434",
        include_str!("../../../rustviz-plugin/tests/for_pattern_rest_drop_1434.rs"),
        &[
            ("(temporary_6)@L12-14:line:full_privilege_uninit", Part),
            ("(temporary_10)@L24-26:line:full_privilege_uninit", Part),
            ("(temporary_12)@L30-32:line:full_privilege_uninit", Part),
        ],
    );
}

#[test]
fn denied_arms() {
    intervals(
        "arms",
        r#"fn make() -> String { "fresh".to_owned() }
fn pick(n: u8) {
    let left = Some(make());
    let right = Some(make());
    match (left, right, make()) {
        (Some(a), _, _) if n == 1 => drop(a),
        (_, Some(b), _) => drop(b),
        (_, _, c) => drop(c),
    }
}
fn main() {
    pick(1);
}
"#,
        &[
            ("(temporary)@L6-7:branch_line:full_privilege_uninit", Part),
            ("(temporary)@L7-8:branch_line:full_privilege_uninit", Part),
            ("(temporary)@L8-9:branch_line:full_privilege_uninit", Part),
            ("(temporary)@L8-9:branch_line:full_privilege_uninit#2", Part),
        ],
    );
}

#[test]
fn denied_places() {
    intervals(
        "places",
        r#"struct Record { left: Option<String>, right: String }
fn make() -> String { "fresh".to_owned() }
fn record() -> Record { Record { left: Some(make()), right: make() } }
fn main() {
    let x = Some(make());
    if let Record { left: Some(a), .. } = (Record { left: x, right: make() }) {
        drop(a);
    }
    let y = Some(make());
    match (y, record().right) {
        (Some(b), _) => drop(b),
        (None, c) => drop(c),
    }
    let z = Some(make());
    let (Some(d), _) = (z, make()) else { return };
    drop(d);
}
"#,
        &[
            ("(temporary)@L6-8:branch_line:full_privilege_uninit", Part),
            ("(temporary)@L6-8:branch_line:full_privilege_uninit#2", Part),
            (
                "(temporary_2)@L11-12:branch_line:full_privilege_uninit",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_iflet_tuple_pattern() {
    intervals(
        "iflet_tuple_pattern",
        include_str!("../../../rustviz-plugin/tests/iflet_tuple_pattern.rs"),
        &[(
            "(temporary_2)@L10-12:branch_line:full_privilege_uninit",
            Part,
        )],
    );
}

#[test]
fn denied_labeled_block_pattern_1226() {
    intervals(
        "labeled_block_pattern_1226",
        include_str!("../../../rustviz-plugin/tests/labeled_block_pattern_1226.rs"),
        &[
            ("x@L16-18:line:full_privilege_uninit", Binding),
            ("x@L18-19:line:full_privilege_uninit", Binding),
            ("a@L28-30:line:full_privilege_uninit", Binding),
            ("a@L30-31:line:full_privilege_uninit", Binding),
        ],
    );
}

#[test]
fn denied_let_tuple_wild_branch_1011() {
    intervals(
        "let_tuple_wild_branch_1011",
        include_str!("../../../rustviz-plugin/tests/let_tuple_wild_branch_1011.rs"),
        &[
            (
                "(temporary)@b4_p1@L13-14:line:full_privilege_uninit",
                Pending,
            ),
            (
                "(temporary)@b4_p1@L13-14:line:full_privilege_uninit#2",
                Pending,
            ),
            (
                "(temporary)@b4_p1@L13-15:line:full_privilege_uninit",
                Pending,
            ),
            (
                "(temporary)@b4_p1@L13-15:line:full_privilege_uninit#2",
                Pending,
            ),
        ],
    );
}

#[test]
fn denied_or_pattern_different_values() {
    intervals(
        "or_pattern_different_values",
        include_str!("../../../rustviz-plugin/tests/or_pattern_different_values.rs"),
        &[("(temporary)@L5-6:branch_line:full_privilege_uninit", Part)],
    );
}

#[test]
fn denied_or_pattern_if_let_tuple_scrutinee() {
    intervals(
        "or_pattern_if_let_tuple_scrutinee",
        include_str!("../../../rustviz-plugin/tests/or_pattern_if_let_tuple_scrutinee.rs"),
        &[("(temporary)@L4-6:branch_line:full_privilege_uninit", Part)],
    );
}

#[test]
fn denied_or_pattern_join_review() {
    intervals(
        "or_pattern_join_review",
        include_str!("../../../rustviz-plugin/tests/or_pattern_join_review.rs"),
        &[("(temporary)@L38-39:line:full_privilege_uninit", Part)],
    );
}

#[test]
fn denied_or_pattern_tuple_scrutinee() {
    intervals(
        "or_pattern_tuple_scrutinee",
        include_str!("../../../rustviz-plugin/tests/or_pattern_tuple_scrutinee.rs"),
        &[
            ("(temporary)@b3_p0@L5-6:line:full_privilege_uninit", Part),
            (
                "(temporary)@b4_p1@L13-14:branch_line:full_privilege_uninit",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_or_pattern_tuple_scrutinee_struct() {
    intervals(
        "or_pattern_tuple_scrutinee_struct",
        include_str!("../../../rustviz-plugin/tests/or_pattern_tuple_scrutinee_struct.rs"),
        &[("(temporary)@L6-7:line:full_privilege_uninit", Part)],
    );
}

#[test]
fn denied_rv3_temporary_places() {
    intervals(
        "rv3_temporary_places",
        include_str!("../../../rustviz-plugin/tests/rv3_temporary_places.rs"),
        &[(
            "(temporary)@b27_p6@L85-86:branch_line:full_privilege_uninit",
            Part,
        )],
    );
}

#[test]
fn denied_rv3_temporary_review() {
    intervals(
        "rv3_temporary_review",
        include_str!("../../../rustviz-plugin/tests/rv3_temporary_review.rs"),
        &[
            (
                "(temporary)@b10_p1@L13-15:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b10_p1@L13-15:branch_line:full_privilege_uninit#2",
                Part,
            ),
            (
                "(temporary)@b23_p3@L31-34:branch_line:full_privilege_uninit",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_scrutinee_literal_move_1362() {
    intervals(
        "scrutinee_literal_move_1362",
        include_str!("../../../rustviz-plugin/tests/scrutinee_literal_move_1362.rs"),
        &[
            ("(temporary)@L12-14:branch_line:full_privilege_uninit", Part),
            (
                "(temporary)@L12-14:branch_line:full_privilege_uninit#2",
                Part,
            ),
            (
                "(temporary_2)@L17-18:branch_line:full_privilege_uninit",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_scrutinee_literal_temps_954() {
    intervals(
        "scrutinee_literal_temps_954",
        include_str!("../../../rustviz-plugin/tests/scrutinee_literal_temps_954.rs"),
        &[
            ("(temporary)@L21-23:branch_line:full_privilege_uninit", Part),
            (
                "(temporary_2)@L27-29:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary_4)@L34-35:branch_line:full_privilege_uninit",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_scrutinee_temp_split_1386() {
    intervals(
        "scrutinee_temp_split_1386",
        include_str!("../../../rustviz-plugin/tests/scrutinee_temp_split_1386.rs"),
        &[
            (
                "(temporary)@b17_p4@L68-70:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b17_p4@L68-70:branch_line:full_privilege_uninit#2",
                Part,
            ),
            (
                "(temporary)@b24_p11@L132-134:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b24_p11@L132-134:branch_line:full_privilege_uninit#2",
                Part,
            ),
            (
                "(temporary)@b24_p11@L132-134:branch_line:full_privilege_uninit#3",
                Part,
            ),
            (
                "(temporary)@b24_p11@L128-131:line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b24_p11@L133-134:line:full_privilege_uninit",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_scrutinee_temp_taken_1367() {
    intervals(
        "scrutinee_temp_taken_1367",
        include_str!("../../../rustviz-plugin/tests/scrutinee_temp_taken_1367.rs"),
        &[
            (
                "(temporary)@b14_p5@L54-56:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b14_p5@L54-56:branch_line:full_privilege_uninit#2",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_v13b_f07min_m4() {
    intervals(
        "v13b_f07min_m4",
        include_str!("../../../rustviz-plugin/tests/shapes/v13b_f07min_m4.rs"),
        &[("(temporary)@L5-6:branch_line:full_privilege_uninit", Part)],
    );
}

#[test]
fn denied_temporary_let_else_update_matched_field() {
    intervals(
        "temporary_let_else_update_matched_field",
        include_str!("../../../rustviz-plugin/tests/temporary_let_else_update_matched_field.rs"),
        &[
            (
                "(temporary_7)@L82-84:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary_7)@L82-84:branch_line:full_privilege_uninit#2",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_try_in_tuple_scrutinee_arm() {
    intervals(
        "try_in_tuple_scrutinee_arm",
        include_str!("../../../rustviz-plugin/tests/try_in_tuple_scrutinee_arm.rs"),
        &[(
            "(temporary)@b4_p1@L18-19:branch_line:full_privilege_uninit",
            Part,
        )],
    );
}

#[test]
fn denied_tuple_scrutinee_call_temp_942() {
    intervals(
        "tuple_scrutinee_call_temp_942",
        include_str!("../../../rustviz-plugin/tests/tuple_scrutinee_call_temp_942.rs"),
        &[
            ("(temporary)@L7-9:branch_line:full_privilege_uninit", Part),
            (
                "(temporary_3)@L14-15:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary_7)@L23-24:branch_line:full_privilege_uninit",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_tuple_scrutinee_drops() {
    intervals(
        "tuple_scrutinee_drops",
        include_str!("../../../rustviz-plugin/tests/tuple_scrutinee_drops.rs"),
        &[
            (
                "(temporary)@b9_p1@L16-18:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary_2)@L32-34:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary_2)@L32-34:branch_line:full_privilege_uninit#2",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_tuple_scrutinee_exit_drops() {
    intervals(
        "tuple_scrutinee_exit_drops",
        include_str!("../../../rustviz-plugin/tests/tuple_scrutinee_exit_drops.rs"),
        &[
            (
                "(temporary)@b4_p1@L21-22:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b4_p1@L21-22:branch_line:full_privilege_uninit#2",
                Part,
            ),
            (
                "(temporary)@b5_p2@L26-27:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b5_p2@L31-32:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b5_p2@L31-32:branch_line:full_privilege_uninit#2",
                Part,
            ),
            (
                "(temporary)@b6_p3@L38-39:branch_line:full_privilege_uninit",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_tuple_scrutinee_nested() {
    intervals(
        "tuple_scrutinee_nested",
        include_str!("../../../rustviz-plugin/tests/tuple_scrutinee_nested.rs"),
        &[
            ("(temporary)@b3_p0@L6-7:line:full_privilege_uninit", Part),
            (
                "(temporary)@b4_p1@L14-16:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b4_p1@L14-16:branch_line:full_privilege_uninit#2",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_tuple_scrutinee_part_columns() {
    intervals(
        "tuple_scrutinee_part_columns",
        include_str!("../../../rustviz-plugin/tests/tuple_scrutinee_part_columns.rs"),
        &[
            ("(temporary)@b7_p1@L18-19:line:full_privilege_uninit", Part),
            ("(temporary)@b8_p2@L26-27:line:full_privilege_uninit", Part),
            ("(temporary)@b9_p3@L33-34:line:full_privilege_uninit", Part),
            ("(temporary)@b9_p3@L34-35:line:full_privilege_uninit", Part),
        ],
    );
}

#[test]
fn denied_tuple_scrutinee_ref() {
    intervals(
        "tuple_scrutinee_ref",
        include_str!("../../../rustviz-plugin/tests/tuple_scrutinee_ref.rs"),
        &[
            (
                "(temporary_2)@L13-14:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary_2)@L13-14:branch_line:full_privilege_uninit#2",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_tuple_scrutinee_ref_1363() {
    intervals(
        "tuple_scrutinee_ref_1363",
        include_str!("../../../rustviz-plugin/tests/tuple_scrutinee_ref_1363.rs"),
        &[
            (
                "(temporary)@b6_p1@L19-20:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary)@b6_p1@L19-20:branch_line:full_privilege_uninit#2",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_tuple_scrutinee_var_field_977() {
    intervals(
        "tuple_scrutinee_var_field_977",
        include_str!("../../../rustviz-plugin/tests/tuple_scrutinee_var_field_977.rs"),
        &[
            ("(temporary)@L13-15:branch_line:full_privilege_uninit", Part),
            (
                "(temporary_2)@L21-22:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary_4)@L31-33:branch_line:full_privilege_uninit",
                Part,
            ),
            (
                "(temporary_4)@L31-33:branch_line:full_privilege_uninit#2",
                Part,
            ),
        ],
    );
}

#[test]
fn denied_wt1_destructuring_lets() {
    intervals(
        "wt1_destructuring_lets",
        include_str!("../../../rustviz-plugin/tests/wt1_destructuring_lets.rs"),
        &[
            ("a@b7_p0@L14-15:line:full_privilege_uninit", Binding),
            ("x@L21-23:line:full_privilege_uninit", Binding),
            ("x@L23-24:line:full_privilege_uninit", Binding),
        ],
    );
}

fn exhausted(doc: &Document<'_>, id: &str) {
    let n = mark(doc, id);
    words(doc, id, |s| {
        !s.trim().is_empty() && (s.contains("mov") || s.contains("use"))
    });
    let mut count = 0;
    for e in doc.descendants().filter(|e| e.has_tag_name("line")) {
        if n == e
            || e.parent() == Some(n)
            || e.ancestors()
                .find_map(|p| p.attribute("data-rv-id"))
                .and_then(|s| s.strip_prefix(id))
                .is_some_and(|v| matches!(v, "/line" | "/side1" | "/side2"))
        {
            assert!(e.attribute("style").unwrap().contains("4 4"), "{id}");
            count += 1;
        }
    }
    assert!(count == 1 || count == 2, "{id}");
}

#[test]
fn exhausted_box_rebox_branch_1220() {
    draw(
        "exhausted_box_rebox_branch_1220",
        include_str!("../../../rustviz-plugin/tests/box_rebox_branch_1220.rs"),
        |doc| {
            for id in [
                "g@L35-36:branch_line:full_privilege_uninit",
                "g@L36-37:branch_line:full_privilege_uninit",
            ] {
                exhausted(doc, id);
            }
        },
    );
}

#[test]
fn exhausted_p4_array_branch() {
    draw(
        "exhausted_p4_array_branch",
        include_str!("../../../rustviz-plugin/tests/p4_array_branch.rs"),
        |doc| {
            for id in ["a@L6-8:branch_line:full_privilege_uninit"] {
                exhausted(doc, id);
            }
        },
    );
}

#[test]
fn exhausted_p4_box_join() {
    draw(
        "exhausted_p4_box_join",
        include_str!("../../../rustviz-plugin/tests/p4_box_join.rs"),
        |doc| {
            for id in ["b@b3_p0@L5-6:branch_line:full_privilege_uninit"] {
                exhausted(doc, id);
            }
        },
    );
}

#[test]
fn exhausted_list_continue_after_reinit() {
    draw(
        "exhausted_list_continue_after_reinit",
        r#"// combo: recursive_enum + continue_kw + reinit_field: moving an enum inside a loop before continue is valid only if re-initialized on every continuing path
enum Chain {
    Link(String, Box<Chain>),
    End,
}

fn count_nonempty(mut cur: Chain) -> usize {
    let mut n = 0;
    loop {
        match cur {
            Chain::Link(s, rest) if s.is_empty() => {
                cur = *rest;
                continue;
            }
            Chain::Link(_s, rest) => {
                n += 1;
                cur = *rest;
            }
            Chain::End => break,
        }
    }
    n
}

fn main() {
    let c = Chain::Link(String::new(), Box::new(Chain::End));
    let _ = count_nonempty(c);
}
"#,
        |doc| {
            for id in ["rest@L12-13:line:full_privilege_uninit"] {
                exhausted(doc, id);
            }
        },
    );
}

#[test]
fn exhausted_nested_box_enum_one_arm_move() {
    draw(
        "exhausted_nested_box_enum_one_arm_move",
        r#"// combo: nested_box + user_enum + arm_move: moving payload out of Box<Box<Token>> in only one match arm leaves a drop flag for the inner payload
enum Token {
    Ident(String),
    Number(i32),
}

fn take_ident(tok: Box<Box<Token>>, take: bool) -> usize {
    let mut len = 0;
    if take {
        match **tok {
            Token::Ident(name) => len = name.len(),
            Token::Number(n) => len = n as usize,
        }
    }
    len
}

fn main() {
    let b = Box::new(Box::new(Token::Ident(String::from("foo"))));
    let _ = take_ident(b, true);
}
"#,
        |doc| {
            for id in [
                "tok@L13-14:branch_line:full_privilege_uninit",
                "tok@L11-12:branch_line:full_privilege_uninit",
            ] {
                exhausted(doc, id);
            }
            // The Number pattern only copies an i32. Keep its arm readable.
            for side in ["/side1", "/side2"] {
                assert!(doc.descendants().any(|n| {
                    n.attribute("data-rv-id").is_some_and(|id| {
                        id.starts_with("tok@L11-12:branch_line:full_privilege")
                            && id.ends_with(side)
                    }) && n.has_tag_name("line")
                        && n.attribute("class")
                            .is_some_and(|s| s.split_whitespace().any(|t| t == "hollow"))
                        && !n.attribute("style").is_some_and(|s| s.contains("4 4"))
                        && [TEXT, BRIEF].iter().all(|&key| {
                            n.attribute(key).is_some_and(|s| {
                                s.contains("Token::Number(n)") && s.contains("tok owns its Box.")
                            })
                        })
                }));
            }
        },
    );
}

#[test]
fn exhausted_1804_rest_needs_no_drop_nested() {
    draw(
        "exhausted_1804_rest_needs_no_drop_nested",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1804_rest_needs_no_drop_nested.rs"),
        |doc| {
            for id in ["t@b6_p1@L11-12:line:full_privilege_uninit"] {
                exhausted(doc, id);
            }
        },
    );
}

fn entry(doc: &Document<'_>, starts: &[&str]) {
    for prefix in starts {
        for piece in ["", "#2"] {
            let id = format!("{prefix}:branch_line:full_privilege{piece}");
            words(doc, &id, |t| t.contains("whole") || t.contains("mov"));
            for side in ["/side1", "/side2"] {
                let n = mark(doc, &format!("{id}{side}"));
                assert_eq!(
                    n.attribute("style"),
                    Some("stroke-dasharray: none;"),
                    "{id}"
                );
                assert_eq!(
                    n.attribute("data-rv-mark"),
                    mark(doc, &id).attribute("data-rv-mark")
                );
                assert!(n.attribute("data-rv-mark").unwrap().contains("p=partly."));
            }
        }
    }
}

#[test]
fn box_if_keeps_other_field_to_the_move() {
    draw(
        "if_box",
        include_str!("../../../rustviz-plugin/tests/drop_exit_sites_1904.rs"),
        |doc| {
            entry(doc, &["p@b23_p0@L96-97"]);
        },
    );
}

#[test]
fn nested_partial_entry() {
    draw(
        "if_partial",
        include_str!(
            "../../../rustviz-plugin/tests/rv3_issues/1666_struct_last_field_moved_in_every_arm.rs"
        ),
        |doc| {
            entry(doc, &["o@L6-7", "o.p@L6-7"]);
        },
    );
}

#[test]
fn nested_partial_entry_in_method_group() {
    draw(
        "if_partial_known",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1666_struct_last_move_in_arms.rs"),
        |doc| {
            entry(doc, &["o@b9_p0@L9-10", "o@b9_p0.p@L9-10"]);
        },
    );
}

#[test]
fn mutable_iterator_uses_its_field_through_the_last_body_cut() {
    draw(
        "items_loan",
        include_str!("../../../rustviz-plugin/tests/field_borrow_through_ref_1073.rs"),
        |doc| {
            for id in [
                "self@b7_p0@L14-16:line:full_privilege",
                "self@b7_p0@L16-17:line:full_privilege",
            ] {
                words(doc, id, |s| {
                    s.contains("self.items") && s.contains("whole target")
                });
            }
            words(doc, "self@b7_p0@L17-18:line:full_privilege", |s| {
                !s.contains("whole target") && !s.contains("borrowed")
            });
        },
    );
}

#[test]
fn typed_upvar_disallows_borrowing_the_whole_referent() {
    draw(
        "captured_n",
        include_str!("../../../rustviz-plugin/tests/closure_field_capture_through_ref_1093.rs"),
        |doc| {
            for id in [
                "self@b10_p1@L26-30:line:full_privilege",
                "self@b10_p1@L30-31:line:full_privilege",
            ] {
                words(doc, id, |s| {
                    s.contains("self.n") && s.contains("self.items") && s.contains("whole target")
                });
            }
        },
    );
}

#[test]
fn direct_replacement_has_one_owner_and_a_separate_mutable_holder() {
    draw(
        "assigned_owner",
        include_str!("../../../rustviz-plugin/tests/write_after_reborrow_1516.rs"),
        |doc| {
            notch(doc, "s@b6_p0@L17:dot:write_through_ref", true);
            notch(
                doc,
                "m@b6_p1@L17:dot:static_reacquire+acquire+write_through_ref",
                false,
            );
            notch(doc, "n@L25:dot:write_through_ref", false);
            let owner = mark(doc, "s@b6_p0@L17:dot:write_through_ref");
            assert_eq!(
                owner.attribute(TEXT),
                Some("This writes a new value to s through m.")
            );
            assert_eq!(owner.attribute(BRIEF), Some("s is updated through m."));
        },
    );
}

#[test]
fn break_condition_on_the_drop_names_both_tests() {
    draw(
        "break_condition",
        r#"fn run(a: bool, b: bool, mut v: Vec<Option<String>>) {
    while let Some(x) = v.pop() {
        let seen = &x; let _ = seen;
        if a && b { break; }
        v.push(x); break;
    }
    drop(v);
}
"#,
        |doc| {
            let id = "x@L4:dot:exit_path_drop+break_jump";
            words(doc, id, |s| {
                s.starts_with("When matching Some and a is true and b is true, ")
                    && s.contains("drop")
                    && s.contains('x')
            });
        },
    );
}

#[test]
fn repeated_receiver_tests_name_the_later_branch() {
    draw(
        "repeated_tests",
        include_str!(
            "../../../rustviz-plugin/tests/geometry_1907/rv3_1907_1127_36_arrow_along_leg.rs"
        ),
        |doc| {
            words(doc, "s2>vr@L9:arrow:static_borrow", |s| {
                s.starts_with("In the else-if branch, ")
                    && !s.contains("vr.is_empty() is false and vr.is_empty() is true")
                    && s.contains("as_str")
                    && s.contains("s2")
            });
        },
    );
}

#[test]
fn guard_miss_is_separate_from_the_normal_end_of_the_arm() {
    let source = r#"fn run(a: bool, b: bool, slot: Option<Box<String>>) {
    match slot {
        Some(ref x) if !b => {
            let value = x; drop(value);
        }
        rest => drop(rest),
    }
}
"#;
    draw("guard_split", source, |doc| {
        words(doc, "x@L5:dot:ref_go_out_of_scope", |s| {
            s.contains("If the guard fails on L3, ")
                && s.contains("scope")
                && !s.contains("b is true")
        });
    });
}

#[test]
fn two_early_exits_only_the_second_owns_the_written_field() {
    draw(
        "two_exits",
        include_str!(
            "../../../rustviz-plugin/tests/known_bugs/1761_try_field_and_whole_assignment.rs"
        ),
        |doc| {
            words(doc, "pair@L15:dot:exit_path_drop", |s| {
                s.contains("a?")
                    && s.contains("pair.a")
                    && s.contains("pair.b")
                    && s.contains("succeeds")
            });
            words(
                doc,
                "pair.a@L15:dot:acquire+exit_path_scope_end+exit_path_drop",
                |s| s.contains("a?") && s.contains("pair.a"),
            );
        },
    );
}

#[test]
fn closure_keeps_its_type_and_names_the_conflicting_print() {
    let id = "inc@L5-7:line:full_privilege";
    draw(
        "inc_print",
        include_str!("../../../rustviz-plugin/tests/book/c13_03_fnmut_counter.rs"),
        |doc| {
            let rail = mark(doc, id);
            let short = "inc holds a closure. You can’t use inc after println! on L6.";
            let why = "That would keep count mutably borrowed across the call.";
            assert_eq!(rail.attribute(BRIEF), Some(short));
            assert_eq!(rail.attribute(TEXT).unwrap(), format!("{short} {why}"));
            assert_eq!(
                rail.attribute("style").unwrap(),
                "opacity: 1.0; stroke-dasharray: 30 4 4 4 4 4 4 4 4 4;"
            );
        },
    );
}

#[test]
fn new_receiver_conflicts_before_the_later_print() {
    draw(
        "borrow_before_print",
        include_str!("../../../rustviz-plugin/tests/iter_mut_holder_1399.rs"),
        |doc| {
            let id = "it7@L82-88:line:full_privilege";
            let rail = mark(doc, id);
            words(doc, id, |s| {
                s.contains("it7 owns its Peekable.")
                    && s.contains("You can’t use it7 after the mutable borrow of refs on L84.")
                    && !s.contains("println!")
            });
            assert_eq!(
                rail.attribute(TEXT),
                Some("it7 owns its Peekable. You can’t use it7 after the mutable borrow of refs on L84. That would keep refs mutably borrowed across that borrow.")
            );
            assert!(rail
                .attribute("style")
                .unwrap()
                .contains("stroke-dasharray: 90 4 4"));
            blocked(
                doc,
                "it8@L85-88:line:full_privilege",
                "You can’t use it8 after println! on L87.",
                "refs mutably borrowed",
            );
        },
    );
}
