use super::*;

// MIR statements in these tests come from each fixture's NLL dump.
// operand_sequence checks both styles on the physical dot.
#[test]
fn transfer_order_takes_value_before_leaving_scope() {
    // bb5 moves _6 into _3. bb9 ends _6 and calls take(move _3).
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "break_out_after_move_1156");
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
    binding_visit(
        &rows,
        "q@L55:dot:",
        &[
            ("Consumed", "Point(At(bb5[1]))"),
            ("StorageEnd", "Point(At(bb9[0]))"),
            ("CopyBehavior", "Point(At(bb5[1]))"),
        ],
    );
    let point = doc
        .descendants()
        .find(|m| {
            m.attribute("data-rv-id")
                .is_some_and(|id| id.starts_with("q@L55:dot:"))
        })
        .unwrap();
    for (attr, end) in [
        (replay::TEXT, "q goes out of scope"),
        (replay::BRIEF, "q leaves scope"),
    ] {
        let words = point.attribute(attr).unwrap();
        assert!(
            words.find("moved into take").expect(words) < words.find(end).expect(words),
            "{words}"
        );
    }
}

#[test]
fn transfer_order_tuple_exchange() {
    // _8 = move _1, _6 = (move _7, move _8), _9 ultimately
    // takes _6.0. Only after this does _1 get the other element.
    operand_sequence(
        "destructure_cycle_1343",
        "a@L11",
        &[
            ("Consumed", "Point(At(bb2[6]))"),
            ("Store", "Point(At(bb6[0]))"),
        ],
    );
}

#[test]
fn transfer_order_if_let_new_value_is_tested() {
    // _6 = copy _4; _2 = move _6; _7 = copy _2; _5 = Gt(move _7, 0).
    operand_sequence(
        "edition2024/if_let_chain_assign",
        "z@L10",
        &[
            ("Handoff", "Point(At(bb2[5]))"),
            ("Copy", "Point(At(bb2[8]))"),
        ],
    );
}

#[test]
fn transfer_order_box_consumed_before_call_result() {
    // _4 = move _1. call_once(move _4, move _5) returns _3,
    // then bb1[2] passes _3 to drop.
    operand_sequence(
        "known_bugs/1623_fn_once_param_call",
        "f@b7_p2@L17",
        &[
            ("Consumed", "Point(At(bb0[3]))"),
            ("Relay", "Edge(bb0[6], bb1[0])"),
        ],
    );
}

#[test]
fn transfer_order_copy_while_reborrowed() {
    // _6 = &(*_2). index(move _6, 0) returns _5.
    // _0 = copy (*_5) uses the reborrow before its release.
    operand_sequence(
        "lifetime_inside_arg_1084",
        "b@L25",
        &[
            ("Result", "Point(At(bb3[0]))"),
            ("End", "Edge(bb3[0], bb3[1])"),
            ("CallerBoundary", "Edge(bb3[0], bb3[1])"),
        ],
    );
}

#[test]
fn transfer_order_local_before_field_borrow() {
    // _6 = move (_2.1: P), then _11 = &(_6.0: i32).
    operand_sequence(
        "literal_elem_binding_1281",
        "p.a@L24",
        &[
            ("Handoff", "Point(At(bb1[13]))"),
            ("Borrow", "Point(At(bb1[20]))"),
        ],
    );
}

#[test]
fn transfer_order_drop_rc_before_replacement() {
    // bb5 calls drop on the value just moved to _4.
    // Rc::new returns _5 and bb9 assigns _1 = move _5.
    operand_sequence(
        "p4_join_review",
        "p@L90",
        &[
            ("Consumed", "Point(At(bb5[2]))"),
            ("Store", "Point(At(bb9[0]))"),
        ],
    );
}

#[test]
fn transfer_order_copy_before_release_and_owner_drop() {
    // bb4 returns the index result _8, bb5 copies *_8 then drops _2.
    operand_sequence(
        "return_element_copy",
        "w@L26",
        &[
            ("Result", "Point(At(bb5[0]))"),
            ("End", "Edge(bb5[0], bb5[1])"),
            ("Drop", "Point(At(bb5[5]))"),
        ],
    );
}

#[test]
fn transfer_order_call_before_try_success() {
    // Both call_once operands move _4 first. Only the Continue
    // edge from bb2 transfers the payload, _13 or _14, in bb5.
    for (mark, call_input) in [
        ("c@b23_p9@L95", "Point(At(bb0[6]))"),
        ("c@b25_p10@L103", "Point(At(bb0[7]))"),
    ] {
        operand_sequence(
            "rv3_closure_call_results",
            mark,
            &[("Consumed", call_input), ("Handoff", "Point(At(bb5[2]))")],
        );
    }
}

