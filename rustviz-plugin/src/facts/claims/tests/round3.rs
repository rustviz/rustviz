//! Review pins. Locations refer to -Zmir-opt-level=0 borrowck bodies.
use super::*;
use crate::facts::draw_model::{sites::FlowRole, MirEdge};
use MarkWitness::*;

pub(super) fn model(name: &str, mut check: impl FnMut(&mut BodyFacts, &mut BodyModel) + Send) {
    let mut found = false;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        if f.func == name {
            found = true;
            let mut m = review::model(tcx, f);
            check(f, &mut m)
        }
    });
    assert!(found)
}
#[test]
fn result_edge() {
    model("results", |f, m| {
        let at = loc(0, 3);
        let i = m.arrow_records.iter().position(|r| r.at == Some(at) && r.from_call.is_some()).unwrap();
        let d = domain(f, m, MarkRef::Arrow(ArrowId(i as u32)), View::Borrowck, Window::At);
        let cleanup = Domain { witness: Edge(at, loc(9, 0)), ..d.clone() };
        let s = solve(f, &d, &Hit(loc(1, 0), Phase::Inside), Budget::default());
        expect(&s, vec![vec![]], vec![]);
        expect(&s.rebase(f, &d, &cleanup, &Predicate::Borrow(fam1::P::LastUse)), vec![], vec![vec![]]);
        assert_eq!(d.witness, Edge(at, loc(1, 0)));
        let arg = m.arrow_records.iter().position(|r| r.consumer == Some(loc(1, 5))).unwrap();
        assert_eq!(witness(m, MarkRef::Arrow(ArrowId(arg as u32))).1, Point(Cut::At(loc(1, 5))));
    })
}
#[test]
fn release_edge() {
    model("checker", |_, m| {
        let r = &mut m.arrow_records[0];
        r.arrow = crate::facts::draw_model::Arrow::Release { holder: None, lender: None, loan: 0, row: 1 };
        r.at = Some(loc(0, 3));
        r.edge = Some(MirEdge { from: loc(0, 3), to: loc(1, 0) });
        assert_eq!(witness(m, MarkRef::Arrow(ArrowId(0))).1, Edge(loc(0, 3), loc(1, 0)));
    })
}
#[test]
fn call_dots() {
    model("results", |_, m| {
        let i = 0;
        let o = &mut m.effect_ids[i].0.occurrence;
        o.at = loc(1, 5);
        o.exit = None;
        o.successor = Some(loc(2, 0));
        let o = o.clone();
        let s = m.sites.sites[0].clone();
        let id = m.sites.site(
            s.place,
            SiteOrigin::Effect { sample: 0, effect: crate::facts::draw_model::sites::EffectIx(i as u32) },
            s.route,
            1,
            None,
            None,
            vec![],
        );
        assert_eq!(witness(m, MarkRef::DotInput(id)).1, Point(Cut::Before(o.at)));
        assert_eq!(witness(m, MarkRef::DotEffect(id)).1, Point(Cut::At(o.at)));
        assert_eq!(witness(m, MarkRef::DotOutput(id)).1, Edge(o.at, o.successor.unwrap()));
    })
}
fn point(m: &mut BodyModel, p: SegmentPoint) -> SiteId {
    let s = m.sites.sites[0].clone();
    m.sites.site(s.place, SiteOrigin::Point { point: p, why: "pin" }, s.route, 1, None, None, vec![])
}
fn arriving(m: &mut BodyModel, from: SegmentPoint, to: SegmentPoint) -> MarkRef {
    let from = point(m, from);
    let site = point(m, to);
    let incoming = m.sites.edge(from, site, FlowRole::Sequence, false);
    MarkRef::Arrival { site, incoming }
}
#[test]
fn after_dots() {
    model("join", |_, m| {
        let l = loc(1, 0);
        let id = point(m, SegmentPoint::After(l));
        for mark in [MarkRef::DotInput(id), MarkRef::DotEffect(id), MarkRef::DotOutput(id)] {
            assert_eq!(witness(m, mark).1, Point(Cut::AfterNormal(l)));
        }
    })
}
#[test]
fn mir_stroke_and_within() {
    model("latch_name", |_, m| {
        let e = m
            .sites
            .edges
            .iter()
            .find(|e| {
                e.role == FlowRole::Within
                    && matches!(m.sites.get(e.to).origin, SiteOrigin::Mir { point: SegmentPoint::After(_), .. })
            })
            .unwrap();
        let SiteOrigin::Mir { point: SegmentPoint::After(l), .. } = m.sites.get(e.to).origin else { unreachable!() };
        assert_eq!(witness(m, MarkRef::Arrival { site: e.to, incoming: e.id }).1, Point(Cut::AfterNormal(l)));
    })
}
#[test]
fn mir_sides() {
    model("join", |_, m| {
        let (from, l) = m
            .sites
            .sites
            .iter()
            .find_map(|s| match s.origin {
                SiteOrigin::Mir { point: SegmentPoint::Before(l), .. } => Some((s.id, l)),
                _ => None,
            })
            .unwrap();
        let (to, r) = m
            .sites
            .sites
            .iter()
            .find_map(|s| match s.origin {
                SiteOrigin::Mir { point: SegmentPoint::After(l), .. } => Some((s.id, l)),
                _ => None,
            })
            .unwrap();
        assert_eq!(endpoint_span(m, from, to), Span { from: vec![Cut::Before(l)], to: vec![Cut::AfterNormal(r)] });
    })
}
#[test]
fn mid_block() {
    model("join", |f, m| {
        let mark = arriving(m, SegmentPoint::After(loc(1, 0)), SegmentPoint::Before(loc(3, 2)));
        let d = domain(f, m, mark, View::Runtime, Window::At);
        expect(&solve(f, &d, &Hit(loc(3, 1), Phase::Before), Budget::default()), vec![vec![]], vec![]);
        expect(&solve(f, &d, &Hit(loc(2, 0), Phase::Before), Budget::default()), vec![], vec![vec![]]);
    })
}
#[test]
fn sibling_bypass() {
    model("skip_arm", |_, m| {
        let s = m.sites.sites.iter().find(|s| m.sites.places[s.place.0 as usize].locals.contains(&2)).unwrap().clone();
        let mut sample =
            |p| m.sites.site(s.place, SiteOrigin::Point { point: p, why: "test" }, s.route, 1, None, None, vec![]);
        let from = sample(SegmentPoint::After(loc(0, 1)));
        let site = sample(SegmentPoint::Before(loc(3, 0)));
        let mark = MarkRef::Arrival { site, incoming: m.sites.edge(from, site, FlowRole::Sequence, false) };
        assert_eq!(witness(m, mark).1, Edge(loc(2, 1), loc(3, 0)));
    })
}
#[test]
fn imaginary_arrival() {
    model("imaginary", |f, m| {
        let mark = arriving(m, SegmentPoint::Before(loc(2, 0)), SegmentPoint::Before(loc(3, 0)));
        let d = domain(f, m, mark, View::Borrowck, Window::At);
        assert_eq!(d.witness, Edge(loc(2, 0), loc(3, 0)));
    })
}
#[test]
fn copies() {
    fixture("", "copied", |f, _| {
        expect(
            &solve(f, &point_at(f, loc(5, 0)), &Hit(loc(1, 0), Phase::Before), Budget::default()),
            vec![],
            vec![vec![]],
        );
    })
}
#[test]
fn otherwise() {
    fixture("", "excluded", |f, _| {
        expect(
            &solve(f, &point_at(f, loc(5, 0)), &Hit(loc(3, 0), Phase::Before), Budget::default()),
            vec![],
            vec![vec![]],
        );
    })
}
#[test]
fn checker_edges() {
    fixture("", "checker", |f, _| {
        let j = loc(3, 0);
        let y = Edge(loc(2, 4), j);
        for w in [Union(vec![y.clone(), Edge(loc(1, 1), j)]), y] {
            let d = Domain { view: View::Borrowck, witness: w, ..point_at(f, j) };
            let s = solve(f, &d, &Hit(loc(2, 1), Phase::Before), Budget::default());
            assert!(!s.checker_asserts(0, &Predicate::State(fam3::P::Permitted)));
            if s.atoms.len() > 1 {
                assert!(s.checker_asserts(1, &Predicate::State(fam3::P::Restricted)))
            }
        }
    })
}
#[test]
fn latch_identity() {
    fixture("", "latch_name", |f, a| {
        let s = solve(f, &point_at(f, loc(1, 0)), &Used(a, Local::from_usize(4)), Budget::default());
        let b =
            Guard::LatchExit { lp: LoopId(loc(1, 0).block), visit: Visit::Current, at: loc(3, 3), value: Otherwise };
        for complement in [false, true] {
            assert!(!s.can_name(&Predicate::State(fam3::P::Owns), &[b], complement), "{:?}", s.atoms);
        }
    })
}
#[test]
fn evaluated_exit() {
    fixture("", "multi", |f, a| {
        let s = solve(f, &point_at(f, loc(2, 2)), &Used(a, Local::from_usize(1)), Budget::default());
        assert!(
            !s.atoms.iter().flat_map(|a| &a.guards).any(|g| matches!(g,Guard::Skipped{at,..} if *at==loc(3,2))),
            "{:?}",
            s.atoms
        );
    })
}
#[test]
fn after_return() {
    fixture("", "returns", |f, _| {
        let at = loc(0, 1);
        let d = Domain { witness: Point(Cut::AfterNormal(at)), ..point_at(f, at) };
        expect(&solve(f, &d, &Hit(at, Phase::Inside), Budget::default()), vec![vec![]], vec![]);
    })
}
#[test]
fn after_stop() {
    fixture("", "results", |f, _| {
        struct ReturnWrite;
        impl Monitor for ReturnWrite {
            type S = ();
            fn init(&self) {}
            fn step(&self, c: Cut, v: Option<(Location, BranchValue)>, p: Phase, _: &()) -> Step<()> {
                if c == Cut::AfterNormal(loc(0, 3)) && p == Phase::Inside && v == Some((loc(0, 3), Normal)) {
                    Step::Yes
                } else {
                    Step::Continue(())
                }
            }
            fn at_end(&self, _: &()) -> bool {
                false
            }
        }
        let d = Domain {
            window: Window::Throughout,
            witness: Span { from: vec![Cut::At(loc(0, 0))], to: vec![Cut::AfterNormal(loc(0, 3))] },
            ..point_at(f, loc(0, 0))
        };
        // Only normal return observes the write to _3. Unwind
        // closes the span at At, without a successful stop.
        mixed(&solve(f, &d, &ReturnWrite, Budget::default()));
        let returned = after_call(f, loc(0, 3));
        expect(&solve(f, &returned, &ReturnWrite, Budget::default()), vec![vec![]], vec![]);
    })
}
#[test]
fn missing_view() {
    fixture("", "returns", |f, _| {
        let d = Domain {
            view: View::Unwind,
            witness: Union(vec![Point(Cut::At(loc(0, 0))), Point(Cut::At(loc(0, 1)))]),
            ..point_at(f, loc(0, 0))
        };
        let s = solve(f, &d, &Hit(loc(0, 0), Phase::Inside), Budget::default());
        assert_eq!(s.unknown.len(), 2);
        assert_eq!(s.atoms[1].obs, 1);
    })
}
#[test]
fn empty_siblings() {
    fixture("", "returns", |f, _| {
        let c = Cut::At(loc(0, 0));
        let d = Domain {
            witness: Union(vec![Union(vec![]), Span { from: vec![c], to: vec![] }, Point(c)]),
            ..point_at(f, c.at())
        };
        let s = solve(f, &d, &Hit(c.at(), Phase::Inside), Budget::default());
        assert_eq!(s.atoms.iter().map(|a| a.obs).collect::<Vec<_>>(), [0, 1, 2]);
        assert!(s.unknown.contains(&0));
        assert!(s.yes.contains(&2));
    })
}
#[test]
fn missing_default() {
    assert_eq!(Support::default().unknown.len(), 1);
}
#[test]
fn unmatched_cell() {
    fixture("", "nested", |f, _| {
        let d = point_at(f, loc(0, 0));
        let good = solve(f, &d, &Hit(loc(0, 0), Phase::Inside), Budget::default());
        let mut partial = Support::new(f.cfgs[0].as_ref().unwrap(), &d);
        partial.push(0, vec![edge(0, 2, Otherwise)], solver::YES);
        let (x, y) = good.refine(&partial);
        assert_eq!((x.yes.len(), y.yes.len(), y.unknown.len()), (2, 1, 1));
    })
}
#[test]
fn budget_remainder() {
    fixture("", "nested", |f, _| {
        let d = point_at(f, loc(0, 0));
        assert!((3..20).any(|nodes| {
            let s = solve(f, &d, &Hit(loc(5, 0), Phase::After), Budget { nodes, labels: 200 });
            s.cutoffs == 1 && !s.yes.is_empty() && !s.unknown.is_empty()
        }));
    })
}
#[test]
fn same_label_early_completion() {
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |_, f| {
        if f.func != "copied" {
            return;
        }
        // Inline asm with two normal exits before a shared switch, one arm hits early.
        let g = std::sync::Arc::get_mut(&mut f.cfgs[0].as_mut().unwrap().0).unwrap();
        g.blocks[0].switch = None;
        for e in &mut g.blocks[0].exits {
            e.0 = Normal;
        }
        struct Either;
        impl Monitor for Either {
            type S = ();
            fn init(&self) {}
            fn step(&self, c: Cut, _: Option<(Location, BranchValue)>, _: Phase, _: &()) -> Step<()> {
                if c == Cut::At(loc(1, 0)) || c == Cut::At(loc(4, 0)) {
                    Step::Yes
                } else {
                    Step::Continue(())
                }
            }
            fn at_end(&self, _: &()) -> bool {
                false
            }
        }
        let s = solve(f, &point_at(f, loc(0, 0)), &Either, Budget::default());
        assert!(!s.maybe.is_empty() && s.no.is_empty(), "{:?}", s.atoms);
    });
}
#[test]
fn deep_partition() {
    fixture("", "returns", |f, _| {
        let mut s = Support::new(f.cfgs[0].as_ref().unwrap(), &point_at(f, loc(0, 0)));
        let mut prefix = vec![];
        let mut rows = vec![];
        for b in 0..129 {
            let mut guards = prefix.clone();
            guards.push(edge(b, 0, Case(0)));
            rows.push(solver::Row { back: 0, open: false, guards, mask: solver::NO, events: Default::default() });
            prefix.push(edge(b, 0, Otherwise));
        }
        rows.push(solver::Row { back: 0, open: false, guards: prefix, mask: solver::YES, events: Default::default() });
        s.partition(0, &rows);
        assert!(s.cutoffs == 1 || s.yes.len() == 1);
    })
}
#[test]
fn replay_budget() {
    fixture("", "nested", |f, _| {
        let d = point_at(f, loc(0, 0));
        let src = point_at(f, loc(2, 0));
        let s = solve(f, &src, &Hit(loc(2, 0), Phase::Inside), Budget { nodes: 100, labels: 0 });
        let r = s.rebase(f, &src, &d, &Predicate::Borrow(fam1::P::LastUse));
        assert_eq!(r.cutoffs, 1);
    })
}
#[test]
fn invalid_is_not_cutoff() {
    fixture("", "returns", |f, _| {
        let d = point_at(f, loc(0, 0));
        let dst = point_at(f, loc(1, 0));
        let s = solve(f, &d, &Hit(loc(0, 0), Phase::Inside), Budget::default());
        let r = s.rebase(f, &d, &dst, &Predicate::Borrow(fam1::P::LastUse));
        assert_eq!((r.cutoffs, r.unknown.len()), (0, 1));
    })
}

