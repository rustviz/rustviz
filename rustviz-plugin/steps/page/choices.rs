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
    // On the other arm's code, the line is only a connection.
    // Beside punctuation look for the state of each way there.
    for (row, left, right) in [
        (8, Some("full_privilege"), None),
        (9, Some("partial_privilege"), Some("full_privilege")),
        (10, Some("full_privilege"), Some("full_privilege")),
        (11, None, Some("full_privilege")),
        (12, None, Some("full_privilege")),
        (13, Some("full_privilege"), Some("full_privilege_uninit")),
        (14, Some("full_privilege"), Some("full_privilege_uninit")),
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
                == Some("v may have been borrowed mutably once push’s arguments were ready, on L9, so you can’t use old here."))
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
