//! End-to-end contract tests exercise the installed plugin. Keep these
//! inputs outside tests/*.rs of the plugin so the drawing census is stable.
use serde_json::Value;
use std::{fs, process::Command};

fn render(src: &str, oracle: bool, contract: bool, file: bool) -> Value {
    render_mode(src, oracle, contract, file, "")
}

fn render_mode(src: &str, oracle: bool, contract: bool, file: bool, computed: &str) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("Cargo.toml"), "[package]\nname=\"user-code\"\nversion=\"0.1.0\"\nedition=\"2024\"\n").unwrap();
    fs::write(root.join("rust-toolchain.toml"), include_str!("../rust-toolchain.toml")).unwrap();
    fs::write(root.join("src/lib.rs"), src).unwrap();
    let mut cmd = Command::new("cargo");
    cmd.arg("rv-plugin")
        .current_dir(root)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("RV3_FACTS")
        .env("RV3_ORACLE", if oracle { "1" } else { "0" })
        .env("RV3_CONTRACT", if contract { "1" } else { "0" });
    if computed == "default" {
        cmd.env_remove("RV3_CLAIMS_COMPUTED");
    } else {
        cmd.env("RV3_CLAIMS_COMPUTED", computed);
    }
    let path = root.join("facts.json");
    if file {
        cmd.env("RV3_FACTS", &path);
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let rv: Value = serde_json::from_slice(&out.stdout).unwrap();
    if file {
        assert_eq!(serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap(), rv["facts"]);
    }
    rv
}
fn claims(rv: &Value) -> impl Iterator<Item = &Value> {
    let sc = &rv["facts"]["text_claims"];
    assert_eq!(sc["version"], 1);
    assert_eq!(sc["errors"], serde_json::json!([]));
    sc["records"].as_array().unwrap().iter().flat_map(|r| r["claims"].as_array().unwrap())
}

#[test]
fn final_homes_and_gates() {
    let src = r#"
fn take(x:String) { println!("{x}"); }
fn demo(c:bool, s:String) {
    let δ = if c {
        String::from("one")
    } else {
        String::from("two")
    };
    let r = &δ;
    println!("{r}");
    let t = s;
    take(t);
    take(δ);
}
"#;
    let off = render(src, false, false, false);
    assert!(off["facts"]["text_claims"].is_null());
    let on = render(src, true, false, false);
    for k in ["timeline_panel", "code_panel"] {
        assert_eq!(off[k], on[k])
    }
    let contract = render(src, false, true, false);
    assert!(contract["timeline_panel"].as_str().unwrap().contains(" data-rv-claim="));
    // The ABI input and first sample coincide at bb0[0]. That
    // segment cannot borrow evidence from the later joined run.
    assert_eq!(at_ordinal(&contract, 11)["witness"], "Point(Before(bb0[0]))");
    assert_eq!(at_ordinal(&contract, 11)["audit"], "supported");
    assert_eq!(at_ordinal(&contract, 15)["audit"], "supported");
    // s is still live after the join, both results reach the ForLet completion,
    // the move into take goes via a temporary, and r has storage death
    // despite having no destructor.
    for (template, needle) in
        [("owns", "Before(bb3[1])"), ("init.staged", "Span"), ("moved", "Union"), ("scope_end", "Point")]
    {
        assert!(
            claims(&contract).any(|c| c["template"] == template
                && c["audit"] == "supported"
                && c["witness"].as_str().unwrap().contains(needle)),
            "{template}"
        );
    }
    assert_eq!(contract["facts"]["text_claims"], on["facts"]["text_claims"]);
    let dumped = render(src, false, true, true);
    assert!(dumped["facts"]["contract"].is_object());
}

#[test]
fn only_asserted_arms_count() {
    let rv =
        render(include_str!("../../rustviz-plugin/tests/let_else_borrow_ends_in_else_1573.rs"), true, false, false);
    // bb0[1] reborrows s. The outer false leg bypasses the later read,
    // while on the inner failure path println! reads s again.
    let c = claims(&rv).find(|c| c["function"] == "in_an_arm" && c["template"] == "last_use.path").unwrap();
    assert_eq!(c["witness"], "Point(At(bb0[1]))");
    assert_eq!(c["stated"]["force"], "Conditional");
    assert_eq!(c["selected"], serde_json::json!([0]));
    assert_eq!(c["support"]["no"], serde_json::json!([2]));
    assert_eq!(c["audit"], "supported");
    assert!(claims(&rv)
        .any(|c| c["function"] == "in_an_arm" && c["stated"]["force"] == "Existential" && c["audit"] == "supported"));
}

