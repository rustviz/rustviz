//! Read the actual shared strokes, then try the next written edit.
use super::super::check_compiler;
use super::*;

#[test]
fn a_possible_move_becomes_a_definite_refusal_at_the_next_break() {
    let page = draw("90/return_a_book");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let shared = marks(&doc, "connector")
        .find(|&n| at(n, "11", "book"))
        .unwrap();
    assert_eq!(shared.attribute("data-rv-ways"), Some("3"));
    let d = details(shared);
    assert_eq!(
        d["items"],
        json!([{
            "text": "book may have moved on L7.",
            "fact": {"Along": [1,1]}, "pieces": [1,2,3]
        }])
    );
    assert_eq!(
        d["pieces"],
        json!([[[4, 30, 34]], [[7, 13, 17]], [[7, 8, 12]]])
    );
    let edit = marks(&doc, "line").find(|&n| at(n, "11", "book")).unwrap();
    assert_eq!(ends(shared).1, ends(edit).0);
    assert_eq!(
        edit.attribute("data-tooltip-text"),
        Some("book may have moved on L7, so you can’t use book.")
    );
    let src = include_str!("../90/return_a_book.rs");
    check_compiler(
        &src.replace("let later = days;", "let later = &book;"),
        &[("E0382", 12, 7)],
    );
    check_compiler(
        &src.replace("        1", "        let saved = &book; 1"),
        &[],
    );
}

#[test]
fn different_calls_can_agree_that_the_book_moved() {
    let page = draw("90/two_moves");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let shared = marks(&doc, "connector")
        .find(|&n| at(n, "7", "book"))
        .unwrap();
    let d = details(shared);
    assert_eq!(
        d["items"],
        json!([{
            "text":"book moved on L7. It has no value here.",
            "fact":{"Along":[1,3]}, "pieces":[1,2,3,4,5]
        }])
    );
    assert_eq!(
        d["pieces"],
        json!([
            [[5, 26, 30]],
            [[7, 27, 31]],
            [[7, 22, 26]],
            [[7, 50, 54]],
            [[7, 45, 49]]
        ])
    );
    let src = include_str!("../90/two_moves.rs");
    check_compiler(
        &src.replacen("let later = days;", "let later = &book;", 1),
        &[("E0382", 8, 7)],
    );
    let conflict = marks(&doc, "connector")
        .find(|&n| at(n, "14", "first"))
        .unwrap();
    assert_eq!(
        conflict.attribute("data-tooltip-text"),
        Some("book moved on L14 or was reassigned on L14. A borrow needed to use first can’t extend this far.")
    );
    assert_eq!(details(conflict)["items"][0]["fact"]["Along"][1], 3);
}

#[test]
fn the_two_calls_have_different_visits_inside_the_print() {
    let page = draw("101/after_push");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let reasons = "b was borrowed mutably on L15, and a may have been borrowed mutably on L13";
    let gap = marks(&doc, "line").find(|&n| at(n, "15", "r")).unwrap();
    assert!(gap
        .attribute("data-tooltip-text")
        .unwrap()
        .starts_with(&format!("{reasons}, so you can’t use r.")));
    let line = marks(&doc, "connector")
        .find(|&n| at(n, "16", "r"))
        .unwrap();
    let d = details(line);
    assert_eq!(line.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        d["items"],
        json!([{
            "text": format!("{reasons}. A borrow needed to use r can’t extend this far."),
            "fact": {"Along":[3,3]}, "pieces": [1,2,3,4,5,6,7]
        }])
    );
    assert_eq!(
        d["pieces"],
        json!([
            [[11, 8, 9]],
            [[10, 21, 22]],
            [[11, 18, 19]],
            [[13, 10, 14]],
            [[10, 36, 37]],
            [[11, 22, 23]],
            [[15, 6, 10]]
        ])
    );
}

#[test]
fn one_visit_or_both_may_rule_out_the_borrow() {
    let page = draw("101/before_print");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, support, words) in [
        ("8", 1, "a may have been borrowed mutably on L6, so r may no longer be usable."),
        ("18", 3, "a was borrowed mutably on L14 or was reassigned on L16. A borrow needed to use r can’t extend this far."),
    ] {
        let line = marks(&doc, "connector").find(|&n| at(n, row, "r")).unwrap();
        assert_eq!(line.attribute("data-rv-ways"), Some("3"));
        assert_eq!(details(line)["items"][0]["fact"]["Along"][1], support);
        assert_eq!(line.attribute("data-tooltip-text"), Some(words));
    }
}

