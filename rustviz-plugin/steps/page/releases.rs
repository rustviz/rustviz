//! Read the incidence of a displayed end on each visit, including
//! through a common call and through a later, unrelated fork.
use super::*;

fn arrows<'a>(d: &'a Document<'a>, line: &str) -> Vec<Node<'a, 'a>> {
    marks(d, "arrow")
        .filter(|n| {
            n.attribute("data-rv-line") == Some(line)
                && n.attribute("data-rv-event") == Some("end_borrow")
        })
        .collect()
}

fn support(n: Node<'_, '_>) -> u64 {
    u64::from_str_radix(n.attribute("data-rv-ways").unwrap(), 16).unwrap()
}

fn links(n: Node<'_, '_>) -> Vec<u64> {
    let d = details(n);
    d["items"][0]["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            d["pieces"][p.as_u64().unwrap() as usize - 1][0][0]
                .as_u64()
                .unwrap()
        })
        .collect()
}

#[test]
fn a_waiting_argument_and_an_arm_can_send_the_same_address() {
    let page = draw("109/already_saved");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, call, origins) in [
        (
            "7",
            "two",
            json!([[[7, 4, 7]], [[6, 13, 14]], [[7, 8, 9]], [[7, 30, 31]]]),
        ),
        (
            "17",
            "three",
            json!([[[14, 4, 9]], [[13, 13, 14]], [[14, 10, 11]], [[14, 32, 33]]]),
        ),
        (
            "38",
            "show",
            json!([[[35, 4, 8]], [[34, 12, 13]], [[35, 9, 10]], [[37, 15, 19]]]),
        ),
    ] {
        let ends = arrows(&d, row);
        assert_eq!(ends.len(), 2);
        for owner in ["a", "b"] {
            let back = ends
                .iter()
                .find(|n| n.attribute("data-rv-to-label") == Some(owner))
                .unwrap();
            assert!(at(*back, row, call));
            assert_eq!(support(*back), if owner == "a" { 1 } else { 3 });
            if owner == "b" {
                let d = details(*back);
                assert_eq!(d["pieces"], origins);
                assert_eq!(d["items"][0]["pieces"], json!([1, 2, 3, 1, 2, 3, 4]));
            }
        }
    }
    for (name, words) in [
        ("b", "b is borrowed immutably by three."),
        ("a", "a may be borrowed immutably by three."),
    ] {
        let line = marks(&d, "line").find(|&n| at(n, "15", name)).unwrap();
        assert_eq!(support(line), 3);
        assert!(line
            .attribute("data-tooltip-text")
            .unwrap()
            .starts_with(words));
    }
    // When the first input changes to &a the first arm has no
    // remaining use of p. Only the other arm returns b from three.
    for (row, name, ways) in [("24", "p", 1), ("27", "three", 2)] {
        let end = arrows(&d, row)
            .into_iter()
            .find(|n| n.attribute("data-rv-to-label") == Some("b"))
            .unwrap();
        assert!(at(end, row, name));
        assert_eq!(support(end), ways);
    }
}

