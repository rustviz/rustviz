//! Give the gate two agreeing accounts, including results with the
//! right source extent and argument count but the wrong destination type.
use super::*;
use crate::steps::{
    history::{Action, Input},
    words::Ground,
    written,
};

#[test]
fn each_argument_must_come_from_its_written_expression() {
    with_compiler("20/ordinary_calls", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let good = page::render(&file, &records);
        assert!(good.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, good).unwrap();
        for name in ["join", "update", "sum"] {
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            let f = r.written.as_ref().ok().unwrap();
            let proposed = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
            let proof = r.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
            for h in [proposed, &mut proof.observed] {
                let inputs = h
                    .events
                    .iter_mut()
                    .find_map(|e| match &mut e.action {
                        Action::Call { args, .. } if args.len() == 2 => Some(args),
                        _ => None,
                    })
                    .unwrap();
                assert_ne!(inputs[0], inputs[1]);
                inputs.swap(0, 1);
                // Both independent histories record grants in argument
                // order. Keep the altered call internally consistent.
                if name == "join" {
                    let grants = h.shared.writable.values_mut().next().unwrap();
                    assert_eq!(grants.len(), 2);
                    grants.swap(0, 1);
                }
            }
            let err = Facts::check(
                tcx,
                r.def,
                &file,
                f,
                r.proof.as_ref().unwrap().as_ref().unwrap(),
            )
            .err()
            .unwrap_or_else(|| panic!("accepted reversed arguments in {name}"));
            assert!(
                format!("{err:#}").contains("wrong call or operand producer"),
                "{err:#}"
            );
        }
    });
}

#[test]
fn changing_both_results_cannot_deliver_a_string_to_a_number() {
    with_compiler("20/ordinary_calls", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        for name in ["read", "receive", "count"] {
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            let f = r.written.as_mut().ok().unwrap();
            let proposed = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
            Facts::check(
                tcx,
                r.def,
                &file,
                f,
                r.proof.as_ref().unwrap().as_ref().unwrap(),
            )
            .unwrap();
            let proof = r.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
            let change = |h: &mut History| {
                let ty = h
                    .events
                    .iter_mut()
                    .find_map(|e| match &mut e.action {
                        Action::Call { result, .. } => Some(result),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(*ty, Kind::Value(Ground::Usize));
                *ty = Kind::Value(Ground::String);
            };
            change(proposed);
            change(&mut proof.observed);
            let expression = if let Some(e) = &mut f.body.tail {
                e
            } else {
                match &mut f.body.statements[0].action {
                    written::Action::Let { value: Some(e), .. } => e,
                    written::Action::Evaluate(written::Expr {
                        form: written::Form::Assign { value, .. },
                        ..
                    }) => value.as_mut(),
                    _ => panic!(),
                }
            };
            assert!(matches!(expression.form, written::Form::Call { .. }));
            expression.ty = Kind::Value(Ground::String);
            assert_eq!(proposed, &proof.observed);
            let problem = Facts::check(
                tcx,
                r.def,
                &file,
                f,
                r.proof.as_ref().unwrap().as_ref().unwrap(),
            )
            .err()
            .unwrap_or_else(|| panic!("accepted agreeing types for {name}"));
            assert!(
                format!("{problem:#}").contains("receiving type"),
                "{problem:#}"
            );
        }
    });
}

#[test]
fn a_different_name_is_a_different_input_even_of_the_same_type() {
    with_compiler("20/ordinary_calls", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "update").unwrap();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
        let f = r.written.as_ref().ok().unwrap();
        let event = proof
            .observed
            .events
            .iter()
            .find_map(|e| match &e.action {
                Action::Call { args, .. } => match args[1] {
                    Input::From(i) => Some(i),
                    _ => None,
                },
                _ => None,
            })
            .unwrap();
        let Action::Read {
            source, receipt, ..
        } = &mut proof.observed.events[event].action
        else {
            panic!()
        };
        assert_eq!(source.slot, 1);
        source.slot = 0;
        *receipt = 0;
        let err = Facts::check(
            tcx,
            r.def,
            &file,
            f,
            r.proof.as_ref().unwrap().as_ref().unwrap(),
        )
        .err()
        .expect("accepted n in place of change");
        assert!(
            format!("{err:#}").contains("wrong occurrence on selected way"),
            "{err:#}"
        );
    });
}

