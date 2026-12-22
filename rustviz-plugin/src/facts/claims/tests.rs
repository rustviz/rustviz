//! Test-only clients. Run the full corpus with
//! cargo test -p rustviz-plugin --lib claims::tests::differential -- --ignored --nocapture
use super::*;
use rustc_middle::{
    mir::{
        self,
        visit::{PlaceContext, Visitor},
        StatementKind as St, TerminatorKind as Term,
    },
    ty::TyCtxt,
};
use std::{collections::BTreeMap, path::PathBuf, sync::OnceLock};
use BranchValue::*;
mod differential;

pub(super) fn loc(bb: usize, i: usize) -> Location {
    Location { block: BasicBlock::from_usize(bb), statement_index: i }
}
fn point_at(f: &BodyFacts, at: Location) -> Domain {
    Domain {
        body: BodyId::new(f.def_id, f.func.clone()),
        mark: MarkRef::DotEffect(SiteId(0)),
        view: View::Runtime,
        window: Window::At,
        witness: MarkWitness::Point(Cut::At(at)),
    }
}

fn compile(path: PathBuf, check: impl FnMut(TyCtxt<'_>, &mut BodyFacts) + Send) {
    struct Check<F>(F);
    impl<F: FnMut(TyCtxt<'_>, &mut BodyFacts) + Send> rustc_driver::Callbacks for Check<F> {
        fn config(&mut self, c: &mut rustc_interface::Config) {
            c.override_queries = Some(crate::portable::override_queries)
        }
        fn after_analysis<'tcx>(
            &mut self,
            _: &rustc_interface::interface::Compiler,
            tcx: TyCtxt<'tcx>,
        ) -> rustc_driver::Compilation {
            let _session = crate::portable::SessionGuard;
            for id in crate::facts::body_owners(tcx, &|_| true) {
                let b = &crate::portable::get_body_with_borrowck_facts(tcx, id).body;
                let mut facts = crate::facts::table::tests::body(&tcx.def_path_str(id), 1, &[], vec![]);
                facts.def_id = id.to_def_id();
                let start = differential::cpu();
                facts.cfgs = freeze(tcx, b);
                let elapsed = differential::cpu() - start;
                if std::env::var_os("RV3_CLAIMS_SHARD").is_some() {
                    eprintln!("freeze_ns {}", elapsed.as_nanos())
                }
                self.0(tcx, &mut facts)
            }
            rustc_driver::Compilation::Stop
        }
    }
    static SYSROOT: OnceLock<String> = OnceLock::new();
    let sysroot = SYSROOT.get_or_init(|| {
        String::from_utf8(std::process::Command::new("rustc").args(["--print", "sysroot"]).output().unwrap().stdout)
            .unwrap()
    });
    let args = [
        "rustc",
        path.to_str().unwrap(),
        "--crate-name",
        "fixture",
        "--sysroot",
        sysroot.trim(),
        "--edition=2024",
        "--crate-type=lib",
        "-Awarnings",
        "-Zmir-opt-level=0",
        "-Zmaximal-hir-to-mir-coverage",
    ]
    .map(str::to_owned);
    rustc_driver::run_compiler(&args, &mut Check(check))
}
pub(super) fn fixture(path: &str, name: &str, mut check: impl FnMut(&BodyFacts, &Accesses) + Send) {
    let mut found = false;
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(if path.is_empty() {
        "src/facts/claims/fixtures.rs".into()
    } else {
        format!("tests/{path}.rs")
    });
    compile(path, |tcx, f| {
        if f.func == name {
            found = true;
            let body = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
            check(f, &accesses(body))
        }
    });
    assert!(found, "missing body {name}");
}
use super::access::{accesses, Access, Accesses, Used};
/// Direct field reads additionally distinguish p.0 from p.1. The
/// independent oracle checks prefix overlap, including a whole-place read.
struct FieldUse<'a>(&'a Accesses, Local, &'a [usize]);
impl Monitor for FieldUse<'_> {
    type S = bool;
    fn init(&self) -> bool {
        false
    }
    fn needs_via(&self, pending: &bool) -> bool {
        *pending
    }
    fn step(&self, cut: Cut, via: Option<(Location, BranchValue)>, ph: Phase, pending: &bool) -> Step<bool> {
        if *pending && matches!(via, Some((_, Normal | Asm(_)))) {
            return Step::No;
        }
        if let (Cut::At(at), Phase::Inside | Phase::After) = (cut, ph) {
            let a = &self.0[&at];
            let overlaps =
                |(l, p): &(Local, Vec<usize>)| *l == self.1 && (p.starts_with(self.2) || self.2.starts_with(p));
            if ph == Phase::After && a.fields.iter().any(overlaps) {
                return Step::Yes;
            }
            if a.dead == Some(self.1) || a.stores.iter().any(overlaps) {
                return if a.call { Step::Continue(true) } else { Step::No };
            }
        }
        Step::Continue(false)
    }
    fn at_end(&self, _: &bool) -> bool {
        false
    }
}
/// Last whole-local assignment at join entry. Multiple equivalent seeds
/// are allowed (the two moves of field 2 in three).
pub(super) struct Assigned<'a>(&'a Accesses, Local, Vec<Location>);
impl Monitor for Assigned<'_> {
    // Last successful definition and a pending normal-return store.
    type S = (Option<Location>, Option<Location>);
    fn init(&self) -> Self::S {
        (None, None)
    }
    fn needs_via(&self, s: &Self::S) -> bool {
        s.1.is_some()
    }
    fn step(&self, cut: Cut, via: Option<(Location, BranchValue)>, ph: Phase, s: &Self::S) -> Step<Self::S> {
        let current = if matches!(via, Some((_, Normal | Asm(_)))) { s.1.or(s.0) } else { s.0 };
        if ph == Phase::Inside {
            return if current.is_some_and(|l| self.2.contains(&l)) { Step::Yes } else { Step::No };
        }
        let at = cut.at();
        let e = &self.0[&at];
        if e.write == Some(self.1) || e.outputs.contains(&self.1) {
            Step::Continue(if e.call { (current, Some(at)) } else { (Some(at), None) })
        } else {
            Step::Continue((current.filter(|_| e.dead != Some(self.1)), None))
        }
    }
    fn at_end(&self, s: &Self::S) -> bool {
        s.0.is_some_and(|l| self.2.contains(&l))
    }
}
/// Reachability in one phase, used for window and history tests.
struct Hit(Location, Phase);
impl Monitor for Hit {
    type S = bool;
    fn init(&self) -> bool {
        false
    }
    fn step(&self, cut: Cut, _: Option<(Location, BranchValue)>, ph: Phase, s: &bool) -> Step<bool> {
        let at = cut.at();
        if self.1 == Phase::Before && ph == Phase::Inside {
            return if *s { Step::Yes } else { Step::No };
        }
        if ph == self.1 && at == self.0 && ph != Phase::Before {
            return Step::Yes;
        }
        Step::Continue(*s || (ph == self.1 && at == self.0))
    }
    fn at_end(&self, s: &bool) -> bool {
        *s
    }
}
fn edge(b: usize, i: usize, value: BranchValue) -> Guard {
    Guard::Edge { epoch: Epoch::Outside, at: loc(b, i), value }
}
fn mixed(s: &Support) {
    assert_eq!(s.atoms.len(), 1, "{:?}", s.atoms);
    assert_eq!(s.maybe, BitSet::from([0]));
}
fn after_call(f: &BodyFacts, at: Location) -> Domain {
    Domain { witness: MarkWitness::Point(Cut::AfterNormal(at)), ..point_at(f, at) }
}
fn expect(s: &Support, yes: Vec<Vec<Guard>>, no: Vec<Vec<Guard>>) {
    let sets = |b: &BitSet| b.iter().map(|&i| s.atoms[i].guards.clone()).collect::<BTreeSet<_>>();
    assert_eq!(
        (sets(&s.yes), sets(&s.no), s.atoms.len()),
        (yes.iter().cloned().collect(), no.iter().cloned().collect(), yes.len() + no.len()),
        "{:?}",
        s.atoms
    );
}

