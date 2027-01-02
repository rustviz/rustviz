//! A citation is a claim independent of the mark and the underline.
use super::super::compiler_errors;
use super::*;

// These examples are ASCII. The compiler's columns are one-based.
#[test]
fn an_assignment_cites_the_target_even_if_its_dot_is_lower() {
    for (lesson, name, after, pointer, count) in [
        ("15/joins", "assigned", 40, "r", 2),
        ("15/parentheses", "pack", 35, "old", 2),
        ("15/stops", "nested", 7, "old", 1),
        ("15/stops", "whole", 15, "old", 2),
        ("18/store_tracks", "through", 9, "old", 2),
        ("18/store_tracks", "update", 17, "old", 2),
    ] {
        let page = draw(lesson);
        let xml = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let source = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("steps")
                .join(lesson)
                .with_extension("rs"),
        )
        .unwrap();
        let mut lines: Vec<_> = source.lines().map(String::from).collect();
        lines.insert(after, format!("    let kept = &{pointer};"));
        let errors = compiler_errors(&lines.join("\n"));
        let [error] = errors.as_slice() else {
            panic!("{name} {errors:?}")
        };
        assert_eq!(error["code"]["code"], "E0506");
        let target = error["spans"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["is_primary"] == true)
            .unwrap();
        let row = target["line_start"].as_u64().unwrap();
        let entry = page["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == name)
            .unwrap();
        let id = entry["owner"].to_string();
        let body = xml
            .descendants()
            .find(|g| g.attribute("data-rv-owner") == Some(&id))
            .unwrap();
        let mut found = 0;
        for mark in body
            .children()
            .filter(|m| m.attribute("data-rv-label") == Some(pointer))
        {
            let Some(text) = mark.attribute("data-tooltip-text") else {
                continue;
            };
            if !text.contains("assignment on L") && !text.contains("reassigned on L") {
                continue;
            }
            let d = details(mark);
            let site = &d["pieces"].as_array().unwrap().last().unwrap()[0];
            assert_eq!(site[0], row, "{text}");
            assert!(site[1].as_u64().unwrap() + 1 >= target["column_start"].as_u64().unwrap());
            if target["line_end"] == row {
                assert!(site[2].as_u64().unwrap() < target["column_end"].as_u64().unwrap());
            }
            let date = text
                .split_once(" on L")
                .unwrap()
                .1
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .unwrap();
            assert_eq!(date, row.to_string(), "{text}");
            found += 1;
        }
        assert_eq!(found, count, "{name}");
    }
}

#[test]
fn the_borrower_can_outlive_an_intermediate_pointer() {
    let page = draw("17/surviving");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for row in ["44", "45", "46"] {
        let mark = marks(&doc, "line").find(|&n| at(n, row, "q")).unwrap();
        assert_eq!(
            details(mark)["pieces"],
            json!([[[41, 8, 9]], [[40, 12, 13]]])
        );
    }
}

// In the same statement, before and after the assignment. The
// closing parenthesis on L11 surrounds an already completed write.
#[test]
fn borrow_ends_after_the_write() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("borrow_ends_after_the_write.rs");
    for op in ["=", "+="] {
        let src = include_str!("../91/borrow_ends_after_the_write.rs")
            .replace("*r =", &format!("*r {op}"));
        std::fs::write(&file, &src).unwrap();
        let page = output("page", "count_pages", &file);
        let xml = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        // The extra pair closes on L11. Check both the ink and the
        // number before trying edits on either side of the write.
        let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
        let tracks = last_tracks(&code);
        let dots: Vec<_> = marks(&xml, "dot").filter(|&n| at(n, "10", "r")).collect();
        let (write, end) = match (op, dots.as_slice()) {
            ("=", &[write, end]) => (write, end),
            ("+=", &[read, write, end]) => {
                assert!(tracks[9] < center(read) && center(read) < center(write));
                (write, end)
            }
            _ => panic!("missing read, write or release for {op}"),
        };
        assert!(tracks[9] < center(write) && center(write) < center(end));
        assert_eq!(center(end), tracks[10]);
        let back = marks(&xml, "arrow").find(|&n| at(n, "10", "r")).unwrap();
        assert_eq!(calls::height(back), center(end));
        assert_eq!(back.attribute("data-rv-to-label"), Some("pages"));
        let input = marks(&xml, "dot").find(|&n| at(n, "8", "extra")).unwrap();
        assert_eq!(center(input), tracks[8]);
        let tips: Vec<_> = xml
            .descendants()
            .filter_map(|m| m.attribute("data-tooltip-text"))
            .collect();
        for phrase in [
            "r isn’t used after L",
            "borrow of pages ends on L",
            "This borrow ends on L",
        ] {
            let mut found = false;
            for text in &tips {
                if let Some((_, tail)) = text.split_once(phrase) {
                    assert!(tail.starts_with("10.") || tail.starts_with("10,"), "{text}");
                    found = true;
                }
            }
            assert!(found, "missing {phrase} for {op}");
        }
        let before = src.replace("3,", "{ let _ = &mut pages; 3 },");
        let after = src.replace("(),\n", "{ let _ = &mut pages; },\n");
        assert_ne!(after, src);
        super::super::check_compiler(&before, &[("E0499", 9, 5)]);
        super::super::check_compiler(&after, &[]);
    }
}

