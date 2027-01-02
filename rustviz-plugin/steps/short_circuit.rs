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
    let checked = &r["values"]["Ok"];
    let histories = match checked.as_array() {
        Some(paths) => paths.iter().map(|path| &path["value"]).collect(),
        None => vec![checked],
    };
    for h in histories {
        for g in h["gaps"].as_array().unwrap() {
            if g["first"].as_u64().unwrap() <= line && line <= g["last"].as_u64().unwrap() {
                let i = if let Some(active) = g["active"].as_array() {
                    active.iter().position(|s| *s == slot).unwrap()
                } else {
                    slot
                };
                assert_eq!(
                    *field.split('.').fold(&g["slots"][i], |v, k| &v[k]),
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

#[test]
fn a_new_receipt_on_the_right_and_an_older_address_in_an_argument() {
    let rows = checked("82/page_numbers");
    let source = include_str!("82/page_numbers.rs");
    for (program, line, slot, denied) in [
        (3, 15, 1, true),
        (3, 16, 1, false),
        (3, 17, 1, false),
        (3, 19, 1, true),
        (3, 19, 2, true),
        (3, 20, 2, false),
        (4, 25, 1, true),
        (4, 26, 1, true),
        (4, 26, 2, false),
        (4, 27, 1, true),
        (4, 27, 2, true),
        (4, 29, 1, false),
        (4, 29, 2, false),
    ] {
        let update = ["", "first += 1;", "second += 1;"][slot];
        probe(
            source,
            &rows[program],
            line,
            slot,
            "assign",
            update,
            denied.then_some("E0506"),
        );
    }
    for (line, denied) in [(36, true), (37, false), (39, true), (40, false)] {
        probe(
            source,
            &rows[5],
            line,
            3,
            "through.write",
            "*score += 1;",
            denied.then_some("E0503"),
        );
    }
    probe(
        source,
        &rows[6],
        57,
        5,
        "read",
        "read(page);",
        Some("E0506"),
    );
    probe(source, &rows[6], 57, 5, "assign", "page = &b;", None);
    // Without this use the demand of the two receipts is no longer
    // continuous. See 68/two_intervals and 82-short-receipts.
    let unbridged = source
        .replace("read(saved);", "")
        .replace("// read(page);", "read(page);");
    assert!(compiler_errors(&unbridged).is_empty());

    let right = &paths(&rows[7])[0]["value"]["shared"]["ends"];
    let skip = &paths(&rows[7])[2]["value"]["shared"]["ends"];
    assert_eq!(right[0], skip[0]);
    assert_eq!(right[0]["after"], 8);
    assert_eq!(skip[1]["turn"], 0);
}

#[test]
fn simultaneous_restrictions_on_a_pointer_can_end_before_the_call() {
    let rows = checked("82/record_score");
    let source = include_str!("82/record_score.rs");
    let reads = &rows[2];
    let start = |v: usize| &paths(reads)[v]["value"]["shared"];
    assert_eq!(start(0)["at_reservation"], start(1)["at_reservation"]);
    assert_eq!(start(0)["at_reservation"]["5"][0]["issue"], 2);
    assert_eq!(start(0)["ends"][0]["after"], 8);
    assert_eq!(start(1)["ends"][0]["turn"], 0);
    let earlier = &rows[7];
    let changed = &paths(earlier)[0]["value"];
    let ends = &changed["shared"]["ends"];
    for (i, last) in [(0, 14), (1, 17)] {
        assert_eq!(ends[i]["after"], 12);
        assert_eq!(ends[i]["by"]["Replaced"]["last"], last);
    }
    assert_eq!(changed["events"][12]["row"], 45);
    probe(
        source,
        earlier,
        45,
        3,
        "through.write",
        "*page += 1;",
        Some("E0506"),
    );
    probe(source, earlier, 46, 3, "through.write", "*page += 1;", None);
    probe(
        source,
        earlier,
        48,
        4,
        "read",
        "good(score);",
        Some("E0502"),
    );
    let no_skip = source
        .replace("record(page, ready && {", "record(page, {")
        .replace("// good(score);", "good(score);");
    assert!(compiler_errors(&no_skip).is_empty());
}

#[test]
fn the_check_at_the_call_uses_the_place_after_the_change() {
    let rows = checked("82/later_reader");
    let source = include_str!("82/later_reader.rs");
    let both = &rows[3];
    let visits = paths(both);
    assert_eq!(visits.len(), 2);
    let right = &visits[0]["value"];
    let skip = &visits[1]["value"];
    assert_eq!(gap(right, 27)[5]["invalid"], json!({"Activation":21}));
    assert!(gap(skip, 27)[5]["invalid"].is_null());
    probe(source, both, 27, 5, "read", "read(saved);", Some("E0502"));
    probe(source, both, 27, 5, "assign", "saved = &other;", None);
    probe(source, both, 25, 5, "read", "read(saved);", None);

    // Remove the skip. The loan taken after replacement conflicts
    // with the call, the loan taken beforehand does not.
    let once = &rows[4]["values"]["Ok"];
    assert_eq!(gap(once, 38)[3]["invalid"], json!({"Activation":15}));
    probe(
        source,
        &rows[4],
        38,
        3,
        "read",
        "read(saved);",
        Some("E0502"),
    );
    probe(source, &rows[5], 49, 3, "read", "read(saved);", None);
    let previous = &rows[5]["values"]["Ok"];
    assert_eq!(gap(previous, 48)[3]["read"], true);
    assert_eq!(gap(previous, 49)[3]["read"], true);
}

#[test]
fn a_later_argument_can_change_the_name_but_not_the_saved_address() {
    // Six visits. The call can have several different event numbers
    // and still owes the two original addresses on every visit.
    let scores = checked("84/score_sheet");
    let books = checked("84/chosen_title");
    for row in [&scores[3], &books[2]] {
        assert_eq!(paths(row).len(), 6);
        let mut calls = std::collections::BTreeSet::new();
        for p in paths(row) {
            let h = &p["value"];
            let results = h["shared"]["results"].as_object().unwrap();
            assert_eq!(results.len(), 1);
            let (call, issues) = results.iter().next().unwrap();
            calls.insert(call);
            let lines = issues
                .as_array()
                .unwrap()
                .iter()
                .map(|i| {
                    h["events"][i.as_u64().unwrap() as usize]["source"]["token"]["first"]
                        .as_u64()
                        .unwrap()
                })
                .collect::<Vec<_>>();
            assert_eq!(lines, [12, 13]);
        }
        assert!(calls.len() > 1);
    }
    let score = include_str!("84/score_sheet.rs");
    for (line, slot, edit, code) in [
        (15, 2, "home += 1;", Some("E0506")),
        (15, 3, "away += 1;", Some("E0506")),
        (15, 4, "current = &home;", None),
        (17, 2, "home += 1;", Some("E0506")),
        (18, 2, "home += 1;", None),
        (18, 3, "away += 1;", None),
    ] {
        probe(score, &scores[3], line, slot, "assign", edit, code);
    }
    let title = include_str!("84/chosen_title.rs");
    probe(title, &books[2], 15, 4, "assign", "title = &a;", None);
    for (line, slot, edit, code) in [
        (15, 2, "a.push('!');", Some("E0502")),
        (15, 3, "b.push('?');", Some("E0502")),
        (20, 2, "a.push('!');", None),
    ] {
        probe(title, &books[2], line, slot, "exclusive", edit, code);
    }
    for (src, row, line, name, edit, denials) in [
        (
            score,
            &scores[3],
            20,
            "best",
            "above_zero(best);",
            [("E0506", 18, 13), ("E0506", 19, 12)],
        ),
        (
            score,
            &scores[4],
            33,
            "score",
            "above_zero(score);",
            [("E0506", 31, 24), ("E0506", 32, 24)],
        ),
        (
            score,
            &scores[5],
            46,
            "other",
            "above_zero(other);",
            [("E0506", 44, 37), ("E0506", 45, 39)],
        ),
        (
            title,
            &books[2],
            22,
            "name",
            "show(name);",
            [("E0502", 20, 12), ("E0502", 21, 13)],
        ),
        (
            title,
            &books[3],
            35,
            "title",
            "show(title);",
            [("E0502", 33, 26), ("E0502", 34, 26)],
        ),
    ] {
        let slot = row["written"]["Ok"]["bindings"]
            .as_array()
            .unwrap()
            .iter()
            .position(|b| b["name"] == name)
            .unwrap();
        for visit in paths(row) {
            assert_eq!(
                gap(&visit["value"], line)[slot]["read"],
                false,
                "{name} on L{line}"
            );
        }
        check_insertion(src, line, edit, false, &denials);
    }
}

#[test]
fn one_vector_can_close_at_two_edges_of_the_same_switch() {
    let rows = checked("84/decisions_on_lists");
    let find = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
    assert_eq!(paths(find("first_two")).len(), 4);
    assert_eq!(paths(find("repeat")).len(), 2);
    let visits = paths(find("try_both"));
    assert_eq!(visits.len(), 5);
    let mut edges = [false; 2];
    for path in visits {
        let entered = path["via"][0]["arm"] == 0;
        let events = path["value"]["events"].as_array().unwrap();
        let count = |op: &str| events.iter().filter(|e| e["op"] == op).count();
        for what in ["Build", "Lend", "EndTemporary"] {
            assert_eq!(count(what), usize::from(entered), "{what}");
        }
        if entered {
            edges[path["via"][1]["arm"].as_u64().unwrap() as usize] = true;
            let end = events.iter().find(|e| e["op"] == "EndTemporary").unwrap();
            assert_eq!(end["dropped"], true);
            assert_eq!(
                events[end["value"].as_u64().unwrap() as usize]["op"],
                "Build"
            );
        }
    }
    assert_eq!(edges, [true, true]);
}

#[test]
fn a_printed_test_has_one_address_after_either_definition() {
    let rows = checked("84/printing_a_test");
    let named = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
    for (name, ways) in [
        ("both", 2),
        ("either", 2),
        ("printed_move", 2),
        ("two_tests", 4),
        ("printed_score", 4),
    ] {
        let visits = paths(named(name));
        assert_eq!(visits.len(), ways, "{name}");
        for path in visits {
            let events = path["value"]["events"].as_array().unwrap();
            let print = events.iter().rev().find(|e| e["op"] == "Call").unwrap();
            assert!(print["format"].is_object());
            for arg in print["args"].as_array().unwrap() {
                let k = arg["Computed"].as_u64().unwrap() as usize;
                assert_eq!(events[k]["op"], "Compute");
            }
        }
    }
}

#[test]
fn the_borrow_covers_the_key_and_ends_before_the_next_operand() {
    let src = include_str!("84/choosing_a_seat.rs");
    let rows = checked("84/choosing_a_seat");
    let push = "points.push(5);";
    let book = "flags.push(false);";
    for (id, line, issued, after) in [(0, 5, 4, 8), (1, 14, 13, 17)] {
        let h = &rows[id]["values"]["Ok"];
        check_edit(
            src,
            h,
            line,
            0,
            "exclusive",
            push,
            &[("E0502", line, issued)],
        );
        check_edit(src, h, after, 0, "exclusive", push, &[]);
    }
    let ways = paths(&rows[2]);
    assert_eq!(ways.len(), 3);
    for visit in &ways[..2] {
        assert_eq!(gap(&visit["value"], 24)[0]["exclusive"], false);
    }
    check_insertion(src, 24, book, false, &[("E0502", 24, 23)]);
    check_edit(src, &ways[0]["value"], 27, 0, "exclusive", book, &[]);
    assert!(ways[2]["value"]["shared"]["loans"].is_null());
}

#[test]
fn three_reads_need_three_distinct_private_addresses() {
    let rows = checked("84/reading_a_score");
    let h = &rows[0]["values"]["Ok"];
    let e = h["events"].as_array().unwrap();
    let ends = h["shared"]["ends"].as_array().unwrap();
    assert_eq!(ends.len(), 3);
    for (pos, end) in ends.iter().enumerate() {
        let k = end["by"]["Element"]["call"].as_u64().unwrap() as usize;
        assert_eq!(e[k]["definition"], "std::ops::Index::index");
        assert_eq!(e[k + 1]["operator"], "CopyElement");
        assert_eq!(e[k + 1]["args"], json!([{"From": k}]));
        assert_eq!(end["after"], k + 1);
        if pos > 0 {
            assert!(ends[pos - 1]["after"].as_u64().unwrap() < end["issue"].as_u64().unwrap());
        }
    }
}

#[test]
fn an_early_skip_has_its_own_releases_before_the_next_split() {
    let rows = checked("84/two_checks");
    for row in &rows {
        let visits = paths(row);
        assert_eq!(visits.len(), 3);
        let ends = |i: usize| visits[i]["value"]["shared"]["ends"].as_array().unwrap();
        match row["name"].as_str().unwrap() {
            "reads" | "empty" => {
                assert!(ends(0).iter().all(|e| e["by"]["Argument"].is_object()));
                assert_eq!(ends(1)[1]["turn"], 1);
                assert_eq!(ends(2).len(), 2);
                assert!(ends(2).iter().all(|e| e["turn"] == 0));
                assert_eq!(ends(1)[1]["issue"], ends(2)[1]["issue"]);
            }
            "new_score" | "last_score" => assert_eq!(ends(2)[0]["turn"], 0),
            _ => {}
        }
    }
}

#[test]
fn clearing_the_list_and_changing_a_book_answer_different_questions() {
    let src = include_str!("84/copy_the_title.rs");
    let rows = checked("84/copy_the_title");
    let first = &rows[1]["values"]["Ok"];
    let h = &first["shared"];
    let end = &h["ends"][0];
    let key = end["after"].to_string();
    let call = &end["by"]["Element"]["call"];
    assert!(call.is_number());
    assert_eq!(h["references"][&key]["origin"]["Element"], *call);
    let owners = h["enclosed"][&key]["issues"].as_array().unwrap();
    assert_eq!(owners.len(), 2);
    assert!(!owners.contains(&end["issue"]));
    check_edit(src, first, 13, 2, "exclusive", "books.clear();", &[]);
    for (slot, edit) in [(0, "red.push('!');"), (1, "blue.push('!');")] {
        check_edit(
            src,
            first,
            15,
            slot,
            "exclusive",
            edit,
            &[("E0502", 15, 11)],
        );
        check_edit(src, first, 16, slot, "exclusive", edit, &[]);
    }
    check_edit(
        src,
        &rows[3]["values"]["Ok"],
        35,
        2,
        "read",
        "let list = books;",
        &[],
    );
}

#[test]
fn a_later_element_does_not_borrow_its_book_early() {
    let src = include_str!("84/books_in_use.rs");
    let rows = checked("84/books_in_use");
    for (i, line) in [(0, 6), (1, 15)] {
        let h = &rows[i]["values"]["Ok"];
        let change = "blue.push('!');";
        check_edit(src, h, line, 1, "exclusive", change, &[]);
        check_edit(
            src,
            h,
            line + 1,
            1,
            "exclusive",
            change,
            &[("E0502", line + 1, line)],
        );
        check_edit(src, h, line + 2, 1, "exclusive", change, &[]);
    }
}

#[test]
fn each_shelf_can_have_its_own_book_until_the_join() {
    let src = include_str!("84/two_shelves.rs");
    let rows = checked("84/two_shelves");
    for (i, title, left, right, join) in
        [(0, 7, 10, 13, 15), (1, 5, 23, 26, 28), (2, 4, 35, 38, 40)]
    {
        for p in paths(&rows[i]) {
            let holders = p["value"]["shared"]["enclosed"].as_object().unwrap();
            let installed = holders
                .values()
                .find(|h| h["by"]["Named"]["slot"] == title)
                .unwrap();
            assert_eq!(installed["issues"].as_array().unwrap().len(), 2);
        }
        for (slot, statement) in [(1, "red.push('!');"), (2, "blue.push('!');")] {
            for (line, book) in [(left, 1), (right, 2), (join, 0)] {
                let refusal = (i == 2 || book == 0 || slot == book).then_some("E0502");
                probe(src, &rows[i], line, slot, "exclusive", statement, refusal);
            }
        }
    }
}

#[test]
fn a_book_is_still_needed_after_clearing_the_list() {
    let rows = checked("84/last_lookup");
    let source = include_str!("84/last_lookup.rs");
    assert!(rows.iter().all(|r| r["decision"] == "Inside"));
    let h = &rows[6]["values"]["Ok"];
    assert_eq!(rows[6]["name"], "clear_then_show");
    check_edit(source, h, 39, 2, "exclusive", "books.clear();", &[]);
    check_edit(source, h, 40, 2, "take", "let old = books;", &[]);
    for (slot, take) in [(0, "let old = red;"), (1, "let old = blue;")] {
        check_edit(source, h, 40, slot, "take", take, &[("E0505", 40, 37)]);
    }
    // If books is never used again the call still holds both books.
    let last = &rows[1]["values"]["Ok"];
    let ends = last["shared"]["ends"].as_array().unwrap();
    assert_eq!(ends.len(), 3);
    let read = ends[0]["after"].as_u64().unwrap();
    assert_eq!(ends[0]["by"]["Element"]["call"], read - 1);
    for end in &ends[1..] {
        assert_eq!(end["by"]["Argument"]["operand"], read);
        assert!(end["after"].as_u64().unwrap() > read);
    }
}