#[test]
fn a_separate_end_returns_to_the_owner_on_exactly_the_visits_of_the_loan() {
    let page = draw("107/back_to_owner");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(arrows(&d, "6").len(), 2);
    assert_eq!(arrows(&d, "11").len(), 1);
    for (row, call, owner, ways, pieces) in [
        (
            "6",
            "say",
            "a",
            Some("1"),
            json!([[[6, 4, 7]], [[6, 16, 17]]]),
        ),
        (
            "6",
            "say",
            "b",
            Some("2"),
            json!([[[6, 4, 7]], [[6, 28, 29]]]),
        ),
        (
            "11",
            "v[i]",
            "v",
            None,
            json!([[[11, 8, 9]], [[11, 12, 13]]]),
        ),
    ] {
        let open = marks(&d, "arrow")
            .find(|&m| at(m, row, owner) && m.attribute("data-rv-event") == Some("borrow"))
            .unwrap();
        let end = arrows(&d, row)
            .into_iter()
            .find(|m| m.attribute("data-rv-to-label") == Some(owner))
            .unwrap();
        assert!(at(end, row, call));
        assert_eq!(end.attribute("data-rv-var"), open.attribute("data-rv-to"));
        assert_eq!(end.attribute("data-rv-to"), open.attribute("data-rv-var"));
        assert_eq!(end.attribute("data-rv-ways"), ways);
        assert_eq!(open.attribute("data-rv-ways"), ways);
        assert!(end
            .children()
            .any(|n| n.attribute("stroke-dasharray") == Some("5 3")));
        assert_eq!(details(end)["pieces"], pieces);
        let mut dots =
            marks(&d, "dot").filter(|&m| at(m, row, owner) && details(m) == details(end));
        assert_eq!(dots.next().unwrap().attribute("data-rv-ways"), ways);
        assert!(dots.next().is_none());
    }
    // A direct call with no intervening action still takes one arrow.
    let direct = marks(&d, "arrow")
        .filter(|n| n.attribute("data-rv-line") == Some("16"))
        .collect::<Vec<_>>();
    assert_eq!(direct.len(), 1);
    assert_eq!(direct[0].attribute("data-rv-event"), Some("borrow"));
    assert_eq!(direct[0].attribute("data-rv-to-label"), Some("say"));
}

#[test]
fn two_arms_choose_red_and_only_one_borrow_ends() {
    let page = draw("68/teams");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let all = arrows(&d, "7");
    assert_eq!(all.len(), 2);
    for (name, visits, rows) in [("red", 5, vec![7, 3, 7, 5]), ("blue", 2, vec![7, 4])] {
        let arrow = *all
            .iter()
            .find(|n| n.attribute("data-rv-to-label") == Some(name))
            .unwrap();
        assert_eq!(links(arrow), rows);
        assert_eq!(arrow.attribute("data-rv-label"), Some("score"));
        let mut owner = marks(&d, "dot").filter(|&n| at(n, "7", name));
        let dot = owner.next().unwrap();
        assert!(owner.next().is_none());
        let mut send = marks(&d, "dot").filter(|&n| at(n, "7", "score") && support(n) == visits);
        let sender = send.next().unwrap();
        assert!(send.next().is_none());
        for m in [arrow, dot, sender] {
            assert_eq!(support(m), visits);
            assert_eq!(details(m), details(arrow));
            assert_eq!(
                details(m)["items"][0]["text"],
                format!("score isn’t used after L7, so this mutable borrow of {name} ends here.")
            );
        }
    }
}

#[test]
fn preserve_dependent_order_and_align_independent_ends() {
    let page = draw("68/several_ends");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let reversed = arrows(&d, "14");
    assert_eq!(reversed.len(), 6);
    for (bit, expected) in [
        (1, [("q", 8), ("p", 7), ("a", 6)]),
        (2, [("p", 12), ("q", 11), ("b", 10)]),
    ] {
        let mut path = reversed.iter().copied().filter(|&m| support(m) & bit != 0);
        for (name, issue) in expected {
            let m = path.next().unwrap();
            assert_eq!(support(m), bit);
            assert_eq!(m.attribute("data-rv-to-label"), Some(name));
            assert_eq!(links(m), [14, issue]);
            if matches!(name, "p" | "q") {
                assert!(m
                    .attribute("data-tooltip-text")
                    .unwrap()
                    .ends_with(&format!(
                        "the mutable borrow of what {name} points to on L{issue} ends here."
                    )));
            }
        }
        assert!(path.next().is_none());
    }
    let parallel = arrows(&d, "27");
    assert_eq!(parallel.len(), 2);
    for (name, x, y) in [("a", 21, 25), ("b", 22, 24)] {
        let m = *parallel
            .iter()
            .find(|n| n.attribute("data-rv-to-label") == Some(name))
            .unwrap();
        assert_eq!(support(m), 3);
        assert_eq!(links(m), [27, x, 27, 27, y, 27]);
    }
    // Both visits here owe two ends of a. A common owner and the
    // same returning call do not license removing either one.
    let duplicate = arrows(&d, "40");
    assert_eq!(duplicate.len(), 2);
    for (m, (x, y)) in duplicate.into_iter().zip([(34, 37), (35, 38)]) {
        assert_eq!(support(m), 3);
        assert_eq!(links(m), [40, x, 40, 40, y, 40]);
        assert_eq!(
            m.attribute("data-tooltip-text").unwrap(),
            format!("pair has returned, so the immutable borrow of a on L{x} or L{y} ends here.")
        );
    }
    let common = arrows(&d, "51");
    assert_eq!(common.len(), 1);
    assert_eq!(support(common[0]), 15);
    assert_eq!(
        links(common[0]),
        [51, 46, 51, 51, 51, 46, 51, 51, 51, 44, 51, 51, 51, 44, 51, 51]
    );
}

