// These sources also run as assertion programs outside the renderer.
use super::{render, Value};

fn inspect(src: &str, check: impl FnOnce(&[Value], &str)) {
    let panel = render(src, true, true, false);
    let rows = panel["facts"]["text_claims"]["records"].as_array().unwrap();
    let text = rows.iter().map(|r| r["text"].as_str().unwrap()).collect::<Vec<_>>().join("\n");
    check(rows, &text);
}

#[test]
fn returned_operands_need_payloads() {
    for (src, call) in [
        (include_str!("cov3d/nullable.rs"), "take"),
        (include_str!("cov3d/repeated.rs"), "take"),
        (include_str!("cov3d/two_empty.rs"), "empty"),
        (include_str!("cov3d/empty_field.rs"), "empty"),
    ] {
        inspect(src, |_, text| {
            assert!(
                text.contains(&format!("returned by {call}"))
                    || text.contains(&format!(".{call}"))
                    || text.contains(&format!("The result of {call} moves")),
                "{text}"
            );
            assert!(!text.contains(&format!("resource returned by {call}")), "{text}");
        });
    }
    inspect(include_str!("cov3d/returned.rs"), |_, text| {
        assert!(text.contains("resource returned by guaranteed"), "{text}");
    });
}

#[test]
fn observe_the_arm_value_at_the_join() {
    inspect(include_str!("cov3d/join.rs"), |rows, text| {
        assert!(!text.contains("stored in x after the branches join"));
        for lender in ["s", "t"] {
            let expected = format!(
                "This branch's value holds references to {lender}. After the branches join, x holds this value"
            );
            assert!(
                rows.iter().any(|r| r["text"] == expected
                    && r["claims"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|c| c["template"] == "init.staged" && c["oracle"] == "pass")),
                "{text}"
            );
        }
    });
}

#[test]
fn receiver_direction_and_mode() {
    for (src, expected, credited) in [
        (include_str!("cov3d/receiver_alias.rs"), "Rust prepares a mutable reference through a for push", false),
        (include_str!("cov3d/receiver_return.rs"), "Rust prepares a mutable reference through data for push", false),
        (include_str!("cov3d/receiver_arm.rs"), "Rust prepares a mutable reference to data for push", true),
        (include_str!("cov3d/receiver_loop.rs"), "Rust prepares a shared reference to data for len", true),
        (include_str!("cov3d/receiver_custom.rs"), "Rust prepares a shared reference to s for push", true),
        (include_str!("cov3d/receiver_shared.rs"), "Rust prepares a shared reference to input for as_str", true),
        (include_str!("cov3d/receiver_fmt.rs"), "as_deref takes a shared reference to x as self", true),
        (
            include_str!("cov3d/receiver_fmt.rs"),
            "A shared reference to x is passed to println! for formatting, so x isn't moved",
            true,
        ),
    ] {
        inspect(src, |rows, text| {
            assert!(
                rows.iter().any(|r| r["text"].as_str().unwrap().trim_end_matches('.') == expected
                    && (!credited
                        || r["claims"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|c| c["template"] == "borrow.issue" && c["oracle"] == "pass"))),
                "{text}"
            );
        });
    }
}

#[test]
fn mutable_reference_consumption_is_not_a_reborrow() {
    inspect(include_str!("../../../../rustviz-plugin/tests/mut_ref_moved_in_arm_1416.rs"), |_, text| {
        assert!(!text.contains("take_gen reborrows through m"), "{text}");
        assert!(text.contains("m's mutable reference is moved to take_gen"), "{text}");
    });
}

#[test]
fn cleanup_requires_an_intact_variant_at_drop() {
    inspect(include_str!("cov3d/variant.rs"), |_, text| {
        assert!(text.contains("saved goes out of scope. Its value is dropped (including the String it holds, if any)."), "{text}");
        assert!(text.contains("other goes out of scope. Its value is dropped (including the String it holds, if any)."), "{text}");
    });
    inspect(include_str!("cov3d/enum_result.rs"), |_, text| {
        assert!(text.contains("positive goes out of scope. Its value is dropped (including the String it holds, if any)."), "{text}");
    });
    for src in [
        include_str!("cov3d/enum_paths.rs"),
        include_str!("cov3d/enum_taken.rs"),
        include_str!("cov3d/variant_alias.rs"),
        include_str!("cov3d/hide.rs"),
        include_str!("cov3d/variant_loop.rs"),
    ] {
        inspect(src, |_, text| {
            assert!(!text.contains("Rust drops the String in Some"), "{text}");
        });
    }
    inspect(include_str!("cov3d/enum_swap.rs"), |_, text| {
        assert!(!text.contains("first goes out of scope. Rust drops the String in Some"), "{text}");
        assert!(!text.contains("second goes out of scope. No field of None"), "{text}");
    });
}

