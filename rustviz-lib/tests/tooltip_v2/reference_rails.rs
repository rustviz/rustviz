//! The bracket and rail are about *r. Binding mutation is independent.
use super::{brief_conditions::edit, render_source, Document};

fn check(src: &str, key: &str, solid: &[&str], hollow: &[&str]) {
    check_all(src, key, solid, hollow, &[]);
}

/// `lent`: rustc refuses even a read of the whole target there. The dots go
/// down the middle, over all of the stroke or over the part that is lent.
fn check_all(src: &str, key: &str, solid: &[&str], hollow: &[&str], lent: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render_source(dir.path(), key, src, false);
    let doc = Document::parse(&panel).unwrap();
    for (names, exclusive) in [(solid, true), (hollow, false), (lent, false)] {
        for &name in names {
            let n = doc
                .descendants()
                .find(|n| n.attribute("data-rv-id") == Some(name))
                .unwrap_or_else(|| panic!("{name}"));
            let poly = n.descendants().find(|z| z.has_tag_name("polygon")).unwrap();
            let points = poly
                .attribute("points")
                .unwrap()
                .split_ascii_whitespace()
                .map(|p| {
                    let (x, y) = p.split_once(',').unwrap();
                    (x.parse::<f64>().unwrap(), y.parse::<f64>().unwrap())
                })
                .collect::<Vec<_>>();
            assert_eq!(points.len(), 4);
            let center = |a: usize, b: usize| {
                (
                    (points[a].0 + points[b].0) / 2.,
                    (points[a].1 + points[b].1) / 2.,
                )
            };
            let (x, y) = center(0, 3);
            let (u, v) = center(1, 2);
            let lines = doc
                .descendants()
                .filter(|z| {
                    z.has_tag_name("line")
                        && z.attribute("data-hash") == poly.attribute("data-hash")
                })
                .collect::<Vec<_>>();
            let count = lines
                .iter()
                .filter(|z| {
                    let near = |key, expected: f64| {
                        z.attribute(key)
                            .and_then(|v| v.parse::<f64>().ok())
                            .is_some_and(|q| (q - expected).abs() < 1e-6)
                    };
                    z.attribute("class")
                        .is_some_and(|c| c.split_ascii_whitespace().any(|s| s == "solid"))
                        && near("x1", x)
                        && near("x2", u)
                        && near("y1", y)
                        && near("y2", v)
                        && z.attribute("style").is_some_and(|s| {
                            s.contains("stroke-dasharray: none;") && !s.contains("transparent")
                        })
                })
                .count();
            let sides = lines
                .iter()
                .filter(|z| {
                    (z.ancestors().any(|a| a == n)
                        || z.attribute("data-rv-id").is_some_and(|k| {
                            k.strip_prefix(name).is_some_and(|s| s.starts_with("/side"))
                        }))
                        && z.attribute("class").is_some_and(|s| s.contains("hollow"))
                        && z.attribute("style")
                            .is_some_and(|s| !s.contains("transparent"))
                })
                .count();
            if lent.contains(&name) {
                let dots = lines.iter().filter(|z| {
                    let at = |key| z.attribute(key).and_then(|v| v.parse::<f64>().ok()).unwrap();
                    z.attribute("class") == Some("lent") && z.ancestors().any(|a| Some(a) == n.parent())
                        && at("y1") >= y - 1e-6 && at("y2") <= v + 1e-6 && (at("x1") - x).abs() < 30.
                });
                assert!((count, sides) == (0, 0) && dots.count() > 0, "{name}");
                continue;
            }
            assert_eq!(
                (count, sides),
                if exclusive { (1, 0) } else { (0, 2) },
                "{name}"
            );
        }
    }
}

#[test]
fn iterator_loan_prevents_the_whole_reborrow_only_inside_the_loop() {
    let src = include_str!("../../../rustviz-plugin/tests/adapter_loops_on_mut_1066.rs");
    edit(
        src,
        "self.n += 1;",
        "let _ = &mut *self; self.n += 1;",
        None,
    );
    edit(
        src,
        "*x += *y;\n        }\n        self.n",
        "let _ = &mut *self; *x += *y;\n        }\n        self.n",
        Some("E0499"),
    );
    edit(
        src,
        "*x += *y;\n        }\n        self.n",
        "let _w = &*self; *x += *y;\n        }\n        self.n",
        Some("E0502"),
    );
    check_all(
        src,
        "loop_hold",
        &[
            "self@b8_p0@L7-8:line:full_privilege",
            "self@b8_p0@L10-11:line:full_privilege",
            "x@b8_p0@L8-9:line:full_privilege",
        ],
        &[],
        &["self@b8_p0@L8-10:line:revoked_privilege"],
    );
}

