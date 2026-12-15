//! Pins on the displayed event, including the path text outside claim spans.
//! Read the rendered attribute, independent of the sidecar's text copy.
use super::{Value, render};

fn tip(panel: &Value, n: usize) -> String {
    let doc = roxmltree::Document::parse(panel["timeline_panel"].as_str().unwrap()).unwrap();
    let html = doc
        .descendants()
        .filter_map(|node| node.attribute("data-tooltip-text"))
        .nth(n)
        .unwrap();
    let mut visible = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => visible.push(c),
            _ => (),
        }
    }
    visible
}

fn check(src: &str, expected: &[(usize, &str)], absent: &[(usize, &str)]) -> Value {
    let panel = render(src, true, true, false);
    for &(i, words) in expected {
        let text = tip(&panel, i);
        assert!(text.contains(words), "#{i} missing {words:?} in {text:?}");
    }
    for &(i, words) in absent {
        let text = tip(&panel, i);
        assert!(
            !text.contains(words),
            "#{i} unexpected {words:?} in {text:?}"
        );
    }
    panel
}

#[test]
fn nested_field_is_not_the_whole() {
    let panel = check(
        include_str!("../../../../rustviz-plugin/tests/field_mut_borrow_through_ref.rs"),
        &[(66, "Using g to access s.inner.v kept s borrowed")],
        &[(66, "g could refer to it")],
    );
    let records = panel["facts"]["text_claims"]["records"].as_array().unwrap();
    for r in records
        .iter()
        .filter(|r| r["panel"] == "timeline" && r["ordinal"] == 66)
    {
        assert!(
            r["claims"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["oracle"] != "pass")
        );
    }
}

#[test]
fn casts_on_return_and_argument() {
    check(
        include_str!("../../../../rustviz-plugin/tests/closure_field_capture_through_ref_1093.rs"),
        &[
            (47, "The caller receives a copy of *x converted to usize"),
            (48, "push receives a copy of x converted to i32"),
        ],
        &[],
    );
}

#[test]
fn cast_chain_keeps_intermediate_width() {
    check(
        include_str!("cov3e/cast_edges.rs"),
        &[(
            44,
            "small receives a copy of n converted to i8, then to i16",
        )],
        &[],
    );
}

#[test]
fn break_can_skip_push() {
    check(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/1715_nested_downgrade.rs"),
        &[(
            102,
            "If push runs, it stores a shared reference from downgrade in items",
        )],
        &[],
    );
}

#[test]
fn writing_one_over_one() {
    check(
        include_str!("../../../../rustviz-plugin/tests/mutRef.rs"),
        &[
            (16, "Assigning to *y through y writes to x's value"),
            (21, "Assigning to *y through y writes to x"),
        ],
        &[(16, "changed"), (21, "changing")],
    );
}

#[test]
fn place_mention_is_not_a_read() {
    check(
        include_str!("../../../../rustviz-plugin/tests/rv3_issues/1756_setter_two_destinations.rs"),
        &[(
            29,
            "RustViz counts this mention of left as a use without reading its value",
        )],
        &[],
    );
}

#[test]
fn call_result_waits_for_store() {
    check(
        include_str!("../../../../rustviz-plugin/tests/place_without_column.rs"),
        &[(
            28,
            "At the store, the value returned by String::from moves into the name field of the last element of v",
        )],
        &[],
    );
}

#[test]
fn chain_can_fail_before_binding() {
    check(
        include_str!(
            "../../../../rustviz-plugin/tests/geometry_1907/rv3_1907_1127_05_line_through_fork.rs"
        ),
        &[
            (
                103,
                "If the condition fails, any binding of x3 ends and the else branch runs",
            ),
            (
                106,
                "If the condition fails, any binding of x3 ends and the else branch runs",
            ),
            (
                107,
                "If the condition fails, any binding of x3 ends and the else branch runs",
            ),
        ],
        &[],
    );
}

#[test]
fn loop_break_is_a_static_exit() {
    check(
        include_str!("../../../../rustviz-plugin/tests/unreachable_after_loop_1935.rs"),
        &[(11, "Move from s to the value being prepared for element 0 of arr"), (15, "arr goes out of scope. Its resource is dropped")],
        &[],
    );
}

