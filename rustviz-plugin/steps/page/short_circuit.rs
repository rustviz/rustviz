use super::*;

#[test]
fn a_silent_calculation_needs_no_fork_but_a_short_borrow_does() {
    let page = draw("80/first_steps");
    assert!(page.get("notes").is_none());
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let legs: Vec<_> = marks(&doc, "leg")
        .map(|n| {
            (
                n.attribute("data-rv-ways").unwrap(),
                n.attribute("data-tooltip-text").unwrap(),
                details(n)["pieces"][0].clone(),
            )
        })
        .collect();
    assert_eq!(
        legs,
        [
            ("3", "The right side of &&.", json!([[4, 16, 30]])),
            (
                "4",
                "The right side of && is skipped.",
                json!([[4, 13, 15]])
            ),
            ("1", "The if block.", json!([[4, 31, 32]])),
            ("6", "The else branch.", json!([[6, 6, 10]])),
            ("1", "The if block.", json!([[4, 31, 32]])),
            ("6", "The else branch.", json!([[6, 6, 10]])),
            ("1", "The right side of &&.", json!([[12, 18, 25]])),
            (
                "2",
                "The right side of && is skipped.",
                json!([[12, 15, 17]])
            ),
        ]
    );
    let exit = marks(&doc, "dot").find(|&n| at(n, "15", "s")).unwrap();
    assert_eq!(exit.attribute("data-rv-drop"), Some("may"));
    assert_eq!(exit.attribute("data-rv-drop-ways"), Some("2"));
    assert!(marks(&doc, "line").any(|n| n.attribute("data-tooltip-text")
        == Some("s may have moved on L12, so you can’t use s.")));
}

#[test]
fn a_question_in_an_empty_block_has_a_support_of_its_own() {
    let page = draw("80/lines");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(
        marks(&doc, "leg").any(|n| n.attribute("data-rv-line") == Some("40")
            && n.attribute("data-tooltip-text") == Some("The right side of || is skipped."))
    );
    let write = marks(&doc, "dot").find(|&n| at(n, "22", "s")).unwrap();
    assert_eq!(write.attribute("data-rv-ways"), Some("5"));
    assert_eq!(write.attribute("data-rv-drop-ways"), Some("4"));
    for example in ["80/ways", "80/positions", "80/borrow_ends", "80/no_use"] {
        assert!(draw(example).get("notes").is_none(), "{example}");
    }
}

#[test]
fn show_an_earlier_input_if_its_slot_can_change_before_delivery() {
    let page = draw("80/input_dates");
    assert!(page.get("notes").is_none());
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let reads: Vec<_> = marks(&doc, "dot")
        .filter(|m| {
            m.attribute("data-tooltip-text")
                .unwrap()
                .ends_with(" is read here.")
        })
        .map(|m| {
            (
                m.attribute("data-rv-line").unwrap(),
                m.attribute("data-rv-label").unwrap(),
                m.attribute("data-rv-ways").unwrap(),
            )
        })
        .collect();
    // At 25 only one of the visits to n overwrites it. On both it
    // is the old value which entered the first argument.
    assert_eq!(
        reads,
        [
            ("13", "b", "1"),
            ("17", "a", "3"),
            ("21", "b", "7"),
            ("25", "n", "3"),
            ("29", "b", "1")
        ]
    );
}

#[test]
fn a_saved_parameter_a_literal_and_a_possible_last_read() {
    for file in ["82/first_argument", "82/page_numbers"] {
        assert!(draw(file).get("notes").is_none());
    }
    let page = draw("82/record_score");
    assert!(page.get("notes").is_none());
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let earlier: Vec<_> = marks(&doc, "dot")
        .filter(|&n| at(n, "11", "n"))
        .map(|n| {
            (
                n.attribute("data-rv-ways").unwrap(),
                n.attribute("data-tooltip-text").unwrap(),
            )
        })
        .collect();
    assert_eq!(
        earlier.iter().map(|x| x.0).collect::<Vec<_>>(),
        ["3", "1", "2", "3"]
    );
    assert!(earlier[0]
        .1
        .contains("this immutable borrow ends before record uses its mutable borrow"));
    assert!(earlier[1].1.starts_with("good has returned"));
    assert!(earlier[2].1.starts_with("score isn’t used any more"));
    let lost: Vec<_> = marks(&doc, "dot")
        .filter(|&n| at(n, "45", "page"))
        .filter_map(|n| {
            n.attribute("data-tooltip-text")
                .filter(|w| w.starts_with("page is reassigned"))
        })
        .collect();
    assert_eq!(
        lost,
        [
            "page is reassigned, so the immutable borrow made for score no longer restricts page.",
            "page is reassigned, so the mutable borrow on L44 no longer restricts page.",
        ]
    );
    assert!(marks(&doc, "line").any(|n| at(n, "47", "score")
        && n.attribute("data-rv-ways") == Some("3")
        && n.attribute("data-tooltip-text")
            .is_some_and(|w| w.ends_with("so you can’t use score."))));
}

