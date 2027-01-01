use super::*;
use history::{Action, Element, Literal};

#[test]
fn even_two_matching_texts_need_the_right_element_and_length() {
    with_compiler("20/lists", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        let good = draw();
        assert!(good.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, good).unwrap();
        for (before, after) in [
            ("(element 0)", "(element 1)"),
            ("a moves into shelf", "b moves into shelf"),
            ("makes 2 clones", "makes 3 clones"),
            ("drops the supplied value", "keeps the supplied value"),
            ("(length)", "(element 1)"),
            ("with 4 elements", "with 3 elements"),
        ] {
            let mut p = draw();
            assert!(p.timeline_panel.contains(before));
            p.timeline_panel = p.timeline_panel.replace(before, after);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{after}");
        }
    });
}

#[test]
fn the_written_list_is_evidence_even_when_both_histories_change() {
    with_compiler("20/lists", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        for name in ["zero", "scores"] {
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            let a = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
            let b = &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed;
            for h in [a, b] {
                let fields = h
                    .events
                    .iter_mut()
                    .find_map(|e| match &mut e.action {
                        Action::Build { fields, .. } => Some(fields),
                        _ => None,
                    })
                    .unwrap();
                if name == "zero" {
                    let Element::Constant { value, .. } = &mut fields[1].element else {
                        panic!()
                    };
                    let Literal::Scalar { bits, .. } = &mut value.value else {
                        panic!()
                    };
                    *bits = "3".into();
                } else {
                    // Lose just the last written literal. No mark
                    // accounted for it in the first place.
                    fields.pop().unwrap();
                }
            }
            let draft = page::render(&file, &records);
            let err = publish(tcx, &file, &records, draft).unwrap_err();
            assert!(
                format!("{err:#}").contains(&format!("lists for {name}")),
                "{err:#}"
            );
            records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
        }
    });
}
