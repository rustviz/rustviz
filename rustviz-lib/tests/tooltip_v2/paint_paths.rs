//! Check both the physical lines and the text reached on them.
use super::{
    replay,
    review_paths::{at, inspect},
};

#[test]
fn two_tests_of_the_same_immutable_argument() {
    // Both switches copy argument _1. Only two true edges lead here.
    inspect(
        "repeat_operand",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1569_nested_return_other_arm.rs"),
        |doc| {
            for target in ["vr@L6:dot:exit_path_drop", "s@L6:dot:owner_go_out_of_scope"] {
                let dot = at(doc, target);
                for key in [replay::TEXT, replay::BRIEF] {
                    let value = dot.attribute(key).unwrap();
                    assert!(value.starts_with("When c is true, "), "{value}");
                    assert_eq!(value.matches("c is true").count(), 1);
                }
            }
        },
    );
}

#[test]
fn repointing_through_a_slot_names_the_original_reborrow() {
    // The preceding assignment borrowed **slot into kept. The write
    // changes *slot but *kept is still usable on the next line.
    inspect(
        "repoint_slot",
        include_str!("../../../rustviz-plugin/tests/rv3_write_targets.rs"),
        |doc| {
            let dot = at(
                doc,
                "slot@L37:dot:last_use+acquire+mutable_reacquire+hold_end+write_through_ref",
            );
            let text = dot.attribute(replay::TEXT).unwrap();
            assert!(text.contains("Reassigning *slot ends tracking of the reborrow through *slot from L36. Its lifetime continues."),"{text}");
            assert!(dot.attribute(replay::BRIEF).unwrap().contains(
                "Tracking ends for the mutable reborrow through *slot. Its lifetime continues."
            ));
        },
    );
}

#[test]
fn partial_temporary_retains_the_sibling_but_cannot_be_used_whole() {
    // Removing name moves a String. Using the whole result is E0382,
    // but the independently initialized tag is still dropped.
    inspect(
        "temporary_members",
        include_str!("../../../rustviz-plugin/tests/tuple_scrutinee_call_field_1350.rs"),
        |doc| {
            for rows in ["14-15", "15-16", "16-17"] {
                let group = at(
                    doc,
                    &format!("(temporary_4)@L{rows}:line:full_privilege_uninit"),
                );
                assert_eq!(
                    group.attribute("data-rv-state"),
                    Some("full_privilege_uninit")
                );
                let lines = group
                    .children()
                    .filter(|n| n.has_tag_name("line"))
                    .collect::<Vec<_>>();
                assert_eq!(lines.len(), 2);
                assert!(lines.iter().all(|n| n
                    .attribute("style")
                    .unwrap()
                    .contains("stroke-dasharray: 4 4;")));
                assert!(group
                    .attribute(replay::TEXT)
                    .unwrap()
                    .contains("You can’t use the whole temporary."));
                assert_eq!(
                    group.attribute(replay::BRIEF),
                    Some("This temporary’s name field moved out.")
                );
            }
        },
    );
}

#[test]
fn partial_temporary_keeps_the_branch_and_all_its_rails() {
    inspect(
        "temporary_branch",
        include_str!("../../../rustviz-plugin/tests/tuple_scrutinee_call_field_1350.rs"),
        |doc| {
            for suffix in ["", "#2", "#3"] {
                let key = format!("(temporary_2)@L10-12:branch_line:full_privilege_uninit{suffix}");
                let poly = at(doc, &key);
                for part in ["/side1", "/side2"] {
                    let rail = at(doc, &format!("{key}{part}"));
                    assert_eq!(rail.attribute("data-rv-leg"), poly.attribute("data-rv-leg"));
                    assert_eq!(rail.attribute("style"), Some("stroke-dasharray: 4 4;"));
                }
                assert!(poly
                    .attribute(replay::TEXT)
                    .unwrap()
                    .contains("You can’t use the whole temporary."));
                assert_eq!(
                    poly.attribute(replay::BRIEF),
                    Some("This temporary’s name field moved out.")
                );
            }
        },
    );
}

