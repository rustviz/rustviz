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
        if reborrow {
            purpose_words(&r, "v", expr, dest, false);
        } else {
            assert_eq!(r["fact"]["loan"]["source"]["name"], "v");
            assert_eq!(r["fact"]["loan"]["kind"], "Shared");
            assert_eq!(r["written"]["Index"], expr);
            assert_eq!(selection["selected"], json!({"local":5,"projection":["deref"]}));
            assert_eq!(selection["selected"], selection["final_input"]);
            assert_eq!(r["explain"], "Rust borrows v immutably to copy v[0] into first.");
            assert_eq!(r["brief"], "Immutable borrow of v to copy v[0] into first.");
            assert!(r["evidence"].as_str().unwrap().contains("copied index result at bb4[0]"));
        }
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

fn match_slice<'a>(
    rows: &'a [Value],
    issue: &str,
    call: &str,
    store: &str,
    holder: u64,
    expr: &str,
) -> &'a Value {
    let mut borrowed = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["issue"] == issue);
    let row = borrowed
        .next()
        .unwrap_or_else(|| panic!("no borrow at {issue}"));
    assert!(borrowed.next().is_none());
    let use_site = &row["fact"]["usage"]["Index"];
    assert_eq!(use_site["selection"]["call"], call);
    assert_eq!(use_site["selection"]["store"], store);
    assert_eq!(use_site["selection"]["reborrow"], true);
    assert_eq!(
        use_site["recipient"]["id"],
        json!({"local":holder,"projection":[]})
    );
    assert_eq!(row["written"]["Index"], expr);
    assert_eq!(row["operator_place"], expr);
    assert!(row["explain"].as_str().unwrap().ends_with(&format!(
        "for {expr}. The match receives an immutable reborrow of the slice {expr}."
    )));
    assert!(row["brief"].as_str().unwrap().ends_with(&format!(
        "for {expr}. An immutable reborrow of {expr} for the match."
    )));
    row
}

fn no_match_receipt(rows: &[Value]) {
    assert!(rows.iter().any(|r| r["fact"]["kind"] == "Borrow"));
    for r in rows {
        assert_ne!(
            r["fact"]["usage"]["Index"]["recipient"]["name"],
            "the match"
        );
        for style in ["explain", "brief"] {
            let words = r[style].as_str().unwrap();
            assert!(
                !words.contains("match receives") && !words.contains("for the match."),
                "{words}"
            );
        }
    }
}

#[test]
fn only_a_match_on_the_slice_reference_receives_this_reborrow() {
    // choose: bb1[2] _2 = &(*_3), PlaceMention(_2). bare mentions
    // (*_2) directly. binding stores a reference in the named r.
    let rows = timeline(
        "pub fn choose(v: Vec<String>) -> bool {
        match &v[..] { [] => true, _ => false }
    }",
    );
    let row = match_slice(&rows, "bb0[3]", "bb0[6]", "bb1[2]", 2, "v[..]");
    assert!(row["explain"]
        .as_str()
        .unwrap()
        .starts_with("Rust borrows v immutably"));
    assert!(row["brief"]
        .as_str()
        .unwrap()
        .starts_with("Immutable borrow of v"));
    no_match_receipt(&timeline(
        "pub fn bare(v: Vec<String>) -> bool {
        match v[..] { [] => true, _ => false }
    }",
    ));
    let named = timeline(
        "pub fn binding(v: Vec<String>) -> bool {
        let r = &v[..];
        match r { [] => true, _ => false }
    }",
    );
    purpose_words(&purpose(&named, "r"), "v", "v[..]", "r", false);
    no_match_receipt(&named);
    no_match_receipt(&timeline(
        "pub struct Fake;
    impl std::ops::Index<std::ops::RangeFull> for Fake {
        type Output = [u8];
        fn index(&self, _: std::ops::RangeFull) -> &[u8] { &[0] }
    }
    pub fn distractor(v: Fake) -> bool {
        match &v[..] { [] => true, _ => false }
    }",
    ));
}

#[test]
fn two_matches_on_one_line_keep_their_own_range_and_reference() {
    // The keys are the two distinct RangeFrom aggregates. The
    // first receipt is _3 = &(*_4), the second _12 = &(*_13).
    for (a, b) in [(0, 1), (1, 0), (0, 0)] {
        let rows = timeline(&format!("pub fn two(v: Vec<i32>) {{
            let a = match &v[{a}..] {{ [] => 1, _ => 2 }}; let b = match &v[{b}..] {{ [] => 3, _ => 4 }};
        }}"));
        match_slice(&rows, "bb0[4]", "bb0[7]", "bb1[2]", 3, &format!("v[{a}..]"));
        match_slice(
            &rows,
            "bb5[7]",
            "bb5[10]",
            "bb6[2]",
            12,
            &format!("v[{b}..]"),
        );
    }
}

#[test]
fn the_match_uses_only_a_proved_range_bound() {
    // prefix: the bound is the immutable argument _2. In shifting
    // the second definition of _2 precedes bb1[10] and its receipt.
    let rows = timeline(
        "pub fn prefix(v: Vec<i32>, i: usize) -> bool {
        match &v[i..] { [] => true, _ => false }
    }",
    );
    match_slice(&rows, "bb0[3]", "bb0[9]", "bb1[2]", 3, "v[i..]");
    no_match_receipt(&timeline(
        "pub fn shifting(v: Vec<i32>, mut i: usize) -> bool {
        i += 1;
        match &v[i..] { [] => true, _ => false }
    }",
    ));
}

#[test]
fn a_match_in_each_lane_receives_the_slice_of_its_own_field() {
    // bb1[3] _6 borrows _1.0, bb7[3] _14 borrows _1.1. The
    // corresponding PlaceMention instructions use _4 and _12.
    for (a, b) in [("left", "right"), ("right", "left")] {
        let rows=timeline(&format!("pub struct Pair {{pub left:Vec<String>,pub right:Vec<String>}}
        pub fn arms(p: Pair, f: bool) -> usize {{
            if f {{ match &p.{a}[..] {{ [] => 1, _ => 2 }} }} else {{ match &p.{b}[..] {{ [] => 3, _ => 4 }} }}
        }}"));
        for (r, field, prefix) in [
            (
                match_slice(
                    &rows,
                    "bb1[3]",
                    "bb1[6]",
                    "bb2[2]",
                    4,
                    &format!("p.{a}[..]"),
                ),
                a,
                "When f is true, ",
            ),
            (
                match_slice(
                    &rows,
                    "bb7[3]",
                    "bb7[6]",
                    "bb8[2]",
                    12,
                    &format!("p.{b}[..]"),
                ),
                b,
                "In the else branch, ",
            ),
        ] {
            assert_eq!(r["fact"]["loan"]["source"]["name"], format!("p.{field}"));
            for style in ["explain", "brief"] {
                assert!(
                    r[style].as_str().unwrap().starts_with(prefix),
                    "{}",
                    r[style]
                );
            }
        }
    }
}

fn projected_borrow<'a>(
    rows: &'a [Value],
    sites: [&str; 3],
    holder: u64,
    index: &str,
    part: &str,
    mutable: bool,
) -> &'a Value {
    let [issue, call, store] = sites;
    let mut matches = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["issue"] == issue);
    let row = matches
        .next()
        .unwrap_or_else(|| panic!("no borrow at {issue}"));
    assert!(matches.next().is_none());
    let purpose = &row["fact"]["usage"]["Index"];
    let selection = &purpose["selection"];
    assert_eq!(selection["issue"], issue);
    assert_eq!(selection["call"], call);
    assert_eq!(selection["store"], store);
    assert_eq!(selection["through"], json!([]));
    assert_eq!(selection["selected"], selection["final_input"]);
    assert_eq!(
        purpose["recipient"]["id"],
        json!({"local":holder,"projection":[]})
    );
    assert_eq!(row["written"]["Index"], index);
    assert_eq!(row["operator_place"], part);
    let (how, kind, article) = if mutable {
        ("mutably", "mutable", "a")
    } else {
        ("immutably", "immutable", "an")
    };
    let what = if part.starts_with('*') {
        "reborrow"
    } else {
        "borrow"
    };
    assert!(
        row["explain"].as_str().unwrap().ends_with(&format!(
            "Rust borrows v {how} for {index}. Rust then {what}s {part} {how}."
        )),
        "{}",
        row["explain"]
    );
    let first = if row["explain"].as_str().unwrap().starts_with("Rust ") {
        if mutable {
            "Mutable"
        } else {
            "Immutable"
        }
    } else {
        kind
    };
    assert!(
        row["brief"].as_str().unwrap().ends_with(&format!(
            "{first} borrow of v for {index}. Then {article} {kind} {what} of {part}."
        )),
        "{}",
        row["brief"]
    );
    row
}

const ITEMS: &str = "pub struct Item { pub name: String, pub nick: String }";

