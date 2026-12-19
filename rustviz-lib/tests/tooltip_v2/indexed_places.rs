//! Keep the MIR index local in the identity of a loan. The two
//! subscripts can refer to the same column, even on the same hover.
use super::{json, render, render_source, replay, Document, Value};

fn timeline(source: &str) -> Vec<Value> {
    let dir = tempfile::tempdir().unwrap();
    let (svg, log) = render_source(dir.path(), "indexed", source, false);
    let rows = log["records"].as_array().unwrap();
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, rows, rows), Ok(()));
    rows.iter()
        .filter(|r| r["panel"] == "timeline")
        .cloned()
        .collect()
}

fn calls(source: &str) -> Vec<Value> {
    timeline(source)
        .into_iter()
        .filter(|r| r["fact"]["to"]["Call"]["callee"] == "len" && r["fact"]["kind"] == "Borrow")
        .collect()
}

fn receiver(row: &Value, place: &str) {
    assert_eq!(row["fact"]["to"]["Call"]["argument"], 1);
    assert_eq!(row["fact"]["loan"]["source"]["name"], place);
    assert!(row["explain"]
        .as_str()
        .unwrap()
        .contains(&format!("len borrows {place} immutably.")));
    assert!(row["brief"]
        .as_str()
        .unwrap()
        .contains(&format!("borrow of {place} for len.")));
}

#[test]
fn window_calls_and_returns_belong_to_separate_elements() {
    // windows_len: _21 = const 0_usize, _20 = &(*_17)[_21] at bb11[0].
    // _26 = const 1_usize, _25 = &(*_17)[_26] at bb13[0]. The two
    // return edges immediately follow the corresponding len calls.
    // chunks_and_windows uses _52 and _57 in the same roles.
    for (fixture, root, block, index) in [
        ("nfix1_receiver_element", 17, 11, 21),
        ("nfix1_neon_p36_element_receiver", 48, 30, 52),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (svg, rows) = render(dir.path(), fixture);
        let doc = Document::parse(&svg).unwrap();
        assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
        for i in [0, 1] {
            let b = block + 2 * i;
            let issue = format!("bb{b}[0]");
            let call = format!("bb{b}[1]");
            let place = format!("pair[{i}]");
            let (start, end) = (
                rows.iter().find(|r| {
                    r["role"] == "call"
                        && r["route"] == json!([issue, call])
                        && r["fact"]["loan"]["source"]["id"]["local"] == root
                }),
                rows.iter().find(|r| {
                    r["role"] == "dot"
                        && r["fact"]["kind"] == "End"
                        && r["fact"]["loan"]["issue"] == issue
                        && r["fact"]["loan"]["source"]["id"]["local"] == root
                }),
            );
            let start = start.unwrap();
            let end = end.unwrap();
            assert_eq!(
                start["fact"]["loan"]["source"]["id"],
                json!({"local":root, "projection":["deref", {"index":index+5*i}]})
            );
            receiver(start, &place);
            assert_eq!(end["witness"], format!("Edge({call}, bb{}[0])", b + 1));
            assert_eq!(start["fact"]["loan"], end["fact"]["loan"]);
            for style in ["explain", "brief"] {
                assert!(end[style]
                    .as_str()
                    .unwrap()
                    .contains(&format!("borrow of {place} ends")));
                assert!(!end[style]
                    .as_str()
                    .unwrap()
                    .contains(&format!("pair[{}]", 1 - i)));
            }
        }
    }
}

#[test]
fn swapping_subscripts_changes_the_calls_in_place() {
    // The MIR slots stay _4 and _9. Only their constant inputs change.
    for (a, b) in [(0, 1), (1, 0), (0, 0)] {
        let rows = calls(&format!(
            "fn f(pair: &[String]) -> usize {{
            pair[{a}].len() + pair[{b}].len()
        }}"
        ));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["mark"], rows[1]["mark"]);
        for (row, at, slot, value) in [(&rows[0], "bb1[0]", 4, a), (&rows[1], "bb3[0]", 9, b)] {
            assert_eq!(row["fact"]["loan"]["issue"], at);
            assert_eq!(
                row["fact"]["loan"]["source"]["id"]["projection"][1]["index"],
                slot
            );
            receiver(row, &format!("pair[{value}]"));
        }
    }
}

