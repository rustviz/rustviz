//! A StorageDead kill in Borrows can coexist with a live NLL region.
//! Match the actual receiving binding or receiver. Do not turn the
//! disappearance of a temporary into a release of the original lender.
use super::{render, render_source, replay, Document, Value};

const FULL: &str = "Rust stops tracking this reborrow through the temporary reference. The reborrow’s lifetime continues.";
const SHORT: &str =
    "Tracking through the temporary reference ends. The reborrow’s lifetime continues.";

fn timeline(fixture: &str) -> Vec<Value> {
    let d = tempfile::tempdir().unwrap();
    let (svg, records) = render(d.path(), fixture);
    assert_eq!(
        replay::audit(&Document::parse(&svg).unwrap(), &svg, &records, &records),
        Ok(())
    );
    records
        .into_iter()
        .filter(|p| p["panel"] == "timeline")
        .collect()
}

fn source(src: &str) -> Vec<Value> {
    let d = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(d.path(), "continued", src, false);
    let records = side["records"].as_array().unwrap();
    assert_eq!(
        replay::audit(&Document::parse(&svg).unwrap(), &svg, records, records),
        Ok(())
    );
    records
        .iter()
        .filter(|p| p["panel"] == "timeline")
        .cloned()
        .collect()
}

fn cut(record: &Value, issue: &str, dead: &str, base: usize) {
    let proof = record["evidence"].as_str().unwrap();
    assert!(proof.contains(&format!("issued at {issue}")), "{proof}");
    assert!(
        proof.contains(&format!("{dead} StorageDead(_{base})")),
        "{proof}"
    );
    assert!(proof.contains("region continues"), "{proof}");
    for key in ["explain", "brief"] {
        let words = record[key].as_str().unwrap();
        assert!(words.contains("through the temporary"), "{words}");
        assert!(
            words.contains("lifetime continues.")
                || words.contains("reborrow outlasts tracking through the temporary"),
            "{words}"
        );
        assert!(words.split_whitespace().count() <= 25, "{words}");
        assert!(!words.contains("borrow ends here"), "{words}");
    }
}

fn store<'a>(records: &'a [Value], name: &str, issue: &str, dead: &str, base: usize) -> &'a Value {
    let mut rows = records.iter().filter(|p| {
        p["fact"]["kind"] == "Store"
            && p["fact"]["dest"]["name"] == name
            && p["witness"] == format!("Point(At({issue}))")
    });
    let r = rows.next().unwrap();
    assert!(rows.next().is_none());
    cut(r, issue, dead, base);
    assert!(
        r["explain"].as_str().unwrap().ends_with(FULL)
            || r["explain"].as_str().unwrap().ends_with(SHORT)
    );
    assert!(r["brief"].as_str().unwrap().ends_with(SHORT));
    r
}

#[test]
fn conditional_source_remains_borrowed_through_m() {
    // Both paths initialize _4. The join first sets _3 = &mut (*_4).
    // StorageDead(_4) kills that BorrowIndex, but m.push follows it.
    let rows = timeline("assign_branch_reborrow_arm_1431");
    let m = store(&rows, "m", "bb6[0]", "bb6[4]", 4);
    assert_eq!(
        m["explain"],
        format!("m now holds a mutable reference. {FULL}")
    );
    assert_eq!(m["brief"], format!("m gets a mutable reference. {SHORT}"));
    // The independently named branch holder w has a different end.
    assert!(rows.iter().any(|p| p["fact"]["kind"] == "End"
        && p["witness"] == "Edge(bb4[6], bb4[7])"
        && p["explain"].as_str().unwrap().contains("through w")));
}

#[test]
fn two_call_results_keep_their_own_cuts() {
    let rows = timeline("borrow_through_chain_1266");
    store(&rows, "xw", "bb6[0]", "bb6[5]", 5);
    store(&rows, "r", "bb21[0]", "bb21[4]", 30);
}

#[test]
fn projected_parts_can_share_the_temporary_storage_end() {
    let rows = timeline("whole_struct_borrow_fields_1130_1193");
    for (name, issue, at, local) in [
        ("a", "bb4[6]", "bb4[9]", 6),
        ("b", "bb4[8]", "bb4[9]", 6),
        ("x", "bb10[6]", "bb10[9]", 16),
        ("y", "bb10[8]", "bb10[9]", 16),
    ] {
        let r = store(&rows, name, issue, at, local);
        assert!(r["mark"].as_str().unwrap().starts_with(&format!("{name}@")));
    }
}

#[test]
fn reborrow_of_a_box_payload() {
    let rows = timeline("coerced_reborrow_arrow_926");
    // _3 = &mut (*(*_4)), not a transfer of the Box itself.
    store(&rows, "s", "bb1[7]", "bb1[10]", 4);
}