#[test]
fn the_two_field_borrows_follow_their_own_index_results() {
    // The Ref of _7's field is stored in _6. The other Ref, of
    // _10's field, is stored in _9 even when the order is swapped.
    for ((a, x), (b, y)) in [((0, "name"), (1, "nick")), ((1, "nick"), (0, "name"))] {
        let rows = timeline(&format!(
            r#"{ITEMS}
        pub fn names(v: Vec<Item>) {{
            println!("{{}} {{}}", v[{a}].{x}, v[{b}].{y});
        }}"#
        ));
        projected_borrow(
            &rows,
            ["bb0[7]", "bb0[8]", "bb1[1]"],
            6,
            &format!("v[{a}]"),
            &format!("v[{a}].{x}"),
            false,
        );
        projected_borrow(
            &rows,
            ["bb1[5]", "bb1[6]", "bb2[1]"],
            9,
            &format!("v[{b}]"),
            &format!("v[{b}].{y}"),
            false,
        );
    }
}

#[test]
fn projected_borrows_follow_the_selected_control_flow_lane() {
    for ((a, x), (b, y)) in [((1, "name"), (0, "nick")), ((0, "nick"), (1, "name"))] {
        let rows = timeline(&format!(
            r#"{ITEMS}
        pub fn flipped(v: Vec<Item>, take: bool) {{
            if take {{ println!("{{}}", v[{a}].{x}); }} else {{ println!("{{}}", v[{b}].{y}); }}
        }}"#
        ));
        for (row, prefix) in [
            (
                projected_borrow(
                    &rows,
                    ["bb1[7]", "bb1[8]", "bb2[1]"],
                    8,
                    &format!("v[{a}]"),
                    &format!("v[{a}].{x}"),
                    false,
                ),
                "When take is true, ",
            ),
            (
                projected_borrow(
                    &rows,
                    ["bb6[7]", "bb6[8]", "bb7[1]"],
                    22,
                    &format!("v[{b}]"),
                    &format!("v[{b}].{y}"),
                    false,
                ),
                "In the else branch, ",
            ),
        ] {
            for style in ["explain", "brief"] {
                assert!(
                    row[style].as_str().unwrap().starts_with(prefix),
                    "{}",
                    row[style]
                );
            }
        }
    }
}

#[test]
fn the_explicit_mutable_borrow_and_the_method_receiver_borrow_different_fields() {
    // _4 = &mut ((*_5).1), before the call's _3 = &mut (*_4).
    // The later method uses _7 = &((*_8).0).
    let rows = timeline(&format!(
        "{ITEMS}
    pub fn write(x: &mut String) {{ x.push('!'); }}
    pub fn read_write(mut v: Vec<Item>) -> usize {{
        write(&mut v[0].nick);
        v[1].name.len()
    }}"
    ));
    projected_borrow(
        &rows,
        ["bb0[5]", "bb0[6]", "bb1[1]"],
        4,
        "v[0]",
        "v[0].nick",
        true,
    );
    projected_borrow(
        &rows,
        ["bb2[7]", "bb2[8]", "bb3[1]"],
        7,
        "v[1]",
        "v[1].name",
        false,
    );
}

#[test]
fn a_reborrow_through_a_stored_reference_names_its_referent() {
    let rows = timeline("pub fn check(v: Vec<&i32>) { assert_eq!(*v[0], 2); }");
    projected_borrow(
        &rows,
        ["bb0[5]", "bb0[6]", "bb1[1]"],
        4,
        "v[0]",
        "*v[0]",
        false,
    );
    let rows = timeline("pub fn indirect(v: Vec<&&String>) -> usize { v[1].len() }");
    projected_borrow(
        &rows,
        ["bb0[3]", "bb0[4]", "bb1[0]"],
        2,
        "v[1]",
        "**v[1]",
        false,
    );
    for (a, b) in [(0, 1), (1, 0)] {
        let rows = timeline(&format!(
            "pub fn compare(v: Vec<(&i32, &i32)>) {{
            assert_eq!(*v[{a}].{b}, *v[{b}].{a});
        }}"
        ));
        projected_borrow(
            &rows,
            ["bb0[5]", "bb0[6]", "bb1[1]"],
            4,
            &format!("v[{a}]"),
            &format!("*v[{a}].{b}"),
            false,
        );
        projected_borrow(
            &rows,
            ["bb1[5]", "bb1[6]", "bb2[1]"],
            7,
            &format!("v[{b}]"),
            &format!("*v[{b}].{a}"),
            false,
        );
    }
}

#[test]
fn temporary_projection_requires_a_proved_key_standard_index_and_safe_reference() {
    let rows = timeline(&format!(
        r#"{ITEMS}
    pub fn fixed(v: Vec<Item>, i: usize) {{
        println!("{{}}", v[i].name);
    }}"#
    ));
    projected_borrow(
        &rows,
        ["bb0[7]", "bb0[10]", "bb1[2]"],
        7,
        "v[i]",
        "v[i].name",
        false,
    );
    let rows = timeline(&format!(
        r#"{ITEMS}
    pub fn changed(v: Vec<Item>, mut i: usize) {{
        i += 1;
        println!("{{}}", v[i].name);
    }}
    pub fn computed(v: Vec<Item>, i: usize) {{
        println!("{{}}", v[i + 1].name);
    }}
    pub struct Proxy(pub Item);
    impl std::ops::Index<usize> for Proxy {{
        type Output = Item;
        fn index(&self, _: usize) -> &Self::Output {{ &self.0 }}
    }}
    pub fn not_vec(p: Proxy) {{ println!("{{}}", p[1].name); }}
    pub fn danger(v: Vec<*const i32>) {{ unsafe {{ println!("{{}}", *v[0]); }} }}
    pub fn no_ref(v: Vec<(i32, i32)>) -> i32 {{ v[1].0 }}
    pub fn direct(v: Vec<i32>) {{ println!("{{}}", v[0]); }}
    pub fn explicit(v: Vec<(&i32, &i32)>) {{
        let named = &v[0].1;
        println!("{{}}", named);
    }}"#
    ));
    let mut checked = 0;
    for r in rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["to"]["Call"]["callee"] == "index")
    {
        checked += 1;
        assert_ne!(
            r["fact"]["usage"]["Index"]["recipient"]["name"],
            "a temporary"
        );
        for style in ["explain", "brief"] {
            let text = r[style].as_str().unwrap();
            assert!(
                !text.contains("Rust then ") && !text.contains(". Then "),
                "{text}"
            );
        }
    }
    assert_eq!(checked, 7);
}

fn operation_label<'a>(rows: &'a [Value], fact: &str, last: &str, expected: &str) -> &'a Value {
    let mut relevant = rows.iter().filter(|r| {
        r["fact"]["kind"] == fact
            && r["route"]
                .as_array()
                .unwrap()
                .last()
                .is_some_and(|s| s == last)
    });
    let r = relevant
        .next()
        .unwrap_or_else(|| panic!("no {fact} to {last}"));
    assert!(relevant.next().is_none(), "ambiguous {fact} to {last}");
    assert_eq!(r["written"]["Index"], expected, "{fact} at {last}");
    for style in ["explain", "brief"] {
        let words = r[style].as_str().unwrap();
        assert!(words.contains(expected), "{words}");
    }
    r
}

#[test]
fn a_mutable_counter_never_names_the_other_index_on_the_same_line() {
    // The first and last Index inputs copy local _2. The middle
    // calls take literal 1, one on each side of the write to _2.
    let rows = timeline(
        r#"pub fn positions(v: Vec<String>, mut i: usize) {
        println!("{} {}", v[i].len(), v[1].len());
        i = 0;
        println!("{} {}", v[1].len(), v[i].len());
    }"#,
    );
    for (call, len, label) in [
        ("bb0[12]", "bb1[3]", "v[…]"),
        ("bb2[8]", "bb3[2]", "v[1]"),
        ("bb8[21]", "bb9[2]", "v[1]"),
        ("bb10[10]", "bb11[3]", "v[…]"),
    ] {
        operation_label(&rows, "Borrow", call, label);
        operation_label(&rows, "Relay", len, label);
    }
    for call in ["bb0[12]", "bb10[10]"] {
        let r = operation_label(&rows, "Copy", call, "v[…]");
        assert_eq!(r["explain"], "v[…] uses a copy of i.");
        assert_eq!(r["brief"], "Copy of i for v[…].");
    }
}

#[test]
fn an_unproved_key_does_not_hide_the_other_lane_or_its_literal() {
    for (yes, no, left, right) in [
        (
            "i = 0; v[i].len()",
            "v[1].len()",
            ("bb1[7]", "v[…]"),
            ("bb4[4]", "v[1]"),
        ),
        (
            "v[1].len()",
            "i = 0; v[i].len()",
            ("bb1[4]", "v[1]"),
            ("bb4[7]", "v[…]"),
        ),
    ] {
        let rows = timeline(&format!(
            "pub fn lane(v: Vec<String>, mut i: usize, f: bool) -> usize {{
            if f {{ {yes} }} else {{ {no} }}
        }}"
        ));
        for ((at, label), prefix) in [(left, "When f is true, "), (right, "In the else branch, ")] {
            let r = operation_label(&rows, "Borrow", at, label);
            for style in ["explain", "brief"] {
                assert!(
                    r[style].as_str().unwrap().starts_with(prefix),
                    "{}",
                    r[style]
                );
            }
        }
    }
}

