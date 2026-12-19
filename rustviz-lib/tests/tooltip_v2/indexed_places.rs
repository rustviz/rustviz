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
    let borrow = rows
        .iter()
        .find(|r| r["fact"]["loan"]["issue"] == "bb0[4]" && r["fact"]["kind"] == "Borrow")
        .unwrap();
    // A final use of the caller's parameter can come between a
    // borrow and the write. Check the actual insertion interval,
    // without depending on which of those two clauses comes first.
    let insertions = borrow["before_dot"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .map(|id| {
            rows.iter()
                .find(|r| r["id"] == id.parse::<u64>().unwrap())
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(insertions.len(), 2);
    for (input, anchor, store) in [
        (a, insertions[0], "Point(At(bb2[0]))"),
        (b, insertions[1], "Point(At(bb7[0]))"),
    ] {
        let write = rows
            .iter()
            .find(|r| r["fact"]["via"]["ReplacedElement"].is_object() && r["witness"] == store)
            .unwrap();
        assert_eq!(input["mark"], anchor["mark"]);
        assert_eq!(anchor["mark"], write["mark"]);
        for style in ["range", "brief_range"] {
            let before = anchor[style][0].as_u64().unwrap();
            assert!(input[style][1].as_u64().unwrap() <= before);
            assert!(before <= write[style][0].as_u64().unwrap());
        }
    }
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

fn purpose(rows: &[Value], dest: &str) -> Value {
    let mut selected = rows.iter().filter(|r| {
        r["fact"]["kind"] == "Borrow" && r["fact"]["usage"]["Index"]["recipient"]["name"] == dest
    });
    let row = selected
        .next()
        .unwrap_or_else(|| panic!("no indexing borrow for {dest}"));
    assert!(selected.next().is_none(), "duplicate borrow for {dest}");
    row.clone()
}

fn purpose_words(row: &Value, owner: &str, expr: &str, dest: &str, mutable: bool) {
    let (kind, how) = if mutable {
        ("Mutable", "mutably")
    } else {
        ("Immutable", "immutably")
    };
    assert_eq!(row["fact"]["loan"]["source"]["name"], owner);
    assert_eq!(row["written"]["Index"], expr);
    assert_eq!(
        row["explain"],
        format!("Rust borrows {owner} {how} for {expr} to supply {dest}.")
    );
    assert_eq!(
        row["brief"],
        format!("{kind} borrow of {owner} for {expr} to supply {dest}.")
    );
}

#[test]
fn purpose_names_the_collection_behind_the_mutable_reference() {
    // through_ref, bb3[9] _9 = &mut (*_6), [10] calls IndexMut with 1.
    // bb4[1] _7 = &mut (*_8) supplies q, not a borrow taken by v[1].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "write_through_mut_ref_to_ref_897");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Borrow"
                && r["fact"]["loan"]["issue"] == "bb3[9]"
                && r["fact"]["usage"]["Index"]["recipient"]["id"]["local"] == 7
        })
        .unwrap();
    assert_eq!(r["route"], json!(["bb3[9]", "bb3[10]"]));
    assert_eq!(r["fact"]["usage"]["Index"]["selection"]["store"], "bb4[1]");
    purpose_words(r, "*v", "v[1]", "q", true);
}

#[test]
fn purpose_distinguishes_copying_a_value_from_taking_a_reference() {
    // bb3[6] Index takes _6 = &_1 for both. bb4[0] _4 = copy (*_5)
    // for first, while bb4[1] _4 = &(*_5) for third.
    for (fixture, expr, dest, store, reborrow) in [
        ("c8_07_vec_index_copy", "v[0]", "first", "bb4[0]", false),
        ("c8_02_vec_index_ref", "v[2]", "third", "bb4[1]", true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, rows) = render(dir.path(), fixture);
        let r = purpose(&rows, dest);
        let selection = &r["fact"]["usage"]["Index"]["selection"];
        assert_eq!(selection["call"], "bb3[6]");
        assert_eq!(selection["store"], store);
        assert_eq!(selection["reborrow"], reborrow);
        purpose_words(&r, "v", expr, dest, false);
    }
}

#[test]
fn purpose_keeps_each_range_with_its_own_recipient() {
    // Rustc makes a Range<usize> for the second input of each Index
    // call. The separate return edges lead to these three reborrows.
    for (fixture, owner, expr, dest, at, store) in [
        (
            "c4_08_string_slices",
            "s",
            "s[0..5]",
            "hello",
            "bb1[7]",
            "bb2[2]",
        ),
        (
            "c4_08_string_slices",
            "s",
            "s[6..11]",
            "world",
            "bb2[10]",
            "bb3[2]",
        ),
        (
            "c4_11_array_slice",
            "a",
            "a[1..3]",
            "slice",
            "bb0[9]",
            "bb1[2]",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, rows) = render(dir.path(), fixture);
        let r = purpose(&rows, dest);
        let selection = &r["fact"]["usage"]["Index"]["selection"];
        assert_eq!(selection["call"], at);
        assert_eq!(selection["store"], store);
        purpose_words(&r, owner, expr, dest, false);
    }
}

#[test]
fn purpose_requires_a_stable_operand() {
    // both uses _6 = copy _2, then the literals 1 and 0. In changing,
    // _2 is reassigned between reads and _15 is the result of pick().
    let rows = timeline(
        "pub fn both(v: &mut Vec<String>, i: usize) {
            let a = &v[i];
            let b = &v[1];
            std::hint::black_box((a, b));
            let x = &mut v[0];
            x.clear();
        }\n",
    );
    for (dest, expr) in [("a", "v[i]"), ("b", "v[1]"), ("x", "v[0]")] {
        purpose_words(&purpose(&rows, dest), "*v", expr, dest, dest == "x");
    }
    let rows = timeline(
        "pub fn changing(v: &Vec<String>, mut i: usize, pick: fn() -> usize) {
            let a = &v[i];
            i = 1;
            let b = &v[i];
            let c = &v[pick()];
            std::hint::black_box((a, b, c));
        }\n",
    );
    for dest in ["a", "b", "c"] {
        let r = purpose(&rows, dest);
        assert!(r["written"].is_null());
        for style in ["explain", "brief"] {
            let words = r[style].as_str().unwrap();
            assert!(!words.contains("v[") && words.contains("*v") && words.contains(dest));
        }
    }
}

