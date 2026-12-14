//! Round five counterexamples. See fixtures.rs for the source programs.
use super::*;
use MarkWitness::*;

#[test]
fn filtered_permission() {
    fixture("", "checker", |f, _| {
        let d = Domain {
            view: View::Borrowck,
            witness: Route {
                from: SegmentPoint::After(loc(2, 1)),
                avoid: BTreeSet::new(),
                at: Cut::OnEdge(loc(3, 0), loc(3, 1)),
            },
            ..point_at(f, loc(3, 1))
        };
        let s = solve(f, &d, &Hit(loc(2, 1), Phase::Before), Budget::default());
        assert_eq!(s.yes.len(), 1);
        assert!(!s.checker_asserts(0, &Predicate::State(fam3::P::Permitted)));
    })
}
#[test]
fn rejected_lane() {
    fixture("", "join", |f, _| {
        let d = Domain {
            window: Window::Throughout,
            witness: LaneSpan {
                from: Cut::At(loc(0, 6)),
                to: Cut::Before(loc(3, 0)),
                avoid: vec![Cut::Before(loc(2, 0))],
            },
            ..point_at(f, loc(0, 6))
        };
        let s = solve(f, &d, &Hit(loc(1, 0), Phase::Inside), Budget::default());
        assert_eq!(s.yes.len(), 1);
        let r = s.rebase(f, &d, &point_at(f, loc(2, 0)), &Predicate::Borrow(fam1::P::LastUse));
        assert_eq!(r.unknown.len(), 1);
    })
}
#[test]
fn copied_domain() {
    fixture("", "excluded_copy", |f, _| {
        let mut d = point_at(f, loc(7, 0));
        let run = |d: &Domain| solve(f, d, &Hit(loc(7, 0), Phase::Inside), Budget::default());
        assert!(run(&d).atoms.is_empty());
        d.view = View::Borrowck;
        assert_eq!(run(&d).yes.len(), 1);
    })
}
pub(super) struct Instruction(pub(super) Location);
impl Monitor for Instruction {
    type S = ();
    fn init(&self) {}
    fn step(&self, c: Cut, _: Option<(Location, BranchValue)>, p: Phase, _: &()) -> Step<()> {
        if p == Phase::Inside && c == Cut::At(self.0) {
            Step::Yes
        } else {
            Step::Continue(())
        }
    }
    fn at_end(&self, _: &()) -> bool {
        false
    }
}
#[test]
fn inclusive_next_at() {
    fixture("", "again", |f, _| {
        let call = loc(2, 3);
        let d = Domain {
            window: Window::Throughout,
            witness: Span { from: vec![Cut::AfterNormal(call)], to: vec![Cut::At(call)] },
            ..point_at(f, call)
        };
        let s = solve(f, &d, &Instruction(call), Budget::default());
        // The backedge can finish at bb1 or reach the next At.
        assert_eq!((s.maybe.len(), s.no.len(), s.atoms.len()), (1, 1, 2));
    })
}
#[test]
fn unwind_before_restart() {
    fixture("", "again", |f, _| {
        let call = loc(2, 3);
        let d = Domain {
            view: View::Borrowck,
            window: Window::Throughout,
            witness: Span { from: vec![Cut::AfterNormal(call)], to: vec![Cut::Before(loc(4, 0))] },
            ..point_at(f, call)
        };
        let s = solve(f, &d, &Instruction(call), Budget::default());
        assert!(!s.yes.is_empty() || !s.maybe.is_empty(), "{:?}", s.atoms);
    })
}
#[test]
fn checker_naming() {
    fixture("", "checker", |f, _| {
        let d = Domain { view: View::Borrowck, ..point_at(f, loc(3, 0)) };
        let s = solve(f, &d, &Hit(loc(2, 1), Phase::Before), Budget::default());
        let gs = &s.atoms[*s.yes.first().unwrap()].guards;
        for kind in [&Predicate::State(fam3::P::Permitted), &Predicate::State(fam3::P::Restricted)] {
            assert!(!s.can_name(kind, gs, false));
        }
    })
}
#[test]
fn counted_cycle() {
    fixture("", "counted", |f, a| {
        let s = solve(f, &point_at(f, loc(0, 2)), &Used(a, Local::from_usize(1)), Budget::default());
        // Even a loop with no arithmetic checks has a FalseUnwind.
        mixed(&s);
    })
}
#[test]
fn counted_checked_cycle() {
    fixture("", "counted_checked", |f, a| {
        // After the first touch returns, both the loop header and
        // the overflow assertion can interrupt the loop.
        // The model cannot relate the overflow flag to i < 3.
        let d = after_call(f, loc(0, 3));
        mixed(&solve(f, &d, &Used(a, Local::from_usize(1)), Budget::default()));
    })
}
#[test]
fn return_via() {
    struct Via;
    impl Monitor for Via {
        type S = ();
        fn init(&self) {}
        fn step(&self, c: Cut, v: Option<(Location, BranchValue)>, _: Phase, _: &()) -> Step<()> {
            if let Cut::AfterNormal(l) = c {
                assert_eq!(v, Some((l, Normal)));
                Step::Yes
            } else {
                Step::Continue(())
            }
        }
        fn at_end(&self, _: &()) -> bool {
            false
        }
    }
    fixture("", "returns", |f, _| {
        let d = Domain { witness: Point(Cut::AfterNormal(loc(0, 1))), ..point_at(f, loc(0, 1)) };
        assert_eq!(solve(f, &d, &Via, Budget::default()).yes.len(), 1);
    })
}
#[test]
fn postselect_labels() {
    struct Choice;
    impl Monitor for Choice {
        type S = ();
        fn init(&self) {}
        fn step(&self, c: Cut, _: Option<(Location, BranchValue)>, p: Phase, _: &()) -> Step<()> {
            match (p, c.at().block.index()) {
                (Phase::After, 5) => Step::Yes,
                (Phase::After, 7) => Step::No,
                _ => Step::Continue(()),
            }
        }
        fn at_end(&self, _: &()) -> bool {
            false
        }
    }
    fixture("", "label_loop", |f, _| {
        let d = point_at(f, loc(2, 1));
        for labels in 0..128 {
            let s = solve(f, &d, &Choice, Budget { nodes: 500, labels });
            if s.cutoffs > 0 {
                assert_eq!(s.atoms.len(), 1, "partial labels={labels} {:?}", s.atoms);
                assert_eq!(s.unknown.len(), 1);
            }
            assert!(
                !s.can_name(
                    &Predicate::State(fam3::P::Owns),
                    &[Guard::EnteredBackedge(LoopId(loc(1, 0).block))],
                    false
                ),
                "labels={labels} {:?}",
                s.atoms
            );
        }
    })
}
#[cfg(target_arch = "x86_64")]
#[test]
fn asm_stores() {
    fixture("", "outputs", |f, a| {
        let d = point_at(f, loc(3, 0));
        for i in [2, 3] {
            let s = solve(f, &d, &Assigned(a, Local::from_usize(i), vec![loc(1, 1)]), Budget::default());
            expect(&s, vec![vec![edge(0, 7, Otherwise)]], vec![vec![edge(0, 7, Case(0))]]);
        }
    })
}

