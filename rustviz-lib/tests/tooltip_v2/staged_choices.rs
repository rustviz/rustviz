//! When two branches can supply a value, each separate preparation
//! has to identify its branch.
use super::{replay, review_paths::at, *};

#[test]
fn the_some_reference_only_comes_from_fallback_in_the_else_branch() {
    let source = r#"static DATA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
fn run(a: bool, b: bool, fallback: Vec<u8>) {
    let choice = if b { DATA.get() } else { Some(&fallback) };
    if a != b {
        match &choice { _ => {} }
    }
    drop(fallback);
}"#;
    let dir = tempfile::tempdir().unwrap();
    let (panel, audit) = render_source(dir.path(), "conditional_fallback", source, true);
    let records = audit["records"].as_array().unwrap();
    let doc = Document::parse(&panel).unwrap();
    let id = "choice@L3:dot:acquire";
    let n = at(&doc, id);
    // SwitchInt(bb0[3]) on b. Only bb3[1] borrows fallback, and
    // bb3[2] is the Some constructor. The other successor calls get.
    let rows: Vec<_> = records.iter().filter(|r| r["mark"] == id).collect();
    let [store, transfer] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(store["arm"], "bb0[3] -> bb3[0]");
    assert_eq!(store["witness"], "Point(At(bb3[2]))");
    assert_eq!(
        transfer["fact"]["delivery"]["definitions"],
        json!(["bb3[1]"])
    );
    assert_eq!(store["arm"], transfer["arm"]);
    assert_eq!(store["cue"], transfer["cue"]);
    for (attr, tail) in [
        (
            replay::TEXT,
            "the Some payload of choice receives an immutable reference to fallback.",
        ),
        (
            replay::BRIEF,
            "store an immutable reference to fallback in the Some payload of choice.",
        ),
    ] {
        let words = n.attribute(attr).unwrap();
        assert_eq!(words.matches("In the else branch, ").count(), 2, "{words}");
        assert!(
            words.ends_with(&format!("In the else branch, {tail}")),
            "{words}"
        );
    }
    assert!(transfer["scope_anchor"].is_null());
    let mut edited = records.clone();
    edited[transfer["id"].as_u64().unwrap() as usize]["scope_anchor"] = store["id"].clone();
    assert_eq!(replay::audit(&doc, &panel, records, records), Ok(()));
    assert_eq!(
        replay::audit(&doc, &panel, &edited, &edited),
        Err("shared conditional receipt")
    );
}

#[test]
fn conditional_preparations_in_a_match_identify_their_arm() {
    let dir = tempfile::tempdir().unwrap();
    for (fixture, mark, prefix, count) in [
        (
            "edition2024/normal_fork_ends_1884",
            "value@L52:dot:staged_init",
            "In the 1 arm, ",
            3,
        ),
        (
            "exit_temporary_drops",
            "n@b6_p1@L30:dot:staged_init",
            "In the Ok arm, ",
            2,
        ),
    ] {
        let (svg, rows) = render(dir.path(), fixture);
        let doc = Document::parse(&svg).unwrap();
        let n = at(&doc, mark);
        let at: Vec<_> = rows.iter().filter(|r| r["mark"] == mark).collect();
        assert_eq!(at.len(), count);
        assert!(at
            .iter()
            .all(|r| r["arm"] == at[0]["arm"] && r["witness"] == at[0]["witness"]));
        for style in [replay::TEXT, replay::BRIEF] {
            let words = n.attribute(style).unwrap();
            assert_eq!(words.matches(prefix).count(), count, "{words}");
        }
    }
}

#[test]
fn the_source_declaration_is_a_property_of_the_named_input() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "branch_local_ref_value_1453");
    let doc = Document::parse(&svg).unwrap();
    let id = "y@L13:dot:staged_init";
    let dot = at(&doc, id);
    for (attr, end) in [
        (replay::TEXT, "r was declared on L12."),
        (replay::BRIEF, "r from L12."),
    ] {
        let text = dot.attribute(attr).unwrap();
        assert_eq!(text.matches("In the 0 arm, ").count(), 2, "{text}");
        assert!(text.ends_with(&format!(". {end}")), "{text}");
    }
    let records: Vec<_> = rows.iter().filter(|r| r["mark"] == id).collect();
    assert_eq!(records.len(), 3);
    assert_eq!(
        records[2]["fact"]["label"]["Declaration"]["place"]["id"]["local"],
        6
    );
    assert!(records[2]["label"].is_null());
}

