//! A4 review repros. Locations are in borrowck MIR at mir-opt-level=0.
use super::*;
use crate::facts::draw_model::{
    sites::{EffectIx, FlowRole},
    EffectKind,
};
use round3::model;
use MarkWitness::*;

fn span(f: &BodyFacts, start: Cut, to: Vec<Cut>) -> Domain {
    Domain { window: Window::Throughout, witness: Span { from: vec![start], to }, ..point_at(f, start.at()) }
}
#[test]
fn reentry() {
    fixture("", "reentry", |f, _| {
        let d = span(f, Cut::AfterNormal(loc(2, 0)), vec![Cut::Before(loc(4, 3))]);
        // bb6 reaches FalseUnwind before restarting. A plain span
        // can end there, but a drawn stroke must reach the real stop.
        let drawn = Domain {
            witness: DrawnSpan {
                from: Cut::AfterNormal(loc(2, 0)),
                to: vec![Cut::Before(loc(4, 3))],
                avoid: vec![],
                arms: vec![],
            },
            ..d.clone()
        };
        for a in [loc(6, 5), loc(6, 7)] {
            mixed(&solve(f, &d, &Hit(a, Phase::Inside), Budget::default()));
            expect(&solve(f, &drawn, &Hit(a, Phase::Inside), Budget::default()), vec![], vec![vec![]]);
        }
    })
}
#[test]
fn visit_frontier() {
    struct Clean;
    impl Monitor for Clean {
        type S = bool;
        fn init(&self) -> bool {
            true
        }
        fn step(&self, c: Cut, _: Option<(Location, BranchValue)>, p: Phase, s: &bool) -> Step<bool> {
            if p == Phase::Inside {
                if *s {
                    Step::Yes
                } else {
                    Step::No
                }
            } else {
                Step::Continue(*s && c.at() != loc(3, 0))
            }
        }
        fn at_end(&self, s: &bool) -> bool {
            *s
        }
    }
    fixture("", "truncated", |f, _| {
        let d = Domain { view: View::Borrowck, ..point_at(f, loc(4, 0)) };
        let universal = solve(f, &d, &Hit(loc(4, 0), Phase::Inside), Budget::default());
        let g =
            Guard::Edge { epoch: Epoch::In(LoopId(loc(1, 0).block), Visit::Current), at: loc(2, 2), value: Case(0) };
        for nodes in 1..30 {
            let s = solve(f, &d, &Clean, Budget { nodes, labels: 20000 });
            for t in [&s, &s.refine(&universal).0] {
                assert!(!t.can_name(&Predicate::State(fam3::P::Owns), &[g], false), "nodes={nodes} {:?}", t.atoms);
            }
        }
    })
}
pub(super) struct Armed;
impl Monitor for Armed {
    type S = bool;
    fn init(&self) -> bool {
        false
    }
    fn needs_via(&self, s: &bool) -> bool {
        *s
    }
    fn step(&self, c: Cut, v: Option<(Location, BranchValue)>, p: Phase, s: &bool) -> Step<bool> {
        if *s && c == Cut::At(loc(3, 0)) {
            if v == Some((loc(1, 2), Normal)) {
                Step::Yes
            } else {
                Step::No
            }
        } else {
            Step::Continue(p == Phase::Inside)
        }
    }
    fn at_end(&self, _: &bool) -> bool {
        false
    }
}
#[test]
fn armed_at_join() {
    fixture("", "join", |f, _| {
        let d = Domain { witness: Point(Cut::Before(loc(3, 0))), ..point_at(f, loc(3, 0)) };
        expect(
            &solve(f, &d, &Armed, Budget::default()),
            vec![vec![edge(0, 6, Otherwise)]],
            vec![vec![edge(0, 6, Case(0))]],
        );
    })
}
#[test]
fn first_stop() {
    struct Returned;
    impl Monitor for Returned {
        type S = ();
        fn init(&self) {}
        fn step(&self, c: Cut, _: Option<(Location, BranchValue)>, p: Phase, _: &()) -> Step<()> {
            if matches!(c, Cut::AfterNormal(_)) && p == Phase::Inside {
                Step::Yes
            } else {
                Step::Continue(())
            }
        }
        fn at_end(&self, _: &()) -> bool {
            false
        }
    }
    fixture("", "results", |f, _| {
        let call = loc(0, 3);
        let d = span(f, Cut::At(loc(0, 0)), vec![Cut::At(call), Cut::AfterNormal(call)]);
        expect(&solve(f, &d, &Returned, Budget::default()), vec![], vec![vec![]]);
    })
}
#[test]
fn no_cleanup_inside() {
    fixture("", "results", |f, _| {
        let mut d = span(f, Cut::At(loc(0, 0)), vec![Cut::AfterNormal(loc(0, 3))]);
        d.view = View::Borrowck;
        expect(&solve(f, &d, &Hit(loc(9, 0), Phase::Inside), Budget::default()), vec![], vec![vec![]]);
    })
}
#[test]
fn expanded_recurrence() {
    fixture("", "resets", |f, _| {
        let e = loc(6, 5);
        let src = point_at(f, e);
        let s = solve(f, &src, &Hit(e, Phase::Inside), Budget::default());
        // Both loop headers can finish before x = 1.
        mixed(&s.rebase(f, &src, &point_at(f, loc(1, 0)), &Predicate::Borrow(fam1::P::LastUse)));
    })
}
#[test]
fn event_window() {
    fixture("", "returns", |f, _| {
        let d = point_at(f, loc(0, 0));
        let bad = Domain { window: Window::Throughout, ..point_at(f, loc(0, 1)) };
        let s = solve(f, &d, &Hit(loc(0, 0), Phase::Inside), Budget::default());
        assert_eq!(s.rebase(f, &d, &bad, &Predicate::Borrow(fam1::P::LastUse)).unknown.len(), 1);
    })
}
#[test]
fn tag_exhaustion() {
    fixture("", "tag_tests", |f, a| {
        let mut d = point_at(f, loc(10, 0));
        let m = Assigned(a, Local::from_usize(0), vec![loc(7, 2)]);
        expect(&solve(f, &d, &m, Budget::default()), vec![], vec![vec![]]);
        d.view = View::Borrowck;
        assert!(!solve(f, &d, &m, Budget::default()).yes.is_empty());
    })
}
#[test]
fn overwritten_field() {
    fixture("", "replaced", |f, a| {
        expect(
            &solve(f, &point_at(f, loc(0, 2)), &FieldUse(a, Local::from_usize(1), &[0]), Budget::default()),
            vec![],
            vec![vec![]],
        );
    })
}
fn sample(m: &mut BodyModel, p: SegmentPoint) -> SiteId {
    let s = m.sites.sites[0].clone();
    m.sites.site(s.place, SiteOrigin::Point { point: p, why: "test" }, s.route, 1, None, None, vec![])
}
fn effect(m: &mut BodyModel, at: Location, to: Location, role: EffectKind) -> SiteId {
    let e = &mut m.effect_ids[0].0;
    e.occurrence.at = at;
    e.occurrence.successor = Some(to);
    e.occurrence.exit = None;
    e.role = role;
    let s = m.sites.sites[0].clone();
    m.sites.site(s.place, SiteOrigin::Effect { sample: 0, effect: EffectIx(0) }, s.route, 1, None, None, vec![])
}
#[test]
fn release_only_on_edge() {
    model("join", |f, m| {
        let id = effect(m, loc(0, 6), loc(1, 0), EffectKind::BorrowEnd);
        let d = domain(f, m, MarkRef::DotEffect(id), View::Runtime, Window::At);
        let s = solve(f, &d, &Hit(d_start(&d), Phase::Inside), Budget::default());
        expect(&s.rebase(f, &d, &point_at(f, loc(2, 0)), &Predicate::Borrow(fam1::P::LastUse)), vec![], vec![vec![]]);
    })
}
fn d_start(d: &Domain) -> Location {
    solver::observations(&d.witness)[0].start.at()
}
fn sequence(f: &BodyFacts, m: &mut BodyModel, start: SegmentPoint, end: SegmentPoint) -> Domain {
    let from = sample(m, start);
    let site = sample(m, end);
    let incoming = m.sites.edge(from, site, FlowRole::Sequence, false);
    domain(f, m, MarkRef::Arrival { site, incoming }, View::Runtime, Window::At)
}
#[test]
fn shared_edge() {
    model("join", |f, m| {
        let d = sequence(f, m, SegmentPoint::After(loc(1, 0)), SegmentPoint::Edge { from: loc(3, 0), to: loc(3, 1) });
        expect(&solve(f, &d, &Hit(loc(2, 0), Phase::Before), Budget::default()), vec![], vec![vec![]]);
    })
}
#[test]
fn prior_iteration() {
    model("resets", |f, m| {
        // _1 is assigned once per outer lap and has no intervening effects.
        let l = loc(6, 5);
        let s = m.sites.sites.iter().find(|s| m.sites.places[s.place.0 as usize].locals.contains(&1)).unwrap().clone();
        let mut at =
            |point| m.sites.site(s.place, SiteOrigin::Point { point, why: "test" }, s.route, 1, None, None, vec![]);
        let from = at(SegmentPoint::After(l));
        let site = at(SegmentPoint::Before(l));
        let incoming = m.sites.edge(from, site, FlowRole::Sequence, false);
        let d = domain(f, m, MarkRef::Arrival { site, incoming }, View::Runtime, Window::At);
        expect(&solve(f, &d, &Hit(l, Phase::Before), Budget::default()), vec![vec![]], vec![]);
    })
}
#[test]
fn from_call() {
    model("calls", |f, m| {
        let from = sample(m, SegmentPoint::Edge { from: loc(0, 1), to: loc(1, 0) });
        let to = sample(m, SegmentPoint::Before(loc(2, 3)));
        let result = effect(m, loc(0, 1), loc(1, 0), EffectKind::Init);
        for from in [from, result] {
            let d = Domain {
                view: View::Borrowck,
                window: Window::Throughout,
                witness: endpoint_span(m, from, to),
                ..point_at(f, loc(0, 1))
            };
            expect(&solve(f, &d, &Hit(loc(1, 0), Phase::Inside), Budget::default()), vec![vec![]], vec![]);
        }
    })
}
#[test]
fn into_call() {
    model("calls", |_, m| {
        let at = loc(2, 4);
        let from = sample(m, SegmentPoint::Before(at));
        let site = effect(m, at, loc(3, 0), EffectKind::Move);
        let incoming = m.sites.edge(from, site, FlowRole::Within, true);
        assert_eq!(witness(m, MarkRef::Arrival { site, incoming }).1, Point(Cut::At(at)));
    })
}

