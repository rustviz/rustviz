//! Locations refer to the unoptimised NLL bodies in fixtures.rs.
use super::*;

#[test]
fn mixed_exit() {
    fixture("", "mixed_exit", |f, a| {
        // bb2 copies _2 before exit(3). bb4 returns without a second copy.
        let used = Used(a, Local::from_usize(2));
        mixed(&solve(f, &point_at(f, loc(0, 2)), &used, Budget::default()));
        let s = solve(f, &after_call(f, loc(0, 3)), &used, Budget::default());
        expect(&s, vec![vec![edge(1, 4, Otherwise)]], vec![vec![edge(1, 4, Case(0))]]);
    })
}

#[test]
fn assertion_reads() {
    fixture("", "assertion_args", |f, a| {
        // _7 = &_1 at bb1[5] follows touch(*a) only on return.
        let used = |at, l| solve(f, &point_at(f, at), &Used(a, Local::from_usize(l)), Budget::default());
        mixed(&used(loc(0, 2), 1));
        // The equality test takes &(*_9). Failure takes it again
        // to supply assert_failed, while success discards _9.
        mixed(&used(loc(1, 18), 9)); // eq can unwind before the switch
        let resumed = solve(f, &after_call(f, loc(1, 21)), &Used(a, Local::from_usize(9)), Budget::default());
        expect(&resumed, vec![vec![edge(2, 0, Case(0))]], vec![vec![edge(2, 0, Otherwise)]]);
    })
}

#[test]
fn packed_arguments() {
    fixture("", "multi_format", |f, a| {
        // _7 = &_1, StorageLive(_8), _8 = &_2, _6 = (move _7, move _8).
        for (i, l) in [(5, 1), (7, 2)] {
            let s = solve(f, &point_at(f, loc(0, i)), &Used(a, Local::from_usize(l)), Budget::default());
            expect(&s, vec![], vec![vec![]]);
        }
    })
}

#[test]
fn comparison_widths() {
    // 3 > 5, -4 <= -6, and 65537 == 1 are false.
    for bb in [1, 5, 9] {
        for reader in [false, true] {
            round6::typed("compare_ints", bb, 1, reader);
        }
    }
}

#[test]
fn tail_exit() {
    round3::model("tail", |_, m| {
        let exits = |arg| m.sites.exits.iter().filter(|((l, _), _)| l.index() == arg)
            .flat_map(|(_, points)| points.iter().copied()).collect::<BTreeSet<_>>();
        for arg in [1, 2] {
            assert_eq!(exits(arg), BTreeSet::from([loc(2, 3), loc(4, 1)]));
        }
    });
}

#[test]
fn both_operands_literal() {
    fixture("fub3_never_param", "main", |f, _| {
        // bb0 switches on Gt(const 1_i32, const 5_i32).
        let at = loc(1, 0);
        assert!(solve(f, &point_at(f, at), &Hit(at, Phase::Inside), Budget::default()).atoms.is_empty());
    });
}