// Resolve real draw-model marks, independently checking their homes
// against the unoptimised MIR. Site ids are body-local fixture pins.
fn real_marks(path: &str, name: &str, mut run: impl FnMut(&BodyFacts, &Accesses, &BodyModel) + Send) {
    let mut found = false;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/{path}.rs")), |tcx, f| {
        if f.func == name {
            let body = &crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local()).body;
            run(f, &accesses(body), &review::model(tcx, f));
            found = true;
        }
    });
    assert!(found);
}
fn dot(f: &BodyFacts, m: &BodyModel, id: u32, at: Location) -> Domain {
    let d = domain(f, m, MarkRef::DotEffect(SiteId(id)), View::Runtime, Window::At);
    assert_eq!(d.witness, MarkWitness::Point(Cut::At(at)));
    d
}

// Synthetic endpoints test the boundary conversion in isolation.
// Only a real lane run can supply a stroke witness through domain().
fn endpoint_span(m: &BodyModel, from: SiteId, to: SiteId) -> MarkWitness {
    MarkWitness::Span { from: vec![boundary(m, from, true).unwrap()], to: vec![boundary(m, to, false).unwrap()] }
}
#[test]
fn d2_joins() {
    // Pinned NLL MIR seeds. Only prefixes reaching the join count.
    for (path, name, site, join, dst, seeds, yes, no) in [
        (
            "arm_value_after_early_exit_1501",
            "first",
            546,
            loc(7, 0),
            4,
            vec![loc(5, 4)],
            vec![vec![edge(1, 7, Otherwise)]],
            vec![vec![edge(1, 7, Case(0))]],
        ),
        (
            "arm_ref_binding_passed_on_1327",
            "pick",
            57,
            loc(5, 0),
            0,
            vec![loc(3, 0)],
            vec![vec![edge(0, 2, Case(0))]],
            vec![vec![edge(0, 2, Case(1))]],
        ),
        (
            "or_pattern_join_review",
            "three",
            620,
            loc(6, 4),
            2,
            vec![loc(1, 1), loc(4, 3)],
            vec![vec![edge(0, 1, Otherwise)], vec![edge(0, 1, Case(1))]],
            vec![vec![edge(0, 1, Case(0))]],
        ),
        (
            "call_arg_branch_value_1174",
            "wrap",
            240,
            loc(6, 0),
            3,
            vec![loc(4, 2)],
            vec![vec![edge(0, 3, Case(1))]],
            vec![vec![edge(0, 3, Case(0))]],
        ),
        (
            "branch_holder_1435",
            "nested",
            349,
            loc(8, 0),
            5,
            vec![loc(4, 2)],
            vec![vec![edge(2, 4, Otherwise), edge(3, 2, Otherwise)]],
            vec![vec![edge(2, 4, Case(0))], vec![edge(2, 4, Otherwise), edge(3, 2, Case(0))]],
        ),
    ] {
        real_marks(path, name, |f, a, m| {
            let l = Local::from_usize(dst);
            if name == "first" {
                // The terminal on the early return precedes the control
                // join for this same place in the site arena.
                dot(f, m, 545, loc(4, 1));
                assert_eq!(m.sites.sites[545].place, m.sites.sites[546].place);
            }
            for seed in &seeds {
                assert_eq!(a[seed].write, Some(l))
            }
            let assigned = Assigned(a, l, seeds.clone());
            // three has only incoming edge samples at bb6[0]. Pin each
            // and the shared read after StorageLive(_4) through (_7).
            if join.statement_index != 0 {
                for (id, bb, yes) in [(575, 5, false), (597, 4, true), (619, 1, true)] {
                    let d = domain(f, m, MarkRef::DotEffect(SiteId(id)), View::Runtime, Window::At);
                    assert_eq!(d.witness, MarkWitness::Edge(loc(bb, 4), loc(6, 0)));
                    let s = solve(f, &d, &assigned, Budget::default());
                    assert_eq!((s.yes.len(), s.no.len()), (usize::from(yes), usize::from(!yes)));
                }
            }
            // pick returns through _0, which has no drawn column. Its
            // common control join is shared by the drawn argument lanes.
            let s = solve(f, &dot(f, m, site, join), &assigned, Budget::default());
            expect(&s, yes.clone(), no.clone())
        })
    }
}
#[test]
fn b1_marks() {
    // look_ref at bb31[18] may unwind before the later use of _103.
    real_marks("stored_borrow_sharers_974", "main", |f, a, m| {
        let at = loc(31, 16);
        let l = Local::from_usize(103);
        assert!(a[&at].reads.contains(&l));
        mixed(&solve(f, &dot(f, m, 4771, at), &Used(a, l), Budget::default()));
    });
    // Used-again is the inverse of LastUse in the stmt0 report.
    for (path, name, site, at, local, yes, no) in [
        (
            "edition2024/progen_1906_2711_37_event_on_dead_column",
            "run",
            135,
            loc(0, 1),
            2,
            vec![vec![edge(0, 9, Case(0))]],
            vec![vec![edge(0, 9, Otherwise)]],
        ),
        (
            "let_else_borrow_ends_in_else_1573",
            "in_an_arm",
            386,
            loc(0, 1),
            3,
            vec![vec![edge(0, 5, Otherwise), edge(1, 2, Otherwise)]],
            vec![vec![edge(0, 5, Case(0))], vec![edge(0, 5, Otherwise), edge(1, 2, Case(1))]],
        ),
        (
            "move_in_diverging_arm_reborrow_1537",
            "main",
            22,
            loc(1, 5),
            2,
            // The true edge drops m. The false edge only reads r.
            vec![vec![edge(1, 15, Otherwise)]],
            vec![vec![edge(1, 15, Case(0))]],
        ),
    ] {
        real_marks(path, name, |f, a, m| {
            let l = Local::from_usize(local);
            assert!(a[&at].reads.contains(&l));
            expect(&solve(f, &dot(f, m, site, at), &Used(a, l), Budget::default()), yes.clone(), no.clone())
        })
    }
}
#[test]
fn b1_two_uses_one_row() {
    real_marks("rv3_issues/1695_mut_read_then_oneline_if", "run", |f, a, m| {
        let mut d = dot(f, m, 102, loc(1, 6));
        d.witness = MarkWitness::Union(vec![d.witness, dot(f, m, 127, loc(5, 2)).witness]);
        let s = solve(f, &d, &Used(a, Local::from_usize(3)), Budget::default());
        // The first len can unwind before the switch. The second
        // reborrow, whenever observed, has no later use.
        assert_eq!(s.atoms.iter().map(|a| a.obs).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(s.maybe, BitSet::from([0]));
        assert_eq!(s.no, BitSet::from([1]));
        let resumed = after_call(f, loc(1, 7));
        let used = solve(f, &resumed, &Used(a, Local::from_usize(3)), Budget::default());
        expect(&used, vec![vec![edge(2, 4, Case(0))]], vec![vec![edge(2, 4, Otherwise)]]);
    })
}
#[test]
fn correlation_and_checker_join() {
    fixture("", "correlation", |f, a| {
        let m = Assigned(a, Local::from_usize(4), vec![loc(1, 0)]);
        let mut d = point_at(f, loc(5, 0));
        expect(&solve(f, &d, &m, Budget::default()), vec![], vec![vec![]]);
        d.view = View::Borrowck;
        d.witness = MarkWitness::Union(vec![
            d.witness,
            MarkWitness::Point(Cut::Before(loc(3, 0))),
            MarkWitness::Point(Cut::Before(loc(1, 1))),
        ]);
        let s = solve(f, &d, &m, Budget::default());
        let restriction = Predicate::State(fam3::P::Restricted);
        let permission = Predicate::State(fam3::P::Permitted);
        for i in 0..2 {
            assert!(s.checker_asserts(i, &restriction));
            assert!(!s.checker_asserts(i, &permission));
        }
        assert!(s.checker_asserts(2, &permission));
        assert!(!s.checker_asserts(3, &permission));
    })
}
#[test]
fn two_phase_does_not_relearn() {
    fixture("", "insert", |f, _| {
        assert!(!f.cfgs[0].as_ref().unwrap().0.tracked.contains(&Local::from_usize(1)));
        let s = solve(f, &after_call(f, loc(5, 0)), &Hit(loc(10, 0), Phase::After), Budget::default());
        expect(&s, vec![vec![edge(6, 5, Case(1))]], vec![vec![edge(6, 5, Case(0))]])
    })
}
#[test]
fn naming_and_time() {
    fixture("", "nested", |f, _| {
        let a = edge(0, 2, Otherwise);
        let b = edge(1, 2, Otherwise);
        let d = point_at(f, loc(6, 0));
        let from = point_at(f, loc(2, 0));
        let event = solve(f, &from, &Hit(loc(2, 0), Phase::Inside), Budget::default());
        let s = event.rebase(f, &from, &d, &Predicate::Borrow(fam1::P::LastUse));
        assert!(!s.can_name(&Predicate::State(fam3::P::Owns), &[b], false));
        assert!(s.can_name(&Predicate::State(fam3::P::Owns), &[a, b], true));
        let state = event.rebase(f, &from, &d, &Predicate::State(fam3::P::Owns));
        assert_eq!(state.unknown.len(), 1);
        let direct = solve(f, &d, &Hit(loc(2, 0), Phase::Before), Budget::default());
        assert_eq!(s.atoms, direct.atoms);
        assert_eq!(s.yes, direct.yes);
        let (x, y) = direct.refine(&solve(f, &d, &Hit(loc(5, 0), Phase::Before), Budget::default()));
        assert_eq!(x.atoms, y.atoms);
        assert_eq!(x.atoms.len(), 3);
        assert_eq!(y.yes.len(), 1);
        let cut = solve(f, &d, &Hit(loc(2, 0), Phase::Before), Budget { nodes: 1, labels: 1 });
        assert_eq!((cut.cutoffs, cut.unknown.len()), (1, 1))
    })
}
#[test]
fn carbon_and_nested_loops() {
    fixture("", "carbon", |f, _| {
        let s = solve(f, &point_at(f, loc(5, 1)), &Hit(loc(4, 1), Phase::Before), Budget::default());
        assert!(!s.maybe.is_empty(), "{:?}", s.atoms);
        assert!(s.atoms.iter().any(|a| a.guards.contains(&Guard::EnteredBackedge(LoopId(loc(1, 0).block)))));
        assert!(s.atoms.iter().any(|a| a.guards.contains(&Guard::Edge {
            epoch: Epoch::In(LoopId(loc(1, 0).block), Visit::Prev),
            at: loc(3, 0),
            value: Otherwise
        })))
    });
    fixture("", "loops", |f, _| {
        let s = solve(f, &point_at(f, loc(6, 6)), &Hit(loc(7, 4), Phase::Before), Budget::default());
        assert!(!s.maybe.is_empty());
        assert!(s
            .atoms
            .iter()
            .flat_map(|a| &a.guards)
            .all(|g| !matches!(g,Guard::Edge{epoch:Epoch::In(l,_),..} if l.0.index()==3)));
    });
    fixture("", "spin", |f, _| {
        let s = solve(f, &point_at(f, loc(0, 0)), &Hit(loc(4, 2), Phase::After), Budget::default());
        // f() can unwind before touch(1), or return true.
        mixed(&s);
    })
}
#[test]
fn stroke_bypass_and_early_return() {
    fixture("", "stroke", |f, _| {
        let mut d = point_at(f, loc(0, 1));
        d.window = Window::Throughout;
        d.witness = MarkWitness::Span { from: vec![Cut::AfterNormal(loc(0, 1))], to: vec![Cut::Before(loc(6, 3))] };
        for (at, b, i) in [(loc(2, 0), 1, 4), (loc(5, 0), 4, 5)] {
            let s = solve(f, &d, &Hit(at, Phase::Inside), Budget::default());
            expect(&s, vec![vec![edge(b, i, Otherwise)]], vec![vec![edge(b, i, Case(0))]])
        }
        expect(&solve(f, &d, &Hit(loc(6, 3), Phase::Inside), Budget::default()), vec![], vec![vec![]])
    })
}
#[test]
fn imaginary_and_exhaustive() {
    fixture("", "guards", |f, _| {
        let mut d = point_at(f, loc(3, 0));
        let m = Hit(loc(1, 1), Phase::After);
        expect(&solve(f, &d, &m, Budget::default()), vec![], vec![vec![]]);
        d.view = View::Borrowck;
        expect(&solve(f, &d, &m, Budget::default()), vec![vec![edge(3, 0, Imaginary)]], vec![vec![edge(3, 0, Real)]])
    });
    fixture("", "exhaustive", |f, _| {
        let s = solve(f, &point_at(f, loc(5, 0)), &Hit(loc(3, 0), Phase::Before), Budget::default());
        expect(&s, vec![vec![edge(0, 2, Case(1))]], vec![vec![edge(0, 2, Case(0))]])
    })
}

#[test]
fn model_witnesses() {
    use crate::facts::{
        body,
        table::{FunctionStart, StateTable},
        CrateFacts, VERSION,
    };
    let mut checked = false;
    compile(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/rv3_issues/1695_mut_read_then_oneline_if.rs"),
        |tcx, f| {
            let bwf = crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local());
            let cache = crate::expr_visitor_utils::BindingNameCache::new();
            let real = body::body_facts(tcx, bwf, f.func.clone(), &cache);
            let table = StateTable::from_facts(&CrateFacts { version: VERSION, bodies: vec![real], errors: vec![] });
            let real = body::body_facts(tcx, bwf, f.func.clone(), &cache);
            let model = BodyModel::build(
                tcx,
                &bwf.body,
                bwf,
                &real,
                &table,
                FunctionStart { body: f.def_id, line: 1 },
                &[],
                &cache,
            );
            let find = |at| {
                model
                    .sites
                    .sites
                    .iter()
                    .find(|s| matches!(s.origin,SiteOrigin::Mir{point:SegmentPoint::Before(l),..} if l==at))
                    .unwrap()
                    .id
            };
            let first = find(loc(1, 6));
            let second = find(loc(5, 2));
            for (mark, cut) in [
                (MarkRef::DotInput(first), Cut::Before(loc(1, 6))),
                (MarkRef::DotEffect(first), Cut::At(loc(1, 6))),
                (MarkRef::DotOutput(second), Cut::Before(loc(5, 2))),
            ] {
                assert_eq!(witness(&model, mark).1, MarkWitness::Point(cut));
            }
            let stroke = MarkRef::Stroke { lane: LaneId(u32::MAX), from: first, to: second };
            assert_eq!(witness(&model, stroke).1, MarkWitness::Union(vec![]));
            assert_eq!(
                endpoint_span(&model, first, second),
                MarkWitness::Span { from: vec![Cut::Before(loc(1, 6))], to: vec![Cut::Before(loc(5, 2))] }
            );
            let (i, at) = model.arrow_records.iter().enumerate().find_map(|(i, r)| Some((i, r.at?))).unwrap();
            assert_eq!(witness(&model, MarkRef::Arrow(ArrowId(i as u32))).1, MarkWitness::Edge(loc(0, 1), loc(1, 0)));
            let edge = model
                .sites
                .edges
                .iter()
                .find_map(|e| {
                    let mark = MarkRef::Arrival { site: e.to, incoming: e.id };
                    let d = domain(&real, &model, mark, View::Runtime, Window::At);
                    let MarkWitness::Edge(a, b) = d.witness else {
                        return None;
                    };
                    real.cfgs[0].as_ref()?.0.edges(a).any(|(_, t)| t == b).then_some((d, b))
                })
                .unwrap();
            expect(&solve(&real, &edge.0, &Hit(edge.1, Phase::Inside), Budget::default()), vec![vec![]], vec![]);
            for mark in [MarkRef::JoinSummary(first), MarkRef::Departure { site: first, outgoing: EdgeId(0) }] {
                let d = domain(&real, &model, mark, View::Runtime, Window::At);
                assert_eq!(solve(&real, &d, &Hit(at, Phase::Inside), Budget::default()).unknown.len(), 1);
            }
            checked = true
        },
    );
    assert!(checked)
}

