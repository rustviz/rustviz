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