#[test]
fn a_conflict_at_a_call_can_need_a_date_of_its_own() {
    let page = draw("82/later_reader");
    assert!(page.get("notes").is_none());
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let starts = marks(&doc, "fn")
        .filter(|n| n.attribute("data-tooltip-text") == Some("The call to record starts here."))
        .map(|n| {
            (
                n.attribute("data-rv-line").unwrap(),
                n.attribute("data-rv-ways"),
                details(n)["pieces"].clone(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        starts,
        [
            ("16", Some("3"), json!([[[12, 4, 10]], [[12, 11, 15]]])),
            ("26", Some("3"), json!([[[22, 4, 10]], [[22, 11, 15]]])),
            ("37", None, json!([[[33, 4, 10]], [[33, 11, 15]]])),
        ]
    );
    assert!(marks(&doc,"line").any(|n| at(n,"26","saved")
        && n.attribute("data-rv-ways")==Some("3")
        && n.attribute("data-tooltip-text")==Some("What page points to was checked for a mutable borrow when record started on L26, so you can’t use saved until you assign it a new value.")));
}

#[test]
fn two_borrows_of_the_same_book_can_lose_their_later_use_together() {
    let page = draw("84/chosen_title");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let line = marks(&doc, "line").find(|n| at(*n, "34", "title")).unwrap();
    let word = details(line);
    assert_eq!(line.attribute("data-tooltip-text"), Some("a was borrowed mutably on L33 and b on L34, so you can’t use title until you assign it a new value."));
    assert_eq!(
        word["pieces"],
        json!([
            [[26, 12, 17]],
            [[25, 64, 65]],
            [[28, 24, 25]],
            [[34, 6, 10]],
            [[28, 28, 29]],
            [[25, 49, 50]],
            [[26, 28, 29]],
            [[33, 6, 10]]
        ])
    );
    assert_eq!(
        word["items"][0]["pieces"],
        json!([1, 2, 3, 4, 2, 5, 4, 6, 7, 8])
    );
}

#[test]
fn only_the_chosen_number_supplies_the_first_element() {
    let page = draw("84/choosing_scores");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let inputs: Vec<_> = marks(&doc, "build")
        .filter(|m| m.attribute("data-rv-line") == Some("73"))
        .map(|m| {
            (
                m.attribute("data-rv-ways").unwrap(),
                m.attribute("data-tooltip-text").unwrap(),
                details(m)["pieces"].clone(),
            )
        })
        .collect();
    let gives = "This value goes into ◇1, a new Vec<i32> (element 0).";
    assert_eq!(
        inputs,
        [
            ("1", gives, json!([[[73, 20, 21]], [[73, 4, 8]]])),
            ("2", gives, json!([[[73, 31, 32]], [[73, 4, 8]]])),
            (
                "3",
                "◇1 is complete. It moves to the caller. ◇1 is a Vec<i32> with 2 elements.",
                json!([[[73, 4, 8]]])
            ),
        ]
    );
}

#[test]
fn only_an_array_already_being_prepared_keeps_blue_borrowed() {
    let page = draw("84/getting_ready");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let during = |row| marks(&doc, "line").find(|&n| at(n, row, "blue")).unwrap();
    let array = during("5");
    assert_eq!(array.attribute("data-rv-ways"), Some("1"));
    assert_eq!(array.attribute("data-tooltip-text"), Some("◇1 keeps blue borrowed immutably. This borrow ends on L10. While it’s borrowed, you can only read blue or borrow it immutably."));
    assert_eq!(
        details(array)["pieces"],
        json!([[[2, 36, 40]], [[5, 15, 19]], [[10, 4, 12]]])
    );
    for row in ["15", "25"] {
        assert_eq!(
            during(row).attribute("data-tooltip-text"),
            Some("blue owns a String.")
        );
    }
}
