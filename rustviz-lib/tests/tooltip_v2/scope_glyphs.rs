//! A drop notch shows the resource on this outcome, including for
//! enums where another variant has no destructible fields.
use super::{
    replay,
    review_paths::{at, inspect},
};

fn variants(tag: &str, source: &str, row: usize, plain: &str, resource: &str, explain: &str) {
    inspect(tag, source, |doc| {
        for (name, count) in [(plain, 0), (resource, 1)] {
            let node = at(doc, &format!("{name}@L{row}:dot:owner_go_out_of_scope"));
            let notches = node
                .descendants()
                .filter(|n| {
                    n.attribute("style")
                        .is_some_and(|s| s.contains("--rv-drop-notch"))
                })
                .count();
            assert_eq!(notches, count, "{name}");
            let text = node.attribute(replay::TEXT).unwrap();
            assert!(
                text.ends_with(if count == 0 {
                    explain
                } else {
                    "Its resource is dropped."
                }),
                "{text}"
            );
            assert!(node.attribute(replay::BRIEF).unwrap().contains(name));
            assert!(node
                .descendants()
                .any(|n| n.has_tag_name(("http://www.w3.org/2000/svg", "circle"))
                    || n.tag_name().name() == "circle"));
        }
    });
}
#[test]
fn pod_fields_have_a_plain_scope_dot() {
    variants(
        "ip",
        include_str!("../../../rustviz-plugin/tests/book/c6_01_enum_data.rs"),
        11,
        "_a",
        "_b",
        "No field of V4 needs dropping.",
    );
}
#[test]
fn quit_has_a_plain_scope_dot_after_the_call() {
    variants(
        "quit",
        include_str!("../../../rustviz-plugin/tests/book/c6_11_enum_method.rs"),
        20,
        "q",
        "m",
        "Quit has no fields to drop.",
    );
}
fn unused(tag: &str, source: &str, name: &str, first: usize) {
    inspect(tag, source, |doc| {
        let last = first + 2;
        let phantom = format!("{name}@L{}:dot:ref_last_use", first + 1);
        assert!(!doc
            .descendants()
            .any(|n| n.attribute("data-rv-id") == Some(phantom.as_str())));
        let endpoint = at(doc, &format!("{name}@L{last}:dot:ref_go_out_of_scope"));
        assert_eq!(
            endpoint.attribute(replay::BRIEF),
            Some(format!("{name} isn’t used.").as_str())
        );
        let y = endpoint.attribute("cy").unwrap().parse::<f64>().unwrap();
        for role in ["line", "bracket"] {
            let n = at(
                doc,
                &format!("{name}@L{first}-{last}:{role}:partial_privilege"),
            );
            assert_eq!(
                n.attribute("data-rv-to-site"),
                endpoint.attribute("data-rv-site")
            );
            if role == "line" {
                assert_eq!(n.descendants().filter(|e|e.attribute("y2").and_then(|s|s.parse::<f64>().ok())==Some(y)).count(),2);
            }
        }
    });
}
#[test]
fn unused_self_reaches_the_return() {
    unused(
        "unused_self",
        include_str!("../../../rustviz-plugin/tests/book/c10_04_trait_default.rs"),
        "self",
        2,
    );
}
#[test]
fn unused_parameter_reaches_the_return() {
    unused(
        "unrelated",
        include_str!("../../../rustviz-plugin/tests/fn_ret_ref_unrelated_arg.rs"),
        "_y",
        1,
    );
}
#[test]
fn unused_old_reaches_the_return() {
    unused(
        "old",
        include_str!("../../../rustviz-plugin/tests/borrow_end_nll_loop.rs"),
        "_old",
        60,
    );
}
#[test]
fn the_last_arm_receives_and_drops_a_string_on_one_row() {
    inspect(
        "resource_at_binding",
        include_str!("../../../rustviz-plugin/tests/arm_local_lender_outer_holder_1498.rs"),
        |doc| {
            let n = at(doc, "y@L35:dot:acquire+owner_go_out_of_scope");
            assert!(n
                .attribute(replay::TEXT)
                .unwrap()
                .contains("Its resource is dropped."));
            assert_eq!(
                n.children()
                    .filter(|c| c
                        .attribute("style")
                        .is_some_and(|s| s.contains("--rv-drop-notch")))
                    .count(),
                1
            );
            assert_eq!(
                n.children()
                    .filter(|c| c.is_element() && c.has_attribute("data-rv-id"))
                    .count(),
                0
            );
        },
    );
}
#[test]
fn borrowed_and_released_on_the_same_row_as_the_drop() {
    inspect(
        "resource_after_release",
        include_str!("../../../rustviz-plugin/tests/arrow_heads_1316.rs"),
        |doc| {
            let n = at(
                doc,
                "s@b9_p1@L18:dot:acquire+static_lend+static_reacquire+owner_go_out_of_scope",
            );
            assert!(n
                .attribute(replay::TEXT)
                .unwrap()
                .contains("Its resource is dropped."));
            assert_eq!(
                n.children()
                    .filter(|c| c
                        .attribute("style")
                        .is_some_and(|s| s.contains("--rv-drop-notch")))
                    .count(),
                1
            );
            assert_eq!(
                n.children()
                    .filter(|c| c.is_element() && c.has_attribute("data-rv-id"))
                    .count(),
                0
            );
        },
    );
}