#[test]
fn each_nested_key_comes_from_its_own_operand() {
    // _17 copies the modified _2, _18 copies _3. The next
    // pair is reversed. Keep the other bound and its copy.
    let rows = timeline(
        r#"pub fn nested(rows: Vec<Vec<String>>, mut i: usize, j: usize) {
        i = i.wrapping_add(1);
        println!("{}", rows[i][j].len());
        println!("{}", rows[j][i].len());
    }"#,
    );
    for (first, second, method, base, expr) in [
        ("bb1[17]", "bb2[5]", "bb3[3]", "rows[…]", "rows[…][j]"),
        ("bb7[23]", "bb8[5]", "bb9[3]", "rows[j]", "rows[j][…]"),
    ] {
        operation_label(&rows, "Borrow", first, base);
        operation_label(&rows, "Copy", second, expr);
        operation_label(&rows, "Relay", method, expr);
    }
    let stable = timeline(
        r#"pub fn stable(rows: Vec<Vec<String>>, i: usize, j: usize) {
        println!("{}", rows[i][j].len());
    }"#,
    );
    operation_label(&stable, "Copy", "bb1[5]", "rows[i][j]");
    operation_label(&stable, "Relay", "bb2[3]", "rows[i][j]");
}

#[test]
fn a_call_result_or_changed_bound_cannot_be_a_stable_subscript() {
    let rows = timeline(
        "pub fn calls(v: Vec<String>, mut i: usize, choose: fn() -> usize) -> usize {
        i += 1;
        v[choose()].len() + v[i].len()
    }",
    );
    // bb1[9] computes _9 by call. bb4[7] copies the updated _2.
    for (at, len) in [("bb2[1]", "bb3[3]"), ("bb4[8]", "bb5[3]")] {
        operation_label(&rows, "Borrow", at, "v[…]");
        operation_label(&rows, "Relay", len, "v[…]");
    }
    let range = timeline(
        r#"pub fn bound(v: Vec<u8>, mut n: usize) {
        n += 1;
        println!("{:?}", &v[..n]);
    }"#,
    );
    // bb1[13] _12 = RangeTo { end: move _13 }, copied from _2.
    operation_label(&range, "Borrow", "bb1[15]", "v[…]");
}

#[test]
fn a_shadowed_index_does_not_confuse_the_two_copies() {
    let rows = timeline(
        r#"pub fn cross(v: Vec<String>, i: usize) {
        println!("{}", v[i].len());
        let i = 1;
        println!("{}", v[i].len());
    }"#,
    );
    for (call, source) in [("bb0[12]", 2), ("bb5[23]", 20)] {
        let r = operation_label(&rows, "Copy", call, "v[…]");
        assert_eq!(r["fact"]["source"]["id"]["local"], source);
        operation_label(&rows, "Borrow", call, "v[…]");
    }
}

fn push_interval(
    rows: &[Value],
    place: &str,
    source: usize,
    slot: usize,
    (block, reserve, activate): (usize, usize, usize),
    prefix: &str,
) {
    let issue = format!("bb{block}[{reserve}]");
    let edge = format!("Edge(bb{block}[{activate}], bb{}[0])", block + 1);
    let interval: Vec<_> = rows
        .iter()
        .filter(|r| {
            r["fact"]["loan"]["source"]["name"] == place
                && matches!(
                    r["fact"]["kind"].as_str(),
                    Some("Reserve" | "Activate" | "End")
                )
        })
        .collect();
    assert_eq!(interval.len(), 3, "{place}");
    for (i, kind) in ["Reserve", "Activate", "End"].into_iter().enumerate() {
        let p = interval[i];
        assert_eq!(p["node"], interval[0]["node"]);
        assert_eq!(p["fact"]["kind"], kind);
        let loan = &p["fact"]["loan"];
        assert_eq!(loan, &interval[0]["fact"]["loan"]);
        assert_eq!(loan["index"], slot);
        assert_eq!(loan["issue"], issue);
        assert_eq!(loan["source"]["id"]["local"], source);
        assert_eq!(
            p["witness"],
            if i == 0 {
                format!("Point(At({issue}))")
            } else {
                edge.clone()
            }
        );
    }
    assert_eq!(interval[1]["fact"]["method"]["method"], "push");
    assert_eq!(interval[2]["fact"]["returning"]["Named"], "push");
    if place.contains('[') {
        // The call and dot share a hover. The viewer must insert
        // this index input and its entire method sentence before
        // this input's own release, including on a repeated call.
        let icon: Vec<_> = rows
            .iter()
            .filter(|r| r["node"] == interval[0]["node"])
            .collect();
        let plan: Vec<_> = icon[0]["before_dot"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .take(icon.len())
            .map(|id| id.parse::<u64>().unwrap())
            .collect();
        let input = icon
            .iter()
            .position(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["index"] == slot - 1)
            .unwrap();
        let release = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "End"
                    && r["fact"]["loan"] == icon[input]["fact"]["loan"]
                    && r["witness"] == edge
            })
            .unwrap();
        assert_eq!(icon[input + 1..input + 4], interval);
        for &id in &plan[input..input + 4] {
            assert_eq!(release["id"], id);
        }
    }
    let combined = |style: &str| {
        interval
            .iter()
            .map(|p| p[style].as_str().unwrap())
            .collect::<Vec<_>>()
            .join(" ")
    };
    // The whole arrow shares one path heading. Check its scope
    // and each independently readable clause, even when joined.
    if !prefix.is_empty() {
        let heading = rows
            .iter()
            .find(|r| r["node"] == interval[0]["node"] && r["fact"]["kind"] == "Borrow")
            .unwrap();
        for style in ["explain", "brief"] {
            assert!(heading[style].as_str().unwrap().starts_with(prefix));
        }
        for r in &interval {
            assert_eq!(r["cue"], heading["cue"]);
            for word in r["standalone"].as_array().unwrap() {
                assert!(word.as_str().unwrap().starts_with(prefix));
            }
        }
    }
    assert_eq!(
        combined("explain"),
        format!("push borrows {place} mutably until the call returns.")
    );
    assert_eq!(
        combined("brief"),
        format!("Mutable borrow of {place} for push until return.")
    );
}

#[test]
fn same_row_calls_activate_and_return_their_own_indexed_reborrows() {
    // _4 and _8 are distinct IndexMut results. bw1 reborrows
    // **_4 into _3, bw3 reborrows **_8 into _7. Their regions
    // contain bb1[0..=2] and bb3[0..=2] respectively.
    let rows = timeline(
        "pub fn same(mut refs: Vec<&mut String>) {
        refs[0].push('a'); refs[1].push('b');
    }",
    );
    push_interval(&rows, "*refs[0]", 4, 1, (1, 0, 2), "");
    push_interval(&rows, "*refs[1]", 8, 3, (3, 0, 2), "");
}

#[test]
fn method_receiver_can_be_a_field_or_the_value_behind_a_field() {
    // _3 = &mut ((*_4).0), _7 = &mut (*((*_8).1)).
    let rows = timeline(
        "pub fn fields(mut pair: Vec<(String, &mut String)>) {
        pair[1].0.push('c');
        pair[1].1.push('d');
    }",
    );
    push_interval(&rows, "pair[1].0", 4, 1, (1, 1, 2), "");
    push_interval(&rows, "*pair[1].1", 8, 3, (3, 1, 2), "");
}

#[test]
fn changing_the_lane_changes_which_receiver_is_activated() {
    for (a, b, x, y) in [
        (
            "pair[0].0.push('e')",
            "pair[1].1.push('f')",
            "pair[0].0",
            "*pair[1].1",
        ),
        (
            "pair[1].1.push('f')",
            "pair[0].0.push('e')",
            "*pair[1].1",
            "pair[0].0",
        ),
    ] {
        let rows = timeline(&format!(
            "pub fn lanes(mut pair: Vec<(String, &mut String)>, h: bool) {{
            if h {{
                {a};
            }} else {{
                {b};
            }}
        }}"
        ));
        push_interval(&rows, x, 6, 1, (2, 1, 2), "When h is true, ");
        push_interval(&rows, y, 10, 3, (5, 1, 2), "In the else branch, ");
    }
}

#[test]
fn the_receiver_interval_requires_a_proved_key() {
    let rows = timeline(
        "pub fn changed(mut refs: Vec<&mut String>, mut i: usize, choose: fn() -> usize) {
        refs[1].push('g');
        i = 0;
        refs[i].push('h');
        refs[choose()].push('i');
    }",
    );
    // The latter subscripts pass a copy of the assigned _2 and a
    // function result. Only the first index is stable.
    assert!(!rows.iter().any(|r| r["fact"]["kind"] == "Reserve"
        && matches!(
            r["fact"]["loan"]["source"]["id"]["local"].as_u64(),
            Some(10 | 15)
        )));
    push_interval(&rows, "*refs[1]", 6, 1, (1, 0, 2), "");
}

