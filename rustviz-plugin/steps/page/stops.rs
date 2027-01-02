//! A state can change at a track without a dot in this column.
//! Inspect the whole stroke, including the part above the next row.
use super::super::{check_compiler, compiler_errors};
use super::{at, center, draw, ends, faded, last_tracks, marks, Document};

#[test]
fn an_extra_track_leaves_room_for_the_marks_and_their_targets() {
    for (example, row, end, who, step) in [
        // The star at b is above the read, clear of the return.
        // The star at a sits between the arrowhead and the write.
        ("19/swap", "29", "29", "b", 28),
        ("19/swap", "29", "29", "a", 28),
        // The two ƒ boxes beside r would overlap at 22.
        ("19/call_ends", "14", "14", "r", 28),
        // Keep the scope explanation reachable between two dots.
        ("17/last_loan", "5", "6", "child", 36),
    ] {
        let page = draw(example);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let ys: Vec<_> = marks(&doc, "dot")
            .filter(|&d| at(d, row, who) || at(d, end, who))
            .map(center)
            .collect();
        assert_eq!(ys.len(), 2, "{example}");
        assert_eq!(ys[1] - ys[0], step, "{example}");
        if who == "child" {
            assert!(marks(&doc, "scope")
                .any(|s| s.attribute("data-rv-label") == Some(who) && ends(s) == (ys[0], ys[1])));
        }
    }
}

fn pale(
    doc: &Document<'_>,
    name: &str,
    from: usize,
    to: usize,
    widths: &[&str],
    dash: Option<&str>,
) {
    let join = marks(doc, "connector")
        .find(|&m| m.attribute("data-rv-label") == Some(name) && ends(m) == (from, to))
        .unwrap_or_else(|| panic!("missing {name} from {from} to {to}"));
    assert_eq!(faded(join), widths);
    for path in join
        .children()
        .filter(|p| p.is_element() && p.attribute("class") != Some("hit"))
    {
        assert_eq!(path.attribute("stroke-dasharray"), dash);
    }
}

fn before_and_after(doc: &Document<'_>, from: usize, change: usize, end: usize) {
    for (start, finish, state, dash) in [
        (from, change, "partial_privilege", None),
        (change, end, "full_privilege_uninit", Some("4 3")),
    ] {
        if start == finish {
            continue;
        }
        let stroke = marks(doc, "connector")
            .find(|&m| m.attribute("data-rv-label") == Some("old") && ends(m) == (start, finish))
            .unwrap();
        assert_eq!(stroke.attribute("data-rv-state"), Some(state));
        assert!(!stroke.has_attribute("opacity"));
        for path in stroke
            .children()
            .filter(|p| p.is_element() && p.attribute("class") != Some("hit"))
        {
            assert_eq!(path.attribute("stroke-dasharray"), dash);
        }
    }
    let after = marks(doc, "line")
        .find(|&m| m.attribute("data-rv-label") == Some("old") && ends(m).0 == end)
        .unwrap();
    assert_eq!(
        after.attribute("data-rv-state"),
        Some("full_privilege_uninit")
    );
}

#[test]
fn a_loss_is_a_stop_on_both_sides() {
    let page = draw("15/stops");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let last = last_tracks(&Document::parse(page["code_panel"].as_str().unwrap()).unwrap());
    // The old reference works through the last input. It stops at
    // the replacement, even if more work follows on that same row.
    for (start, row, extra) in [(5, 7, 0), (12, 15, 44)] {
        let drop = marks(&doc, "dot")
            .find(|&m| at(m, &row.to_string(), "book"))
            .unwrap();
        assert_eq!(drop.attribute("data-rv-drop"), Some("true"));
        assert_eq!(center(drop) + extra, last[row]);
        before_and_after(&doc, last[start], center(drop), last[row]);
    }
    // The reference still works just after the declaration.
    // Assigning to price on the same row then invalidates it.
    let early = marks(&doc, "line")
        .find(|&m| at(m, "19", "old") && m.attribute("data-rv-line-end") == Some("19"))
        .unwrap();
    assert_eq!(ends(early), (last[19] - 28, last[19]));
    assert_eq!(early.attribute("data-rv-state"), Some("partial_privilege"));
    let late = marks(&doc, "line")
        .find(|&m| at(m, "19", "old") && m.attribute("data-rv-line-end") == Some("20"))
        .unwrap();
    assert_eq!(
        late.attribute("data-rv-state"),
        Some("full_privilege_uninit")
    );
    let moved = marks(&doc, "line").find(|&m| at(m, "26", "old")).unwrap();
    assert_eq!(
        moved.attribute("data-rv-state"),
        Some("full_privilege_uninit")
    );

    let src = include_str!("../15/stops.rs");
    let inside = src
        .replace("        title\n", "        (title, { let _ = &old; }).0\n")
        .replace(
            "        title,\n    )",
            "        (title,), { let _ = &old; }\n    ).0",
        );
    assert_eq!(inside.matches("&old").count(), 2);
    check_compiler(&inside, &[]);
    let after = src
        .replace("    ));", "    )); let _ = &old;")
        .replace("    )), 1);", "    )), 1); let _ = &old;")
        .replace("two(book, {", "two(book, { let _ = &old;");
    check_compiler(
        &after,
        &[("E0506", 5, 4), ("E0506", 12, 11), ("E0505", 26, 25)],
    );
}

