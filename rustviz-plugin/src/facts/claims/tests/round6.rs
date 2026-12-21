//! Counterexamples on the borrowck body (mir-opt-level=0).
use super::*;
use MarkWitness::*;

#[test]
fn counted_lane() {
    fixture("", "counted", |f, _| {
        let at = loc(0, 2);
        let src = point_at(f, at);
        let dst = Domain {
            // Require a real stop. A pending lane alone can now
            // end at bb1 without ever reaching the avoided block.
            witness: DrawnSpan {
                from: Cut::At(loc(0, 0)),
                to: vec![Cut::Before(loc(5, 0))],
                arms: vec![],
                avoid: vec![Cut::Before(loc(4, 0))],
            },
            window: Window::Throughout,
            ..src.clone()
        };
        let hit = Hit(at, Phase::Inside);
        let event = solve(f, &src, &hit, Budget::default());
        let r = event.rebase(f, &src, &dst, &Predicate::Borrow(fam1::P::LastUse));
        assert!(r.atoms.is_empty(), "{:?}", r.atoms);
        assert!(solve(f, &dst, &hit, Budget::default()).atoms.is_empty());
        assert!(!r.can_name(&Predicate::Borrow(fam1::P::LastUse), &[], false));
    });
}
#[test]
fn loop_exit() {
    fixture("", "after_for", |f, _| {
        let d = point_at(f, loc(0, 1));
        let hit = Hit(loc(9, 8), Phase::After);
        // into_iter and next can unwind before the final touch.
        mixed(&solve(f, &d, &hit, Budget::default()));
        let checker = Domain { view: View::Borrowck, ..d };
        assert!(!solve(f, &checker, &hit, Budget::default()).maybe.is_empty());
    });
}
#[test]
fn call_edges() {
    fixture("", "returns_normally", |f, a| {
        let d = after_call(f, loc(0, 3));
        let used = Used(a, Local::from_usize(1));
        // Even forever() has both a normal target and an unwind.
        mixed(&solve(f, &d, &used, Budget::default()));
        expect(&solve(f, &after_call(f, loc(1, 3)), &used, Budget::default()), vec![vec![]], vec![]);
    });
    fixture("", "after_never", |f, _| {
        let d = Domain { witness: Point(Cut::AfterNormal(loc(0, 1))), ..point_at(f, loc(0, 1)) };
        assert!(solve(f, &d, &Hit(loc(0, 1), Phase::Inside), Budget::default()).atoms.is_empty());
    });
}
#[test]
fn release_arrival() {
    use crate::facts::draw_model::{sites::FlowRole, EffectKind};
    round3::model("release", |_, m| {
        let edge = m
            .sites
            .edges
            .iter()
            .find(|e| {
                let SiteOrigin::Effect { effect, .. } = m.sites.get(e.to).origin else {
                    return false;
                };
                let id = &m.effect_ids[effect.0 as usize].0;
                e.role == FlowRole::Within
                    && id.role == EffectKind::BorrowEnd
                    && id.occurrence.successor == Some(loc(3, 0))
            })
            .unwrap();
        let mark = MarkRef::Arrival { site: edge.to, incoming: edge.id };
        assert_eq!(witness(m, mark).1, Edge(loc(0, 5), loc(3, 0)));
    });
}
#[test]
fn interval_join() {
    struct Intact;
    impl Monitor for Intact {
        type S = ();
        fn init(&self) {}
        fn step(&self, c: Cut, _: Option<(Location, BranchValue)>, p: Phase, _: &()) -> Step<()> {
            if p == Phase::Inside && c == Cut::At(loc(0, 3)) {
                Step::No
            } else {
                Step::Continue(())
            }
        }
        fn at_end(&self, _: &()) -> bool {
            true
        }
    }
    fixture("", "phases", |f, _| {
        let span = |i| Span { from: vec![Cut::AfterNormal(loc(0, 1))], to: vec![Cut::Before(loc(0, i))] };
        let d = Domain {
            view: View::Borrowck,
            window: Window::Throughout,
            witness: Union(vec![span(3), span(4)]),
            ..point_at(f, loc(0, 1))
        };
        let s = solve(f, &d, &Intact, Budget::default());
        let pred = Predicate::State(fam3::P::Restricted);
        assert!(s.checker_asserts(0, &pred));
        assert!(!s.checker_asserts(1, &pred));
    });
}
#[test]
fn wrong_lane() {
    round3::model("join", |f, m| {
        let (lane, from, to) = m
            .places
            .values()
            .flat_map(|p| p.plan.lanes.values())
            .enumerate()
            .find_map(|(i, l)| {
                l.spans.iter().find_map(|s| {
                    let (a, b) = (s.sites.from?, s.sites.to?);
                    point(m, a)?;
                    point(m, b)?;
                    Some((LaneId(i as u32), a, b))
                })
            })
            .unwrap();
        assert!(matches!(witness(m, MarkRef::Stroke { lane, from, to }).1, DrawnSpan { .. }));
        let d = domain(f, m, MarkRef::Stroke { lane: LaneId(u32::MAX), from, to }, View::Runtime, Window::Throughout);
        assert_eq!(d.witness, Union(vec![]));
        assert_eq!(solve(f, &d, &Hit(loc(0, 0), Phase::Inside), Budget::default()).unknown.len(), 1);
    })
}
#[test]
fn uniform_refine() {
    fixture("", "join", |f, _| {
        let d = point_at(f, loc(3, 0));
        let flat = solve(f, &d, &Hit(loc(3, 0), Phase::Inside), Budget { nodes: 1000, labels: 0 });
        let arms = solve(f, &d, &Hit(loc(1, 0), Phase::Before), Budget::default());
        assert_eq!(arms.atoms.len(), 2);
        let (l, r) = flat.refine(&arms);
        assert_eq!(r.atoms, arms.atoms);
        assert_eq!((r.yes, r.no), (arms.yes, arms.no));
        assert_eq!(l.atoms, r.atoms);
        assert_eq!(l.yes.len(), 2);
    })
}