#[test]
fn purpose_checks_range_bounds_independently() {
    // The RangeTo and RangeFrom contain a copy of _2. The RangeFull
    // has no bounds. The last Range contains _23 = copy _3, after the
    // assignment to the mutable j at bb4[0].
    let rows = timeline(
        "pub fn slices(v: &mut Vec<String>, i: usize, mut j: usize) {
            let head = &v[..i];
            let tail = &v[i..];
            let whole = &v[..];
            j += 1;
            let variable = &v[1..j];
            std::hint::black_box((head, tail, whole, variable));
        }\n",
    );
    for (dest, expr) in [("head", "v[..i]"), ("tail", "v[i..]"), ("whole", "v[..]")] {
        purpose_words(&purpose(&rows, dest), "*v", expr, dest, false);
    }
    let r = purpose(&rows, "variable");
    assert!(r["written"].is_null());
    assert!(!r["explain"].as_str().unwrap().contains("v[1..j]"));
}

#[test]
fn purpose_uses_the_call_operands_across_a_line_break() {
    // The bracket and base are on different lines. Both operations
    // still have a unique Index call with argument 2 = const 0_usize.
    for (fixture, from, call, store) in [
        ("crfix2_iter_chain_holder", "bb11[7]", "bb11[8]", "bb12[1]"),
        (
            "crfix3_index_borrow_two_lines",
            "bb7[5]",
            "bb7[6]",
            "bb8[1]",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, rows) = render(dir.path(), fixture);
        let r = purpose(&rows, "first");
        assert_eq!(r["route"], json!([from, call]));
        assert_eq!(r["fact"]["usage"]["Index"]["selection"]["store"], store);
        purpose_words(&r, "v", "v[0]", "first", false);
    }
    // Same trait and numeric value with explicit call syntax. There
    // is no overloaded bracket operation here.
    let rows = timeline(
        "pub fn explicit(v: &Vec<String>) {
            let chosen = std::ops::Index::index(v, 0);
            std::hint::black_box(chosen);
        }\n",
    );
    assert!(rows
        .iter()
        .any(|r| r["fact"]["to"]["Call"]["callee"] == "index"));
    for r in rows {
        for style in ["explain", "brief"] {
            assert!(!r[style].as_str().unwrap().contains("v[0]"));
        }
    }
}

fn element_ends(rows: &[Value]) -> Vec<&Value> {
    rows.iter()
        .filter(|r| {
            r["fact"]["kind"] == "End"
                && r["fact"]["loan"]["source"]["name"]
                    .as_str()
                    .is_some_and(|p| p.starts_with("v["))
        })
        .collect()
}

fn release(row: &Value, place: &str, holder: &str, issue: &str, cut: &str) {
    let loan = &row["fact"]["loan"];
    assert_eq!(row["role"], "dot");
    assert_eq!(loan["source"]["name"], place);
    assert_eq!(loan["receiver"]["name"], holder);
    assert_eq!(loan["kind"], "Mutable");
    assert_eq!(loan["issue"], issue);
    assert_eq!(row["witness"], cut);
    for style in ["explain", "brief"] {
        let text = row[style].as_str().unwrap();
        assert!(
            text.contains(&format!("borrow of {place}")) && text.contains("ends"),
            "{text}"
        );
    }
}

#[test]
fn release_of_indexed_reborrow_is_distinct_from_collection_release() {
    // The first loan is '?3 of *_1 at bb0[3]. On the normal return,
    // bb1[1] assigns _2 = &mut (*_3). Its own '?4 contains bb2[0]
    // (the write) but not bb2[1].
    let rows = timeline(
        "pub fn update(v: &mut Vec<i32>) {
        let r = &mut v[0];
        *r += 1;
    }",
    );
    let ends = element_ends(&rows);
    assert_eq!(ends.len(), 1);
    let element = ends[0];
    release(element, "v[0]", "r", "bb1[1]", "Edge(bb2[0], bb2[1])");
    let inner = &element["fact"]["loan"];
    assert_eq!(
        inner["source"]["id"],
        json!({"local":3, "projection":["deref"]})
    );
    assert_eq!(inner["index"], 1);
    assert_eq!(inner["region"], 4);
    let outer = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "End" && r["fact"]["loan"]["issue"] == "bb0[3]")
        .unwrap();
    assert_eq!(outer["witness"], element["witness"]);
    assert_eq!(outer["fact"]["loan"]["source"]["name"], "*v");
    assert_eq!(outer["fact"]["loan"]["index"], 0);
    assert_eq!(outer["fact"]["loan"]["region"], 3);
}

#[test]
fn element_end_requires_its_own_cut_even_when_there_is_no_direct_use() {
    // Let checking keeps '?4 through FakeRead at bb1[2]. In the
    // escaping variant '?4 includes the returned lifetime '?1.
    let rows = timeline(
        "pub fn immediate(v: &mut Vec<i32>) {
        let m = &mut v[1];
    }",
    );
    let ends = element_ends(&rows);
    assert_eq!(ends.len(), 1);
    release(ends[0], "v[1]", "m", "bb1[1]", "Edge(bb1[2], bb1[3])");
    let rows = timeline(
        "pub fn escaping(v: &mut Vec<i32>) -> &mut i32 {
        let r = &mut v[0];
        r
    }",
    );
    assert!(element_ends(&rows).is_empty());
}

#[test]
fn element_end_tracks_two_indexmut_results_on_one_row() {
    // The two independent index_mut returns are _3 and _6. The
    // pointee of each is borrowed only through its own write.
    let rows = timeline(
        "pub fn two(v: &mut Vec<i32>) {
        let a = &mut v[1]; *a = 4; let b = &mut v[0]; *b = 5;
    }",
    );
    let ends = element_ends(&rows);
    assert_eq!(ends.len(), 2);
    for (block, holder, place, slot) in [(1, "a", "v[1]", 3), (2, "b", "v[0]", 6)] {
        let row = ends
            .iter()
            .find(|r| r["fact"]["loan"]["source"]["id"]["local"] == slot)
            .unwrap();
        release(
            row,
            place,
            holder,
            &format!("bb{block}[1]"),
            &format!("Edge(bb{block}[3], bb{block}[4])"),
        );
    }
}