#[test]
fn a_return_arrow_requires_an_address_even_when_the_owner_is_common() {
    for (file, rows) in [
        (
            "68/changed_base",
            vec![("16", "a", 3, 2, vec![16, 10, 10, 16, 10])],
        ),
        (
            "68/same_end",
            vec![
                ("10", "a", 3, 1, vec![10, 2, 10, 10, 2, 3, 10]),
                ("10", "b", 3, 2, vec![10, 3, 3, 10, 10, 3, 10]),
                ("21", "a", 10, 8, vec![21, 14, 14, 22, 21, 14, 14, 22]),
                ("21", "b", 10, 2, vec![21, 15, 14, 22, 21, 15, 14, 22]),
                ("33", "a", 3, 2, vec![33, 27, 27, 33, 33, 27, 33]),
            ],
        ),
    ] {
        let page = draw(file);
        let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        for (line, name, visits, actual, evidence) in rows {
            let mut dots = marks(&d, "dot").filter(|&n| at(n, line, name));
            let dot = dots.next().unwrap();
            assert!(dots.next().is_none());
            assert_eq!(support(dot), visits);
            assert_eq!(links(dot), evidence);
            let fact = &details(dot)["items"][0]["fact"];
            assert_eq!(fact["ReleaseOn"][2], 1u64 << visits.trailing_zeros());
            let mut returns = arrows(&d, line)
                .into_iter()
                .filter(|n| n.attribute("data-rv-to-label") == Some(name));
            let ret = returns.next().unwrap();
            assert!(returns.next().is_none());
            assert_eq!(support(ret), actual);
            assert_eq!(&details(ret)["items"][0]["fact"], fact);
            let role = if ret.attribute("data-rv-label") == Some("read") {
                "fn"
            } else {
                "dot"
            };
            let mut sources = marks(&d, role).filter(|n| {
                n.attribute("data-rv-line") == Some(line)
                    && n.attribute("data-rv-var") == ret.attribute("data-rv-var")
                    && support(*n) == actual
            });
            let sender = sources.next().unwrap();
            assert!(sources.next().is_none());
            if role == "fn" {
                assert!(dot
                    .attribute("data-tooltip-text")
                    .unwrap()
                    .starts_with("read has returned, so "));
            } else {
                assert_eq!(details(ret), details(sender));
            }
        }
    }
}