#[test]
fn selected_targets_survive_only_known_operations() {
    inspect(include_str!("cov3d/pick.rs"), |_, text| {
        assert!(text.contains("chosen can refer to first or second"), "{text}");
        assert!(!text.contains("chosen points to first"), "{text}");
        assert!(text.contains("second's resource may be immutably borrowed here"), "{text}");
    });
    inspect(include_str!("cov3d/opaque.rs"), |_, text| {
        assert!(!text.contains("chosen points to first"), "{text}");
    });
    inspect(include_str!("cov3d/map_mut.rs"), |_, text| {
        assert!(!text.contains("once with old"), "{text}");
    });
    for src in [include_str!("cov3d/map_none.rs"), include_str!("cov3d/map_loop.rs")] {
        inspect(src, |_, text| {
            assert!(!text.contains("Here map calls this closure"), "{text}");
        });
    }
}

#[test]
fn single_operand_moves_keep_the_producer_and_destination() {
    for (src, producer, dst, proven) in [
        (include_str!("cov3d/nullable.rs"), "o.take", "x", true),
        (include_str!("cov3d/repeated.rs"), "x.take", "y", true),
        (include_str!("cov3d/wrap_loop.rs"), "make", "item", true),
        (include_str!("cov3d/wrap_alias.rs"), "alias.take", "output", false),
        (include_str!("cov3d/map_none.rs"), "String::from", "holder", true),
        (include_str!("cov3d/map_loop.rs"), "String::from", "current", true),
    ] {
        let wording = format!("The result of {producer} moves into {dst}'s Some payload");
        inspect(src, |rows, text| {
            let row = rows.iter().find(|r| r["text"] == wording).unwrap_or_else(|| panic!("missing {wording}: {text}"));
            assert_eq!(
                row["claims"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["template"] == "binding.install" && c["oracle"] == "pass"),
                proven,
                "{row}"
            );
        });
    }
    for (src, expected) in [
        (
            include_str!("cov3d/wrap_branch.rs"),
            "picked is bound to a new Some value holding the resource returned by String::new",
        ),
        (
            include_str!("cov3d/wrap_closure.rs"),
            "filled is bound to a new Some value holding the resource returned by make",
        ),
        (include_str!("cov3d/wrap_twin.rs"), "Move from the value returned by empty to the Some payload of a"),
        (include_str!("cov3d/wrap_twin.rs"), "Move from the value returned by filled to the Some payload of b"),
    ] {
        inspect(src, |_, text| {
            assert!(text.contains(expected), "{text}");
            assert!(!text.contains("resource returned by empty"), "{text}");
        });
    }
}

#[test]
fn payload_moves_need_a_typed_operand_and_a_proven_path() {
    for (src, owner, dst, credit) in [
        (include_str!("cov3d/payload_fn_loop.rs"), "next", "text", true),
        (include_str!("cov3d/payload_loop.rs"), "next", "text", true),
        (include_str!("cov3d/payload_mut_loop.rs"), "next", "text", true),
        (include_str!("cov3d/payload_take_loop.rs"), "next", "text", true),
        (include_str!("cov3d/payload_vec_loop.rs"), "next", "text", true),
        (include_str!("cov3d/payload_method.rs"), "moved", "text", false),
        (include_str!("cov3d/payload_alias.rs"), "item", "current", false),
        (include_str!("cov3d/payload_guard.rs"), "item", "short", false),
        (include_str!("cov3d/payload_branch.rs"), "item", "text", false),
    ] {
        inspect(src, |rows, text| {
            let words = format!("Part of {owner} (the Some payload) moves to {dst}");
            let row = rows
                .iter()
                .find(|r| r["text"].as_str().unwrap().trim_end_matches('.') == words)
                .unwrap_or_else(|| panic!("missing {words}: {text}"));
            assert!(
                row["claims"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["template"] == "binding.consume" && c["oracle"] == if credit { "pass" } else { "skip" }),
                "{row}"
            );
        });
    }
    inspect(include_str!("cov3d/payload_capture.rs"), |_, text| {
        assert!(text.contains("Closure capture (move) from item"), "{text}");
        assert!(!text.contains("Part of item (the Some payload) moves to show"), "{text}");
    });
}

#[test]
fn one_constructor_names_both_transfers_in_order() {
    inspect(include_str!("cov3d/mixed.rs"), |_, text| {
        assert!(text.contains("Rust builds msg's Data by copying 4 and moving the result of String::from"), "{text}");
        assert!(!text.contains("is bound to a new Data value"), "{text}");
    });
}

#[test]
fn map_receives_a_saved_copy() {
    inspect(include_str!("cov3d/map_changed.rs"), |_, text| {
        assert!(text.contains("On Some, map calls this closure with the payload"), "{text}");
        assert!(!text.contains("once with number"), "{text}");
    });
}