#[test]
fn element_end_keeps_the_branch_of_the_returned_reference() {
    // SwitchInt takes the true edge to bb1, leading to bb2. The
    // false edge goes to bb3 and returns normally into bb4.
    let rows = timeline(
        "pub fn selected(v: &mut Vec<i32>, side: bool) {
        if side {
            let a = &mut v[1]; *a = 4;
        } else {
            let b = &mut v[0]; *b = 5;
        }
    }",
    );
    let ends = element_ends(&rows);
    assert_eq!(ends.len(), 2);
    for (block, holder, place, other) in [(2, "a", "v[1]", "v[0]"), (4, "b", "v[0]", "v[1]")] {
        let row = ends
            .iter()
            .find(|r| r["fact"]["loan"]["receiver"]["name"] == holder)
            .unwrap();
        release(
            row,
            place,
            holder,
            &format!("bb{block}[1]"),
            &format!("Edge(bb{block}[3], bb{block}[4])"),
        );
        assert_eq!(row["arm"], format!("bb0[2] -> bb{}[0]", block - 1));
        for style in ["explain", "brief"] {
            let text = row[style].as_str().unwrap();
            assert!(!text.contains(other), "{text}");
        }
    }
}

#[test]
fn element_end_never_reuses_a_changed_index_or_base() {
    // In stable the index operand is a copy of the immutable _2.
    // The changed cases overwrite _2 or replace the base _1
    // between forming the reference and writing to its target.
    let rows = timeline(
        "pub fn stable(v: &mut Vec<i32>, index: usize) {
        let r = &mut v[index];
        *r = 1;
    }",
    );
    let ends = element_ends(&rows);
    assert_eq!(ends.len(), 1);
    release(ends[0], "v[index]", "r", "bb1[2]", "Edge(bb1[4], bb1[5])");
    for variant in [
        "pub fn changed(v: &mut Vec<i32>, mut index: usize) {
            let r = &mut v[index];
            index += 1;
            *r = 1;
        }",
        "pub fn changed_base<'a>(mut v: &'a mut Vec<i32>, w: &'a mut Vec<i32>) {
            let r = &mut v[0];
            v = w;
            *r = 0;
        }",
    ] {
        let rows = timeline(variant);
        assert!(element_ends(&rows).is_empty());
    }
}

#[test]
fn release_of_indexed_reference_is_not_the_lifetime_of_its_contents() {
    // through_ref borrows Vec<&str>. IndexMut instantiates the inner
    // &str with inference variables. The new loan of *_8 is bw2
    // ('?14), whose set is exactly {bb4[1..=7]} in the NLL dump.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "write_through_mut_ref_to_ref_897");
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
    let end = element_ends(&rows)
        .into_iter()
        .find(|r| r["body"] == 8 && r["fact"]["loan"]["issue"] == "bb4[1]")
        .unwrap();
    release(end, "v[1]", "q", "bb4[1]", "Edge(bb4[7], bb4[8])");
    assert_eq!(end["fact"]["loan"]["index"], 2);
    assert_eq!(end["fact"]["loan"]["region"], 14);
    assert_eq!(
        end["fact"]["loan"]["source"]["id"],
        json!({"local":8, "projection":["deref"]})
    );
}

fn indexed_writes(rows: &[Value]) -> Vec<&Value> {
    rows.iter()
        .filter(|r| {
            r["fact"]["kind"] == "WriteThrough"
                && r["fact"]["dest"]["name"]
                    .as_str()
                    .is_some_and(|p| p.contains('['))
        })
        .collect()
}

fn update_at(row: &Value, target: &str, at: &str, id: Value) {
    assert_eq!(row["role"], "dot");
    assert_eq!(row["witness"], format!("Point(At({at}))"));
    assert_eq!(row["fact"]["dest"]["name"], target);
    assert_eq!(row["fact"]["dest"]["id"], id);
    assert!(row["explain"]
        .as_str()
        .unwrap()
        .contains(&format!("to {target}.")));
    assert!(row["brief"]
        .as_str()
        .unwrap()
        .contains(&format!("{target} is written here.")));
}

#[test]
fn indexed_write_preserves_each_reborrow_before_the_store() {
    // Independent NLL: _6, _4 and _2 are the three normal returns.
    // The reborrows are _5 = &mut (*_6), then _3 = &mut (*_4).
    // Only the last pointee (*_2) receives const 5_i32.
    let rows = timeline(
        "pub fn nested(cube: &mut Vec<Vec<Vec<i32>>>) {
        cube[0][0][1] = 5;
    }",
    );
    let writes = indexed_writes(&rows);
    assert_eq!(writes.len(), 1);
    update_at(
        writes[0],
        "cube[0][0][1]",
        "bb3[1]",
        json!({"local":2,"projection":["deref"]}),
    );
    assert_eq!(
        writes[0]["route"],
        json!(["bb0[6]", "bb0[7]", "bb1[0]", "bb1[2]", "bb2[0]", "bb2[2]", "bb3[1]"])
    );
}

#[test]
fn indexed_write_through_a_field_keeps_the_outer_dereference() {
    // _2 = index_mut(.., const 0_usize). The success of the checked
    // add at bb1[1] leads to (*((*_2).0: &mut i32)) = move (_4.0).
    let rows = timeline(
        "pub struct Holder<'a> { r: &'a mut i32 }
        pub fn field(hs: &mut Vec<Holder<'_>>) {
            *hs[0].r += 1;
        }",
    );
    let writes = indexed_writes(&rows);
    assert_eq!(writes.len(), 1);
    update_at(
        writes[0],
        "*hs[0].r",
        "bb2[0]",
        json!({"local":2,"projection":["deref",{"field":0},"deref"]}),
    );
}

