use super::*;

#[test]
fn a_change_to_best_is_neither_a_last_use_of_the_name_nor_a_determinate_new_address() {
    let page = draw("68/longer");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let end = marks(&d, "arrow").find(|&n| at(n, "3", "best")).unwrap();
    assert_eq!(end.attribute("data-rv-ways"), Some("1"));
    assert_eq!(end.attribute("data-tooltip-text"),Some("In this branch, best isn’t used again before it gets a new value on L4, so this immutable borrow of a ends here."));
    let info = details(end);
    assert!(info["pieces"]
        .as_array()
        .unwrap()
        .contains(&json!([[4, 8, 12]])));
    assert!(info["pieces"]
        .as_array()
        .unwrap()
        .contains(&json!([[6, 9, 13]])));
    let after = marks(&d, "line").find(|&n| at(n, "5", "best")).unwrap();
    assert_eq!(after.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        after.attribute("data-tooltip-text"),
        Some("best is an immutable reference to a or b.")
    );
    let arrows = marks(&d, "arrow")
        .filter(|&n| at(n, "6", "read"))
        .collect::<Vec<_>>();
    assert_eq!(arrows.len(), 2);
    for (arm, owner) in [("1", "b"), ("2", "a")] {
        let n = arrows
            .iter()
            .find(|n| n.attribute("data-rv-ways") == Some(arm))
            .unwrap();
        assert_eq!(
            n.attribute("data-tooltip-text").unwrap(),
            format!("read has returned, so this immutable borrow of {owner} ends here.")
        );
    }
}

#[test]
fn the_same_method_can_have_two_or_three_written_inputs() {
    let page = draw("106/method_inputs");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, owner, columns) in [
        ("11", "a", [(11, "for argument 1"), (15, "for argument 2")]),
        ("12", "a", [(16, "for argument 2"), (20, "for argument 3")]),
        (
            "13",
            "g",
            [(4, "as its receiver"), (11, "for its argument")],
        ),
        ("14", "g", [(12, "for argument 1"), (16, "for argument 2")]),
    ] {
        let mut seen = BTreeSet::new();
        for n in marks(&d, "arrow").filter(|&n| at(n, row, owner)) {
            let start = details(n)["pieces"][0][0][1].as_u64().unwrap();
            let (_, phrase) = columns.iter().find(|p| p.0 == start).unwrap();
            let text = n.attribute("data-tooltip-text").unwrap();
            assert!(
                text.ends_with(&format!(" {phrase} until it returns.")),
                "{text}"
            );
            assert!(seen.insert(start));
        }
        assert_eq!(seen.len(), 2);
    }
    for (row, positions) in [
        ("20", [(10, "argument 1"), (13, "argument 2")]),
        ("27", [(15, "the argument"), (15, "the argument")]),
    ] {
        let mut ends = vec![];
        for dot in marks(&d, "dot").filter(|&n| at(n, row, "a")) {
            let d = details(dot);
            let text = dot.attribute("data-tooltip-text").unwrap();
            let phrase = text
                .split_once(" used for ")
                .unwrap()
                .1
                .strip_suffix(" ends here.")
                .unwrap();
            ends.push((d["pieces"][2][0][1].as_u64().unwrap(), phrase));
        }
        ends.sort_unstable();
        assert_eq!(ends, positions);
    }
}