#[test]
fn the_last_write_depends_on_the_arm() {
    let page = draw("91/last_write_in_each_arm");
    let xml = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let tips: Vec<_> = xml
        .descendants()
        .filter_map(|m| m.attribute("data-tooltip-text"))
        .collect();
    for phrase in [
        "This borrow ends on L11 or L18.",
        "r isn’t used after L11,",
        "r isn’t used after L18,",
        "r isn’t used after L28,",
    ] {
        assert!(tips.iter().any(|s| s.contains(phrase)), "missing {phrase}");
    }
    // Read heights independently of the captions. In the first
    // arm r is written, in the second it is read and then written.
    // A final inspection at the join returns to two possible owners.
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let tracks = last_tracks(&code);
    for (line, count, returns) in [(11, 2, 1), (18, 3, 1), (28, 2, 2)] {
        let row = line.to_string();
        let dots: Vec<_> = marks(&xml, "dot")
            .filter(|&n| at(n, &row, "r"))
            .map(center)
            .collect();
        assert_eq!(dots.len(), count);
        assert!(dots.windows(2).all(|d| d[0] < d[1]));
        assert!(tracks[line - 1] < dots[0]);
        assert_eq!(dots[count - 1], tracks[line]);
        let arrows: Vec<_> = marks(&xml, "arrow")
            .filter(|&n| at(n, &row, "r"))
            .map(calls::height)
            .collect();
        assert_eq!(arrows, dots[count - returns..]);
    }
    let src = include_str!("../91/last_write_in_each_arm.rs");

    for (value, line) in [(2, 10), (3, 17)] {
        let before = src.replace(
            &format!(" {value},"),
            &format!(" {{ let _ = &mut pages; {value} }},"),
        );
        assert_ne!(before, src);
        super::super::check_compiler(&before, &[("E0499", line, 5)]);
    }
    let after = src.replace("(),\n", "{ let _ = &mut pages; },\n").replace(
        "        );\n    }\n",
        "        ); let _ = &mut pages;\n    }\n",
    );
    assert_eq!(after.matches("let _ = &mut pages;").count(), 2);
    super::super::check_compiler(&after, &[]);
}

#[test]
fn a_move_precedes_the_replacement_through_a_pointer() {
    let page = draw("94/replace_a_book");
    let xml = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let tracks = last_tracks(&code);
    let moved = marks(&xml, "dot").find(|&m| at(m, "6", "other")).unwrap();
    assert_eq!(center(moved), tracks[6]);
    assert_eq!(
        moved.attribute("data-tooltip-text"),
        Some("other moves out for this assignment.")
    );
    let write = marks(&xml, "dot")
        .find(|&m| at(m, "7", "p") && m.attribute("data-rv-drop") == Some("true"))
        .unwrap();
    assert!(tracks[6] < center(write) && center(write) <= tracks[7]);
    assert_eq!(write.attribute("data-tooltip-text"), Some("The old value of book is dropped. Then the value from other moves into book through p."));
    let src = include_str!("../94/replace_a_book.rs");
    let before = src.replace(
        "            other\n",
        "            (other, { let _ = &old; }).0\n",
    );
    assert_ne!(before, src);
    super::super::check_compiler(&before, &[]);
    let after = src.replace("        );", "        ); let _ = &old;");
    super::super::check_compiler(&after, &[("E0506", 5, 7)]);
}