#[test]
fn one_row_two_arms_keep_their_own_indices() {
    // switchInt(copy of flag) goes to bb4 for false, bb1 for true.
    // The index and its bounds check are inside the respective arms.
    for (a, b) in [(1, 0), (0, 1)] {
        let rows = calls(&format!(
            "fn f(pair: &[String], flag: bool) -> usize {{
            if flag {{ pair[{a}].len() }} else {{ pair[{b}].len() }}
        }}"
        ));
        assert_eq!(rows.len(), 2);
        for (point, cue, value) in [
            ("bb2[0]", "When flag is true, ", a),
            ("bb5[0]", "In the else branch, ", b),
        ] {
            let row = rows
                .iter()
                .find(|r| r["fact"]["loan"]["issue"] == point)
                .unwrap();
            receiver(row, &format!("pair[{value}]"));
            for style in ["explain", "brief"] {
                assert!(row[style].as_str().unwrap().starts_with(cue));
                assert!(!row[style]
                    .as_str()
                    .unwrap()
                    .contains(&format!("pair[{}]", 1 - value)));
            }
        }
    }
}

#[test]
fn a_copied_immutable_index_is_not_a_numeric_prediction() {
    // _5 = copy _2 (the immutable usize parameter), then _4 = &(*_1)[_5].
    let rows = calls("fn f(pair: &[String], i: usize) -> usize { pair[i].len() + pair[2].len() }");
    assert_eq!(rows.len(), 2);
    receiver(&rows[0], "pair[i]");
    receiver(&rows[1], "pair[2]");
}

#[test]
fn changing_or_computed_indices_do_not_inherit_a_neighbouring_constant() {
    // A call result, two reads of a reassigned parameter and a shadowed
    // index do not meet the immutable, unambiguous source requirement.
    for (source, n) in [
        (
            "fn f(pair: &[String], pick: fn() -> usize) -> usize {
            pair[pick()].len() + pair[2].len()
        }",
            1,
        ),
        (
            "fn f(pair: &[String], mut i: usize, k: usize) -> usize {
            let a = pair[i].len();
            i = k;
            a + pair[i].len() + pair[2].len()
        }",
            2,
        ),
        (
            "fn f(pair: &[String], i: usize) -> usize {
            let i = i + 1;
            pair[i].len() + pair[2].len()
        }",
            1,
        ),
    ] {
        let rows = calls(source);
        assert_eq!(rows.len(), n + 1);
        for row in &rows[..n] {
            receiver(row, "the indexed element of *pair");
            for style in ["explain", "brief"] {
                assert!(!row[style].as_str().unwrap().contains("pair["));
            }
        }
        receiver(&rows[n], "pair[2]");
    }
}

#[test]
fn fields_further_indices_and_dereferences_stay_on_the_element() {
    // &((*_1)[_4].0), &(*_1)[_4][_8], &(*(*_1)[_4]). In the last
    // case len borrows the String behind the element, not the slot.
    for (source, first, second) in [
        (
            "struct Row { text: String }
          fn f(rows: &[Row]) -> usize { rows[1].text.len() + rows[0].text.len() }",
            "rows[1].text",
            "rows[0].text",
        ),
        (
            "fn f(rows: &[[String; 2]]) -> usize { rows[1][0].len() + rows[0][1].len() }",
            "rows[1][0]",
            "rows[0][1]",
        ),
        (
            "fn f(rows: &[&String]) -> usize { rows[1].len() + rows[0].len() }",
            "*rows[1]",
            "*rows[0]",
        ),
    ] {
        let rows = calls(source);
        assert_eq!(rows.len(), 2);
        receiver(&rows[0], first);
        receiver(&rows[1], second);
    }
}