#[test]
fn transfer_order_guard_runs_again_after_restore() {
    // The real edges from bb3 and bb5 take bb8 and bb7.
    // bb19 assigns _2 = move _13, then a failed guard can
    // reach bb23, bb2, bb6, bb5 and only then bb7.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "rv3_issues/1805_guard_move_then_reassign");
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
    let prefix = "s@L4:dot:";
    let events = rows
        .iter()
        .filter(|r| {
            r["mark"].as_str().unwrap().starts_with(prefix)
                && matches!(
                    r["fact"]["kind"].as_str(),
                    Some("Consumed" | "Store" | "Handoff")
                )
        })
        .cloned()
        .collect::<Vec<_>>();
    binding_visit(
        &events,
        prefix,
        &[
            ("Consumed", "Point(At(bb8[4]))"),
            ("Store", "Point(At(bb19[0]))"),
            ("Handoff", "Point(At(bb19[0]))"),
            ("Consumed", "Point(At(bb7[4]))"),
            ("Store", "Point(At(bb12[0]))"),
            ("Handoff", "Point(At(bb12[0]))"),
        ],
    );
    for style in ["explain", "brief"] {
        for (j, action) in events.iter().enumerate() {
            let prefix = if j < 3 {
                "When 0 matches, "
            } else {
                "With the second pattern, "
            };
            let text = action[style].as_str().unwrap();
            assert!(text.starts_with(prefix), "{text}");
        }
    }
}

#[test]
fn transfer_order_field_taken_before_rebuilding_tuple() {
    // _5 = move _1.1, then _1 = (move _4, move _5).
    operand_sequence(
        "self_field_reassign_1411",
        "t.1@L28",
        &[
            ("Move", "Point(At(bb5[1]))"),
            ("Handoff", "Point(At(bb5[1]))"),
            ("Handoff", "Point(At(bb6[0]))"),
            ("Store", "Point(At(bb6[0]))"),
        ],
    );
}

#[test]
fn transfer_order_field_taken_before_rebuilding_in_branch() {
    // _7 = move _2.0, then _2 = (move _7, move _8).
    operand_sequence(
        "struct_reassign_from_self_1508",
        "t@b14_p1.0@L64",
        &[
            ("Move", "Point(At(bb5[1]))"),
            ("Handoff", "Point(At(bb5[1]))"),
            ("Handoff", "Point(At(bb7[0]))"),
            ("Store", "Point(At(bb7[0]))"),
        ],
    );
}

#[test]
fn transfer_order_copy_prepared_for_reborrow() {
    // _8 = copy _9, _4 = &(*_8) and the join puts _4 in Some.
    operand_sequence(
        "known_bugs/1662_arm_loan_kinds",
        "right@L53",
        &[
            ("Handoff", "Point(At(bb2[4]))"),
            ("Borrow", "Point(At(bb2[6]))"),
        ],
    );
}

#[test]
fn transfer_order_copy_before_parameter_ends() {
    // _7 = copy (*_3) and _18 = copy (*_6) respectively.
    // The LastUse clause also reports the end on the outgoing edge.
    for (file, mark, point) in [
        ("param_patterns", "n@b7_p0@L8", "Point(At(bb1[3]))"),
        ("param_ref_binding_own", "z@L25", "Point(At(bb4[5]))"),
    ] {
        operand_sequence(file, mark, &[("Copy", point), ("LastUse", point)]);
    }
}

#[test]
fn transfer_order_index_glyph_before_copy() {
    // _6 = &(*_2); _5 = Index::index(move _6, 0); _0 = copy (*_5).
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "lifetime_inside_arg_1084");
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
    let find = |kind: &str, point: &str| {
        rows.iter()
            .find(|r| {
                r["panel"] == "timeline"
                    && r["fact"]["kind"] == kind
                    && r["mark"].as_str().unwrap().starts_with("b@L25:")
                    && r["witness"] == point
            })
            .unwrap()
    };
    let input = find("Borrow", "Point(At(bb2[3]))");
    let copy = find("Result", "Point(At(bb3[0]))");
    let end = find("End", "Edge(bb3[0], bb3[1])");
    assert_eq!(input["fact"]["loan"], end["fact"]["loan"]);
    assert_eq!(input["before_dot"], copy["id"].to_string());
}