fn after_chain_move(tag: &str, tail: &str) {
    // s moved before either outcome of the if. Substituting s.len()
    // on the continuing path fails E0382. In contrast, the conditional
    // drop on a failed test happens before that move.
    let input = format!(
        "fn f(mut v: Vec<String>, c: bool) {{
    while let Some(s) = v.pop() && c && s.len() > 0 {{
        let x = s;
        if x.len() > 1 {{ break; }}
        {tail}
    }}
    v.clear();
}}
"
    );
    inspect(tag, &input, |doc| {
        for key in [replay::TEXT, replay::BRIEF] {
            // Nothing is left of s after the move: its scope ends say so on
            // one dot. The failed test's drop has its own line and dot.
            let end = at(doc, "s@L6:dot:owner_go_out_of_scope")
                .attribute(key)
                .unwrap();
            assert!(end.contains("L3") && !end.contains("drop"), "{end}");
            assert!(end.contains("break at L4") && end.replace("&gt;", ">").contains("x.len() > 1"), "{end}");
            let failed = at(doc, "s@L6:dot:owner_go_out_of_scope#2")
                .attribute(key)
                .unwrap();
            assert!(failed.starts_with("If the condition fails") && failed.contains("drop"), "{failed}");
            assert!(at(doc, "s@L3:dot:move")
                .attribute(key)
                .unwrap()
                .contains("move"));
            assert!(at(doc, "s@L2-3:line:full_privilege")
                .attribute(key)
                .is_some());
        }
        assert!(!doc.descendants().any(|n| n
            .attribute("data-rv-id")
            .is_some_and(|s| s.starts_with("s@L4-5:line:"))));
    });
}

#[test]
fn no_owner_rail_after_move_on_both_legs() {
    after_chain_move("held_across_condition", "v.push(x);");
}

#[test]
fn no_owner_rail_when_only_the_new_place_is_read() {
    after_chain_move("read_after_condition", "let _ = &x;");
}

#[test]
fn when_the_condition_is_the_last_statement() {
    inspect(
        "break_and_push",
        r#"fn f(mut v: Vec<String>, c: bool) {
    while let Some(s) = v.pop() && c && s.len() > 0 {
        let x = s;
        if x.len() > 1 { v.push(x); break; }
    }
    v.clear();
}
"#,
        |doc| {
            for key in [replay::TEXT, replay::BRIEF] {
                let end = at(doc, "s@L5:dot:owner_go_out_of_scope")
                    .attribute(key)
                    .unwrap();
                assert!(end.contains("L3") && !end.contains("drop"), "{end}");
                assert!(end.contains("break at L4") && end.replace("&gt;", ">").contains("x.len() > 1"), "{end}");
                let failed = at(doc, "s@L5:dot:owner_go_out_of_scope#2")
                    .attribute(key)
                    .unwrap();
                assert!(failed.starts_with("If the condition fails") && failed.contains("drop"), "{failed}");
            }
            assert!(!doc.descendants().any(|n| n
                .attribute("data-rv-id")
                .is_some_and(|s| s.starts_with("s@L4-5:line:"))));
        },
    );
}

fn check_assigned_bypass(tag: &str, input: &str, id: &str, place: &str, jump: &str, join: &str) {
    // On the edge that ran, the assignment dominates the jump.
    // A read at the merge still fails with E0381.
    inspect(tag, input, |doc| {
        for suffix in ["", "#2", "#3"] {
            let n = at(doc, &format!("{id}@L{jump}:line:full_privilege{suffix}"));
            assert_eq!(n.attribute("data-rv-jump"), Some("true"));
            assert_eq!(n.attribute(replay::TEXT).unwrap(),format!("On this path, {place} holds a String. At the join, Rust treats {place} as possibly unassigned. You can’t read it then."));
            assert_eq!(
                n.attribute(replay::BRIEF).unwrap(),
                format!("{place} holds a String on this path. At the join, no read of {place}.")
            );
            let rails = n
                .children()
                .filter(|q| q.has_tag_name("line"))
                .collect::<Vec<_>>();
            assert_eq!(rails.len(), 2);
            assert!(rails.iter().all(|q| q.attribute("class") == Some("hollow")
                && q.attribute("style")
                    .unwrap()
                    .contains("stroke-dasharray: none")));
        }
        let line = at(doc, &format!("{id}@L{join}:line:full_privilege_uninit"));
        for attr in [replay::TEXT, replay::BRIEF] {
            let clause = line.attribute(attr).unwrap();
            assert!(
                clause.contains("may have no value") && !clause.contains("holds a String"),
                "{clause}"
            );
        }
    })
}