#[test]
fn two_phase_borrows_name_the_strings_behind_the_references() {
    // _4 = 1 and _8 = 0. The receivers are &mut (*_1[_4])
    // and &mut (*_1[_8]). Each loan continues through its own call.
    let rows = timeline("fn f(k: [&mut String; 2]) { k[1].push('a'); k[0].push('b'); }");
    for (index, slot) in [(1, 4), (0, 8)] {
        let place = format!("*k[{index}]");
        let matches = rows
            .iter()
            .filter(|r| {
                r["fact"]["loan"]["source"]["id"]
                    == json!({"local":1,"projection":[{"index":slot},"deref"]})
            })
            .collect::<Vec<_>>();
        assert_eq!(matches.len(), 3);
        assert_eq!(matches[0]["fact"]["kind"], "Reserve");
        assert_eq!(matches[1]["fact"]["kind"], "Activate");
        assert_eq!(matches[2]["fact"]["kind"], "End");
        assert_eq!(matches[0]["explain"], format!("push borrows {place}"));
        assert_eq!(matches[0]["brief"], format!("Mutable borrow of {place}"));
        for r in matches {
            assert_eq!(r["fact"]["loan"]["source"]["name"], place);
            for style in ["explain", "brief"] {
                assert!(!r[style]
                    .as_str()
                    .unwrap()
                    .contains(&format!("*k[{}]", 1 - index)));
            }
        }
    }
}

fn supplied<'a>(rows: &'a [Value], at: &str, dest: &str, source: &str) -> &'a Value {
    // The normal store follows a real Drop. The other store printed
    // by borrowck is on its unwind edge. Check the exact route from
    // the RHS evaluation through the index and Drop to this store.
    let witness = format!("Point(At({at}))");
    let old = rows
        .iter()
        .find(|r| r["witness"] == witness && r["fact"]["via"]["ReplacedElement"].is_object())
        .expect("old element dropped");
    let actual = rows
        .iter()
        .filter(|r| {
            r["mark"] == old["mark"]
                && r["fact"]["kind"] == "Handoff"
                && r["route"].as_array().unwrap().last() == Some(&json!(at))
        })
        .collect::<Vec<_>>();
    assert_eq!(actual.len(), 1, "{dest} at {at}");
    let r = actual[0];
    let d = &r["fact"]["delivery"];
    let binding = &d["destination"]["Binding"];
    assert_eq!(binding["root"], old["fact"]["slot"]);
    assert_eq!(binding["dest"]["name"], dest);
    assert_eq!(d["read"], r["route"][0]);
    assert!(r["route"]
        .as_array()
        .unwrap()
        .ends_with(old["route"].as_array().unwrap()));
    let end = rows
        .iter()
        .find(|q| {
            q["mark"] == old["mark"]
                && q["fact"]["kind"] == "End"
                && q["fact"]["loan"]["issue"] == old["route"][0]
        })
        .expect("the matching release");
    for style in ["range", "brief_range"] {
        assert!(r[style][1].as_u64().unwrap() <= old[style][0].as_u64().unwrap());
        assert!(old[style][1].as_u64().unwrap() <= end[style][0].as_u64().unwrap());
    }
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .ends_with(&format!(" provides {source} for {dest}.")));
    let short = r["brief"].as_str().unwrap();
    let prefix = short
        .strip_suffix(&format!("{} supplies {dest}.", &source[1..]))
        .unwrap();
    assert!(prefix == "T" || prefix.ends_with(", t"));
    r
}

