//! The picture may trust neither an omitted sibling nor a permission
//! that happens to agree in the two accounts.
use super::*;

fn both(r: &mut Record, change: impl Fn(&mut History)) {
    let a = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
    let b = &mut r
        .proof
        .as_mut()
        .unwrap()
        .as_mut()
        .unwrap()
        .single_mut()
        .observed;
    change(a);
    change(b);
    assert_eq!(a, b);
}

fn facts(file: &File, r: &Record) -> Result<()> {
    let proof = r
        .proof
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .single()
        .unwrap();
    let f = r.written.as_ref().ok().unwrap();
    Facts::check(file, f, proof).map(drop)
}

#[test]
fn record_answers_from_operations_and_definitions_alone() {
    for lesson in [
        "61/letters",
        "61/people",
        "61/records",
        "61/operands",
        "61/evaluating",
        "60/field_limits",
        "60/field_inputs",
    ] {
        with_compiler(lesson, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            listing::inspect(tcx, &file, &records).unwrap();
            for r in &records {
                if let Decision::Inside = r.decision {
                    facts(&file, r).unwrap_or_else(|e| panic!("{}: {e:#}", r.name))
                }
            }
        });
    }
}

#[test]
fn two_identical_dash_patterns_need_different_answers() {
    with_compiler("61/letters", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "letters").unwrap();
        facts(&file, r).unwrap();
        let edits: [fn(&mut history::Answer) -> &mut bool; 6] = [
            |a| &mut a.assign,
            |a| &mut a.fields[1].assign,
            |a| a.fields[0].take.as_mut().unwrap(),
            |a| &mut a.fields[0].read,
            |a| &mut a.fields[1].read,
            |a| &mut a.fields[0].exclusive,
        ];
        for (row, free) in [(11, false), (12, true)] {
            let h = r
                .values
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .single()
                .unwrap();
            let a = &h.gaps.iter().find(|g| g.first == row).unwrap().slots[0];
            assert!(!a.read && !a.exclusive && a.fields[0].read && !a.fields[1].read);
            assert!(a.fields[1].assign);
            assert_eq!(a.fields[0].take, Some(free));
            assert_eq!(a.assign, free);
            for edit in edits {
                let flip = |h: &mut History| {
                    let a = &mut h.gaps.iter_mut().find(|g| g.first == row).unwrap().slots[0];
                    let bit = edit(a);
                    *bit = !*bit;
                };
                both(r, flip);
                let err = facts(&file, r).unwrap_err();
                assert!(
                    format!("{err:#}").contains("wrong permissions at break"),
                    "{err:#}"
                );
                both(r, flip);
            }
        }
        for change in [
            (|h: &mut History| h.parts.remaining.values_mut().next().unwrap()[0].index ^= 1)
                as fn(&mut History),
            |h| h.parts.drops.values_mut().next().unwrap()[0].index ^= 1,
            |h| h.parts.exit.get_mut(&0).unwrap().swap(0, 1),
        ] {
            both(r, change);
            let err = facts(&file, r).unwrap_err();
            assert!(format!("{err:#}").contains("wrong remainder"), "{err:#}");
            both(r, change);
        }
        both(r, |h| {
            h.shared.loans.values_mut().next().unwrap().field = Some(1);
        });
        let err = facts(&file, r).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong loan ancestry"),
            "{err:#}"
        );
    });
}

#[test]
fn the_bracket_and_the_survivors_each_have_a_witness() {
    with_compiler("61/letters", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let render = || page::render(&file, &records);
        publish(tcx, &file, &records, render()).unwrap();
        for (before, after) in [
            (r#"data-rv-family="v"#, r#"data-rv-family="w"#),
            (r#"v -5 H "#, r#"v -5 H 1"#),
            (r#"opacity="0.07""#, r#"opacity="0""#),
            (r#"pointer-events="none" x="#, r#"pointer-events="all" x="#),
            (">p.name</text>", ">p.note</text>"),
            ("p.name stays in p.", "p.note stays in p."),
            ("You can still read p.name.", "You can still move p.name."),
            ("You can assign to p.note.", "You can give p a new value."),
            ("You can also move p.name.", "You can also move p.note."),
            ("All its fields have moved.", "It has no fields."),
        ] {
            let mut p = render();
            assert!(p.timeline_panel.contains(before), "{before}");
            // Change both the visible wording and the structured item.
            p.timeline_panel = p.timeline_panel.replace(before, after);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "accepted {after}"
            );
        }
    });
}

#[test]
fn equal_accounts_cannot_reverse_the_glue_or_swap_field_answers() {
    with_compiler("61/records", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "label").unwrap();
        both(r, |h| h.parts.drops.values_mut().next().unwrap().reverse());
        let bad = facts(&file, r).unwrap_err();
        assert!(format!("{bad:#}").contains("wrong remainder"), "{bad:#}");
    });
    with_compiler("61/evaluating", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "waiting").unwrap();
        both(r, |h| {
            let a = &mut h.gaps.iter_mut().find(|g| g.first == 14).unwrap().slots[0];
            a.fields.swap(0, 1);
        });
        let bad = facts(&file, r).unwrap_err();
        assert!(format!("{bad:#}").contains("wrong permissions"), "{bad:#}");
    });
}

#[test]
fn a_print_of_a_pointer_must_keep_the_original_field_loan() {
    with_compiler("61/evaluating", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for r in records
            .iter_mut()
            .filter(|r| matches!(r.name.as_str(), "pointer" | "both_paths" | "through_copy"))
        {
            facts(&file, r).unwrap();
            both(r, |h| {
                let a = h
                    .shared
                    .arguments
                    .values_mut()
                    .find(|a| a.through.is_some())
                    .unwrap();
                let i = a.through.take().unwrap();
                assert_eq!(h.shared.loans[&i].field, Some(0));
            });
            let bad = facts(&file, r).unwrap_err();
            assert!(
                format!("{bad:#}").contains("wrong held operands"),
                "{bad:#}"
            );
        }
    });
}