#[test]
fn real_assignment_imaginary_else() {
    check_assigned_bypass(
        "actual_jump",
        include_str!("../../../rustviz-plugin/tests/dead_else_1873.rs"),
        "value",
        "value",
        "7-11",
        "11-13",
    );
}

#[test]
fn real_assignment_imaginary_else_if() {
    check_assigned_bypass(
        "actual_jump_if",
        include_str!("../../../rustviz-plugin/tests/edition2024/dead_else_review_1873.rs"),
        "saved@b17_p0",
        "saved",
        "91-93",
        "93-95",
    );
}

#[test]
fn real_assignment_and_inferred_type() {
    check_assigned_bypass(
        "actual_jump_deferred",
        include_str!("../../../rustviz-plugin/tests/rv3_segment_qualifiers.rs"),
        "value",
        "value",
        "30-32",
        "32-34",
    );
}

#[test]
fn a_changeable_field_has_one_solid_stroke_and_the_original_target() {
    for (path, source, ident, name, base) in [
        (
            "field_inc",
            include_str!(
                "../../../rustviz-plugin/tests/book/x03_free_fn_mut_ref_field_compound.rs"
            ),
            "c@b5_p0.n@L5-6:line:full_privilege",
            "c.n",
            "c",
        ),
        (
            "field_method",
            include_str!("../../../rustviz-plugin/tests/book/c5_06_method_mut_self.rs"),
            "self.n@L6-7:line:full_privilege",
            "self.n",
            "self",
        ),
    ] {
        inspect(path, source, |doc| {
            let mark = at(doc, ident);
            assert_eq!(
                mark.attribute(replay::TEXT),
                Some(format!("You can read and change {name} through {base} here.").as_str())
            );
            assert_eq!(
                mark.attribute(replay::BRIEF),
                Some(format!("Read or change {name} through {base}.").as_str())
            );
            let lines = mark
                .children()
                .filter(|n| n.has_tag_name("line"))
                .collect::<Vec<_>>();
            let [line] = lines.as_slice() else {
                panic!("invalid field paint {lines:?}")
            };
            assert_eq!(line.attribute("class"), Some("solid"));
            let x = line.attribute("x1").unwrap().parse::<f64>().unwrap();
            let y = line.attribute("y1").unwrap().parse::<f64>().unwrap();
            let z = line.attribute("y2").unwrap().parse::<f64>().unwrap();
            let poly = mark.children().find(|n| n.has_tag_name("polygon")).unwrap();
            assert_eq!(line.attribute("x1"), line.attribute("x2"));
            assert_eq!(line.attribute("data-hash"), poly.attribute("data-hash"));
            let points = poly
                .attribute("points")
                .unwrap()
                .split_whitespace()
                .map(|p| {
                    let (a, b) = p.split_once(',').unwrap();
                    (a.parse::<f64>().unwrap(), b.parse::<f64>().unwrap())
                })
                .collect::<Vec<_>>();
            assert_eq!(
                points,
                [(x - 1.75, y), (x - 1.75, z), (x + 1.75, z), (x + 1.75, y)]
            );
        });
    }
}

