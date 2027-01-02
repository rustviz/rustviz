//! At the end of an arm the next written token can be the end of
//! a completely different operation. Insert one read at a time and
//! check both the public date and the compiler's answer.
use super::super::{check_compiler, trace};
use super::*;

fn change(src: &str, line: usize, replacement: &str, errors: &[(&str, u64, u64)]) {
    let mut lines: Vec<_> = src.lines().collect();
    lines[line - 1] = replacement;
    check_compiler(&lines.join("\n"), errors);
}

#[test]
fn a_receiver_and_a_whole_call_start_together() {
    let source = include_str!("../115/receiver.rs");
    let p = draw("115/receiver");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (expr, receiver, target) in [
        ("text.len()", "text", "show"),
        ("word.len()", "word", "pair"),
        ("piece\n            .len()", "piece", "push"),
    ] {
        let start = source.find(expr).unwrap();
        let key = |len: usize, op| json!({"At": [start, start + len, op]});
        let one = |kind, name, expected| {
            let mut matching = marks(&d, kind).filter(|&m| {
                m.attribute("data-rv-label") == Some(name)
                    && details(m)["items"][0]["fact"] == expected
            });
            let mark = matching.next().unwrap();
            assert!(matching.next().is_none());
            let links = details(mark);
            assert_eq!(links["items"][0]["pieces"], json!([1, 2]));
            (mark.attribute("data-rv-ways").unwrap(), links)
        };
        let read = key(receiver.len(), "Read");
        let (domain, operand) = one("arrow", receiver, read.clone());
        let (also, dot) = one("dot", receiver, read);
        assert_eq!((domain, &operand), (also, &dot));
        let (used, result) = one("fn", target, key(expr.len(), "Save"));
        assert_eq!(used, domain);
        assert_eq!(result["pieces"][0][0][0], operand["pieces"][0][0][0]);
        assert_eq!(result["pieces"][0][0][1], operand["pieces"][0][0][1]);
        assert_ne!(result["pieces"][0], operand["pieces"][0]);
        assert_ne!(result["pieces"][1], operand["pieces"][1]);
    }
}

#[test]
fn one_receiving_sign_for_an_arm_copying_through_a_pointer() {
    let page = draw("110/from_pointer");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, ways, words, links) in [
        (
            "7",
            "2",
            "b is copied into two through p.",
            json!([[[7, 30, 31]], [[7, 4, 7]], [[5, 27, 28]]]),
        ),
        (
            "14",
            "1",
            "What p points to is copied into two.",
            json!([[[14, 17, 18]], [[13, 4, 7]]]),
        ),
        (
            "20",
            "1",
            "What p points to is copied into two.",
            json!([[[20, 20, 21]], [[20, 4, 7]]]),
        ),
    ] {
        let parts = |kind, name| {
            let mut found = marks(&d, kind)
                .filter(|&n| at(n, row, name) && n.attribute("data-rv-ways") == Some(ways));
            let one = found.next().unwrap();
            assert!(found.next().is_none());
            assert_eq!(one.attribute("data-tooltip-text"), Some(words));
            assert_eq!(details(one)["pieces"], links);
            one
        };
        let dot = parts("dot", "p");
        assert!(dot.children().any(|n| n.has_tag_name("path")));
        let arrow = parts("arrow", "p");
        assert_eq!(arrow.attribute("data-rv-event"), Some("copy"));
        let sign = parts("fn", "two");
        assert_eq!(arrow.attribute("data-rv-to"), sign.attribute("data-rv-var"));
        assert_eq!(details(dot), details(arrow));
        assert_eq!(details(sign), details(arrow));
    }
    // A forwarded scalar and a literal have no incoming arrow.
    for (row, words) in [
        ("15", "This arm supplies an i32 to two."),
        ("20", "The else branch supplies an i32 to two."),
    ] {
        let mut signs = marks(&d, "fn")
            .filter(|&m| at(m, row, "two") && m.attribute("data-rv-ways") == Some("2"));
        assert_eq!(
            signs.next().unwrap().attribute("data-tooltip-text"),
            Some(words)
        );
        assert!(signs.next().is_none());
        assert!(
            !marks(&d, "arrow").any(|m| m.attribute("data-rv-line") == Some(row)
                && m.attribute("data-rv-to-label") == Some("two")
                && m.attribute("data-rv-ways") == Some("2"))
        );
    }
}

