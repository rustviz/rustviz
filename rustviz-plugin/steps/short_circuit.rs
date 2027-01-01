//! Read the words and answers before looking at a single mark.
use super::*;

fn paths(r: &Value) -> &[Value] {
    r["values"]["Ok"].as_array().unwrap()
}

#[test]
fn a_bypass_can_decide_the_next_test_but_a_saved_value_is_tested_afresh() {
    let rows = checked("80/ways");
    let letters = |path: &Value| {
        let mut word = String::new();
        for edge in path["via"].as_array().unwrap() {
            word.push_str(&edge["arm"].to_string());
            if edge["determined"] == true {
                word.push('*');
            }
        }
        word
    };
    let words = |i: usize| paths(&rows[i]).iter().map(letters).collect::<Vec<_>>();
    assert_eq!(words(0), ["00", "01", "11*"]);
    assert_eq!(words(1), ["00", "01", "10*"]);
    assert_eq!(words(2), words(0));
    assert_eq!(words(3), ["00", "01", "1"]);
    assert_eq!(words(4), ["000", "001", "011*", "10*"]);
    assert_eq!(words(5), ["00", "01", "10", "11"]);
    assert_eq!(words(6), words(5));
    assert_eq!(
        words(7),
        ["00", "0100", "01010", "01011", "0110*", "11*00", "11*010", "11*011", "11*10*",]
    );
    for path in paths(&rows[0]) {
        let h = &path["value"];
        let read = h["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["op"] == "Read")
            .count();
        assert_eq!(read, if h["turns"][0]["arm"] == 0 { 2 } else { 1 });
    }
}

#[test]
fn each_boolean_has_one_receipt_in_its_surrounding_expression() {
    let rows = checked("80/positions");
    assert!(rows.iter().all(|r| r["decision"] == "Inside"));
    let positions = &rows[2..];
    assert_eq!(
        positions.iter().map(|r| paths(r).len()).collect::<Vec<_>>(),
        [2, 2, 2, 4, 4, 8, 4, 4, 2, 2]
    );
    for r in positions {
        for path in paths(r) {
            let h = &path["value"];
            let events = h["events"].as_array().unwrap();
            for turn in h["turns"].as_array().unwrap() {
                let symbol = &turn["fork"]["arms"][0]["label"]["Right"];
                if !symbol.is_null() {
                    let result = &events[turn["end"].as_u64().unwrap() as usize];
                    assert_eq!(result["operator"]["Logical"], *symbol);
                    assert_eq!(result["site"], turn["fork"]["extent"]);
                    assert_eq!(
                        result["args"].as_array().unwrap().len(),
                        usize::from(turn["arm"] == 0)
                    );
                    assert_eq!(result["result"], "Bool");
                }
            }
        }
    }
}

#[test]
fn the_loan_ends_at_its_last_call_or_at_the_edge_missing_that_call() {
    let rows = checked("80/borrow_ends");
    let end = |r: usize, way: usize| {
        let h = &paths(&rows[r])[way]["value"];
        h["shared"]["ends"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["issue"] == 2)
            .unwrap()
    };
    assert_eq!(end(2, 0)["after"], 7);
    assert_eq!(end(2, 1)["turn"], 0);
    assert_eq!(end(2, 1)["departed"][0]["uses"][0]["first"], 11);
    for (way, after) in [(0, 10), (1, 5)] {
        assert_eq!(end(3, way)["after"], after);
        assert_eq!(end(3, way)["by"]["Argument"]["call"], after + 1);
    }
    for (r, entered) in [(4, 0), (5, 1)] {
        assert_eq!(end(r, entered)["after"], 12);
        assert_eq!(end(r, 1 - entered)["turn"], 1);
        assert_eq!(end(r, 2)["turn"], 0);
    }
}

#[test]
fn there_is_no_place_for_a_statement_in_the_punctuation() {
    for r in checked("80/lines") {
        let forbidden: &[u64] = match r["name"].as_str().unwrap() {
            "optional" => &[11, 12],
            "after_test" => &[20, 21],
            "given_on_the_right" => &[34],
            "quiet" => &[47, 48],
            _ => continue,
        };
        for path in paths(&r) {
            for gap in path["value"]["gaps"].as_array().unwrap() {
                let range = gap["first"].as_u64().unwrap()..=gap["last"].as_u64().unwrap();
                assert!(forbidden.iter().all(|i| !range.contains(i)));
            }
        }
    }
}

// Test an edit in the original program with all of its continuations.
// The expected diagnostic is written independently of the shown answer.
fn probe(
    source: &str,
    r: &Value,
    line: u64,
    slot: usize,
    field: &str,
    statement: &str,
    refusal: Option<&str>,
) {
    let mut visits = 0;
    for path in paths(r) {
        let h = &path["value"];
        for g in h["gaps"].as_array().unwrap() {
            if g["first"].as_u64().unwrap() <= line && line <= g["last"].as_u64().unwrap() {
                let i = if let Some(active) = g["active"].as_array() {
                    active.iter().position(|s| *s == slot).unwrap()
                } else {
                    slot
                };
                assert_eq!(
                    g["slots"][i][field],
                    refusal.is_none(),
                    "L{line} {statement}"
                );
                visits += 1;
            }
        }
    }
    assert!(visits > 0, "missing question on L{line}");
    let mut lines: Vec<_> = source.lines().collect();
    lines.insert(line as usize - 1, statement);
    let errors = compiler_errors(&lines.join("\n"));
    let codes: Vec<_> = errors
        .iter()
        .map(|e| e["code"]["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes.as_slice(),
        refusal.as_slice(),
        "L{line} {statement} {errors:?}"
    );
}

#[test]
fn the_compiler_checks_every_inserted_statement_on_all_arrivals() {
    let rows = checked("80/lines");
    let source = include_str!("80/lines.rs");
    for (index, row, expected) in [
        (2, 13, Some("E0382")),
        (2, 15, None),
        (3, 22, Some("E0382")),
        (3, 24, Some("E0382")),
        (3, 26, None),
    ] {
        probe(source, &rows[index], row, 1, "read", "read(&s);", expected);
    }
    probe(
        source,
        &rows[2],
        13,
        1,
        "assign",
        "s = String::new();",
        None,
    );
    for (row, expected) in [
        (32, Some("E0381")),
        (33, None),
        (35, None),
        (37, Some("E0381")),
    ] {
        probe(source, &rows[4], row, 1, "read", "read(&name);", expected);
    }
    let rows = checked("80/borrow_ends");
    let source = include_str!("80/borrow_ends.rs");
    for (index, row, denied) in [
        (2, 11, true),
        (2, 12, false),
        (3, 17, true),
        (3, 18, true),
        (3, 20, false),
        (4, 26, true),
        (4, 28, false),
        (5, 35, false),
        (5, 37, true),
    ] {
        probe(
            source,
            &rows[index],
            row,
            1,
            "assign",
            "s = String::new();",
            denied.then_some("E0506"),
        );
        probe(
            source,
            &rows[index],
            row,
            1,
            "exclusive",
            "let changed = &mut s;",
            denied.then_some("E0502"),
        );
    }
    let rows = checked("80/no_use");
    let source = include_str!("80/no_use.rs");
    probe(source, &rows[0], 9, 1, "read", "let n = page;", None);
    probe(
        source,
        &rows[0],
        11,
        1,
        "read",
        "let n = page;",
        Some("E0381"),
    );
    probe(
        source,
        &rows[1],
        19,
        2,
        "read",
        "let n = borrowed.len();",
        Some("E0506"),
    );
    probe(
        source,
        &rows[2],
        26,
        1,
        "exclusive",
        "let text = &mut title;",
        None,
    );
}
