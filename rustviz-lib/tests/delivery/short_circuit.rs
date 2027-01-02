//! Use the installed plugin and the public panels only. With
//! RV_ORACLE, compile the edits offered by every recovered line.
use super::*;

#[test]
fn short_circuit_expressions_reach_the_library() {
    macro_rules! lesson {
        ($path:literal, $count:literal) => {
            (
                $path.to_owned(),
                include_str!(concat!("../../../rustviz-plugin/steps/", $path, ".rs")).to_owned(),
                $count,
            )
        };
    }
    let files = [
        lesson!("80/first_steps", 5),
        lesson!("80/borrow_ends", 6),
        lesson!("80/lines", 7),
        lesson!("80/input_dates", 12),
        lesson!("80/no_use", 3),
        lesson!("80/patterns", 1),
        lesson!("80/positions", 12),
        lesson!("80/ways", 8),
        lesson!("81/book_title", 11),
        lesson!("81/temporary_string", 5),
        lesson!("81/ticket", 6),
        lesson!("81/which_end", 5),
        lesson!("82/first_argument", 5),
        lesson!("82/later_reader", 6),
        lesson!("82/page_numbers", 8),
        lesson!("82/record_score", 8),
        lesson!("84/the_last_page", 8),
        lesson!("84/first_title", 6),
        lesson!("84/storing_a_slice", 7),
        lesson!("84/written_in_macros", 4),
        lesson!("84/returning_a_book", 15),
        lesson!("84/reading_two_scores", 12),
        lesson!("84/looking_for_a_number", 16),
        lesson!("84/waiting_for_a_number", 16),
        lesson!("84/checking_two_titles", 15),
        lesson!("84/testing_the_condition", 36),
        lesson!("84/choosing_scores", 13),
        lesson!("84/choosing_the_ending", 10),
        lesson!("84/the_third_name", 12),
        lesson!("84/choosing_books", 8),
        lesson!("84/getting_ready", 6),
        lesson!("84/packing_supplies", 15),
        lesson!("84/score_sheet", 6),
        lesson!("84/chosen_title", 5),
        lesson!("84/printing_a_test", 14),
        lesson!("84/printing_calls", 18),
        lesson!("84/printing_sums", 13),
        lesson!("84/printing_constants", 20),
        lesson!("84/printing_a_title", 19),
        lesson!("84/printing_an_element", 13),
        lesson!("84/decisions_on_lists", 16),
        lesson!("84/choosing_a_title", 10),
        lesson!("84/labels_on_books", 8),
        lesson!("84/reading_a_score", 7),
        lesson!("84/first_seat", 16),
        lesson!("84/choosing_a_seat", 4),
        lesson!("84/two_checks", 6),
        lesson!("84/copy_the_title", 4),
        lesson!("84/serving_tea", 26),
        lesson!("84/the_heading", 3),
        lesson!("84/switching_shelves", 15),
        lesson!("84/comparing_scores", 11),
        lesson!("84/sharing_a_row", 20),
        lesson!("84/rows_of_seats", 19),
        lesson!("84/reading_the_row", 8),
        lesson!("84/the_number_in_a_row", 17),
        lesson!("84/reading_a_seat", 13),
        lesson!("84/reading_a_price", 23),
        lesson!("84/two_result_types", 2),
        lesson!("84/checking_a_ticket", 19),
        lesson!("84/another_title", 27),
        lesson!("84/looking_at_a_title", 20),
        lesson!("84/searching_for_a_word", 20),
        lesson!("84/a_search_pattern", 13),
        lesson!("84/reading_a_word", 18),
        lesson!("84/passing_a_title", 9),
        lesson!("84/reading_a_slice", 12),
        lesson!("84/last_lookup", 9),
        lesson!("84/books_in_use", 11),
        lesson!("84/scores_and_titles", 2),
        lesson!("84/two_shelves", 5),
        lesson!("84/annotated_title", 5),
        lesson!("20/a_choice_of_titles", 3),
        lesson!("84/shelving_books", 10),
        lesson!("84/choosing_lists", 7),
        lesson!("84/inspect_lists", 5),
        lesson!("84/a_temporary_shelf", 3),
        lesson!("84/storing_lists", 10),
        lesson!("84/setting_the_table", 4),
        lesson!("84/who_lends_a_number", 4),
        lesson!("84/replacing_a_receiver", 4),
    ];
    common::run("short circuit", &files, "RV_JOBS", |path, &count, rv, r| {
        assert_eq!(r.drawn, count, "{path}");
        assert_eq!(r.author, 0);
        if path == "84/written_in_macros" {
            assert_eq!(r.bodies, 5);
            let inventory = rv.inventory();
            assert!(inventory.iter().take(2).all(|f| f.drawn));
            assert!(inventory[3].notice.is_some());
            let panel = rv.timeline_panel_string();
            assert!(panel.contains("This value goes into ◇1, a new Vec&lt;i32&gt; (element 0)."));
            assert!(panel.contains(
                "This value goes into vec! for ◇1, a new Vec&lt;i32&gt; (value to repeat)."
            ));
            assert!(inventory[2].drawn);
            assert!(panel.contains("title moves into drop."));
            assert!(inventory[4].notice.is_none());
        } else if path == "84/replacing_a_receiver" {
            assert_eq!(r.bodies, 5);
            let entries = rv.inventory();
            assert!(entries[..4].iter().all(|f| f.notice.is_none()));
            assert_eq!(entries[4].notice, Some(rustviz_lib::Notice::IndexChoice));
        } else if path == "80/patterns" {
            assert_eq!(r.bodies, 3);
            assert_eq!(
                rv.inventory()
                    .iter()
                    .filter_map(|f| f.notice)
                    .collect::<Vec<_>>(),
                [rustviz_lib::Notice::PatternBinding; 2]
            );
        } else {
            assert_eq!(r.bodies, count);
            assert!(rv.notes().is_empty());
        }
        match path {
            "84/testing_the_condition" => {
                let panel = rv.timeline_panel_string();
                assert!(panel.contains("ticket may have moved on L150, so you can’t use ticket."));
                assert!(panel.contains("check is assigned a unit value."));
                assert!(gap(r, "stamp", 27));
                assert!(!gap(r, "ticket", 27));
                assert!(!gap(r, "ticket", 150));
                for (row, exclusive) in [(155, false), (156, true)] {
                    assert_eq!(
                        r.gaps
                            .iter()
                            .find(|g| g.row == row && g.name == "title")
                            .unwrap()
                            .exclusive,
                        exclusive,
                    );
                }
                assert!(r
                    .gaps
                    .iter()
                    .any(|g| g.row == 85 && g.name == "b" && g.inline.is_some()));
            }
            "84/checking_two_titles" => {
                let panel = rv.timeline_panel_string();
                assert!(panel.contains("assert_eq! borrows title immutably until it returns."));
                assert!(panel.contains("clear borrows title mutably until it returns."));
                assert!(panel.contains("assert_ne! borrows name immutably until it returns."));
            }
            "84/looking_for_a_number" => {
                let panel = rv.timeline_panel_string();
                assert!(panel.contains(
                    "What answer points to (a constant or score) is copied to the caller."
                ));
                assert!(panel.contains("score is assigned an immutable reference to a constant."));
                assert!(!panel.contains("a string literal"));
            }
            "84/printing_a_title" => {
                let text = rv.timeline_panel_string();
                assert!(text.contains("The immutable reference that first returns is passed to println!. Using it keeps red borrowed."));
                assert!(text.contains("The immutable reference that either returns is passed to println!. Using it keeps red and blue borrowed."));
            }
            "84/choosing_the_ending" => {
                // In += the reservation still permits shared reads.
                for row in [9, 11] {
                    let place = r
                        .gaps
                        .iter()
                        .find(|g| g.name == "msg" && g.row == row)
                        .unwrap();
                    assert!(place.full);
                    assert!(!place.exclusive);
                }
                assert!(gap(r, "msg", 13));
                // By the time Rust reaches the choice in +, msg has moved.
                for row in [18, 20] {
                    assert!(!gap(r, "msg", row));
                }
            }
            "84/the_third_name" => {
                let text = rv.timeline_panel_string();
                assert!(text.contains("The immutable reference from pick goes into ◇1, a new Vec&lt;&amp;String&gt; (element 0). Using it keeps blue borrowed and may also keep red borrowed."));
                assert!(text.contains("The immutable reference from first goes into ◇1, a new Vec&lt;&amp;String&gt; (element 0). Using it keeps blue or red borrowed."));
            }
            "84/getting_ready" => {
                // Rows 5, 15 and 25 are the same edit in the first
                // arm. Only the first array is already being built.
                let borrowed = |row| {
                    r.gaps
                        .iter()
                        .find(|g| g.name == "blue" && g.row == row)
                        .unwrap()
                        .borrowed_immutably
                };
                assert!(borrowed(5));
                assert!(!borrowed(15));
                assert!(!borrowed(25));
                for row in [9, 19, 29] {
                    assert!(borrowed(row));
                    assert!(!borrowed(row + 1));
                }
            }
            "84/storing_a_slice" => {
                let text = rv.timeline_panel_string();
                assert!(text.contains("result is passed to push, so this borrow ends on L4."));
                assert!(text.contains("Rust borrows name immutably through name[..] for insert. This borrow ends on L11."));
                assert!(text.contains("An immutable reference to name[..] is passed to insert. Using it keeps name borrowed."));
            }
            "80/first_steps" => {
                assert!(!gap(r, "s", 12));
                assert!(gap(r, "ok", 12));
                let page = rv.timeline_panel_string();
                assert!(page.contains("s may have moved on L12, so you can’t use s."));
                assert!(page.contains("data-rv-drop-ways=\"2\""));
            }
            "80/lines" => {
                assert!(!gap(r, "s", 12));
                assert!(gap(r, "s", 14));
                assert!(!r
                    .gaps
                    .iter()
                    .any(|g| matches!(g.row, 10 | 11 | 19 | 20 | 33 | 46 | 47)));
            }
            "84/reading_a_score" | "84/first_seat" | "84/choosing_a_seat" => {
                let text = rv.timeline_panel_string();
                assert!(text.contains("Rust has copied the element, so this immutable borrow"));
                assert!(!text.contains("data-tooltip-text=\"Index::index"));
                if path == "84/first_seat" {
                    assert!(text.contains("Rust copies the value of seats[seats[last]]."));
                    assert!(text.contains(
                        "this immutable borrow of seats ends here, but seats is still borrowed."
                    ));
                }
            }
            "84/another_title" => {
                let permission = |name, row| {
                    r.gaps
                        .iter()
                        .find(|g| g.name == name && g.row == row)
                        .unwrap()
                        .exclusive
                };
                for name in ["a", "b", "c"] {
                    assert!(!permission(name, 60));
                }
                assert!(permission("books", 60));
                assert!(permission("a", 69));
                assert!(permission("b", 69));
            }
            "84/looking_at_a_title" => {
                let text = rv.timeline_panel_string();
                assert!(text.contains("to take a slice of books[0] for contains."));
                assert!(text.contains("through names[0] for to_string."));
                assert!(text.contains("push reserves a mutable borrow of names."));
            }
            "84/copy_the_title" => {
                let text = rv.timeline_panel_string();
                assert!(text.contains("books[0] copies a reference out of books into title."));
                assert!(text.contains("red and blue stay borrowed while title is used."));
                assert!(!text.contains("title is an immutable reference to books."));
                assert!(!text.split("data-tooltip-text=\"").skip(1).any(|s| s
                    .split('"')
                    .next()
                    .unwrap()
                    .contains("Index::index")));
            }
            "84/a_temporary_shelf" => {
                assert!(gap(r, "books", 4));
                assert!(!gap(r, "books", 9));
                assert!(rv
                    .timeline_panel_string()
                    .contains("title may have gone out of scope on L9, so you can’t use books"));
            }
            "84/setting_the_table" => {
                for name in ["red", "blue"] {
                    for (during, after) in [(13, 16), (27, 30)] {
                        let at = |row| {
                            r.gaps
                                .iter()
                                .find(|g| g.row == row && g.name == name)
                                .unwrap()
                                .exclusive
                        };
                        assert!(!at(during));
                        assert!(at(after));
                    }
                }
            }
            "84/shelving_books" => {
                let can_change = |name, row| {
                    r.gaps
                        .iter()
                        .find(|g| g.name == name && g.row == row)
                        .unwrap()
                        .exclusive
                };
                assert!(!can_change("red", 4));
                assert!(can_change("blue", 4));
                for name in ["red", "blue"] {
                    assert!(!can_change(name, 8));
                    assert!(can_change(name, 9));
                    assert!(can_change(name, 39));
                    assert!(!can_change(name, 44));
                    assert!(can_change(name, 45));
                }
            }
            "82/later_reader" => {
                assert!(gap(r, "saved", 24));
                assert!(!gap(r, "saved", 26));
                assert!(!gap(r, "saved", 37));
                assert!(gap(r, "saved", 47));
            }
            _ => {}
        }
    });
}

