//! A state can change at a track without a dot in this column.
//! Inspect the whole stroke, including the part above the next row.
use super::super::{check_compiler, compiler_errors};
use super::{at, center, draw, ends, faded, last_tracks, marks, Document};

#[test]
fn an_extra_track_leaves_room_for_the_marks_and_their_targets() {
    for (example, row, who, step) in [
        // The star at b is above the read, clear of the return.
        // The star at a sits between the arrowhead and the write.
        ("19/swap", "29", "b", 28),
        ("19/swap", "29", "a", 28),
        // The two ƒ boxes beside r would overlap at 22.
        ("19/call_ends", "14", "r", 28),
        // Keep the scope explanation reachable between two dots.
        ("17/last_loan", "5", "child", 28),
    ] {
        let page = draw(example);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let ys: Vec<_> = marks(&doc, "dot")
            .filter(|&d| at(d, row, who))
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

#[test]
fn a_loss_is_a_stop_on_both_sides() {
    let page = draw("15/stops");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let last = last_tracks(&Document::parse(page["code_panel"].as_str().unwrap()).unwrap());
    // The triangle and the assignment to done are on different tracks.
    // The dashes stay pale from the triangle to the semicolon.
    for (row, end) in [(6, 7), (14, 15)] {
        let drop = marks(&doc, "dot")
            .find(|&m| at(m, &row.to_string(), "book"))
            .unwrap();
        assert_eq!(drop.attribute("data-rv-drop"), Some("true"));
        assert_eq!(center(drop) + 22, last[row]);
        pale(
            &doc,
            "old",
            center(drop),
            last[end],
            &["1.6", "1.6"],
            Some("4 3"),
        );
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
    // The next use has its own row. It justifies a read below
    // the assignment but cannot reach back through the semicolon
    // of the let, even with only one early receipt.
    for row in [8, 25] {
        pale(
            &doc,
            "price",
            last[row] - 36,
            last[row],
            &["1.6", "1.6"],
            None,
        );
    }
    for (offset, state) in [(72, "result"), (36, "partial_privilege")] {
        assert!(marks(&doc, "connector").any(|m| {
            m.attribute("data-rv-label") == Some("price")
                && ends(m) == (last[18] - offset, last[18] - offset + 36)
                && m.attribute("data-rv-state") == Some(state)
                && !m.has_attribute("opacity")
        }));
    }
    // In the last two functions the declaration has no initializer.
    // Compare the inside of a leg and an ordinary column.
    for (row, kind) in [(32, "rail"), (37, "connector")] {
        let mark = marks(&doc, kind)
            .find(|&m| {
                m.attribute("data-rv-label") == Some("price")
                    && ends(m) == (last[row] - 22, last[row])
            })
            .unwrap();
        assert_eq!(faded(mark), ["1.6", "1.6"]);
        for stroke in mark
            .children()
            .filter(|p| p.attribute("class") != Some("hit"))
        {
            assert_eq!(stroke.attribute("stroke-dasharray"), Some("4 3"));
        }
    }
    for row in ["8", "18", "25", "32"] {
        let after = marks(&doc, "line").find(|&m| at(m, row, "price")).unwrap();
        assert_eq!(after.attribute("data-rv-state"), Some("partial_privilege"));
    }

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
    for row in [8, 16] {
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
        assert_eq!(change.has_attribute("data-rv-drop"), row == 8);
        assert!(
            marks(&doc, "connector").any(|m| m.attribute("data-rv-label") == Some("old")
                && ends(m) == (last[row - 1], center(change))
                && m.attribute("data-rv-state") == Some("partial_privilege"))
        );
        pale(
            &doc,
            "old",
            center(change),
            last[row + 1],
            &["1.6", "1.6"],
            Some("4 3"),
        );
        let after = marks(&doc, "line")
            .find(|&m| at(m, &(row + 1).to_string(), "old"))
            .unwrap();
        assert_eq!(
            after.attribute("data-rv-state"),
            Some("full_privilege_uninit")
        );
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
