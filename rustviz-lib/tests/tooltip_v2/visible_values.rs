//! Target both readings on the same mark. Only a named, still readable
//! operand gets the availability statement. A transfer out of a slot
//! introduced by a desugaring must not invite use of that slot.
use super::{render, render_source, replay, Document, Value};
use std::path::Path;

fn mark(dir: &Path, case: &str, id: &str, text: &str, brief: &str) -> Vec<Value> {
    let (svg, records) = render(dir, case);
    let doc = Document::parse(&svg).unwrap();
    let nodes: Vec<_> = doc
        .descendants()
        .filter(|n| n.attribute("data-rv-id") == Some(id))
        .collect();
    assert_eq!(nodes.len(), 1, "{case} {id}");
    let node = nodes[0];
    assert_eq!(node.attribute(replay::TEXT), Some(text), "{case} {id}");
    assert_eq!(node.attribute(replay::BRIEF), Some(brief), "{case} {id}");
    records.into_iter().filter(|r| r["mark"] == id).collect()
}

#[test]
fn a_named_copy_remains_readable_at_the_successor() {
    let d = tempfile::tempdir().unwrap();
    let rows = mark(
        d.path(),
        "c4_02_copy_tuple",
        "p>q@L3:arrow:copy",
        "Copy from p to q. p’s type is Copy, so you can still use p.",
        "Copy from p to q. p is Copy: still usable.",
    );
    let copy = rows.iter().find(|r| r["fact"]["kind"] == "Copy").unwrap();
    let reason = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "CopyBehavior")
        .unwrap();
    assert_eq!(copy["fact"]["source"], reason["fact"]["subject"]);
    assert_eq!(copy["route"], serde_json::json!(["bb0[4]"]));
    assert_eq!(reason["fact"]["copy"], true);
    let evidence = reason["evidence"].as_str().unwrap();
    assert!(
        evidence.contains("type_is_copy_modulo_regions = true"),
        "{evidence}"
    );
    assert!(evidence.contains("still readable at bb0[5]"), "{evidence}");
    let (svg, hidden) = render(d.path(), "x10_existing_question_mark");
    assert!(hidden.iter().any(|r| r["mark"] == "parse>n@L2:arrow:copy"));
    assert!(
        !svg.contains("still use the success value")
            && !svg.contains("success value from ? is Copy:")
    );
}

#[test]
fn a_projected_string_has_its_own_type() {
    let d = tempfile::tempdir().unwrap();
    let text = "p.name owns its String.";
    let rows = mark(
        d.path(),
        "c4_14_partial_move_field",
        "p.name@L7-8:line:full_privilege",
        text,
        text,
    );
    let r = rows.iter().find(|r| r["fact"]["kind"] == "Access").unwrap();
    assert_eq!(
        r["fact"]["place"]["id"],
        serde_json::json!({"local":1,"projection":[{"field":0}]})
    );
    assert_eq!(r["fact"]["copy"], false);
    assert_eq!(r["fact"]["access"], "Read");
}

#[test]
fn tuple_and_children_keep_distinct_types() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "m_07_tuple_var_destructure_move");
    let doc = Document::parse(&svg).unwrap();
    for (name, ty) in [
        ("pair", "(String, String)"),
        ("pair.0", "String"),
        ("pair.1", "String"),
    ] {
        let id = format!("{name}@L2-3:line:full_privilege");
        let n = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(id.as_str()))
            .unwrap();
        let expected = format!("{name} owns its {ty}.");
        for attr in [replay::TEXT, replay::BRIEF] {
            assert_eq!(n.attribute(attr), Some(expected.as_str()), "{id}");
        }
    }
}

#[test]
fn concrete_array_closure_and_type_parameter() {
    let d = tempfile::tempdir().unwrap();
    for (fixture, id, text) in [
        (
            "c13_11_sort_by_key_fnmut",
            "list@L7-8:line:full_privilege",
            "list holds an [i32; 3].",
        ),
        (
            "c13_02_fnonce_move_return",
            "f@L3-4:line:full_privilege",
            "f holds a closure.",
        ),
        (
            "c10_08_generic_by_value",
            "t@L3-4:line:full_privilege",
            "t holds a value of type T.",
        ),
    ] {
        let rows = mark(d.path(), fixture, id, text, text);
        assert!(rows.iter().any(|r| r["fact"]["kind"] == "Access"));
    }
}

