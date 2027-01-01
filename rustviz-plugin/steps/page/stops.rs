//! A state can change at a track without a dot in this column.
//! Inspect the whole stroke, including the part above the next row.
use super::super::{check_compiler, compiler_errors};
use super::{at, center, draw, ends, faded, last_tracks, marks, Document};

#[test]
fn an_extra_track_leaves_room_for_the_marks_and_their_targets() {
    for (example, row, who, step) in [
        // The write star below the return arrow.
        ("19/swap", "29", "a", 22),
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
    for path in join.children().filter(|p| p.is_element()) {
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
    // Conversely, between the last dot of old and the assignment
    // nothing promises a read. A move takes effect at once.
    pale(&doc, "old", last[19] - 22, last[19], &["1.6", "1.6"], None);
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
fn a_change_of_name_has_a_row_but_no_track_of_its_own() {
    let page = draw("15/stops");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let last = last_tracks(&Document::parse(page["code_panel"].as_str().unwrap()).unwrap());
    // Hiding, restoration, completion of a let and two changes
    // on one row. Check the answer on either side independently.
    for (row, name, tracks) in [(34, "price₁", 3), (35, "price₁", 4), (44, "price₁", 4)] {
        pale(
            &doc,
            name,
            last[row] - 22 * (tracks - 1),
            last[row],
            &["5"],
            None,
        );
    }
    pale(
        &doc,
        "price",
        last[40] - 22,
        last[40],
        &["1.6", "1.6"],
        Some("4 3"),
    );
    for (row, state) in [
        ("33", "full_privilege"),
        ("34", "hidden"),
        ("35", "full_privilege"),
        ("44", "hidden"),
    ] {
        let line = marks(&doc, "line").find(|&m| at(m, row, "price₁")).unwrap();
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
        assert_eq!(center(change) + 22, center(end));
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

#[test]
fn the_borrow_in_another_column_stops_a_returned_reference() {
    // In before, b changes on the very row that brings r into scope.
    let full = draw("51/grouped_calls");
    let doc = Document::parse(full["timeline_panel"].as_str().unwrap()).unwrap();
    let change = center(marks(&doc, "dot").find(|&m| at(m, "22", "b")).unwrap());
    let last = marks(&doc, "scope")
        .find(|&m| at(m, "21", "r") && ends(m).1 == change)
        .unwrap();
    assert_eq!(faded(last), ["1.6", "1.6"]);
    let lost = marks(&doc, "line").find(|&m| at(m, "22", "r")).unwrap();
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
        assert!(join
            .children()
            .filter(|p| p.is_element())
            .all(|p| p.attribute("stroke-dasharray") == Some("4 3")));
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