#[test]
fn indexed_write_identifies_each_call_on_the_same_line() {
    // bb0[3] takes const 1_usize and returns _2. bb2[5] takes
    // const 0_usize and returns _5. Both updates are checked.
    let rows = timeline(
        "pub fn same(slots: &mut Vec<&mut i32>) {
        *slots[1] += 10; *slots[0] += 2;
    }",
    );
    let writes = indexed_writes(&rows);
    assert_eq!(writes.len(), 2);
    for (i, slot, call, at) in [(1, 2, "bb0[3]", "bb2[0]"), (0, 5, "bb2[5]", "bb4[0]")] {
        let row = writes.iter().find(|r| r["route"][1] == call).unwrap();
        update_at(
            row,
            &format!("*slots[{i}]"),
            at,
            json!({"local":slot,"projection":["deref","deref"]}),
        );
    }
    // Reconstruct the insertion points of the two call captions
    // inside the dot. Each call must precede its own write, and
    // that write precedes its own release in each style.
    let first = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["issue"] == "bb0[2]")
        .unwrap();
    let anchors = first["before_dot"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .map(|id| {
            rows.iter()
                .find(|r| r["id"] == id.parse::<u64>().unwrap())
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(anchors.len(), 2);
    for style in ["range", "brief_range"] {
        let mut previous = 0;
        for (anchor, slot, cut) in [
            (anchors[0], 2, "Edge(bb2[0], bb2[1])"),
            (anchors[1], 5, "Edge(bb4[0], bb4[1])"),
        ] {
            let write = writes
                .iter()
                .find(|r| r["fact"]["dest"]["id"]["local"] == slot)
                .unwrap();
            let end = rows
                .iter()
                .find(|r| {
                    r["fact"]["kind"] == "End"
                        && r["witness"] == cut
                        && r["fact"]["loan"]["source"]["name"] == "*slots"
                })
                .unwrap();
            assert_eq!(write["mark"], anchor["mark"]);
            assert_eq!(write["mark"], end["mark"]);
            let before = anchor[style][0].as_u64().unwrap();
            assert!(previous <= before && before <= write[style][0].as_u64().unwrap());
            assert!(write[style][1].as_u64().unwrap() <= end[style][0].as_u64().unwrap());
            previous = end[style][1].as_u64().unwrap();
        }
    }
}

#[test]
fn one_dot_needs_one_order_for_the_writes_and_their_releases() {
    // Both writes use slots[1], first via _2 at bb2[0], then via _5
    // at bb4[0]. A path split between stores has no such interval.
    let rows = timeline(
        "fn repeat(slots: &mut Vec<&mut i32>) {
            *slots[1] += 10; *slots[1] -= 2;
        }",
    );
    let writes = indexed_writes(&rows);
    assert_eq!(writes.len(), 2);
    for (write, slot, at) in [(writes[0], 2, "bb2[0]"), (writes[1], 5, "bb4[0]")] {
        update_at(
            write,
            "*slots[1]",
            at,
            json!({"local":slot,"projection":["deref","deref"]}),
        );
    }
    // The two arms give distinct releases. In side the second
    // store can be skipped. In replaced the middle IndexMut is
    // used by Drop and a replacement with its own unwind path.
    // Until they can be interleaved, never append projected stores
    // after these releases on their shared dot.
    for source in [
        "fn switch(slots: &mut Vec<&mut i32>, cond: bool) {
            if cond { *slots[1] += 10; } else { *slots[0] += 11; }
        }",
        "fn side(slots: &mut Vec<&mut i32>, cond: bool) {
            *slots[1] = 0; if cond { *slots[0] += 1; } *slots[1] += 1;
        }",
        "fn replaced(slots: &mut Vec<Box<i32>>) {
            *slots[1] = 4; slots[0] = Box::new(0); *slots[0] = 1;
        }",
    ] {
        assert!(indexed_writes(&timeline(source)).is_empty(), "{source}");
    }
}

#[test]
fn indexed_write_keeps_the_matching_branch() {
    // switchInt at bb0[2] precedes either call. Each Assert has
    // its own success block and the taken call has its own _4 or _7.
    let rows = timeline(
        "pub fn arms(slots: &mut Vec<&mut i32>, flag: bool) {
        if flag {
            *slots[0] += 1;
        } else {
            *slots[1] += 1;
        }
    }",
    );
    let writes = indexed_writes(&rows);
    assert_eq!(writes.len(), 2);
    for (i, slot, branch, at) in [(0, 4, 1, "bb3[0]"), (1, 7, 4, "bb6[0]")] {
        let row = writes
            .iter()
            .find(|r| r["arm"] == format!("bb0[2] -> bb{branch}[0]"))
            .unwrap();
        update_at(
            row,
            &format!("*slots[{i}]"),
            at,
            json!({"local":slot,"projection":["deref","deref"]}),
        );
    }
}

#[test]
fn indexed_write_requires_a_proved_key_and_standard_reference_path() {
    // Only stable has _5 = copy _2 with immutable _2. The other
    // cases redefine _2, compute the subscript, dispatch the inner
    // call to a user implementation or write through a raw pointer.
    let rows = timeline(
        "pub fn stable(slots: &mut Vec<&mut i32>, i: usize) {
            *slots[i] += 1;
        }",
    );
    let writes = indexed_writes(&rows);
    assert_eq!(writes.len(), 1);
    update_at(
        writes[0],
        "*slots[i]",
        "bb2[0]",
        json!({"local":3,"projection":["deref","deref"]}),
    );
    for source in [
        "pub fn changed(slots: &mut Vec<&mut i32>, mut i: usize) {
            *slots[i] += 1;
            i += 1;
            *slots[i] += 1;
        }",
        "pub fn computed(slots: &mut Vec<&mut i32>, i: usize) {
            *slots[i + 1] += 1;
        }",
        "pub struct Proxy([i32; 2]);
        impl std::ops::Index<usize> for Proxy {
            type Output = i32;
            fn index(&self, _: usize) -> &i32 { &self.0[0] }
        }
        impl std::ops::IndexMut<usize> for Proxy {
            fn index_mut(&mut self, _: usize) -> &mut i32 { &mut self.0[0] }
        }
        pub fn custom(v: &mut Vec<Proxy>) {
            v[0][1] = 5;
        }",
        "pub fn raw(slots: &mut Vec<*mut i32>) {
            unsafe { *slots[0] += 1; }
        }",
    ] {
        assert!(indexed_writes(&timeline(source)).is_empty(), "{source}");
    }
}

fn before_on_dot(fixture: &str, clauses: [(&str, &str); 2]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), fixture);
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
    for (attribute, (a, b)) in ["data-tooltip-text", "data-tooltip-brief"]
        .into_iter()
        .zip(clauses)
    {
        let candidates: Vec<_> = doc
            .descendants()
            .filter(|e| e.attribute("data-rv-kind") == Some("dot"))
            .filter_map(|e| e.attribute(attribute))
            .filter(|s| s.contains(a) && s.contains(b))
            .collect();
        assert_eq!(candidates.len(), 1, "{attribute} {a}, {b}");
        let words = candidates[0];
        assert!(words.find(a).unwrap() < words.find(b).unwrap(), "{words}");
    }
}

