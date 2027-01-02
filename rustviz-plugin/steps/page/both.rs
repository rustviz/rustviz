//! Compare the two forms of a lesson on the same source page.
//! Use real 2024 edits, independently of all three accounts.
use super::super::{check_compiler, check_edit, checked, gap};
use super::*;

#[test]
fn a_literal_in_a_shared_argument_slot_does_not_carry_the_other_arms_loan() {
    let src = include_str!("../113/literal_arm.rs");
    let rows = checked("113/literal_arm");
    let literal = &rows[1]["values"]["Ok"][2]["value"];
    // q is still needed by the second argument. The first
    // argument will be a literal on this visit.
    let why = &gap(literal, 11)[1]["demands"];
    assert_eq!(
        why,
        &json!([{"issue":2,"by":{"Named":{"slot":2,"receipt":5}}}])
    );
    let take = "let moved = b;";
    check_edit(src, literal, 11, 1, "take", take, &[("E0505", 11, 6)]);
    check_edit(src, literal, 14, 1, "take", take, &[]);
}

#[test]
fn the_requirement_on_q_can_predate_the_loan_on_a() {
    let src = include_str!("../112/at_generation.rs");
    let rows = checked("112/at_generation");
    let take = "let moved = a;";
    let later = &rows[1]["values"]["Ok"];
    check_edit(src, later, 17, 0, "take", take, &[("E0505", 17, 16)]);
    check_edit(src, later, 18, 0, "take", take, &[]);
    // In other, q has the same value and the same use as in later.
    // This time its lifetime has no connection with p.
    let other = &rows[3]["values"]["Ok"];
    check_edit(src, other, 31, 0, "take", take, &[]);

    let page = draw("112/at_generation");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut borrows = marks(&d, "arrow").filter(|m| {
        m.attribute("data-rv-label") == Some("a") && m.attribute("data-rv-to-label") == Some("trim")
    });
    for (row, phrase, site) in [
        ("9", "ends on L10.", json!([[10, 4, 12]])),
        ("16", "ends on L17.", json!([[17, 4, 12]])),
        ("24", "ends on L24.", json!([[24, 4, 5]])),
        ("30", "ends on L30.", json!([[30, 4, 5]])),
        (
            "37",
            "still active at the test on L38.",
            json!([[38, 7, 8]]),
        ),
    ] {
        let arrow = borrows.next().unwrap();
        assert!(at(arrow, row, "a"));
        assert!(arrow
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(phrase));
        let info = details(arrow);
        assert!(info["pieces"].as_array().unwrap().contains(&site));
    }
    assert!(borrows.next().is_none());
}

#[test]
fn naming_a_pointer_does_not_take_its_value() {
    let src = include_str!("../36/only_a_place.rs");
    let rows = checked("36/only_a_place");
    let name = &rows[1]["values"]["Ok"];
    let take = "let moved = p;";
    check_edit(src, name, 7, 0, "take", take, &[]);
    assert_eq!(name["events"][1]["op"], "Mention");
    let used = &rows[2]["values"]["Ok"];
    for p in used.as_array().unwrap() {
        assert_eq!(gap(&p["value"], 13)[1]["take"], false);
    }
    // Before the fork the call on the other leg still needs p.
    check_edit(
        src,
        &used[0]["value"],
        13,
        1,
        "take",
        take,
        &[("E0382", 17, 13)],
    );
    check_edit(src, &used[0]["value"], 14, 1, "take", take, &[]);
    check_edit(
        src,
        &used[1]["value"],
        16,
        1,
        "take",
        take,
        &[("E0382", 17, 16)],
    );
    // After the join both ways have just a mention ahead.
    let after = &rows[3]["values"]["Ok"];
    check_edit(src, &after[0]["value"], 24, 1, "take", take, &[]);
}

