//! A call gives one binding its value. The test can still change
//! which uses of that value are reachable.
use super::super::{check_edit, checked};
use super::*;

fn page(name: &str) -> Value {
    let doc = draw(&format!("63/{name}"));
    let records = doc["inventory"].as_array().unwrap();
    assert_eq!(
        records.iter().filter(|r| r["drawn"] == true).count(),
        match name {
            "after_change" => 5,
            "optional_print" => 3,
            _ => 2,
        }
    );
    doc
}

#[test]
fn an_unused_arm_releases_the_argument_before_the_other_use() {
    let page = page("optional_print");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let issue = marks(&doc, "arrow").find(|n| at(*n, "8", "s")).unwrap();
    assert_eq!(issue.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        details(issue)["pieces"],
        json!([[[8, 19, 20]], [[8, 12, 17]], [[8, 8, 9]], [[9, 7, 12]]])
    );
    let text = issue.attribute("data-tooltip-text").unwrap();
    assert!(text.contains("Its result goes to t. The borrow is still active at the test on L9."));
    let line = marks(&doc, "line").find(|n| at(*n, "8", "s")).unwrap();
    assert!(line
        .attribute("data-tooltip-text")
        .unwrap()
        .contains("by t (from first). This borrow ends on L9 or L10."));
    let ways = marks(&doc, "arrow")
        .filter(|n| {
            n.attribute("data-rv-event") == Some("end_borrow")
                && n.attribute("data-rv-to-label") == Some("s")
        })
        .map(|n| {
            (
                n.attribute("data-rv-ways").unwrap(),
                n.attribute("data-rv-line").unwrap(),
            )
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(ways, BTreeSet::from([("1", "10"), ("2", "9")]));
}

#[test]
fn the_middle_arm_discharges_both_inputs_of_the_nested_call() {
    let page = page("one_heading");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (owner, column) in [("day", 24), ("month", 37)] {
        let input = marks(&doc, "arrow").find(|n| at(*n, "8", owner)).unwrap();
        let word = input.attribute("data-tooltip-text").unwrap();
        if owner == "day" {
            assert!(word.contains(
                "Its result is passed to title. The borrow is still active at the test on L9."
            ));
        } else {
            assert_eq!(word, "Rust borrows month immutably through month[..] for title. The borrow is still active at the test on L9.");
        }
        assert_eq!(details(input)["pieces"][3], json!([[9, 10, 11]]));
        let end = marks(&doc, "arrow")
            .find(|n| at(*n, "11", "heading") && n.attribute("data-rv-to-label") == Some(owner))
            .unwrap();
        assert_eq!(end.attribute("data-rv-ways"), Some("2"));
        let p = &details(end)["pieces"];
        assert_eq!(p[1][0][1], column);
        assert_eq!(p[3], json!([[10, 24, 31]]));
        assert_eq!(p[4], json!([[12, 24, 31]]));
    }
}

#[test]
fn the_two_obstacles_to_using_the_result_have_different_owners() {
    let page = page("after_change");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let line = marks(&doc, "line")
        .find(|n| at(*n, "14", "text") && n.attribute("data-rv-ways") == Some("3"))
        .unwrap();
    assert_eq!(line.attribute("data-tooltip-text"), Some("left may have been borrowed mutably on L11, or right may have been reassigned on L13, so you can’t use text. By label’s signature, using text would keep left and right borrowed."));
    assert_eq!(
        details(line)["pieces"],
        json!([
            [[8, 8, 12]],
            [[8, 15, 20]],
            [[7, 12, 16]],
            [[8, 22, 26]],
            [[11, 13, 21]],
            [[7, 30, 35]],
            [[8, 29, 34]],
            [[13, 8, 13]]
        ])
    );
    let rows = checked("63/after_change");
    let arms = rows[1]["values"]["Ok"].as_array().unwrap();
    let src = include_str!("../63/after_change.rs");
    for way in arms {
        check_edit(
            src,
            &way["value"],
            15,
            3,
            "read",
            "let copy = text;",
            &[("E0502", 11, 8), ("E0506", 13, 8)],
        );
    }
}

#[test]
fn a_read_on_both_ways_is_the_first_obstacle_on_only_one() {
    let page = page("after_change");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut reads = marks(&doc, "dot").filter(|n| at(*n, "29", "score"));
    let read = reads.next().unwrap();
    assert!(reads.next().is_none());
    assert_eq!(read.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        read.attribute("data-tooltip-text"),
        Some("score is read here.")
    );
    assert_eq!(details(read)["pieces"], json!([[[29, 16, 21]]]));
    let loss = marks(&doc, "line").find(|n| at(*n, "29", "p")).unwrap();
    assert_eq!(loss.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        loss.attribute("data-tooltip-text"),
        Some(concat!(
            "score was read on L29, and score may have been updated on L27, so you can’t use p. ",
            "By counter’s signature, using p would keep score borrowed."
        ))
    );
    let pieces = details(loss);
    assert_eq!(pieces["pieces"][4], json!([[27, 8, 13]]));
    assert_eq!(pieces["pieces"][5], json!([[29, 16, 21]]));

    let rows = checked("63/after_change");
    let paths = rows[3]["values"]["Ok"].as_array().unwrap();
    assert_eq!(paths.len(), 2);
    let left = &paths[0]["value"];
    let right = &paths[1]["value"];
    assert_eq!(
        left["shared"]["references"]["5"]["lost"],
        json!({"Update":13})
    );
    assert_eq!(
        right["shared"]["references"]["5"]["lost"],
        json!({"Read":8})
    );
    let src = include_str!("../63/after_change.rs");
    check_edit(src, left, 27, 0, "read", "let before = score;", &[]);
    check_edit(
        src,
        left,
        29,
        2,
        "through.write",
        "*p = 6;",
        &[("E0503", 27, 24)],
    );
    let moved = &rows[4]["values"]["Ok"][0]["value"];
    check_edit(
        src,
        moved,
        39,
        2,
        "through.write",
        "*p = 6;",
        &[("E0382", 39, 36)],
    );
}

#[test]
fn a_static_caption_does_not_keep_its_argument_to_the_test() {
    let page = page("fixed_caption");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let input = marks(&doc, "arrow").find(|n| at(*n, "8", "s")).unwrap();
    assert_eq!(
        input.attribute("data-tooltip-text"),
        Some("caption borrows s immutably until it returns.")
    );
    assert_eq!(
        details(input)["pieces"],
        json!([[[8, 24, 25]], [[8, 15, 22]]])
    );
    let rows = checked("63/fixed_caption");
    for path in rows[1]["values"]["Ok"].as_array().unwrap() {
        let shared = &path["value"]["shared"];
        assert_eq!(shared["results"]["4"], json!([]));
        assert_eq!(shared["contributing"]["4"], json!([]));
        assert!(shared["carried"].is_null());
    }
}

#[test]
fn one_required_owner_and_one_possible_owner_have_different_evidence() {
    let page = draw("75/common_input");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let choice = marks(&doc, "arrow")
        .find(|n| at(*n, "9", "choose"))
        .unwrap();
    assert_eq!(choice.attribute("data-rv-ways"), Some("3"));
    assert_eq!(choice.attribute("data-tooltip-text"), Some("title is assigned the immutable reference that choose returns. By choose’s signature, using title keeps b borrowed and may also keep a borrowed."));
    assert_eq!(
        details(choice)["pieces"],
        json!([[[9, 16, 22]], [[9, 8, 13]], [[9, 23, 24]], [[9, 26, 28]]])
    );
    let conflict = marks(&doc, "line").find(|n| at(*n, "11", "title")).unwrap();
    assert_eq!(
        conflict.attribute("data-tooltip-text"),
        Some(concat!(
            "b was borrowed mutably on L11, so you can’t use title. ",
            "By choose’s signature, using title would keep b borrowed and might also keep a borrowed."
        ))
    );
    let d = details(conflict);
    // Both triples point to the same declaration and push, but
    // their borrows are on different lines.
    assert_eq!(
        d["pieces"],
        json!([
            [[9, 8, 13]],
            [[9, 16, 22]],
            [[8, 24, 25]],
            [[7, 30, 31]],
            [[9, 27, 28]],
            [[11, 6, 10]],
            [[8, 36, 37]]
        ])
    );
    assert_eq!(d["items"][0]["pieces"], json!([1, 2, 3, 4, 5, 6, 4, 7, 6]));
}

#[test]
fn two_applications_of_view_have_distinct_origins_and_conflicts() {
    let page = draw("75/which_result");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let line = |row: &str| marks(&doc, "line").find(|n| at(*n, row, "title")).unwrap();
    assert_eq!(
        line("12").attribute("data-tooltip-text"),
        Some("title holds the immutable reference returned by view.")
    );
    assert_eq!(
        details(line("12"))["pieces"],
        json!([[[8, 8, 13]], [[9, 8, 12]], [[11, 8, 12]]])
    );
    assert_eq!(
        line("15").attribute("data-tooltip-text"),
        Some("a was borrowed mutably on L14 and b on L15, so you can’t use title.")
    );
    assert_eq!(
        details(line("15"))["pieces"],
        json!([
            [[8, 8, 13]],
            [[7, 17, 18]],
            [[9, 14, 15]],
            [[14, 6, 10]],
            [[7, 32, 33]],
            [[11, 14, 15]],
            [[15, 6, 10]]
        ])
    );
    let paths = checked("75/which_result");
    for path in paths[1]["values"]["Ok"].as_array().unwrap() {
        check_edit(
            include_str!("../75/which_result.rs"),
            &path["value"],
            16,
            3,
            "read",
            "let copy = title;",
            &[("E0502", 14, 9), ("E0502", 15, 11)],
        );
    }
}

#[test]
fn the_borrow_stays_on_the_tail_when_the_block_supplies_a_slice() {
    for (path, lines) in [
        ("86/trim_or_keep", [("4", 38), ("9", 44)]),
        ("86/label_or_none", [("6", 16), ("14", 14)]),
    ] {
        let p = draw(path);
        let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        for (row, start) in lines {
            let transfer = marks(&doc, "arrow")
                .find(|n| at(*n, row, "a") && n.attribute("data-rv-to-label") == Some("r"))
                .unwrap();
            assert_eq!(transfer.attribute("data-rv-ways"), Some("2"));
            assert_eq!(
                transfer.attribute("data-tooltip-text"),
                Some("r borrows a immutably as a string slice.")
            );
            assert_eq!(
                details(transfer)["pieces"][0],
                json!([[row.parse::<usize>().unwrap(), start, start + 1]])
            );
        }
    }
    let p = draw("86/the_last_line");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let dot = marks(&doc, "dot").find(|n| at(*n, "13", "r")).unwrap();
    assert_eq!(details(dot)["pieces"], json!([[[13, 9, 10]], [[8, 8, 9]]]));
    assert_eq!(dot.attribute("data-rv-ways"), Some("2"));
    let p = draw("86/saved_text");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (line, expected) in [
        ("7", "A slice of the String that saved refers to goes into r."),
        ("15", "page returns an immutable reference to a String. r is assigned a slice of that String. By page’s signature, using r keeps a borrowed."),
    ] {
        assert!(marks(&doc, "dot").any(|n| at(n, line, "r")
            && n.attribute("data-tooltip-text") == Some(expected)));
    }
}

#[test]
fn the_two_sides_of_a_join_can_supply_one_conversion() {
    let p = draw("86/label_or_none");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let dots: Vec<_> = marks(&doc, "dot")
        .filter(|n| at(*n, "21", "r"))
        .map(|n| {
            (
                n.attribute("data-rv-ways").unwrap(),
                details(n)["pieces"].clone(),
            )
        })
        .collect();
    assert_eq!(
        dots,
        [
            ("1", json!([[[21, 20, 21]], [[20, 8, 9]]])),
            ("2", json!([[[21, 32, 33]], [[20, 8, 9]]])),
        ]
    );
    let rows = checked("86/label_or_none");
    let visits = rows[2]["proof"]["Ok"].as_array().unwrap();
    assert_eq!(visits.len(), 3);
    for (i, visit) in visits[..2].iter().enumerate() {
        let proof = &visit["value"];
        assert_eq!(proof["loans"]["slices"].as_object().unwrap().len(), 1);
        let path = &rows[2]["values"]["Ok"][i];
        assert_eq!(path["via"], visit["via"]);
        let transfer = &path["value"]["events"][7];
        assert_eq!(transfer["op"], "Write");
        assert_eq!(transfer["row"], 22);
        assert_eq!(transfer["arm_value"]["last"], 21);
    }
    assert_eq!(
        visits[0]["value"]["loans"]["slices"],
        visits[1]["value"]["loans"]["slices"]
    );
    assert!(visits[2]["value"]["loans"].get("slices").is_none());
}

#[test]
fn an_owner_list_keeps_each_whole_alternative() {
    let p = draw("85/which_names");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let receipt = marks(&doc, "arrow")
        .find(|n| at(*n, "16", "first"))
        .unwrap();
    assert_eq!(receipt.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        receipt.attribute("data-tooltip-text"),
        Some(concat!(
            "w is assigned the immutable reference that first returns. ",
            "By first’s signature, using w keeps either name and nick, or title borrowed."
        ))
    );
    let expired = marks(&doc, "line").find(|n| at(*n, "18", "w")).unwrap();
    assert_eq!(
        expired.attribute("data-tooltip-text"),
        Some(concat!(
            "name was borrowed mutably on L18, so you can’t use w. ",
            "By first’s signature, using w would keep either name and nick, or title borrowed."
        ))
    );
    // Retain nick and title even though only name has a first conflict.
    assert_eq!(
        details(expired)["pieces"],
        json!([
            [[16, 8, 9]],
            [[16, 12, 17]],
            [[12, 32, 36]],
            [[14, 17, 22]],
            [[9, 21, 25]],
            [[12, 25, 29]],
            [[18, 9, 13]]
        ])
    );

    let p = draw("85/three_titles");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (kind, row, label, wording) in [
        (
            "arrow",
            "13",
            "choose",
            "keeps other borrowed and also keeps",
        ),
        ("line", "15", "w", "would keep other borrowed and also keep"),
    ] {
        let n = marks(&doc, kind).find(|n| at(*n, row, label)).unwrap();
        assert_eq!(n.attribute("data-rv-ways"), Some("7"));
        let text = n.attribute("data-tooltip-text").unwrap();
        assert!(
            text.ends_with(&format!(
                "using w {wording} either a, or b and c, or d borrowed."
            )),
            "{text}"
        );
    }
}

#[test]
fn all_reasons_for_one_refusal_share_one_sentence() {
    let p = draw("85/lost_inputs");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let after = marks(&doc, "line").find(|n| at(*n, "12", "r")).unwrap();
    assert_eq!(
        after.attribute("data-tooltip-text"),
        Some(concat!(
            "b was borrowed mutably on L12, and a may have been borrowed mutably on L10, ",
            "so you can’t use r. By pick’s signature, using r would keep a and b borrowed."
        ))
    );
    let p = draw("85/printed_or_blank");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, reason) in [
        ("9", "would keep title borrowed on some paths."),
        (
            "20",
            "would keep body borrowed and might also keep heading borrowed.",
        ),
    ] {
        let n = marks(&doc, "line").find(|n| at(*n, row, "shown")).unwrap();
        let text = n.attribute("data-tooltip-text").unwrap();
        assert!(text.ends_with(reason), "{text}");
    }
}

#[test]
fn a_nested_call_keeps_the_argument_for_the_outer_call() {
    let page = draw("75/pass_on");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let delivery = marks(&doc, "arrow")
        .find(|n| at(*n, "11", "view") && details(*n)["pieces"].as_array().unwrap().len() > 1)
        .unwrap();
    assert_eq!(delivery.attribute("data-rv-to-label"), Some("show"));
    assert_eq!(delivery.attribute("data-tooltip-text"), Some("The immutable reference that view returns is passed to show. Using it keeps a or b borrowed."));
    assert_eq!(
        details(delivery)["pieces"],
        json!([[[11, 9, 13]], [[11, 4, 8]], [[11, 14, 15]]])
    );
    let ends: BTreeSet<_> = marks(&doc, "arrow")
        .filter(|n| at(*n, "11", "show") && n.attribute("data-rv-event") == Some("end_borrow"))
        .map(|n| {
            (
                n.attribute("data-rv-ways").unwrap(),
                n.attribute("data-rv-to-label").unwrap(),
            )
        })
        .collect();
    assert_eq!(ends, BTreeSet::from([("1", "a"), ("2", "b")]));
}

#[test]
fn a_return_names_the_chosen_occurrence_or_the_final_copy() {
    let page = draw("75/saved_title");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut returns: Vec<_> = marks(&doc, "arrow")
        .filter(|n| n.attribute("data-rv-to") == Some("caller"))
        .map(|n| {
            (
                n.attribute("data-rv-ways").unwrap(),
                details(n)["pieces"].clone(),
            )
        })
        .collect();
    returns.sort_by_key(|(_, p)| p[0][0][0].as_u64().unwrap());
    assert_eq!(
        returns,
        [
            ("3", json!([[[5, 4, 9]]])),
            ("1", json!([[[10, 13, 17]]])),
            ("2", json!([[[11, 13, 18]]])),
            ("4", json!([[[12, 13, 17]]])),
            ("8", json!([[[13, 13, 18]]])),
            ("1", json!([[[20, 10, 15]], [[20, 9, 10]]])),
            ("2", json!([[[22, 8, 9]]])),
            ("1", json!([[[28, 13, 14]]])),
            ("2", json!([[[29, 13, 14]]])),
            ("4", json!([[[30, 13, 18]]])),
        ]
    );
}

#[test]
fn each_selected_expression_keeps_its_own_arrow_to_the_caller() {
    let check = |path: &str, answers: &[(&str, &str, &str)]| {
        let p = draw(path);
        let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        let mut arrows: Vec<_> = marks(&doc, "arrow")
            .filter(|n| n.attribute("data-rv-to-label") == Some("caller"))
            .map(|n| {
                (
                    n.attribute("data-rv-line").unwrap(),
                    n.attribute("data-rv-label").unwrap(),
                    n.attribute("data-rv-ways").unwrap(),
                )
            })
            .collect();
        arrows.sort_by_key(|&(row, _, _)| row.parse::<usize>().unwrap());
        assert_eq!(arrows, answers, "{path}");
    };
    check(
        "87/pick_text",
        &[
            ("5", "s", "1"),
            ("6", "trim", "2"),
            ("12", "trim", "1"),
            ("13", "s", "2"),
            ("19", "s", "1"),
            ("20", "trim", "2"),
        ],
    );
    check(
        "87/an_ending",
        &[
            ("6", "s", "1"),
            ("7", "s[1..]", "2"),
            ("8", "trim", "4"),
            ("18", "part", "7"),
        ],
    );
    check(
        "87/first_two",
        &[
            ("6", "v[0]", "1"),
            ("7", "v[1]", "2"),
            ("13", "v[0]", "1"),
            ("16", "v[0]", "2"),
            ("17", "v[1]", "4"),
        ],
    );
    check(
        "87/a_short_label",
        &[
            ("6", "literal", "1"),
            ("8", "trim", "2"),
            ("14", "s", "1"),
            ("15", "trim", "2"),
        ],
    );
}
