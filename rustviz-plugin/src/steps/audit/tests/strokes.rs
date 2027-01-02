//! Change only this definition or one of its arrivals. Keep the
//! other definitions and the file-wide checks completely intact.
use super::*;

#[test]
fn a_separate_return_needs_its_arrow_and_sign_even_when_the_dot_survives() {
    with_compiler("107/back_to_owner", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let good = page::render(&file, &records);
        let doc = Document::parse(&good.timeline_panel).unwrap();
        for owner in ["a", "b", "v"] {
            let back = doc
                .descendants()
                .find(|m| {
                    m.attribute("data-rv-event") == Some("end_borrow")
                        && m.attribute("data-rv-to-label") == Some(owner)
                })
                .unwrap();
            let (_, y) = back
                .first_element_child()
                .unwrap()
                .attribute("points")
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
                .split_once(',')
                .unwrap();
            let top = (y.parse::<i32>().unwrap() - 13).to_string();
            let sign = doc
                .descendants()
                .find(|m| {
                    m.attribute("data-rv-kind") == Some("fn")
                        && m.attribute("data-rv-var") == back.attribute("data-rv-var")
                        && m.first_element_child().unwrap().attribute("y") == Some(top.as_str())
                })
                .unwrap();
            for mark in [back, sign] {
                let mut page = page::render(&file, &records);
                page.timeline_panel.replace_range(mark.range(), "");
                Document::parse(&page.timeline_panel).unwrap();
                assert!(publish(tcx, &file, &records, page).is_err(), "{owner}");
            }
        }
        publish(tcx, &file, &records, good).unwrap();
    });
}

#[test]
fn even_a_pale_sibling_needs_its_own_name_and_rights() {
    with_compiler("104/other_arm", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let good = page::render(&file, &records);
        let xml = &good.timeline_panel;
        let doc = Document::parse(xml).unwrap();
        let sibling = doc
            .descendants()
            .find(|n| {
                n.attribute("data-rv-kind") == Some("rail")
                    && n.attribute("data-rv-ways") == Some("2")
                    && n.attribute("data-tooltip-text")
                        == Some("The else branch. x₁ owns a String.")
            })
            .unwrap();
        let range = sibling.range();
        let original = &xml[range.clone()];
        for (from, to) in [
            (
                r#"stroke-width="5""#,
                r#"stroke-width="4" stroke-linecap="round" stroke-dasharray="0 7""#,
            ),
            ("x₁ owns a String.", "x₁ has a value, but here x means x₂."),
            (r#"data-rv-ways="2""#, r#"data-rv-ways="1""#),
        ] {
            let changed = original.replace(from, to);
            assert_ne!(changed, original);
            let mut page = page::render(&file, &records);
            page.timeline_panel.replace_range(range.clone(), &changed);
            Document::parse(&page.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, page).is_err(), "{from}");
        }
        publish(tcx, &file, &records, good).unwrap();
    });
}

#[test]
fn a_shared_line_needs_its_words_its_arrivals_and_its_witnesses() {
    with_compiler("90/return_a_book", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let good = page::render(&file, &records);
        let xml = &good.timeline_panel;
        let doc = Document::parse(xml).unwrap();
        let line = doc
            .descendants()
            .find(|el| el.attribute("data-tooltip-text") == Some("book may have moved on L7."))
            .unwrap();
        let range = line.range();
        let original = &xml[range.clone()];
        for (before, after) in [
            ("book may have moved on L7.", "book owns a String."),
            (
                "book may have moved on L7.",
                "book moved on L7. It has no value here.",
            ),
            ("[1,1]", "[1,2]"),
            ("[7,8,12]", "[7,8,11]"),
            ("tooltip-trigger", "silent"),
        ] {
            // Change both the visible text and the machine-readable
            // caption. Internal agreement alone cannot catch this.
            let changed = original.replace(before, after);
            assert_ne!(changed, original);
            let mut p = page::render(&file, &records);
            p.timeline_panel.replace_range(range.clone(), &changed);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{before}");
        }
        publish(tcx, &file, &records, good).unwrap();
    });
}