#[test]
fn only_the_as_bytes_reborrow_ends_before_returning_the_slice() {
    let d = tempfile::tempdir().unwrap();
    let case = "c4_09_first_word_str";
    let dot = "s@L5:dot:static_lend+hold_end+exit_path_scope_end";
    let rows = mark(d.path(), case, dot,
        "When item == b' ', the reborrow of *s made for as_bytes ends here. When item == b' ', this is the last direct use of the caller’s reference in s.",
        "When item == b' ', the as_bytes reborrow of *s ends. When item == b' ', last direct use of parameter s.");
    let fresh = mark(
        d.path(),
        case,
        "s@L5:call:pass_by_static_reference",
        "When item == b' ', Rust reborrows *s immutably for s[0..i].",
        "When item == b' ', immutable reborrow of *s for s[0..i].",
    );
    assert!(fresh
        .iter()
        .any(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["issue"] == "bb12[4]"));
    let end = rows.iter().find(|r| r["fact"]["kind"] == "End").unwrap();
    assert_eq!(end["fact"]["loan"]["issue"], "bb0[2]");
    assert_eq!(end["witness"], "Edge(bb10[8], bb12[0])");
    assert!(end["evidence"]
        .as_str()
        .unwrap()
        .contains("as_bytes at bb0[3]"));
    let exhausted = mark(
        d.path(),
        case,
        "s@L7:dot:static_reacquire",
        "When the loop runs out of items, the reborrow of *s made for as_bytes ends here.",
        "When the loop runs out of items, the as_bytes reborrow of *s ends.",
    );
    assert!(exhausted.iter().any(|r| r["fact"]["kind"] == "End"
        && r["fact"]["loan"] == end["fact"]["loan"]
        && r["witness"] == "Edge(bb9[0], bb11[0])"));
    let (_, all) = render(d.path(), case);
    assert!(all
        .iter()
        .any(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["issue"] == "bb12[4]"));
    assert!(!all
        .iter()
        .any(|r| r["fact"]["kind"] == "End" && r["fact"]["loan"]["issue"] == "bb12[4]"));
}

#[test]
fn a_continue_edge_keeps_its_iteration_qualifier() {
    let d = tempfile::tempdir().unwrap();
    let rows = mark(
        d.path(),
        "c4_09_first_word_str",
        "i@L7:dot:owner_go_out_of_scope",
        "On each pass where (item == b' ') is false, i goes out of scope.",
        "On each pass where (item == b' ') is false, i leaves scope.",
    );
    let end = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "StorageEnd")
        .unwrap();
    assert_eq!(end["arm"], "bb10[8] -> bb14[0]");
    assert!(!end["evidence"]
        .as_str()
        .unwrap()
        .contains("no real path from"));
    let exit = mark(
        d.path(),
        "c4_09_first_word_str",
        "i@L5:dot:duplicate+exit_path_scope_end",
        "When item == b' ', this copies the value in i. i goes out of scope.",
        "When item == b' ', copy from i. i leaves scope.",
    );
    assert!(exit
        .iter()
        .any(|r| r["fact"]["kind"] == "StorageEnd" && r["arm"] == "bb10[8] -> bb12[0]"));
}

#[test]
fn the_fn_mut_write_names_the_capture_once() {
    let d = tempfile::tempdir().unwrap();
    let rows = mark(
        d.path(),
        "c13_11_sort_by_key_fnmut",
        "num_sort_operations@L5:dot:closure_write",
        "The FnMut closure writes to num_sort_operations through its captured mutable reference.",
        "num_sort_operations written through the FnMut closure’s mutable capture.",
    );
    let w = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "WriteThrough")
        .unwrap();
    assert_eq!(
        w["fact"]["closure"],
        serde_json::json!([0, "num_sort_operations"])
    );
    assert_eq!(w["route"], serde_json::json!(["bb1[0]"]));
    assert!(w["evidence"]
        .as_str()
        .unwrap()
        .contains("FnMut field 0 ByRef(Mutable)"));
}