#[test]
fn competing_lane_boundary() {
    fixture("", "join", |f, _| {
        let d = Domain {
            witness: LaneSpan {
                from: Cut::Before(loc(0, 6)),
                to: Cut::Before(loc(3, 0)),
                avoid: vec![Cut::Before(loc(1, 1))],
            },
            window: Window::Throughout,
            ..point_at(f, loc(0, 6))
        };
        // A sticky answer from the first arm must not survive reaching
        // a different lane boundary before the destination.
        expect(&solve(f, &d, &Hit(loc(1, 0), Phase::Inside), Budget::default()), vec![], vec![vec![]]);
        expect(&solve(f, &d, &Hit(loc(2, 0), Phase::Inside), Budget::default()), vec![vec![]], vec![]);
    })
}

#[test]
fn joined_usability_separate_reasons() {
    fixture("", "checker", |f, _| {
        let j = loc(3, 0);
        let d = Domain {
            view: View::Borrowck,
            witness: Union(vec![Edge(loc(1, 1), j), Edge(loc(2, 4), j)]),
            ..point_at(f, j)
        };
        let x = solve(f, &d, &Hit(loc(1, 0), Phase::Before), Budget::default());
        let y = solve(f, &d, &Hit(loc(2, 1), Phase::Before), Budget::default());
        assert_eq!((x.yes.len(), x.no.len(), y.yes.len(), y.no.len()), (1, 1, 1, 1));
        for (which, s) in [x, y].iter().enumerate() {
            assert_eq!(s.atoms[*s.yes.first().unwrap()].obs, which as u32);
            for i in 0..2 {
                assert!(s.checker_asserts(i, &Predicate::State(fam3::P::Restricted)));
                assert!(!s.checker_asserts(i, &Predicate::State(fam3::P::Permitted)));
            }
        }
    })
}