#[test]
fn each_change_of_name_lies_between_specific_statement_boundaries() {
    let page = draw("15/stops");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let last = last_tracks(&Document::parse(page["code_panel"].as_str().unwrap()).unwrap());
    // The two inner items see a shadow on L34. Closing that
    // block restores price before the next item on L35. On L44
    // both changes occur again on the same row.
    for (row, name, expected) in [
        (34, "price₁", vec![(50, 28, "hidden"), (28, 0, "hidden")]),
        (
            35,
            "price₁",
            vec![(50, 28, "full_privilege"), (28, 0, "full_privilege")],
        ),
        (
            40,
            "price",
            vec![
                (50, 28, "full_privilege_uninit"),
                (28, 0, "full_privilege_uninit"),
            ],
        ),
        (
            44,
            "price₁",
            vec![
                (100, 78, "hidden"),
                (78, 50, "hidden"),
                (22, 0, "full_privilege"),
            ],
        ),
    ] {
        let at_edit: Vec<_> = marks(&doc, "line")
            .filter(|&m| {
                at(m, &row.to_string(), name)
                    && m.attribute("data-rv-line-end") == Some(row.to_string().as_str())
            })
            .map(|m| {
                let (a, b) = ends(m);
                (
                    last[row] - a,
                    last[row] - b,
                    m.attribute("data-rv-state").unwrap(),
                )
            })
            .collect();
        assert_eq!(at_edit, expected, "{row}");
    }
    // The brace itself is within one item. Its ink stays pale.
    for (row, left, right) in [(35, 78, 50), (44, 50, 22)] {
        pale(
            &doc,
            "price₁",
            last[row] - left,
            last[row] - right,
            &["5"],
            None,
        );
    }
    for (row, state) in [
        ("33", "full_privilege"),
        ("34", "hidden"),
        ("35", "full_privilege"),
        ("44", "hidden"),
    ] {
        let line = marks(&doc, "line")
            .find(|&m| at(m, row, "price₁") && m.attribute("data-rv-line-end") != Some(row))
            .unwrap();
        assert_eq!(line.attribute("data-rv-state"), Some(state));
    }
    let src = include_str!("../15/stops.rs");
    let before = src.replace("day; } let next", "day; let _ = &mut price; } let next");
    let after = src.replace("day; } let next", "day; } let _ = &mut price; let next");
    assert_ne!(src, after);
    let errors = compiler_errors(&before);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["code"]["code"], "E0596");
    check_compiler(&after, &[]);
}

#[test]
fn the_end_of_a_declaration_can_cross_a_join() {
    let page = draw("38/after_the_ring");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let last = last_tracks(&Document::parse(page["code_panel"].as_str().unwrap()).unwrap());
    // The written semicolon now has a target of its own. Neither
    // an earlier nor a later cut on that row may answer for it.
    let cuts = |row: &str| {
        marks(&doc, "line")
            .filter(|&m| at(m, row, "price") && m.attribute("data-rv-line-end") == Some(row))
            .map(|m| {
                let fact = if m.has_attribute("data-rv-ways") {
                    "Inline"
                } else {
                    "Gap"
                };
                assert!(super::details(m)["items"][0]["fact"][fact].is_array());
                (ends(m), m.attribute("data-rv-state").unwrap())
            })
            .collect::<Vec<_>>()
    };
    // The slope ends at the join. The next gap needs only
    // enough room for the two ordinary endpoints.
    for row in [8, 18, 25] {
        assert_eq!(
            cuts(&row.to_string()),
            [((last[row] - 22, last[row]), "partial_privilege")]
        );
    }
    let waiting = marks(&doc, "connector")
        .find(|m| {
            m.attribute("data-rv-label") == Some("price")
                && ends(*m) == (last[18] - 44, last[18] - 22)
        })
        .unwrap();
    assert_eq!(waiting.attribute("data-rv-state"), Some("result"));
    assert_eq!(
        waiting.attribute("data-tooltip-text"),
        Some("The if result is waiting for the assignment to price.")
    );
    // Compare an arm and an ordinary column. Both editable
    // cuts are before the assignment, and still uninitialized.
    for row in [32, 37] {
        let end = last[row];
        assert_eq!(
            cuts(&row.to_string()),
            [
                ((end - 50, end - 28), "full_privilege_uninit"),
                ((end - 28, end), "full_privilege_uninit")
            ]
        );
    }
    // The straight function closes on L37. The arm has another
    // line before its brace, after both writes.
    assert!(marks(&doc, "line").any(|m| at(m, "32", "price")
        && ends(m).0 == last[32]
        && m.attribute("data-rv-state") == Some("partial_privilege")));

    let src = include_str!("../38/after_the_ring.rs");
    let before = src.replace("price = next;", "let _ = &price; price = next;");
    let after = src.replace("price = next;", "price = next; let _ = &price;");
    let errors = compiler_errors(&before);
    assert_eq!(errors.len(), 2);
    assert!(errors.iter().all(|d| d["code"]["code"] == "E0381"));
    assert_eq!(after.matches("&price").count(), 2);
    check_compiler(&after, &[]);
}

