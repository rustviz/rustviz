//! Keep the return, both histories and the letters independently checkable.
use super::*;

#[test]
fn trim_needs_the_slice_as_its_argument() {
    use history::{Action, Input};
    // Both inputs are &str and have the same supplier. Check which
    // one is used even when both histories give the same answer.
    for change_operand in [true, false] {
        with_compiler("76/start_with_a_slice", move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            listing::inspect(tcx, &file, &records).unwrap();
            let record = records.iter_mut().find(|r| r.name == "first").unwrap();
            let h = record
                .values
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut();
            let other = &mut record
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed;
            for history in [&mut *h, &mut *other] {
                let Action::Call { args, requires, .. } = &history.events[5].action else {
                    panic!()
                };
                assert_eq!(args[0], Input::From(2));
                let line = requires[0].site;
                let Action::Call { args, requires, .. } = &mut history.events[7].action else {
                    panic!()
                };
                assert_eq!(args.as_slice(), [Input::From(5)]);
                assert_ne!(requires[0].site, line);
                if change_operand {
                    args[0] = Input::From(2);
                } else {
                    requires[0].site = line;
                }
            }
            assert_eq!(h, other);
            let why = listing::inspect(tcx, &file, &records).unwrap_err();
            assert!(
                format!("{why:#}").contains("wrong use of indexed receiver"),
                "{why:#}"
            );
        });
    }
}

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

#[test]
fn a_field_uses_the_installed_value_even_if_the_original_returns() {
    for name in ["ink", "back", "Pen::label"] {
        alter_both("119/changed_pen", name, "missing last pointer use", |h| {
            let (read, event) = h
                .events
                .iter_mut()
                .enumerate()
                .find(|(_, e)| {
                    matches!(
                        e.action,
                        history::Action::Read {
                            mode: history::Mode::Field(_),
                            ..
                        }
                    )
                })
                .unwrap();
            let history::Action::Read {
                source, receipt, ..
            } = &mut event.action
            else {
                unreachable!()
            };
            assert_eq!(source.slot, 0);
            assert_eq!(*receipt, read - 1);
            *receipt = 0;
        });
    }
}