#[test]
fn two_names_keep_one_loan_to_the_inner_call() {
    let rows = checked("36/one_reservation");
    let arms = &rows[1]["values"]["Ok"];
    for (h, read, returned) in [
        (&arms[0]["value"], 9, 10),
        (&rows[2]["values"]["Ok"], 19, 20),
    ] {
        let shared = &h["shared"];
        let groups = shared["at_reservation"].as_object().unwrap();
        assert_eq!(groups.len(), 1);
        let (at, readers) = groups.iter().next().unwrap();
        let sites = readers.as_array().unwrap();
        assert_eq!(sites.len(), 2);
        assert_ne!(sites[0], sites[1]);
        let issue = |i: usize| {
            let held = &sites[i]["by"]["Named"];
            let receipt = held["receipt"].as_u64().unwrap();
            let delivered = &shared["references"][receipt.to_string()];
            assert_eq!(delivered["slot"], held["slot"]);
            assert_eq!(delivered["origin"]["Issue"], sites[i]["issue"]);
            delivered["origin"]["Issue"].as_u64().unwrap()
        };
        assert_eq!(issue(0), issue(1));
        let ends = shared["ends"].as_array().unwrap();
        assert_eq!(ends.len(), 2);
        for (end, row, k) in [
            (&ends[0], read, issue(0)),
            (&ends[1], returned, at.parse().unwrap()),
        ] {
            assert_eq!(end["issue"], k);
            let e = &h["events"][end["after"].as_u64().unwrap() as usize];
            assert_eq!(e["op"], "Complete");
            assert_eq!(e["row"], row);
        }
    }
    let other = &arms[1]["value"]["shared"];
    assert!(other.get("at_reservation").is_none());
    assert_eq!(other["ends"][0]["departed"].as_array().unwrap().len(), 2);
    let page = draw("36/one_reservation");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut heights = vec![];
    for a in marks(&d, "arrow").filter(|a| {
        a.attribute("data-tooltip-text")
            .unwrap()
            .contains("reserves a mutable borrow")
    }) {
        let row = a.attribute("data-rv-line").unwrap().parse::<u64>().unwrap();
        heights.push(row);
        let words = a.attribute("data-tooltip-text").unwrap();
        assert!(words.contains("while first and copy borrow"));
        assert!(words.contains("this immutable borrow ends before push uses its mutable borrow"));
        let cap = details(a);
        let links: Vec<_> = cap["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p[0][0].as_u64().unwrap())
            .collect();
        // On both paths follow both uses and both routes back to
        // the issue, including the earlier name of the copied value.
        let first = if row == 18 { 16 } else { 5 };
        assert_eq!(
            links,
            [
                row,
                row,
                row + 1,
                row + 1,
                row + 1,
                first,
                first,
                first + 1,
                first + 1
            ]
        );
    }
    assert_eq!(heights, [8, 18]);
    for name in ["first", "copy"] {
        for (row, subject, date) in [
            ("10", "v was", 10),
            ("11", "v may have been", 10),
            ("20", "What v points to was", 20),
        ] {
            let line = marks(&d, "line").find(|&n| at(n, row, name)).unwrap();
            assert_eq!(line.attribute("data-tooltip-text").unwrap(), format!(
                "{subject} borrowed mutably once push’s arguments were ready, on L{date}, so you can’t use {name}."
            ));
        }
    }
}

#[test]
fn an_assignment_points_to_its_target_and_waits_for_its_value() {
    let src = include_str!("../36/which_write.rs");
    let page = draw("36/which_write");
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let last = last_tracks(&code);
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (target, transfer, complete, slot) in [(7, 8, 9, "book"), (18, 19, 20, "p")] {
        let lost = marks(&d, "line")
            .find(|m| {
                m.attribute("data-rv-label") == Some("old")
                    && m.attribute("data-rv-line") == Some(complete.to_string().as_str())
            })
            .unwrap();
        assert!(lost
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(&format!("reassigned on L{complete}")));
        let cap = details(lost);
        assert_eq!(cap["pieces"][3][0][0], target);
        // The target names the conflict. The old value lasts
        // through the operand. Only the closing group installs.
        let dot = marks(&d, "dot")
            .find(|&m| {
                at(m, &complete.to_string(), slot) && m.attribute("data-rv-drop") == Some("true")
            })
            .unwrap();
        let y = center(dot);
        let z = ends(lost).0;
        assert!(last[transfer] < y && y <= z);
        assert_eq!(last[complete], z);
        let before = marks(&d, "rail")
            .chain(marks(&d, "connector"))
            .find(|m| {
                m.attribute("data-rv-var") == lost.attribute("data-rv-var")
                    && m.attribute("data-rv-ways") == lost.attribute("data-rv-ways")
                    && ends(*m).1 == y
            })
            .unwrap();
        assert!(ends(before).0 < last[transfer]);
        assert!(before
            .attribute("data-tooltip-text")
            .unwrap()
            .contains("old holds"));
        if slot == "book" {
            let together = marks(&d, "line").find(|&m| at(m, "12", "old")).unwrap();
            assert_eq!(
                together.attribute("data-tooltip-text"),
                Some("book was reassigned on L9 or L11, so you can’t use old.")
            );
            let sent = marks(&d, "dot").find(|&n| at(n, "8", "a")).unwrap();
            assert_eq!(center(sent), last[transfer]);
            assert_eq!(
                sent.attribute("data-tooltip-text"),
                Some("a moves out for this assignment.")
            );
            assert_eq!(
                dot.attribute("data-tooltip-text"),
                Some(
                    "The String that book owned is dropped here. The value from a goes into book."
                )
            );
            assert_ne!(
                details(sent)["items"][0]["fact"],
                details(dot)["items"][1]["fact"]
            );
            assert_eq!(y, z);
        } else {
            assert_eq!(dot.attribute("data-tooltip-text"), Some("The old value of book is dropped. Then the result of title moves into book through p."));
            let returned = marks(&d, "arrow").find(|&n| at(n, "20", "p")).unwrap();
            assert!(y < z);
            assert_eq!(calls::height(returned), z);
        }

        // The operand has been evaluated in both edits. Only
        // the latter needs old past the actual assignment.
        let mut lines: Vec<String> = src.lines().map(String::from).collect();
        let input = &lines[transfer - 1];
        let saved = format!("({input}, {{ let _ = &old; }}).0");
        let plain = std::mem::replace(&mut lines[transfer - 1], saved);
        check_compiler(&lines.join("\n"), &[]);
        lines[transfer - 1] = plain;
        lines[complete - 1].push_str(" let _ = &old;");
        check_compiler(&lines.join("\n"), &[("E0506", target, complete as u64)]);
    }
}

#[test]
fn two_shared_references_can_differ_on_assignment() {
    let src = include_str!("../36/which_write.rs");
    let rows = checked("36/which_write");
    let paths = rows[3]["values"]["Ok"].as_array().unwrap();
    let page = draw("36/which_write");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (slot, name) in [(2, "old"), (3, "copy")] {
        let line = marks(&d, "line").find(|&m| at(m, "28", name)).unwrap();
        assert_eq!(line.attribute("data-rv-ways"), Some("3"));
        assert_eq!(
            line.attribute("data-tooltip-text").unwrap(),
            if name == "old" {
                "n may have been reassigned on L27, so you can’t use old until you assign it a new value."
            } else {
                "n may have been reassigned on L27, so you can’t use copy."
            }
        );
        for visit in paths {
            let answer = &gap(&visit["value"], 29)[slot];
            assert_eq!(answer["read"], false);
            assert_eq!(answer["assign"], name == "old");
        }
    }
    let h = &paths[0]["value"];
    check_edit(src, h, 29, 2, "read", "let _ = &old;", &[("E0506", 27, 29)]);
    check_edit(
        src,
        h,
        29,
        3,
        "read",
        "let _ = &copy;",
        &[("E0506", 27, 29)],
    );
    check_edit(src, h, 29, 2, "assign", "old = &1;", &[]);
    check_edit(src, h, 29, 3, "assign", "copy = &1;", &[("E0384", 29, 25)]);
}

#[test]
fn a_straight_pointer_operation_is_admitted_in_an_arm() {
    let page = draw("36/separate_functions");
    let items = page["inventory"].as_array().unwrap();
    assert_eq!(items.len(), 8);
    for item in items {
        let name = item["name"].as_str().unwrap();
        assert_eq!(item["drawn"], true, "{name}");
        assert_eq!(item["decision"], "Inside", "{name}");
    }
}

#[test]
fn the_drop_precedes_the_installation_even_through_a_pointer() {
    fn check(doc: &Document<'_>, row: &str, pointer: &str, drop: bool, text: &str) {
        let mut transfers = marks(doc, "arrow").filter(|n| {
            n.attribute("data-rv-line") == Some(row)
                && n.attribute("data-tooltip-text") == Some(text)
        });
        let transfer = details(transfers.next().unwrap());
        assert!(transfers.next().is_none());
        // A reborrow or its release may also occur on this line.
        let mut incoming =
            marks(doc, "dot").filter(|&n| at(n, row, pointer) && details(n) == transfer);
        let dot = incoming.next().unwrap();
        assert!(incoming.next().is_none());
        assert_eq!(dot.attribute("data-tooltip-text"), Some(text));
        assert_eq!(dot.has_attribute("data-rv-destruction"), drop);
        assert_eq!(dot.attribute("data-rv-drop"), drop.then_some("true"));
    }

    let page = draw("18/through");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    check(
        &doc,
        "5",
        "r",
        true,
        "The old value of x is dropped. Then the value from y moves into x through r.",
    );
    check(
        &doc,
        "11",
        "r",
        true,
        "The old value is dropped. Then the value from y moves into what r points to.",
    );
    check(&doc, "34", "r", false, "next moves into what r points to.");

    let page = draw("18/filling");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    check(
        &doc,
        "5",
        "place",
        true,
        "The old value of boxful is dropped. Then ◇1 moves into boxful through place.",
    );
    for row in ["10", "14"] {
        check(
            &doc,
            row,
            "place",
            true,
            "The old value is dropped. Then ◇1 moves into what place points to.",
        );
    }
    check(
        &doc,
        "24",
        "r",
        true,
        "The old value of s is dropped. Then the result of give moves into s through r.",
    );
}

#[test]
fn an_offer_after_an_optional_first_write_is_for_this_spelling() {
    let src = include_str!("../29/may_have_one.rs");
    let rows = checked("29/may_have_one");
    let visits = rows[1]["values"]["Ok"].as_array().unwrap();
    assert_eq!(visits.len(), 4);
    for path in visits {
        let a = &gap(&path["value"], 9)[5];
        assert_eq!(a["assign"], true);
        assert_eq!(a["read"], false);
    }
    let h = &visits[0]["value"];
    check_edit(src, h, 9, 5, "assign", "s = String::new();", &[]);
    check_edit(src, h, 9, 5, "read", "let _ = &s;", &[("E0381", 9, 5)]);
    // The argument declaration is cited in the help suggesting
    // `mut`. The primary diagnostic points only to the assignment.
    for path in visits {
        assert_eq!(gap(&path["value"], 9)[2]["assign"], false);
    }
    let mut lines: Vec<_> = src.lines().collect();
    lines.insert(8, "x = String::new();");
    let errors = super::super::compiler_errors(&lines.join("\n"));
    let [error] = &errors[..] else {
        panic!("{errors:?}")
    };
    assert_eq!(error["code"]["code"], "E0384");
    assert!(error["spans"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| { s["is_primary"] == true && s["line_start"] == 9 && s["column_start"] == 1 }));
    assert!(error["children"].as_array().unwrap().iter().any(|child| {
        child["level"] == "help"
            && child["spans"].as_array().unwrap().iter().any(|s| {
                s["line_start"] == 4
                    && s["column_start"] == 28
                    && s["suggested_replacement"] == "mut "
            })
    }));
}

#[test]
fn a_base_can_close_before_the_alternatives_for_its_reborrow() {
    let src = include_str!("../70/base_ends.rs");
    let rows = checked("70/base_ends");
    let ways = &rows[1]["values"]["Ok"];
    for (i, last) in [json!(10), json!({"turn":0})].into_iter().enumerate() {
        let h = &ways[i]["value"];
        let ends = &h["shared"]["ends"];
        assert_eq!(
            ends[0],
            json!({"issue":6,"after":8,"by":{"Storage":{"slot":3,"last":last}}})
        );
        assert_eq!(ends[1]["issue"], 3);
        assert_eq!(h["shared"]["carried"], json!({"7":0}));
        assert_eq!(gap(h, 13)[1]["read"], false);
    }
    let here = &ways[0]["value"];
    check_edit(
        src,
        here,
        13,
        1,
        "read",
        "let _ = &n;",
        &[("E0502", 13, 10)],
    );
    check_edit(src, here, 13, 2, "through.write", "*q = 2;", &[]);
    check_edit(src, here, 16, 1, "assign", "n = 2;", &[]);
    let page = draw("70/base_ends");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let close = marks(&d, "dot").find(|&m| at(m, "12", "p")).unwrap();
    assert_eq!(close.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        details(close)["items"][1]["fact"],
        json!({"StorageAt":[3,1]})
    );
    assert_eq!(
        close.attribute("data-tooltip-text"),
        // On the skip the last demand is an entrance. There is
        // no subsequent use of the value in that history.
        Some("p goes out of scope. n stays borrowed for q.")
    );
}

#[test]
fn a_mention_after_a_move_can_still_keep_the_loan_live() {
    let src = include_str!("../70/mentioned_pointer.rs");
    let rows = checked("70/mentioned_pointer");
    let uses = &rows[1]["values"]["Ok"][0]["value"];
    let event = &uses["events"][9];
    assert_eq!(event["op"], "Mention");
    assert!(event["receipt"].is_null());
    assert_eq!(event["former"], 3);
    check_edit(
        src,
        uses,
        14,
        1,
        "read",
        "let _ = &n;",
        &[("E0502", 14, 12)],
    );
    check_edit(
        src,
        uses,
        14,
        2,
        "read",
        "let _ = &p;",
        &[("E0382", 14, 13)],
    );
    check_edit(src, uses, 14, 3, "through.write", "*q = 3;", &[]);
    check_edit(src, uses, 16, 1, "read", "let _ = &n;", &[]);
    let page = draw("70/mentioned_pointer");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let after = marks(&d, "line").find(|&m| at(m, "13", "n")).unwrap();
    assert_eq!(after.attribute("data-tooltip-text"),Some("n is still borrowed mutably for p, so you can’t use n here. This borrow ends on L14 or L15."));
}

#[test]
fn only_the_arm_writing_through_the_pointer_drops_the_old_value() {
    let src = include_str!("../70/targets.rs");
    let rows = checked("70/targets");
    let paths = &rows[3]["values"]["Ok"];
    let replace = &paths[0]["value"];
    let skip = &paths[1]["value"];
    for event in [8, 9] {
        assert_eq!(
            replace["shared"]["contents"][event.to_string()],
            json!({"root":1,"since":1})
        );
    }
    assert_eq!(
        replace["shared"]["contents"]["10"],
        json!({"root":1,"since":9})
    );
    assert!(skip["shared"].get("contents").is_none());
    let uses = skip["shared"]["ends"][0]["departed"][0]["uses"]
        .as_array()
        .unwrap();
    assert_eq!(uses.len(), 1);
    let first = uses[0]["start"].as_u64().unwrap() as usize;
    assert_eq!(&src[first - 1..first + 1], "*p");
    check_edit(
        src,
        replace,
        31,
        1,
        "read",
        "let _ = &n;",
        &[("E0502", 31, 29)],
    );
    check_edit(src, replace, 33, 1, "read", "let _ = &n;", &[]);
    let page = draw("70/targets");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let dot = marks(&d, "dot")
        .find(|&m| at(m, "31", "p") && m.has_attribute("data-rv-drop"))
        .unwrap();
    assert_eq!(dot.attribute("data-rv-ways"), Some("1"));
    assert_eq!(dot.attribute("data-rv-drop-ways"), Some("1"));
    assert_eq!(
        dot.attribute("data-tooltip-text"),
        Some("The old value of n is dropped. Then the value from s moves into n through p.")
    );
}

#[test]
fn the_match_copies_through_the_pointer_once_before_dispatch() {
    let rows = checked("70/projected_test");
    let matched = &rows[1]["values"]["Ok"];
    for path in matched.as_array().unwrap() {
        let h = &path["value"];
        assert_eq!(h["turns"][0]["input"], json!({"From":4}));
        assert_eq!(h["events"][4]["op"], "Load");
        assert!(h["shared"].get("carried").is_none());
        assert_eq!(h["shared"]["ends"][0]["after"], 4);
    }
    // From the outer entrance both instructions of the inner
    // test link one token. The inner entrance has only
    // the later write to point to.
    let nested = &rows[2]["values"]["Ok"];
    for (index, wanted) in [(0, vec![25]), (2, vec![25]), (3, vec![23, 25])] {
        let end = &nested[index]["value"]["shared"]["ends"][0];
        assert_eq!(end["turn"], usize::from(index != 3));
        let dates: Vec<_> = end["departed"][0]["uses"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["first"].as_u64().unwrap())
            .collect();
        assert_eq!(dates, wanted);
    }
    let page = draw("70/projected_test");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let tests: Vec<_> = marks(&d, "dot")
        .filter(|m| {
            m.attribute("data-tooltip-text") == Some("k is copied through p for this test.")
        })
        .map(|m| m.attribute("data-rv-line").unwrap())
        .collect();
    assert_eq!(tests, ["13", "23", "34", "44"]);
}

#[test]
fn the_first_conflict_needs_the_same_read_on_every_arrival() {
    let page = draw("66/common_reads");
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["drawn"] == true));
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, x, offset) in [(9, "n", 16), (18, "n", 12), (31, "n", 11), (31, "k", 15)] {
        let line = row.to_string();
        let reads = marks(&d, "dot")
            .filter(|&n| at(n, &line, x))
            .collect::<Vec<_>>();
        let [dot] = reads[..] else {
            panic!("expected exactly one read of {x} on L{line}")
        };
        assert_eq!(dot.attribute("data-rv-ways"), Some("3"));
        assert_eq!(
            dot.attribute("data-tooltip-text").unwrap(),
            format!("{x} is read here.")
        );
        assert_eq!(details(dot)["pieces"], json!([[[row, offset, offset + 1]]]));
    }
    assert!(!marks(&d, "dot").any(|n| at(n, "36", "n")));
    let records = checked("66/common_reads");
    for (i, visiting, slot) in [(0, 1, 2), (1, 0, 2), (2, 0, 4), (2, 1, 5)] {
        for (j, arrival) in records[i]["values"]["Ok"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            let h = &arrival["value"];
            let read = h["shared"]["references"]
                .as_object()
                .into_iter()
                .flat_map(|r| r.values())
                .any(|r| r["slot"] == slot && r["lost"]["Read"].is_number());
            assert_eq!(read, visiting == j);
        }
    }
}