#[test]
fn a_printed_place_needs_the_whole_occurrence() {
    let source = include_str!("../../../rustviz-plugin/steps/84/reading_two_scores.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 12);
    let panel = page.timeline_panel_string();
    // Keep the same first letters, date and words. Then try the
    // other occurrence of [0] on the same row, or a sibling binding.
    for (right, wrong) in [
        ("[[5,22,28]]", "[[5,22,27]]"),
        ("[[41,4,16],[42,4,5]]", "[[41,4,16]]"),
        ("[[5,28,31]]", "[[5,39,42]]"),
        ("scores₁[0]", "scores₂[0]"),
    ] {
        let changed = panel.replace(right, wrong);
        assert_ne!(changed, panel, "{right}");
        assert!(
            std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false))
                .is_err(),
            "accepted {wrong}"
        );
    }
}

#[test]
fn reading_through_a_call() {
    let files = [(
        "84/borrowing_a_title".to_owned(),
        include_str!("../../../rustviz-plugin/steps/84/borrowing_a_title.rs").to_owned(),
        39,
    )];
    common::run(
        "a returned borrow",
        &files,
        "RV_JOBS",
        |path, &count, rv, r| {
            assert_eq!(r.drawn, count, "{path}");
            assert_eq!(r.bodies, count);
            assert!(rv.notes().is_empty());
            match path {
                "84/borrowing_a_title" => {
                    let panel = rv.timeline_panel_string();
                    assert!(panel.contains(
                        "By first’s signature, using q keeps what p points to borrowed mutably."
                    ));
                    assert!(panel.contains("The call to stamped starts here."));
                    for (name, row, read) in [
                        ("p", 34, false),
                        ("p", 46, true),
                        ("p", 52, false),
                        ("title", 59, false),
                        ("p", 86, true),
                        ("p", 89, false),
                    ] {
                        let here = r
                            .gaps
                            .iter()
                            .find(|g| g.name == name && g.row == row)
                            .unwrap();
                        assert_eq!(here.full, read, "{name} after L{row}");
                        assert!(!here.exclusive);
                    }
                }
                _ => unreachable!(),
            }
        },
    );
}