#[test]
fn replacement_distinguishes_the_two_inputs_on_a_row() {
    // _3 = move _2 arrives in (*_4), then _6 from String::from
    // arrives in (*_7). Neither is the old element of the other slot.
    let rows = timeline(
        r#"fn f(xs: &mut Vec<String>, new: String) {
        xs[0] = new; xs[1] = String::from("other");
    }"#,
    );
    let a = supplied(&rows, "bb2[0]", "xs[0]", "the value moved from new");
    let b = supplied(&rows, "bb7[0]", "xs[1]", "the result of String::from");
    assert_eq!(a["witness"], "Point(At(bb0[1]))");
    assert_eq!(a["fact"]["delivery"]["input"]["local"], 2);
    assert_eq!(a["fact"]["delivery"]["mode"], "Move");
    assert_eq!(b["witness"], "Edge(bb4[3], bb5[0])");
    assert_eq!(b["fact"]["delivery"]["origin"]["Call"]["slot"]["local"], 6);
    // The glyph containing both borrows must insert them before
    // their own replacements in the combined hover.
    let writes = rows
        .iter()
        .filter(|r| r["fact"]["via"]["ReplacedElement"].is_object())
        .map(|r| r["id"].to_string())
        .collect::<Vec<_>>();
    let borrow = rows
        .iter()
        .find(|r| r["fact"]["loan"]["issue"] == "bb0[4]" && r["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_eq!(borrow["before_dot"], writes.join(" "));
    let first_end = rows
        .iter()
        .find(|r| r["witness"] == "Edge(bb2[0], bb2[1])" && r["fact"]["kind"] == "End")
        .unwrap();
    for style in ["range", "brief_range"] {
        assert!(first_end[style][1].as_u64().unwrap() <= b[style][0].as_u64().unwrap());
    }
    assert_eq!(
        a["fact"]["delivery"]["origin"]["Binding"]["place"]["id"]["local"],
        2
    );
    assert_eq!(
        b["fact"]["delivery"]["origin"]["Call"]["producer"],
        "bb4[3]"
    );
    assert_eq!(
        rows.iter()
            .filter(|r| r["fact"]["kind"] == "Handoff")
            .count(),
        2
    );
}

#[test]
fn replacement_preserves_which_arm_supplied_which_string() {
    // bb1 moves first from _2, bb6 moves second from _3. Each
    // assignment has its own IndexMut return edge and replacement.
    for (a, b) in [(0, 1), (1, 0)] {
        let rows = timeline(&format!(
            "fn f(xs: &mut Vec<String>, first:String, second:String, flag:bool) {{
            if flag {{
                xs[{a}] = first;
            }} else {{
                xs[{b}] = second;
            }}
        }}"
        ));
        for (at, i, name, cue) in [
            ("bb3[0]", a, "first", "When flag is true, "),
            ("bb8[0]", b, "second", "In the else branch, "),
        ] {
            let r = supplied(
                &rows,
                at,
                &format!("xs[{i}]"),
                &format!("the value moved from {name}"),
            );
            assert!(r["explain"].as_str().unwrap().starts_with(cue));
            assert!(r["brief"].as_str().unwrap().starts_with(cue));
        }
    }
}

#[test]
fn replacement_uses_the_stable_index_and_refuses_ambiguous_inputs() {
    // The call producing the new element is in bb0. At bb1[4]
    // the index is copied from immutable parameter i into _6.
    let rows = timeline(
        r#"fn f(xs:&mut Vec<String>, i:usize) {
        xs[i] = String::from("replacement");
    }"#,
    );
    supplied(&rows, "bb3[0]", "xs[i]", "the result of String::from");
    for src in [
        "fn f(xs:&mut Vec<String>, mut i:usize, x:String, y:String) {
            xs[i] = x; i += 1; xs[i] = y;
        }",
        "fn f(xs:&mut Vec<String>, pick:fn()->usize, x:String) { xs[pick()] = x; }",
        "fn f(xs:&mut Vec<String>, s:String) { *std::ops::IndexMut::index_mut(xs, 1) = s; }",
        "struct Custom(Vec<String>);
        impl std::ops::Index<usize> for Custom {
            type Output=String;
            fn index(&self,_i:usize)->&String { &self.0[0] }
        }
        impl std::ops::IndexMut<usize> for Custom {
            fn index_mut(&mut self,_i:usize)->&mut String { &mut self.0[0] }
        }
        fn f(xs:&mut Custom, new:String) { xs[1] = new; }",
    ] {
        let rows = timeline(src);
        assert!(!rows
            .iter()
            .any(
                |r| r["fact"]["delivery"]["destination"]["Binding"]["dest"]["name"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("xs["))
            ));
    }
}

#[test]
fn replacement_of_a_struct_moves_the_value_to_its_field() {
    // _4 = move _2, _3 = Item { label: move _4 }, followed by
    // (*_5) = move _3 on the normal edge in bb3.
    let rows = timeline(
        "struct Item { label:String }
        fn f(xs:&mut Vec<Item>, x:String) { xs[2] = Item { label:x }; }",
    );
    let r = supplied(&rows, "bb3[0]", "xs[2].label", "the value moved from x");
    assert_eq!(
        r["fact"]["delivery"]["destination"]["Binding"]["dest"]["id"],
        json!({"local":5,"projection":["deref",{"field":0}]})
    );
}
