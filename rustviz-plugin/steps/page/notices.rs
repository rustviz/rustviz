//! The inventory identifies one occurrence in its own function.
//! Unsupported neighbours must keep their individual explanations.
use super::draw;

fn examples(path: &str, text: &str, cases: &[(&str, &str, &str)]) {
    let p = draw(path);
    let entries = p["inventory"].as_array().unwrap();
    assert_eq!(entries.len(), cases.len());
    for (e, &(name, reason, snippet)) in entries.iter().zip(cases) {
        assert_eq!(e["name"], name);
        assert_eq!(e["drawn"], reason.is_empty(), "{name}");
        if reason.is_empty() {
            assert!(e.get("notice_site").is_none() && e["notice"].is_null());
            continue;
        }
        assert_eq!(e["notice"], reason, "{name}");
        if reason == "Outside" {
            assert!(snippet.is_empty() && e.get("notice_site").is_none());
            continue;
        }
        let at = &e["notice_site"];
        let start = at["start"].as_u64().unwrap() as usize;
        let end = at["end"].as_u64().unwrap() as usize;
        assert_eq!(&text[start..end], snippet, "{name}");
        assert_eq!(at["first"], text[..start].lines().count(), "{name}");
    }
}

#[test]
fn choices_in_receivers_fields_and_stores_leave_the_other_functions_drawn() {
    examples(
        "75/before_dot",
        include_str!("../75/before_dot.rs"),
        &[
            ("separate", "", ""),
            ("either", "ReceiverChoice", "(if c { a } else { b })"),
            (
                "count",
                "ReceiverChoice",
                "(match c {\n        true => a,\n        false => b,\n    })",
            ),
            ("part", "ReceiverChoice", "if c { a } else { b }"),
        ],
    );
    examples(
        "75/before_brackets",
        include_str!("../75/before_brackets.rs"),
        &[
            ("separate", "", ""),
            ("inline", "IndexedChoice", "(if c { a } else { b })"),
            ("inside", "IndexChoice", "if c { 0 } else { 1 }"),
        ],
    );
    let choice = "if c { 1 } else { 2 }";
    examples(
        "75/in_a_field",
        include_str!("../75/in_a_field.rs"),
        &[
            ("id", "", ""),
            ("named", "FieldChoice", choice),
            ("numbered", "IfArgument", choice),
            ("pair", "FieldChoice", choice),
        ],
    );
    examples(
        "75/through_a_star",
        include_str!("../75/through_a_star.rs"),
        &[
            ("id", "", ""),
            ("store", "StoreChoice", choice),
            ("local", "", ""),
        ],
    );
}

#[test]
fn a_choice_in_brackets_leaves_the_named_version_available() {
    examples(
        "65/chosen_index",
        include_str!("../65/chosen_index.rs"),
        &[
            ("separate", "", ""),
            ("inline", "IndexChoice", "if c { 0 } else { 1 }"),
        ],
    );
    examples(
        "65/choosing_start",
        include_str!("../65/choosing_start.rs"),
        &[
            ("separate", "", ""),
            ("inline", "IndexChoice", "if c { 0 } else { n }"),
        ],
    );
    examples(
        "65/choosing_end",
        include_str!("../65/choosing_end.rs"),
        &[
            ("separate", "", ""),
            (
                "inline",
                "IndexChoice",
                "match n {\n        0 => 1,\n        _ => 2,\n    }",
            ),
        ],
    );
    examples(
        "65/two_limits",
        include_str!("../65/two_limits.rs"),
        &[
            ("separate", "", ""),
            ("inline", "IndexChoice", "if c { 0 } else { 1 }"),
            ("inclusive", "IndexChoice", "if c { 0 } else { 1 }"),
        ],
    );
}

#[test]
fn early_exits_and_short_circuiting() {
    examples(
        "48/early",
        include_str!("../48/early.rs"),
        &[
            ("save", "", ""),
            ("before", "", ""),
            ("store", "EarlyReturn", "return"),
            ("twice", "And", "&&"),
            ("either", "Or", "||"),
            ("after", "", ""),
        ],
    );
}

#[test]
fn six_different_obstacles_between_two_ordinary_tests() {
    examples(
        "48/arm",
        include_str!("../48/arm.rs"),
        &[
            ("ordinary", "", ""),
            ("guard", "Guard", "x < 9"),
            ("adjacent", "PatternOr", "0 | 1"),
            ("through", "PatternRange", "2..=9"),
            ("same", "CoveredArm", "0x01"),
            ("all", "CoveredArm", "_"),
            ("name", "PatternConstant", "ONE"),
            ("other", "", ""),
        ],
    );
}

