//! Distinguish unconditional destruction from a guarded cleanup at
//! the same source exit. Exercise the actual tooltip listener.
use super::{
    replay,
    review_paths::{at, inspect},
};
fn check(tag: &str, source: &str, cases: &[(&str, usize, &str)]) {
    inspect(tag, source, |doc| {
        for &(key, want, words) in cases {
            let dot = at(doc, key);
            let count = |name: &str| {
                dot.descendants()
                    .filter(|n| n.tag_name().name() == name)
                    .count()
            };
            assert_eq!(count("circle"), 1, "{key}");
            assert_eq!(count("polygon"), want, "{key}");
            assert_eq!(
                dot.descendants()
                    .filter(|n| n
                        .attribute("style")
                        .is_some_and(|s| s.contains("--rv-drop-notch")))
                    .count(),
                want,
                "{key}"
            );
            for a in [replay::TEXT, replay::BRIEF] {
                assert!(!dot.attribute(a).unwrap().is_empty());
            }
            let text = dot.attribute(replay::TEXT).unwrap();
            assert!(text.contains(words), "{key} {text}");
        }
    })
}
#[test]
fn a_remaining_field_may_require_no_destruction() {
    // p.b unconditionally moved, p.a conditionally moved. The only
    // destructor of a field on exit is reached through its flag.
    check(
        "partial_dots",
        include_str!("../../../rustviz-plugin/tests/fields_maybe_all_moved_1583.rs"),
        &[
            ("p@L18:dot:owner_go_out_of_scope", 0, "only if"),
            ("x@L50:dot:owner_go_out_of_scope", 0, "x.b only if"),
            ("z@L65:dot:owner_go_out_of_scope", 0, "only if"),
        ],
    );
}
#[test]
fn matching_a_variant_does_not_prove_its_payload_is_left() {
    // The Some arm may have consumed the payload. None has no fields.
    // The runtime test branches on both the tag and the payload flag.
    check(
        "guarded_dots",
        r#"pub fn f(t: Option<String>, b: bool) {
    match t {
        Some(x) if {
            drop(&x);
            b
        } => drop(x),
        _ => (),
    }
}
"#,
        &[("t@L9:dot:owner_go_out_of_scope", 0, "only if")],
    );
}
#[test]
fn the_same_variant_can_arrive_with_or_without_a_payload() {
    check(
        "same_tag",
        r#"fn f(k: u8) {
    let o = Some(String::from("a"));
    match k {
        1 => {
            if let Some(s) = o {
                println!("{}", s);
            }
        }
        _ => {}
    }
}
fn main() { f(1); }
"#,
        &[("o@L11:dot:owner_go_out_of_scope", 0, "only if")],
    );
}
#[test]
fn early_return_runs_the_box_destructor_despite_the_empty_pointee() {
    check(
        "allocation_exit",
        include_str!("../../../rustviz-plugin/tests/box_zst_drop_1608.rs"),
        &[
            ("pending@L26:dot:owner_go_out_of_scope", 1, "Box destructor"),
            ("pending@L28:dot:owner_go_out_of_scope", 1, "Box destructor"),
        ],
    );
}
#[test]
fn testing_the_discriminant_after_a_mutable_call_supersedes_the_initializer() {
    // The call can replace o. The new shared read of its tag is
    // enough on the failing edge of the let. The other leg retains Some.
    check(
        "after_mut",
        include_str!("../../../rustviz-plugin/tests/let_else_borrow_end_1408.rs"),
        &[
            (
                "o@b6_p1@L19:dot:owner_go_out_of_scope",
                0,
                "None has no fields to drop.",
            ),
            (
                "o@b6_p1@L21:dot:owner_go_out_of_scope",
                1,
                "Its resource is dropped.",
            ),
        ],
    );
}