fn sources(code: &str, name: &str, dot: &str, expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), name, code, true);
    let all = audit["records"].as_array().unwrap();
    let doc = Document::parse(&svg).unwrap();
    let receipt = at(&doc, dot);
    for attr in [replay::TEXT, replay::BRIEF] {
        let s = receipt.attribute(attr).unwrap();
        assert_eq!(s.matches("once the let ends on L5.").count(), 1, "{s}");
        assert_eq!(
            s.split_once("once the let ends on L5. ").map(|p| p.1),
            Some(expected),
            "{s}"
        );
    }
    let group: Vec<_> = all.iter().filter(|p| p["mark"] == dot).collect();
    let [entry, moved] = group.as_slice() else {
        panic!("expected one receipt and one source proof")
    };
    assert_eq!(entry["fact"]["kind"], "Store");
    assert_eq!(moved["fact"]["kind"], "BreakInputs");
    assert_eq!(entry["witness"], moved["witness"]);
    let info = &moved["fact"]["alternatives"];
    assert_ne!(info["moves"][0], info["moves"][1]);
    assert_eq!(info["moves"].as_array().unwrap().len(), 2);
    assert_eq!(info["input"][0]["name"], "x");
    assert_eq!(info["input"][1]["name"], "y");
    assert_eq!(replay::audit(&doc, &svg, all, all), Ok(()));
    for item in ["moves", "input"] {
        let mut changed = all.clone();
        let proof = changed
            .iter_mut()
            .find(|r| r["mark"] == dot && r["fact"]["kind"] == "BreakInputs")
            .unwrap();
        let pair = &mut proof["fact"]["alternatives"][item];
        pair[1] = pair[0].clone();
        assert_eq!(
            replay::audit(&doc, &svg, &changed, &changed),
            Err("wrong alternative break inputs")
        );
    }
}

#[test]
fn the_second_move_is_also_a_source_of_the_single_some() {
    let code = r#"fn run(a: bool, b: bool, x: String, y: String) {
    let z = 'out: {
        if b || a { break 'out Some(if b && !a { x } else { y }); }
        None
    };
    drop(z);
}"#;
    // bb4 and bb5 both assign _10, consumed at bb6[2]. First b, then a.
    sources(
        code,
        "either",
        "z@L3:dot:staged_init",
        "The String in z comes from moving x or y.",
    );
    review_paths::inspect("b_read", code, |doc| {
        let b = at(doc, "b@L3:dot:duplicate");
        assert_eq!(
            b.attribute(replay::BRIEF),
            Some("Copy from b. When b || a is true, copy from b again.")
        );
    });
}

#[test]
fn repeated_tests_still_keep_both_move_edges() {
    // Both real predecessors are retained in the borrow-checked MIR.
    sources(
        r#"fn run(a: bool, b: bool, x: Option<String>, y: Option<String>) {
    let z = 'out: {
        if a && b { break 'out Some(if b && !a { x } else { y }); }
        None
    };
    drop(z);
}"#,
        "and_y",
        "z@L3:dot:staged_init",
        "The Some payload of z comes from moving x or y.",
    );
}

#[test]
fn short_circuit_alternatives_share_one_receipt() {
    // Both real predecessors are retained in the borrow-checked MIR.
    sources(
        r#"fn run(a: bool, b: bool, x: String, y: String) {
    let z = 'out: {
        if !b { break 'out Some(if a || !b { x } else { y }); }
        None
    };
    drop(z);
}"#,
        "or_x",
        "z@L3:dot:staged_init",
        "The String in z comes from moving x or y.",
    );
}

#[test]
fn one_direct_receipt_does_not_execute_two_assignments() {
    sources(
        r#"fn run(a: bool, b: bool, x: Result<String,String>, y: Result<String,String>) {
    let v = loop {
        if b || a { break if b && !a { x } else { y }; }
        return;
    };
    drop(v);
}"#,
        "direct_choice",
        "v@L3:dot:staged_init",
        "The value for v comes from moving x or y.",
    );
}