#[test]
fn a_named_holder_or_returned_reference_has_its_own_interval() {
    // The return from inner keeps bw1 live into bb2. Even though
    // _3 supplied argument 1, it has no exit on bb1[2] -> bb2[0].
    let held = timeline(
        "pub struct Record(String);
    impl Record { pub fn inner(&mut self) -> &mut String { &mut self.0 } }
    pub fn held(mut refs: Vec<&mut Record>) {
        let held = refs[0].inner();
        held.push('z');
        refs[1].0.push('x');
    }",
    );
    assert!(!held.iter().any(|r| r["witness"] == "Edge(bb1[2], bb2[0])"
        && r["fact"]["kind"] == "End"
        && r["fact"]["loan"]["index"] == 1));
    let rows = timeline(
        "pub fn through(mut refs: Vec<&mut String>, i: usize) {
        refs[i].push('j');
        let one = &mut refs[0];
        one.push('k');
    }",
    );
    assert!(!rows
        .iter()
        .any(|r| r["fact"]["kind"] == "Activate"
            && r["fact"]["loan"]["source"]["name"] == "*refs[0]"));
    push_interval(&rows, "*refs[i]", 5, 1, (1, 0, 3), "");
    push_interval(&rows, "**one", 8, 4, (3, 5, 6), "");
}

fn indexed_element_copy(
    rows: &[Value],
    issue: &str,
    at: &str,
    receiver: &str,
    label: &str,
    slot: &str,
) {
    let r = operation_label(rows, "Borrow", at, label);
    assert_eq!(r["route"], json!([issue, at]));
    assert_eq!(
        r["explain"],
        format!("Rust borrows {receiver} immutably to copy {label} into {slot}.")
    );
    assert_eq!(
        r["brief"],
        format!("Immutable borrow of {receiver} to copy {label} into {slot}.")
    );
}

#[test]
fn an_array_subscript_and_a_vector_argument_have_separate_keys() {
    // _5 = &_1[_6] with _6 = copy _2, then index(_, const 0).
    // _10 = &_1[_11] with _11 = const 1, then index(_, move _13)
    // with _13 = copy _2. Neither operand proves the other.
    let rows = timeline(
        r#"pub fn stable(rows: [Vec<&str>; 2], i: usize) {
        let a = rows[i][0];
        let b = rows[1][i];
        println!("{a} {b}");
    }"#,
    );
    // The returned references are dereferenced by Copy at bb2[0]
    // and bb4[0]. Check both the array receiver and the copied element.
    for (issue, at, receiver, label, slot) in [
        ("bb1[0]", "bb1[1]", "rows[i]", "rows[i][0]", "a"),
        ("bb3[0]", "bb3[3]", "rows[1]", "rows[1][i]", "b"),
    ] {
        indexed_element_copy(&rows, issue, at, receiver, label, slot);
    }
    let changed = timeline(
        r#"pub fn changed(rows: [Vec<&str>; 2], i: usize, mut j: usize) {
        j = j.wrapping_add(1);
        let left = rows[i][j];
        let right = rows[j][i];
        println!("{left} {right}");
    }"#,
    );
    // _11 and _15 copy the updated argument. On either side a
    // purpose requires a proof of both keys.
    for at in ["bb2[3]", "bb4[3]"] {
        let r = changed
            .iter()
            .find(|r| r["fact"]["kind"] == "Borrow" && r["route"][1] == at)
            .unwrap();
        assert!(r["written"].is_null());
        for style in ["explain", "brief"] {
            assert!(!r[style].as_str().unwrap().contains("[j]"));
        }
    }
}

#[test]
fn nested_array_indices_follow_their_own_checked_copies() {
    // bb2[0] &_1[_7][_9] from j and i. bb5[0] &_1[_14][_16]
    // from i and j. The outer overloaded calls pass 0 and 1.
    let rows = timeline(
        r#"pub fn nested(rows: [[Vec<&str>; 2]; 2], i: usize, j: usize) {
        let a = rows[j][i][0];
        let b = rows[i][j][1];
        println!("{a} {b}");
    }"#,
    );
    // The final copies at bb3[0] and bb6[0] read *_5 and *_12.
    for (issue, at, receiver, label, slot) in [
        ("bb2[0]", "bb2[1]", "rows[j][i]", "rows[j][i][0]", "a"),
        ("bb5[0]", "bb5[1]", "rows[i][j]", "rows[i][j][1]", "b"),
    ] {
        indexed_element_copy(&rows, issue, at, receiver, label, slot);
    }
    let chosen = timeline(
        r#"pub fn chosen(rows: [Vec<&str>; 2], i: usize, choose: fn() -> usize) {
        let a = rows[choose()][i];
        println!("{a}");
    }"#,
    );
    // The earlier key is itself a call result, even though _10
    // holds a good copy of i for the overloaded operator.
    let r = chosen
        .iter()
        .find(|r| r["fact"]["kind"] == "Borrow" && r["route"][1] == "bb2[3]")
        .unwrap();
    assert!(r["written"].is_null());
}

fn array_borrow<'a>(rows: &'a [Value], issue: &str) -> &'a Value {
    let mut found = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["issue"] == issue);
    let r = found
        .next()
        .unwrap_or_else(|| panic!("no borrower at {issue}"));
    assert!(found.next().is_none(), "multiple borrowers at {issue}");
    r
}

fn slice_receiver(r: &Value, label: &str, method: &str, input: u32, result: u32) {
    let source = &r["fact"]["loan"]["source"];
    assert_eq!(source["name"], label);
    assert_eq!(r["written"]["Method"]["method"], method);
    assert_eq!(r["written"]["Method"]["receiver"], label);
    let adj = &r["adjustment"];
    assert_eq!(adj["slice_owner"], *source);
    assert_eq!(adj["standard"], true);
    assert_eq!(adj["input"], json!({"local":input, "projection":[]}));
    assert_eq!(adj["result"], json!({"local":result, "projection":[]}));
    assert!(r["explain"].as_str().unwrap().contains(&format!(
        "immutable borrow of {label} starts here. Rust passes this array reference to {method} as a slice reference."
    )));
    assert!(r["brief"].as_str().unwrap().contains(&format!(
        "{label} borrowed (immutable). {method} gets the array reference as a slice reference."
    )));
}

#[test]
fn two_array_receivers_keep_their_own_slice_references() {
    // _5 = &_1, then _4 = move _5 as &[String] and len(move _4).
    // The second invocation takes _7 from _8 = &_2 instead.
    let rows = timeline(
        r#"pub fn pair(a: [String; 2], b: [String; 3]) -> usize {
            a.len() + b.len()
        }"#,
    );
    slice_receiver(array_borrow(&rows, "bb0[3]"), "a", "len", 5, 4);
    slice_receiver(array_borrow(&rows, "bb1[4]"), "b", "len", 8, 7);

    let twice = timeline(
        r#"pub fn twice(a: [String; 2]) -> usize {
            a.len() + a.len()
        }"#,
    );
    slice_receiver(array_borrow(&twice, "bb0[3]"), "a", "len", 4, 3);
    slice_receiver(array_borrow(&twice, "bb1[4]"), "a", "len", 7, 6);
}

#[test]
fn array_method_follows_the_borrow_in_each_arm() {
    // bb1 uses _6 -> _5, bb3 uses _8 -> _7. Swapping the two
    // arguments changes the bases without changing these temporaries.
    for (yes, no) in [("b", "a"), ("a", "b")] {
        let rows = timeline(&format!(
            r#"pub fn lanes(a: [String; 2], b: [String; 2], choose: bool) -> usize {{
                if choose {{
                    {yes}.len()
                }} else {{
                    {no}.len()
                }}
            }}"#
        ));
        let first = array_borrow(&rows, "bb1[2]");
        let second = array_borrow(&rows, "bb3[2]");
        slice_receiver(first, yes, "len", 6, 5);
        slice_receiver(second, no, "len", 8, 7);
        for style in ["explain", "brief"] {
            assert!(first[style]
                .as_str()
                .unwrap()
                .starts_with("When choose is true, "));
            assert!(second[style]
                .as_str()
                .unwrap()
                .starts_with("In the else branch, "));
        }
    }
}