#[test]
fn reading_the_returned_title() {
    let files = [
        (
            "84/returning_a_title".to_owned(),
            include_str!("../../../rustviz-plugin/steps/84/returning_a_title.rs").to_owned(),
            25,
        ),
        (
            "84/passing_the_title".to_owned(),
            include_str!("../../../rustviz-plugin/steps/84/passing_the_title.rs").to_owned(),
            23,
        ),
    ];
    common::run(
        "the result of a reborrow",
        &files,
        "RV_JOBS",
        |path, &count, rv, r| {
            assert_eq!(r.bodies, count);
            assert_eq!(r.drawn, count, "{path}");
            assert!(rv.notes().is_empty());
            let panel = rv.timeline_panel_string();
            match path {
                "84/returning_a_title" => {
                    assert!(panel.contains("Rust reborrows what p points to and gives the caller this immutable reference."));
                    assert!(panel
                        .contains("The mutable reference that same returns goes to the caller."));
                    assert!(panel
                        .contains("The mutable reference that choose returns goes to the caller."));
                    assert!(panel.contains("This borrow stays active through the return."));
                }
                "84/passing_the_title" => {
                    assert!(panel
                        .contains("The mutable reference that same returns is passed to push."));
                    assert!(panel.contains(
                        "same returns a mutable reference. An immutable reborrow is passed to len."
                    ));
                    assert!(panel.contains(
                        "q holds an immutable reborrow of the reference returned by same."
                    ));
                    for (name, at) in [
                        ("p", 53),
                        ("p", 65),
                        ("q", 65),
                        ("p", 72),
                        ("p", 78),
                        ("p", 89),
                    ] {
                        assert!(!gap(r, name, at), "{name} still borrowed after L{at}");
                    }
                    assert!(gap(r, "p", 38));
                }
                _ => unreachable!(),
            }
        },
    );
}

