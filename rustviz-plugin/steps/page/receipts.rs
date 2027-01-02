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
        Some("best is an immutable reference to b or a.")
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