#[test]
fn the_second_borrow_is_a_statement_at_the_whole_return() {
    let p = draw("67/both_choices");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let end = |row: &str, owner: &str| {
        marks(&d, "arrow")
            .find(|n| {
                n.attribute("data-rv-event") == Some("end_borrow")
                    && n.attribute("data-rv-line") == Some(row)
                    && n.attribute("data-rv-to-label") == Some(owner)
            })
            .unwrap()
            .attribute("data-tooltip-text")
            .unwrap()
    };
    for x in ["a", "b"] {
        assert_eq!(end("14",x),format!("see has returned, so this immutable borrow of {x} ends here, but {x} may still be borrowed."));
        assert_eq!(
            end("15", x),
            format!("see has returned, so this immutable borrow of {x} ends here.")
        );
    }
    assert_eq!(
        end("28", "a"),
        "see has returned, so this immutable borrow of a ends here, but a is still borrowed."
    );
    assert_eq!(
        end("28", "b"),
        "see has returned, so this immutable borrow of b ends here."
    );
    assert_eq!(
        end("35", "a"),
        "In this arm, r isn’t used after L35, so this immutable borrow of a ends here."
    );
    assert_eq!(
        end("36", "a"),
        "In this arm, r isn’t used any more, so this immutable borrow of a ends here."
    );
    assert_eq!(
        end("37", "a"),
        "r isn’t used after L37, so this immutable borrow of a ends here."
    );
}

#[test]
fn the_actions_are_certain_even_if_the_first_conflict_isnt() {
    let p = draw("67/after_both");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, text, count) in [
        ("5", "a was borrowed mutably on L4 and b on L5", 2),
        ("11", "a was updated on L10 and b was read on L11", 2),
        ("22", "a was read on L20, b on L21, and c on L22", 3),
    ] {
        let line = marks(&d, "line").find(|&n| at(n, row, "r")).unwrap();
        assert_eq!(
            line.attribute("data-tooltip-text").unwrap(),
            format!("{text}, so you can’t use r.")
        );
        assert_eq!(
            details(line)["items"][0]["pieces"]
                .as_array()
                .unwrap()
                .len(),
            1 + count * 3
        );
    }
}