#[test]
fn both_books_are_restricted_after_the_match() {
    let page = draw("90/borrow_a_book");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let src = include_str!("../90/borrow_a_book.rs");
    for (name, bit, row) in [("novel", 1, 7), ("guide", 2, 8)] {
        let line = marks(&doc, "connector")
            .find(|&n| at(n, "10", name))
            .unwrap();
        assert_eq!(line.attribute("data-rv-ways"), Some("3"));
        let d = details(line);
        assert_eq!(d["items"][0]["fact"]["Along"][1], bit);
        assert_eq!(
            d["items"][0]["text"],
            format!("On some paths an immutable borrow of {name} ends on L10.")
        );
        assert_eq!(d["pieces"][0][0][0], row);
        assert_eq!(d["pieces"][1][0][0], 10);
        check_compiler(
            &src.replace("read(book);", &format!("let saved = {name}; read(book);")),
            &[("E0505", 10, row)],
        );
    }
    let waiting = marks(&doc, "rail")
        .filter(|n| {
            n.attribute("data-rv-label") == Some("book")
                && n.attribute("data-tooltip-text")
                    .unwrap()
                    .contains("This assignment gives book")
        })
        .count();
    assert_eq!(waiting, 2);
}

#[test]
fn after_a_skip_the_insertion_byte_distinguishes_two_edits_on_one_row() {
    let src = include_str!("../108/after_skip.rs");
    let page = draw("108/after_skip");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (owner, prefix, ways, words, edit, error) in [
        (
            "e",
            "let q = &e;",
            "7",
            "e is borrowed immutably by q.",
            " e = 0;",
            Some(("E0506", 4, 4)),
        ),
        (
            "e",
            r#"if n { println!("{q}"); }"#,
            "3",
            "e holds an i32. The if block.",
            " e = 0;",
            None,
        ),
        (
            "a",
            "let r = big(&mut a, &mut b);",
            "3",
            "By big’s signature, using r keeps a borrowed mutably",
            " a = 0;",
            Some(("E0506", 12, 12)),
        ),
        (
            "a",
            "if c { *r = 3; }",
            "3",
            "a holds an i32.",
            " a = 0;",
            None,
        ),
        (
            "b",
            "if c { *r = 3; }",
            "3",
            "b holds an i32.",
            " b = 0;",
            None,
        ),
        (
            "text",
            "if c { r.push('!'); }",
            "3",
            "text is borrowed mutably by r",
            " text.clear();",
            Some(("E0499", 16, 16)),
        ),
    ] {
        let byte = src.find(prefix).unwrap() + prefix.len();
        let mut candidates = marks(&doc, "line").filter(|&n| {
            n.attribute("data-rv-label") == Some(owner)
                && details(n)["items"][0]["fact"]["Inline"][0] == byte
        });
        let answer = candidates.next().unwrap();
        assert!(candidates.next().is_none());
        assert_eq!(answer.attribute("data-rv-ways"), Some(ways));
        assert!(answer
            .attribute("data-tooltip-text")
            .unwrap()
            .starts_with(words));
        let mut changed = src.to_owned();
        changed.insert_str(byte, edit);
        check_compiler(&changed, error.as_slice());
    }
}

#[test]
fn an_inline_answer_in_an_arm_still_names_the_arm() {
    let page = draw("90/close_the_library");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let src = include_str!("../90/close_the_library.rs");
    let mut spans = vec![];
    for line in marks(&doc, "line")
        .filter(|&m| at(m, "5", "book") && m.attribute("data-rv-line-end") == Some("5"))
    {
        let d = details(line);
        let bit = line.attribute("data-rv-ways").unwrap();
        let byte = d["items"][0]["fact"]["Inline"][0].as_u64().unwrap() as usize;
        assert_eq!(&src[byte - 1..byte], ";");
        assert_eq!(
            d["items"][1]["text"],
            if bit == "1" {
                "The if block."
            } else {
                "The else branch."
            }
        );
        let mut edit = src.to_string();
        edit.insert_str(byte, " let saved = &book;");
        let denied = src[..byte].ends_with("= book;");
        check_compiler(&edit, if denied { &[("E0382", 5, 5)] } else { &[] });
        assert_eq!(
            d["items"][0]["text"]
                .as_str()
                .unwrap()
                .contains("can’t use"),
            denied
        );
        spans.push((byte, ends(line)));
    }
    spans.sort_unstable();
    assert_eq!(spans.len(), 3);
    assert!(spans
        .windows(2)
        .all(|p| p[0].0 < p[1].0 && p[0].1 .1 <= p[1].1 .0));
}