#[test]
fn branch_operand_has_its_own_condition() {
    // bb2 selects bb3 (_5 = move _2) or bb4 (_5 = move _3).
    // Both continue to bb5, which passes _5 to take. The other arm
    // reaches the call without moving the first arm's source.
    let rv = render(include_str!("../../rustviz-plugin/tests/rv3_m0_value_identity.rs"), true, false, false);
    let (record, claim) = rv["facts"]["text_claims"]["records"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|r| {
            r["claims"]
                .as_array()?
                .iter()
                .find(|c| c["function"] == "branch_value" && c["template"] == "moved" && c["subject"]["binding"] == 2)
                .map(|c| (r, c))
        })
        .unwrap();
    assert_eq!(claim["stated"]["force"], "Conditional");
    assert_eq!(record["qualifier"], "On the path where it is the branch's value");
    assert!(record["qualifier_range"].is_array());
    assert_eq!(claim["witness"], "Union([Point(At(bb3[0])), Point(At(bb5[1]))])");
    assert!(!claim["support"]["no"].as_array().unwrap().is_empty());
    assert!(claim["audit"] == "supported" || claim["audit"] == "unassessed");
}

#[test]
fn break_value_condition_is_not_a_switch_arm() {
    let rv = render(include_str!("../../rustviz-plugin/tests/loop_break_value_moved.rs"), true, false, false);
    let r = rv["facts"]["text_claims"]["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["claims"][0]["template"] == "moved")
        .unwrap();
    assert_eq!(r["qualifier"], "If the loop ends through the `break` at L8");
    assert!(r["qualifier_range"].is_array());
    assert_eq!(r["claims"][0]["stated"]["force"], "Conditional");
    // This break is unconditional in the MIR. The words still name an
    // exit event for which the branch/arm language has no guard.
    assert_eq!(r["claims"][0]["audit"], "unassessed");
}

// B2, ordinals are zero-based in the timeline panel. They identify the
// displayed occurrence under test, never the source of a MIR fact.
fn at_ordinal(rv: &Value, index: usize) -> &Value {
    &rv["facts"]["text_claims"]["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["panel"] == "timeline" && r["ordinal"] == index && !r["claims"][0].is_null())
        .unwrap()["claims"][0]
}

macro_rules! contract_fixture {
    ($file:literal) => {
        render(include_str!(concat!("../../rustviz-plugin/tests/", $file, ".rs")), false, true, false)
    };
}

#[test]
fn b2_book_join() {
    // The join and the stop both sample bb15[0]. The following drop
    // of _1 at bb15[1] is outside the L7–8 stroke.
    let rv = contract_fixture!("book/c8_03_vec_get_match");
    let c = at_ordinal(&rv, 5);
    assert_eq!(c["template"], "owns");
    assert_eq!(c["witness"], "Union([Edge(bb12[6], bb15[0]), Edge(bb14[3], bb15[0])])");
    assert_eq!(c["audit"], "supported");
}

#[test]
fn b2_leave_leg() {
    // bb2[0] moves _2 on break. That execution skips bb3[5].
    let rv = contract_fixture!("block_break_and_tail_move_1504");
    let c = at_ordinal(&rv, 25);
    assert_eq!(c["audit"], "supported");
    assert!(c["witness"].as_str().unwrap().contains("bb3[5]"));
}

#[test]
fn b2_false_incoming() {
    // False reaches bb2 from bb0[2]. Only the true arm moves _3.
    let rv = contract_fixture!("incoming_leg_through_later_join_1966");
    let c = at_ordinal(&rv, 49);
    assert_eq!(c["audit"], "supported");
    assert!(c["witness"].as_str().unwrap().contains("bb0[2], bb2[0]"));
}

#[test]
fn b2_split_replacement() {
    // The assignment at L23 drops _10 and immediately installs _21.
    let rv = contract_fixture!("ctor_not_actor_873");
    let claims = [22, 23, 24].map(|i| at_ordinal(&rv, i));
    for c in claims {
        assert_eq!(c["audit"], "supported");
        assert_eq!(c["marks"], claims[0]["marks"]);
    }
    assert_ne!(claims[0]["witness"], claims[1]["witness"]);
    assert_ne!(claims[1]["witness"], claims[2]["witness"]);
}

#[test]
fn b2_holder_handoff() {
    // bb1[6-7] _4 = &_2 then _3 = &(*(*_4)) lower the same &gx.
    let rv = contract_fixture!("shared_coerced_reborrow_939");
    assert_eq!(at_ordinal(&rv, 111)["audit"], "supported");
}

#[test]
fn b4_panic_existential() {
    // compare_strings can unwind in bb11 before the switch in bb13.
    // Normal return can reach panic in bb15 or reuse r1 in bb17.
    // The mixed atom no longer isolates the positive witness.
    // The second claim has no positive path (bb17 packs _60).
    let rv = contract_fixture!("assert_macro_args_817");
    for i in [61, 68] {
        let c = at_ordinal(&rv, i);
        assert_eq!(c["template"], "last_use.one");
        assert_eq!(c["audit"], if i == 61 { "model_maybe" } else { "contradicted" });
    }
}

#[test]
fn b2_no_projected_prefix() {
    // pair.0 moves into drop. A parent token cannot claim that field.
    let rv = contract_fixture!("p4_iterator_review");
    let r = rv["facts"]["text_claims"]["records"].as_array().unwrap().iter()
        .find(|r| r["panel"] == "timeline" && r["ordinal"] == 148 && r["claims"][0]["template"] == "moved")
        .unwrap();
    assert!(r["range"].is_null());
    assert_eq!(r["claims"][0]["audit"], "unassessed");
}

// Timeline indices select observations in tests only. The witnesses are
// from borrowck MIR (-Zdump-mir=nll), before drop elaboration.
#[test]
fn b3_place_mention() {
    // Reassigning x before let _ = *a gives E0506, "borrow later used here".
    let rv = contract_fixture!("aggregate_alias_1657");
    // bb0[24] mentions *_3, but _7 = &(*_3) was packed into _5.
    // bb0[27] still moves _5. The new sentence only concerns direct
    // access and must not assert LastUse over all rooted carriers.
    assert!(rv["timeline_panel"].as_str().unwrap().contains("directly through"));
    assert!(!rv["facts"]["text_claims"]["records"].as_array().unwrap().iter().any(|r|
        r["panel"] == "timeline" && r["ordinal"] == 53 &&
        r["claims"].as_array().unwrap().iter().any(|c| c["template"] == "last_use.path")));
}

#[test]
fn b3_final_pattern_bind() {
    // The length test precedes three borrows. _8 = &(*_1)[-1 of 2]
    // is the last one. The wildcard arm does not perform those binds.
    let rv = contract_fixture!("shapes/cr_n17_slice_rest");
    let records = rv["facts"]["text_claims"]["records"].as_array().unwrap();
    assert!(records.iter().any(|r| r["panel"] == "timeline" && r["ordinal"] == 23 && r["range"].is_array()
        && r["claims"].as_array().unwrap().iter().any(|c| c["function"] == "ends" && c["template"] == "last_use.path"
            && c["audit"] == "supported" && c["witness"] == "Point(At(bb3[5]))")));
}

#[test]
fn b3_normal_exit_suffices() {
    // Empty iteration after _9 = &mut ((*_1).0) reaches bb17 return.
    let rv = contract_fixture!("shapes/v13_s39_big150");
    assert_eq!(at_ordinal(&rv, 473)["audit"], "supported");
}

#[test]
fn b3_break_arg() {
    // _3 = move _6 in bb5, then take(move _3) in bb9.
    let rv = contract_fixture!("break_out_after_move_1156");
    assert_eq!(at_ordinal(&rv, 224)["audit"], "supported");
}
#[test]
fn b3_break_receiver() {
    // bb23 stores _20 in _22 before passing _22 to take.
    let rv = contract_fixture!("loop_break_value_cond_receivers");
    assert_eq!(at_ordinal(&rv, 65)["audit"], "supported");
}
#[test]
fn b3_capture() {
    // bb4 constructs _16 with t: move _15.
    assert_eq!(at_ordinal(&contract_fixture!("approx_closure_body_133"), 33)["audit"], "supported");
}
#[test]
fn b3_block_value() {
    // bb2 _1 = move _3 initializes outer from z.
    assert_eq!(at_ordinal(&contract_fixture!("blocks_basic"), 12)["audit"], "supported");
}
#[test]
fn b3_call_replacement() {
    // bb8 moves _11 to _15. bb9 installs a replacement in _11,
    // bb11 calls _15. Unwind stops there. Normal return reaches
    // bb12, which consumes the replacement and refutes unusability.
    let rv = contract_fixture!("rv3_issues/1704_fnonce_field_and_arg_reassign");
    assert_eq!(at_ordinal(&rv, 9)["audit"], "supported");
    let c = claims(&rv).find(|c| c["template"] == "moved.unusable").unwrap();
    assert_eq!(c["witness"], "Point(At(bb11[3]))");
    assert_eq!(c["support"]["maybe"], serde_json::json!([0]));
    assert_eq!(c["audit"], "model_maybe");
}
#[test]
fn b3_reversed_edge() {
    // An arrival from bb13 cannot precede the very goto that took it there.
    let rv = contract_fixture!("rv3_issues/1694_nested_iflet_other_ref_still_borrows");
    assert_eq!(at_ordinal(&rv, 19)["audit"], "unresolved_mark");
}
#[test]
fn b3_after_assignment() {
    // _2 = move _8 in bb8 precedes the join in bb14.
    let rv = contract_fixture!("issue_1909_true_assignment");
    let c = at_ordinal(&rv, 13);
    assert_eq!(c["audit"], "supported");
    assert!(c["witness"].as_str().unwrap().contains("bb14[0]"));
}

#[test]
fn b3_computed_gate() {
    let src = include_str!("../../rustviz-plugin/tests/move_in_diverging_arm_reborrow_1537.rs");
    let old = render_mode(src,false,false,false,"off");
    let default = render_mode(src,false,false,false,"default");
    let on = render_mode(src,false,false,false,"last_use");
    let bad = render_mode(src,false,false,false,"not_a_family");
    assert_eq!(old["timeline_panel"],bad["timeline_panel"]);
    assert_eq!(default["timeline_panel"],old["timeline_panel"]);
    assert_ne!(default["timeline_panel"],on["timeline_panel"]);
    assert_eq!(old["code_panel"],on["code_panel"]);
    // The constant switch in b4_constant_switch rules out the later use.
    let rec = timeline_claim(&on, 85);
    assert_eq!(rec["text"], "This is the last use of this reference in m.");
    assert_eq!(rec["claims"][0]["computed"]["force"],"Universal");
    let rv=render_mode(include_str!("../../rustviz-plugin/tests/assert_macro_args_817.rs"),false,true,false,"last_use");
    for i in [61,68] {
        assert_eq!(at_ordinal(&rv,i)["audit"], if i == 61 { "model_maybe" } else { "contradicted" });
        assert!(at_ordinal(&rv,i)["computed"].is_null());
    }
}

#[test]
fn b4_constant_switch() {
    // bb1[15] switches on n > 5. bb2 consumes m, bb4 only reads r.
    let src = include_str!("../../rustviz-plugin/tests/move_in_diverging_arm_reborrow_1537.rs");
    let rv = render_mode(src, false, true, false, "last_use");
    // _4 = const 3_i32, _7 = copy _4, _6 = Gt(move _7, const 5_i32).
    assert_eq!(timeline_claim(&rv, 85)["text"], "This is the last use of this reference in m.");
}

#[test]
fn b4_complement() {
    // The only later s read follows both c and the None branch (bb2).
    let src = include_str!("../../rustviz-plugin/tests/let_else_borrow_ends_in_else_1573.rs");
    let rv = render_mode(src, false, true, false, "last_use");
    assert_eq!(timeline_claim(&rv, 665)["text"],
        "This is the last use of this reference in s, except on the If path when the pattern doesn't match.");
}

#[test]
fn b3_stroke_pieces() {
    // Two read_mut calls borrow different projections of _9. The first
    // operand is formed at bb4[21] and the second at bb5[4].
    let rv = contract_fixture!("aggregate_hold_end_1941");
    let records = rv["facts"]["text_claims"]["records"].as_array().unwrap();
    let ends: Vec<_> = records.iter().filter(|r| r["panel"] == "timeline" && r["ordinal"] == 392)
        .flat_map(|r| r["claims"].as_array().unwrap()).filter(|c| c["template"] == "owns")
        .map(|c| c["witness"].as_str().unwrap()).collect();
    assert!(ends.iter().any(|w| w.contains("to: [Before(bb4[21])]")));
    assert!(ends.iter().any(|w| w.contains("from: AfterNormal(bb5[0]), to: [Before(bb5[4])]")));
}

fn timeline_claim(rv: &Value, ordinal: usize) -> &Value {
    rv["facts"]["text_claims"]["records"].as_array().unwrap().iter()
        .find(|r| r["panel"] == "timeline" && r["ordinal"] == ordinal && r["claims"][0]["template"] == "last_use.some").unwrap()
}

#[test]
fn b4_before_panic() {
    let src = include_str!("../../rustviz-plugin/tests/let_else_borrow_ends_in_else_1573.rs");
    let rv = render_mode(src, false, true, false, "last_use");
    // bb1[5] _9 = &_2 and bb2[6] _12 = &_2 precede panic_fmt.
    for i in [693, 714] {
        let c = at_ordinal(&rv, i);
        assert_ne!(c["computed"]["force"], "Universal");
        if i == 693 {
            assert_eq!(c["support"]["no"].as_array().unwrap().len(), 1);
            assert_eq!(c["support"]["yes"].as_array().unwrap().len(), 1);
        } else {
            // is_none can unwind at bb0[7] before bb1's switch.
            assert_eq!(c["support"]["maybe"], serde_json::json!([0]));
            assert!(c["computed"].is_null());
        }
        assert_ne!(timeline_claim(&rv, i)["text"], "This is the last use of this reference in s.");
    }
}

#[test]
fn b4_entry_point() {
    // The ABI initializes name before bb0[0] StorageLive(_2).
    let rv = contract_fixture!("process_exit_no_drops_1172");
    let c = at_ordinal(&rv, 17);
    assert_eq!(c["witness"], "Point(Before(bb0[0]))");
    assert_eq!(c["audit"], "supported");
}

#[test]
fn b4_arm_edge() {
    // bb1[6] -> bb2[0] carries s into the If arm.
    let rv = contract_fixture!("arm_call_borrow_end_no_blank_row");
    let c = at_ordinal(&rv, 5);
    assert_eq!(c["witness"], "Edge(bb1[6], bb2[0])");
    assert_eq!(c["audit"], "supported");
}

#[test]
fn b4_arm_proof() {
    // bb0[3] Otherwise reaches bb1. _5 = move _3 has not executed yet.
    let rv = contract_fixture!("assign_branch_value_1006");
    let c = at_ordinal(&rv, 48);
    assert_eq!(c["audit"], "supported");
    assert!(c["support"]["atoms"][0]["guards"][0].as_str().unwrap().contains("bb0[3], value: Otherwise"));
}

#[test]
fn b4_caller_subsumes_same_read() {
    // Both explanations name the copy of the parameter into _3.
    let rv = contract_fixture!("array_elem_mut_ref_1319");
    let records = rv["facts"]["text_claims"]["records"].as_array().unwrap();
    let mut n = 0;
    for r in records.iter().filter(|r| r["ordinal"] == 148 && r["panel"] == "timeline") {
        for c in r["claims"].as_array().unwrap() {
            if c["template"] == "last_use.path" {
                assert_eq!(c["witness"], "Point(At(bb0[2]))");
                assert_eq!(c["audit"], "supported");
                assert!(r["range"].is_array());
                assert!(r["text"].as_str().unwrap().contains("caller's shared reference"));
                n += 1;
            }
        }
    }
    assert_eq!(n, 2);
}

#[test]
fn b4_coalesced_loop_stroke() {
    // Vec::new at bb0[1] executes once. The loop starts at bb3[0],
    // and each iteration defines a fresh item via must_use at bb6[3].
    // Keep the one-time and repeated runs separate even on one stroke.
    let rv = contract_fixture!("fub3_break_return");
    let records = rv["facts"]["text_claims"]["records"].as_array().unwrap();
    let homes: Vec<_> = records.iter().filter(|r| r["panel"] == "timeline" && r["ordinal"] == 15)
        .flat_map(|r| r["claims"].as_array().unwrap()).filter(|c| c["template"] == "owns")
        .map(|c| c["witness"].as_str().unwrap()).collect();
    assert!(homes.iter().any(|w| w.contains("from: AfterNormal(bb0[1]), to: [Before(bb3[0])]")));
    assert!(homes.iter().any(|w| w.contains("from: AfterNormal(bb6[3]), to: [Before(bb7[5])]")));
}

// bb0[1] reborrows _3. bb1[5] reads it again before the implicit
// exit. Inputs 1, usize::MAX and 0 respectively fail the three checks.
// The assembly is a compile-only test of the noreturn contract.
macro_rules! implicit_exit {
    ($test:ident, $ordinal:literal) => {
        #[test]
        fn $test() {
            let src = include_str!("fixtures/text_claims/implicit.rs");
            let rv = render_mode(src, false, true, false, "last_use");
            let r = timeline_claim(&rv, $ordinal);
            assert_ne!(r["claims"][0]["computed"]["force"], "Universal");
            assert_eq!(r["text"], "If c is false: This is the last use of this reference in s.");
        }
    };
}
implicit_exit!(b5_bounds, 263);
implicit_exit!(b5_overflow, 284);
implicit_exit!(b5_divide, 303);
implicit_exit!(b5_infallible, 321);
implicit_exit!(b5_noreturn, 340);

#[test]
fn b5_opaque_guards() {
    // len() is three, reset returns false, and even the possible
    // is_none() branch tests a call result outside the scalar model.
    for (src, ordinal) in [
        (include_str!("../../rustviz-plugin/tests/edition2024/chain_field_write_returns_1349.rs"), 137),
        (include_str!("../../rustviz-plugin/tests/edition2024/if_let_chain_deref_write.rs"), 99),
        (include_str!("../../rustviz-plugin/tests/edition2024/if_let_chain_field_write.rs"), 67),
        (include_str!("../../rustviz-plugin/tests/rv3_issues/1802_letchain_mut_of_ref_local.rs"), 83),
        (include_str!("../../rustviz-plugin/tests/let_else_borrow_ends_in_else_1573.rs"), 714),
    ] {
        let rv = render_mode(src, false, true, false, "last_use");
        let r = timeline_claim(&rv, ordinal);
        assert!(r["claims"][0]["computed"].is_null(), "{r}");
        assert!(r["text"].as_str().unwrap().starts_with("On some paths from here, "));
    }
}

#[test]
fn b5_closure() {
    // _10 = &mut _2 supplies the capture. The apply callback
    // subsequently takes a shared reference to r through its upvar.
    let src = include_str!("../../rustviz-plugin/tests/known_bugs/1627_closure_unique_capture.rs");
    let rv = render_mode(src, false, true, false, "last_use");
    let c = at_ordinal(&rv, 44);
    assert_eq!(c["template"], "last_use.path");
    assert!(c["computed"].is_null(), "{c}");
}

// On c, bb1[5] reads s again. A successful call can lead to an
// endless loop, but indexing out of bounds, None and i != 0 panic.
macro_rules! unwind_exit {
    ($test:ident, $file:literal, $ordinal:literal) => {
        #[test]
        fn $test() {
            let src = include_str!(concat!("fixtures/text_claims/", $file, ".rs"));
            let rv = render_mode(src, false, true, false, "last_use");
            let r = timeline_claim(&rv, $ordinal);
            assert_eq!(r["claims"][0]["witness"], "Point(At(bb0[1]))");
            assert_ne!(r["claims"][0]["computed"]["force"], "Universal");
            assert_eq!(r["text"], "If c is false: This is the last use of this reference in s.");
        }
    };
}
unwind_exit!(b6_scan_vec, "scan_vec", 59);
unwind_exit!(b6_index_vec, "index_vec", 61);
unwind_exit!(b6_unwrap_none, "unwrap_none", 59);
unwind_exit!(b6_closure_assert, "closure_assert", 88);

// On c, the Bomb constructor reads *s before its implicit destructor
// panics. Only normal completion would reach the loop.
unwind_exit!(b7_drop_scope, "drop_scope", 50);
unwind_exit!(b7_drop_temporary, "drop_temporary", 65);
unwind_exit!(b7_drop_destructure, "drop_destructure", 64);
unwind_exit!(b7_drop_reassign, "drop_reassign", 64);

// The dot still explains the reborrow. When the switch cannot be named
// there or another body can read s, retain the original existential.
macro_rules! keep_last_use {
    ($test:ident, $src:literal, $ordinal:literal, $point:literal) => {
        #[test]
        fn $test() {
            let src = include_str!(concat!("fixtures/text_claims/", $src, ".rs"));
            let rv = render_mode(src, false, true, false, "last_use");
            let r = timeline_claim(&rv, $ordinal);
            let c = &r["claims"][0];
            assert_eq!(c["witness"], $point);
            assert_eq!(r["text"], "On some paths from here, this is the last use of this reference in s.");
            assert!(c["computed"].is_null(), "{c}");
        }
    };
}

// shadow_flag tests _6 (other), not the parameter _1 visible at the dot.
// alias and inner copy an argument into a different user binding.
// hidden tests _1, but at the dot flag resolves to _6.
keep_last_use!(b8_shadow, "shadow_flag", 93, "Point(At(bb0[1]))");
keep_last_use!(b8_alias, "guard_identity", 280, "Point(At(bb0[1]))");
keep_last_use!(b8_inner, "guard_identity", 301, "Point(At(bb0[1]))");
keep_last_use!(b8_hidden, "guard_identity", 325, "Point(At(bb0[6]))");

// Both capture _5 = &_3. Polling on Some can print s after r's creation.
keep_last_use!(b8_async_block, "async_capture", 172, "Point(At(bb0[7]))");
keep_last_use!(b8_async_closure, "async_closure", 182, "Point(At(bb1[4]))");

#[test]
fn b8_visible() {
    // _5 = copy _1 directly tests the visible parameter. Only true rereads s.
    let src = include_str!("fixtures/text_claims/guard_identity.rs");
    let rv = render_mode(src, false, true, false, "last_use");
    let r = timeline_claim(&rv, 262);
    assert_eq!(r["claims"][0]["witness"], "Point(At(bb0[1]))");
    assert_eq!(r["text"], "If flag is false: This is the last use of this reference in s.");
}

#[test]
fn b8_init_after_join() {
    // _3 = move _5, then a pre-elaboration Drop of _5. The join's
    // ForLet observes the live _3. replace leaves a separate String
    // to drop in _14 before the join for _10 in the other program.
    for (rv, ordinal) in [
        (contract_fixture!("branch_value_local_994"), 94),
        (contract_fixture!("geometry_1907/rv3_1907_2711_23_arrow_along_leg"), 105),
    ] {
        let c = at_ordinal(&rv, ordinal);
        assert_eq!(c["template"], "init.staged");
        assert_eq!(c["audit"], "supported", "{c}");
        assert_eq!(c["support"]["maybe"], serde_json::json!([]));
    }
}

#[test]
fn fam1_pending_loan() {
    // The first operand is still pending at the second borrow of *s.
    // bb10 passes the resulting &&mut String to show on the c path.
    let rv = render_mode(include_str!("fixtures/text_claims/fam1_alias.rs"), false, true, false, "last_use");
    for f in ["pending", "dynamic", "captured", "future"] {
        let c = claims(&rv).find(|c| c["function"] == f && c["subject"]["binding"] == 2
            && c["template"].as_str().unwrap().starts_with("last_use")).unwrap_or_else(|| panic!("{f}"));
        assert_ne!(c["computed"]["force"], "Universal", "{c}");
    }
}

#[test]
fn fam1_release_identity() {
    // In field, _5 reborrows (*(_2.0)) at bb1[11]. The assignment
    // moves it back to _2.0 and bb1[16] reborrows the field again.
    let rv = contract_fixture!("self_assign_mut_ref_1556");
    assert!(claims(&rv).any(|c| c["template"]=="borrow.end" && c["function"]=="field" &&
        c["subject"]["issue"]=="bb1[11]" && c["subject"]["origin"]["local"]==2 &&
        c["witness"]=="Edge(bb1[12], bb1[13])"));
}

#[test]
fn fam1_book_flag_on() {
    // bb2[3] borrows *string2 for longest. L9 uses result.
    let src = include_str!("../../rustviz-plugin/tests/book/c10_06_longest.rs");
    let rv = render_mode(src, false, true, false, "last_use");
    let records = rv["facts"]["text_claims"]["records"].as_array().unwrap();
    assert!(records.iter().any(|r| r["text"] == "This is the last use of this reference in string2."));
    assert!(!records.iter().any(|r| r["text"] == "This is the last use of this reference in string2 on this path."));
}

#[test]
fn fam1b_contributors_survive_layout() {
    // These assertions pin provenance even for claims whose truth the
    // oracle cannot yet decide. In particular the caller's loan has no
    // BorrowIndex. The slot, not a neighbouring loan, must survive.
    let cases = [
        (
            "boxed_closure_drop_1107",
            "By this write, p's borrow of w is already over",
            "borrow.already_over",
            "p",
        ),
        (
            "rv3_issues/1695_mut_read_then_oneline_if",
            "r isn't used again",
            "borrow.already_over",
            "r",
        ),
        (
            "edition2024/progen_1906_edge_holders",
            "For the caller's shared borrow: last uses",
            "borrow.last_holder",
            "last",
        ),
        (
            "holder_field_last_used_in_arm_1496",
            "Its line goes on because on another path h.r",
            "borrow.other_path",
            "h.r",
        ),
        (
            "reassign_co_lender_shared_1493",
            "b2 stays borrowed while r2 and x2",
            "borrow.in_use",
            "b2",
        ),
        (
            "rv3_issues/1708_field_repoint_other_ref_borrows_lender",
            "s stays borrowed while h and other",
            "borrow.in_use",
            "s",
        ),
        (
            "rv3_issues/1747_holder_overwritten_loop",
            "keeps a and b borrowed while hold",
            "borrow.in_use",
            "hold",
        ),
        (
            "closure_capture_through_ref",
            "closure len holds a shared reborrow",
            "borrow.in_use",
            "s",
        ),
        (
            "iter_on_mut_ref_1059",
            "s's resource is mutably borrowed by the `for` loop's iterator",
            "borrow.in_use",
            "s",
        ),
        (
            "or_pattern_ref_tuple_scrutinee",
            "x immutably borrows the Some payload of field 0",
            "borrow.received",
            "x",
        ),
        (
            "rv3_issues/1803_letchain_bool_between_refs",
            "If b was bound, it borrowed x by shared reference",
            "borrow.chain_origin",
            "x",
        ),
    ];
    let mut missing = vec![];
    for (fixture, fragment, template, slot) in cases {
        let src = fs::read_to_string(format!(
            "{}/../rustviz-plugin/tests/{fixture}.rs",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let rv = render(&src, false, true, false);
        let found = rv["facts"]["text_claims"]["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| {
                r["range"].is_array()
                    && r["text"].as_str().unwrap().contains(fragment)
                    && r["claims"].as_array().unwrap().iter().enumerate().any(|(i, c)| {
                        c["template"] == template && r["slots"][i]["text"] == slot && c["subject"]["loan"].is_number()
                    })
            });
        if !found {
            missing.push(fixture);
        }
    }
    assert!(missing.is_empty(), "unbound {missing:?}");
}

// Pin the actual displayed occurrence. A repeated sentence on a
// neighbouring arrow must not satisfy a dot's contract.
fn transfer(src: &str, ordinal: usize, template: &str, witness: &str) -> Value {
    let rv = render(src, true, false, false);
    let _ = claims(&rv);
    rv["facts"]["text_claims"]["records"].as_array().unwrap().iter()
        .filter(|r| r["panel"] == "timeline" && r["ordinal"] == ordinal)
        .flat_map(|r| r["claims"].as_array().unwrap())
        .find(|c| c["template"] == template && c["witness"] == witness)
        .unwrap_or_else(|| panic!("missing {template} on #{ordinal} at {witness}"))
        .clone()
}

#[test]
fn fam2_join_uses_both_installations() {
    // _4 = (flag, a, b). bb4 stores _4.2 into x, bb5 stores _4.1.
    let c = transfer(include_str!("../../rustviz-plugin/tests/or_pattern_join_review.rs"),
        58, "flow.moved", "Union([Point(At(bb4[3])), Point(At(bb5[1]))])");
    assert_eq!(c["subject"]["flow"]["Moved"]["to"], 8);
    assert_eq!(c["support"]["yes"], serde_json::json!([1]));
    assert_eq!(c["support"]["no"], serde_json::json!([0]));
}

#[test]
fn fam2_reference_inside_vector_is_not_a_reference_argument() {
    // nested_index(move _36) takes Vec<&usize> by value.
    let c = transfer(include_str!("../../rustviz-plugin/tests/nrfix2_operator_calls.rs"),
        249, "flow.passed", "Point(At(bb24[1]))");
    assert_eq!(c["subject"]["binding"], 21);
    assert_eq!(c["audit"], "contradicted");
}

#[test]
fn fam2_copy_projection_and_reaching_temp() {
    // copy (*_4[_11]) reads an element, not h itself.
    let c = transfer(include_str!("../../rustviz-plugin/tests/rv3_issues/1633_mut_ref_coerced_shared_array.rs"),
        40, "flow.copied", "Point(At(bb1[0]))");
    assert_eq!(c["audit"], "contradicted");
    // _2 = copy ((*_1).0), then map(move _2, move _3).
    let c = transfer(include_str!("../../rustviz-plugin/tests/cursor_for_list_iter_2023.rs"),
        24, "flow.copied", "Point(At(bb0[7]))");
    assert_eq!(c["audit"], "supported");
}

#[test]
fn fam2_payload_and_wrapped_return() {
    // _33 is a reborrow. Some(move _33) does not move r.
    let c = transfer(include_str!("../../rustviz-plugin/tests/cond_holder_local_ref_1475.rs"),
        801, "flow.stored", "Point(At(bb18[1]))");
    assert_eq!(c["subject"]["flow"]["StoredInto"]["place"]["projection"],
        serde_json::json!([{"downcast":1},{"field":0}]));
    assert_eq!(c["audit"], "contradicted");
    // The closure returns Ok(move _2).
    let c = transfer(include_str!("../../rustviz-plugin/tests/try_after_fnonce_call_1136.rs"),
        125, "flow.returned", "Point(At(bb0[2]))");
    assert_eq!(c["audit"], "contradicted");
}

#[test]
fn fam2_writer_precedes_reassignment() {
    // The pointer _6 is formed before the new loan of *_3.
    let c = transfer(include_str!("../../rustviz-plugin/tests/p4_reference_segments.rs"),
        645, "flow.write", "Point(At(bb2[0]))");
    assert_eq!(c["subject"]["flow"]["WrittenThrough"]["through"], 6);
    assert_eq!(c["audit"], "contradicted");
}

#[test]
fn fam2_capture_and_bypassed_call() {
    // The closure contains _6: &mut Option<&str>. catch_unwind takes the wrapper.
    let c = transfer(include_str!("../../rustviz-plugin/tests/unwind_paths_1884.rs"),
        211, "flow.capture", "Point(At(bb1[11]))");
    assert_eq!(c["subject"]["flow"]["Captured"]["mutable"], true);
    assert_eq!(c["subject"]["flow"]["Captured"]["call"], serde_json::json!([1,16]));
    // _9 = move _4 occurs even if the break bypasses the call.
    let c = transfer(include_str!("../../rustviz-plugin/tests/rv3_closure_review.rs"),
        228, "flow.called", "Union([Point(At(bb1[2])), Point(At(bb3[3]))])");
    assert_eq!(c["audit"], "contradicted");
}