#[test]
fn the_second_argument() {
    let files = [
        (
            "84/keeping_both_inputs".into(),
            include_str!("../../../rustviz-plugin/steps/84/keeping_both_inputs.rs").to_owned(),
            37usize,
        ),
        (
            "84/giving_an_input".into(),
            include_str!("../../../rustviz-plugin/steps/84/giving_an_input.rs").to_owned(),
            21,
        ),
        (
            "84/the_shorter_loan".into(),
            include_str!("../../../rustviz-plugin/steps/84/the_shorter_loan.rs").to_owned(),
            20,
        ),
    ];
    common::run(
        "a second argument",
        &files,
        "RV_JOBS",
        |path, &count, rv, r| {
            assert_eq!(r.bodies, count);
            assert_eq!(r.drawn, count, "{path}");
            assert!(rv.notes().is_empty());
        },
    );
}

#[test]
fn the_literal_is_a_required_argument_without_a_local_loan() {
    let source = include_str!("../../../rustviz-plugin/steps/84/keeping_both_inputs.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 37);
    let timeline = page.timeline_panel_string();
    // The other three links, the sentence and every restriction
    // remain correct. Only the declared interface requires this one.
    let keep = "[[143,12,23]],[[143,8,9]],[[143,24,25]]";
    let tail = ",[[143,27,30]]";
    let at = timeline.find(&format!("{keep}{tail}")).unwrap();
    let shortened = timeline[at..]
        .replacen(tail, "", 1)
        .replacen("[1,2,3,4]", "[1,2,3]", 1);
    let changed = format!("{}{shortened}", &timeline[..at]);
    let error = std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false))
        .err()
        .expect("accepted a missing tie");
    assert!(error
        .downcast_ref::<String>()
        .is_some_and(|e| e.contains("wrong required positions in write_title")));
}