#[test]
fn the_author_selects_a_definition_once() {
    let page = draw("90/one_helper");
    let entries = page["inventory"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["drawn"], true);
    assert_eq!(entries[1]["name"], "due");
    assert_eq!(entries[1]["hidden"], true);
    assert_eq!(entries[2]["drawn"], true);
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let mut rows = code.descendants().filter(|n| n.has_tag_name("text"));
    let gap = rows.nth(8).unwrap();
    assert_eq!(gap.text(), Some("Lines 9 to 11 not shown: `due`."));
    assert!(!gap.has_attribute("data-rv-line"));
    assert_eq!(rows.next().unwrap().attribute("data-rv-line"), Some("12"));
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(!doc
        .descendants()
        .any(|m| m.attribute("data-rv-owner") == Some("4")));
    assert!(marks(&doc, "fn").any(|m| at(m, "4", "due")));
    assert!(marks(&doc, "leg").all(|m| m.attribute("data-rv-body") == Some("3")));
}

#[test]
fn the_loan_is_certain_though_its_end_can_differ() {
    let page = draw("26/different_lines");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let line = marks(&doc, "connector")
        .find(|m| {
            m.attribute("data-tooltip-text")
                == Some("This immutable borrow of title ends on L11 or L14.")
        })
        .unwrap();
    let d = details(line);
    assert_eq!(d["items"][0]["fact"]["Along"][1], 3);
    assert_eq!(
        d["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p[0][0].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [4, 9, 13]
    );
}

// These two pages have ordinary end marks in the column of the owner.
// Read the drawing alone. The label linked from a rail can be on a
// different line from both the entrance mark and the first statement.
#[test]
fn every_date_for_an_arm_has_an_end_in_that_column_on_that_way() {
    let ways = |m: Node<'_, '_>| {
        u64::from_str_radix(m.attribute("data-rv-ways").unwrap_or("1"), 16).unwrap()
    };
    for file in ["26/different_lines", "119/entrance_rows"] {
        let page = draw(file);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let mut checked = BTreeSet::new();
        for m in doc.descendants() {
            let Some(column) = m.attribute("data-rv-var") else {
                continue;
            };
            let text = m.attribute("data-tooltip-text").unwrap_or("");
            for sentence in text.split(". ") {
                let Some((_, dates)) = sentence.split_once(" ends on L") else {
                    continue;
                };
                for part in dates.split(" or L") {
                    let row = part.split(|c: char| !c.is_ascii_digit()).next().unwrap();
                    assert!(
                        marks(&doc, "dot").any(|dot| {
                            dot.attribute("data-rv-var") == Some(column)
                                && dot.attribute("data-rv-line") == Some(row)
                                && ways(m) & ways(dot) != 0
                                && dot
                                    .attribute("data-tooltip-text")
                                    .unwrap()
                                    .contains("ends here")
                        }),
                        "{file} {column}: {sentence}"
                    );
                    checked.insert(m.attribute("data-rv-kind").unwrap());
                }
            }
        }
        assert!(["line", "connector", "rail"]
            .iter()
            .all(|k| checked.contains(k)));
    }
}

#[test]
fn a_returned_reference_can_still_need_the_object_after_its_pointer_leaves() {
    let page = draw("122/results_after_a_block");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    // The links at the calls lead to the use, the reassignment or
    // the first intervening test. None leads to the closing brace.
    for (line, words, link) in [
        ("7", "this borrow ends on L9.", 9),
        ("16", "this borrow ends on L18.", 18),
        (
            "25",
            "From the assignment on L26, this borrow no longer restricts p.",
            26,
        ),
        ("34", "this borrow ends on L38.", 38),
        ("45", "The borrow is still active at the test on L47.", 47),
    ] {
        let arrow = marks(&doc, "arrow").find(|&m| at(m, line, "p")).unwrap();
        assert!(arrow
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(words));
        let d = details(arrow);
        assert_eq!(d["pieces"].as_array().unwrap().last().unwrap()[0][0], link);
    }
    let has = |kind, line, label, words: &str| {
        marks(&doc, kind).any(|m| {
            at(m, line, label) && m.attribute("data-tooltip-text").unwrap().contains(words)
        })
    };
    assert!(has("line", "7", "p", "This borrow ends on L9."));
    assert!(has("dot", "8", "p", "p goes out of scope."));
    assert!(has("dot", "9", "a", "ends here"));
    assert!(has("line", "45", "p", "This borrow ends on L47 or L49."));
}
