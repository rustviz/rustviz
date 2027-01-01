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
        assert!(n.attribute("data-tooltip-text").unwrap().contains(&format!("Using p would make the immutable borrow of a on L{from} conflict with the assignment on L{conflict}, so you can’t use p here. You can reassign p.")));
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
        Some("a may have been borrowed immutably on L24. b may have been borrowed immutably on L24, so you can’t use p.")
    );
    let end = marks(&d, "dot").find(|&m| at(m, "32", "p")).unwrap();
    assert!(end
        .attribute("data-tooltip-text")
        .unwrap()
        .contains("left or right stays borrowed"));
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
