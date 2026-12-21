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