#[test]
fn unused_unforked_input_has_a_rail_past_the_first_instruction() {
    inspect(
        "return_arg_lists",
        include_str!("../../../rustviz-plugin/tests/fn_ret_ref_arg_lists.rs"),
        |doc| {
            assert!(!doc.descendants().any(|n| n
                .attribute("data-rv-id")
                .is_some_and(|k| k.starts_with("_b@L17:dot:"))));
            let start = at(doc, "_b@L16:dot:init_ref_param");
            let end = at(doc, "_b@L18:dot:ref_go_out_of_scope");
            assert_eq!(end.attribute(replay::BRIEF), Some("_b isn’t used."));
            let bracket = at(doc, "_b@L16-18:bracket:partial_privilege");
            assert_eq!(
                bracket.attribute("data-rv-to-site"),
                end.attribute("data-rv-site")
            );
            // The one-line if expression cuts the hover at L17.
            // Neither edge of the hollow rail may stop at that cut.
            let mut y = start.attribute("cy").unwrap().parse::<f64>().unwrap();
            for rows in ["16-17", "17-18"] {
                let n = at(doc, &format!("_b@L{rows}:line:partial_privilege"));
                assert_eq!(
                    n.attribute("data-rv-to-site"),
                    end.attribute("data-rv-site")
                );
                assert_eq!(
                    n.attribute(replay::TEXT),
                    Some("_b holds an immutable reference.")
                );
                let sides: Vec<_> = n.descendants().filter(|e| e.has_attribute("y2")).collect();
                assert_eq!(sides.len(), 2);
                let next = sides[0].attribute("y2").unwrap().parse::<f64>().unwrap();
                assert!(y < next);
                for side in sides {
                    assert_eq!(side.attribute("y1").unwrap().parse::<f64>().unwrap(), y);
                    assert_eq!(side.attribute("y2").unwrap().parse::<f64>().unwrap(), next);
                }
                y = next;
            }
            assert_eq!(y, end.attribute("cy").unwrap().parse::<f64>().unwrap());
        },
    );
}

#[test]
fn unused_tied_input_has_no_event_on_the_other_return_operand() {
    let src = "fn first<'a>(x: &'a str, y: &'a str) -> &'a str {\n    x\n}\n";
    inspect("unused_tied", src, |doc| {
        assert!(!doc.descendants().any(|n| n
            .attribute("data-rv-id")
            .is_some_and(|k| k.starts_with("y@L2:dot:"))));
        let end = at(doc, "y@L3:dot:ref_go_out_of_scope");
        assert_eq!(end.attribute(replay::BRIEF), Some("y isn’t used."));
        for kind in ["line", "bracket"] {
            let rail = at(doc, &format!("y@L1-3:{kind}:partial_privilege"));
            assert_eq!(
                rail.attribute("data-rv-to-site"),
                end.attribute("data-rv-site")
            );
        }
    });
}

#[test]
fn the_exclusive_input_still_ends_at_the_real_hold_end() {
    let src = "fn first<'a>(x: &'a mut String, y: &'a mut String) -> &'a mut String {\n    x\n}\n";
    inspect("exclusive_tied", src, |doc| {
        assert!(!doc.descendants().any(|n| n
            .attribute("data-rv-id")
            .is_some_and(|k| k.starts_with("y@L2:dot:"))));
        let end = at(doc, "y@L3:dot:hold_end+ref_go_out_of_scope");
        assert_eq!(end.attribute(replay::BRIEF), Some("y isn’t used."));
        for kind in ["line", "bracket"] {
            let rail = at(doc, &format!("y@L1-3:{kind}:full_privilege"));
            let to = rail.attribute("data-rv-to-site").unwrap();
            assert!(end
                .attribute("data-rv-site")
                .unwrap()
                .split_whitespace()
                .any(|k| k == to));
        }
    });
}