#[test]
fn forced_boundaries() {
    struct Boundary(Location, Location);
    impl Monitor for Boundary {
        type S = ();
        fn init(&self) {}
        fn needs_via(&self, _: &()) -> bool {
            false
        }
        fn step(&self, c: Cut, v: Option<(Location, BranchValue)>, p: Phase, _: &()) -> Step<()> {
            if c == Cut::Before(self.1) && p == Phase::Inside {
                assert_eq!(v, Some((self.0, Normal)));
            }
            if c == Cut::At(loc(3, 1)) && p == Phase::After {
                assert_eq!(v, Some((self.1, Normal)));
                return Step::Yes;
            }
            Step::Continue(())
        }
        fn at_end(&self, _: &()) -> bool {
            false
        }
    }
    fixture("", "join", |f, _| {
        let from = loc(1, 2);
        let to = loc(3, 0);
        let d = Domain {
            window: Window::Throughout,
            witness: Span { from: vec![Cut::OnEdge(from, to)], to: vec![Cut::Before(loc(3, 1))] },
            ..point_at(f, to)
        };
        expect(&solve(f, &d, &Boundary(from, to), Budget::default()), vec![vec![]], vec![]);
        let empty = solve(f, &d, &Boundary(from, to), Budget { nodes: 0, labels: 0 });
        assert_eq!((empty.cutoffs, empty.nodes, empty.labels, empty.unknown.len()), (1, 0, 0, 1));
    })
}

#[test]
fn cancellation_abandons_output() {
    round3::model("imaginary", |f, _| {
        let at = loc(2, 0);
        let g = std::sync::Arc::get_mut(&mut f.cfgs[1].as_mut().unwrap().0).unwrap();
        for (v, _) in &mut g.blocks[2].exits {
            if *v == Imaginary {
                *v = CoroutineDrop
            }
        }
        let d = Domain {
            view: View::Borrowck,
            window: Window::Throughout,
            witness: Span { from: vec![Cut::At(at)], to: vec![Cut::AfterNormal(at)] },
            ..point_at(f, at)
        };
        expect(&solve(f, &d, &Hit(loc(3, 0), Phase::Inside), Budget::default()), vec![], vec![vec![]]);
    })
}

#[test]
fn shared_prefix_matches_individual() {
    fixture("", "join", |f, a| {
        for view in [View::Borrowck, View::Runtime] {
            let d = Domain { view, ..point_at(f, loc(3, 0)) };
            let stores = [loc(1, 0), loc(2, 0)];
            let m = |l| Assigned(a, Local::from_usize(2), vec![l]);
            let (nodes, group) =
                solver::assignments(f.cfgs[view as usize].as_ref().unwrap(), &d, vec![stores.map(m).into()]);
            let mut separate = 0;
            for (l, s) in stores.into_iter().zip(group) {
                let one = solve(f, &d, &m(l), Budget::default());
                separate += one.nodes;
                assert_eq!((s.atoms, s.yes, s.no), (one.atoms, one.yes, one.no));
            }
            assert!(nodes < separate);
        }
    })
}