#[test]
fn call_before_a_grouped_test() {
    let page = draw("35/call_and_test");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let tracks = last_tracks(&code);
    let join = marks(&doc, "fork")
        .find(|n| n.attribute("data-rv-label") == Some("s"))
        .unwrap();
    let split = join
        .first_element_child()
        .unwrap()
        .attribute("cy")
        .unwrap()
        .parse::<usize>()
        .unwrap();
    assert!(tracks[6] < split && split <= tracks[7]);
    assert!(
        marks(&doc, "arrow").any(|m| m.attribute("data-rv-line") == Some("6")
            && m.attribute("data-tooltip-text")
                .unwrap()
                .contains("ready borrows s"))
    );
    for row in trace("checked", "35/call_and_test").into_iter().skip(2) {
        for path in row["values"]["Ok"].as_array().unwrap() {
            let h = &path["value"];
            let turn = &h["turns"][0];
            let call = turn["input"]["From"].as_u64().unwrap() as usize;
            let end = &h["events"][call - 1];
            assert_eq!(end["op"], "Complete");
            assert_eq!(
                end["row"].as_u64().unwrap() + 1,
                turn["fork"]["test"]["last"]
            );
        }
    }
    // The first borrow has ended. In again the later call in
    // the block still needs the reference.
    let src = include_str!("../35/call_and_test.rs");
    let edit = ", { let _ = &mut s; }).0 {";
    change(src, 7, edit, &[]);
    change(src, 15, edit, &[("E0502", 15, 13)]);
}

#[test]
fn supplying_the_value_joining_and_assigning_are_three_dates() {
    let page = draw("35/join_and_store");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let rows = trace("checked", "35/join_and_store");
    assert_eq!(rows.len(), 2);
    for (r, (join, delivery)) in rows.iter().zip([(10usize, 11), (22, 22)]) {
        let paths = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(paths.len(), 2);
        for (i, p) in paths.iter().enumerate() {
            let h = &p["value"];
            let t = &h["turns"][0];
            assert_eq!(t["fork"]["join"], join);
            assert_eq!(t["fork"]["extent"]["last"], delivery);
            let events = h["events"].as_array().unwrap();
            let save = events.iter().position(|e| e["op"] == "Save").unwrap();
            assert_eq!(events[save]["row"], join - 3 + 2 * i);
            assert_eq!(events[save + 1]["op"], "Drop");
            assert_eq!(events[save + 2]["input"]["From"], save);
            for e in &events[save + 1..=save + 2] {
                assert_eq!(e["row"], delivery);
            }
        }
        assert!(marks(&doc, "dot").any(|m| at(m, &delivery.to_string(), "s")
            && m.attribute("data-rv-drop") == Some("true")
            && m.attribute("data-rv-ways") == Some("3")));
    }
    let src = include_str!("../35/join_and_store.rs");
    let edit = ", { let _ = &r; }).0;";
    change(src, 11, edit, &[]);
    change(src, 23, edit, &[("E0506", 17, 23)]);
    change(
        include_str!("../35/old_address.rs"),
        24,
        ", { let _ = &old; }).0;",
        &[("E0505", 19, 24)],
    );
}

#[test]
fn read_the_two_lines_beside_the_same_text() {
    let page = draw("35/ink_on_arms");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let tracks = last_tracks(&code);
    // Only the arm containing the row start gives an answer.
    // On the closing brace of the if, the else has not begun.
    for (row, left, right) in [
        (8, Some("full_privilege"), None),
        (9, Some("partial_privilege"), None),
        (10, Some("full_privilege"), None),
        (11, None, Some("full_privilege")),
        (12, None, Some("full_privilege")),
        (13, None, Some("full_privilege_uninit")),
        (14, None, Some("full_privilege_uninit")),
    ] {
        let before = tracks[row - 1];
        for (ways, state) in [("1", left), ("2", right)] {
            let mut segments = marks(&doc, "rail")
                .chain(marks(&doc, "line"))
                .filter(|m| {
                    m.attribute("data-rv-label") == Some("book")
                        && m.attribute("data-rv-ways") == Some(ways)
                })
                .filter(|&m| {
                    let (a, b) = ends(m);
                    a <= before && before < b
                });
            let mark = segments
                .next()
                .unwrap_or_else(|| panic!("no line {row} on {ways}"));
            assert!(segments.next().is_none());
            assert_eq!(
                mark.attribute("data-rv-state"),
                state,
                "row {row} on {ways}"
            );
            assert_eq!(mark.attribute("opacity"), state.is_none().then_some("0.32"));
        }
    }
    let src = include_str!("../35/ink_on_arms.rs");
    change(src, 8, "{ let _ = &mut book; &book }", &[]);
    change(src, 12, "{ let _ = &mut book; book }", &[]);
    change(src, 14, "let _ = &book; }", &[("E0382", 14, 12)]);
}