#[test]
fn transfer_order_cloned_result_after_return() {
    // _11 = Clone::clone(move _12) returns on 3[4] -> 4[0];
    // drop takes _11 at 4[1]. In the second example, insert takes
    // _23 after its other argument has moved from _20 into _25.
    for (file, stem, at, edge, receive, last) in [
        (
            "exit_return_after_nested_if",
            "t@L9:",
            "Point(At(bb3[3]))",
            "Edge(bb3[4], bb4[0])",
            "bb4[1]",
            "End",
        ),
        (
            "nfix1_neon_p40_argument_owner",
            "k@L12:",
            "Point(At(bb12[6]))",
            "Edge(bb12[7], bb13[0])",
            "bb13[3]",
            "CopyBehavior",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (svg, rows) = render(dir.path(), file);
        let doc = Document::parse(&svg).unwrap();
        assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
        let find = |kind: &str| {
            rows.iter()
                .find(|r| {
                    r["panel"] == "timeline"
                        && r["fact"]["kind"] == kind
                        && r["mark"].as_str().unwrap().starts_with(stem)
                })
                .unwrap()
        };
        let (input, end, relay) = (find("Borrow"), find("End"), find("Relay"));
        assert_eq!(input["witness"], at);
        assert_eq!(end["witness"], edge);
        assert_eq!(relay["witness"], edge);
        assert_eq!(relay["route"].as_array().unwrap().last().unwrap(), receive);
        assert_eq!(input["fact"]["loan"], end["fact"]["loan"]);
        assert_eq!(relay["mark"], input["mark"]);
        assert_eq!(find(last)["mark"], end["mark"]);
        assert_eq!(
            input["before_dot"],
            format!("{} a{}", end["id"], find(last)["id"])
        );
    }
}

// The issuing glyph is merged into both targets by the viewer.
// Assert each timeline fragment and the exact insertion boundary.
// A call's input has to precede the first use through its loan.
fn call_before_effects(file: &str, stem: &str, at: &str, expected: &[(&str, &str)]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), file);
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
    let find = |role: &str, kind: &str, witness: &str| {
        let key = format!("{stem}:{role}:");
        let mut found = rows.iter().filter(|r| {
            r["panel"] == "timeline"
                && r["fact"]["kind"] == kind
                && r["witness"] == witness
                && r["mark"].as_str().unwrap().starts_with(&key)
        });
        let r = found.next().unwrap();
        assert!(found.next().is_none());
        r
    };
    let input = find("call", "Borrow", at);
    let &(kind, point) = expected.first().unwrap();
    let first = find("dot", kind, point);
    let &(_, exit) = expected.last().unwrap();
    let end = find("dot", "End", exit);
    assert_eq!(input["fact"]["loan"], end["fact"]["loan"]);
    assert_eq!(input["before_dot"], first["id"].to_string(), "{file}");
    let dot = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == first["mark"].as_str())
        .unwrap();
    for (attr, style) in [(replay::TEXT, "explain"), (replay::BRIEF, "brief")] {
        let mut suffix = dot.attribute(attr).unwrap();
        for &(role, witness) in expected {
            let effect = find("dot", role, witness);
            assert_eq!(effect["node"], first["node"]);
            // The DOM attribute is the HTML that the viewer reads.
            let phrase = effect[style]
                .as_str()
                .unwrap()
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            assert!(!phrase.is_empty());
            suffix = suffix
                .split_once(&phrase)
                .unwrap_or_else(|| panic!("{file} {phrase} in {suffix}"))
                .1;
        }
    }
    if kind == "CallerBoundary" {
        assert_eq!(
            format!("Point(At({}))", first["last_read"].as_str().unwrap()),
            at
        );
    }
}

#[test]
fn transfer_order_index_read_not_release() {
    // bb0[2] creates &(*_1). The call at [3] returns _2. bb1[0]
    // copies *_2 into _0. This direct use of _1 is at the reborrow.
    call_before_effects(
        "return_element_copy",
        "v@b11_p1@L20",
        "Point(At(bb0[2]))",
        &[
            ("CallerBoundary", "Edge(bb1[0], bb1[1])"),
            ("Result", "Point(At(bb1[0]))"),
            ("End", "Edge(bb1[0], bb1[1])"),
        ],
    );
}

#[test]
fn transfer_order_index_write_not_release() {
    // _5 = &mut (*_1) precedes IndexMut::index_mut(move _5, 0).
    // bb1[1] drops *_4 and bb2[0] installs the replacement there.
    call_before_effects(
        "index_assign_through_ref",
        "dst@L13",
        "Point(At(bb0[4]))",
        &[
            ("CallerBoundary", "Edge(bb2[0], bb2[1])"),
            ("IndirectWrite", "Point(At(bb2[0]))"),
            ("End", "Edge(bb2[0], bb2[1])"),
        ],
    );
}