#[test]
fn two_borrows_on_one_line_can_supply_different_arguments() {
    let page = draw("69/two_inputs");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, starts, ends) in [
        ("5", [13, 25], [8, 11]),
        // p is declared first, but q is passed first.
        ("11", [29, 17], [12, 15]),
        ("13", [13, 17], [13, 17]),
    ] {
        let mut seen = vec![];
        for dot in marks(&d, "dot").filter(|&m| at(m, row, "a")) {
            let links = &details(dot)["pieces"];
            let (issue, input) = if row == "13" { (0, 0) } else { (1, 2) };
            let start = links[issue][0][1].as_u64().unwrap();
            let i = starts.iter().position(|&s| s == start).unwrap();
            assert_eq!(links[input][0][1], ends[i]);
            let text = dot.attribute("data-tooltip-text").unwrap();
            assert!(
                text.contains(&format!(" for argument {} ", i + 1)),
                "{text}"
            );
            seen.push(i);
        }
        seen.sort_unstable();
        assert_eq!(seen, [0, 1]);
    }
    for (row, numbers) in [
        ("47", ["argument 1", "argument 2"]),
        ("52", ["arguments 1 and 4", "arguments 2 and 3"]),
        ("53", ["argument 1", "argument 2"]),
    ] {
        let texts = marks(&d, "dot")
            .filter(|&m| at(m, row, "a"))
            .map(|m| m.attribute("data-tooltip-text").unwrap())
            .collect::<Vec<_>>();
        for number in numbers {
            assert_eq!(
                texts.iter().filter(|s| s.contains(number)).count(),
                1,
                "L{row} {texts:?}"
            );
        }
    }
    // Two arguments can carry one address. Two loans can
    // also exchange positions on different visits.
    for (row, count) in [("20", 1), ("35", 2)] {
        let mut ends = 0;
        for dot in marks(&d, "dot").filter(|&m| at(m, row, "a")) {
            let text = dot.attribute("data-tooltip-text").unwrap();
            assert!(!text.contains(" for argument "), "{text}");
            ends += 1;
        }
        assert_eq!(ends, count);
    }
}

#[test]
fn the_returns_from_formatting_identify_the_names_used() {
    let page = draw("69/same_return");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, names) in [
        ("3", ["p", "q"]),
        ("10", ["p and r", "q"]),
        ("12", ["p", "q"]),
    ] {
        let texts = marks(&d, "dot")
            .filter(|&m| at(m, row, "a"))
            .map(|m| m.attribute("data-tooltip-text").unwrap())
            .collect::<Vec<_>>();
        for name in names {
            let part = format!("used to format {name} ends here");
            assert_eq!(
                texts.iter().filter(|s| s.contains(&part)).count(),
                1,
                "{row} {texts:?}"
            );
        }
    }
}

#[test]
fn a_promise_identifies_the_next_receipt_even_when_the_operand_is_earlier() {
    let page = draw("69/later_receipt");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (date, target, sender, source) in [
        ("3", 4, "b", "5"),
        ("13", 14, "b", "15"),
        ("23", 24, "q", "25"),
        ("34", 35, "q", "36"),
    ] {
        let receipt = target + 2;
        let end = marks(&d, "arrow")
            .find(|&m| at(m, date, "p") && m.attribute("data-rv-event") == Some("end_borrow"))
            .unwrap();
        assert!(end
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(&format!("before it gets a new value on L{receipt}, so ")));
        let links = details(end);
        assert_eq!(
            links["pieces"].as_array().unwrap().last().unwrap()[0][0],
            target
        );
        let sent = marks(&d, "dot").find(|&m| at(m, source, sender)).unwrap();
        let got = marks(&d, "dot")
            .find(|&m| at(m, &receipt.to_string(), "p"))
            .unwrap();
        assert_eq!(
            sent.attribute("data-rv-ways"),
            got.attribute("data-rv-ways")
        );
        assert_eq!(details(sent)["pieces"], details(got)["pieces"]);
        assert_ne!(
            details(sent)["items"][0]["fact"],
            details(got)["items"][0]["fact"]
        );
    }
}