#[test]
fn match_prefix_is_preserved_on_the_receipt() {
    let rows = timeline("let_else_nested_exit_1500");
    let y = store(&rows, "y", "bb5[1]", "bb5[2]", 7);
    assert_eq!(
        y["explain"],
        format!("When Rust matches Some, y now holds a mutable reference. {FULL}")
    );
    assert_eq!(
        y["brief"],
        format!("When Rust matches Some, y gets a mutable reference. {SHORT}")
    );
}

#[test]
fn retained_shared_reference_has_a_tracking_cut_too() {
    let rows = timeline("shared_ref_holding_mut_loan_1122");
    let xw = store(&rows, "xw", "bb6[0]", "bb6[5]", 5);
    assert_eq!(
        xw["explain"],
        format!("xw now holds an immutable reference. {FULL}")
    );
    assert_eq!(
        xw["brief"],
        format!("xw gets an immutable reference. {SHORT}")
    );
}

#[test]
fn two_loop_break_receipts_are_separate() {
    let rows = timeline("loop_break_ref_lender");
    for (issue, dead, base) in [("bb5[3]", "bb5[5]", 5), ("bb5[4]", "bb5[6]", 4)] {
        let r = store(&rows, "r", issue, dead, base);
        for s in ["explain", "brief"] {
            assert!(r[s].as_str().unwrap().starts_with("When i == 3, "));
        }
    }
}

#[test]
fn pending_let_retains_its_later_line() {
    let rows = timeline("p4_owner_segments");
    let edit = store(&rows, "edit", "bb4[4]", "bb4[5]", 9);
    assert_eq!(
        edit["explain"],
        format!(
            "In the else branch, edit holds a mutable reference once the let ends on L22. {SHORT}"
        )
    );
}

#[test]
fn deref_input_is_distinct_from_its_output() {
    let rows: Vec<_> = timeline("deref_coercion_holders")
        .into_iter()
        .filter(|p| p["body"] == 10)
        .collect();
    store(&rows, "r", "bb2[0]", "bb2[5]", 3);
    let input = rows
        .iter()
        .find(|p| p["fact"]["kind"] == "Result" && p["fact"]["via"]["Deref"]["borrow"] == "bb1[6]")
        .unwrap();
    cut(input, "bb1[6]", "bb2[4]", 5);
    for key in ["explain", "brief"] {
        let s = input[key].as_str().unwrap();
        assert!(
            s.contains("DerefMut") && s.contains("input reborrow"),
            "{s}"
        );
    }
}

#[test]
fn branch_and_tuple_component_are_not_paired_by_spelling() {
    for (fixture, body, name, issue, dead, base) in [
        ("borrow_target_types_q_occ", 8, "rr", "bb2[2]", "bb2[3]", 7),
        (
            "box_deref_reborrow_holders",
            11,
            "q.1",
            "bb1[5]",
            "bb1[10]",
            4,
        ),
        (
            "ctor_cond_assign_holder_1470",
            6,
            "the Some payload of mq",
            "bb5[2]",
            "bb5[3]",
            10,
        ),
    ] {
        let rows = timeline(fixture);
        let receipt = rows
            .iter()
            .find(|p| {
                p["body"] == body
                    && p["fact"]["kind"] == "Handoff"
                    && p["fact"]["delivery"]["destination"]["Binding"]["dest"]["name"] == name
                    && p["fact"]["delivery"]["origin"]["Borrow"]["issue"] == issue
            })
            .unwrap();
        cut(receipt, issue, dead, base);
        if base != 4 {
            assert!(receipt["explain"]
                .as_str()
                .unwrap()
                .starts_with("In the else branch, "));
        }
    }
}

#[test]
fn ordinary_binding_and_direct_reborrow_need_no_extra_cut() {
    let rows=source("fn f(c:bool) { let mut a=1; let mut b=2; let m:&mut i32=if c {let w=&mut a;w}else{&mut b}; *m+=1; let t=&mut a; *t+=1; }");
    let results: Vec<_> = rows
        .iter()
        .filter(|p| {
            p["explain"]
                .as_str()
                .unwrap()
                .contains("through the temporary reference")
        })
        .collect();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["fact"]["dest"]["name"], "m");
    assert!(rows
        .iter()
        .any(|p| p["mark"].as_str().unwrap().starts_with("t@")));
}