#[test]
fn projected_field_colour_tracks_the_borrowed_parameter_in_each_body() {
    let src = r#"struct Count { n: u32 }
fn touch(a: &mut Count, b: &Count) {
    a.n += b.n;
    println!("{}", b.n);
}
fn other(a: &mut Count) {
    a.n += 1;
}"#;
    let dir = tempfile::tempdir().unwrap();
    let (panels, _) = super::render_panels(dir.path(), "two_references", src, true);
    let doc = roxmltree::Document::parse(panels["timeline_panel"].as_str().unwrap()).unwrap();
    let code = roxmltree::Document::parse(panels["code_panel"].as_str().unwrap()).unwrap();
    let mut hashes = std::collections::BTreeSet::new();
    for (line, names) in [
        ("3", &["a.n", "b.n"][..]),
        ("4", &["b.n"][..]),
        ("7", &["a.n"][..]),
    ] {
        let row = code
            .descendants()
            .find(|n| {
                n.attribute("data-rv-kind") == Some("code_line")
                    && n.attribute("data-rv-line") == Some(line)
            })
            .unwrap();
        let fields = row
            .children()
            .filter(|n| n.is_element() && n.text() == Some("n"))
            .collect::<Vec<_>>();
        assert_eq!(fields.len(), names.len());
        for (token, name) in fields.iter().zip(names) {
            let hash = token.attribute("data-hash").unwrap();
            hashes.insert(hash);
            let title = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("header")
                        && n.attribute("data-hash") == Some(hash)
                })
                .unwrap();
            assert_eq!(
                title
                    .attribute("data-rv-label")
                    .or_else(|| title.attribute("data-rv-var")),
                Some(*name)
            );
            let root = token
                .prev_siblings()
                .find(|n| n.is_element() && n.text() == name.split('.').next())
                .unwrap();
            let parent = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("header")
                        && n.attribute("data-hash") == root.attribute("data-hash")
                })
                .unwrap();
            assert_eq!(
                title.attribute("data-rv-var"),
                Some(format!("{}.n", parent.attribute("data-rv-var").unwrap()).as_str())
            );
        }
    }
    assert_eq!(hashes.len(), 3);
}

fn line_paint(doc: &roxmltree::Document<'_>, ident: &str, paint: &str, words: &str, brief: &str) {
    let n = at(doc, ident);
    let lines = n
        .children()
        .filter(|e| e.has_tag_name("line"))
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), if paint == "hollow" { 2 } else { 1 });
    assert!(lines.iter().all(|n| n.attribute("class") == Some(paint)));
    assert!(n.children().any(|e| e.has_tag_name("path")
        && e.attribute("style")
            .unwrap()
            .contains("pointer-events:stroke")));
    assert_eq!(n.attribute(replay::TEXT), Some(words));
    assert_eq!(n.attribute(replay::BRIEF), Some(brief));
}

#[test]
fn the_shared_borrow_lasts_until_the_call_chain_returns() {
    inspect(
        "collect",
        include_str!(
            "../../../rustviz-plugin/tests/rv3_issues/1692_for_collect_through_shared_ref_b.rs"
        ),
        |doc| {
            for rows in ["4-5", "5-7"] {
                line_paint(doc,&format!("w@L{rows}:line:partial_privilege"),"hollow",
                "w is borrowed immutably. This borrow allows reads and calls through &amp;w. You can’t move w, assign to it or borrow it mutably.",
                "w is borrowed immutably. No move, assignment or mutable borrow.");
            }
            assert_eq!(
                at(doc, "w@L7:dot:static_reacquire").attribute(replay::TEXT),
                Some("The immutable borrow of w created for v ends when collect returns.")
            );
            assert!(at(doc, "w@L7-9:line:full_privilege").has_tag_name("line"));
        },
    );
}

#[test]
fn a_return_in_the_else_leaves_the_payload_borrow_on_success() {
    inspect(
        "continue_with_payload",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1581_letelse_ref_mut_then_if.rs"),
        |doc| {
            assert!(at(doc, "opt@L2-3:line:full_privilege").has_tag_name("line"));
            line_paint(doc,"opt@L3-4:line:revoked_privilege","lent",
            "While the mutable borrow of the String in opt lasts, you can’t use opt as a whole.",
            "During the String in opt’s mutable borrow, you can’t use opt as a whole.");
            assert_eq!(
                at(doc, "opt@L3:dot:exit_path_scope_end").attribute(replay::TEXT),
                Some("When Rust matches None, opt goes out of scope. None has no fields to drop.")
            );
            let empty = at(doc, "opt@L3:dot:exit_path_scope_end");
            assert!(empty.attribute(replay::BRIEF).unwrap().contains("None has no fields to drop."));
            assert!(!empty.descendants().any(|n| n.attribute("style").is_some_and(|s| s.contains("--rv-drop-notch"))));
            assert!(at(doc, "opt@L4-6:line:full_privilege").has_tag_name("line"));
        },
    );
}