#[test]
fn a_temporary_restriction_can_lift_without_any_further_assignment() {
    let page = draw("68/changed_base");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let line = |row| {
        marks(&d, "line")
            .find(|&n| at(n, row, "p"))
            .unwrap()
            .attribute("data-tooltip-text")
            .unwrap()
    };
    for active in [line("3"), line("14")] {
        assert!(active.ends_with(
            "You can reassign p, but you can’t move it or read or write through it here."
        ));
        assert!(!active.contains("until you assign it a new value"));
    }
    assert!(line("14").contains("What p points to may be borrowed mutably by q."));
    for free in [line("4"), line("15")] {
        assert!(free.ends_with("You can read or write through p."));
    }
    let reset = marks(&d, "dot")
        .find(|&n| {
            at(n, "13", "p")
                && n.attribute("data-tooltip-text")
                    == Some(
                        "p is reassigned, so the mutable borrow made for q no longer restricts p.",
                    )
        })
        .unwrap();
    assert_eq!(reset.attribute("data-rv-ways"), Some("1"));
    assert_eq!(
        details(reset)["pieces"],
        json!([[[13, 8, 9]], [[11, 18, 19]], [[10, 12, 13]], [[11, 8, 9]]])
    );
    let page = draw("68/renewed");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let loss = marks(&d, "line").find(|&n| at(n, "20", "p")).unwrap();
    assert!(loss
        .attribute("data-tooltip-text")
        .unwrap()
        .ends_with("so you can’t use p until you assign it a new value."));
}

#[test]
fn a_local_can_need_the_lifetime_of_the_caller() {
    let page = draw("68/caller_lifetime");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, offer) in [("3", false), ("11", true), ("22", false)] {
        let at_q = marks(&d, "line").find(|&n| at(n, row, "q")).unwrap();
        let text = at_q.attribute("data-tooltip-text").unwrap();
        assert_eq!(text.contains("You can reassign q"), offer);
        let advice = if offer {
            "You can reassign q, but you can’t move it or read or write through it here."
        } else {
            "You can’t move q or read or write through it here."
        };
        assert!(text.ends_with(advice), "{row} {text}");
    }
}

#[test]
fn the_extension_refers_to_the_conflicting_use_even_on_a_straight_line() {
    let page = draw("68/two_intervals");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (line, from, conflict) in [("15", 4, 13), ("24", 20, 24)] {
        let n = marks(&d, "line").find(|&n| at(n, line, "p")).unwrap();
        let expected = if line == "15" {
            "a may have been reassigned on L13. Using p would make the immutable borrow of a on L4 conflict with that, so you can’t use p here. You can reassign p."
        } else {
            "Using p would make the immutable borrow of a on L20 conflict with the assignment on L24, so you can’t use p here. You can reassign p."
        };
        assert!(n
            .attribute("data-tooltip-text")
            .unwrap()
            .ends_with(expected));
        let fields = details(n);
        for position in [from, conflict] {
            assert!(fields["pieces"]
                .as_array()
                .unwrap()
                .iter()
                .any(|site| site[0][0] == position));
        }
    }
}

#[test]
fn conjuncts_need_the_same_visits_and_the_number_of_names_is_not_a_loan_count() {
    let page = draw("68/separate_needs");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, ways, expected) in [
        ("3", "3", "a may be borrowed immutably by p and q. This borrow ends on L4. While it’s borrowed, you can only read a or borrow it immutably."),
        ("16", "3", "a may be borrowed immutably by p. a may be borrowed immutably by q. Any such borrow ends on L17. While it’s borrowed, you can only read a or borrow it immutably."),
        ("22", "f", "a may be borrowed immutably by p. a may be borrowed immutably by q. The last of these borrows ends on L23. While it’s borrowed, you can only read a or borrow it immutably."),
        ("30", "3", "a may still be borrowed mutably through p and q, so you can’t use a here. This borrow ends on L32."),
        ("39", "3", "a may still be borrowed immutably for p and q. push has reserved a mutable borrow of a. The last of these borrows ends on L42. Until push begins, you can only read a or borrow it immutably."),
    ] {
        let m=marks(&d,"line").find(|&n| at(n,row,"a")).unwrap();
        assert_eq!(m.attribute("data-rv-ways"), Some(ways));
        assert_eq!(m.attribute("data-tooltip-text"),Some(expected),"{row}");
    }
}