#[test]
fn moved_reference_before_the_conditional_payload() {
    for (name, body, start, issue, cut, local) in [
        (
            "cond_holder_local_ref_1475",
            3,
            "bb17[5]",
            "bb17[7]",
            "bb17[8]",
            37,
        ),
        (
            "ctor_cond_ref_value_1472",
            6,
            "bb5[5]",
            "bb5[7]",
            "bb5[8]",
            10,
        ),
    ] {
        let rows = timeline(name);
        let transfer = rows
            .iter()
            .find(|p| {
                p["body"] == body
                    && p["fact"]["delivery"]["source_side"] == true
                    && p["witness"] == format!("Point(At({start}))")
                    && p["fact"]["delivery"]["reborrow"] == issue
            })
            .unwrap();
        let evidence = transfer["evidence"].as_str().unwrap();
        assert!(
            evidence.contains(&format!(
                "issued at {issue} through _{local} → {cut} StorageDead(_{local})"
            )),
            "{evidence}"
        );
        assert!(transfer["scope_anchor"].is_null());
        assert!(transfer["standalone"].is_null());
        for style in ["explain","brief"] {
            let line = transfer[style].as_str().unwrap();
            assert!(line.starts_with("In the else branch, "), "{line}");
            assert!(
                line.contains("moved from") && line.contains("Some payload"),
                "{line}"
            );
            assert!(
                line.ends_with("The reborrow outlasts tracking through the temporary."),
                "{line}"
            );
            assert!(line.split_whitespace().count() <= 25);
        }
    }
}

#[test]
fn inner_cut_and_join_are_different_operations() {
    let rows: Vec<_> = timeline("one_line_nested_fork_1278")
        .into_iter()
        .filter(|p| p["body"] == 6)
        .collect();
    let loan = rows
        .iter()
        .find(|p| {
            p["body"] == 6 && p["fact"]["kind"] == "Borrow" && p["witness"] == "Point(At(bb4[1]))"
        })
        .unwrap();
    cut(loan, "bb4[2]", "bb4[3]", 10);
    let other = store(&rows, "r", "bb5[0]", "bb5[2]", 8);
    for key in ["explain", "brief"] {
        let inner = loan[key].as_str().unwrap();
        assert!(
            inner.starts_with("When c is false and d is false, "),
            "{inner}"
        );
        assert!(inner.contains("requires mut on h"), "{inner}");
        let joined = other[key].as_str().unwrap();
        assert!(joined.starts_with("When c is false, r "), "{joined}");
        assert!(rows.iter().any(|p| p["body"] == 6
            && p["fact"]["kind"] == "Store"
            && p["witness"] == "Point(At(bb1[0]))"
            && p[key].as_str().unwrap().starts_with("When c is true, r ")
            && !p[key].as_str().unwrap().contains("tracking")));
    }
}

#[test]
fn conditional_aggregate_tracks_a_reborrow_on_one_arm() {
    let rows = timeline("cond_holder_moved_1464");
    let loan = rows
        .iter()
        .find(|p| {
            p["body"] == 3 && p["fact"]["kind"] == "Borrow" && p["witness"] == "Point(At(bb20[1]))"
        })
        .unwrap();
    cut(loan, "bb20[2]", "bb20[3]", 35);
    for key in ["explain", "brief"] {
        let s = loan[key].as_str().unwrap();
        assert!(
            s.starts_with("In the else branch, ") && s.contains("requires mut on m2"),
            "{s}"
        );
    }
    assert!(rows.iter().any(|p| p["explain"].as_str().unwrap().contains(
        "the Some payload of kc receives a mutable reference to m2 once the let ends on L23."
    )));
}

#[test]
fn field_of_the_index_result_and_return_operand_have_distinct_ends() {
    let rows = timeline("return_nested_place");
    let ret = rows
        .iter()
        .find(|p| {
            p["body"] == 30 && p["fact"]["kind"] == "Handoff" && p["witness"] == "Point(At(bb1[5]))"
        })
        .unwrap();
    let proof = ret["evidence"].as_str().unwrap();
    for step in [
        "issued at bb1[1] through _4 → bb1[3] StorageDead(_4)",
        "issued at bb1[5] killed by bb1[6] StorageDead(_2)",
    ] {
        assert!(proof.contains(step), "{proof}");
    }
    for key in ["explain", "brief"] {
        let s = ret[key].as_str().unwrap();
        assert!(
            s.contains("ps[0].x")
                && s.contains("reborrow")
                && s.to_ascii_lowercase().contains("mutabl"),
            "{s}"
        );
        assert!(
            s.ends_with(
                "Tracking through the indexing result and the final temporary ends before return."
            ),
            "{s}"
        );
        assert!(s.split_whitespace().count() <= 25);
    }
}

#[test]
fn pending_block_and_static_lender_keep_separate_tracking() {
    store(
        &timeline("assign_block_reborrow_1486"),
        "x2",
        "bb1[8]",
        "bb1[11]",
        3,
    );
    store(
        &timeline("ref_static_lender_mut"),
        "r",
        "bb0[5]",
        "bb0[7]",
        2,
    );
}