#[test]
fn one_failed_visit_withdraws_the_definition_and_nothing_else() {
    with_compiler("90/close_the_library", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        listing::inspect(tcx, &file, &records).unwrap();
        let index = records
            .iter()
            .position(|r| r.name == "close_the_library")
            .unwrap();
        // The ordinary omission has precisely the same two panels.
        let other = page::offer(
            &file,
            &records,
            &BTreeMap::from([(records[index].owner, Decision::Outside)]),
        )
        .unwrap();
        let (code, timeline) = (other.code_panel, other.timeline_panel);
        records[index].decision = Decision::InternalError;
        let expected = inspect(
            tcx,
            &file,
            &records,
            page::render(&file, &records),
            &BTreeMap::new(),
        )
        .unwrap()
        .text;
        let absent: serde_json::Value = serde_json::from_str(&expected).unwrap();
        assert_eq!(absent["code_panel"], code);
        assert_eq!(absent["timeline_panel"], timeline);
        assert_eq!(absent["inventory"][0]["drawn"], true);
        assert_eq!(absent["inventory"][1]["notice"], "InternalError");
        assert_eq!(absent["inventory"][2]["drawn"], true);
        for panic_in_painter in [false, true] {
            records[index].decision = Decision::Inside;
            if panic_in_painter {
                // A bad destination only in the second history. The
                // first history (including its move) is still intact.
                let paths = records[index].values.as_mut().unwrap().as_mut().unwrap();
                assert_eq!(paths.len(), 2);
                let right = paths.values_mut().nth(1).unwrap();
                let target = right
                    .events
                    .iter_mut()
                    .find_map(|e| match &mut e.action {
                        history::Action::Write { target, .. } => Some(target),
                        _ => None,
                    })
                    .unwrap();
                target.slot = usize::MAX;
                assert!(page::offer(&file, &records, &BTreeMap::new()).is_err());
            }
            let mut diagnostics = drawing::Diagnostics::default();
            let got = drawing::recover(&file, &mut records, &mut diagnostics, |all| {
                let mut p = page::offer(&file, all, &BTreeMap::new())?;
                if all[index].decision == Decision::Inside {
                    // On the moving arm only. The compiler refuses
                    // this use of book immediately after the move.
                    let old = "book moved on L5. It has no value here.";
                    assert!(p.timeline_panel.contains(old));
                    p.timeline_panel = p.timeline_panel.replace(old, "book owns a String.");
                }
                Ok(inspect(tcx, &file, all, p, &BTreeMap::new())?.text)
            })
            .unwrap();
            assert_eq!(diagnostics.text.lines().count(), 1);
            assert!(
                diagnostics.text.contains("close_the_library"),
                "{}",
                diagnostics.text
            );
            assert_eq!(got, expected);
        }
    });
}

#[test]
fn a_field_on_the_other_leg_keeps_its_width_and_its_name() {
    with_compiler("130/beside", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let good = page::render(&file, &records);
        let xml = &good.timeline_panel;
        let doc = Document::parse(xml).unwrap();
        let sibling = doc
            .descendants()
            .find(|m| {
                m.attribute("data-rv-kind") == Some("rail")
                    && m.attribute("data-tooltip-text") == Some("Arm 2. p₁.left owns a String.")
            })
            .unwrap();
        assert_eq!(sibling.attribute("opacity"), Some("0.32"));
        let range = sibling.range();
        let before = &xml[range.clone()];
        for (from, to) in [
            (r#"stroke-width="5""#, r#"stroke-width="1.6""#),
            (
                "p₁.left owns a String.",
                "p₁.left has a value, but here p means p₂.",
            ),
            (r#"data-rv-ways="2""#, r#"data-rv-ways="1""#),
        ] {
            let after = before.replace(from, to);
            assert_ne!(before, after);
            let mut changed = page::render(&file, &records);
            changed.timeline_panel.replace_range(range.clone(), &after);
            Document::parse(&changed.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, changed).is_err(), "{from}");
        }
        publish(tcx, &file, &records, good).unwrap();
    });
}