#[test]
fn only_the_projected_field_loses_access_until_its_reborrow() {
    inspect(
        "field_to_caller",
        include_str!("../../../rustviz-plugin/tests/rv3_call_relationships.rs"),
        |doc| {
            // Lent from the borrow on L5 to the end, and nowhere above it.
            let field = |ident: &str| at(doc, &format!("pair@b3_p0.left@{ident}"));
            for ident in ["L5-6:line:revoked_privilege", "L6-7:line:revoked_privilege"] {
                let n = field(ident);
                let lines = n.children().filter(|e| e.has_tag_name("line")).collect::<Vec<_>>();
                assert_eq!(lines.len(), 1, "{ident}");
                assert_eq!(lines[0].attribute("class"), Some("lent"), "{ident}");
                assert_eq!(
                    n.attribute(replay::TEXT),
                    Some("pair.left is mutably borrowed. You can’t use it directly here."),
                    "{ident}"
                );
                assert_eq!(n.attribute(replay::BRIEF), Some("No direct access to pair.left."), "{ident}");
            }
            let entry = field("L4-5:line:full_privilege");
            assert!(entry.children().any(|e| e.attribute("class") == Some("solid")));
            assert_eq!(
                entry.attribute(replay::TEXT),
                Some("pair.left is a field of the value behind the mutable reference pair.")
            );
            let owner = at(doc, "pair@b3_p0@L5-7:line:revoked_privilege");
            super::review_intervals::dotted_field(owner);
            assert!(owner
                .attribute(replay::TEXT)
                .unwrap()
                .contains("you can’t use pair.left through pair or borrow the whole target."));
            assert!(!owner.attribute(replay::TEXT).unwrap().contains("right"));
        },
    );
}

fn incoming_move(doc: &roxmltree::Document<'_>, stem: &str, name: &str, part: bool) {
    check_incoming(doc, stem, name, part, &["", "/side1", "/side2"]);
}

fn check_incoming(
    doc: &roxmltree::Document<'_>,
    stem: &str,
    name: &str,
    part: bool,
    pieces: &[&str],
) {
    let (root, id) = stem.split_once('#').unwrap_or((stem, ""));
    let number = if id.is_empty() {
        String::new()
    } else {
        format!("#{id}")
    };
    let mark = format!("{root}:branch_line:full_privilege_uninit{number}");
    let (long, short) = if part {
        (
            format!(
                "The String in {name} may have been moved out. You can’t use {name} as a whole."
            ),
            format!("Possible move of the String in {name}. No whole use of {name}."),
        )
    } else {
        (
            format!(
                "{name} may have been moved out on an earlier path, so you can’t read it here."
            ),
            format!("{name} may have moved. No read here."),
        )
    };
    for suffix in pieces {
        let piece = at(doc, &format!("{mark}{suffix}"));
        if !suffix.is_empty() {
            assert_eq!(piece.attribute("style"), Some("stroke-dasharray: 4 4;"));
        }
        assert_eq!(
            piece.attribute(replay::TEXT),
            Some(long.as_str()),
            "{piece:?}"
        );
        assert_eq!(piece.attribute(replay::BRIEF), Some(short.as_str()));
        let state = if part {
            ";p=partly.100n0"
        } else {
            ";p=maybe.000n0"
        };
        assert!(piece.attribute("data-rv-mark").unwrap().ends_with(state));
    }
}

#[test]
fn consuming_guard_can_fall_through_without_the_value() {
    inspect(
        "guard_move_inbound",
        include_str!("../../../rustviz-plugin/tests/edition2024/let_chain_join_before_if_1460.rs"),
        |doc| {
            check_incoming(doc, "g@L49-50", "g", false, &["", "/line"]);
            assert_eq!(
                at(doc, "g@L49-50:branch_line:full_privilege_uninit/line").attribute("class"),
                Some("solid tooltip-trigger")
            );
            assert!(at(doc, "g@L48-49:branch_line:full_privilege")
                .attribute(replay::TEXT)
                .unwrap()
                .contains("g owns its Option."));
        },
    );
}

