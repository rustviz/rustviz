//! Keep the return, both histories and the letters independently checkable.
use super::*;

#[test]
fn the_two_books_have_the_same_type_and_lifetime_but_different_addresses() {
    alter_both(
        "57/other_title",
        "Book::other_title",
        "wrong projected field",
        |h| {
            let history::Action::Read {
                source,
                receipt,
                mode: history::Mode::Field(_),
            } = &mut h.events[2].action
            else {
                unreachable!()
            };
            assert_eq!((source.slot, *receipt), (1, 1));
            source.slot = 0;
            *receipt = 0;
        },
    );

    use crate::steps::replay::Source;
    with_compiler("57/other_title", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let proof = records[0]
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut();
        // Feed the conversion through self, keeping the recorded read.
        // There is no corresponding read of self at this address.
        let address = proof
            .loans
            .instructions
            .pointers
            .iter_mut()
            .find(|p| matches!(p.from, Source::Reborrow(2)))
            .unwrap();
        address.from = Source::Reborrow(1);
        let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
        assert!(
            format!("{err:#}").contains("missing reference operation"),
            "{err:#}"
        );
    });
}

#[test]
fn the_letters_above_the_shaft_are_checked_even_with_an_unchanged_hover() {
    for (case, place, another) in [
        ("57/second_title", "second.name", "first.name"),
        ("57/other_title", "other.name", "self.name"),
        ("57/pair_number", "pair₁.1", "pair₂.1"),
        ("57/last_flag", "r#final.r#type", "r#final.active"),
    ] {
        with_compiler(case, move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let panel = page::render(&file, &records).timeline_panel;
            let doc = Document::parse(&panel).unwrap();
            let label = doc
                .descendants()
                .find(|n| n.has_tag_name("text") && n.text() == Some(place))
                .unwrap();
            let ink = &panel[label.range()];
            let x = label.attribute("x").unwrap().parse::<usize>().unwrap();
            let y = label.attribute("y").unwrap().parse::<usize>().unwrap();
            for replacement in [
                String::new(),
                ink.repeat(2),
                ink.replace(place, another),
                ink.replace(&format!("x=\"{x}\""), &format!("x=\"{}\"", x + 1)),
                ink.replace(&format!("y=\"{y}\""), &format!("y=\"{}\"", y + 1)),
            ] {
                let mut p = page::render(&file, &records);
                p.timeline_panel.replace_range(label.range(), &replacement);
                Document::parse(&p.timeline_panel).unwrap();
                assert!(
                    publish(tcx, &file, &records, p).is_err(),
                    "{case} {replacement}"
                );
            }
        });
    }
}