#[test]
fn an_iterator_can_retain_the_borrow_after_the_array_conversion() {
    let rows = timeline(
        r#"pub fn iter(a: [String; 2]) -> usize {
            a.iter().count()
        }"#,
    );
    slice_receiver(array_borrow(&rows, "bb0[3]"), "a", "iter", 4, 3);
    // iter(move _3) returns _2. count(move _2) is the end edge.
    let end = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "End" && r["fact"]["loan"]["issue"] == "bb0[3]")
        .unwrap();
    assert_eq!(end["witness"], "Edge(bb1[1], bb2[0])");
    assert!(end["explain"]
        .as_str()
        .unwrap()
        .contains("ends when count returns."));
    assert!(end["brief"]
        .as_str()
        .unwrap()
        .contains("ends on return from count."));

    let same = timeline(
        r#"pub fn iter_and_len(a: [String; 2]) -> usize {
            a.iter().count() + a.len()
        }"#,
    );
    slice_receiver(array_borrow(&same, "bb0[4]"), "a", "iter", 5, 4);
    slice_receiver(array_borrow(&same, "bb2[4]"), "a", "len", 8, 7);
}

#[test]
fn an_array_element_requires_a_proved_key_before_unsizing() {
    // _7 = copy _2 but _12 copies the changed _3. Both adjust a
    // reference to an inner array, with independent bounds checks.
    let rows = timeline(
        r#"pub fn adjusted(a: [[String; 2]; 2], i: usize, mut j: usize) -> usize {
            j = 1;
            a[i].len() + a[j].len()
        }"#,
    );
    let first = array_borrow(&rows, "bb1[0]");
    let changed = array_borrow(&rows, "bb3[0]");
    slice_receiver(first, "a[i]", "len", 6, 5);
    assert_eq!(
        first["fact"]["loan"]["source"]["id"]["projection"][0]["index"],
        7
    );
    assert_eq!(
        changed["fact"]["loan"]["source"]["id"]["projection"][0]["index"],
        12
    );
    assert!(changed["adjustment"].is_null());
    for style in ["explain", "brief"] {
        let words = changed[style].as_str().unwrap();
        assert!(!words.contains("a[") && !words.contains("slice reference"));
    }
}

#[test]
fn array_receiver_is_distinct_from_a_string_element_and_from_an_argument() {
    let rows = timeline(
        r#"pub fn alternate(a: [String; 2], i: usize, b: [String; 2]) -> usize {
            let left = a[i].len();
            left + b.len()
        }"#,
    );
    // String::len takes _5 directly. Only the second call unsizes _11.
    assert!(array_borrow(&rows, "bb1[0]")["adjustment"].is_null());
    slice_receiver(array_borrow(&rows, "bb2[8]"), "b", "len", 11, 10);
    // A written &a and a subsequent reborrow, or an explicit cast,
    // cannot be joined to the method's own implicit reference.
    let negative = timeline(
        r#"pub fn free(a: [String; 2]) -> usize {
            fn len(_: &[String]) -> usize { 0 }
            len(&a)
        }
        pub fn explicit(a: [String; 2]) -> usize { <[String]>::len(&a) }
        pub fn wrapped(a: [String; 2]) -> usize { (&a as &[String]).len() }
        pub fn not_slice(a: [String; 2]) -> usize {
            trait Local { fn len(&self) -> usize; }
            impl Local for [String; 2] { fn len(&self) -> usize { 2 } }
            a.len()
        }"#,
    );
    let borrows: Vec<_> = negative
        .iter()
        .filter(|r| r["fact"]["kind"] == "Borrow")
        .collect();
    assert_eq!(borrows.len(), 4);
    for r in borrows {
        assert!(r["adjustment"].is_null());
        for style in ["explain", "brief"] {
            assert!(!r[style].as_str().unwrap().contains("slice reference"));
        }
    }
}

#[test]
fn a_dynamic_array_selection_cannot_take_the_next_calls_literal() {
    // _6 comes from a call at bb0[6]. Only _12 is const 1_usize.
    let rows = timeline(
        r#"pub fn dynamic(rows: [[String; 1]; 2], choose: fn() -> usize) -> usize {
            rows[choose()].len() + rows[1].len()
        }"#,
    );
    let dynamic = array_borrow(&rows, "bb2[0]");
    assert_eq!(
        dynamic["fact"]["loan"]["source"]["id"]["projection"][0]["index"],
        6
    );
    assert!(dynamic["adjustment"].is_null());
    for style in ["explain", "brief"] {
        assert!(!dynamic[style].as_str().unwrap().contains("rows["));
    }
    let literal = array_borrow(&rows, "bb4[0]");
    slice_receiver(literal, "rows[1]", "len", 11, 10);
    assert_eq!(
        literal["fact"]["loan"]["source"]["id"]["projection"][0]["index"],
        12
    );
    // The explicit as_slice takes the array reference itself.
    let explicit = timeline(
        r#"pub fn as_slice(a: [String; 2]) -> usize {
            a.as_slice().len()
        }"#,
    );
    let borrow = array_borrow(&explicit, "bb0[3]");
    assert_eq!(borrow["fact"]["to"]["Call"]["callee"], "as_slice");
    assert!(borrow["adjustment"].is_null());
}

#[test]
fn swapping_array_elements_keeps_the_conversion_in_its_arm() {
    // _6 is assigned at bb1[3], _10 at bb4[3]. The two calls
    // consume _4 and _8 respectively after separate bounds checks.
    for (left, right) in [(1, 0), (0, 1)] {
        let rows = timeline(&format!(
            r#"pub fn source(rows: [[String; 2]; 2], flag: bool) -> usize {{
                if flag {{
                    rows[{left}].len()
                }} else {{
                    rows[{right}].len()
                }}
            }}"#
        ));
        for (at, index, input, cue) in [
            ("bb2[0]", left, 5, "When flag is true, "),
            ("bb5[0]", right, 9, "In the else branch, "),
        ] {
            let r = array_borrow(&rows, at);
            slice_receiver(r, &format!("rows[{index}]"), "len", input, input - 1);
            for style in ["explain", "brief"] {
                assert!(r[style].as_str().unwrap().starts_with(cue));
                assert!(!r[style]
                    .as_str()
                    .unwrap()
                    .contains(&format!("rows[{}]", 1 - index)));
            }
        }
    }
}

#[test]
fn break_reborrows_this_index_result_without_freezing_the_counter() {
    // The loop test uses _9 at bb3[0]. The break copies the counter
    // again into _15 and receives _13 from the second Index call.
    // bb6[2] is _3 = &(*_13), before the let finishes.
    let rows = timeline(
        r#"pub fn search(v: Vec<String>) {
    let mut i = 0;
    let found = loop {
        if v[i].len() == 2 {
            break &v[i];
        }
        i += 1;
    };
    println!("{found}");
}"#,
    );
    let r = receipt_at(&rows, "found", "bb6[2]");
    check_receipt(r, "v[…]", "immutable");
    assert_eq!(r["fact"]["dest"]["id"]["local"], 3);
    for style in ["explain", "brief"] {
        let s = r[style].as_str().unwrap();
        assert!(s.starts_with("When v[i].len() == 2, found "), "{s}");
        assert!(s.contains("once the let ends on L8."), "{s}");
        assert_eq!(s.matches("v[i]").count(), 1);
        assert!(s.split_whitespace().count() <= 25, "{s}");
    }
}

#[test]
fn neighbouring_receipts_keep_only_their_own_proved_subscripts() {
    // Index takes copy _2 (via _6 and _16) on either side of
    // _2 = const 2_usize. The other two calls take literal operands.
    let rows = timeline(
        "pub fn same_row(v: &Vec<i32>, mut i: usize) {
        let a = &v[i]; let b = &v[0];
        i = 2;
        let c = &v[1]; let d = &v[i];
        let _ = (a, b, c, d);
    }",
    );
    for (dest, at, label) in [
        ("a", "bb1[2]", "v[…]"),
        ("b", "bb2[1]", "v[0]"),
        ("c", "bb3[1]", "v[1]"),
        ("d", "bb4[2]", "v[…]"),
    ] {
        check_receipt(receipt_at(&rows, dest, at), label, "immutable");
    }
}

#[test]
fn swapping_a_counter_and_a_literal_keeps_each_receipt_on_its_arm() {
    // The else arm uses a separate Ref before setting _4. Reversing
    // the arms moves the Copy to bb4[5] and _4 = &(*_8) to bb5[3].
    for (yes, no, first, second) in [
        (
            "i += 1; &v[i]",
            "&v[1]",
            ("bb3[2]", "v[…]"),
            ("bb5[2]", "v[1]"),
        ),
        (
            "&v[1]",
            "i += 1; &v[i]",
            ("bb2[1]", "v[1]"),
            ("bb5[3]", "v[…]"),
        ),
    ] {
        let rows = timeline(&format!(
            "pub fn lanes(v: &Vec<i32>, mut i: usize, yes: bool) {{
            let item = if yes {{ {yes} }} else {{ {no} }};
            let _ = item;
        }}"
        ));
        for ((at, label), prefix) in [
            (first, "When yes is true, "),
            (second, "In the else branch, "),
        ] {
            let r = receipt_at(&rows, "item", at);
            check_receipt(r, label, "immutable");
            for style in ["explain", "brief"] {
                assert!(r[style].as_str().unwrap().starts_with(prefix));
            }
        }
    }
}