#[test]
fn latch_prefix_on_first_visit() {
    fixture("", "latch_name", |f, _| {
        let d = point_at(f, loc(1, 0));
        let mut s = Support::new(f.cfgs[0].as_ref().unwrap(), &d);
        let exit = |at, value| Guard::LatchExit { lp: LoopId(loc(1, 0).block), visit: Visit::Current, at, value };
        let b = exit(loc(3, 3), Otherwise);
        s.push(0, vec![exit(loc(2, 2), Case(0))], solver::NO);
        s.push(0, vec![b], solver::YES);
        s.push(0, vec![exit(loc(6, 6), Case(0))], solver::NO);
        assert!(!s.can_name(&Predicate::State(fam3::P::Owns), &[b], false));
    })
}
#[test]
fn disjoint_fields() {
    fixture("", "fields", |f, a| {
        let at = loc(0, 1);
        let s = solve(f, &point_at(f, at), &FieldUse(a, Local::from_usize(1), &[0]), Budget::default());
        expect(&s, vec![], vec![vec![]]);
    })
}

#[test]
fn irreducible_is_not_cutoff() {
    model("nested", |f, _| {
        let mut cfg = f.cfgs[0].take().unwrap();
        let g = std::sync::Arc::get_mut(&mut cfg.0).unwrap();
        // A non-entry header has a second entry outside its dominance.
        g.loops.insert(LoopId(loc(1, 0).block), BTreeSet::from([loc(0, 0).block, loc(1, 0).block]));
        f.cfgs[0] = Some(cfg);
        let src = point_at(f, loc(2, 0));
        let dst = point_at(f, loc(3, 0));
        let s = solve(f, &src, &Hit(loc(2, 0), Phase::Inside), Budget::default());
        let r = s.rebase(f, &src, &dst, &Predicate::Borrow(fam1::P::LastUse));
        assert_eq!((r.cutoffs, r.irreducible, r.unknown.len()), (0, 1, 1));
    })
}
#[test]
fn window_conflict() {
    model("join", |f, m| {
        let mark =
            MarkRef::DotInput(m.sites.sites.iter().find(|s| matches!(s.origin, SiteOrigin::Mir { .. })).unwrap().id);
        let d = domain(f, m, mark, View::Runtime, Window::Throughout);
        assert_eq!(d.witness, witness(m, mark).1);
        assert_eq!(solve(f, &d, &Hit(loc(0, 0), Phase::Inside), Budget::default()).unknown.len(), 1);
    })
}

