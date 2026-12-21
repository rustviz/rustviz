//! Probe whole-place and field access separately, then inspect the literal SVG.
use super::{brief_conditions::edit, render_source, Document};

fn check(src: &str, name: &str, dashed: &[&str], hollow: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render_source(dir.path(), name, src, false);
    let doc = Document::parse(&panel).unwrap();
    for &key in dashed {
        let mut nodes = doc
            .descendants()
            .filter(|z| z.attribute("data-rv-id") == Some(key));
        let n = nodes.next().unwrap_or_else(|| panic!("no {key}"));
        assert!(nodes.next().is_none());
        assert_eq!(n.attribute("data-rv-state"), Some("full_privilege_uninit"));
        let lines = doc
            .descendants()
            .filter(|z| {
                z.has_tag_name("line")
                    && z.ancestors().any(|v| {
                        v == n
                            || v.attribute("data-rv-id")
                                .and_then(|s| s.strip_prefix(key))
                                .is_some_and(|t| matches!(t, "/side1" | "/side2" | "/line"))
                    })
            })
            .collect::<Vec<_>>();
        assert!(!lines.is_empty(), "{key}");
        for v in lines {
            assert!(
                v.attribute("style")
                    .unwrap()
                    .contains("stroke-dasharray: 4 4;"),
                "{key}"
            );
            let group = v.parent().unwrap();
            if matches!(group.attribute("data-rv-part"), Some("side1" | "side2")) {
                assert_eq!(group.attribute("class"), Some("hollow tooltip-trigger"));
                assert_eq!(group.attribute("style"), Some("stroke-dasharray: 4 4;"));
                assert!(v
                    .attribute("style")
                    .unwrap()
                    .contains("pointer-events:none"));
                let point = |a| v.attribute(a).unwrap().parse::<f64>().unwrap();
                for k in ["x1", "y1", "x2", "y2"] {
                    assert_eq!(
                        group.attribute(k).unwrap().parse::<f64>().unwrap(),
                        point(k)
                    );
                }
                let hit = v.next_sibling_element().unwrap();
                assert!(hit.has_tag_name("path"));
                assert!(hit
                    .attribute("style")
                    .unwrap()
                    .contains("stroke-dasharray:none;pointer-events:stroke"));
                assert_eq!(
                    hit.attribute("d").unwrap(),
                    format!(
                        "M {} {} L {} {}",
                        point("x1"),
                        point("y1"),
                        point("x2"),
                        point("y2")
                    )
                );
                assert_eq!(group.children().filter(|z| z.is_element()).count(), 2);
                assert_eq!(
                    group
                        .descendants()
                        .filter(|z| z.has_attribute("data-rv-id"))
                        .count(),
                    1
                );
            }
        }
    }
    for &key in hollow {
        let n = doc
            .descendants()
            .find(|z| z.attribute("data-rv-id") == Some(key))
            .unwrap_or_else(|| panic!("no {key}"));
        let pos =
            |v: roxmltree::Node<'_, '_>, key| v.attribute(key).unwrap().parse::<f64>().unwrap();
        let (x, y, bottom) = if n.has_tag_name("g") {
            let z = n.first_element_child().unwrap();
            (pos(z, "x1") + 1.75, pos(z, "y1"), pos(z, "y2"))
        } else {
            assert_eq!(n.attribute("class"), Some("tooltip-trigger"), "{key}");
            assert!(n.attribute("style").unwrap().contains("stroke:transparent"));
            (pos(n, "x1"), pos(n, "y1"), pos(n, "y2"))
        };
        for u in [x - 1.75, x + 1.75] {
            let count = doc
                .descendants()
                .filter(|z| {
                    z.has_tag_name("line")
                        && z.attribute("class") == Some("hollow")
                        && z.attribute("data-hash") == n.attribute("data-hash")
                        && pos(*z, "x1") == u
                        && pos(*z, "x2") == u
                        && pos(*z, "y1") == y
                        && pos(*z, "y2") == bottom
                        && z.attribute("style")
                            .unwrap()
                            .contains("stroke-dasharray: none;")
                })
                .count();
            assert_eq!(count, 1, "{key} at {u}");
        }
    }
}