#[test]
fn grouped_activation_has_its_own_date() {
    let original = include_str!("../35/a_reserved_borrow.rs");
    let src = original
        .replace("v.push(", "(v.push(")
        .replace(");", ")\n        );");
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("append.rs");
    std::fs::write(&path, &src).unwrap();
    let page = output("page", "append", &path);
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&doc, "arrow").any(|a| at(a, "9", "push")
        && a.attribute("data-tooltip-text")
            == Some("push borrows v mutably for the call. That borrow ends when push returns.")));
    assert!(
        marks(&doc, "line").any(|m| m.attribute("data-rv-label") == Some("old")
            && m.attribute("data-tooltip-text")
                == Some("v may have been borrowed mutably once push’s arguments were ready, on L9, so you can’t use old."))
    );
    change(&src, 8, "{ let _ = &old; count(old) }", &[]);
    change(&src, 10, ", { let _ = &old; }).0;", &[("E0502", 7, 10)]);
}

#[test]
fn an_entry_release_is_not_the_next_assignment() {
    let page = draw("41/first_write");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let rows = super::super::checked("41/first_write");
    // A write on entry, one after a skip and one after two
    // releases on entry to a wildcard arm.
    for (body, leg, at, store, count) in [(1, 0, 5, 6, 1), (2, 1, 14, 17, 1), (3, 2, 26, 27, 2)] {
        let h = &rows[body]["values"]["Ok"][leg]["value"];
        let k = h["turns"][0]["start"].as_u64().unwrap() as usize;
        let e = &h["events"][k];
        assert_eq!(e["op"], "Write");
        assert_eq!(e["row"], store);
        let ends = h["shared"]["ends"].as_array().unwrap();
        assert_eq!(ends.iter().filter(|end| end["turn"] == 0).count(), count);
        let facts = |line: u64, kind: &str| {
            marks(&doc, "dot")
                .filter(|m| {
                    m.attribute("data-rv-label") == Some("points")
                        && m.attribute("data-rv-line").unwrap().parse::<u64>().unwrap() == line
                })
                .map(|m| {
                    details(m)["items"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|i| !i["fact"][kind].is_null())
                        .count()
                })
                .sum::<usize>()
        };
        assert_eq!(facts(at, "ReleaseAt"), count);
        assert_eq!(facts(store, "At"), 1);
    }
}

#[test]
fn beside_a_skip_or_a_one_line_arm() {
    let page = draw("47/which_line");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (name, ways) in [("parcel", "2"), ("item", "1"), ("item", "4")] {
        let mut found = false;
        for line in marks(&doc, "rail").chain(marks(&doc, "line")).filter(|m| {
            m.attribute("data-rv-ways") == Some(ways) && m.attribute("data-rv-label") == Some(name)
        }) {
            assert_eq!(line.attribute("data-rv-kind"), Some("rail"));
            assert_eq!(line.attribute("opacity"), Some("0.32"));
            assert!(!line.has_attribute("data-rv-state"));
            found = true;
        }
        assert!(found, "{name} on {ways}");
    }
    for (name, ways, after, before) in [("parcel", "1", "5", "7"), ("item", "2", "16", "17")] {
        assert!(
            marks(&doc, "line").any(|n| n.attribute("data-rv-ways") == Some(ways)
                && n.attribute("data-rv-label") == Some(name)
                && n.attribute("data-rv-state") == Some("full_privilege_uninit")
                && n.attribute("data-rv-line") == Some(after)
                && n.attribute("data-rv-line-end") == Some(before)
                && n.attribute("data-tooltip-text")
                    .unwrap()
                    .contains(&format!("{name} moved on L{after}")))
        );
    }
    let src = include_str!("../47/which_line.rs");
    change(src, 6, "let _ = &parcel;", &[("E0382", 6, 5)]);
    change(src, 17, "let _ = &item; }", &[("E0382", 17, 16)]);
}