#[test]
fn missing_providers_at_join() {
    model("nested", |f, m| {
        // a is read before the switch, with no writes in either arm.
        let s = m.sites.sites.iter().find(|s| m.sites.places[s.place.0 as usize].locals.contains(&1)).unwrap().clone();
        let mut sample =
            |p| m.sites.site(s.place, SiteOrigin::Point { point: p, why: "test" }, s.route, 1, None, None, vec![]);
        let from = sample(SegmentPoint::Before(loc(0, 2)));
        let site = sample(SegmentPoint::Before(loc(6, 0)));
        let mark = MarkRef::Arrival { site, incoming: m.sites.edge(from, site, FlowRole::Sequence, false) };
        assert_eq!(witness(m, mark).1, Union(vec![Edge(loc(4, 1), loc(6, 0)), Edge(loc(5, 1), loc(6, 0))]));
        let defaults = ClaimProviders::default();
        let binding = (defaults.binding_visible)(f, m, Local::from_usize(1), mark, View::Runtime);
        let transfer = (defaults.transfer_support)(f, m, TransferId(0), mark, View::Runtime);
        let (a, b) = Support::default().refine(&binding);
        for s in [binding, transfer, a, b] {
            assert_eq!(s.unknown.len(), 2);
            assert_eq!(s.atoms.iter().map(|a| a.obs).collect::<Vec<_>>(), [0, 1]);
        }
    })
}