pub(super) fn typed(name: &str, bb: usize, paths: usize, reader: bool) {
    let mut found = false;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        if f.func != name {
            return;
        }
        found = true;
        let body = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
        let at = loc(bb, 0);
        if reader {
            let g = traces::read(tcx, body, View::Runtime);
            let ps = differential::enumerate(&g).unwrap();
            assert_eq!(ps.len(), paths, "{name}");
            assert!(ps.iter().all(|p| !p.steps.iter().any(|s| s.0 == at)));
        } else {
            let d = point_at(f, at);
            let s = solve(f, &d, &Hit(at, Phase::Inside), Budget::default());
            assert!(s.atoms.is_empty(), "{name}: {:?}", s.atoms);
        }
    });
    assert!(found)
}
macro_rules! exhaust {
    ($test:ident,$reader:ident,$bb:literal,$paths:literal) => {
        #[test]
        fn $test() {
            typed(stringify!($test), $bb, $paths, false)
        }
        #[test]
        fn $reader() {
            typed(stringify!($test), $bb, $paths, true)
        }
    };
}
exhaust!(bytes, read_bytes, 1, 256);
exhaust!(signed_bytes, read_signed_bytes, 1, 256);
exhaust!(chars, read_chars, 1, 2);
exhaust!(bools, read_bools, 1, 2);
exhaust!(option_void, read_option_void, 2, 1);
exhaust!(impossible, read_impossible, 0, 0);
exhaust!(indirect, read_indirect, 2, 1);
exhaust!(signed_ranges, read_signed_ranges, 1, 2);
// The targetless call to make() -> Void finishes one path in
// bb0. Its sole successor bb1 is cleanup and never runs in Runtime.
exhaust!(no_result, read_no_result, 1, 1);

#[test]
fn no_result_cuts() {
    fixture("", "no_result", |f, _| {
        let at = loc(0, 3);
        let hit = Hit(at, Phase::Inside);
        let mut d = point_at(f, at);
        expect(&solve(f, &d, &hit, Budget::default()), vec![vec![]], vec![]);
        d.witness = Point(Cut::AfterNormal(at));
        expect(&solve(f, &d, &hit, Budget::default()), vec![], vec![]);
    });
}

#[test]
fn infinite_suffix_is_not_a_witness() {
    // Model a genuinely exitless suffix by replacing the synthetic
    // unwind with just its normal continuation, before building caches.
    round3::model("partial_spin", |f, _| {
        let graph = std::sync::Arc::get_mut(&mut f.cfgs[0].as_mut().unwrap().0).unwrap();
        assert!(graph.blocks[3].diverges);
        graph.blocks[3].diverges = false;
        let d = after_call(f, loc(0, 3));
        let used = Hit(loc(5, 4), Phase::After);
        // Both the cached and the fully expanded path must ignore
        // the non-returning arm, including an early sticky hit on it.
        for budget in [Budget::default(), Budget { nodes: 1000, labels: 1000 }] {
            expect(&solve(f, &d, &used, budget), vec![vec![]], vec![]);
            assert!(solve(f, &point_at(f, loc(3, 0)), &Hit(loc(3, 0), Phase::Inside), budget).atoms.is_empty());
        }
    })
}