#[test]
fn the_triangle_and_the_store_are_stops_for_old() {
    let page = draw("18/store_tracks");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let last = last_tracks(&Document::parse(page["code_panel"].as_str().unwrap()).unwrap());
    for row in [9, 17] {
        // The final dot of p returns its borrow on this same row.
        // The preceding dot is the first conflict for old.
        let dots: Vec<_> = marks(&doc, "dot")
            .filter(|&m| at(m, &row.to_string(), "p"))
            .collect();
        let &[.., change, end] = dots.as_slice() else {
            panic!("missing store or end")
        };
        assert_eq!(center(end), last[row]);
        assert_eq!(center(change) + 28, center(end));
        assert_eq!(change.has_attribute("data-rv-drop"), row == 9);
        before_and_after(&doc, last[row - 2], center(change), last[row]);
    }
    let src = include_str!("../18/store_tracks.rs");
    let inside = src
        .replace("        title()", "        (title(), { let _ = &old; }).0")
        .replace("        1", "        (1, { let _ = &old; }).0");
    assert_eq!(inside.matches("&old").count(), 2);
    check_compiler(&inside, &[]);
    let after = src.replace("    );", "    ); let _ = &old;");
    check_compiler(&after, &[("E0506", 7, 6), ("E0506", 15, 14)]);
}

#[test]
fn the_borrow_in_another_column_stops_a_returned_reference() {
    // In before, b changes on the very row that brings r into scope.
    let full = draw("51/grouped_calls");
    let doc = Document::parse(full["timeline_panel"].as_str().unwrap()).unwrap();
    // The two loans reach the inspection after the closing
    // parenthesis. The inline edit is after both returns, just
    // before the next borrow of b.
    let (first, second) = {
        let mut returns = marks(&doc, "dot").filter(|&m| at(m, "22", "r")).map(center);
        let first = returns.next().unwrap();
        let second = returns.next().unwrap();
        assert!(returns.next().is_none() && first < second);
        (first, second)
    };
    let change = marks(&doc, "dot")
        .filter(|&m| at(m, "22", "b"))
        .map(center)
        .find(|&y| y > second)
        .unwrap();
    let last = marks(&doc, "scope")
        .find(|&m| at(m, "21", "r") && ends(m).1 == first)
        .unwrap();
    assert_eq!(faded(last), ["1.6", "1.6"]);
    let bridge = marks(&doc, "connector")
        .find(|&m| at(m, "22", "r") && ends(m) == (first, second))
        .unwrap();
    assert_eq!(faded(bridge), ["1.6", "1.6"]);
    let mut lines = marks(&doc, "line").filter(|&m| at(m, "22", "r"));
    let active = lines.next().unwrap();
    assert_eq!(ends(active), (second, change));
    assert_eq!(active.attribute("data-rv-state"), Some("partial_privilege"));
    let lost = lines.next().unwrap();
    assert_eq!(ends(lost).0, change);
    assert_eq!(
        lost.attribute("data-rv-state"),
        Some("full_privilege_uninit")
    );

    // In after the call is already over above the last row. There
    // is no statement break there but one could add an expression.
    // Bring the closing brace up a line. No row starts in between.
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("same_row.rs");
    let text = include_str!("../51/grouped_calls.rs");
    std::fs::write(&file, text.replace(")\n    ); }", ")); }")).unwrap();
    let short = super::output("page", "same_row", &file);
    for (page, close) in [(&full, "28"), (&short, "27")] {
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let dot = |row, label| center(marks(&doc, "dot").find(|&m| at(m, row, label)).unwrap());
        let start = dot("27", "b");
        let end = dot(close, "r");
        assert!(start < end);
        let join = marks(&doc, "connector")
            .find(|&m| m.attribute("data-rv-label") == Some("r") && ends(m) == (start, end))
            .unwrap();
        let strokes: Vec<_> = join
            .children()
            .filter(|p| p.is_element())
            .map(|p| (p.attribute("class"), p.attribute("stroke-dasharray")))
            .collect();
        assert_eq!(
            strokes,
            [
                (Some("hit"), None),
                (None, Some("4 3")),
                (None, Some("4 3"))
            ]
        );
        if close == "28" {
            assert_eq!(
                join.attribute("data-rv-state"),
                Some("full_privilege_uninit")
            );
            assert!(!join.has_attribute("opacity"));
        } else {
            assert_eq!(faded(join), ["1.6", "1.6"]);
        }
    }
}