#[test]
fn write_through_indexed_field_precedes_its_release_on_the_dot() {
    // bb31[2] asserts the addition did not overflow. The destination
    // at bb32[0] is *(*_61).0. The next edge leaves the region of
    // the loan of hs, so the release must follow the write.
    before_on_dot(
        "write_through_element_ref",
        [
            ("writes a new value to *hs[0].r.", "borrow of hs ends here."),
            ("*hs[0].r is written here.", "borrow of hs ends."),
        ],
    );
}

#[test]
fn final_assignment_and_scope_follow_the_indexed_loan_in_mir_order() {
    // In rename the replacement is at bb3[0], the last point in
    // '?4 before the bb3[1] exit. In the Some arm the unused m is
    // checked at bb10[2] and only leaves scope at bb10[5].
    before_on_dot(
        "get_mut_param_967",
        [
            (
                "*n receives the result of String::from.",
                "borrow of names[0] created for n ends here.",
            ),
            (
                "Store the result of String::from in *n.",
                "borrow of names[0] created for n ends.",
            ),
        ],
    );
    before_on_dot(
        "same_line_borrows_1529",
        [
            (
                "borrow of v[0] created for m ends here.",
                "m goes out of scope.",
            ),
            ("borrow of v[0] created for m ends.", "m leaves scope."),
        ],
    );
}

fn receipt_at<'a>(rows: &'a [Value], dest: &str, at: &str) -> &'a Value {
    rows.iter()
        .find(|r| {
            let fact = &r["fact"];
            (match fact["kind"].as_str() {
                Some("Store") => {
                    fact["dest"]["name"] == dest && r["witness"] == format!("Point(At({at}))")
                }
                Some("Result") => {
                    fact["dest"]["name"] == dest && fact["via"]["Selection"]["store"] == at
                }
                Some("Handoff") => {
                    fact["delivery"]["destination"]["Binding"]["dest"]["name"] == dest
                        && fact["delivery"]["origin"]["Borrow"]["issue"] == at
                }
                _ => false,
            }) && r["operator_place"].is_string()
        })
        .unwrap_or_else(|| panic!("no indexed receipt into {dest} at {at}"))
}

fn check_receipt(row: &Value, target: &str, mode: &str) {
    assert_eq!(row["operator_place"], target);
    for style in ["explain", "brief"] {
        let words = row[style].as_str().unwrap();
        assert!(
            words.contains(&format!("{mode} reference"))
                && words.contains(&format!("reference to {target}"))
                && words.to_lowercase().contains("reborrow"),
            "{words}"
        );
    }
}

#[test]
fn receipt_keeps_the_two_results_of_indexing_apart() {
    // _2 = &(*_3) at bb1[1], with _3 returned by Index(1).
    // _5 = &(*_6) at bb2[1], with _6 returned by Index(0).
    let rows = timeline(
        "pub fn two(v: &Vec<i32>) {
        let a = &v[1]; let b = &v[0]; let _ = a == b;
    }",
    );
    for (name, target, slot, at) in [("a", "v[1]", 2, "bb1[1]"), ("b", "v[0]", 5, "bb2[1]")] {
        let r = receipt_at(&rows, name, at);
        assert_eq!(r["fact"]["dest"]["id"]["local"], slot);
        check_receipt(r, target, "immutable");
    }
}

#[test]
fn receipt_distinguishes_the_mutable_borrow_of_the_element() {
    // _4 borrows the collection. IndexMut moves _4, returning
    // _3, then bb1[1] takes the reborrow _2 = &mut (*_3).
    let rows = timeline(
        "pub fn written(v: &mut Vec<i32>) {
        let q = &mut v[1];
        *q += 1;
    }",
    );
    let r = receipt_at(&rows, "q", "bb1[1]");
    check_receipt(r, "v[1]", "mutable");
    assert_eq!(r["fact"]["dest"]["id"]["local"], 2);
    assert!(rows.iter().any(|b| b["fact"]["kind"] == "Borrow"
        && b["fact"]["loan"]["issue"] == "bb0[3]"
        && b["fact"]["loan"]["source"]["name"] == "*v"));
}

#[test]
fn receipt_uses_the_proved_index_across_the_line_break() {
    let rows = timeline(
        "pub fn multiline(v: &Vec<i32>) {
        let first = &v
            [0];
    }",
    );
    check_receipt(receipt_at(&rows, "first", "bb1[1]"), "v[0]", "immutable");
}

#[test]
fn return_keeps_the_reborrow_through_every_result_slot() {
    // first_mut returns _0 = &mut (*_2) after _2, _3 and _4
    // carry the reference. The cell_mut route enters g[i] via
    // _8, then g[i][j] via _6 before _5 and _4.
    for (source, target, at, mode) in [
        (
            "pub fn first_mut(v: &mut Vec<i32>) -> &mut i32 {
            &mut v[0]
        }",
            "v[0]",
            "bb1[5]",
            "mutable",
        ),
        (
            "pub fn cell_mut(g: &mut Vec<Vec<i32>>, i: usize, j: usize) -> &mut i32 {
            &mut g[i][j]
        }",
            "g[i][j]",
            "bb2[7]",
            "mutable",
        ),
        (
            "pub fn by_key(v: &Vec<String>, i: usize) -> &String {
            &v[i]
        }",
            "v[i]",
            "bb1[3]",
            "immutable",
        ),
        (
            "pub fn view(s: &String, i: usize) -> &str {
            &s[i..]
        }",
            "s[i..]",
            "bb1[3]",
            "immutable",
        ),
    ] {
        let rows = timeline(source);
        let r = receipt_at(&rows, "the return value", at);
        check_receipt(r, target, mode);
        assert!(r["explain"].as_str().unwrap().contains("function returns"));
    }
}

