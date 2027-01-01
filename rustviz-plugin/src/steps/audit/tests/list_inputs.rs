use super::*;

#[test]
fn a_generated_parent_cannot_stand_for_its_written_child() {
    use crate::steps::Reason;
    with_compiler("84/written_in_macros", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let p = page::render(&file, &records);
        assert!(p
            .inventory
            .iter()
            .map(|f| f.drawn)
            .eq([false, false, false, false, true]));
        publish(tcx, &file, &records, p).unwrap();

        let original = records[0].written.as_ref().err().unwrap();
        assert_eq!(original.reason, Reason::If);
        let test = original.site.unwrap();
        let start = file.text.find("vec!").unwrap();
        let end = test.end + 1;
        let outer = file.range(start, end).unwrap();
        let other_body = records[1].written.as_ref().err().unwrap().site.unwrap();
        for (reason, site) in [
            (Reason::If, outer),
            (Reason::IfArgument, test),
            (Reason::Match, test),
            (Reason::Match, other_body),
        ] {
            let err = records[0].written.as_mut().err().unwrap();
            err.site = Some(site);
            err.reason = reason;
            let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
            assert!(format!("{err:#}").contains("no source witness"), "{err:#}");
        }
    })
}

#[test]
fn storing_the_result_continues_the_borrow_until_the_list_is_used() {
    with_compiler("84/storing_a_slice", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        let p = draw();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, p).unwrap();

        for (right, wrong) in [
            ("[[22,55,58]]", "[[22,11,15]]"),
            (
                "result is passed to push, so this borrow ends on L4",
                "result is passed to push, so this borrow ends on L3",
            ),
            (
                "result is passed to insert, so this borrow ends on L11",
                "result is passed to insert, so this borrow ends on L9",
            ),
        ] {
            let mut p = draw();
            assert!(p.timeline_panel.contains(right), "{right}");
            p.timeline_panel = p.timeline_panel.replace(right, wrong);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{wrong}");
        }
    })
}

#[test]
fn an_address_passed_to_a_method_keeps_the_list_borrowed_until_return() {
    reject_word_change(
        "84/first_title",
        "len has returned, so this immutable borrow of books ends here.",
        "The element has been copied, so this immutable borrow of books ends here.",
    );
}

#[test]
fn a_constant_at_the_same_cut_does_not_consume_the_tag_again() {
    with_compiler("27/still_checked", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        assert!(page.inventory.iter().all(|f| f.drawn));
        publish(tcx, &file, &records, page).unwrap();
    });
}

#[test]
fn the_tag_uses_the_option_before_the_switch() {
    for name in [
        "a_book_on_loan",
        "the_last_page",
        "check_both_ways",
        "look_again",
    ] {
        with_compiler("84/the_last_page", move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let page = page::render(&file, &records);
            assert!(page.inventory.iter().all(|f| f.drawn));
            publish(tcx, &file, &records, page).unwrap();
            let record = records.iter_mut().find(|r| r.name == name).unwrap();
            let proof = record
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .values_mut()
                .next()
                .unwrap();
            let h = &proof.observed;
            let date = &mut proof.loans.instructions;
            let read = h.turns[0].start - 1;
            let switch = date.switches[0][0];
            assert_eq!(date.points[read] + 1, switch);
            if name == "the_last_page" || name == "check_both_ways" {
                assert!(
                    matches!(h.events[read].action, history::Action::InspectResult {call} if call+1==read)
                );
                let ends = &h.shared.ends;
                assert_eq!(h.shared.loans[&ends[0].issue].owner, 1);
                assert_eq!(h.shared.loans[&ends[1].issue].owner, 0);
                assert_eq!(ends[0].last().unwrap().after, read - 2);
                assert_eq!(ends[1].last().unwrap().after, read);
            }
            date.points[read] = switch;
            let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
            assert!(
                format!("{err:#}").contains("tag read at wrong instruction"),
                "{err:#}"
            );
        });
    }
}