#[test]
fn construction_heads_have_one_number_across_their_visits() {
    for f in ["58/products", "58/ordering", "58/numbering", "58/excerpt"] {
        for r in super::super::checked(f) {
            assert_eq!(r["decision"], "Inside", "{}", r["name"]);
        }
        let page = draw(f);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        assert!(marks(&doc, "build").count() > 0);
        for n in marks(&doc, "build") {
            let data = details(n);
            let facts = data["items"].as_array().unwrap();
            if let Some(head) = facts.last().unwrap()["fact"]["ResultType"].as_u64() {
                let key = n.attribute("data-rv-var").unwrap();
                assert_eq!(key.split_once('-').unwrap().1, head.to_string());
            }
        }
        match f {
            "58/ordering" => {
                for row in ["12", "18"] {
                    let d = marks(&doc, "dot").find(|&n| at(n, row, "x")).unwrap();
                    assert_eq!(d.attribute("data-rv-ways"), Some("3"));
                    assert_eq!(d.attribute("data-rv-drop-ways"), Some("2"));
                    assert_eq!(
                        d.attribute("data-tooltip-text"),
                        Some(
                            "If x still has a value, that value is dropped first. ◇1 moves into x."
                        )
                    );
                }
            }
            "58/numbering" => {
                let numbers = marks(&doc, "build")
                    .filter(|n| {
                        n.attribute("data-rv-line")
                            .unwrap()
                            .parse::<usize>()
                            .unwrap()
                            <= 16
                    })
                    .map(|n| {
                        (
                            n.attribute("data-rv-label").unwrap(),
                            n.attribute("data-rv-ways").unwrap(),
                        )
                    })
                    .collect::<BTreeSet<_>>();
                assert_eq!(
                    numbers,
                    BTreeSet::from([
                        ("◇1", "1"),
                        ("◇2", "1"),
                        ("◇3", "1"),
                        ("◇4", "3"),
                        ("◇5", "3"),
                        ("◇6", "3"),
                        ("◇7", "3")
                    ])
                );
            }
            "58/excerpt" => {
                assert!(marks(&doc, "build").all(|n| at(n, "9", "◇2")));
                assert!(marks(&doc, "header").any(|n| n.attribute("data-rv-label") == Some("p")));
            }
            _ => {}
        }
    }
}

#[test]
fn the_same_spelling_can_hide_a_possible_move() {
    let page = draw("59/letters");
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["drawn"] == true));
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let above = |row: usize, label: &str| {
        marks(&doc, "line")
            .find(|&m| at(m, &(row - 1).to_string(), label))
            .unwrap()
    };
    let old = above(10, "draft₁");
    assert_eq!(
        old.attribute("data-rv-state"),
        Some("full_privilege_uninit")
    );
    assert_eq!(
        old.attribute("data-tooltip-text"),
        Some("draft₁ may have moved on L7. Here draft means draft₂.")
    );
    assert_eq!(
        above(10, "draft₂").attribute("data-rv-state"),
        Some("partial_privilege")
    );
    // The third declaration takes effect before the second.
    for (row, selected, token) in [(24, "draft₃", 23), (28, "draft₂", 22)] {
        let older = above(row, "draft₁");
        assert!(older
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(&format!("means {selected}.")));
        assert_eq!(details(older)["pieces"][1][0][0], token);
        let newer = above(row, selected);
        assert_eq!(
            older.attribute("data-rv-ways"),
            newer.attribute("data-rv-ways")
        );
    }
    assert_eq!(
        above(16, "draft₁").attribute("data-rv-state"),
        Some("hidden")
    );
    assert_eq!(
        above(18, "draft₁").attribute("data-rv-state"),
        Some("partial_privilege")
    );
    assert_eq!(
        above(42, "other₁").attribute("data-tooltip-text"),
        Some("other₁ may have no value yet or may have moved on L36. Here other means other₂.")
    );
    change(
        include_str!("../59/letters.rs"),
        16,
        "        let _: usize = draft;",
        &[],
    );
    change(
        include_str!("../59/letters.rs"),
        18,
        "    let _: String = draft;",
        &[],
    );
}

#[test]
fn a_borrow_can_end_or_become_unusable_under_a_new_declaration() {
    for name in ["59/rows", "59/lookup"] {
        let page = draw(name);
        assert!(page["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["drawn"] == true));
        if name == "59/rows" {
            continue;
        }
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        for (row, label, state, words) in [
            ("8", "x₁", "hidden", "borrowed immutably by p."),
            (
                "20",
                "p₁",
                "full_privilege_uninit",
                "may have been reassigned on L19",
            ),
            ("30", "a₁", "full_privilege_uninit", "may have moved on L28"),
            ("39", "a₁", "hidden", "may be borrowed immutably by a₂"),
        ] {
            let line = marks(&doc, "line").find(|&m| at(m, row, label)).unwrap();
            assert_eq!(line.attribute("data-rv-state"), Some(state));
            let text = line.attribute("data-tooltip-text").unwrap();
            assert!(
                text.contains(words)
                    && text.contains(" means ")
                    && !text.contains("you can only read"),
                "{text}"
            );
        }
    }
}