#[test]
fn keeping_the_result() {
    let files = [
        (
            "84/keeping_the_title".into(),
            include_str!("../../../rustviz-plugin/steps/84/keeping_the_title.rs").to_owned(),
            32usize,
        ),
        (
            "84/finishing_a_borrow".into(),
            include_str!("../../../rustviz-plugin/steps/84/finishing_a_borrow.rs").to_owned(),
            12,
        ),
    ];
    common::run(
        "keeping the result",
        &files,
        "RV_JOBS",
        |path, &count, rv, r| {
            assert_eq!(r.bodies, count);
            assert_eq!(r.drawn, count, "{path}");
            assert!(rv.notes().is_empty());
            if path.ends_with("finishing_a_borrow") {
                let panel = rv.timeline_panel_string();
                for subject in [
                    "name mutably reborrows what p points to.",
                    "Rust borrows through p for name.",
                    "first immutably reborrows what p points to.",
                ] {
                    assert!(panel.contains(&format!(
                        "{subject} This borrow stays active through the return."
                    )));
                }
                assert!(!panel.contains(
                    "last immutably reborrows what q points to. This borrow stays active"
                ));
            }
        },
    );
}

#[test]
fn replacing_a_pointer() {
    let files = [
        (
            "84/changing_a_saved_pointer".into(),
            include_str!("../../../rustviz-plugin/steps/84/changing_a_saved_pointer.rs").to_owned(),
            26usize,
        ),
        (
            "84/two_ends".into(),
            include_str!("../../../rustviz-plugin/steps/84/two_ends.rs").to_owned(),
            19,
        ),
    ];
    common::run(
        "changing an address",
        &files,
        "RV_JOBS",
        |path, &count, rv, r| {
            assert_eq!(r.bodies, count);
            assert_eq!(r.drawn, count, "{path}");
            assert!(rv.notes().is_empty());
        },
    );
}

#[test]
fn the_result_lifetime_needs_the_result_type_of_this_function() {
    let source = include_str!("../../../rustviz-plugin/steps/84/keeping_the_title.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 32);
    let timeline = page.timeline_panel_string();
    // Preserve the issue and all the dates and permissions. The
    // omitted piece alone locates the lifetime required by saved.
    let call = "[[15,18,22]],[[15,16,17]]";
    let output = ",[[14,28,32]]";
    let at = timeline.find(&format!("{call}{output}")).unwrap();
    let shortened = timeline[at..]
        .replacen(output, "", 1)
        .replacen("[1,2,3,4,5]", "[1,2,3,4]", 1);
    let changed = format!("{}{shortened}", &timeline[..at]);
    let error = std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false))
        .err()
        .expect("accepted a missing return type");
    assert!(error
        .downcast_ref::<String>()
        .is_some_and(|e| e.contains("missing or repeated result type")));
}