#[test]
fn move_checked_in_condition() {
    check(
        include_str!(
            "../../../../rustviz-plugin/tests/edition2024/whole_value_moved_by_chain_953.rs"
        ),
        &[(
            303,
            "Rust checks for a possible move of s to ws during the condition",
        )],
        &[],
    );
}

#[test]
fn shared_tuple_field() {
    check(
        include_str!(
            "../../../../rustviz-plugin/tests/rv3_issues/1687_mut_elem_reborrowed_returned_tuple.rs"
        ),
        &[(
            12,
            "If t.0 holds a shared reference backed by the mutable borrow of b",
        )],
        &[],
    );
}

#[test]
fn same_target_after_a_join() {
    check(
        include_str!("../../../../rustviz-plugin/tests/borrow_target_types_q_occ.rs"),
        &[
            (40, "rr is a mutable reference to n"),
            (63, "rr is a mutable reference to n"),
            (116, "rr is a mutable reference to n"),
        ],
        &[
            (40, "n or n"),
            (63, "n or n"),
            (116, "n or n"),
            (117, "n or n"),
        ],
    );
}

#[test]
fn capture_ends_before_storage_dead() {
    check(
        include_str!("../../../../rustviz-plugin/tests/borrow_target_types_q_occ.rs"),
        &[
            (51, "r can't be used until this reborrow ends"),
            (52, "r can't be used until this reborrow ends"),
            (79, "r can't be used until this reborrow ends"),
            (128, "r can't be used until this reborrow ends"),
        ],
        &[],
    );
}

#[test]
fn signature_differs_from_runtime_identity() {
    check(
        include_str!("../../../../rustviz-plugin/tests/identity_second.rs"),
        &[
            (6, "it tracks several loans through r"),
            (16, "The borrow checker kept a borrowed while r was in use"),
        ],
        &[(16, "r could refer to it")],
    );
}

#[test]
fn shared_vector_elements() {
    check(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/1715_nested_downgrade.rs"),
        &[
            (
                61,
                "If v holds a shared reference backed by the mutable borrow of a",
            ),
            (
                65,
                "If out holds a shared reference backed by the mutable borrow of b",
            ),
            (
                71,
                "If items holds a shared reference backed by the mutable borrow of c",
            ),
            (
                85,
                "The mutable borrow of a tracked through v ends here. Each element is a shared reference",
            ),
            (
                95,
                "The mutable borrow of b tracked through out ends here. Each element is a shared reference",
            ),
            (
                111,
                "The mutable borrow of c tracked through items ends here. Each element is a shared reference",
            ),
            (
                92,
                "the borrow checker ties this loan to out's lifetime even if execution skips the store",
            ),
        ],
        &[],
    );
}

#[test]
fn tuple_needs_both_successes() {
    check(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/1699_try_projected_place.rs"),
        &[
            (
                388,
                "If the `?` at L78:C11 succeeds: the value previously taken from *right is passed to the ? operator",
            ),
            (421, "If the `?`s at L78:C11 and L78:C21 succeed"),
            (421, "Ok payload taken from *left"),
        ],
        &[],
    );
}

#[test]
fn short_circuit_without_false_conjunction() {
    check(
        include_str!("../../../../rustviz-plugin/tests/known_bugs/1686_nested_chain.rs"),
        &[
            (
                142,
                "During the condition, v may be immutably borrowed by len and last. If the condition fails",
            ),
            (
                145,
                "During the condition, v may be immutably borrowed by len and last. If the condition fails",
            ),
            (114, "a test in the chain fails"),
        ],
        &[],
    );
}

#[test]
fn exhaustion_is_one_possible_exit() {
    check(
        include_str!("../../../../rustviz-plugin/tests/for_iterator_break_outer.rs"),
        &[
            (93, "If the iterator's next() returns None, the loop ends"),
            (101, "If the iterator's next() returns None, the loop ends"),
            (112, "If the iterator's next() returns None, the loop ends"),
            (123, "If the iterator's next() returns None, the loop ends"),
            (131, "If the iterator's next() returns None, the loop ends"),
        ],
        &[],
    );
}

#[test]
fn install_before_consumption() {
    let panel = check(
        include_str!("../../../../rustviz-plugin/tests/edition2024/chain_assign_then_move_603.rs"),
        &[
            (71, "z acquires ownership"),
            (71, "z's resource is moved to take"),
        ],
        &[(71, "z's resource is moved.")],
    );
    let text = tip(&panel, 71);
    assert!(text.find("z acquires").unwrap() < text.find("moved to take").unwrap());
}

