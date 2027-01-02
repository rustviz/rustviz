//! Read each move or copy between two calls on the published timeline.
use super::{at, details, draw, marks, Document, Node};

pub(super) fn height(arrow: Node<'_, '_>) -> usize {
    arrow
        .first_element_child()
        .unwrap()
        .attribute("points")
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .split_once(',')
        .unwrap()
        .1
        .parse()
        .unwrap()
}

pub(super) fn from_column(doc: &Document<'_>, row: &str, first: &str, second: &str) {
    let arrow = |text| {
        marks(doc, "arrow")
            .find(|m| {
                m.attribute("data-rv-line") == Some(row)
                    && m.attribute("data-tooltip-text") == Some(text)
            })
            .unwrap()
    };
    let input = arrow(first);
    let result = arrow(second);
    assert_eq!(height(input), height(result));
    assert_eq!(
        input.attribute("data-rv-to"),
        result.attribute("data-rv-var")
    );
    let signs: Vec<_> = marks(doc, "fn")
        .filter(|s| {
            s.attribute("data-rv-line") == Some(row)
                && s.attribute("data-rv-var") == result.attribute("data-rv-var")
        })
        .collect();
    assert_eq!(signs.len(), 2);
    for s in signs {
        assert_eq!(
            s.attribute("data-tooltip-text"),
            result.attribute("data-rv-label")
        );
        assert_eq!(details(s)["pieces"][0], details(result)["pieces"][0]);
    }
    assert_eq!(details(input)["pieces"][1], details(result)["pieces"][0]);
}

#[test]
fn two_arrows_can_feed_one_call_and_a_chain_can_keep_going() {
    let p = draw("19/between_calls");
    assert!(p.get("notes").is_none(), "{:?}", p.get("notes"));
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let arrows = |row| {
        marks(&doc, "arrow")
            .filter(move |m| m.attribute("data-rv-line") == Some(row))
            .collect::<Vec<_>>()
    };
    let signs = |row| {
        marks(&doc, "fn")
            .filter(move |m| m.attribute("data-rv-line") == Some(row))
            .count()
    };
    let single = arrows("10");
    assert_eq!(single.len(), 1);
    assert_eq!(signs("10"), 2);
    assert_eq!(
        details(single[0])["pieces"],
        super::json!([[[10, 9, 21]], [[10, 4, 8]]])
    );
    for (row, target) in [("12", "push"), ("21", "both")] {
        let inputs: Vec<_> = arrows(row)
            .into_iter()
            .filter(|n| n.attribute("data-rv-to-label") == Some(target))
            .collect();
        assert_eq!(inputs.len(), 2);
        assert_eq!(height(inputs[0]), height(inputs[1]));
        assert_eq!(
            inputs[0].attribute("data-rv-to"),
            inputs[1].attribute("data-rv-to")
        );
        let stamps = marks(&doc, "fn")
            .filter(|&n| at(n, row, target))
            .map(|s| {
                s.last_element_child()
                    .unwrap()
                    .attribute("y")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap()
                    - 6
            })
            .collect::<Vec<_>>();
        let joined = height(inputs[0]);
        if target == "push" {
            let release = arrows(row)
                .into_iter()
                .find(|n| n.attribute("data-rv-event") == Some("end_borrow"))
                .unwrap();
            assert!(height(release) > joined);
            assert_eq!(stamps, [joined, joined, height(release)]);
        } else {
            assert_eq!(stamps, [joined, joined]);
        }
        assert_eq!(
            inputs[0].attribute("data-rv-event"),
            Some(if row == "12" { "borrow" } else { "move" })
        );
        assert_eq!(inputs[1].attribute("data-rv-event"), Some("move"));
    }
    from_column(
        &doc,
        "16",
        "s moves into keep.",
        "keep moves a String into take.",
    );
    let chain = arrows("17");
    assert_eq!(chain.len(), 3);
    assert_eq!(signs("17"), 4);
    for pair in chain.windows(2) {
        assert_eq!(height(pair[0]), height(pair[1]));
        assert_eq!(
            pair[0].attribute("data-rv-to"),
            pair[1].attribute("data-rv-var")
        );
        assert_ne!(
            pair[0].attribute("data-rv-var"),
            pair[1].attribute("data-rv-var")
        );
    }
    let copies = arrows("22");
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0].attribute("data-rv-event"), Some("copy"));
    assert!(at(copies[0], "22", "position"));
    assert_eq!(copies[0].attribute("data-rv-to-label"), Some("send"));
    assert_eq!(signs("37"), 1);
    assert!(arrows("37").is_empty());
    assert_eq!(signs("38"), 3);
    let tmp = marks(&doc, "temporary").next().unwrap();
    assert!(arrows("38")
        .iter()
        .any(|n| n.attribute("data-rv-to") == tmp.attribute("data-rv-var")));
}