#[test]
fn reading_an_address_inside_an_option() {
    let files = [
        (
            "84/from_an_option".into(),
            include_str!("../../../rustviz-plugin/steps/84/from_an_option.rs").to_owned(),
            29usize,
        ),
        (
            "84/reading_an_entry".into(),
            include_str!("../../../rustviz-plugin/steps/84/reading_an_entry.rs").to_owned(),
            10usize,
        ),
        (
            "84/using_an_entry_twice".into(),
            include_str!("../../../rustviz-plugin/steps/84/using_an_entry_twice.rs").to_owned(),
            8usize,
        ),
    ];
    common::run(
        "a reference inside an option",
        &files,
        "RV_JOBS",
        |path, &count, rv, r| {
            assert_eq!(r.bodies, count);
            assert_eq!(r.drawn, count, "{path}");
            assert!(rv.notes().is_empty());
            let panel = rv.timeline_panel_string();
            if path.ends_with("/using_an_entry_twice") {
                assert!(panel.contains("using second keeps red and blue borrowed."));
                assert!(panel.contains("using second keeps blue borrowed."));
                return;
            }
            if path.ends_with("/reading_an_entry") {
                for sentence in [
                    "By keep’s signature, using title keeps b and a borrowed.",
                    "By keep’s signature, using title keeps c and a borrowed.",
                    "By keep’s signature, using title keeps b, c, and a borrowed.",
                    "By keep_both’s signature, using title keeps a and b borrowed.",
                ] {
                    assert!(panel.contains(sentence), "{sentence}");
                }
                return;
            }
            for sentence in [
                "By unwrap’s signature, using title keeps red and blue borrowed.",
                "By unwrap_or’s signature, using title keeps red and blue borrowed.",
                "By unwrap_or’s signature, using title keeps red, blue, and other borrowed.",
                "using title keeps a borrowed and also keeps b or d borrowed.",
            ] {
                assert!(panel.contains(sentence), "{sentence}");
            }
        },
    );
}

#[test]
fn a_result_must_name_the_address_inside_the_option() {
    let source = include_str!("../../../rustviz-plugin/steps/84/using_an_entry_twice.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 8);
    let original = page.timeline_panel_string();
    // Change both the visible caption and the accompanying words.
    // The arrows, release marks and links are unchanged.
    let changed = original.replace(
        "using second keeps red and blue borrowed.",
        "using second keeps blue borrowed.",
    );
    assert_ne!(original, changed);
    let error = std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false))
        .err()
        .expect("accepted a missing owner");
    assert!(error
        .downcast_ref::<String>()
        .is_some_and(|s| s.contains("inputs at")));
}

#[test]
fn comparing_results() {
    let files = [(
        "84/comparing_book_titles".into(),
        include_str!("../../../rustviz-plugin/steps/84/comparing_book_titles.rs").to_owned(),
        18usize,
    )];
    common::run(
        "comparing returned references",
        &files,
        "RV_JOBS",
        |_, &count, rv, r| {
            assert_eq!((r.bodies, r.drawn), (count, count));
            assert!(rv.notes().is_empty());
            let panel = rv.timeline_panel_string();
            for sentence in [
                "The immutable reference that trim returns is passed to ==. Using it keeps s borrowed.",
                "The immutable reference that hold returns is passed to ==. Using it keeps b and a borrowed.",
                "The mutable reference that through returns is passed to ==. Using it keeps what b points to borrowed.",
            ] {
                assert!(panel.contains(sentence), "{sentence}");
            }
        },
    );
}