// The call icon and its dot are overlaid. Each application must
// identify its own loan, including repeated uses on the same row.
fn check_method_order(source: &str, expected: &[(&str, &str, &str)]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, log) = render_source(dir.path(), "hold_for_use", source, true);
    let document = Document::parse(&svg).unwrap();
    let rows = log["records"].as_array().unwrap();
    let relays: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "Relay")
        .collect();
    assert_eq!(relays.len(), expected.len());
    for (&(issue, producer, consumer), relay) in expected.iter().zip(relays) {
        assert_eq!(
            relay["route"],
            serde_json::json!([issue, producer, consumer])
        );
        let body = &relay["body"];
        let release: Vec<_> = rows
            .iter()
            .filter(|r| {
                &r["body"] == body
                    && r["fact"]["kind"] == "End"
                    && r["fact"]["loan"]["issue"] == issue
            })
            .collect();
        assert_eq!(release.len(), 1);
        let end = release[0];
        let dot = &end["node"];
        let start = rows
            .iter()
            .find(|r| {
                &r["node"] == dot
                    && r["fact"]["kind"] == "Reserve"
                    && r["fact"]["loan"] == end["fact"]["loan"]
            })
            .unwrap();
        let active = rows
            .iter()
            .find(|r| {
                &r["node"] == dot
                    && r["fact"]["kind"] == "Activate"
                    && r["fact"]["loan"] == end["fact"]["loan"]
            })
            .unwrap();
        assert_eq!(active["route"], serde_json::json!([issue, producer]));
        assert!(
            start["id"].as_u64() < active["id"].as_u64()
                && active["id"].as_u64() < end["id"].as_u64()
        );
        let call = document
            .descendants()
            .find(|n| n.attribute("data-rv-id") == relay["mark"].as_str())
            .unwrap();
        let plan = call
            .attribute("data-rv-before")
            .expect("call uses the reference before the release");
        let members: Vec<_> = rows.iter().filter(|r| r["node"] == relay["node"]).collect();
        let keys: Vec<_> = plan.split_whitespace().collect();
        assert_eq!(members.len(), keys.len());
        let i = members.iter().position(|r| r["id"] == relay["id"]).unwrap();
        assert_eq!(keys[i], end["id"].as_u64().unwrap().to_string());
        let owner = end["fact"]["loan"]["source"]["name"].as_str().unwrap();
        assert_eq!(relay["fact"]["mode"]["Method"]["source"]["name"], owner);
        assert_eq!(
            relay["explain"],
            format!("unwrap takes ownership of as_mut’s result for {owner}.")
        );
        assert_eq!(
            relay["brief"],
            format!("Move from as_mut’s result for {owner} to unwrap.")
        );
        assert_eq!(
            end["explain"],
            format!("The mutable borrow of {owner} ends here.")
        );
        assert_eq!(end["brief"], format!("The mutable borrow of {owner} ends."));
    }
}

#[test]
fn a_method_result_is_consumed_before_its_receiver_loan_ends() {
    check_method_order(
        r#"macro_rules! bind {
    ($p:expr) => {{
        let holder: &mut u8 = $p;
        *holder = 7;
    }};
}
pub fn expansion(p: &mut Option<u8>) {
    bind!(p.as_mut().unwrap());
}
"#,
        &[("bb0[5]", "bb0[6]", "bb1[1]")],
    );
}

#[test]
fn each_result_uses_its_own_reservation_on_a_shared_row() {
    check_method_order(
        r#"macro_rules! two {
    ($one:expr,$two:expr) => {{
        let a = $one;
        *a = 11;
        let b = $two;
        *b = 22;
    }};
}
pub fn check(p: &mut Option<u8>, q: &mut Option<u8>) {
    two!(p.as_mut().unwrap(),q.as_mut().unwrap());
}
pub fn again(p: &mut Option<u8>) {
    two!(p.as_mut().unwrap(),p.as_mut().unwrap());
}
"#,
        &[
            ("bb0[4]", "bb0[5]", "bb1[1]"),
            ("bb2[6]", "bb2[7]", "bb3[1]"),
            ("bb0[4]", "bb0[5]", "bb1[1]"),
            ("bb2[6]", "bb2[7]", "bb3[1]"),
        ],
    );
}