#[test]
fn indexed_receipt_requires_a_stable_key_at_every_level() {
    let rows = timeline(
        "pub fn by_key(v: &Vec<String>, i: usize) -> &String {
        &v[i]
    }",
    );
    check_receipt(
        receipt_at(&rows, "the return value", "bb1[3]"),
        "v[i]",
        "immutable",
    );
    for source in [
        "pub fn changed(v: &Vec<i32>, mut i: usize) -> &i32 {
            i += 1;
            &v[i]
        }",
        "pub fn computed(v: &Vec<i32>, i: usize) -> &i32 {
            &v[i+1]
        }",
        "pub fn named(v: &Vec<i32>) -> &i32 {
            let i = 1;
            let i = i - 1;
            &v[i]
        }",
        "pub fn varying(v: &Vec<Vec<i32>>, mut i: usize) -> &i32 {
            i += 1;
            &v[i][0]
        }",
        "pub fn trait_call(v: &Vec<i32>) -> &i32 {
            std::ops::Index::index(v, 0)
        }",
        "pub struct Proxy(i32);
        impl std::ops::Index<usize> for Proxy {
            type Output = i32;
            fn index(&self, _: usize) -> &i32 { &self.0 }
        }
        pub fn nested(v: &Vec<Proxy>) -> &i32 {
            &v[1][0]
        }",
    ] {
        assert!(
            !timeline(source)
                .iter()
                .any(|r| r["operator_place"].is_string()
                    && matches!(
                        r["fact"]["kind"].as_str(),
                        Some("Store" | "Result" | "Handoff")
                    )),
            "{source}"
        );
    }
}

#[test]
fn receipt_of_a_slice_from_a_temporary_names_the_actual_producer() {
    // The two String receivers are _1 and _9. Only the second
    // is the result of String::from. Its range starts at 1.
    let rows = timeline(
        r#"pub fn holder(s: String) {
        let h = &s[..];
        let part = &String::from("abc")[1..];
    }"#,
    );
    check_receipt(receipt_at(&rows, "h", "bb1[2]"), "s[..]", "immutable");
    check_receipt(
        receipt_at(&rows, "part", "bb3[2]"),
        r#"String::from("abc")[1..]"#,
        "immutable",
    );
}

#[test]
fn return_receipts_keep_their_own_arm_and_index() {
    // switchInt(bb0[2]) jumps to bb3 for false, bb1 for true.
    // Each arm finishes the reborrow into _0 on the normal edge
    // of a different Index call.
    let rows = timeline(
        "pub fn branches(v: &Vec<i32>, pick: bool) -> &i32 {
        if pick { &v[1] } else { &v[0] }
    }",
    );
    for (at, target, branch, cue) in [
        ("bb2[2]", "v[1]", 1, "When pick is true, "),
        ("bb4[2]", "v[0]", 3, "In the else branch, "),
    ] {
        let r = receipt_at(&rows, "the return value", at);
        check_receipt(r, target, "immutable");
        assert_eq!(r["arm"], format!("bb0[2] -> bb{branch}[0]"));
        for style in ["explain", "brief"] {
            assert!(r[style].as_str().unwrap().starts_with(cue));
        }
    }
}

#[test]
fn returned_field_selection_reaches_the_correct_collection() {
    // The two calls borrow fields 0 and 1 of *_1, respectively.
    for (method, target, at) in [
        (
            "pub fn take(&self) -> &i32 { &self.boxes[1] }",
            "self.boxes[1]",
            "bb1[2]",
        ),
        (
            "pub fn piece(&self) -> &str { &self.words[1..] }",
            "self.words[1..]",
            "bb1[3]",
        ),
    ] {
        let rows = timeline(&format!(
            "pub struct Heap {{ boxes: Vec<i32>, words: String }}
            impl Heap {{ {method} }}"
        ));
        let r = receipt_at(&rows, "the return value", at);
        check_receipt(r, target, "immutable");
        assert!(!r["explain"].as_str().unwrap().contains("*self"));
    }
}

#[test]
fn conditional_return_follows_the_borrow_and_keeps_the_some_arm() {
    // _17 borrows *_1 at bb5[5], just before the boundary at
    // bb5[5] -> bb5[6]. bb5[8] produces _16 for _15. Only then
    // does the Some arm store &mut (*_15) in _0 at bb6[3].
    let rows = timeline(
        "fn get_or_push<'a>(v: &'a mut Vec<String>, key: &str) -> &'a mut String {
            if let Some(pos) = v.iter().position(|s| s == key) {
                return &mut v[pos];
            }
            v.push(String::from(key));
            v.last_mut().unwrap()
        }",
    );
    let call = rows
        .iter()
        .find(|r| {
            r["role"] == "call"
                && r["route"] == json!(["bb5[5]", "bb5[8]"])
                && r["fact"]["kind"] == "Borrow"
        })
        .unwrap();
    let boundary = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "CallerBoundary" && r["witness"] == "Edge(bb5[5], bb5[6])")
        .unwrap();
    let returned = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Handoff" && r["route"] == json!(["bb5[8]", "bb6[2]", "bb6[3]"])
        })
        .unwrap();
    check_receipt(returned, "v[pos]", "mutable");
    assert_eq!(boundary["mark"], returned["mark"]);
    let first = call["before_dot"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    assert_eq!(first.parse::<u64>().unwrap(), boundary["id"]);
    for style in ["explain", "brief"] {
        for row in [call, boundary, returned] {
            assert!(row[style]
                .as_str()
                .unwrap()
                .starts_with("In the Some arm, "));
        }
    }
}

#[test]
fn nested_return_reborrows_the_first_result_before_getting_the_second() {
    // _9 borrows *_1. The first call gives _8, from which the relay
    // _7 = &mut (*_8) supplies the second call. Its _6 reaches _0
    // through _5 and _4. The viewer inserts each call at its own cut.
    let rows = timeline(
        "pub fn cell_mut(g: &mut Vec<Vec<i32>>, i: usize, j: usize) -> &mut i32 {
            &mut g[i][j]
        }",
    );
    let event = |kind: &str, witness: &str| {
        rows.iter()
            .find(|r| r["fact"]["kind"] == kind && r["witness"] == witness)
            .unwrap_or_else(|| panic!("missing {kind} at {witness}"))
    };
    let start = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Borrow" && r["route"] == json!(["bb0[6]", "bb0[9]"]))
        .unwrap();
    let boundary = event("CallerBoundary", "Edge(bb0[6], bb0[7])");
    let relay = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Relay"
                && r["route"] == json!(["bb0[6]", "bb0[9]", "bb1[0]", "bb1[5]"])
        })
        .unwrap();
    let result = event("Result", "Edge(bb1[5], bb2[0])");
    let returned = receipt_at(&rows, "the return value", "bb2[7]");
    check_receipt(returned, "g[i][j]", "mutable");
    assert_eq!(start["mark"], relay["mark"]);
    assert_eq!(boundary["mark"], result["mark"]);
    assert_eq!(result["mark"], returned["mark"]);
    let order: Vec<u64> = start["before_dot"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .take(2)
        .map(|id| id.parse().unwrap())
        .collect();
    assert_eq!(json!(order), json!([boundary["id"], result["id"]]));
}