// Follow the argument of each returned reference. One list of
// source lines alone cannot distinguish the two a's in pick.
#[test]
fn calls_keep_the_input_column_on_each_arm() {
    for (name, row, cases) in [
        (
            "77/swapped_titles",
            "13",
            vec![
                ("a", 3, vec![(9, 19), (11, 15)]),
                ("b", 3, vec![(9, 15), (11, 19)]),
            ],
        ),
        (
            "77/one_or_two",
            "13",
            vec![
                ("a", 3, vec![(9, 14), (11, 14)]),
                ("a", 1, vec![(9, 18)]),
                ("b", 2, vec![(11, 18)]),
            ],
        ),
        (
            "77/two_views_of_a_line",
            "9",
            vec![("line", 3, vec![(5, 8), (7, 8)])],
        ),
    ] {
        let page = draw(name);
        let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let ends = arrows(&d, row);
        assert_eq!(ends.len(), cases.len(), "{name}");
        for (owner, ways, positions) in cases {
            let mut payments = ends
                .iter()
                .copied()
                .filter(|&n| n.attribute("data-rv-to-label") == Some(owner) && support(n) == ways);
            let arrow = payments.next().unwrap();
            assert!(payments.next().is_none());
            let mut dots = marks(&d, "dot").filter(|&n| at(n, row, owner) && support(n) == ways);
            let dot = dots.next().unwrap();
            assert!(dots.next().is_none());
            let word = details(arrow);
            assert_eq!(word, details(dot));
            assert_eq!(arrow.attribute("data-rv-label"), Some("println!"));
            let refs = word["items"][0]["pieces"].as_array().unwrap();
            assert_eq!(refs.len(), 3 * positions.len());
            let site = |r: &Value| word["pieces"][r.as_u64().unwrap() as usize - 1][0].clone();
            let line: usize = row.parse().unwrap();
            for (part, (n, x)) in refs.chunks_exact(3).zip(positions) {
                assert_eq!(site(&part[0]), json!([line, 4, 12]));
                assert_eq!(site(&part[1]), json!([n, x, x + owner.len()]));
                assert_eq!(site(&part[2])[0], line);
            }
        }
    }
}

#[test]
fn an_input_lifetime_can_reach_a_call_without_a_local_return_arrow() {
    let page = draw("77/incoming_number");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (line, origin) in [(16, 10), (26, 20)] {
        let row = line.to_string();
        let mut dots = marks(&d, "dot").filter(|&m| at(m, &row, "n"));
        let dot = dots.next().unwrap();
        assert!(dots.next().is_none());
        assert_eq!(support(dot), 3);
        assert_eq!(links(dot), [line, origin, origin, line, line, origin, line]);
        let all = arrows(&d, &row);
        assert_eq!(all.len(), if line == 16 { 1 } else { 2 });
        let arrow = *all
            .iter()
            .find(|m| m.attribute("data-rv-to-label") == Some("n"))
            .unwrap();
        assert_eq!(support(arrow), 2);
        assert_eq!(links(arrow), [line, origin, line]);
        let identity = |m| details(m)["items"][0]["fact"].clone();
        assert_eq!(identity(dot), identity(arrow));
        assert_eq!(identity(dot)["ReleaseOn"][2], 1);
        if line == 26 {
            let extra = *all
                .iter()
                .find(|m| m.attribute("data-rv-to-label") == Some("extra"))
                .unwrap();
            assert_eq!(support(extra), 3);
            assert_eq!(links(extra), [26, 26, 26]);
        }
    }
}

#[test]
fn a_direct_payment_does_not_disappear_from_the_shared_order() {
    let page = draw("68/direct_order");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for line in ["3", "10"] {
        let transfers = arrows(&d, line);
        assert_eq!(transfers.len(), 2);
        for (&m, (name, visits)) in transfers.iter().zip([("a", 2), ("b", 1)]) {
            assert_eq!(m.attribute("data-rv-to-label"), Some(name));
            assert_eq!(support(m), visits);
        }
        let mut direct = marks(&d, "arrow")
            .filter(|&m| at(m, line, "a") && m.attribute("data-rv-event") == Some("borrow"));
        let paid = direct.next().unwrap();
        assert!(direct.next().is_none());
        assert_eq!(support(paid), 3);
        assert_eq!(
            paid.attribute("data-tooltip-text"),
            Some("pair borrows a immutably until it returns.")
        );
    }
}