#[test]
fn holder_use_survives_the_call() {
    fixture("stored_borrow_sharers_974", "main", |f, a| {
        // _107 = &_103 feeds look_ref. At bb32 it is _104 = &_103
        // that supplies the dereference in _114 = &(*(*_104)).
        assert!(a[&loc(32, 10)].reads.contains(&Local::from_usize(104)));
        let mut d = point_at(f, loc(31, 18));
        d.witness = MarkWitness::Point(Cut::AfterNormal(loc(31, 18)));
        expect(&solve(f, &d, &Used(a, Local::from_usize(103)), Budget::default()), vec![vec![]], vec![]);
    })
}
mod review;
mod round3;
mod round4;
mod round5;
mod round6;
mod round7;
mod traces;

/// Count actual model runs, including ones without a representable MarkRef.
/// Same candidate set as differential::marks, with origin pairs for diagnosis.
#[test]
#[ignore]
fn stroke_inventory() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files = vec![];
    for entry in dir.read_dir().unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            files.extend(p.read_dir().unwrap().map(|e| e.unwrap().path()));
        } else {
            files.push(p);
        }
    }
    files.retain(|p| p.extension().is_some_and(|e| e == "rs"));
    files.sort();
    eprintln!("inputs {}", files.len());
    for path in files {
        compile(path.clone(), |tcx, f| {
            let m = review::model(tcx, f);
            let origin = |id: Option<SiteId>| match id.map(|s| &m.sites.get(s).origin) {
                Some(SiteOrigin::Derived { rule, .. }) => *rule,
                Some(SiteOrigin::Structural { what, .. }) => *what,
                Some(SiteOrigin::Control { role, .. }) => *role,
                Some(SiteOrigin::Mir { .. }) => "mir",
                Some(SiteOrigin::Effect { .. }) => "effect",
                Some(SiteOrigin::Terminal { .. }) => "terminal",
                Some(SiteOrigin::Point { .. }) => "point",
                None => "missing",
            };
            for (i, l) in m.places.values().flat_map(|p| p.plan.lanes.values()).enumerate() {
                for run in &l.spans {
                    let (a, b) = (run.sites.from, run.sites.to);
                    let w =
                        a.zip(b).map(|(from, to)| witness(&m, MarkRef::Stroke { lane: LaneId(i as u32), from, to }).1);
                    let ok = w.is_some_and(|w| !matches!(w, MarkWitness::Union(ref xs) if xs.is_empty()));
                    eprintln!(
                        "run {} {} {} {} {} {i} {a:?} {b:?}",
                        origin(a),
                        origin(b),
                        ok,
                        path.strip_prefix(&dir).unwrap().display(),
                        f.func
                    );
                }
            }
        });
    }
}