#[test]
fn consuming_guard_closure_precedes_the_fallback() {
    inspect(
        "closure_move_inbound",
        include_str!("../../../rustviz-plugin/tests/match_guard_fnonce_247.rs"),
        |doc| {
            incoming_move(doc, "f@L6-7", "f", false);
        },
    );
}

#[test]
fn a_false_edge_can_bar_a_read_in_a_later_pattern() {
    inspect(
        "false_move_inbound",
        include_str!("../../../rustviz-plugin/tests/match_guard_moves_247.rs"),
        |doc| {
            incoming_move(doc, "s@b4_p1@L7-8", "s", false);
            assert!(at(doc, "s@b4_p1@L5-6:branch_line:full_privilege")
                .attribute(replay::TEXT)
                .unwrap()
                .contains("s owns its String."));
        },
    );
}

#[test]
fn taking_the_payload_in_a_guard_can_reach_the_fallback() {
    inspect(
        "partial_move_inbound",
        include_str!("../../../rustviz-plugin/tests/edition2024/match_if_let_guard_moves_247.rs"),
        |doc| {
            assert_eq!(
                at(doc, "x@L5-6:branch_line:full_privilege_uninit").attribute("data-rv-leg"),
                Some("21.0")
            );
            assert_eq!(
                at(doc, "x@L5-6:branch_line:full_privilege_uninit#2").attribute("data-rv-leg"),
                Some("21.1")
            );
            incoming_move(doc, "x@L5-6", "x", true);
            incoming_move(doc, "x@L5-6#2", "x", true);
        },
    );
}

#[test]
fn a_chain_can_fail_after_the_first_pattern_move() {
    inspect(
        "chain_move_inbound",
        r#"fn f(a: Option<String>, b: Option<String>) {
    if let Some(x) = a
        && !x.is_empty()
        && let Some(y) = b
        && x != y {
        drop((x,y));
    } else {
        let k = 0;
    }
}"#,
        |doc| {
            incoming_move(doc, "a@L2-3", "a", true);
            incoming_move(doc, "a@L3-5", "a", true);
            assert!(at(doc, "b@L2-3:branch_line:full_privilege")
                .attribute(replay::TEXT)
                .unwrap()
                .contains("b owns its Option."));
        },
    );
}

#[test]
fn shared_failure_entry_is_a_partial_move_even_on_a_short_connector() {
    inspect(
        "chain_short_entry",
        include_str!("../../../rustviz-plugin/tests/edition2024/chain_multiline_split_1291.rs"),
        |doc| {
            let stem = "o@b9_p4@L66-68:branch_line:full_privilege_uninit";
            assert_eq!(at(doc, stem).attribute("data-rv-leg"), Some("6.0"));
            assert!(at(doc, stem)
                .attribute(replay::TEXT)
                .unwrap()
                .contains("was moved out"));
            for k in [2, 3] {
                assert_eq!(
                    at(doc, &format!("{stem}#{k}")).attribute("data-rv-leg"),
                    Some("6.1")
                );
                incoming_move(doc, &format!("o@b9_p4@L66-68#{k}"), "o", true);
            }
        },
    );
}

#[test]
fn one_break_result_arrives_only_when_the_let_finishes() {
    inspect(
        "once_before_binding",
        r#"fn choose(a: bool, b: bool) -> Option<String> {
    let value = loop {
        break Some(String::from("other"));
    };
    value
}"#,
        |doc| {
            let dot = at(doc, "value@L3:dot:staged_init");
            assert_eq!(dot.attribute(replay::TEXT),Some("value owns Some(String) once the let ends on L4. This prepares the result of String::from for the String in value before binding."));
            assert_eq!(dot.attribute(replay::BRIEF),Some("value gets Some(String) on L4. The String in value gets the result of String::from at binding."));
            assert_eq!(
                at(doc, "value@L4-5:line:full_privilege").attribute(replay::TEXT),
                Some("value owns its Option.")
            );
        },
    );
}