#[test]
fn mutable_receipt_omits_a_counter_and_rejects_computed_or_nested_keys() {
    // _8 takes the updated counter, _6 receives IndexMut's result
    // and _5 borrows *_6 mutably. A computed or nested subscript
    // does not establish this single counter copy and named base.
    let rows = timeline(
        "pub fn write(v: &mut Vec<i32>, mut i: usize) {
        i = i + 1;
        let r = &mut v[i];
        *r = 0;
    }",
    );
    check_receipt(receipt_at(&rows, "r", "bb2[2]"), "v[…]", "mutable");
    for src in [
        "pub fn computed(v: &Vec<i32>, i: usize, next: fn() -> usize) {
            let a = &v[i + 1]; let b = &v[next()];
            let _ = (a,b);
        }",
        "pub fn nested(rows: &Vec<Vec<i32>>, mut i: usize) {
            i += 1;
            let a = &rows[i][0]; let b = &rows[1][i];
            let _ = (a,b);
        }",
    ] {
        let receipts: Vec<_> = timeline(src)
            .into_iter()
            .filter(|r| {
                r["fact"]["kind"] == "Store"
                    && matches!(r["fact"]["dest"]["name"].as_str(), Some("a" | "b"))
            })
            .collect();
        assert_eq!(receipts.len(), 2);
        for r in receipts {
            assert!(!r["operator_place"].is_string(), "{r}");
            for style in ["explain", "brief"] {
                assert!(!r[style].as_str().unwrap().contains("reborrow"));
            }
        }
    }
}

fn indexed_call_end<'a>(
    rows: &'a [Value],
    index: u32,
    issue: &str,
    (place, holder): (&str, Option<&str>),
    edge: &str,
    callee: &str,
) -> &'a Value {
    let mut ends = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "End" && r["fact"]["loan"]["index"] == index);
    let r = ends
        .next()
        .unwrap_or_else(|| panic!("missing end for {place} at {edge}"));
    assert!(ends.next().is_none(), "extra end for {place}");
    assert_eq!(r["role"], "dot");
    assert_eq!(r["witness"], edge);
    assert_eq!(r["fact"]["loan"]["issue"], issue);
    assert_eq!(r["fact"]["loan"]["kind"], "Mutable");
    assert_eq!(r["fact"]["loan"]["source"]["name"], place);
    assert_eq!(r["fact"]["loan"]["receiver"]["name"].as_str(), holder);
    let recipient = holder.map_or_else(String::new, |name| format!(" created for {name}"));
    for (mode, when) in [
        ("explain", format!("when {callee} returns.")),
        ("brief", format!("on return from {callee}.")),
    ] {
        let words = r[mode].as_str().unwrap();
        assert!(
            words.ends_with(&format!("mutable borrow of {place}{recipient} ends {when}")),
            "{words}"
        );
    }
    r
}

#[test]
fn the_borrow_of_each_field_ends_at_its_own_call_on_the_row() {
    // bw1 and bw4 are the field loans. bw0 and bw3 supply
    // IndexMut. bw2 and bw5 reborrow the argument temporaries.
    let rows = timeline(
        "pub struct Row { pub left: String, pub right: String }
        fn edit(s: &mut String) { s.push('!'); }
        pub fn fields(mut rows: Vec<Row>) {
            edit(&mut rows[0].right); edit(&mut rows[1].left);
        }",
    );
    // Keep the two starts and the two ends in MIR visit order
    // on the call glyph and the release dot, respectively.
    for style in ["explain", "brief"] {
        for role in ["call", "dot"] {
            let items: Vec<_> = rows
                .iter()
                .filter(|r| r["role"] == role && r["mark"].as_str().unwrap().starts_with("rows@"))
                .map(|r| r[style].as_str().unwrap())
                .filter(|text| text.contains("rows["))
                .collect();
            let [first, second] = &items[..] else {
                panic!("{items:?}")
            };
            assert!(first.contains("rows[0].right") && second.contains("rows[1].left"));
        }
    }
    for (k, issue, place, edge) in [
        (1, "bb1[1]", "rows[0].right", "Edge(bb1[3], bb2[0])"),
        (4, "bb3[1]", "rows[1].left", "Edge(bb3[3], bb4[0])"),
    ] {
        let member = indexed_call_end(&rows, k, issue, (place, None), edge, "edit");
        assert!(rows.iter().any(|r| r["mark"] == member["mark"]
            && r["witness"] == edge
            && r["fact"]["kind"] == "End"
            && r["fact"]["loan"]["index"] == k - 1
            && r["fact"]["loan"]["source"]["name"] == "rows"));
    }
}

#[test]
fn field_releases_follow_the_arm_even_when_the_call_name_and_line_agree() {
    // The IndexMut calls are in bb1 and bb4. Each branch makes
    // its own temporary for edit before reaching the join.
    for (yes, no) in [
        ("rows[1].left", "rows[0].right"),
        ("rows[0].right", "rows[1].left"),
    ] {
        let rows = timeline(&format!(
            "pub struct Row {{ pub left: String, pub right: String }}
            fn edit(s: &mut String) {{ s.push('!'); }}
            pub fn arms(mut rows: Vec<Row>, f: bool) {{
                if f {{ edit(&mut {yes}); }} else {{ edit(&mut {no}); }}
            }}"
        ));
        for (k, issue, place, edge, prefix) in [
            (1, "bb2[1]", yes, "Edge(bb2[3], bb3[0])", "When f is true, "),
            (
                4,
                "bb5[1]",
                no,
                "Edge(bb5[3], bb6[0])",
                "In the else branch, ",
            ),
        ] {
            let r = indexed_call_end(&rows, k, issue, (place, None), edge, "edit");
            for style in ["explain", "brief"] {
                assert!(r[style].as_str().unwrap().starts_with(prefix));
            }
        }
    }
}

#[test]
fn method_return_releases_the_indexed_reference_and_the_receiver_separately() {
    // The first receipt is through *v, the second from owned w.
    // All three regions in each group end on the same normal edge.
    let rows = timeline(
        "pub fn through(v: &mut Vec<String>, mut w: Vec<String>) {
        let r = &mut v[0];
        r.push('a');
        let s = &mut w[1];
        s.push('b');
    }",
    );
    for (k, issue, place, holder, edge) in [
        (1, "bb1[1]", "v[0]", "r", "Edge(bb1[6], bb2[0])"),
        (4, "bb3[1]", "w[1]", "s", "Edge(bb3[6], bb4[0])"),
    ] {
        let elem = indexed_call_end(&rows, k, issue, (place, Some(holder)), edge, "push");
        for (other, same_mark) in [(k - 1, true), (k + 1, false)] {
            assert!(rows.iter().any(|r| r["fact"]["kind"] == "End"
                && r["fact"]["loan"]["index"] == other
                && r["witness"] == edge
                && (r["mark"] == elem["mark"]) == same_mark));
        }
    }
}

#[test]
fn an_earlier_method_return_does_not_release_the_still_used_element() {
    // '?4 of bw1 includes bb2[0..=5]. Only the first method's
    // reservation bw2 stops at bb1[6] -> bb2[0].
    let rows = timeline(
        "pub fn longer(v: &mut Vec<String>) {
        let r = &mut v[1];
        r.push('a');
        r.push('b');
    }",
    );
    let end = indexed_call_end(
        &rows,
        1,
        "bb1[1]",
        ("v[1]", Some("r")),
        "Edge(bb2[5], bb3[0])",
        "push",
    );
    assert_eq!(end["fact"]["loan"]["region"], 4);
    assert!(rows.iter().any(|r| r["fact"]["kind"] == "End"
        && r["fact"]["loan"]["index"] == 2
        && r["witness"] == "Edge(bb1[6], bb2[0])"));

    // After v = w the name v[0] would denote a different element.
    let changed = timeline(
        "pub fn switched<'a>(mut v: &'a mut Vec<String>, w: &'a mut Vec<String>) {
        let r = &mut v[0];
        v = w;
        r.push('x');
        v.push(String::new());
    }",
    );
    assert!(element_ends(&changed).is_empty());
}

#[test]
fn a_field_borrow_passed_on_to_the_caller_is_not_over_at_the_first_return() {
    // For retained, the field region includes bb2[0..=7], past
    // pass_mut. The two literal subscripts in fields have stable
    // spellings. The changing key in computed does not.
    let rows = timeline(
        "pub struct Row { pub left: String, pub right: String }
        fn edit(s: &mut String) { s.push('!'); }
        pub fn fields(mut rows: Vec<Row>) {
            edit(&mut rows[0].right); edit(&mut rows[1].left);
        }
        pub fn computed(mut rows: Vec<Row>, mut i: usize) {
            i += 1;
            edit(&mut rows[i].right);
        }
        pub fn pass_mut<'a>(p: &'a mut String) -> &'a mut String { p }
        pub fn retained(mut rows: Vec<Row>) {
            let r = pass_mut(&mut rows[0].right);
            r.push('p');
        }",
    );
    let ends: Vec<_> = rows
        .iter()
        .filter(|r| {
            r["fact"]["kind"] == "End"
                && r["fact"]["loan"]["source"]["name"]
                    .as_str()
                    .is_some_and(|p| p.starts_with("rows["))
        })
        .collect();
    assert_eq!(ends.len(), 2);
    for r in ends {
        assert!(r["explain"]
            .as_str()
            .unwrap()
            .ends_with("when edit returns."));
        assert!(r["mark"].as_str().unwrap().contains("@L4:"));
    }
}

