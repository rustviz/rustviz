use super::*;

#[test]
fn the_copy_is_of_one_element() {
    reject_word_change(
        "84/the_number_in_a_row",
        "One element is copied through row",
        "What row points to is copied",
    );
}

#[test]
fn a_slice_key_cannot_serve_two_reads() {
    use history::{Action, Input};
    paths::refused(
        "84/the_number_in_a_row",
        "sum",
        |_, h| {
            let mut keys = h.events.iter_mut().filter_map(|e| match &mut e.action {
                Action::Load {
                    index:
                        Some(history::Subscript {
                            key: Input::From(k),
                            ..
                        }),
                    ..
                } => Some(k),
                _ => None,
            });
            let first = *keys.next().unwrap();
            let second = keys.next().unwrap();
            assert_ne!(*second, first);
            *second = first;
            None
        },
        "different indirect source",
    );
}

#[test]
fn another_copy_of_the_same_seat_is_too_late() {
    with_compiler("84/reading_a_seat", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "twice").unwrap();
        let paths = r.proof.as_mut().unwrap().as_mut().unwrap();
        witnesses::compiler_edges(tcx, r.def, paths).unwrap();
        let visit = paths.values_mut().next().unwrap();
        let copies = visit
            .observed
            .events
            .iter()
            .enumerate()
            .filter_map(|(k, e)| {
                matches!(e.action, history::Action::Load { index: Some(_), .. }).then_some(k)
            })
            .collect::<Vec<_>>();
        assert_eq!(copies.len(), 2);
        let dates = &mut visit.loans.instructions.points;
        dates[copies[0]] = dates[copies[1]];
        let err = witnesses::compiler_edges(tcx, r.def, paths).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong first compiler conflict at read"),
            "{err:#}"
        );
    });
}
