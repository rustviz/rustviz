//! Change the answer on an otherwise complete page. In particular,
//! change the words in both the tooltip and the linked pieces.
use super::*;

#[test]
fn the_right_side_has_its_own_words_support_and_drop() {
    with_compiler("80/first_steps", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();

        for (label, text, wrong) in [
            (
                "right side",
                "The right side of &amp;&amp;.",
                "The right side of ||.",
            ),
            (
                "skip",
                "The right side of &amp;&amp; is skipped.",
                "The right side of &amp;&amp;.",
            ),
            ("skip link", "[[4,13,15]]", "[[4,16,30]]"),
            ("right link", "[[4,16,30]]", "[[4,13,15]]"),
            (
                "reason",
                "s may have moved on L12, so you can’t use s.",
                "You can use s.",
            ),
            (
                "conditional drop",
                "data-rv-drop-ways=\"2\"",
                "data-rv-drop-ways=\"1\"",
            ),
        ] {
            let mut p = page::render(&file, &records);
            let s = &mut p.timeline_panel;
            assert!(s.contains(text));
            *s = s.replace(text, wrong);
            Document::parse(s).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{label}");
        }

        for (kind, ways, wrong) in [
            ("leg", "3", None),
            ("leg", "4", Some("1")),
            ("leg", "3", Some("7")),
        ] {
            let mut p = page::render(&file, &records);
            let s = &mut p.timeline_panel;
            let doc = Document::parse(s).unwrap();
            let leg = doc
                .descendants()
                .find(|m| {
                    m.attribute("data-rv-kind") == Some(kind)
                        && m.attribute("data-rv-line") == Some("4")
                        && m.attribute("data-tooltip-text")
                            .is_some_and(|w| w.starts_with("The right side"))
                        && m.attribute("data-rv-ways") == Some(ways)
                })
                .unwrap();
            if let Some(instead) = wrong {
                s.replace_range(
                    leg.attribute_node("data-rv-ways").unwrap().range_value(),
                    instead,
                );
            } else {
                s.replace_range(leg.range(), "");
            }
            Document::parse(s).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "{ways} -> {wrong:?}"
            );
        }
    });
}

#[test]
fn the_input_must_have_its_own_date_before_the_write() {
    with_compiler("80/input_dates", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        let s = &mut p.timeline_panel;
        let doc = Document::parse(s).unwrap();
        let r = doc
            .descendants()
            .find(|m| {
                m.attribute("data-rv-kind") == Some("dot")
                    && m.attribute("data-rv-line") == Some("13")
                    && m.attribute("data-tooltip-text") == Some("b is read here.")
            })
            .unwrap()
            .range();
        s.replace_range(r, "");
        Document::parse(s).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}