#[test]
fn parameter_stroke() {
    round3::model("takes", |_, m| {
        let run = &m.places.values().flat_map(|p| p.plan.lanes.values()).next().unwrap().spans[0];
        let (from, to) = (run.sites.from.unwrap(), run.sites.to.unwrap());
        assert!(matches!(m.sites.get(from).origin, SiteOrigin::Structural { what: "fn_entry", .. }));
        assert_eq!(
            witness(m, MarkRef::Stroke { lane: LaneId(0), from, to }).1,
            MarkWitness::DrawnSpan { from: Cut::Before(loc(0, 0)), to: vec![Cut::Before(loc(2, 3))], avoid: vec![], arms: vec![] }
        );
    });
}
#[test]
fn function_end_stroke() {
    round3::model("takes", |_, m| {
        let run = &m.places.values().flat_map(|p| p.plan.lanes.values()).next().unwrap().spans[0];
        let (from, to) = (run.sites.from.unwrap(), run.sites.to.unwrap());
        // Substitute the structural end carrier for the real drop site.
        m.sites.sites[to.0 as usize].origin = SiteOrigin::Structural { what: "fn_exit", effect: None };
        assert_eq!(
            witness(m, MarkRef::Stroke { lane: LaneId(0), from, to }).1,
            MarkWitness::DrawnSpan { from: Cut::Before(loc(0, 0)), to: vec![Cut::Before(loc(3, 0))], avoid: vec![], arms: vec![] }
        );
    });
}
#[test]
fn post_join_stroke() {
    round3::model("after_join", |_, m| {
        // The two arms both jump to bb5. Exercise the arrival carrier of
        // the input cell there, even when the planner coalesces the run.
        let l = m.places.values().flat_map(|p| p.plan.lanes.values()).next().unwrap();
        let src = m.sites.get(l.spans[0].sites.from.unwrap());
        let (place, route, row) = (src.place, src.route, src.preferred_row);
        let point = m.sites.site(
            place,
            SiteOrigin::Point { point: SegmentPoint::Before(loc(5, 0)), why: "join" },
            route,
            row,
            None,
            None,
            vec![],
        );
        let from = m.sites.derived(place, "arrival", Some(point), route, row);
        let run = &mut m.places.values_mut().flat_map(|p| p.plan.lanes.values_mut()).next().unwrap().spans[0];
        run.sites.from = Some(from);
        let to = run.sites.to.unwrap();
        assert_eq!(
            witness(m, MarkRef::Stroke { lane: LaneId(0), from, to }).1,
            MarkWitness::DrawnSpan { from: Cut::Before(loc(5, 0)), to: vec![Cut::Before(loc(7, 3))], avoid: vec![], arms: vec![] }
        );
    });
}
#[test]
fn post_loop_stroke() {
    let mut found = false;
    compile(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/branch_holder_1435.rs"), |tcx, f| {
        if f.func != "loop_breaks" {
            return;
        }
        let m = review::model(tcx, f);
        for (i, l) in m.places.values().flat_map(|p| p.plan.lanes.values()).enumerate() {
            for run in &l.spans {
                let (Some(from), Some(to)) = (run.sites.from, run.sites.to) else { continue };
                let SiteOrigin::Derived { rule: "resumed", of: Some(src) } = m.sites.get(from).origin else { continue };
                eprintln!("source {:?} dest {:?}", m.sites.get(src).origin, m.sites.get(to).origin);
                let w = witness(&m, MarkRef::Stroke { lane: LaneId(i as u32), from, to }).1;
                assert!(
                    matches!(w,MarkWitness::DrawnSpan{from:Cut::OnEdge(a,b),ref to,..} if (a,b)==(loc(6,0),loc(6,1)) && to == &[Cut::Before(loc(6,5))]),
                    "{w:?}"
                );
                found = true;
            }
        }
    });
    assert!(found);
}

