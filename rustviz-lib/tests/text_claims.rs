//! End-to-end contract tests exercise the installed plugin. Keep these
//! inputs outside tests/*.rs of the plugin so the drawing census is stable.
use serde_json::Value;
use std::{fs, process::Command};

fn render(src: &str, oracle: bool, contract: bool, file: bool) -> Value {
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
    assert_eq!(at_ordinal(&contract, 11)["audit"], "unresolved_mark");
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
    assert_eq!(c["audit"], "unresolved_mark");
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
fn b2_panic_existential() {
    // The debug_assert! failure ends this path before the next use.
    let rv = contract_fixture!("assert_macro_args_817");
    for i in [61, 68] {
        let c = at_ordinal(&rv, i);
        assert_eq!(c["template"], "last_use.one");
        assert_eq!(c["audit"], "unassessed");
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