#[test]
fn distinguish_the_reference_from_the_borrow_required_by_its_type() {
    let page = draw("68/changed_base");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, name, aux, prep) in [
        ("11", "a", "is still", "through"),
        ("13", "a", "is still", "for"),
        ("14", "a", "is still", "for"),
        ("14", "b", "may still be", "for"),
    ] {
        let m = marks(&d, "line").find(|&n| at(n, row, name)).unwrap();
        assert_eq!(m.attribute("data-tooltip-text").unwrap(),format!("{name} {aux} borrowed mutably {prep} p and q, so you can’t use {name} here. This borrow ends on L16."));
    }
}

#[test]
fn one_certain_date_can_cover_several_names_and_still_owes_all_the_links() {
    let page = draw("68/same_line");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let answer = |line, s| marks(&d, "line").find(|&m| at(m, line, s)).unwrap();
    let lost = answer("8", "score");
    assert_eq!(
        lost.attribute("data-tooltip-text"),
        Some("red and blue were borrowed immutably on L8, so you can’t use score.")
    );
    let info = details(lost);
    for token in [json!([[8, 15, 18]]), json!([[8, 21, 25]])] {
        let i = info["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v == &token)
            .unwrap();
        assert!(info["items"][0]["pieces"]
            .as_array()
            .unwrap()
            .contains(&json!(i + 1)));
    }
    assert_eq!(
        answer("6", "score").attribute("data-tooltip-text"),
        Some("score is a mutable reference to red or blue. You can read or write through score.")
    );
    assert_eq!(
        answer("18", "p").attribute("data-tooltip-text"),
        Some("old, new, and extra were borrowed immutably on L18, so you can’t use p.")
    );
    assert_eq!(
        answer("24","p").attribute("data-tooltip-text"),
        Some("a may have been borrowed immutably on L24, or b may have been borrowed immutably on L24, so you can’t use p.")
    );
    let end = marks(&d, "dot").find(|&m| at(m, "32", "p")).unwrap();
    assert!(end
        .attribute("data-tooltip-text")
        .unwrap()
        .contains("left or right stays borrowed"));
}

#[test]
fn one_reservation_links_every_entrance_and_read_inside_the_argument() {
    let page = draw("111/push_after_choice");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (line, ends) in [
        ("5", json!([[[5, 16, 17]], [[8, 9, 10]]])),
        ("15", json!([[[15, 19, 20]], [[15, 31, 32]]])),
        ("20", json!([[[21, 19, 20]], [[22, 8, 9]]])),
        ("28", json!([[[29, 13, 14]], [[29, 27, 28]], [[30, 6, 10]]])),
        (
            "38",
            json!([
                [[38, 31, 32]],
                [[38, 21, 26]],
                [[38, 34, 38]],
                [[38, 43, 44]]
            ]),
        ),
        ("44", json!([[[44, 16, 17]], [[44, 30, 31]]])),
        ("49", json!([[[50, 14, 15]], [[52, 6, 10]]])),
    ] {
        let mut reservations = marks(&d, "arrow")
            .filter(|&m| at(m, line, "c") && m.attribute("data-rv-event") == Some("borrow"));
        let arrow = reservations.next().unwrap();
        assert!(reservations.next().is_none());
        let text = arrow.attribute("data-tooltip-text").unwrap();
        let readers = match line {
            "15" => "p and q borrow c, because this immutable borrow ends",
            "38" => "p and q borrow c, because both immutable borrows end",
            _ => "p borrows c, because this immutable borrow ends",
        };
        assert!(text.contains(readers), "{text}");
        let dot = marks(&d, "dot")
            .find(|&m| at(m, line, "c") && m.attribute("data-tooltip-text") == Some(text))
            .unwrap();
        let info = details(arrow);
        assert_eq!(details(dot), info);
        let pieces = info["pieces"].as_array().unwrap();
        for end in ends.as_array().unwrap() {
            assert!(pieces.contains(end), "{line} {end}");
        }
        // The earlier load on L43 cannot delay activation.
        assert!(!pieces.contains(&json!([[43, 13, 14]])));
    }
}

#[test]
fn reservation_readers_are_conjoined_exactly_on_equal_supports() {
    let page = draw("68/reserving");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (line, why) in [
        (
            "5",
            "Rust still needs a for p, and may also need it for q. Any such borrow",
        ),
        ("11", "Rust may still need a for p and q. Any such borrow"),
        (
            "24",
            "Rust may still need a for p. Rust may still need a for q. Any such borrow",
        ),
        (
            "30",
            "Rust may still need a for p. Rust may still need a for q. Any such borrow",
        ),
        (
            "36",
            "Rust still needs a for p and q. Each immutable borrow",
        ),
    ] {
        let words = format!(
            "push reserves a mutable borrow of a. {why} ends before push uses its mutable borrow."
        );
        let arrow = marks(&d, "arrow")
            .find(|&m| at(m, line, "a") && m.attribute("data-rv-event") == Some("borrow"))
            .unwrap();
        let dot = marks(&d, "dot")
            .find(|&m| at(m, line, "a") && m.attribute("data-tooltip-text") == Some(&words))
            .unwrap();
        assert_eq!(details(dot), details(arrow));
        if line == "5" {
            let info = details(arrow);
            for token in [
                json!([[5, 11, 12]]),
                json!([[5, 21, 22]]),
                json!([[3, 13, 14]]),
                json!([[4, 20, 21]]),
            ] {
                assert!(info["pieces"].as_array().unwrap().contains(&token));
            }
        }
    }
}

#[test]
fn the_root_of_a_returned_pointer_and_the_name_receiving_it_can_have_different_ends() {
    let page = draw("79/after_slot");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let close = marks(&d, "dot").find(|&n| at(n, "18", "p")).unwrap();
    assert_eq!(close.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        close.attribute("data-tooltip-text"),
        Some("p goes out of scope. a stays borrowed for x and y.")
    );
    assert_eq!(
        details(close)["pieces"],
        json!([
            [[18, 4, 5]],
            [[11, 22, 23]],
            [[16, 19, 20]],
            [[17, 21, 22]],
            [[12, 8, 9]],
            [[13, 8, 9]],
            [[15, 26, 27]]
        ])
    );
    let after = marks(&d, "line").find(|&n| at(n, "18", "y")).unwrap();
    assert_eq!(
        after.attribute("data-tooltip-text"),
        Some("y is an immutable reborrow of the reference that slot returned, or an immutable reference to b.")
    );
    for (name, start) in [("a", 23), ("b", 45)] {
        let owner = marks(&d, "line").find(|&n| at(n, "26", name)).unwrap();
        assert!(owner
            .attribute("data-tooltip-text")
            .unwrap()
            .starts_with(&format!(
                "By slot’s signature, using p may keep {name} borrowed mutably,"
            )));
        assert_eq!(details(owner)["pieces"][2], json!([[26, start, start + 4]]));
    }
}

#[test]
fn both_the_copy_and_the_last_use_of_the_index_receiver_reach_the_closing_bracket() {
    let page = draw("79/copied_at_index");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let copied = marks(&d, "dot").find(|&n| at(n, "10", "number")).unwrap();
    assert_eq!(
        details(copied)["pieces"][0],
        json!([[8, 14, 15], [9, 12, 13], [10, 8, 9]])
    );
    let end = marks(&d, "dot").find(|&n| at(n, "10", "values")).unwrap();
    assert_eq!(
        end.attribute("data-tooltip-text"),
        Some("Rust has copied the element, so this immutable borrow of values ends here.")
    );
}

#[test]
fn the_debt_on_a_pointer_and_the_need_for_its_object_can_have_different_domains() {
    let page = draw("68/on_leaving");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let close = |line| marks(&d, "dot").find(|&n| at(n, line, "p")).unwrap();
    for (row, fact, why) in [
        (
            "9",
            json!({"StorageOn":[5,3,3]}),
            "a stays borrowed for x and y.",
        ),
        (
            "20",
            json!({"StorageAt":[5,1]}),
            "a stays borrowed for x and y.",
        ),
        (
            "36",
            json!({"StorageAt":[5,1]}),
            "a stays borrowed for x and y.",
        ),
        (
            "47",
            json!({"StorageAt":[5,1]}),
            "a or b stays borrowed, because x and y are still used.",
        ),
        (
            "58",
            json!({"StorageOn":[7,6,15]}),
            "a or b stays borrowed for x and y.",
        ),
        (
            "69",
            json!({"StorageAcross":[6,4,7,15]}),
            "a stays borrowed for x and y.",
        ),
        (
            "80",
            json!({"StorageOn":[5,3,3]}),
            "a stays borrowed for x and y.",
        ),
    ] {
        let end = close(row);
        assert_eq!(
            end.attribute("data-tooltip-text").unwrap(),
            format!("p goes out of scope. {why}")
        );
        let info = details(end);
        assert_eq!(info["items"].as_array().unwrap().len(), 2);
        assert_eq!(info["items"][1]["fact"], fact);
    }
    for (row, source) in [("9", 6), ("69", 66)] {
        let info = details(close(row));
        assert_eq!(info["items"][1]["pieces"], json!([2, 3, 4, 5, 6, 7]));
        // Include the original issue when a reason is present
        // without the corresponding reborrow through p.
        assert_eq!(info["pieces"][6], json!([[source, 21, 22]]));
    }
}

#[test]
fn each_extra_need_at_a_close_has_its_own_domains_and_sites() {
    let page = draw("68/closing");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let close = |line| marks(&d, "dot").find(|&n| at(n, line, "p")).unwrap();
    let end = close("76");
    assert_eq!(end.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        details(end)["items"],
        json!([
            {"text":"p goes out of scope.","fact":{"End":6},"pieces":[1]},
            {"text":"a or b stays borrowed, because x is still used.","fact":{"StorageAt":[6,1]},"pieces":[2,3,4,5]},
            {"text":"Rust may still need that value for left.","fact":{"StorageFor":[6,1]},"pieces":[2,6,7]},
            {"text":"Rust may still need that value for right.","fact":{"StorageFor":[6,2]},"pieces":[5,8,9]}
        ])
    );
    for (line, text) in [
        (
            "8",
            "a or b stays borrowed, because x is still used. Rust may still need that value for left.",
        ),
        (
            "26",
            "a or b stays borrowed, because x is still used. Rust may still need that value for outer.",
        ),
        ("41", "p may have pointed to a value still borrowed for x."),
        ("52", "What it pointed to stays borrowed, because x and y are still used."),
        ("65", "a stays borrowed, because x is still used."),
        (
            "91",
            "a or b stays borrowed, because x is still used. read still needs the reference.",
        ),
        ("106", "p may have pointed to a value still borrowed for left and x."),
    ] {
        assert_eq!(
            close(line).attribute("data-tooltip-text").unwrap(),
            format!("p goes out of scope. {text}")
        );
    }
    assert_eq!(
        details(close("91"))["items"][1]["fact"],
        json!({"StorageAt":[5,2]})
    );
    let incoming = details(close("52"));
    assert_eq!(incoming["items"][1]["pieces"], json!([2, 3, 4, 5, 6, 7]));
    assert_eq!(incoming["pieces"][1], json!([[45, 21, 22]]));
    assert_eq!(incoming["pieces"][6], json!([[45, 34, 35]]));
    let line = marks(&d, "line").find(|&n| at(n, "106", "a")).unwrap();
    assert!(line
        .attribute("data-tooltip-text")
        .unwrap()
        .starts_with("a is still borrowed mutably through left and x"));
}

#[test]
fn inspection_can_need_an_installation_at_the_close_without_a_later_written_use() {
    let page = draw("68/closing");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, name, text) in [
        ("115", "p", "a stays borrowed for x."),
        ("118", "q", "b stays borrowed."),
        ("127", "p", "a stays borrowed."),
        ("130", "q", "b stays borrowed."),
    ] {
        let close = marks(&d, "dot").find(|&n| at(n, row, name)).unwrap();
        let info = details(close);
        assert_eq!(info["items"][1]["text"], text);
        assert_eq!(
            info["pieces"].as_array().unwrap().len(),
            if row == "115" { 4 } else { 3 }
        );
    }
}