#[test]
fn render_meter_is_shared() {
    fixture("", "join", |f, _| {
        let meter = solver::Meter::new(3);
        for cfg in f.cfgs.iter().flatten() {
            meter.bind(cfg);
        }
        for view in [View::Runtime, View::Borrowck] {
            let d = Domain { view, ..point_at(f, loc(0, 0)) };
            let s = solve(f, &d, &Hit(loc(0, 0), Phase::Inside), Budget::default());
            assert_eq!(s.unknown, BitSet::from([0]));
            assert_eq!(s.cutoffs, 1);
            assert_eq!(meter.remaining(), 0);
        }
    })
}

mod b2;
mod b3;
mod b4;

// The first instruction on the normal successor distinguishes the
// two finishes even if that successor leads to a FalseUnwind loop.
fn exit_cuts(f: &BodyFacts, at: Location, normal: Location, can_fail: bool) {
    let next = Hit(normal, Phase::After);
    for budget in [Budget::default(), Budget { nodes: 1000, labels: 1000 }] {
        let point = point_at(f, at);
        expect(&solve(f, &point, &Hit(at, Phase::Inside), budget), vec![vec![]], vec![]);
        let reaches = solve(f, &point, &next, budget);
        if can_fail {
            mixed(&reaches);
        } else {
            expect(&reaches, vec![vec![]], vec![]);
        }
        // Selecting AfterNormal excludes the failure, even when At
        // has a path that finishes before reaching the next block.
        expect(&solve(f, &after_call(f, at), &next, budget), vec![vec![]], vec![]);
    }
}