#[test]
fn a_second_call_and_a_different_source_both_have_drawings() {
    examples(
        "49/one_call",
        include_str!("../49/one_call.rs"),
        &[
            ("show", "", ""),
            ("once", "", ""),
            ("twice", "", ""),
            ("borrow_here", "", ""),
            ("old", "", ""),
            ("once_more", "", ""),
        ],
    );
}

#[test]
fn a_choice_of_references_from_calls_draws_both_arms() {
    examples(
        "63/optional_print",
        include_str!("../63/optional_print.rs"),
        &[("first", "", ""), ("show", "", ""), ("choose", "", "")],
    );
}

#[test]
fn an_inner_choice_can_still_be_in_result_position() {
    examples(
        "49/call_positions",
        include_str!("../49/call_positions.rs"),
        &[
            ("number", "", ""),
            ("direct", "", ""),
            ("in_sum", "IfArgument", "if c { 1 } else { 2 }"),
            (
                "block",
                "MatchArgument",
                "match c { true => 1, false => 2 }",
            ),
            ("unit", "", ""),
            ("nothing", "UnitArgument", "if c {}"),
            ("change", "", ""),
            ("delayed", "", ""),
        ],
    );
}

#[test]
fn distinguish_a_printing_call_from_a_calculated_argument() {
    examples(
        "50/print_length",
        include_str!("../50/print_length.rs"),
        &[
            ("length", "", ""),
            (
                "together",
                "FormatArgument",
                r#"println!("{}", list.len())"#,
            ),
            ("both", "FormatArgument", r#"println!("{}", list.len())"#),
            ("text", "FormatArgument", r#"format!("{sum}", sum = n + 1)"#),
        ],
    );
}

#[test]
fn the_same_operator_can_have_different_roles() {
    examples(
        "50/conditions",
        include_str!("../50/conditions.rs"),
        &[
            ("reversed", "", ""),
            ("earlier", "NotPosition", "!c"),
            ("string", "StringComparison", r#"s == "ready""#),
            ("method", "EmptyTest", "is_empty"),
            ("calculation", "CalculationChoice", "if c { 1 } else { 0 }"),
            ("surprise", "Unreachable", "unreachable!()"),
            ("number", "", ""),
        ],
    );
    examples(
        "49/used_by",
        include_str!("../49/used_by.rs"),
        &[
            ("id", "", ""),
            ("test", "TestChoice", "if c { true } else { false }"),
            ("assign", "", ""),
            ("done", "AssignmentValue", "if c { true } else { false }"),
            ("both", "AssignmentValue", "if c { true } else { false }"),
        ],
    );
}

#[test]
fn zero_repetitions_are_not_a_list_of_elements() {
    examples(
        "50/zero_times",
        include_str!("../50/zero_times.rs"),
        &[
            ("nothing", "", ""),
            ("written", "VectorElements", "vec![{ let n = 3; n }]"),
            ("zero", "VectorRepeat", "vec![2; 0]"),
            ("beside", "DropCall", "drop"),
        ],
    );
}

#[test]
fn a_prefix_of_one_operand_can_stand_first_in_the_test() {
    examples(
        "53/whole_test",
        include_str!("../53/whole_test.rs"),
        &[
            ("reverse", "", ""),
            ("first", "NotPosition", "!a"),
            ("left", "NotPosition", "!a"),
            ("right", "And", "&&"),
            ("alone", "Or", "||"),
            ("chain", "And", "&&"),
            ("twice", "", ""),
        ],
    );
    // Keep the membership failure although the displayed reason
    // detects a short circuit in the whole let chain.
    let records = super::super::checked("53/whole_test");
    assert_eq!(records[5]["written"]["Err"]["reason"], "PatternBinding");
    assert_eq!(records[5]["obstacle"]["kind"], "And");
}

#[test]
fn a_wildcard_can_be_required_after_every_named_variant() {
    examples(
        "54/variant_list",
        include_str!("../54/variant_list.rs"),
        &[
            ("away", "Outside", ""),
            ("here", "CoveredArm", "_"),
            (
                "twice",
                "CoveredArm",
                "std::sync::atomic::Ordering::Relaxed",
            ),
            ("closed", "CoveredArm", "_"),
            ("either", "", ""),
        ],
    );
}