#[test]
fn a_long_condition_preserves_the_indexed_return() {
    // The first switch goes to bb4 for false. The true edge
    // of the next switch takes bb5. The Index with RangeFull at
    // bb5[6] returns _14. The two Refs reach _0 at bb6[3].
    let rows = timeline(
        "pub fn piece(s: &String, a: bool, b: bool) -> &str {
            if s.len() > 1 {
                return &s[1..];
            } else if a {
                &s[..]
            } else if b {
                &s[..]
            } else {
                &s[..]
            }
        }",
    );
    let result = receipt_at(&rows, "the return value", "bb6[3]");
    assert_eq!(result["witness"], "Edge(bb5[6], bb6[0])");
    check_receipt(result, "s[..]", "immutable");
    for style in ["explain", "brief"] {
        let text = result[style].as_str().unwrap();
        assert!(text.starts_with("When (s.len() > 1) is false and a is true, "));
        assert!(text.split_whitespace().count() <= 25);
    }
}

#[test]
fn a_later_assignment_to_an_owned_string_does_not_change_the_slice_receipt() {
    // bb1[4] borrows _1 and bb1[7] returns _3 from Index<RangeFull>.
    // _2 = &(*_3) at bb2[2] precedes the move and replacement in _1.
    let rows = timeline(
        r#"pub fn old_value() {
            let mut s = String::from("old");
            let view = &s[..];
            drop(s);
            s = String::from("new");
            drop(s);
        }"#,
    );
    check_receipt(receipt_at(&rows, "view", "bb2[2]"), "s[..]", "immutable");
    // In a loop the reassignment after this same receipt reaches
    // bb8[3] again. It is not strictly later on every visit.
    let repeated = timeline(
        r#"pub fn changed_each_time() {
        let mut v = String::from("abc");
        for _ in 0..3 {
            let a = &v[..];
            let _ = a.len();
            v = String::from("def");
        }
    }"#,
    );
    assert!(!store_at(&repeated, "a", "bb10[2]")["operator_place"].is_string());
    let indirect = timeline(
        "pub fn repoint<'a>(mut v: &'a Vec<String>, other: &'a Vec<String>) -> &'a String {
            let r = &v[0];
            v = other;
            r
        }",
    );
    assert!(indirect.iter().all(|r| !r["operator_place"].is_string()
        || !matches!(r["fact"]["kind"].as_str(), Some("Store" | "Handoff"))));
}

#[test]
fn a_stored_reference_supplies_the_next_vec_index() {
    // _5 is &&Vec<i32>. bb1[0] forms _4 from **_5, the vector
    // behind rows[0]. Only _4 is passed to the second Index call.
    let rows = timeline(
        "pub fn inner<'a>(rows: &Vec<&'a Vec<i32>>) -> &'a i32 {
            &rows[0][1]
        }",
    );
    let relay = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Relay"
                && r["route"] == json!(["bb0[5]", "bb0[6]", "bb1[0]", "bb1[2]"])
        })
        .unwrap();
    assert_eq!(relay["fact"]["passed"]["local"], 4);
    assert_eq!(relay["fact"]["argument"], 1);
    assert_eq!(relay["explain"], "index reborrows *rows[0] immutably.");
    assert_eq!(relay["brief"], "Immutable reborrow of *rows[0] for index.");
    // bb0[5] is the last direct use of rows. The reborrow
    // through the stored reference happens at bb1[0], the final
    // point in the outer receiver's region. The second call gets
    // its result after the outer receiver loan has already ended.
    let event = |kind: &str, witness: &str| {
        rows.iter()
            .find(|r| r["fact"]["kind"] == kind && r["witness"] == witness)
            .unwrap_or_else(|| panic!("missing {kind} at {witness}"))
    };
    let start = event("Borrow", "Point(At(bb0[5]))");
    let last = event("LastUse", "Point(At(bb0[5]))");
    let end = event("End", "Edge(bb1[0], bb1[1])");
    let result = event("Result", "Edge(bb1[2], bb2[0])");
    assert_eq!(start["mark"], relay["mark"]);
    assert_eq!(end["mark"], last["mark"]);
    assert_eq!(end["mark"], result["mark"]);
    let order: Vec<u64> = start["before_dot"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .take(2)
        .map(|id| id.parse().unwrap())
        .collect();
    assert_eq!(json!(order), json!([last["id"], end["id"]]));
    let returned = receipt_at(&rows, "the return value", "bb2[2]");
    check_receipt(returned, "rows[0][1]", "immutable");
    assert!(!returned["explain"].as_str().unwrap().contains("into rows"));
}

#[test]
fn two_shared_references_do_not_reverse_the_indices_or_fix_the_lifetime() {
    // Both methods pass through a second shared reference. Whether
    // the outer parameter has the return lifetime differs.
    for (source, at, name) in [
        (
            "pub fn outer<'a>(rows: &'a Vec<&'a Vec<i32>>) -> &'a i32 {
                &rows[1][0]
            }",
            "bb2[2]",
            "rows[1][0]",
        ),
        (
            "pub fn by_index<'a>(rows: &Vec<&'a Vec<i32>>, i: usize, j: usize) -> &'a i32 {
                &rows[i][j]
            }",
            "bb2[3]",
            "rows[i][j]",
        ),
    ] {
        let rows = timeline(source);
        check_receipt(receipt_at(&rows, "the return value", at), name, "immutable");
    }
    for source in [
        "pub fn changed<'a>(rows: &Vec<&'a Vec<i32>>, mut i: usize) -> &'a i32 {
            i += 1;
            &rows[i][1]
        }",
        "pub fn changed_key<'a>(rows: &Vec<&'a Vec<i32>>, mut i: usize) -> &'a i32 {
            i += 1;
            &rows[0][i]
        }",
    ] {
        for r in timeline(source) {
            if r["fact"]["kind"] == "Handoff" {
                assert!(r["operator_place"].is_null());
            }
            assert!(!r["explain"].as_str().unwrap().contains("reborrows *rows["));
        }
    }
}