#[test]
fn b5_assert_cuts() {
    // Both assertions have normal and failure continuations in NLL MIR.
    for name in ["checked_index", "safe_index"] {
        fixture("", name, |f, _| exit_cuts(f, loc(0, 7), loc(1, 0), true));
    }
}

#[test]
fn b6_unwind_cuts() {
    // Explicit drop(move _5) -> [return: bb2, unwind: bb7].
    fixture("inline_exit_nested_body", "outer::inner", |f, _| {
        exit_cuts(f, loc(1, 5), loc(2, 0), true);
    });
}

#[test]
fn b7_drop_cuts() {
    // Implicit drop(_1) -> [return: bb3, unwind: bb5]. No loop
    // or other terminator between the drop and the return.
    fixture("", "takes", |f, _| exit_cuts(f, loc(2, 3), loc(3, 0), true));
}

#[test]
fn carbon_aliases() {
    use crate::facts::body;
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rustviz-lib/tests/fixtures/text_claims/fam1_alias.rs");
    let mut checked = 0;
    compile(path, |tcx, f| {
        let i = match f.func.as_str() {
            "pending" => 7,
            "dynamic" => 19,
            "captured" | "future" => 10,
            _ => return,
        };
        let bwf = crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local());
        let cache = crate::expr_visitor_utils::BindingNameCache::new();
        let mut real = body::body_facts(tcx, bwf, f.func.clone(), &cache);
        real.cfgs = freeze(tcx, &bwf.body);
        let at = loc(0,i);
        let ids = real.loans_rooted_at(&PlaceId::local(Local::from_usize(2)));
        assert!(ids.contains(&0));
        assert_eq!(real.loan_live_after(0, at.successor_within_block()), Some(true));
        let d = point_at(&real, at);
        let t = &real.loan_origin(0).unwrap().trace;
        assert!(t.uses.iter().filter(|(p,_)| p.block.index() >= 9).any(|(_, hs)| hs.iter().any(|&h| {
            let s = real.holder_uses_loan_after(0, h, &d).unwrap();
            !s.yes.is_empty() || !s.maybe.is_empty()
        })), "{} {t:?}", f.func);
        checked += 1;
    });
    assert_eq!(checked, 4);
}