#[test]
fn the_address_of_a_sum() {
    let files = [
        (
            "84/the_order_of_borrows".into(),
            include_str!("../../../rustviz-plugin/steps/84/the_order_of_borrows.rs").to_owned(),
            15usize,
        ),
        (
            "84/borrowing_a_sum".into(),
            include_str!("../../../rustviz-plugin/steps/84/borrowing_a_sum.rs").to_owned(),
            36usize,
        ),
        (
            "84/comparing_page_numbers".into(),
            include_str!("../../../rustviz-plugin/steps/84/comparing_page_numbers.rs").to_owned(),
            26usize,
        ),
    ];
    common::run(
        "the address of a sum",
        &files,
        "RV_JOBS",
        |path, &count, rv, r| {
            assert_eq!((r.bodies, r.drawn), (count, count), "{path}");
            assert!(rv.notes().is_empty());
            let panel = rv.timeline_panel_string();
            let doc = roxmltree::Document::parse(&panel).unwrap();
            let at = |row: &str, role: &str| {
                doc.descendants()
                    .filter(|n| {
                        n.attribute("data-rv-line") == Some(row)
                            && n.attribute("data-rv-kind") == Some(role)
                    })
                    .map(|n| {
                        (
                            n.attribute("data-rv-label").unwrap_or_default().to_owned(),
                            n.attribute("data-rv-details").unwrap().to_owned(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            if path.ends_with("/the_order_of_borrows") {
                for sentence in [
                    "push reserves a mutable borrow of row.",
                    "swap reserves a mutable borrow of what row points to.",
                    "swap borrows row mutably until it returns.",
                    "fill borrows row mutably until it returns.",
                    "print_title borrows the temporary String immutably until it returns.",
                ] {
                    assert!(panel.contains(sentence), "{sentence}");
                }
                for row in ["30", "34", "38"] {
                    assert!(at(row, "dot").is_empty());
                    assert!(at(row, "arrow").is_empty());
                }
                let dots = at("51", "dot");
                assert_eq!(dots.len(), 2);
                assert!(dots[0].1.contains("bump borrows n mutably"));
                assert!(dots[1].1.contains("n is assigned an i32."));
                assert!(at("55", "dot")[0]
                    .1
                    .contains("+= reserves a mutable borrow of s."));
            } else if path.ends_with("/borrowing_a_sum") {
                // The two operands are distinct copies. Both contribute
                // to the result on one way, only the first on the other.
                let copies = at("130", "dot");
                assert_eq!(copies.len(), 2);
                for (j, range) in ["[130,13,14]", "[130,22,23]"].iter().enumerate() {
                    assert_eq!(copies[j].0, "x");
                    assert!(copies[j].1.contains("x is read here.") && copies[j].1.contains(range));
                }
                assert!(gap(r, "x", 17));
                assert!(gap(r, "x", 130));
                assert!(!panel.contains("the temporary i32"));
            } else {
                assert!(!panel.contains("the temporary"));
            }
        },
    );
}

#[test]
fn borrowing_a_fresh_title() {
    let files = [
        (
            "84/borrowing_a_fresh_title".into(),
            include_str!("../../../rustviz-plugin/steps/84/borrowing_a_fresh_title.rs").to_owned(),
            58usize,
        ),
        (
            "84/a_title_for_a_call".into(),
            include_str!("../../../rustviz-plugin/steps/84/a_title_for_a_call.rs").to_owned(),
            41usize,
        ),
    ];
    common::run(
        "a view of a fresh title",
        &files,
        "RV_JOBS",
        |path, &count, rv, r| {
            assert_eq!((r.bodies, r.drawn), (count, count), "{path}");
            assert!(rv.notes().is_empty());
            let drawing = rv.timeline_panel_string();
            let doc = roxmltree::Document::parse(&drawing).unwrap();
            let marks = |line: &str, what: &str| {
                doc.descendants()
                    .filter(|node| {
                        node.attribute("data-rv-line") == Some(line)
                            && node.attribute("data-rv-kind") == Some(what)
                    })
                    .map(|node| {
                        (
                            node.attribute("data-rv-label").unwrap().to_string(),
                            node.attribute("data-rv-ways").map(str::to_owned),
                            node.attribute("data-rv-details").unwrap().to_string(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            if path.ends_with("/borrowing_a_fresh_title") {
                let loan = marks("60", "arrow");
                let passing = marks("61", "arrow");
                let release = marks("62", "arrow");
                let close = marks("63", "dot");
                assert_eq!(
                    (loan.len(), passing.len(), release.len(), close.len()),
                    (2, 1, 1, 2)
                );
                for mark in [&loan[0], &loan[1], &passing[0], &release[0], &close[0]] {
                    assert_eq!(mark.1.as_deref(), Some("1"));
                }
                assert!(loan[1]
                    .2
                    .contains("Its result is passed to len, so this borrow ends on L62."));
                assert!(passing[0]
                    .2
                    .contains("Using it keeps the temporary String borrowed."));
                assert!(release[0].2.contains(
                    "len has returned, so this immutable borrow of the temporary String ends here."
                ));
                assert!(close[0].2.contains("The String it owns is dropped here."));
                assert_eq!(close[1].1.as_deref(), Some("3"));
                let two = marks("197", "arrow");
                assert_eq!(two.len(), 7);
                assert!(two[4].2.contains(
                    "Using it keeps the temporary String and the temporary String₂ borrowed."
                ));
                for (n, label) in ["the temporary String", "the temporary String₂"]
                    .into_iter()
                    .enumerate()
                {
                    assert!(two[5 + n]
                        .2
                        .contains(&format!("borrow of {label} ends here.")));
                    let drops = marks("197", "dot");
                    assert_eq!(drops[drops.len() - 1 - n].0, label);
                }
                assert!(!drawing.contains("the temporary i32"));
            } else {
                // The last clone must always borrow the third
                // column, even on the way that skipped both earlier ones.
                for (line, label, ways, columns) in [
                    (183, "the temporary String₂", "1", [22, 35]),
                    (185, "the temporary String₃", "7", [18, 31]),
                ] {
                    let read = marks(&line.to_string(), "arrow")
                        .into_iter()
                        .find(|a| a.0 == label)
                        .unwrap();
                    assert_eq!(read.1.as_deref(), Some(ways));
                    let details: serde_json::Value = serde_json::from_str(&read.2).unwrap();
                    assert_eq!(
                        details["pieces"][0],
                        serde_json::json!([[line, columns[0], columns[1]]])
                    );
                    assert!(read.2.contains(&format!(
                        "push_str borrows {label} immutably as a string slice until it returns."
                    )));
                }
            }
        },
    );
}

#[test]
fn printing_an_input() {
    let files = [
        (
            "84/printing_a_number".into(),
            include_str!("../../../rustviz-plugin/steps/84/printing_a_number.rs").to_owned(),
            21usize,
        ),
        (
            "84/printing_a_book".into(),
            include_str!("../../../rustviz-plugin/steps/84/printing_a_book.rs").to_owned(),
            19usize,
        ),
        (
            "84/printing_a_reference".into(),
            include_str!("../../../rustviz-plugin/steps/84/printing_a_reference.rs").to_owned(),
            17usize,
        ),
        (
            "84/printing_a_constant".into(),
            include_str!("../../../rustviz-plugin/steps/84/printing_a_constant.rs").to_owned(),
            14usize,
        ),
    ];
    common::run(
        "printing a value chosen in an argument",
        &files,
        "RV_JOBS",
        |path, &count, rv, r| {
            assert_eq!((r.bodies, r.drawn), (count, count), "{path}");
            assert!(rv.notes().is_empty());
            let drawing = rv.timeline_panel_string();
            let doc = roxmltree::Document::parse(&drawing).unwrap();
            let marks = |line: &str, what: &str| {
                doc.descendants()
                    .filter(|node| {
                        node.attribute("data-rv-line") == Some(line)
                            && node.attribute("data-rv-kind") == Some(what)
                    })
                    .map(|node| {
                        (
                            node.attribute("data-rv-label").unwrap(),
                            node.attribute("data-rv-ways"),
                            node.attribute("data-rv-details").unwrap(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            if path.ends_with("/printing_a_number") {
                assert!(marks("8", "arrow")[0]
                    .2
                    .contains("x is copied into println!"));
                assert!(marks("15", "dot")[0].2.contains("x is read here."));
                assert!(gap(r, "x", 8));
                assert!(gap(r, "x", 15));
            } else if path.ends_with("/printing_a_book") {
                let arrows = marks("8", "arrow");
                assert_eq!(arrows.len(), 3);
                for (i, (label, ways, range)) in [
                    ("red", "1", "[8,30,33]"),
                    ("blue", "2", "[8,43,47]"),
                    ("the temporary String", "3", "[8,19,49]"),
                ]
                .into_iter()
                .enumerate()
                {
                    let (from, visits, detail) = arrows[i];
                    assert_eq!((from, visits), (label, Some(ways)));
                    assert!(detail.contains(range));
                }
                assert!(arrows[2]
                    .2
                    .contains("borrows the temporary String immutably"));
                let drops = marks("8", "dot")
                    .into_iter()
                    .filter(|m| m.2.contains("is dropped here."))
                    .map(|m| (m.0, m.1))
                    .collect::<Vec<_>>();
                assert_eq!(drops, [("the temporary String", Some("3"))]);
            } else if path.ends_with("/printing_a_reference") {
                for name in ["red", "blue"] {
                    for line in ["39", "40"] {
                        assert!(marks(line, "line").iter().any(|&(label, ways, words)| {
                            label == name
                                && ways == Some("3")
                                && words.contains("may be borrowed immutably by println!")
                                && words.contains("ends on L43.")
                        }));
                    }
                    assert!(gap(r, name, 43));
                }
                assert!(marks("105", "line")[0].2.contains("title owns a String."));
                assert!(marks("112", "line")[0]
                    .2
                    .contains("title is borrowed immutably by println!"));
            } else {
                assert!(!drawing.contains("the temporary i32"));
            }
        },
    );
}
