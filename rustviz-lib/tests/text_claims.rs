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
        // The checks here read V1 wording.
        .env("RV3_TOOLTIP_V2", "0")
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
    let rv = contract_fixture!("assert_macro_args_817");
    check_macro_paths(&rv);
}

fn check_macro_paths(rv: &Value) {
    let rs = rv["facts"]["text_claims"]["records"].as_array().unwrap();
    // The macro can panic in bb15, or return to another use.
    for (name, call, later) in [("r1", 61, 62), ("r2", 68, 69)] {
        assert!(!rs.iter().any(|r| r["ordinal"] == call && r["text"].as_str().unwrap().contains("last use")));
        assert!(rs.iter().any(|r| r["ordinal"] == later && r["text"].as_str().unwrap()
            .contains(&format!("last use of this reference in {name} on this path"))));
        assert!(rs.iter().any(|r| r["ordinal"] == 55 && r["text"].as_str().unwrap()
            .contains(&format!("that panics, {name} uses this borrow for the last time"))));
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
    let c = claims(&rv).find(|c| c["template"] == "flow.replaced").unwrap();
    assert_eq!(c["witness"], "Point(At(bb11[3]))");
    assert_eq!(c["subject"]["binding"], 11);
    assert!(!claims(&rv).any(|c| c["template"] == "moved.unusable" && c["witness"] == "Point(At(bb11[3]))"));
    // The second call really does consume the replacement.
    assert!(claims(&rv).any(|c| c["template"] == "moved.unusable" && c["witness"] == "Point(At(bb12[9]))"));
}
#[test]
fn b3_reversed_edge() {
    // An arrival from bb13 cannot precede the very goto that took it there.
    let rv = contract_fixture!("rv3_issues/1694_nested_iflet_other_ref_still_borrows");
    assert_eq!(at_ordinal(&rv, 19)["audit"], "unresolved_mark");
}
#[test]
fn b3_after_assignment() {
    // The write itself installs s. At the join another arm can have moved it.
    let rv = contract_fixture!("issue_1909_true_assignment");
    let c = at_ordinal(&rv, 54);
    assert_eq!(c["template"], "binding.install");
    assert_eq!(c["witness"], "Point(AfterNormal(bb8[0]))");
    assert_eq!(c["oracle"], "pass");
    assert!(timeline_range(&rv, 10)["text"].as_str().unwrap().contains("may have been moved"));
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
    // Both edges of a literal comparison remain possible.
    let rec = timeline_claim(&on, 85);
    assert_eq!(rec["text"], "On some paths from here, this is the last use of this reference in m.");
    assert!(rec["claims"][0]["computed"].is_null());
    assert_eq!(rec["claims"][0]["template"], "last_use.some");
    let rv=render_mode(include_str!("../../rustviz-plugin/tests/assert_macro_args_817.rs"),false,true,false,"last_use");
    check_macro_paths(&rv);
}

#[test]
fn b4_constant_switch() {
    // bb1[15] switches on n > 5. bb2 consumes m, bb4 only reads r.
    let src = include_str!("../../rustviz-plugin/tests/move_in_diverging_arm_reborrow_1537.rs");
    let rv = render_mode(src, false, true, false, "last_use");
    // _4 = const 3_i32, _7 = copy _4, _6 = Gt(move _7, const 5_i32).
    assert_eq!(timeline_claim(&rv, 85)["text"], "On some paths from here, this is the last use of this reference in m.");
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

fn timeline_range(rv: &Value, ordinal: usize) -> &Value {
    rv["facts"]["text_claims"]["records"].as_array().unwrap().iter()
        .find(|r| r["panel"] == "timeline" && r["ordinal"] == ordinal).unwrap()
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
            "If last holds a reference derived from the caller's borrow",
            "borrow.last_holder",
            "last",
        ),
        (
            "holder_field_last_used_in_arm_1496",
            "the shared reference h.r holds here is not used again. Its line goes on because the borrow checker still tracks",
            "borrow.other_path",
            "h.r",
        ),
        (
            "reassign_co_lender_shared_1493",
            "b2 stays borrowed while any of these holders still uses a borrow of it: r2 and x2",
            "borrow.in_use",
            "b2",
        ),
        (
            "rv3_issues/1708_field_repoint_other_ref_borrows_lender",
            "s stays borrowed while any of these holders still uses a borrow of it: h and other",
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
            "s's resource stays mutably borrowed during iteration",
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
        249, "flow.prepared", "Point(At(bb22[2]))");
    assert_eq!(c["subject"]["binding"], 21);
    assert_eq!(c["subject"]["flow"]["Prepared"]["call"], serde_json::json!([24,1]));
}

#[test]
fn fam2_copy_projection_and_reaching_temp() {
    // copy (*_4[_11]) reads an element, not h itself.
    let c = transfer(include_str!("../../rustviz-plugin/tests/rv3_issues/1633_mut_ref_coerced_shared_array.rs"),
        40, "flow.copied", "Point(At(bb1[0]))");
    assert_eq!(c["audit"], "supported");
    // _2 = copy ((*_1).0), then map(move _2, move _3).
    let c = transfer(include_str!("../../rustviz-plugin/tests/cursor_for_list_iter_2023.rs"),
        24, "flow.copied", "Point(At(bb0[7]))");
    assert_eq!(c["audit"], "supported");
}

#[test]
fn fam2_payload_and_wrapped_return() {
    // _33 is a reborrow. Some(move _33) does not move r.
    let c = transfer(include_str!("../../rustviz-plugin/tests/cond_holder_local_ref_1475.rs"),
        806, "flow.stored", "Point(At(bb18[1]))");
    assert_eq!(c["subject"]["flow"]["StoredInto"]["place"]["projection"],
        serde_json::json!([{"downcast":1},{"field":0}]));
    assert_eq!(c["subject"]["flow"]["StoredInto"]["reborrow"], true);
    // The closure returns Ok(move _2).
    let c = transfer(include_str!("../../rustviz-plugin/tests/try_after_fnonce_call_1136.rs"),
        125, "flow.derived", "Point(At(bb0[2]))");
    assert_eq!(c["subject"]["flow"]["Derived"]["relation"], "Wrapped");
}

#[test]
fn fam2_writer_precedes_reassignment() {
    // The pointer _6 is formed before the new loan of *_3.
    let c = transfer(include_str!("../../rustviz-plugin/tests/p4_reference_segments.rs"),
        645, "flow.write", "Point(At(bb2[0]))");
    assert_eq!(c["subject"]["flow"]["WrittenThrough"]["through"], 6);
    assert_eq!(c["subject"]["binding"], 6);
}

#[test]
fn fam2_capture_and_bypassed_call() {
    // The closure contains _6: &mut Option<&str>. catch_unwind takes the wrapper.
    let c = transfer(include_str!("../../rustviz-plugin/tests/unwind_paths_1884.rs"),
        211, "flow.capture", "Point(At(bb1[11]))");
    assert_eq!(c["subject"]["flow"]["Captured"]["mutable"], true);
    assert!(c["subject"]["flow"]["Captured"]["call"].is_null());
    // _9 = move _4 occurs even if the break bypasses the call.
    let c = transfer(include_str!("../../rustviz-plugin/tests/rv3_closure_review.rs"),
        228, "flow.called", "Union([Point(At(bb1[2])), Point(At(bb3[3]))])");
    assert_eq!(c["subject"]["flow"]["Called"]["callee"],serde_json::json!([3,3]));
}

// Each row identifies a particular mark, including folded copies and
// assignments sharing a source row. Require a ranged transfer claim there.
#[test]
fn fam2_wording_at_mir_operands() {
    let mut wrong=vec![];
    for (program,ordinal,must_contain,must_not_contain) in [
        // catch_unwind takes AssertUnwindSafe. The closure still captures &mut slot.
        ("unwind_paths_1884",211,"The closure captures slot by mutable reference","closure passed to"),
        // [move _9] after _9 = move (*_2), then consume(move _6).
        ("move_evaluation_review",109,"(*b) is moved out to build an argument","(*b) is moved to consume"),
        // The call takes a struct or vector. Only the nested value is a reference.
        ("nested_fields_params_patterns",144,"reference derived from s goes into the argument","s is passed to g by"),
        ("nrfix2_operator_calls",249,"reference derived from one goes into the argument","one is passed to nested_index by"),
        // Coercion to &String before id, despite the initial mutable borrow.
        ("known_bugs/1823_shared_ref_of_mut_siblings",740,"id by shared reference","id by mutable reference"),
        ("arm_ref_binding_passed_on_1327",64,"arm borrowing t1 would pass","t1 is passed to show"),
        // _37 = move _38, _33 = &mut (*_37), Some(move _33).
        ("cond_holder_local_ref_1475",806,"Rust moves r into a temporary and stores a fresh mutable reborrow","r's mutable reference is moved to"),
        ("ctor_cond_ref_value_1472",646,"Rust moves ru into a temporary and stores a fresh mutable reborrow","ru's mutable reference is moved to"),
        ("exit_maybe_moved_1194",596,"success value of `?`","Move from bar to t"),
        ("fx5_try_in_heads",116,"copy of the success value","receives the value last() returns"),
        ("rv3_custom_try_value_flow",67,"output of applying `?` to pending is moved into the return value for the caller","takes out of pending"),
        // Some(move _7), Ok(move _2), or a constant instead of the call result.
        ("issue_1909_review_closure",80,"Some containing the value returned by c","L13, the value returned by c"),
        ("try_after_fnonce_call_1136",125,"as part of the closure's return value","as the closure's return value"),
        ("vfix6_exit_drop_after_short_circuit",115,"true if the expression short-circuits","L40, the value returned"),
        ("shared_ref_holding_mut_loan_1122",135,"shared reborrow","Move from the value returned by unwrap"),
        ("borrow_through_chain_1266",33,"mutable reborrow","Move from the value returned by unwrap"),
        // The MIR destination is (*_55), not _55. Other stores likewise target the pointee.
        ("get_mut_write_861",116,"moves into names[0]","temporary reference"),
        ("place_without_column",28,"moves into the name field of the last element of v","temporary reference"),
        ("p4_note_review",208,"borrowed value is modified through *guard","resource is modified through *guard"),
        ("p4_reference_segments",645,"value at *middle is modified through middle","value last points to"),
        ("rv3_iterator_item_1972",433,"Ok payload of result is modified through mutable_item","result[_] is modified"),
        ("p4_iterator_review",294,"*item is assigned a new value through item","this changes wrapped"),
        ("p4_iterator_storage",164,"moved into the call to `into_iter`","moved into the `for` loop's iterator"),
        ("rv3_issues/1633_mut_ref_coerced_shared_array",40,"value reached through h is copied","h's value is copied"),
        // _3 is assigned either &(*_1)[_4] or a reborrow of *_2.
        ("bk1_book_pass",230,"when that reference comes from an element","the borrow of an element of *list continues"),
        // Two predecessor stores. The alternative field-copy pattern need never match.
        ("one_line_arm_rows_1187",134,"On the If path: Move from s to x","On the Else path"),
        ("or_pattern_join_review",58,"for x on one pattern alternative","for x."),
        ("or_pattern_struct_different_places",166,"would copy ","Nothing is copied"),
        ("or_pattern_struct_different_places",169,"would copy ","Nothing is copied"),
        ("or_pattern_struct_different_places",175,"would copy ","Nothing is copied"),
        ("or_pattern_struct_different_places",178,"would copy ","Nothing is copied"),
        ("value_not_resource_1163",232,"On the If path: p.a is part of p","• p.a is part of p"),
        // No move out in conditional. The other function restores c before the call test.
        ("edition2024/progen_1906_restored_closure",129,"skips its initialization","A move takes the closure out"),
        ("edition2024/progen_1906_restored_closure",112,"a move back into it","A move takes the closure out"),
        ("rv3_closure_review",228,"An early exit skips the call","unless it is reinitialized"),
        ("issue_1909_review_closure",53,"You can't use the moved closure again","unless it is reinitialized"),
        ("move_evaluation_review",95,"You can't use the moved closure again","unless it is reinitialized"),
        ("rv3_issues/1704_fnonce_field_and_arg_reassign",9,"in the argument makes f usable again","so the binding can be used again"),
    ] {
        let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustviz-plugin/tests").join(format!("{program}.rs"));
        let rv=render(&fs::read_to_string(path).unwrap(),true,false,false);
        let mut found=false;
        let mut forbidden=false;
        for r in rv["facts"]["text_claims"]["records"].as_array().unwrap().iter()
            .filter(|r| r["panel"]=="timeline" && r["ordinal"]==ordinal) {
            let text=r["text"].as_str().unwrap();
            // The normal continuations after the two earlier Fn
            // invocations add ten marks. Verify the same MIR subjects
            // independently of the changed positional indices.
            if program == "move_evaluation_review" {
                let target = match ordinal {
                    95 => "f@b17_p0>f@L50:arrow:move",
                    109 => "b@L8:dot:move",
                    _ => unreachable!(),
                };
                assert_eq!(r["target"], target);
            }
            forbidden|=text.contains(must_not_contain);
            found|=text.contains(must_contain) && r["range"].is_array() && r["claims"].as_array().unwrap().iter()
                .any(|c|c["template"].as_str().unwrap().starts_with("flow."));
        }
        if !found || forbidden {wrong.push((program,ordinal,found,forbidden));}
    }
    assert!(wrong.is_empty(),"{} incorrect marks: {wrong:?}",wrong.len());
}

// Both returns and both input loans survive all changes to the data,
// comparison and arm order. See also the rustc rejection controls.
#[test]
fn merge_result_branch_controls() {
    let src = include_str!("../../rustviz-plugin/tests/edition2024/progen_1968_6607_field_release_on_sibling_leg.rs")
        .replace("longest", "pick_by_size");
    for input in [
        src.replace("a.len() > b.len()", "a.len() >= b.len()"),
        src.replace("hey", "éé"),
        src.replace("{ a } else { b }", "{ b } else { a }"),
        src.replace("hey", ""),
        src.replace("a.len() > b.len()", "true"),
    ] {
        let rv = render(&input, true, false, false);
        let records = rv["facts"]["text_claims"]["records"].as_array().unwrap();
        let has = |s: &str| records.iter().any(|r| r["text"].as_str().is_some_and(|t| t.contains(s)));
        assert!(has("s and s2 possible sources for h.r"));
        assert!(!has("pick_by_size returns the first") && !has("pick_by_size returns the second"));
    }
}

// The duplicate arguments still issue separate loans. Switching the
// return operands changes the loan actually read without changing
// either the holder field or the address that it points at.
#[test]
fn merge_swapped_return_fields() {
    let src = include_str!("../../rustviz-plugin/tests/struct_from_call_unread_field_1355.rs")
        .replace("Two { a: c, b: d }", "Two { a: d, b: c }")
        .replace("{ (c, d) }", "{ (d, c) }");
    let rv = render(&src, true, false, false);
    let records = rv["facts"]["text_claims"]["records"].as_array().unwrap();
    for (field, used, unused) in [("d8.a", "L11:C22", "L11:C18"), ("d9.0", "L17:C23", "L17:C19")] {
        let last = format!("{field} uses this borrow for the last time here");
        let has = |s: &str| records.iter().any(|r| r["text"].as_str().is_some_and(|t| t.contains(s)));
        assert!(has(&format!("{used}: {last}")));
        assert!(has(&format!("{unused}: the read of {field} uses the other argument's reference")));
        assert!(!has(&format!("{unused}: {last}")));
    }
}

#[test]
fn cov1_range_reinitialization() {
    // The loop may exit at its first test. Only the body and the
    // subsequent assignment give s a definite initialized value.
    let rv = contract_fixture!("issue_1909_range_init");
    for ordinal in [4, 6] {
        let claim = at_ordinal(&rv, ordinal);
        assert_eq!(claim["template"], "owns");
        assert_eq!(claim["oracle"], "pass");
    }
    for ordinal in [3, 5] {
        let r = timeline_range(&rv, ordinal);
        assert!(r["text"].as_str().unwrap().contains("may have been moved"));
        assert!(r["claims"].as_array().unwrap().is_empty());
    }
}

#[test]
fn cov1_format_field_and_receiver() {
    // bb20 moves _23, a shared reborrow of *_19.0. That tuple
    // field holds _20 = &_2, the local d.
    let rv = contract_fixture!("loop_maybe_init_in_arm_1495");
    assert_eq!(at_ordinal(&rv, 326)["oracle"], "pass");
    let rv = contract_fixture!("edition2024/assignment_replacements_p4");
    // Trace::label's first operand is the implicit borrow _9 of value.
    assert_eq!(at_ordinal(&rv, 185)["oracle"], "pass");
    // Projected receiver, no whole-local evidence.
    assert_eq!(at_ordinal(&rv, 190)["oracle"], "skip");
}

#[test]
fn cov1_return_does_not_name_an_unproved_borrower() {
    // The return stores a reference in _0. That is not a separate
    // loan issued by the caller.
    let src=include_str!("../../rustviz-plugin/tests/edition2024/assignment_replacements_p4.rs");
    let rv=render(src,true,false,false);
    assert_eq!(rv["timeline_panel"],render(src,false,false,false)["timeline_panel"]);
    let records=rv["facts"]["text_claims"]["records"].as_array().unwrap();
    assert!(records.iter().any(|r|r["ordinal"]==113 && r["fallback"]=="borrow.caller"));
    let contract=render(src,false,true,false);
    assert!(!contract["timeline_panel"].as_str().unwrap().contains("points%20to%20is%20immutably%20borrowed%20by%20the%20caller"));
    assert!(!records.iter().any(|r|r["text"].as_str().unwrap().contains("label points to is immutably borrowed by the caller")));
}

#[test]
fn cov1_numbered_scope() {
    // StorageDead(_2) in bb4[7] is the inner spaces. The outer
    // binding _1 remains in scope until bb4[8].
    let rv = contract_fixture!("book/m_01_shadow_type_change");
    let claim = at_ordinal(&rv, 12);
    assert_eq!(claim["template"], "scope_end");
    assert_eq!(claim["oracle"], "pass");
}

#[test]
fn cov1_call_in_conditional_arm() {
    // The call is evaluated on the bb3 path. No prediction of n.
    let rv = contract_fixture!("fnonce_call_value_tail_1526");
    let call = rv["facts"]["text_claims"]["records"].as_array().unwrap().iter()
        .filter(|r| r["ordinal"] == 224).flat_map(|r| r["claims"].as_array().unwrap())
        .find(|c| c["template"] == "flow.called").unwrap();
    assert_eq!(call["template"], "flow.called");
    assert!(call["witness"].as_str().unwrap().contains("bb3[2]"));
    assert_eq!(call["oracle"], "pass");
}

fn checked_borrow(rv: &Value, template: &str, text: &str) -> bool {
    rv["facts"]["text_claims"]["records"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| {
            r["text"]
                .as_str()
                .is_some_and(|s| s.trim_end_matches('.') == text)
                && r["claims"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["template"] == template && c["oracle"] == "pass")
        })
}

#[test]
fn cov2_book_returns_a_slice_element() {
    // _2 initially borrows (*_1)[0]. The only other assignment
    // reborrows the Some payload of the slice iterator's next().
    let rv = contract_fixture!("book/c10_01_largest_generic");
    let words = "The value largest points to is immutably borrowed by the caller.";
    assert!(rv["facts"]["text_claims"]["records"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| {
            r["ordinal"] == 41
                && r["text"] == words
                && r["claims"][0]["template"] == "borrow.caller"
                && r["claims"][0]["oracle"] == "pass"
        }));
    assert!(!rv["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("A shared reference allows reading through it"));
}

#[test]
fn cov2_returned_fields() {
    // Two { a: c, b: d } installs both reborrows in the return value.
    let rv = contract_fixture!("alias_d_copy");
    for arg in ["c", "d"] {
        assert!(checked_borrow(
            &rv,
            "borrow.caller",
            &format!("The value {arg} points to is immutably borrowed by the caller")
        ));
    }
}

#[test]
fn cov2_parameter_borrow() {
    let rv = render("pub fn read(x: &i32) -> i32 { *x }", true, false, false);
    assert!(checked_borrow(
        &rv,
        "borrow.parameter",
        "x is an immutable borrow from the caller"
    ));
}

#[test]
fn cov2_loan_issue() {
    let rv = render(
        "pub fn read(s: String) { let r = &s; println!(\"{r}\"); }",
        true,
        false,
        false,
    );
    assert!(checked_borrow(
        &rv,
        "borrow.issue",
        "r immutably borrows a resource"
    ));
    assert!(checked_borrow(
        &rv,
        "borrow.issue",
        "Immutable borrow from s to r"
    ));
    assert!(checked_borrow(
        &rv,
        "borrow.issue",
        "println! borrows r for formatting through an implicit shared reference"
    ));
}

#[test]
fn cov2_receiver() {
    let rv = render(
        "pub fn read(s: String) -> usize { s.len() }",
        true,
        false,
        false,
    );
    assert!(checked_borrow(
        &rv,
        "borrow.issue",
        "s is passed to len by shared reference (as self, implicitly borrowed)"
    ));
}

#[test]
fn cov2_static_label_type() {
    // Matching &Trace borrows the &'static str field. MIR returns
    // &**label, not &*label, and the return lifetime is static.
    let rv = contract_fixture!("edition2024/assignment_replacements_p4");
    assert!(checked_borrow(
        &rv,
        "borrow.type",
        "The type of label is &&str"
    ));
}

#[test]
fn cov2_lender_and_holder() {
    // x is initialized by &s before the copy to y. No other store to x.
    let rv = contract_fixture!("alias_d_copy");
    assert!(checked_borrow(
        &rv,
        "borrow.issue",
        "x is a shared reference to s"
    ));
    assert!(checked_borrow(
        &rv,
        "borrow.issue",
        "The borrow checker keeps s borrowed while x is in use"
    ));
}

#[test]
fn cov2_staged_field() {
    // The issue borrows tp into _8, then _9 reborrows (*_8).0.
    // This mark precedes the completed pattern binding.
    let rv = contract_fixture!("geometry_1907/rv3_1907_2711_25_arrow_along_leg");
    // The following mark has the installed binding. It must not
    // use the unqualified wording at the earlier preparation point.
    let records = rv["facts"]["text_claims"]["records"].as_array().unwrap();
    for (ordinal, text) in [
        (75, "The reference being prepared for x2 immutably borrows a resource"),
        (76, "x2 immutably borrows a resource."),
    ] {
        assert!(records.iter().any(|r| r["ordinal"] == ordinal && r["text"] == text
            && r["claims"][0]["oracle"] == "pass"));
    }
}

// The independent driver probes (common/text_claims/pins.rs) test both
// polarities. These pins also require the installed renderer to preserve
// the right identity through composition into the final carrier.
fn binding_pin(template: &str, carrier: &str, words: &str, local: u32, fields: &[usize]) {
    let rv = render(include_str!("fixtures/text_claims/cov3/render.rs"), true, false, false);
    let records = rv["facts"]["text_claims"]["records"].as_array().unwrap();
    assert!(
        records.iter().any(|r| {
            r["kind"] == carrier
                && r["text"] == words
                && r["claims"].as_array().unwrap().iter().any(|c| {
                    c["template"] == template
                        && c["oracle"] == "pass"
                        && c["subject"]["binding"] == local
                        && (fields.is_empty() || c["subject"]["fields"] == serde_json::json!(fields))
                })
        }),
        "{template} {carrier} {words}"
    );
}

#[test]
fn cov3_declaration() {
    binding_pin("binding.declaration", "header", "count, mutable", 1, &[]);
}

#[test]
fn cov3_argument() {
    binding_pin("binding.argument", "arrow", "data acquires ownership from the caller", 2, &[]);
}

#[test]
fn cov3_install() {
    binding_pin("binding.install", "dot", "source receives the value returned by String::from.", 3, &[]);
}

#[test]
fn cov3_holds() {
    binding_pin("binding.holds", "line", "number holds a copyable value", 4, &[]);
}

#[test]
fn cov3_field() {
    binding_pin("binding.holds", "line", "packet.text is the owner of the resource", 5, &[0]);
}

#[test]
fn cov3_format() {
    binding_pin("binding.format", "dot", "A shared reference to number is passed to println!.", 4, &[]);
}

#[test]
fn cov3_drop() {
    binding_pin("binding.drop", "dot", "source goes out of scope. Its resource is dropped.", 3, &[]);
}

#[test]
fn cov3_join() {
    // The assignment arms reborrow s2. The move in the other arm consumes s.
    let rv = render(include_str!("../../rustviz-plugin/tests/alias_d_tie.rs"), true, false, false);
    assert!(claims(&rv).any(|c| c["template"] == "binding.join"
        && c["subject"]["binding"] == 2
        && c["function"] == "main"
        && c["oracle"] == "pass"
        && c["witness"] == "Point(Before(bb19[0]))"));
}

#[test]
fn cov3_ref_bracket() {
    binding_pin(
        "binding.bracket",
        "bracket",
        "view holds an immutable reference. view is a shared reference to source",
        8,
        &[],
    );
}

#[test]
fn cov3_read() {
    binding_pin(
        "binding.holds",
        "line",
        "view holds an immutable reference; it can read the borrowed resource. view is a shared reference to source",
        8,
        &[],
    );
}

#[test]
fn cov3_lent() {
    binding_pin(
        "binding.lent",
        "line",
        "source's resource is being shared by one or more variables. view holds a shared borrow",
        3,
        &[],
    );
}

#[test]
fn cov3_transfer() {
    binding_pin("binding.install", "dot", "Copy from count to number.", 4, &[]);
}

#[test]
fn cov3_receiver() {
    let rv = render(include_str!("fixtures/text_claims/cov3/receiver.rs"), true, false, false);
    for (template, cut) in [
        ("borrow.issue", "Point(At(bb1[4]))"),
        ("flow.passed", "Point(At(bb0[3]))"),
    ] {
        assert!(
            claims(&rv).any(|c| c["function"] == "show"
                && c["subject"]["binding"] == 1
                && c["witness"] == cut
                && c["template"] == template
                && c["oracle"] == "pass"),
            "{template}"
        );
    }
}

#[test]
fn cov3_field_drop() {
    binding_pin(
        "binding.drop",
        "dot",
        "packet.text goes out of scope. Its resource is dropped as part of packet.",
        5,
        &[0],
    );
}

#[test]
fn cov3_field_scope() {
    binding_pin("binding.scope", "dot", "packet.count goes out of scope", 5, &[1]);
}

#[test]
fn cov3_last() {
    binding_pin("binding.last", "dot", "This is the last use of this reference in view on this path.", 8, &[]);
}

#[test]
fn cov3_constructor() {
    binding_pin("binding.install", "dot", "cell receives the value returned by RefCell::new.", 87, &[]);
}

#[test]
fn cov3_vec() {
    binding_pin("binding.install", "dot", "values receives the value created by vec!.", 80, &[]);
    binding_pin("binding.install", "dot", "repeated receives the value created by vec!.", 85, &[]);
}

#[test]
fn cov3_write() {
    binding_pin("binding.holds", "line",
        "word holds a mutable reference; it can read and write the borrowed value. word is a mutable reference to the caller's value (initially *word)", 1, &[]);
}

#[test]
fn cov3_access() {
    binding_pin("flow.access", "call", "inspect may read it", 1, &[]);
    binding_pin("flow.access", "call", "adjust may read or write it", 1, &[]);
}

#[test]
fn cov3_field_borrow() {
    binding_pin("borrow.issue", "arrow", "Mutable borrow from packet.text to writer", 5, &[]);
    binding_pin("borrow.issue", "dot", "writer is a mutable reference to packet.text.", 199, &[]);
    binding_pin("borrow.issue", "arrow", "Immutable borrow from packet.text to focus", 5, &[]);
    binding_pin("borrow.issue", "dot", "focus is a shared reference to packet.text.", 172, &[]);
}

#[test]
fn cov3_field_copy() {
    binding_pin(
        "binding.bracket",
        "bracket",
        "duplicate holds an immutable reference. duplicate is a shared reference to packet.text",
        173,
        &[],
    );
}

#[test]
fn cov3_field_format() {
    binding_pin("binding.format", "dot", "A shared reference to packet.text is passed to println!.", 5, &[]);
    let text =
        "println! borrows packet.text for formatting through an implicit shared reference, so packet.text isn't moved";
    binding_pin("borrow.issue", "dot", &format!("{text}."), 5, &[]);
    binding_pin("flow.passed", "call", text, 5, &[]);
}

#[test]
fn cov3_field_lent() {
    binding_pin(
        "binding.lent",
        "line",
        "packet.text's resource is being shared by one or more variables. focus holds a shared borrow",
        5,
        &[0],
    );
}

#[test]
fn cov3_field_transfer() {
    binding_pin("binding.install", "dot", "Copy from packet.count to part.", 221, &[]);
    binding_pin("binding.install", "dot", "Move from separate.text to extracted.", 225, &[]);
}

#[test]
fn cov3_method_access() {
    binding_pin("flow.access", "call", "len may read it", 3, &[]);
    binding_pin("flow.access", "call", "len may read through it", 173, &[]);
}

#[path = "fixtures/text_claims/relations.rs"]
mod relations;

#[path = "fixtures/text_claims/cov3c.rs"]
mod cov3c;

#[path = "fixtures/text_claims/cov3d.rs"]
mod cov3d;

#[path = "fixtures/text_claims/cov3e.rs"]
mod cov3e;
#[path = "fixtures/text_claims/cov3f.rs"]
mod cov3f;
#[path = "fixtures/text_claims/cov3g.rs"]
mod cov3g;

#[path = "fixtures/text_claims/neon1.rs"]
mod neon1;
#[path = "fixtures/text_claims/neon2.rs"]
mod neon2;