fn first_body_stroke(
    doc: &roxmltree::Document<'_>,
    stem: &str,
    leg: &str,
    bits: &str,
    caption: &str,
    bypass: &str,
) {
    let n = at(doc, stem);
    assert_eq!(n.attribute("data-rv-leg"), Some(leg));
    assert_eq!(n.attribute("data-rv-rule"), Some("entry"));
    assert!(n.attribute("data-rv-mark").unwrap().ends_with(bits));
    assert_eq!(n.attribute(replay::TEXT), Some(caption));
    assert!(!n.attribute(replay::BRIEF).unwrap().contains("Gray"));
    let other = at(doc, bypass);
    assert_eq!(other.attribute("data-rv-rule"), Some("inactive_arm"));
    for key in [replay::TEXT, replay::BRIEF] {
        assert_eq!(other.attribute(key), Some("This path skips the loop body."));
    }
}

#[test]
fn the_loop_body_begins_after_the_conditional_field_loan() {
    inspect(
        "while_pattern_borrow",
        include_str!("../../../rustviz-plugin/tests/or_pattern_while_let_ref_different_places.rs"),
        |doc| {
            first_body_stroke(doc,"t.0@L3-4:branch_line:partial_privilege","24.0",";p=own.010n0",
            "While the String in t.0 is borrowed immutably, you can’t move, replace or mutably borrow t.0 or reassign that part.",
            "t.0@L3-6:branch_line:full_privilege_gray");
        },
    );
}

#[test]
fn the_active_cursor_is_reborrowed_until_its_use() {
    inspect(
        "while_cursor_borrow",
        include_str!("../../../rustviz-plugin/tests/vfix2_tree_insert_cursor.rs"),
        |doc| {
            first_body_stroke(
                doc,
                "slot@L11-12:branch_line:revoked_privilege",
                "11.0",
                ";p=own.00110",
                "The value inside *slot’s Some is mutably borrowed. You can’t use it directly here.",
                "slot@L11-17:branch_line:full_privilege_gray",
            );
        },
    );
}

#[test]
fn alternatives_can_deny_a_read_on_the_active_loop_edge() {
    inspect(
        "while_pattern_move",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1653_or_pattern_unreachable.rs"),
        |doc| {
            first_body_stroke(
                doc,
                "loop_pair.1@L50-51:branch_line:full_privilege_uninit",
                "19.0",
                ";p=maybe.000n0",
                "loop_pair.1 may have been moved out on an earlier path, so you can’t read it here.",
                "loop_pair.1@L50-53:branch_line:full_privilege_gray",
            );
        },
    );
}

#[test]
fn a_move_in_the_first_statement_does_not_precede_loop_entry() {
    inspect(
        "while_later_move",
        include_str!("../../../rustviz-plugin/tests/loop_move_before_break_980.rs"),
        |doc| {
            first_body_stroke(
                doc,
                "w@L63-64:branch_line:full_privilege",
                "17.0",
                ";p=own.000n0",
                "In the loop body, w owns its String.",
                "w@L63-70:branch_line:full_privilege_gray",
            );
        },
    );
}

#[test]
fn a_closure_capture_has_one_field_colour_from_its_declaring_body() {
    let dir = tempfile::tempdir().unwrap();
    let (panels, _) = super::render_panels(
        dir.path(),
        "closure_field",
        include_str!("../../../rustviz-plugin/tests/boxed_closure_borrow_1104.rs"),
        true,
    );
    let timeline = roxmltree::Document::parse(panels["timeline_panel"].as_str().unwrap()).unwrap();
    let code = roxmltree::Document::parse(panels["code_panel"].as_str().unwrap()).unwrap();
    let row = at(&code, "code:L20");
    let field = row
        .children()
        .find(|n| n.is_element() && n.text() == Some("n"))
        .unwrap();
    assert!(!field.children().any(|c| c.is_element()));
    assert_eq!(
        field.attribute("data-hash"),
        at(&timeline, "hdr:self.n").attribute("data-hash")
    );
    let root = row
        .children()
        .find(|n| n.is_element() && n.text() == Some("self"))
        .unwrap();
    assert_eq!(
        root.attribute("data-hash"),
        at(&timeline, "hdr:self").attribute("data-hash")
    );
}

