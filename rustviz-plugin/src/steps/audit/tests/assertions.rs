use super::*;
use crate::steps::{formatting::Consumer, history::Action};

#[test]
fn the_two_borrows_are_visible() {
    reject_word_change(
        "84/checking_two_titles",
        "assert_eq! borrows title immutably until it returns.",
        "assert_eq! borrows title mutably until it returns.",
    );
}

#[test]
fn each_address_has_its_own_place_in_the_comparison() {
    with_compiler("84/checking_two_titles", |tcx, mut file| {
        for change_test in [false, true] {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let good = page::render(&file, &records);
            assert!(good.inventory.iter().all(|r| r.drawn));
            publish(tcx, &file, &records, good).unwrap();
            let r = records.iter_mut().find(|r| r.name == "repeated").unwrap();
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
                let (equal, args) = h
                    .events
                    .iter_mut()
                    .find_map(|e| match &mut e.action {
                        Action::Call {
                            format: Some(Consumer::Compare { equal }),
                            args,
                            ..
                        } => Some((equal, args)),
                        _ => None,
                    })
                    .unwrap();
                assert_ne!(args[0], args[1]);
                if change_test {
                    *equal = !*equal
                } else {
                    args.swap(0, 1)
                }
            }
            let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
            let expected = if change_test {
                "wrong comparison"
            } else {
                "wrong format argument for this expression"
            };
            assert!(format!("{err:#}").contains(expected), "{err:#}");
        }
    });
}

#[test]
fn each_successful_check_has_its_own_test_and_polarity() {
    with_compiler("84/testing_the_condition", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let i = records
            .iter()
            .position(|r| r.name == "both_checks")
            .unwrap();
        let expected = records[i]
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .checks
            .clone();
        assert_eq!(expected.len(), 2);
        assert!(expected.iter().all(|(_, _, keep)| *keep));
        for change in 0..3 {
            let observed = &mut records[i]
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .checks;
            observed.clone_from(&expected);
            match change {
                0 => observed[1].2 = false,
                1 => observed.swap(0, 1),
                _ => {
                    observed.pop();
                }
            }
            // The success witness is checked against HIR in the listing pass,
            // independently of the properties of the visible events.
            let err = publish(tcx, &file, &records, page::render(&file, &records))
                .err()
                .expect("accepted a different success");
            assert!(
                format!("{err:#}").contains("wrong operand or continuation at assertion"),
                "{err:#}"
            );
        }
    });
}

#[test]
fn both_inputs_must_arrive_in_order() {
    paths::refused(
        "84/testing_the_condition",
        "both_checks",
        |_, h| {
            let args = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    Action::Compute {
                        operator: history::Operator::Both(..),
                        args,
                        ..
                    } => Some(args),
                    _ => None,
                })
                .unwrap();
            assert_ne!(args[0], args[1]);
            args.swap(0, 1);
            None
        },
        "wrong calculation input",
    );
}

#[test]
fn a_moved_ticket_on_one_way_cannot_be_offered_after_the_check() {
    reject_word_change(
        "84/testing_the_condition",
        "ticket may have moved on L150, so you can’t use ticket.",
        "ticket owns a String.",
    );
}