fn output_reborrow<'a>(
    rows: &'a [Value],
    issue: &str,
    place: &str,
    mutable: bool,
    cue: &str,
    indexed_field: bool,
) -> &'a Value {
    let [r] = &rows
        .iter()
        .filter(|r| {
            let d = &r["fact"]["delivery"];
            d["origin"]["Borrow"]["issue"] == issue
                && d["destination"]["Binding"]["root"]["local"] == 0
                && r["explain"].as_str().is_some_and(|s| s.contains(place))
        })
        .collect::<Vec<_>>()[..]
    else {
        panic!("{rows:?}")
    };
    let d = &r["fact"]["delivery"];
    assert_eq!(r["witness"], format!("Point(At({issue}))"));
    assert_eq!(
        d["origin"]["Borrow"]["kind"],
        if mutable { "Mutable" } else { "Shared" }
    );
    assert_eq!(d["read"], issue);
    assert_ne!(d["input"], d["origin"]["Borrow"]["source"]["id"]);
    let how = if mutable { "a mutable" } else { "an immutable" };
    for style in ["explain", "brief"] {
        let line = r[style].as_str().unwrap();
        assert!(line.starts_with(cue), "{line}");
        if indexed_field {
            assert!(mutable);
            let end = "Tracking through the indexing result and the final temporary ends before return.";
            let expected = if style == "explain" {
                format!("{cue}Rust borrows {place} mutably through the indexing result and returns a reborrow. {end}")
            } else {
                format!("{cue}Mutable reference to {place} through the indexing result, then a returned reborrow. {end}")
            };
            assert_eq!(line, expected);
            assert!(r["evidence"].as_str().unwrap().contains("region continues"));
            continue;
        }
        assert!(
            line.contains(&format!("{how} reference to {place}")),
            "{line}"
        );
        assert_eq!(line.matches(place).count(), 1);
        assert!(line.contains("a reborrow"), "{line}");
        assert!(line.find(place) < line.find("a reborrow"));
        assert!(line.contains("return"), "{line}");
    }
    r
}

#[test]
fn returned_field_is_borrowed_from_the_exact_index_mut_result() {
    // _4 = IndexMut::index_mut(move _5, const 1_usize). The field
    // loan is _3 = &mut ((*_4).1). The return borrows through _2.
    let rows = timeline(
        "pub struct Pair { pub a: i32, pub b: i32 }
        pub fn member(v: &mut Vec<Pair>) -> &mut i32 {
            &mut v[1].b
        }",
    );
    let r = output_reborrow(&rows, "bb1[5]", "v[1].b", true, "", true);
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("through the indexing result"));
    assert!(r["brief"]
        .as_str()
        .unwrap()
        .contains("through the indexing result"));
    assert_eq!(r["route"], json!(["bb0[5]", "bb1[1]", "bb1[2]", "bb1[5]"]));
    let d = &r["fact"]["delivery"];
    assert_eq!(d["input"], json!({"local":2,"projection":["deref"]}));
    assert_eq!(
        d["origin"]["Borrow"]["source"]["id"],
        json!({"local":4,"projection":["deref",{"field":1}]})
    );
    assert_eq!(d["parcel"]["ReturnBorrow"]["producer"], "bb0[5]");
}

#[test]
fn only_the_immutable_parameter_names_the_returned_field() {
    // Both pass move _7 or _8 after a copy of _2. The second function
    // rewrites _2 from AddWithOverflow before the copy.
    let rows = timeline(
        "pub struct Pair { pub a: i32, pub b: i32 }
        pub fn stable(v: &mut Vec<Pair>, i: usize) -> &mut i32 { &mut v[i].a }
        pub fn dynamic(v: &mut Vec<Pair>, mut i: usize) -> &mut i32 {
            i += 1;
            &mut v[i].a
        }",
    );
    let stable = output_reborrow(&rows, "bb1[6]", "v[i].a", true, "", true);
    assert_eq!(
        stable["route"],
        json!(["bb0[7]", "bb1[2]", "bb1[3]", "bb1[6]"])
    );
    let dynamic = rows
        .iter()
        .find(|r| r["fact"]["delivery"]["origin"]["Borrow"]["issue"] == "bb2[6]")
        .unwrap();
    for style in ["explain", "brief"] {
        assert!(!dynamic[style].as_str().unwrap().contains("v["));
    }
}

#[test]
fn a_lookalike_index_mut_call_cannot_name_the_returned_field() {
    // Other selects element zero even for a call with argument one.
    let rows = timeline(
        "pub struct Pair { pub a: i32, pub b: i32 }
        pub fn member(v: &mut Vec<Pair>) -> &mut i32 { &mut v[1].b }
        pub struct Other(Vec<Pair>);
        impl std::ops::Index<usize> for Other {
            type Output = Pair;
            fn index(&self, _: usize) -> &Pair { &self.0[0] }
        }
        impl std::ops::IndexMut<usize> for Other {
            fn index_mut(&mut self, _: usize) -> &mut Pair { &mut self.0[0] }
        }
        pub fn unrelated(q: &mut Other) -> &mut i32 { &mut q[1].b }",
    );
    output_reborrow(&rows, "bb1[5]", "v[1].b", true, "", true);
    for r in &rows {
        for style in ["explain", "brief"] {
            assert!(!r[style].as_str().unwrap().contains("q[1].b"), "{r}");
        }
    }
}

#[test]
fn static_array_projection_keeps_each_checked_dimension_and_the_return_ref() {
    // The constants are 0,1 in element and 1,2 in distinct. In the
    // latter the raw static pointer is _4. Only the first Ref reads
    // through it. The return itself reborrows through _1.
    let rows = timeline(
        "#![allow(static_mut_refs)]
        static TABLE: [[i32; 3]; 2] = [[1,2,3],[4,5,6]];
        static mut GRID: [[i32; 3]; 2] = [[1,2,3],[4,5,6]];
        pub fn element() -> &'static i32 { &TABLE[0][1] }
        pub unsafe fn distinct() -> &'static mut i32 { unsafe { &mut GRID[1][2] } }",
    );
    for (at, label, mutable, local, one, two) in [
        ("bb2[1]", "TABLE[0][1]", false, 2, 3, 5),
        ("bb2[8]", "GRID[1][2]", true, 4, 5, 7),
    ] {
        let r = output_reborrow(&rows, at, label, mutable, "", false);
        let d = &r["fact"]["delivery"];
        assert_eq!(
            d["origin"]["Borrow"]["source"]["id"],
            json!({"local":local,"projection":["deref",{"index":one},{"index":two}]})
        );
        assert_eq!(d["parcel"]["Static"]["address"]["local"], local);
        assert_eq!(d["input"], json!({"local":1,"projection":["deref"]}));
        for style in ["explain", "brief"] {
            assert!(!r[style].as_str().unwrap().contains("indexing"));
        }
    }
}

#[test]
fn the_two_static_returns_on_one_line_keep_their_paths() {
    // switchInt(_2) selects bb4 for false and bb1 for true. The
    // final two Refs are in bb6 and bb3 respectively on this row.
    for (yes, no) in [
        ("TABLE[0][1]", "TABLE[1][0]"),
        ("TABLE[1][0]", "TABLE[0][1]"),
    ] {
        let rows = timeline(&format!(
            "static TABLE: [[i32; 3]; 2] = [[1,2,3],[4,5,6]];
            pub fn choose(right: bool) -> &'static i32 {{
                if right {{ &{yes} }} else {{ &{no} }}
            }}",
        ));
        let left = output_reborrow(&rows, "bb3[1]", yes, false, "When right is true, ", false);
        let right = output_reborrow(&rows, "bb6[1]", no, false, "In the else branch, ", false);
        assert_eq!(left["mark"], right["mark"]);
        for style in ["explain", "brief"] {
            assert!(!left[style].as_str().unwrap().contains(no));
            assert!(!right[style].as_str().unwrap().contains(yes));
        }
    }
}