#[test]
fn an_entrance_can_need_the_outer_choice() {
    let page = draw("105/at_entry");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (line, keyword, local) in [
        (8, [10, 14], "In this branch, "),
        (22, [14, 18], "In this arm, "),
        (39, [12, 13], "In this branch, "),
        (48, [37, 41], ""),
    ] {
        let text =
            format!("{local}q isn’t used any more, so this immutable borrow of e ends here.");
        for (kind, label) in [("arrow", "q"), ("dot", "q"), ("dot", "e")] {
            let mut ends = marks(&d, kind).filter(|&m| {
                at(m, &line.to_string(), label) && m.attribute("data-rv-ways") == Some("2")
            });
            let end = ends.next().unwrap();
            assert!(ends.next().is_none());
            assert_eq!(end.attribute("data-tooltip-text"), Some(text.as_str()));
            assert_eq!(
                details(end)["pieces"][0],
                json!([[line, keyword[0], keyword[1]]])
            );
        }
    }
}

#[test]
fn competing_uses_belong_to_the_choice_whose_sibling_has_the_later_read() {
    let page = draw("68/competing");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    // The last argument on L31 still needs the write on L32.
    let input = marks(&d, "arrow").find(|&m| at(m, "31", "r")).unwrap();
    assert_eq!(input.attribute("data-rv-event"), Some("copy"));
    assert!(
        !marks(&d, "arrow").any(|n| n.attribute("data-rv-line") == Some("31")
            && n.attribute("data-rv-event") == Some("end_borrow"))
    );
    // Check each clause at its own point. In particular the use of
    // the next value is on the same branch in the first example.
    for (row, reason) in [
        ("3", "In this branch, p isn’t used any more"),
        ("4", "p isn’t used again before it gets a new value on L5"),
        ("6", "p isn’t used after L6"),
        ("14", "In this branch, p isn’t used any more"),
        ("15", "In this arm, p isn’t used after L15"),
        ("19", "p isn’t used after L19"),
        ("28", "In this branch, r isn’t used any more"),
        ("32", "r isn’t used after L32"),
        ("39", "p isn’t used after L39"),
    ] {
        let mut arrows = marks(&d, "arrow").filter(|n| {
            n.attribute("data-rv-line") == Some(row)
                && n.attribute("data-rv-event") == Some("end_borrow")
        });
        let mut count = 0;
        for n in &mut arrows {
            let message = n.attribute("data-tooltip-text").unwrap();
            assert!(
                message.starts_with(&format!("{reason}, so ")),
                "L{row} {message}"
            );
            count += 1;
        }
        assert_eq!(count, if row == "39" { 2 } else { 1 }, "L{row}");
    }
}

