//! Compare the two forms of a lesson on the same source page.
//! Use real 2024 edits, independently of all three accounts.
use super::super::{check_compiler, check_edit, checked, gap};
use super::*;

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
            shared["references"][sites[i].to_string()]["origin"]["Issue"]
                .as_u64()
                .unwrap()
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
        // The two names, the outer and inner calls, both uses
        // and the two supplying writes. The test supplies no loan.
        let first = if row == 8 { 5 } else { 16 };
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
        for (row, subject, date, here) in [
            ("10", "v was", 10, " here"),
            ("11", "v may have been", 10, " here"),
            ("20", "What v points to was", 20, ""),
        ] {
            let line = marks(&d, "line").find(|&n| at(n, row, name)).unwrap();
            assert_eq!(line.attribute("data-tooltip-text").unwrap(), format!(
                "{subject} borrowed mutably once push’s arguments were ready, on L{date}, so you can’t use {name}{here}."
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
            .contains(&format!("reassigned on L{target}")));
        let cap = details(lost);
        assert_eq!(cap["pieces"][3][0][0], target);
        // The single arrow is dated at the value. No part of
        // old's line from there to the close can give an answer.
        let dot = marks(&d, "dot")
            .find(|m| {
                m.attribute("data-rv-label") == Some(slot)
                    && m.attribute("data-rv-line") == Some(transfer.to_string().as_str())
                    && m.attribute("data-rv-drop") == Some("true")
            })
            .unwrap();
        assert_eq!(
            dot.attribute("data-tooltip-text"),
            Some(if slot == "book" {
                "The String that book owned is dropped here. a moves into book."
            } else {
                "The old value of book is dropped. Then the result of title moves into book through p."
            })
        );
        let y = center(dot);
        let z = ends(lost).0;
        // The release of p takes a second track after the drop.
        // No new row starts between them.
        assert_eq!(last[transfer] > y, slot == "p");
        assert!(last[transfer] < z);
        let stroke = marks(&d, "rail")
            .chain(marks(&d, "connector"))
            .find(|m| {
                m.attribute("data-rv-var") == lost.attribute("data-rv-var")
                    && m.attribute("data-rv-ways") == lost.attribute("data-rv-ways")
                    && ends(*m) == (y, z)
            })
            .unwrap();
        assert_eq!(stroke.attribute("opacity"), Some("0.32"));
        assert!(!stroke.has_attribute("data-rv-state"));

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
                "n may have been reassigned on L27, so you can’t use copy here."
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
fn the_larger_rules_for_pointers_do_not_spread_to_choices() {
    let page = draw("36/separate_functions");
    let items = page["inventory"].as_array().unwrap();
    assert_eq!(items.len(), 8);
    for item in items {
        let name = item["name"].as_str().unwrap();
        assert_eq!(
            item["drawn"],
            matches!(name, "add" | "call" | "pointer"),
            "{name}"
        );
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
