//! Carbon's counterexamples. Locations are from the fixture's unoptimised NLL MIR.
use super::*;

#[test]
fn after_assignment() {
    fixture("", "phases", |f, a| {
        let at = loc(0, 1);
        let mut d = point_at(f, at);
        d.witness = MarkWitness::Point(Cut::Before(at));
        let m = Assigned(a, Local::from_usize(1), vec![at]);
        expect(&solve(f, &d, &m, Budget::default()), vec![], vec![vec![]]);
        d.witness = MarkWitness::Point(Cut::AfterNormal(at));
        expect(&solve(f, &d, &m, Budget::default()), vec![vec![]], vec![]);
        expect(&solve(f, &point_at(f, loc(0, 2)), &m, Budget::default()), vec![vec![]], vec![]);
    })
}
#[test]
fn adjacent() {
    fixture("", "phases", |f, a| {
        let at = loc(0, 1);
        let mut d = point_at(f, at);
        d.window = Window::Throughout;
        d.witness = MarkWitness::Span { from: vec![Cut::AfterNormal(at)], to: vec![Cut::Before(loc(0, 2))] };
        expect(&solve(f, &d, &Assigned(a, Local::from_usize(1), vec![at]), Budget::default()), vec![vec![]], vec![]);
    })
}
#[test]
fn stop_requires_normal() {
    for (name, at, other) in [("imaginary", loc(2, 0), loc(3, 0)), ("carbon", loc(2, 4), loc(10, 0))] {
        fixture("", name, |f, _| {
            let mut d = point_at(f, at);
            d.view = View::Borrowck;
            d.window = Window::Throughout;
            d.witness = MarkWitness::Span { from: vec![Cut::Before(at)], to: vec![Cut::AfterNormal(at)] };
            let s = solve(f, &d, &Hit(other, Phase::Inside), Budget::default());
            // Non-normal successors are checked outside the interval.
            expect(&s, vec![], vec![vec![]]);
        })
    }
}
#[test]
fn two_yes_cases() {
    fixture("", "complement", |f, a| {
        let s = solve(f, &point_at(f, loc(0, 0)), &Used(a, Local::from_usize(2)), Budget::default());
        assert!(s.can_name(&Predicate::State(fam3::P::Owns), &[edge(0, 1, Case(0))], false));
        assert!(!s.can_name(&Predicate::State(fam3::P::Owns), &[edge(0, 1, Case(0))], true));
    })
}
#[test]
fn bypassed_yes() {
    fixture("", "bypass", |f, a| {
        let s = solve(f, &point_at(f, loc(0, 0)), &Used(a, Local::from_usize(3)), Budget::default());
        assert!(s.can_name(&Predicate::State(fam3::P::Owns), &[edge(1, 2, Otherwise)], false));
        assert!(!s.can_name(&Predicate::State(fam3::P::Owns), &[edge(1, 2, Otherwise)], true));
    })
}
#[test]
fn constants_expire() {
    fixture("", "many", |f, _| {
        expect(
            &solve(f, &point_at(f, loc(0, 0)), &Hit(loc(45, 5), Phase::After), Budget::default()),
            vec![vec![]],
            vec![],
        );
    })
}
#[test]
fn diamonds_with_loop() {
    fixture("", "diamonds", |f, _| {
        let s = solve(f, &point_at(f, loc(0, 0)), &Hit(loc(46, 1), Phase::After), Budget::default());
        expect(&s, vec![vec![edge(45, 5, Otherwise)]], vec![vec![edge(45, 5, Case(0))]]);
    })
}
#[test]
fn diamonds_replay() {
    fixture("", "diamonds", |f, _| {
        let src = point_at(f, loc(46, 1));
        let dst = point_at(f, loc(0, 0));
        let event = solve(f, &src, &Hit(loc(46, 1), Phase::Inside), Budget::default());
        let s = event.rebase(f, &src, &dst, &Predicate::Borrow(fam1::P::LastUse));
        expect(&s, vec![vec![edge(45, 5, Otherwise)]], vec![vec![edge(45, 5, Case(0))]]);
    })
}
#[test]
fn diamonds_refine() {
    fixture("", "diamonds", |f, _| {
        let d = point_at(f, loc(0, 0));
        let uniform = solve(f, &d, &Hit(loc(0, 0), Phase::Inside), Budget::default());
        let mut split = Support::new(f.cfgs[0].as_ref().unwrap(), &d);
        split.push(0, vec![edge(45, 5, Otherwise)], solver::YES);
        split.push(0, vec![edge(45, 5, Case(0))], solver::NO);
        let (l, r) = uniform.refine(&split);
        assert_eq!((l.yes.len(), r.no.len()), (2, 1));
    })
}
#[test]
fn early_done() {
    fixture("", "early", |f, a| {
        let s = solve(f, &point_at(f, loc(0, 1)), &Used(a, Local::from_usize(1)), Budget::default());
        // bb1 can finish before either kill or leave. Once the loop
        // exits the test of c is mandatory, and false never reads x.
        mixed(&s);
        let s = solve(f, &point_at(f, loc(7, 0)), &Used(a, Local::from_usize(1)), Budget::default());
        assert!(s.no.iter().any(|&i| s.atoms[i].guards.contains(&edge(7, 3, Case(0)))), "{:?}", s.atoms);
    })
}
#[test]
fn three_arm_latch() {
    fixture("", "latch", |f, _| {
        let s = solve(f, &point_at(f, loc(3, 2)), &Hit(loc(7, 0), Phase::After), Budget::default());
        // A break cannot reach touch, 1 always does, 0 depends on a later visit.
        assert!(!s.yes.is_empty() && !s.no.is_empty(), "{:?}", s.atoms);
    })
}
#[test]
fn indirect_latch() {
    fixture("", "carbon", |f, _| {
        let s = solve(f, &point_at(f, loc(7, 0)), &Hit(loc(2, 0), Phase::After), Budget::default());
        let lp = LoopId(loc(1, 0).block);
        // Returning to bb1 need not reach bb2. The header can unwind.
        let again = Guard::Edge { epoch: Epoch::In(lp, Visit::Current), at: loc(7, 0), value: Case(0) };
        let exit = Guard::LatchExit { lp, visit: Visit::Current, at: loc(7, 0), value: Otherwise };
        assert_eq!(s.atoms.len(), 2);
        assert!(s.maybe.iter().any(|&i| s.atoms[i].guards == [again]));
        assert!(s.no.iter().any(|&i| s.atoms[i].guards == [exit]));
    })
}
#[test]
#[cfg_attr(debug_assertions, should_panic(expected = "at_end must be invariant"))]
fn ambiguous_cycle() {
    struct Flip;
    impl Monitor for Flip {
        type S = bool;
        fn init(&self) -> bool {
            false
        }
        fn step(&self, _: Cut, _: Option<(Location, BranchValue)>, _: Phase, s: &bool) -> Step<bool> {
            Step::Continue(!*s)
        }
        fn at_end(&self, s: &bool) -> bool {
            *s
        }
    }
    fixture("", "forever", |f, _| {
        let s = solve(f, &Domain { view: View::Borrowck, ..point_at(f, loc(0, 0)) }, &Flip, Budget::default());
        assert_eq!(s.unknown.len(), 1);
    })
}
#[test]
fn false_edge_chain() {
    fixture("", "imaginary", |f, _| {
        let g = f.cfgs[1].as_ref().unwrap();
        assert!(g.successors(loc(2, 0)).any(|e| e == (Imaginary, loc(3, 0))));
        assert!(g.successors(loc(3, 0)).any(|e| e == (Imaginary, loc(4, 0))));
    })
}
#[test]
fn dead_arm_in_checker() {
    fixture("", "uninhabited", |f, _| {
        let mut d = point_at(f, loc(4, 0));
        d.view = View::Borrowck;
        expect(&solve(f, &d, &Hit(loc(4, 0), Phase::Inside), Budget::default()), vec![vec![]], vec![]);
    })
}
#[test]
fn union_passage() {
    fixture("", "phases", |f, _| {
        let mut src = point_at(f, loc(0, 1));
        let dst = point_at(f, loc(0, 3));
        src.witness = MarkWitness::Union(vec![src.witness, dst.witness.clone()]);
        let event = solve(f, &src, &Hit(loc(0, 1), Phase::Inside), Budget::default());
        expect(&event.rebase(f, &src, &dst, &Predicate::Borrow(fam1::P::LastUse)), vec![vec![]], vec![]);
        expect(&event.rebase(f, &src, &dst, &Predicate::State(fam3::P::Owns)), vec![], vec![vec![]]);
    })
}
#[test]
fn provider_default() {
    fixture("", "nested", |f, _| {
        let d = point_at(f, loc(6, 0));
        let s = solve(f, &d, &Hit(loc(2, 0), Phase::Before), Budget::default());
        let (l, r) = s.refine(&Support::unresolved());
        assert_eq!(l.atoms, s.atoms);
        assert_eq!(r.atoms, s.atoms);
        assert_eq!(r.unknown.len(), s.atoms.len());
        assert_eq!(Support::unresolved().refine(&s).1.yes, s.yes);
    })
}
#[test]
fn runtime_is_not_checker() {
    fixture("", "phases", |f, _| {
        let s = solve(f, &point_at(f, loc(0, 1)), &Hit(loc(0, 1), Phase::Inside), Budget::default());
        for p in [fam3::P::Permitted, fam3::P::Restricted] {
            assert!(!s.checker_asserts(0, &Predicate::State(p)));
        }
    })
}