#[test]
fn a_missing_value_and_a_borrow_can_object_to_different_edits() {
    let page = draw("68/objections");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let line = |before: usize, name| {
        let start = (before - 1).to_string();
        let line = marks(&d, "line").find(|&n| at(n, &start, name)).unwrap();
        assert_eq!(details(line)["items"][0]["fact"]["Gap"][0], before);
        assert_eq!(line.attribute("data-rv-ways"), Some("7"));
        line.attribute("data-tooltip-text").unwrap()
    };
    assert_eq!(line(11,"book"),"book may have moved on L5, so you can’t use book. book may be borrowed immutably by r. This borrow ends on L11.");
    assert_eq!(line(30,"p"),"p may have no value yet or may have moved on L25, so you can’t use p until you assign it a new value. What p points to may be borrowed immutably by x. This borrow ends on L30.");
    assert_eq!(line(53,"p"),"p may have no value yet, so you can’t use p until you assign it a new value. What p points to may be borrowed immutably by x. What p points to may be borrowed mutably by y. Any such borrow ends on L53 or L54.");
    assert_eq!(line(54,"p"),"p may have no value yet, so you can’t use p until you assign it a new value. What p points to may be borrowed mutably by y. This borrow ends on L54.");
}

#[test]
fn a_call_can_be_an_alternative_to_a_local_or_to_another_call() {
    for (file, row, name, text, links) in [
        (
            "75/pass_on",
            "22",
            "q",
            "q is the immutable reference that view returned, or one to b.",
            json!([[[16, 8, 9]], [[15, 12, 16]], [[14, 22, 23]], [[15, 8, 9]]]),
        ),
        (
            "77/two_views_of_a_line",
            "8",
            "text",
            "text is the immutable reference that as_str returned, or the one that trim returned.",
            json!([[[4, 8, 12]], [[5, 13, 19]], [[7, 13, 17]]]),
        ),
    ] {
        let page = draw(file);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let line = marks(&doc, "line").find(|&n| at(n, row, name)).unwrap();
        assert_eq!(line.attribute("data-rv-ways"), Some("3"));
        assert_eq!(line.attribute("data-tooltip-text"), Some(text));
        assert_eq!(details(line)["pieces"], links);
    }
}