#[test]
fn unused_input_keeps_the_early_return_note_on_its_line() {
    inspect(
        "unused_two_exits",
        include_str!("../../../rustviz-plugin/tests/rv3_facts_review_1854.rs"),
        |doc| {
            assert!(!doc.descendants().any(|n| n
                .attribute("data-rv-id")
                .is_some_and(|k| k.starts_with("p@b25_p2@L94:dot:"))));
            // Return bb1[0] -> bb3[0] has its own CallerBoundary.
            // With the line in place the renderer can attach the
            // existing event directly instead of a floating note.
            let mut dots = doc.descendants().filter(|n| {
                n.attribute("data-rv-id")
                    .is_some_and(|k| k.starts_with("p@b25_p2@L95:dot:"))
            });
            let early = dots.next().unwrap();
            assert!(dots.next().is_none());
            assert_eq!(early.attribute("data-rv-event"), Some("hold_end"));
            assert_eq!(early.attribute(replay::TEXT), Some("When c is true, the function returns without using the incoming reference in p."));
            assert_eq!(
                early.attribute(replay::BRIEF),
                Some("When c is true, the function returns without using the reference in p.")
            );
            let end = at(doc, "p@b25_p2@L98:dot:ref_go_out_of_scope");
            assert_eq!(early.attribute("cx"), end.attribute("cx"));
            assert_eq!(end.attribute(replay::BRIEF), Some("p isn’t used."));
            let rail = at(doc, "p@b25_p2@L93-98:bracket:partial_privilege");
            assert_eq!(
                rail.attribute("data-rv-to-site"),
                end.attribute("data-rv-site")
            );
        },
    );
}

#[test]
fn unused_iterator_inputs_have_rails_even_without_a_last_use() {
    inspect(
        "iterator_inputs",
        include_str!("../../../rustviz-plugin/tests/p4_iterator_review.rs"),
        |doc| {
            for (name, lo, hi) in [("self@b11_p0", 12, 14), ("(parameter_1)", 17, 19)] {
                let entry = at(doc, &format!("{name}@L{lo}:dot:init_ref_param"));
                let end = at(doc, &format!("{name}@L{hi}:dot:ref_go_out_of_scope"));
                assert!(end
                    .attribute(replay::BRIEF)
                    .unwrap()
                    .ends_with(" isn’t used."));
                for role in ["line", "bracket"] {
                    let line = at(doc, &format!("{name}@L{lo}-{hi}:{role}:full_privilege"));
                    assert_eq!(
                        line.attribute("data-rv-from-site"),
                        entry.attribute("data-rv-site")
                    );
                    assert_eq!(
                        line.attribute("data-rv-to-site"),
                        end.attribute("data-rv-site")
                    );
                    assert_eq!(line.attribute("data-rv-rule"), Some("receipt"));
                }
            }
        },
    );
}

#[test]
fn a_nested_return_note_does_not_cut_off_the_unused_input() {
    inspect(
        "input_early_return",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1581_letelse_in_arm_two_refs.rs"),
        |doc| {
            let early = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-id")
                        .is_some_and(|id| id.starts_with("r@L6:dot:"))
                })
                .unwrap();
            assert!(early
                .attribute(replay::TEXT)
                .unwrap()
                .starts_with("When k == 0 and matching None, the function returns without using"));
            let end = at(doc, "r@L11:dot:ref_go_out_of_scope");
            let bracket = at(doc, "r@L1-11:bracket:partial_privilege");
            assert_eq!(
                end.attribute("data-rv-site"),
                bracket.attribute("data-rv-to-site")
            );
            let tail = at(doc, "r@L10-11:line:partial_privilege");
            assert_eq!(
                tail.attribute(replay::TEXT),
                Some("r holds an immutable reference.")
            );
            assert_eq!(
                end.attribute("data-rv-site"),
                tail.attribute("data-rv-to-site")
            );
        },
    );
}