#[test]
fn the_field_stores_an_exclusive_reference_in_an_immutable_holder() {
    let src = include_str!("../../../rustviz-plugin/tests/downgrade_ends_1414.rs");
    edit(
        src,
        "HolderMut { r: &mut s, n: 1 };",
        "HolderMut { r: &mut s, n: 1 }; h.r.push_str(\"!\");",
        None,
    );
    check(
        src,
        "field_slot",
        &["h@b15_p1.r@L32-33:line:full_privilege"],
        &[],
    );
}

#[test]
fn a_header_can_forbid_reassignment_while_the_pointee_can_change() {
    let src = include_str!("../../../rustviz-plugin/tests/p4_reference_segments.rs");
    let at = "fn sibling_live(r: &mut Pair, flag: bool) {";
    edit(src, at, &format!("{at} r = r;"), Some("E0384"));
    edit(src, at, &format!("{at} r.left += 1;"), None);
    check(
        src,
        "fork_hold",
        &[
            "r@b38_p12@L153-154:line:full_privilege",
            "r@b38_p12@L154-155:line:full_privilege",
            "r@b38_p12@L155-156:branch_line:full_privilege",
            "r@b38_p12@L155-156:branch_line:full_privilege#2",
        ],
        &[],
    );
}

#[test]
fn shadow_and_early_delivery_have_separate_scopes() {
    let src = r#"fn f<'a>(a: &'a mut String, b: &'a mut String, choose: bool) -> &'a mut String {
    let r = if choose {
        let r = &mut *a;
        r
    } else {
        let r = &mut *b;
        r
    };
    r
}
"#;
    edit(src, "    };\n    r", "    };\n    r.clear(); r", None);
    edit(
        src,
        "let r = &mut *b;",
        "r.clear(); let r = &mut *b;",
        Some("E0425"),
    );
    check(
        src,
        "ref_shadow",
        &[
            "r@b3_p0@L8-9:line:full_privilege",
            "r@b3_p1@L3-4:line:full_privilege",
            "r@b3_p1@L6-7:line:full_privilege",
        ],
        &[],
    );
}

#[test]
fn a_mutable_iterator_item_survives_the_bypass() {
    let src = r#"fn run(a: bool, b: bool, mut v: Box<[String]>) {
    for x in &mut *v {
        if !b {
            x.truncate(1);
            continue;
        }
        x.push('c');
    }
    drop(v);
}
"#;
    edit(src, "if !b", "x.clear(); if !b", None);
    edit(src, "x.push", "let _ = &mut *x; x.push", None);
    check(
        src,
        "iter_binding",
        &[
            "x@L2-3:line:full_privilege",
            "x@L3-4:branch_line:full_privilege",
            "x@L3-4:branch_line:full_privilege#2",
            "x@L6-7:line:full_privilege",
        ],
        &[],
    );
}

#[test]
fn the_returned_borrow_lasts_until_the_end_of_the_tail() {
    let src =
        include_str!("../../../rustviz-plugin/tests/rtfix1_rt13_mut_self_returning_shared_ref.rs");
    edit(src, "&self.value", "let _ = &mut *self; &self.value", None);
    edit(
        src,
        "&self.value",
        "let s=&self.value; let _=&mut *self; s",
        Some("E0502"),
    );
    check(
        src,
        "ref_return",
        &["self@L8-9:line:full_privilege"],
        &["self@L9-10:line:full_privilege"],
    );
}