#[test]
fn the_example_qualifies_each_action_and_the_refusal_stays_absolute() {
    for (file, examples) in [
        ("69/first_kept",&[
            "b may have been borrowed immutably on L8. Using first would make that borrow conflict with the call on L11, so you can’t use first here.",
            "b may have been borrowed immutably on L19. b may have been borrowed mutably by the call on L23. Using first would make that borrow conflict with that call, so you can’t use first here.",
            "b may have been borrowed immutably on L32. Using first would make that borrow conflict with the call on L37, so you can’t use first here.",
        ][..]),
        ("68/several_ends",&[
            "What q points to may have been borrowed mutably on L11. Using q would conflict with that borrow, so you can’t use q here."
        ]),
        ("69/another_arm",&[
            "Using p here could also keep a borrowed in the other branch, where a is reassigned on L18. So you can’t use p here. You can reassign p.",
            "a may have been borrowed immutably on L25. Using r here could also keep that borrow alive in another arm, where a may move on L41. So you can’t use r here.",
            "Using r here would also keep a borrowed in the other branch, where a may be reassigned on L63. So you can’t use r here.",
        ]),
        ("67/the_other_arm",&[
            "a may be reassigned on L16. Using p would make the immutable borrow of a on L3 conflict with that",
            "Using p here would also keep a borrowed in the other branch, where a is reassigned on L16. So you can’t use p here.",
            "a may have been reassigned on L16. Using r would make the immutable borrow of a on L3 conflict with that",
        ]),
        ("69/which_borrow",&[
            "a may have been borrowed immutably on L4, so r may no longer be usable.",
            "a was borrowed immutably on L11, so r may no longer be usable.",
        ]),
    ] {
        let page = draw(file);
        let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        for wanted in examples {
            assert!(d.descendants().filter_map(|n| n.attribute("data-tooltip-text")).any(|s| s.contains(wanted)), "{file}: {wanted}");
        }
    }
}