#[test]
fn each_end_of_a_multiline_result_uses_its_own_call() {
    let p = draw("19/between_calls");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    // Each result waits for its own closing parenthesis.
    let mut transfers =
        marks(&doc, "arrow").filter(|&n| at(n, "27", "keep") || at(n, "28", "keep"));
    let first = transfers.next().unwrap();
    let next = transfers.next().unwrap();
    assert!(transfers.next().is_none());
    assert_eq!(first.attribute("data-rv-to"), next.attribute("data-rv-var"));
    assert_eq!(details(first)["pieces"][1], details(next)["pieces"][0]);
    assert_eq!(details(first)["pieces"][1], super::json!([[26, 9, 13]]));
    assert_eq!(details(first)["pieces"][0], super::json!([[27, 8, 12]]));
    assert!(at(first, "27", "keep") && at(next, "28", "keep"));
    assert!(height(first) < height(next));
}

#[test]
fn two_anonymous_inputs_have_separate_signs_in_source_order() {
    let p = draw("19/call_order");
    assert!(p.get("notes").is_none(), "{:?}", p.get("notes"));
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let x = |row: &str, name: &str| {
        let sign = marks(&doc, "fn").find(|&n| at(n, row, name)).unwrap();
        sign.last_element_child()
            .unwrap()
            .attribute("x")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    for (row, first, receiver, second, mode) in [
        ("10", "String::from", "label", "corner", "move"),
        ("11", "corner", "pin", "String::from", "copy"),
        ("12", "keep", "label", "corner", "move"),
    ] {
        let mut args = marks(&doc, "arrow").filter(|a| {
            a.attribute("data-rv-line") == Some(row)
                && a.attribute("data-rv-to-label") == Some(receiver)
        });
        let a = args.next().unwrap();
        let b = args.next().unwrap();
        assert!(args.next().is_none());
        assert_eq!(height(a), height(b));
        assert_eq!(a.attribute("data-rv-event"), Some(mode));
        assert_ne!(a.attribute("data-rv-event"), b.attribute("data-rv-event"));
        let hits: Vec<_> = marks(&doc, "fn")
            .filter(|&m| at(m, row, receiver))
            .map(|s| {
                s.last_element_child()
                    .unwrap()
                    .attribute("x")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap()
            })
            .collect();
        let [a, b] = hits[..] else {
            panic!("wrong number of arrivals")
        };
        assert!(x(row, first) < a && a < x(row, second) && x(row, second) < b);
    }
    assert!(x("12", "String::from") < x("12", "keep"));
    assert!(x("26", "String::from") < x("26", "corner"));
}

#[test]
fn a_reservation_before_an_if_leaves_room_for_a_read_inside() {
    let p = draw("84/add_a_word");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let dots: Vec<_> = marks(&doc, "dot")
        .filter(|m| {
            m.attribute("data-rv-label") == Some("note")
                && matches!(m.attribute("data-rv-line"), Some("4" | "5" | "10"))
        })
        .map(|m| {
            (
                m.attribute("data-rv-line").unwrap(),
                m.attribute("data-rv-ways").unwrap(),
                m.attribute("data-tooltip-text").unwrap(),
                details(m)["pieces"].clone(),
            )
        })
        .collect();
    assert_eq!(dots, [
        ("4", "3", "push_str reserves a mutable borrow of note. The reservation still allows reads.", serde_json::json!([[[4, 4, 8]], [[4, 9, 17]]])),
        ("5", "1", "len borrows note immutably until it returns. After that, note is still borrowed.", serde_json::json!([[[5, 16, 20]], [[5, 21, 24]]])),
        ("10", "3", "push_str borrows note mutably for the call. That borrow ends when push_str returns.", serde_json::json!([[[4, 9, 17]], [[4, 4, 8]]])),
    ]);
}

#[test]
fn two_choices_keep_their_own_argument_and_ways() {
    let p = draw("84/two_pages");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let reads: Vec<_> = marks(&doc, "arrow")
        .filter(|m| m.attribute("data-rv-to-label") == Some("compare"))
        .map(|m| {
            (
                m.attribute("data-rv-line").unwrap(),
                m.attribute("data-rv-label").unwrap(),
                m.attribute("data-rv-ways").unwrap(),
            )
        })
        .collect();
    assert_eq!(
        reads,
        [
            ("9", "a", "3"),
            ("9", "b", "c"),
            ("11", "b", "5"),
            ("12", "a", "a")
        ]
    );
}

#[test]
fn a_literal_argument_has_one_sign_on_each_arm() {
    let p = draw("83/read_a_number");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let signs: Vec<_> = marks(&doc, "fn")
        .filter(|s| s.attribute("data-rv-label") == Some("say"))
        .collect();
    assert_eq!(signs.len(), 5);
    for ((line, start, end, call, indent, ways), s) in [
        (9, 13, 19, 8, 4, "1"),
        (10, 13, 18, 8, 4, "2"),
        (11, 13, 19, 8, 4, "4"),
        (16, 19, 23, 16, 4, "1"),
        (16, 33, 37, 16, 4, "2"),
    ]
    .into_iter()
    .zip(signs)
    {
        assert_eq!(s.attribute("data-rv-ways"), Some(ways));
        assert_eq!(
            s.attribute("data-tooltip-text"),
            Some(match (line, ways) {
                (16, "1") => "The if block supplies a string literal of type &str to say.",
                (16, "2") => "The else branch supplies a string literal of type &str to say.",
                _ => "This arm supplies a string literal of type &str to say.",
            })
        );
        assert_eq!(
            details(s)["pieces"],
            serde_json::json!([[[line, start, end]], [[call, indent, indent + 3]]])
        );
    }
}

#[test]
fn a_chosen_argument_can_forward_a_result_or_outlive_its_arm() {
    let p = draw("83/read_a_page");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let passing=marks(&doc,"fn").find(|n| n.attribute("data-tooltip-text")==Some("The immutable reference that page returns is passed to page. Using it keeps back borrowed.")).unwrap();
    assert_eq!(
        details(passing)["pieces"],
        serde_json::json!([[[9, 8, 12]], [[6, 15, 19]], [[9, 13, 18]]])
    );
    let mut ignored = marks(&doc, "fn").filter(|n| {
        n.attribute("data-tooltip-text")
            == Some("The immutable reference that page returns isn’t used.")
    });
    assert_eq!(ignored.next().unwrap().attribute("data-rv-ways"), Some("3"));
    assert!(ignored.next().is_none());

    let p = draw("83/give_a_point");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (arm, name, line) in [("1", "home", 9), ("2", "away", 11)] {
        let mut arrows = marks(&doc, "arrow").filter(|n| {
            n.attribute("data-rv-ways") == Some(arm)
                && n.attribute("data-rv-to-label") == Some(name)
                && n.attribute("data-rv-event") == Some("end_borrow")
        });
        let end = arrows.next().unwrap();
        assert!(arrows.next().is_none());
        assert!(at(end, "12", "point"));
        assert_eq!(
            details(end)["pieces"],
            serde_json::json!([[[8, 4, 9]], [[line, 13, 17]]])
        );
    }
}

#[test]
fn an_anchor_cannot_pull_a_pair_ahead_of_its_predecessor() {
    let p = draw("19/arrivals");
    assert!(p.get("notes").is_none(), "{:?}", p.get("notes"));
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let incoming = |row| {
        marks(&doc, "arrow")
            .filter(move |n| {
                n.attribute("data-rv-line") == Some(row)
                    && n.attribute("data-rv-to").unwrap().starts_with('f')
            })
            .map(|n| {
                let points = n
                    .first_element_child()
                    .unwrap()
                    .attribute("points")
                    .unwrap()
                    .split([' ', ','])
                    .map(|x| x.parse::<usize>().unwrap())
                    .collect::<Vec<_>>();
                let [from, y, to, _] = points[..] else {
                    panic!()
                };
                (y, to, from)
            })
            .collect::<Vec<_>>()
    };
    for row in ["9", "13", "17", "21", "25", "33", "42", "47", "51", "56"] {
        let arrows = incoming(row);
        assert!(arrows.len() >= 2, "{row}");
        assert!(arrows.windows(2).all(|pair| pair[0] < pair[1]), "{row}");
        let mut end = 0;
        for (_, to, from) in arrows {
            if from < to {
                assert!(from >= end + 20 && to - from == 24, "{row}");
                end = to;
            }
        }
    }
    let fixed = incoming("29");
    assert_eq!(fixed.len(), 2);
    assert_eq!(fixed[0].0, fixed[1].0);
    assert!(fixed[0].1 > fixed[1].1);
    let middle = incoming("17");
    assert!(middle[0].0 < middle[1].0 && middle[1].0 == middle[2].0);
    let signs = |row| {
        marks(&doc, "fn")
            .filter(|s| s.attribute("data-rv-line") == Some(row))
            .count()
    };
    assert_eq!(signs("13"), 6); // three pairs, one continuation, one result
    assert_eq!(signs("47"), 3);
    assert_eq!(signs("51"), 4); // separated by closing the block
    assert_eq!(signs("56"), 4); // first input on the preceding row
    assert_eq!(signs("60"), 3); // both supplies precede the close
}