#[test]
fn possible_first_and_definite_second_moves_leave_no_readable_field() {
    let src = r#"fn run(a: bool, b: bool, x: Option<Result<String,String>>, y: Option<Result<String,String>>) -> Option<Result<String,String>> {
    let pair = (x?, y?);
    if !b {
        let mut slot = Some(pair.0); drop(slot.take());
    }
    Some(pair.1)
}
"#;
    edit(src, "Some(pair.1)", "let _ = &pair.1; Some(pair.1)", None);
    for name in ["pair", "pair.0", "pair.1"] {
        edit(
            src,
            "Some(pair.1)",
            &format!("let result=Some(pair.1); let _=&{name}; result"),
            Some("E0382"),
        );
    }
    check(
        src,
        "partial_answer",
        &["pair@L6-7:line:full_privilege_uninit"],
        &[],
    );
}

#[test]
fn mutually_exclusive_moves_deny_a_fixed_read_on_the_join() {
    let src = r#"fn test(a: Option<(String,String)>, b: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? {
        if s.0.is_empty() { Some(s.1) } else { Some(s.0) }
    } else {
        None
    }
}
"#;
    let stmt = "if s.0.is_empty() { Some(s.1) } else { Some(s.0) }";
    for name in ["s", "s.0", "s.1"] {
        edit(
            src,
            stmt,
            &format!("let result={stmt}; let _=&{name}; result"),
            Some("E0382"),
        );
    }
    check(
        src,
        "partial_exclusive",
        &["s@L3-4:line:full_privilege_uninit"],
        &[],
    );
}

#[test]
fn a_repaired_sibling_does_not_restore_the_whole() {
    let src = include_str!("../../../rustviz-plugin/tests/rv3_segment_qualifiers.rs");
    let stmt = "pair.1 = String::new();";
    edit(src, stmt, &format!("let _=&pair.1; {stmt}"), Some("E0382"));
    edit(src, stmt, &format!("{stmt} let _=&pair.1;"), None);
    edit(src, stmt, &format!("{stmt} let _=&pair;"), Some("E0382"));
    check(
        src,
        "partial_repair",
        &["pair@b7_p1@L14-16:line:full_privilege_uninit"],
        &[
            "pair@b7_p1@L16-17:line:full_privilege",
            "pair@b6_p0@L7-8:line:full_privilege",
        ],
    );
}

#[test]
fn remaining_destructor_does_not_imply_field_access() {
    let src = include_str!("../../../rustviz-plugin/tests/fields_maybe_all_moved_1583.rs");
    let end = "drop(z.a);\n    }\n}";
    for name in ["z", "z.a", "z.b"] {
        edit(
            src,
            end,
            &format!("drop(z.a);\n    }}\n let _=&{name}; }}"),
            Some("E0382"),
        );
    }
    check(
        src,
        "partial_arm",
        &[
            "z@L63-64:branch_line:full_privilege_uninit",
            "z@L63-64:branch_line:full_privilege_uninit#2",
            "z@L64-65:line:full_privilege_uninit",
        ],
        &[],
    );
}

#[test]
fn an_empty_box_still_owns_its_allocation() {
    let src = include_str!("../../../rustviz-plugin/tests/box_zst_drop_1608.rs");
    let end = "let _t = *b;\n    }\n}";
    edit(
        src,
        end,
        "let _t = *b;\n    }\n let _ = &b; }",
        Some("E0382"),
    );
    check(
        src,
        "partial_zst",
        &[
            "b@L9-10:branch_line:full_privilege_uninit",
            "b@L10-11:line:full_privilege_uninit",
            "old@L15-16:line:full_privilege_uninit",
        ],
        &[],
    );
}

#[test]
fn whole_payload_move_and_a_sibling_read_have_different_permissions() {
    let src = include_str!("../../../rustviz-plugin/tests/box_payload_whole_move_898.rs");
    edit(
        src,
        "(s, 0) => println!(\"{}\", s),\n        x =>",
        "(s, 0) => {let _=&b1.1; println!(\"{}\", s)},\n        x =>",
        None,
    );
    edit(src, "let b2 =", "let _=&b1.1; let b2 =", Some("E0382"));
    check(
        src,
        "partial_box",
        &[
            "b1@L13-14:branch_line:full_privilege_uninit",
            "b1@L14-17:line:full_privilege_uninit",
        ],
        &[],
    );
}