#[test]
fn different_calls_named_len_end_different_loans() {
    check(
        include_str!("../../../../rustviz-plugin/tests/rv3_issues/1572_oneline_if_end_order_b.rs"),
        &[
            (
                24,
                "On the Else path: This mutable borrow ends when len returns",
            ),
            (24, "This shared borrow ends when len returns"),
        ],
        &[(24, "On the Else and If paths: This borrow ends")],
    );
}

#[test]
fn only_else_formats() {
    check(
        include_str!("../../../../rustviz-plugin/tests/join_below_arm_on_closing_row_1374.rs"),
        &[(
            331,
            "On the Else path: a shared reference to s is passed to println!",
        )],
        &[],
    );
}

#[test]
fn short_circuit_can_skip_second_try() {
    check(
        include_str!(
            "../../../../rustviz-plugin/tests/rv3_issues/1724_try_in_if_cond_assign_in_body.rs"
        ),
        &[
            (28, "If execution reaches the `?` on p: p's value is copied"),
            (
                28,
                "If execution reaches the `?` on p: the value previously taken from p is passed to the ? operator",
            ),
        ],
        &[],
    );
}

#[test]
fn read_only_field() {
    check(
        include_str!("../../../../rustviz-plugin/tests/book/c10_04_trait_default.rs"),
        &[(31, "This read-only borrow ends here")],
        &[],
    );
}

#[test]
fn some_holds_a_reference() {
    check(
        include_str!("../../../../rustviz-plugin/tests/ctor_cond_ref_value_1472.rs"),
        &[
            (545, "through the reference that ya can hold in Some"),
            (607, "A branch can store a reference to s2 in ym as Some"),
        ],
        &[],
    );
}

#[test]
fn numeric_arm() {
    check(
        include_str!("../../../../rustviz-plugin/tests/box_plain_contents_scope_end_929.rs"),
        &[(15, "Start of the 4 arm")],
        &[],
    );
}

#[test]
fn wildcard_arm() {
    check(
        include_str!("../../../../rustviz-plugin/tests/book/c6_10_match_guard.rs"),
        &[(37, "End of the wildcard arm")],
        &[],
    );
}

#[test]
fn error_arm_is_conditional() {
    check(
        include_str!("../../../../rustviz-plugin/tests/book/c9_01_result_match.rs"),
        &[(
            37,
            "On the Err(e) path, the error moves to e, so you can't use r as a whole",
        )],
        &[],
    );
}

// Cell::get has one receiver. Its input can be constrained by
// multiple loans even though the actual value was replaced.
#[test]
fn a_single_input_can_carry_several_loans() {
    check(
        include_str!("../../../../rustviz-plugin/tests/identity_cell_set.rs"),
        &[(6, "it tracks several loans through r")],
        &[
            (6, "the signature ties r to several inputs"),
            (6, "r could refer to more than one place"),
        ],
    );
}

// The exit connector is below a nested conditional. The move belongs
// to the outer pattern, not to the return or closing brace.
#[test]
fn a_distant_payload_move_keeps_its_source_line() {
    check(
        include_str!(
            "../../../../rustviz-plugin/tests/known_bugs/1585_unused_ref_binding_nested_return.rs"
        ),
        &[(
            129,
            "On the If let path, the Some payload of o2 moves to x4 (L34)",
        )],
        &[],
    );
}

// Each field has one producing Continue, and both feed the same
// Out::Pair construction on the second success edge.
#[test]
fn return_and_move_of_one_payload_share_a_sentence() {
    let panel = check(
        include_str!("../../../../rustviz-plugin/tests/rv3_review_value_results.rs"),
        &[
            (42, "If the `?`s at L38:C18 and L38:C22 succeed"),
            (
                42,
                "Move from the Ok payload taken from a to field 0 of the Pair in returned Ok",
            ),
            (
                42,
                "Move from the Ok payload taken from b to field 1 of the Pair in returned Ok",
            ),
        ],
        &[],
    );
    let words = tip(&panel, 42);
    assert_eq!(words.matches("field 0").count(), 1, "{words}");
    assert_eq!(words.matches("field 1").count(), 1, "{words}");
}