fn store_at<'a>(rows: &'a [Value], dest: &str, at: &str) -> &'a Value {
    rows.iter()
        .find(|r| {
            r["fact"]["kind"] == "Store"
                && r["fact"]["dest"]["name"] == dest
                && r["witness"] == format!("Point(At({at}))")
        })
        .unwrap_or_else(|| panic!("missing store into {dest} at {at}"))
}

fn slice_receipt(row: &Value, base: &str, input: u64, result: u64) {
    let adjustment = &row["adjustment"];
    assert_eq!(adjustment["standard"], true);
    assert_eq!(adjustment["input"]["local"], input);
    assert_eq!(adjustment["result"]["local"], result);
    assert_eq!(adjustment["slice_owner"]["name"], base);
    let full = row["explain"].as_str().unwrap();
    let brief = row["brief"].as_str().unwrap();
    assert!(full.contains("holds an immutable reference."), "{full}");
    assert!(brief.contains("gets an immutable reference."), "{brief}");
    assert!(
        full.contains(&format!(
            "reborrows the str slice that Deref returns for {base}"
        )),
        "{full}"
    );
    assert!(
        brief.contains(&format!("Reborrow of the str slice from {base}")),
        "{brief}"
    );
    assert!(!full.contains("returned by indexing"));
}

#[test]
fn a_string_element_coerces_to_a_slice_before_the_receipt() {
    // Index returns _7: &String. _6 and _5 reborrow its referent.
    // Deref on _5 returns _4: &str, then _3 = &(*_4) at bb2[0].
    let rows = timeline(
        "pub fn view(v: &Vec<String>, i: usize) {
        let r: &str = &v[i];
        let _ = r.len();
    }",
    );
    slice_receipt(store_at(&rows, "r", "bb2[0]"), "v[i]", 5, 4);
    // A user-defined Deref may return a completely unrelated str.
    let custom = timeline(
        r#"pub struct Other(pub String);
        impl std::ops::Deref for Other {
            type Target = str;
            fn deref(&self) -> &str { "a static str unrelated to the indexed contents" }
        }
        pub fn alternative(v: &Vec<Other>) {
            let r: &str = &v[0];
            let _ = r.len();
        }"#,
    );
    let row = store_at(&custom, "r", "bb2[0]");
    assert!(row.get("adjustment").is_none());
    for style in ["explain", "brief"] {
        assert!(!row[style].as_str().unwrap().contains("v[0]"));
    }
}

#[test]
fn slice_coercions_preserve_the_lane_and_refuse_a_changing_key() {
    // At bb2[3] _5 = Deref(_6) after index 0. At bb5[3] _11 =
    // Deref(_12) after index 1. The two return edges remain separate.
    let rows = timeline(
        "pub fn lanes(v: &Vec<String>, flag: bool) {
        if flag { let a: &str = &v[0]; } else { let b: &str = &v[1]; }
    }",
    );
    for (dest, at, src, input, result, prefix) in [
        ("a", "bb3[0]", "v[0]", 6, 5, "When flag is true, "),
        ("b", "bb6[0]", "v[1]", 12, 11, "In the else branch, "),
    ] {
        let row = store_at(&rows, dest, at);
        slice_receipt(row, src, input, result);
        for style in ["explain", "brief"] {
            assert!(row[style].as_str().unwrap().starts_with(prefix));
        }
    }
    let changed = timeline(
        "pub fn changed_slice(v: &Vec<String>, mut i: usize) {
        i += 1;
        let r: &str = &v[i];
    }",
    );
    let row = store_at(&changed, "r", "bb3[0]");
    assert!(row.get("adjustment").is_none());
    for style in ["explain", "brief"] {
        assert!(!row[style].as_str().unwrap().contains("v["));
    }
}

#[test]
fn two_slice_receipts_use_their_own_deref_results_on_one_line() {
    // The first call in bb0 takes key 1. The next in bb2 takes
    // key 0. The final reborrows are _2 = &*_3 and _8 = &*_9.
    let rows = timeline(
        "pub fn two(v: &Vec<String>) {
        let a: &str = &v[1]; let b: &str = &v[0];
        let _ = (a, b);
    }",
    );
    slice_receipt(store_at(&rows, "a", "bb2[0]"), "v[1]", 4, 3);
    slice_receipt(store_at(&rows, "b", "bb4[0]"), "v[0]", 10, 9);
    // A named phi source can denote either collection. It is
    // not a compiler scratch Ref on one linear path.
    let indirect = timeline(
        "pub fn indirect<'a>(v: &'a Vec<String>, w: &'a Vec<String>, f: bool) {
        let src = if f { &v[0] } else { &w[1] };
        let r: &str = src;
        let _ = r.len();
    }",
    );
    let row = store_at(&indirect, "r", "bb6[0]");
    assert!(row.get("adjustment").is_none());
    for style in ["explain", "brief"] {
        let text = row[style].as_str().unwrap();
        assert!(!text.contains("v[0]") && !text.contains("w[1]"), "{text}");
    }
}

#[test]
fn deref_is_applied_to_the_indexed_element_after_the_index_borrow() {
    // _8 = &*_1 at bb0[6]. Its use is the direct-use boundary.
    // The Index result _7 supplies _6 at bb1[2], _5 follows at
    // bb1[3] and the str reference _4 arrives from Deref at bb2[0].
    let rows = timeline(
        "pub fn view(v: &Vec<String>, i: usize) {
        let r: &str = &v[i];
        let _ = r.len();
    }",
    );
    let event = |kind: &str, witness: &str| {
        rows.iter()
            .find(|r| r["fact"]["kind"] == kind && r["witness"] == witness)
            .unwrap_or_else(|| panic!("missing {kind} at {witness}"))
    };
    let start = event("Borrow", "Point(At(bb0[6]))");
    let boundary = event("CallerBoundary", "Edge(bb0[6], bb0[7])");
    let relay = event("Relay", "Edge(bb0[9], bb1[0])");
    let result = event("Result", "Edge(bb1[4], bb2[0])");
    assert_eq!(start["mark"], relay["mark"]);
    assert_eq!(boundary["mark"], result["mark"]);
    assert_eq!(result["fact"]["via"]["Deref"]["receiver"]["name"], "v[i]");
    for style in ["explain", "brief"] {
        assert!(result[style].as_str().unwrap().contains("Deref on v[i]"));
    }
    let order: Vec<u64> = start["before_dot"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .take(2)
        .map(|id| id.parse().unwrap())
        .collect();
    assert_eq!(json!(order), json!([boundary["id"], result["id"]]));
}