#[test]
fn a_copy_a_changing_subscript_and_a_whole_static_are_not_element_reborrows() {
    let rows = timeline(
        "static TABLE: [[i32; 3]; 2] = [[1,2,3],[4,5,6]];
        pub fn element() -> &'static i32 { &TABLE[0][1] }
        pub fn changing(mut i: usize) -> &'static i32 { i += 1; &TABLE[i][1] }
        pub fn static_value() -> i32 { TABLE[1][0] }
        pub fn whole() -> &'static [[i32; 3]; 2] { &TABLE }",
    );
    let element = output_reborrow(&rows, "bb2[1]", "TABLE[0][1]", false, "", false);
    assert!(rows.iter().any(|r| r["explain"]
        .as_str()
        .unwrap()
        .contains("copy of TABLE[1][0]")));
    for r in &rows {
        if r["body"] != element["body"] && r["fact"]["kind"] == "Handoff" {
            for style in ["explain", "brief"] {
                let words = r[style].as_str().unwrap();
                assert!(
                    !words.contains("a reborrow") && !words.contains("TABLE[i]"),
                    "{words}"
                );
            }
        }
    }
}

// Match each function target by the MIR read on its own arrow. A
// shared source column or a repeated bracket on the row isn't enough.
fn index_glyphs(src: &str, inputs: [(&str, &str, &str); 2]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, log) = render_source(dir.path(), "glyph", src, false);
    let rows = log["records"].as_array().unwrap();
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, rows, rows), Ok(()));
    let targets: Vec<_> = doc
        .descendants()
        .filter(|n| {
            n.attribute("data-rv-kind") == Some("fn")
                && matches!(n.attribute("data-rv-to"), Some("index" | "index_mut"))
                && n.attribute("data-rv-event") == Some("copy")
        })
        .collect();
    assert_eq!(targets.len(), inputs.len());
    for (read, at, label) in inputs {
        let token = format!("Copy@{read}");
        let [n] = &targets
            .iter()
            .filter(|n| {
                n.attribute("data-rv-effect")
                    .is_some_and(|s| s.split_whitespace().any(|t| t == token))
            })
            .collect::<Vec<_>>()[..]
        else {
            panic!("Expected exactly one function glyph for {token}");
        };
        let id = n.attribute("data-rv-id").unwrap();
        let [r] = &rows
            .iter()
            .filter(|r| r["panel"] == "timeline" && r["mark"] == id)
            .collect::<Vec<_>>()[..]
        else {
            panic!("Expected one caption for {id}");
        };
        assert_eq!(r["witness"], format!("Point(Before({at}))"), "{id}");
        assert_eq!(r["fact"]["label"]["Function"]["name"], label, "{id}");
        for style in ["explain", "brief"] {
            assert_eq!(r[style], label, "{id}");
        }
    }
}

#[test]
fn glyph_of_the_second_index_mut_uses_its_own_call() {
    // _10 carries i into _8, then _11 carries j into _6.
    index_glyphs(
        "fn grid(g: &mut Vec<Vec<i32>>, i: usize, j: usize) -> &mut i32 { &mut g[i][j] }",
        [
            ("bb0[8]/_2", "bb0[9]", "g[i]"),
            ("bb1[4]/_3", "bb1[5]", "g[i][j]"),
        ],
    );
}
#[test]
fn glyphs_follow_the_indices_after_their_order_is_reversed() {
    index_glyphs(
        "fn flipped(g: &Vec<Vec<i32>>, i: usize, j: usize) -> &i32 { &g[j][i] }",
        [
            ("bb0[7]/_3", "bb0[8]", "g[j]"),
            ("bb1[4]/_2", "bb1[5]", "g[j][i]"),
        ],
    );
}
#[test]
fn glyphs_of_two_vectors_keep_their_own_lane() {
    index_glyphs(
        "fn lanes(a: &Vec<i32>, b: &Vec<i32>, i: usize, j: usize) -> i32 { b[j] + a[i] }",
        [
            ("bb0[5]/_4", "bb0[6]", "b[j]"),
            ("bb1[8]/_3", "bb1[9]", "a[i]"),
        ],
    );
}
#[test]
fn glyphs_can_have_two_copies_of_the_same_local() {
    index_glyphs(
        "fn twice(g: &Vec<Vec<i32>>, k: usize) -> &i32 { &g[k][k] }",
        [
            ("bb0[7]/_2", "bb0[8]", "g[k]"),
            ("bb1[4]/_2", "bb1[5]", "g[k][k]"),
        ],
    );
    index_glyphs(
        "fn repeated(a: &Vec<i32>, b: &Vec<i32>, i: usize) -> i32 { a[i] + b[i] }",
        [
            ("bb0[5]/_3", "bb0[6]", "a[i]"),
            ("bb1[8]/_3", "bb1[9]", "b[i]"),
        ],
    );
}
#[test]
fn glyph_does_not_name_a_changed_inner_index() {
    index_glyphs(
        "fn changed(g: &Vec<Vec<i32>>, mut i: usize, j: usize) -> &i32 {
        i += 1;
        &g[j][i]
    }",
        [
            ("bb1[8]/_3", "bb1[9]", "g[j]"),
            ("bb2[4]/_2", "bb2[5]", "g[j][…]"),
        ],
    );
}
#[test]
fn glyph_does_not_restore_a_mutable_key_inside_the_base() {
    index_glyphs(
        "fn later(g: &Vec<Vec<i32>>, i: usize, mut j: usize) -> &i32 {
        j += 1;
        &g[j][i]
    }",
        [
            ("bb1[8]/_3", "bb1[9]", "g[…]"),
            ("bb2[4]/_2", "bb2[5]", "g[…][i]"),
        ],
    );
}
#[test]
fn glyphs_of_ranges_follow_the_bound_into_its_own_aggregate() {
    // The two copies feed different bounds. Neither is an
    // operand of Index until rustc has built its range.
    index_glyphs(
        "fn cuts<'a>(s: &'a String, t: &'a String, n: usize, m: usize) -> (&'a str, &'a str) {
         (&s[..n], &t[m..])
    }",
        [
            ("bb0[7]/_3", "bb0[10]", "s[..n]"),
            ("bb1[11]/_4", "bb1[14]", "t[m..]"),
        ],
    );
    index_glyphs(
        "fn mixed(s: &String, i: usize, j: usize) -> &str { &s[i..][..j] }",
        [
            ("bb0[8]/_2", "bb0[11]", "s[i..]"),
            ("bb1[5]/_3", "bb1[8]", "s[i..][..j]"),
        ],
    );
}
#[test]
fn glyph_of_an_explicit_method_is_not_a_neighboring_subscript() {
    index_glyphs(
        "use std::ops::Index;
    fn explicit(a: &Vec<i32>, b: &Vec<i32>, i: usize, j: usize) -> i32 {
        a[i] + *b.index(j)
    }",
        [
            ("bb0[5]/_3", "bb0[6]", "a[i]"),
            ("bb1[8]/_4", "bb1[9]", "index"),
        ],
    );
    index_glyphs(
        "use std::ops::Index;
    fn reverse(a: &Vec<i32>, b: &Vec<i32>, i: usize, j: usize) -> i32 {
        *b.index(j) + a[i]
    }",
        [
            ("bb0[5]/_4", "bb0[6]", "index"),
            ("bb1[8]/_3", "bb1[9]", "a[i]"),
        ],
    );
}
#[test]
fn glyph_of_an_unrelated_index_method_is_not_a_subscript() {
    index_glyphs(
        "struct Other;
    impl Other {fn index(&self, i: usize) -> i32 { i as i32 }}
    fn plain(a: &Vec<i32>, b: &Other, i: usize, j: usize) -> i32 {
        a[i] + b.index(j)
    }",
        [
            ("bb0[5]/_3", "bb0[6]", "a[i]"),
            ("bb1[7]/_4", "bb1[8]", "index"),
        ],
    );
}

#[test]
fn glyph_keeps_both_halves_when_the_key_is_copied_from_a_field() {
    // For each projection rustc copies the field into a scratch,
    // then passes that scratch to the corresponding Index. The
    // renderer can put these two effects on separate glyphs.
    let dir = tempfile::tempdir().unwrap();
    let (svg, log) = render_source(
        dir.path(),
        "tuple_keys",
        "fn tuple(a: &Vec<i32>, p: (usize,usize)) -> i32 { a[p.0] + a[p.1] }",
        false,
    );
    let rows = log["records"].as_array().unwrap();
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, rows, rows), Ok(()));
    for (site, read, edge) in [
        ("bb1[9]", "Copy@bb1[8]/_2.1", "Copy@bb1[9]~bb2[0]/op1"),
        ("bb0[6]", "Copy@bb0[5]/_2.0", "Copy@bb0[6]~bb1[0]/op1"),
    ] {
        for effect in [read, edge] {
            let glyph = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("fn")
                        && n.attribute("data-rv-to") == Some("index")
                        && n.attribute("data-rv-effect")
                            .is_some_and(|s| s.split_whitespace().any(|t| t == effect))
                })
                .unwrap_or_else(|| panic!("Lost the function glyph for {effect}"));
            let id = glyph.attribute("data-rv-id").unwrap();
            let row = rows
                .iter()
                .find(|r| r["panel"] == "timeline" && r["mark"] == id)
                .unwrap();
            assert_eq!(row["witness"], format!("Point(Before({site}))"), "{id}");
            assert_eq!(row["explain"], "a[…]");
            assert_eq!(row["brief"], "a[…]");
        }
    }
}