#[test]
fn transfer_order_index_result_before_end() {
    // _33 = &_4. Index::index(move _33, move _34) returns _32.
    // _31 = &(*_32) in bb18 keeps the earlier borrow live.
    call_before_effects(
        "geometry_1907/rv3_1907_1127_38_arrow_along_leg",
        "s@L10",
        "Point(At(bb17[3]))",
        &[
            ("Result", "Edge(bb17[6], bb18[0])"),
            ("End", "Edge(bb18[3], bb18[4])"),
        ],
    );
}

#[test]
fn transfer_order_success_before_flagged_drop() {
    // bb10[1] takes Continue.0 into _14, [2] moves _14 into _7.
    // bb13[1] checks the old _2 and bb14[0] assigns _7 into _2.
    operand_sequence(
        "exit_maybe_moved_1194",
        "t@L25",
        &[
            ("Consumed", "Point(At(bb10[2]))"),
            ("Drop", "Point(At(bb13[1]))"),
            ("Store", "Point(At(bb14[0]))"),
            ("Handoff", "Point(At(bb14[0]))"),
        ],
    );
}

#[test]
fn transfer_order_success_before_tuple_store() {
    // _11 = move ((_5 as Continue).0), _4 = move _11.
    // Only then is _2 initialized with (move _3, move _4).
    operand_sequence(
        "try_reassign_1151",
        "pair.1@L65",
        &[
            ("Consumed", "Point(At(bb6[2]))"),
            ("Handoff", "Point(At(bb9[1]))"),
            ("Store", "Point(At(bb9[1]))"),
        ],
    );
}

#[test]
fn transfer_order_guard_borrow_has_its_own_end() {
    // _6 = &_5. Loan 1 lives from bb6[3] to bb6[13] inclusive.
    // The guard reads through _6 at [13], then Deref consumes _14.
    operand_sequence(
        "match_guard_temporary_1167",
        "s@L26",
        &[
            ("Borrow", "Point(At(bb6[3]))"),
            ("Borrow", "Point(At(bb6[13]))"),
            ("End", "Edge(bb6[13], bb6[14])"),
            ("Relay", "Edge(bb6[14], bb7[0])"),
            ("End", "Edge(bb7[2], bb8[0])"),
        ],
    );
}

#[test]
fn transfer_order_prepared_result_describes_the_store() {
    // vec! prepares the new vector at bb7[1]. The old vector is
    // dropped at bb8[1]. The actual delivery is bb9[0].
    operand_sequence(
        "holder_borrows_1094",
        "o@L28",
        &[
            ("Drop", "Point(At(bb8[1]))"),
            ("Result", "Edge(bb7[1], bb8[0])"),
        ],
    );
}

#[test]
fn transfer_order_replaced_holder_on_assignment() {
    // bb9[2] assigns _3 = move _8. The old value of slot
    // stops carrying the reborrow when this update takes effect.
    operand_sequence(
        "vfix2_loop_cursor_insert",
        "slot@L14",
        &[
            ("End", "Edge(bb9[2], bb9[3])"),
            ("Store", "Point(At(bb9[2]))"),
        ],
    );
}

// MIR for both programs stores the shared loan of s before passing
// it to Index::index. The &str result supplies a field inside Some.
// The arrow echoes the input proof on the shared call and dot.
fn check_index_echo(fixture: &str, arrow: &str, operator: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), fixture);
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
    let echo = rows.iter().find(|p| p["mark"] == arrow).unwrap();
    let link = &echo["fact"]["label"]["Related"];
    assert_eq!(link["reason"], "same loan and lender");
    let original = rows.iter().find(|q| q["id"] == link["original"]).unwrap();
    assert_eq!(original["fact"]["kind"], "Borrow");
    assert_eq!(original["role"], "call");
    let target = doc.descendants().find(|p| p.attribute("data-rv-id") == Some(arrow)).unwrap();
    for (key, attr, lead) in [
        ("explain", replay::TEXT, "Rust borrows s immutably for"),
        ("brief", replay::BRIEF, "Immutable borrow of s for"),
    ] {
        let expected = format!("{lead} {operator}. Indexing returns a temporary reference.");
        assert_eq!(original[key], expected);
        assert_eq!(echo[key], expected);
        assert_eq!(target.attribute(attr), Some(expected.as_str()));
    }
}

#[test]
fn indexed_field_scope_keeps_the_return_and_loan() {
    check_index_echo("pattern_struct_fields_scope", "s>e@L15:arrow:static_borrow", "s[1..]");
}

#[test]
fn indexed_ref_field_keeps_the_return_and_loan() {
    check_index_echo("pattern_struct_ref_fields", "s>o@L10:arrow:static_borrow", "s[3..]");
}