#[test]
fn one_handle_can_have_different_permissions_on_the_returning_diagonal() {
    let src = include_str!("../../../rustviz-plugin/tests/cursor_nested_option_box_2023.rs");
    edit(
        src,
        "l.val += 1;",
        "let _=&mut *n; l.val += 1;",
        Some("E0499"),
    );
    edit(src, "l.val += 1;", "let _w = &*n; l.val += 1;", Some("E0502"));
    edit(src, "l.val += 1;", "l.val += 1; let _=&mut *n;", None);
    check_all(
        src,
        "ref_leaf",
        &["n@L8-10:branch_line:full_privilege#3"],
        &[],
        &[
            "n@L8-10:branch_line:full_privilege",
            "n@L11-12:line:revoked_privilege",
        ],
    );
    // The vertical piece straddles the last use of l. The existing hit
    // polygon covers both sides of the cut. Verify the two actual sides
    // above the write and exclusive access below it on that same column.
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render_source(dir.path(), "ref_leaf_cut", src, false);
    let doc = Document::parse(&panel).unwrap();
    let hit = doc.descendants().find(|n| {
        n.attribute("data-rv-id") == Some("n@L8-10:branch_line:full_privilege#2")
    }).unwrap();
    assert_eq!(hit.attribute("data-rv-leg"), Some("19.0"));
    assert_eq!(hit.attribute("points"), Some("318.25,285 318.25,325 321.75,325 321.75,285"));
    let hash = hit.attribute("data-hash").unwrap();
    let mut ink = Vec::new();
    for n in doc.descendants().filter(|n| n.has_tag_name("line") && n.attribute("data-hash") == Some(hash)) {
        let pos = |key| n.attribute(key).unwrap().parse::<f64>().unwrap();
        if n.attribute("x1").is_none() || pos("x1") != pos("x2") || !(318.25..=321.75).contains(&pos("x1"))
            || pos("y1") >= 325. || pos("y2") <= 285. { continue; }
        let style = n.attribute("style").unwrap_or_default();
        if style.contains("transparent") { continue; }
        assert!(n.attribute("class") == Some("lent") || style.contains("stroke-dasharray: none"));
        ink.push((pos("x1"), pos("y1"), pos("y2"), n.attribute("class").unwrap()));
    }
    ink.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(ink, vec![
        (320., 285., 305., "lent"),
        (320., 305., 325., "solid"),
    ]);
}

#[test]
fn reservation_covers_the_end_of_the_argument_as_well_as_its_start() {
    let src = include_str!("../../../rustviz-plugin/tests/p4_reference_segments.rs");
    edit(
        src,
        "r.items.len()",
        "{ let n = r.items.len(); let _ = &mut *r; n }",
        Some("E0499"),
    );
    edit(
        src,
        "    );\n    r.other += 1;",
        "    );\n    let _ = &mut *r; r.other += 1;",
        None,
    );
    check(
        src,
        "ref_reserved",
        &[
            "r@b28_p7@L90-91:line:full_privilege",
            "r@b28_p7@L93-94:line:full_privilege",
        ],
        &[
            "r@b28_p7@L91-92:line:full_privilege",
            "r@b28_p7@L92-93:line:full_privilege",
        ],
    );
}

#[test]
fn the_chain_input_reaches_both_approaches_but_cannot_pass_its_move() {
    let src =
        include_str!("../../../rustviz-plugin/tests/edition2024/chain_block_moves_ref_1262.rs");
    let start="if let Some(x) = o && { let wr = r; take(wr); true } && x > 5 {\n        println!(\"y\");\n    }\n}";
    edit(
        src,
        start,
        &start.replace("let wr", "r.clear(); let wr"),
        None,
    );
    edit(
        src,
        start,
        &start.replace("take(wr);", "take(wr); r.clear();"),
        Some("E0382"),
    );
    check(
        src,
        "ref_chain",
        &[
            "r@b4_p0@L12:branch_line:full_privilege",
            "r@b4_p0@L12:branch_line:full_privilege#2",
        ],
        &[],
    );
}

#[test]
fn a_return_in_the_other_arm_does_not_own_this_lane() {
    let src = r#"enum Buffer { Text(String), Empty }
impl Buffer {
    fn as_text(&mut self) -> &str {
        match self {
            Buffer::Text(s) => s.as_str(),
            Buffer::Empty => unreachable!(),
        }
    }
}
"#;
    edit(
        src,
        "Buffer::Empty => unreachable!()",
        "Buffer::Empty => {let _=&mut *self; unreachable!()}",
        None,
    );
    edit(
        src,
        "Buffer::Text(s) => s.as_str()",
        "Buffer::Text(s) => {let _=&mut *self; s.as_str()}",
        Some("E0499"),
    );
    check(
        src,
        "ref_empty",
        &["self@L5-6:branch_line:full_privilege"],
        &[],
    );
}
