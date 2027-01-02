//! A private result can still owe a visible read. Keep the tests for
//! its evidence separate from the tests for its appearance.
use super::*;
use crate::steps::written;
use history::{Action, View};

#[test]
fn both_copies_need_their_own_occurrence_before_the_update() {
    with_compiler("84/borrowing_a_sum", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        let original = draw();
        let doc = Document::parse(&original.timeline_panel).unwrap();
        let mut erased = 0;
        for mark in doc.descendants().filter(|n| {
            n.attribute("data-rv-kind") == Some("dot")
                && n.attribute("data-rv-label") == Some("x")
                && n.attribute("data-rv-line") == Some("130")
        }) {
            let mut changed = draw();
            changed.timeline_panel.replace_range(mark.range(), "");
            Document::parse(&changed.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, changed).is_err());
            erased += 1;
        }
        assert_eq!(erased, 2);
        publish(tcx, &file, &records, original).unwrap();
    })
}

#[test]
fn no_arrow_can_pay_for_the_wrong_constant() {
    with_compiler("84/comparing_page_numbers", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let original = page::render(&file, &records).timeline_panel;
        let i = records.iter().position(|r| r.name == "smaller").unwrap();
        let proof = |r: &mut Record| {
            let p = r.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
            std::mem::take(&mut p.addresses)
        };
        let edges = proof(&mut records[i]);
        assert_eq!(edges.len(), 1);
        let changed = page::render(&file, &records);
        assert_eq!(original, changed.timeline_panel);
        let err = publish(tcx, &file, &records, changed).unwrap_err();
        assert!(
            format!("{err:#}").contains("missing promoted address"),
            "{err:#}"
        );
        records[i]
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .addresses = edges;
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
    });
}

#[test]
fn an_implicit_reborrow_needs_the_right_input() {
    with_compiler("84/comparing_page_numbers", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let original = page::render(&file, &records).timeline_panel;
        let r = records.iter_mut().find(|r| r.name == "constants").unwrap();
        let wrong = |views: &mut history::Views| {
            for n in 0..2 {
                let View::PromotedAddress { reborrow, .. } = views.get_mut(&n).unwrap() else {
                    panic!()
                };
                assert_eq!(*reborrow, n == 1);
                *reborrow = !*reborrow;
            }
        };
        let tail = r.written.as_mut().ok().unwrap().body.tail.as_mut().unwrap();
        let written::Form::Call { views, .. } = &mut tail.form else {
            panic!()
        };
        wrong(views);
        for h in [
            r.values.as_mut().unwrap().as_mut().unwrap().single_mut(),
            &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed,
        ] {
            let views = h
                .events
                .iter_mut()
                .find_map(|ev| match &mut ev.action {
                    Action::Call { views, .. } => Some(views),
                    _ => None,
                })
                .unwrap();
            wrong(views);
        }
        let changed = page::render(&file, &records);
        assert_eq!(original, changed.timeline_panel);
        let err = publish(tcx, &file, &records, changed).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong call conversion"),
            "{err:#}"
        );
    });
}

#[test]
fn a_number_needs_no_drop_glue() {
    with_compiler("84/the_order_of_borrows", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let original = page::render(&file, &records).timeline_panel;
        let r = records.iter_mut().find(|r| r.name == "adding_one").unwrap();
        for h in [
            r.values.as_mut().unwrap().as_mut().unwrap().single_mut(),
            &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed,
        ] {
            let drop = h
                .events
                .iter_mut()
                .find_map(|ev| match &mut ev.action {
                    Action::EndTemporary { dropped, .. } => Some(dropped),
                    _ => None,
                })
                .unwrap();
            assert!(!*drop);
            *drop = true;
        }
        let changed = page::render(&file, &records);
        assert_eq!(original, changed.timeline_panel);
        assert!(publish(tcx, &file, &records, changed).is_err());
    });
}