pub(super) fn model<'tcx>(tcx: TyCtxt<'tcx>, f: &BodyFacts) -> BodyModel {
    use crate::facts::{
        body,
        table::{FunctionStart, StateTable},
        CrateFacts, VERSION,
    };
    let bwf = crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local());
    let cache = crate::expr_visitor_utils::BindingNameCache::new();
    let facts = CrateFacts {
        version: VERSION,
        bodies: vec![body::body_facts(tcx, bwf, f.func.clone(), &cache)],
        errors: vec![],
    };
    let table = StateTable::from_facts(&facts);
    BodyModel::build(
        tcx,
        &bwf.body,
        bwf,
        &facts.bodies[0],
        &table,
        FunctionStart { body: f.def_id, line: 1 },
        &[],
        &cache,
    )
}
fn join_model(mut check: impl FnMut(&BodyFacts, &mut BodyModel) + Send) {
    let mut found = false;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        if f.func == "join" {
            found = true;
            check(f, &mut model(tcx, f))
        }
    });
    assert!(found)
}
#[test]
fn derived_is_not_source() {
    join_model(|_, m| {
        let s = m.sites.sites.iter().find(|s| matches!(s.origin, SiteOrigin::Mir { .. })).unwrap().clone();
        let d = m.sites.derived(s.place, "path_end", Some(s.id), s.route, s.preferred_row + 1);
        for mark in [MarkRef::DotEffect(d), MarkRef::Stroke { lane: LaneId(0), from: s.id, to: d }] {
            assert_eq!(witness(m, mark).1, MarkWitness::Union(vec![]));
        }
    })
}
#[test]
fn segment_boundaries() {
    join_model(|_, m| {
        let s = m.sites.sites[0].clone();
        let from = m.sites.site(
            s.place,
            SiteOrigin::Control { branch: None, role: "fork", point: Some(SegmentPoint::Before(loc(0, 6))) },
            s.route,
            1,
            None,
            None,
            vec![],
        );
        let to = m.sites.site(
            s.place,
            SiteOrigin::Point { point: SegmentPoint::After(loc(3, 2)), why: "test" },
            s.route,
            2,
            None,
            None,
            vec![],
        );
        assert_eq!(
            endpoint_span(m, from, to),
            MarkWitness::Span { from: vec![Cut::Before(loc(0, 6))], to: vec![Cut::AfterNormal(loc(3, 2))] }
        );
    })
}
#[test]
fn join_arrival() {
    use crate::facts::draw_model::sites::FlowRole;
    join_model(|f, m| {
        let s = m.sites.sites[0].clone();
        let mut point =
            |p| m.sites.site(s.place, SiteOrigin::Point { point: p, why: "test" }, s.route, 1, None, None, vec![]);
        let from = point(SegmentPoint::After(loc(1, 0)));
        let site = point(SegmentPoint::Before(loc(3, 0)));
        let incoming = m.sites.edge(from, site, FlowRole::Sequence, false);
        let d = domain(f, m, MarkRef::Arrival { site, incoming }, View::Runtime, Window::At);
        assert_eq!(d.witness, MarkWitness::Edge(loc(1, 2), loc(3, 0)));
        expect(&solve(f, &d, &Hit(loc(1, 0), Phase::Before), Budget::default()), vec![vec![]], vec![]);
    })
}