#[test]
fn both_characters_of_a_comparison_and_both_borrows_are_owed() {
    with_compiler("20/compare_titles", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        let page = draw();
        assert!(page.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, page).unwrap();
        let mut p = draw();
        // Discard the second link, keeping both characters.
        let start = p.code_panel.find(">=</tspan>").unwrap() + ">=</tspan>".len();
        let end = start + p.code_panel[start..].find(">=</tspan>").unwrap() + ">=</tspan>".len();
        p.code_panel.replace_range(start..end, "=");
        Document::parse(&p.code_panel).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());
        for (before, after) in [
            ("== borrows first immutably", "== borrows second immutably"),
            ("== borrows a immutably", "== borrows a mutably"),
            (
                "== has returned, so this immutable borrow of first",
                "== has returned, so this immutable borrow of second",
            ),
            ("The result of == goes into", "The result of != goes into"),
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
fn a_pattern_has_its_own_loan_but_the_text_supplies_the_result() {
    alter_both(
        "84/the_heading",
        "heading",
        "wrong required argument or extent",
        |h| {
            let Action::Call { requires, .. } = &mut h.events[5].action else {
                panic!("where is trim_start_matches?")
            };
            assert_eq!(requires.len(), 1);
            assert_eq!(requires[0].position, 0);
            requires[0].position = 1;
        },
    );
    alter_both("84/the_heading", "heading", "wrong String guarantee", |h| {
        let Action::Call { slice_of, .. } = &mut h.events[5].action else {
            panic!("where is trim_start_matches?")
        };
        assert!(slice_of.replace(0).is_none());
    });
}

#[test]
fn a_call_to_drop_can_copy_or_move() {
    for (before, after) in [
        ("title is copied into drop.", "title moves into drop."),
        ("page moves into drop.", "page is copied into drop."),
        ("s moves into drop.", "s is dropped here."),
    ] {
        reject_word_change("84/returning_a_book", before, after);
    }
}

#[test]
fn reading_through_a_number_cannot_be_a_loan_of_a_local() {
    for (before, after) in [
        (
            "an immutable reference to a constant.",
            "an immutable reference to a string literal.",
        ),
        ("a constant or score", "score or score"),
        (
            "an immutable reference to a constant for the call",
            "an immutable reference to full for the call",
        ),
    ] {
        reject_word_change("84/looking_for_a_number", before, after);
    }
}

#[test]
fn require_the_actual_address_and_the_operation_inside_it() {
    with_compiler("84/looking_for_a_number", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let good = page::render(&file, &records);
        assert!(good.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, good).unwrap();
        let proof = records
            .iter_mut()
            .find(|r| r.name == "any_mark")
            .unwrap()
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut();
        let (_, steps) = &mut proof.addresses[0];
        assert_eq!(steps[0].operator, history::Operator::Not);
        steps[0].operator = history::Operator::Neg;
        let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
        assert!(
            format!("{err:#}").contains("different operator in constant"),
            "{err:#}"
        );
    });
}

#[test]
fn a_local_argument_cannot_disappear_into_a_constant() {
    with_compiler("84/looking_for_a_number", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let r = records
            .iter_mut()
            .find(|r| r.name == "another_score")
            .unwrap();
        let proposed = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
        let observed = &mut r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .observed;
        for h in [proposed, observed] {
            let args = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    Action::Call { args, .. } if args.len() == 2 => Some(args),
                    _ => None,
                })
                .unwrap();
            assert!(matches!(args[1], Input::From(_)));
            args[1] = Input::Constant;
        }
        let err = Member::derive(tcx, &file, &Grid::new(&file), r)
            .err()
            .expect("accepted missing borrow");
        assert!(
            format!("{err:#}").contains("incomplete saved arguments"),
            "{err:#}"
        );
    });
}

#[test]
fn a_number_and_its_error_are_one_value() {
    reject_word_change("84/reading_a_price", "ParseIntError", "ParseFloatError");
    reject_word_change("84/two_result_types", "crate::Result", "Result");
}

#[test]
fn the_variant_and_the_order_of_constant_fields_come_from_the_program() {
    use crate::steps::arithmetic::promoted::Product;
    with_compiler("84/checking_a_ticket", |tcx, mut file| {
        for (name, reason) in [
            ("two_numbers", "different literal in constant"),
            ("the_price", "different literal in constant"),
            ("missing", "wrong constant shape"),
            ("present", "missing printed literal"),
        ] {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let proof = records
                .iter_mut()
                .find(|r| r.name == name)
                .unwrap()
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut();
            let root = proof.addresses[0].1.last_mut().unwrap();
            match name {
                "missing" => root.product = Some(Product::Tuple),
                "present" => proof.addresses.clear(),
                _ => root.args.swap(0, 1),
            }
            let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
            assert!(format!("{err:#}").contains(reason), "{name} {err:#}");
        }
    });
}

#[test]
fn only_the_temporary_ticket_has_a_local_owner() {
    with_compiler("84/checking_a_ticket", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for (name, owns, drops) in [
            ("checking_a_ticket", false, false),
            ("checking_the_number", true, false),
            ("missing", false, false),
            ("paying", true, true),
        ] {
            let proof = records
                .iter_mut()
                .find(|r| r.name == name)
                .unwrap()
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut();
            let ends = proof
                .observed
                .events
                .iter()
                .filter_map(|e| match e.action {
                    Action::EndTemporary { dropped, .. } => Some(dropped),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(
                ends,
                owns.then_some(drops).into_iter().collect::<Vec<_>>(),
                "{name}"
            );
            assert_eq!(proof.addresses.len(), usize::from(!owns), "{name}");
        }
    });
}
