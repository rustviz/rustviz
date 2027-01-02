//! A physical edge can change without moving the printed end.
//! Ask the compiler for that loss again, even on the short path.
use super::*;

#[test]
fn a_shared_early_stop_in_the_wrong_place() {
    refused_at(
        "141/ranges",
        "one",
        |v, h| {
            if v == 1 {
                let tests = &mut h.turns[0].trial.as_mut().unwrap().tests;
                assert_eq!(tests.len(), 1);
                tests.push(history::Probe::High(0));
            }
            None
        },
        "wrong dispatch",
        Some(Additional::Listing("wrong comparison sequence")),
    );
}

#[test]
fn the_two_readings_cannot_change_the_comparison_sign_together() {
    refused_at(
        "141/ranges",
        "one",
        |_, h| {
            let history::Label::Case {
                selector: history::Selector::Range { inclusive, .. },
                ..
            } = &mut h.turns[0].fork.arms[0].label
            else {
                panic!("missing comparison")
            };
            *inclusive = false;
            None
        },
        "wrong dispatch",
        Some(Additional::Listing("different comparison bound")),
    );
}

#[test]
fn a_slot_cannot_disappear_at_the_first_comparison_when_the_second_needs_it() {
    with_compiler("141/intervals", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "both").unwrap();
        let grid = Grid::new(&file);
        Member::derive(tcx, &file, &grid, r).unwrap();
        let paths = r.proof.as_mut().unwrap().as_mut().unwrap();
        let p = paths.values_mut().next().unwrap();
        let d = &p.loans.instructions;
        let [first, entry] = d.switches[0];
        let edge = &mut p.loans.ends[0];
        assert!(first + 1 < entry);
        assert_eq!(edge.after, d.path[first]);
        // Earlier on precisely the same walk. Retain the order,
        // the incidence on both ends and every event date.
        edge.after = d.path[first - 2];
        edge.before = d.path[first - 1];
        let error = Member::derive(tcx, &file, &grid, r)
            .err()
            .expect("early loss");
        assert!(
            format!("{error:#}").contains("wrong side of empty candidate or comparison"),
            "{error:#}"
        );
    });
}

#[test]
fn the_linked_read_needs_all_of_its_compiler_uses() {
    with_compiler("141/intervals", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "later").unwrap();
        let grid = Grid::new(&file);
        Member::derive(tcx, &file, &grid, r).unwrap();
        let paths = r.proof.as_mut().unwrap().as_mut().unwrap();
        let p = paths.values_mut().nth(6).unwrap();
        let d = &mut p.loans.instructions;
        let [first, _] = d.switches[0];
        let uses = d.uses.get_mut(&d.named[&1]).unwrap();
        let k = uses.binary_search(&(first + 1)).unwrap();
        uses.remove(k);
        let error = Member::derive(tcx, &file, &grid, r)
            .err()
            .expect("missing intermediate use");
        assert!(
            format!("{error:#}").contains("different test uses"),
            "{error:#}"
        );
    });
}

#[test]
fn the_caption_names_only_the_written_arm() {
    reject_word_change(
        "141/ranges",
        "Arm 1.",
        "Arm 1. Rust checks both bounds, lower first.",
    );
    reject_word_change(
        "141/ranges",
        "Arm 3.",
        "Arm 3. Rust tests arms 1 and 3 together.",
    );
    reject_word_change(
        "141/ranges",
        "The if block.",
        "The if block. Rust checks both bounds, lower first.",
    );
    reject_word_change("141/ranges", "Arm 3.", "Arm 2.");
}