#[test]
fn cancellation_is_not_return() {
    fixture("approx_async_135", "main::{closure#0}", |f, _| {
        let at = f.cfgs[0].as_ref().unwrap().0.blocks[0].steps.len() - 1;
        let branches = f.cfgs[1].as_ref().unwrap().successors(loc(0, at)).collect::<BTreeSet<_>>();
        assert_eq!(branches, BTreeSet::from([(Normal, loc(1, 0)), (CoroutineDrop, loc(2, 0)), (Unwind, loc(3, 0))]));
        let mut d = point_at(f, loc(0, at));
        d.witness = MarkWitness::Point(Cut::AfterNormal(loc(0, at)));
        expect(&solve(f, &d, &Hit(loc(2, 0), Phase::After), Budget::default()), vec![], vec![vec![]]);
    })
}

#[test]
fn direct_three_arm_latch() {
    // Simulate goto threading of the empty continue arm in latch.
    // The decision still distinguishes a direct continue from the body.
    let mut found = false;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |_, f| {
        if f.func != "latch" {
            return;
        }
        found = true;
        let graph = std::sync::Arc::get_mut(&mut f.cfgs[0].as_mut().unwrap().0).unwrap();
        let head = loc(1, 0).block;
        let arm = &mut graph.blocks[3].exits[0];
        assert_eq!(*arm, (Case(0), loc(5, 0).block));
        arm.1 = head;
        let s = solve(f, &point_at(f, loc(3, 2)), &Hit(loc(7, 0), Phase::After), Budget::default());
        let one = Guard::Edge { epoch: Epoch::In(LoopId(head), Visit::Current), at: loc(3, 2), value: Case(1) };
        assert!(s.yes.iter().any(|&i| s.atoms[i].guards.contains(&one)), "{:?}", s.atoms);
        let guards: Vec<_> = s.atoms.iter().flat_map(|a| &a.guards).copied().collect();
        assert!(guards.contains(&Guard::LatchAgain {
            lp: LoopId(head),
            visit: Visit::Current,
            at: loc(3, 2),
            value: Case(0)
        }));
        assert!(!guards.iter().any(|g| matches!(g,Guard::Edge{at,value:Case(0),..} if *at==loc(3,2))));
        assert!(!s.no.is_empty());
    });
    assert!(found);
}

#[test]
fn call_destination_only_on_return() {
    fixture("anonymous_call", "main", |f, a| {
        let at = loc(0, 1);
        let m = Assigned(a, a[&at].write.unwrap(), vec![at]);
        for (bb, yes) in [(1, true), (6, false)] {
            let d =
                Domain { view: View::Borrowck, witness: MarkWitness::Edge(at, loc(bb, 0)), ..point_at(f, loc(bb, 0)) };
            let s = solve(f, &d, &m, Budget::default());
            assert_eq!((s.yes.len(), s.no.len()), (usize::from(yes), usize::from(!yes)));
        }
    });
}