#[test]
fn closure_method_receivers_and_bare_fields_do_not_nest_colours() {
    let dir = tempfile::tempdir().unwrap();
    let (panels, _) = super::render_panels(
        dir.path(),
        "capture_both",
        include_str!("../../../rustviz-plugin/tests/rv3_part_loan_titles.rs"),
        true,
    );
    let timeline = roxmltree::Document::parse(panels["timeline_panel"].as_str().unwrap()).unwrap();
    let code = roxmltree::Document::parse(panels["code_panel"].as_str().unwrap()).unwrap();
    let row = at(&code, "code:L35");
    for (target, label, n) in [("s.x", "s@b21_p0.x", 1), ("r", "s@b21_p0.r", 2)] {
        let hash = at(&timeline, &format!("hdr:{label}"))
            .attribute("data-hash")
            .unwrap();
        let names = row
            .children()
            .filter(|m| m.is_element() && m.attribute("data-hash") == Some(hash))
            .collect::<Vec<_>>();
        assert_eq!(names.len(), n);
        for leaf in names {
            assert_eq!(leaf.text(), Some(target));
            assert!(!leaf.children().any(|c| c.is_element()));
        }
    }
}

#[test]
fn guard_failure_limit_follows_acquisition_and_guard_use() {
    let dir = tempfile::tempdir().unwrap();
    let (panel, log) = super::render_source(
        dir.path(),
        "guard_block_limit",
        r#"pub fn f(mut a: String, b: bool) {
    match a {
        ref mut x if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}"#,
        true,
    );
    let drawing = roxmltree::Document::parse(&panel).unwrap();
    let doc = &drawing;
    let proofs = log["records"].as_array().unwrap();
    assert_eq!(replay::audit(doc, &panel, proofs, proofs), Ok(()));
    let fork = at(doc, "x@L3:dot:branch");
    let fail = at(doc, "x@L8:dot:ref_go_out_of_scope#2");
    let success = at(doc, "x@L8:dot:ref_go_out_of_scope");
    for key in [replay::TEXT, replay::BRIEF] {
        assert!(!fork.attribute(key).unwrap_or("").contains("direct uses"));
        assert!(success.attribute(key).unwrap().contains("scope"));
        assert!(!success.attribute(key).unwrap().contains("direct uses"));
        let text = fail.attribute(key).unwrap();
        assert!(text.contains("scope"), "{text}");
        let limit = if key == replay::TEXT {
            "there are no more direct uses"
        } else {
            "no more direct uses"
        };
        assert!(
            text.starts_with(&format!(
                "If the guard fails on L6, {limit} of the current reference in x."
            )),
            "{text}"
        );
    }
    assert!(at(doc, "x@L4:dot:static_lend+static_reacquire")
        .attribute(replay::TEXT)
        .unwrap()
        .contains("is_empty"));
    assert!(
        at(doc, "x@L7:dot:mutable_lend+mutable_die+mutable_reacquire")
            .attribute(replay::TEXT)
            .unwrap()
            .contains("last direct use")
    );
    let i = proofs
        .iter()
        .position(|r| {
            r["mark"] == "x@L8:dot:ref_go_out_of_scope#2" && r["fact"]["kind"] == "DirectLimit"
        })
        .unwrap();
    // Give replay the same damaged receipt on both sides. The guard
    // check must discover it independently of record equality.
    for key in [
        "branch",
        "acquisition",
        "line",
        "test",
        "view",
        "success",
        "failure",
        "no",
        "yes",
    ] {
        let mut wrong = proofs.clone();
        let evidence = &mut wrong[i]["guard_departure"];
        if evidence[key].is_number() {
            evidence[key] = serde_json::json!(evidence[key].as_u64().unwrap() + 1);
        } else {
            evidence[key] = serde_json::json!("bb111[1]");
        }
        assert_eq!(
            replay::audit(doc, &panel, &wrong, &wrong),
            Err("wrong guard departure"),
            "{key}"
        );
    }
}
