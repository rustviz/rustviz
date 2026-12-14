//! MIR pins for the final R-core-a review. The fixture is compiled
//! with the same unoptimised borrowck body used by the two readers.
use super::*;
use crate::facts::draw_model::{sites::FlowRole, EffectKind};
use MarkWitness::*;

#[test]
fn release_inputs() {
    round3::model("release", |f, m| {
        let switch = loc(0, 5);
        for (id, from, to, live) in [
            (82, switch, loc(3, 0), false),
            (134, switch, loc(3, 0), false),
            (77, loc(1, 1), loc(1, 2), true),
            (129, loc(1, 1), loc(1, 2), true),
        ] {
            let site = SiteId(id);
            let d = domain(f, m, MarkRef::DotInput(site), View::Runtime, Window::At);
            assert_eq!(d.witness, Edge(from, to));
            assert_eq!(boundary(m, site, false), Some(Cut::OnEdge(from, to)));
            let s = solve(f, &d, &Hit(loc(1, 1), Phase::Before), Budget::default());
            assert_eq!((s.atoms.len(), s.yes.len(), s.no.len()), (1, live as usize, (!live) as usize));
        }
    })
}
#[test]
fn structural_break() {
    round3::model("break_release", |_, m| {
        // Preserve the break edge from NLL. Exercise the alternative
        // structural carrier of this same occurrence, including HoldEnd.
        let (site, effect, incoming) = m
            .sites
            .edges
            .iter()
            .find_map(|e| {
                let SiteOrigin::Effect { effect, .. } = m.sites.get(e.to).origin else {
                    return None;
                };
                let key = &m.effect_ids[effect.0 as usize].0;
                (e.role == FlowRole::Within
                    && key.role == EffectKind::BorrowEnd
                    && key.occurrence.at == loc(2, 3)
                    && key.occurrence.successor == Some(loc(3, 0)))
                .then_some((e.to, effect, e.id))
            })
            .unwrap();
        let edge = Edge(loc(2, 3), loc(3, 0));
        assert_eq!(witness(m, MarkRef::DotEffect(site)).1, edge);
        m.sites.sites[site.0 as usize].origin = SiteOrigin::Structural { what: "break_jump", effect: Some(effect) };
        for kind in [EffectKind::BorrowEnd, EffectKind::HoldEnd] {
            m.effect_ids[effect.0 as usize].0.role = kind;
            assert_eq!(witness(m, MarkRef::Arrival { site, incoming }).1, edge);
            assert_eq!(witness(m, MarkRef::DotInput(site)).1, edge);
        }
    })
}
#[test]
fn source_ties() {
    round3::model("release", |f, m| {
        let cfg = f.cfgs[0].as_ref().unwrap();
        let src = SiteId(67);
        assert_eq!(point(m, src), Some(SegmentPoint::After(loc(0, 5))));
        // The false exit releases immediately. On the true exit the
        // next use is still reached, but the later join is past both ends.
        assert!(arrival(m, cfg, src, Cut::Before(loc(3, 1))).is_none());
        assert_eq!(arrival(m, cfg, src, Cut::Before(loc(1, 1))), Some(Edge(loc(1, 0), loc(1, 1))));
        assert_eq!(witness(m, MarkRef::Arrival { site: SiteId(95), incoming: EdgeId(86) }).1, Union(vec![]));
        let site = SiteId(82);
        let incoming = m.sites.edge(src, site, FlowRole::Sequence, false);
        let d = domain(f, m, MarkRef::Arrival { site, incoming }, View::Runtime, Window::At);
        expect(&solve(f, &d, &Hit(loc(1, 1), Phase::Before), Budget::default()), vec![], vec![vec![]]);
        // A source on the incoming edge precedes an effect at its destination.
        let s = m.sites.get(src).clone();
        let edge = m.sites.site(
            s.place,
            SiteOrigin::Point { point: SegmentPoint::Edge { from: loc(1, 0), to: loc(1, 1) }, why: "tie" },
            s.route,
            1,
            None,
            None,
            vec![],
        );
        assert!(arrival(m, cfg, edge, Cut::Before(loc(1, 2))).is_none());
    })
}
#[test]
fn route_replay() {
    fixture("", "release", |f, _| {
        let at = loc(0, 5);
        // Isolate just the switch release so that both routes merge
        // before the target. Rebase the live read onto that arrival.
        let d = Domain {
            witness: Route {
                from: SegmentPoint::After(at),
                avoid: BTreeSet::from([SegmentPoint::Edge { from: at, to: loc(3, 0) }]),
                at: Cut::Before(loc(5, 1)),
            },
            ..point_at(f, at)
        };
        let read = loc(1, 1);
        expect(&solve(f, &d, &Hit(read, Phase::Before), Budget::default()), vec![vec![]], vec![]);
        let src = point_at(f, read);
        let s = solve(f, &src, &Hit(read, Phase::Inside), Budget::default());
        expect(&s.rebase(f, &src, &d, &Predicate::Borrow(fam1::P::LastUse)), vec![vec![]], vec![]);
    })
}
#[test]
fn normal_init() {
    round3::model("results", |f, m| {
        let site = SiteId(111);
        let call = loc(0, 3);
        let init = Predicate::Staging(fam5::P::Init { staged: false });
        for mark in [MarkRef::DotEffect(site), MarkRef::Arrival { site, incoming: EdgeId(103) }] {
            let d = domain(f, m, mark, View::Borrowck, Window::At);
            assert_eq!(d.witness, Point(Cut::AfterNormal(call)));
            let s = solve(f, &d, &Hit(call, Phase::Inside), Budget::default());
            expect(&s, vec![vec![]], vec![]);
            for (bb, yes) in [(1, true), (9, false)] {
                let dst = Domain { witness: Edge(call, loc(bb, 0)), ..d.clone() };
                let r = s.rebase(f, &d, &dst, &init);
                assert_eq!((r.atoms.len(), r.yes.len(), r.no.len()), (1, yes as usize, (!yes) as usize));
            }
        }
        assert_eq!(witness(m, MarkRef::DotEffect(SiteId(116))).1, Point(Cut::At(loc(1, 4))));
    })
}
#[test]
fn join_stroke() {
    round3::model("checker", |f, m| {
        let from = SiteId(130);
        let mark = MarkRef::Stroke { lane: LaneId(1), from, to: SiteId(101) };
        let d = domain(f, m, mark, View::Runtime, Window::Throughout);
        let at = loc(3, 0);
        assert_eq!(witness(m, MarkRef::DotOutput(from)).1, Union(vec![Edge(loc(1, 1), at), Edge(loc(2, 4), at)]));
        assert_eq!(boundary(m, from, true), Some(Cut::Before(at)));
        let support = solve(f, &d, &round5::Instruction(at), Budget::default());
        assert_eq!(support.yes.len(), 2);
        assert_eq!(support.atoms.len(), 2);
    })
}
#[test]
fn tail() {
    fixture("", "tail", |f, a| {
        let used = Used(a, Local::from_usize(2));
        mixed(&solve(f, &point_at(f, loc(0, 2)), &used, Budget::default()));
        let s = solve(f, &after_call(f, loc(0, 3)), &used, Budget::default());
        expect(&s, vec![vec![edge(1, 5, Case(0))]], vec![vec![edge(1, 5, Otherwise)]]);
    })
}
#[test]
fn naming() {
    fixture("", "phases", |f, _| {
        let d = Domain { view: View::Borrowck, ..point_at(f, loc(0, 1)) };
        let s = solve(f, &d, &Hit(loc(0, 1), Phase::Inside), Budget::default());
        assert!(s.checker_asserts(0, &Predicate::State(fam3::P::Permitted)));
        for pred in [
            Predicate::Borrow(fam1::P::LastUse),
            Predicate::State(fam3::P::Owns),
            Predicate::State(fam3::P::Permitted),
            Predicate::State(fam3::P::Restricted),
        ] {
            for complement in [false, true] {
                assert!(!s.can_name(&pred, &[], complement));
            }
        }
    })
}
#[test]
fn point_only() {
    round3::model("checker", |f, m| {
        let d = domain(
            f,
            m,
            MarkRef::Stroke { lane: LaneId(1), from: SiteId(130), to: SiteId(101) },
            View::Borrowck,
            Window::Throughout,
        );
        let s = solve(f, &d, &Hit(loc(3, 0), Phase::Inside), Budget::default());
        assert_eq!(s.yes.len(), 2);
        assert_eq!(s.atoms.len(), 2);
        assert!(!s.checker_asserts(0, &Predicate::State(fam3::P::Permitted)));
    })
}
#[test]
fn missing_slots() {
    round3::model("results", |f, m| {
        let p = PlaceId { local: Local::from_usize(3), projection: vec![] };
        let query =
            |pr: &ClaimProviders| (pr.slot_referents)(f, m, p.clone(), MarkRef::DotEffect(SiteId(111)), View::Runtime);
        let mut pr = ClaimProviders::default();
        assert!(query(&pr).is_none());
        pr.slot_referents = |_, _, _, _, _| Some(vec![]);
        assert!(query(&pr).unwrap().is_empty());
    })
}
#[test]
fn runtime_cycle() {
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
    fixture("", "carbon", |f, _| {
        let s = solve(f, &point_at(f, loc(0, 0)), &Flip, Budget::default());
        assert!(!s.atoms.is_empty());
    })
}
fn paths(name: &str, n: usize) {
    let mut found = false;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/facts/claims/fixtures.rs"), |tcx, f| {
        if f.func != name {
            return;
        }
        found = true;
        let b = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
        let g = traces::read(tcx, b, View::Runtime);
        assert_eq!(differential::enumerate(&g).unwrap().len(), n);
        if name == "sliced" {
            // The looping arm can finish at bb5, so both stores reach
            // the join with a finite suffix. Only bb2 reaches return.
            assert!(differential::prefixes(&g, loc(3, 0), Local::from_usize(2), loc(2, 0), &[], None));
            assert!(differential::prefixes(&g, loc(7, 0), Local::from_usize(2), loc(2, 0), &[], Some(true)));
        }
    });
    assert!(found)
}
#[test]
fn sliced_suffix() {
    paths("sliced", 5) // return plus a FalseUnwind on each of four visits
}
#[test]
fn read_tail() {
    paths("tail", 4) // first unwind, tail, second unwind or return
}
#[test]
fn assertion() {
    fixture("", "assertion", |f, _| {
        expect(
            &solve(f, &after_call(f, loc(0, 1)), &Hit(loc(3, 4), Phase::After), Budget::default()),
            vec![vec![edge(1, 4, Otherwise)]],
            vec![vec![edge(1, 4, Case(0))]],
        );
        let at = loc(2, 1);
        expect(&solve(f, &point_at(f, at), &Hit(at, Phase::Inside), Budget::default()), vec![vec![]], vec![]);
    });
    paths("assertion", 4); // first unwind, panic, second unwind or return
}
fn stub(name: &str) {
    fixture("", name, |f, _| {
        let at = loc(1, 2);
        let d = after_call(f, loc(0, 1));
        expect(&solve(f, &d, &Hit(at, Phase::After), Budget::default()), vec![vec![]], vec![]);
        let after = Domain { witness: Point(Cut::AfterNormal(at)), ..d };
        assert!(solve(f, &after, &Hit(at, Phase::Inside), Budget::default()).atoms.is_empty());
    });
    paths(name, 2) // touch unwinds or the targetless call runs
}
#[test]
fn todo_stub() {
    stub("stub")
}
#[test]
fn exit_main() {
    stub("main")
}
macro_rules! exhaust {
    ($test:ident,$reader:ident,$paths:literal) => {
        #[test]
        fn $test() {
            round6::typed(stringify!($test), 1, $paths, false)
        }
        #[test]
        fn $reader() {
            round6::typed(stringify!($test), 1, $paths, true)
        }
    };
}
exhaust!(ref_byte, read_ref_byte, 256);
exhaust!(ref_signed, read_ref_signed, 256);
exhaust!(field_byte, read_field_byte, 256);
exhaust!(ref_bool, read_ref_bool, 2);
exhaust!(ref_char, read_ref_char, 2);
exhaust!(exposed, read_exposed, 2);
