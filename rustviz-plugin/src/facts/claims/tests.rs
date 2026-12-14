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

fn loc(bb: usize, i: usize) -> Location {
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
fn fixture(path: &str, name: &str, mut check: impl FnMut(&BodyFacts, &Accesses) + Send) {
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
#[derive(Default)]
struct Access {
    stores: BTreeSet<(Local, Vec<usize>)>,
    fields: BTreeSet<(Local, Vec<usize>)>,
    call: bool,
    reads: BTreeSet<Local>,
    write: Option<Local>,
    outputs: BTreeSet<Local>,
    dead: Option<Local>,
    address: Option<Local>,
}
type Accesses = BTreeMap<Location, Access>;
impl<'tcx> Visitor<'tcx> for Access {
    fn visit_place(&mut self, p: &mir::Place<'tcx>, cx: PlaceContext, at: Location) {
        if matches!(cx, PlaceContext::MutatingUse(mir::visit::MutatingUseContext::AsmOutput)) {
            self.outputs.extend(p.as_local());
        }
        if cx.is_use() && !cx.is_drop() {
            let fields: Option<Vec<_>> = p
                .projection
                .iter()
                .map(|e| match e {
                    mir::ProjectionElem::Field(f, _) => Some(f.index()),
                    _ => None,
                })
                .collect();
            if let Some(path) = fields {
                let set = if cx.is_place_assignment() { &mut self.stores } else { &mut self.fields };
                set.insert((p.local, path));
            }
        }
        self.super_place(p, cx, at)
    }
    fn visit_local(&mut self, l: Local, cx: PlaceContext, _: Location) {
        if cx.is_use() && !cx.is_place_assignment() && !cx.is_drop() {
            self.reads.insert(l);
        }
    }
}
fn accesses(body: &mir::Body<'_>) -> Accesses {
    let mut map = Accesses::new();
    for (bb, b) in body.basic_blocks.iter_enumerated() {
        for (i, s) in b.statements.iter().enumerate() {
            let at = loc(bb.index(), i);
            let e = map.entry(at).or_default();
            match &s.kind {
                St::Assign(a) => {
                    e.visit_statement(s, at);
                    e.write = a.0.as_local();
                    if let mir::Rvalue::Ref(_, _, p) = a.1 {
                        e.address = p.as_local()
                    }
                }
                St::StorageDead(l) | St::StorageLive(l) => e.dead = Some(*l),
                St::SetDiscriminant { place, .. } => e.dead = place.as_local(),
                St::Intrinsic(_) => e.visit_statement(s, at),
                _ => {}
            }
        }
        let at = body.terminator_loc(bb);
        let e = map.entry(at).or_default();
        e.visit_terminator(b.terminator(), at);
        e.call = matches!(b.terminator().kind, Term::InlineAsm { .. });
        if let Term::Call { destination, .. } = b.terminator().kind {
            e.call = true;
            e.write = destination.as_local()
        }
    }
    map
}
/// Does this local have another MIR read before replacement or storage
/// death? Also track direct holders of &local (C2205). No transitive
/// alias, drop glue, or loan-liveness claims.
struct Used<'a>(&'a Accesses, Local);
impl Monitor for Used<'_> {
    type S = (BTreeSet<Local>, Option<(Location, bool)>);
    fn needs_via(&self, s: &Self::S) -> bool {
        s.1.is_some()
    }
    fn init(&self) -> Self::S {
        (BTreeSet::new(), None)
    }
    fn step(&self, cut: Cut, via: Option<(Location, BranchValue)>, ph: Phase, s: &Self::S) -> Step<Self::S> {
        let Cut::At(at) = cut else {
            return Step::Continue(s.clone());
        };
        let mut aliases = s.0.clone();
        // Call destinations are written only on the return edge.
        if let Some((prev, active)) = s.1 {
            if matches!(via, Some((_, Normal | Asm(_)))) {
                let a = &self.0[&prev];
                for l in a.write.into_iter().chain(a.outputs.iter().copied()) {
                    if active && l == self.1 {
                        return Step::No;
                    }
                    aliases.remove(&l);
                }
            }
        }
        let e = &self.0[&at];
        if ph == Phase::After && (e.reads.contains(&self.1) || !e.reads.is_disjoint(&aliases)) {
            return Step::Yes;
        }
        if e.call {
            return Step::Continue((
                aliases,
                (e.write.is_some() || !e.outputs.is_empty()).then_some((at, ph != Phase::Before)),
            ));
        }
        if let Some(l) = e.write.or(e.dead) {
            if l == self.1 && ph != Phase::Before {
                return Step::No;
            }
            aliases.remove(&l);
            if e.address == Some(self.1) {
                aliases.insert(l);
            }
        }
        Step::Continue((aliases, None))
    }
    fn at_end(&self, _: &Self::S) -> bool {
        false
    }
}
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
            545,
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
        ("stored_borrow_sharers_974", "main", 4771, loc(31, 16), 103, vec![vec![]], vec![]),
        (
            "move_in_diverging_arm_reborrow_1537",
            "main",
            22,
            loc(1, 5),
            2,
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
        expect(&s, vec![vec![edge(2, 4, Case(0))]], vec![vec![edge(2, 4, Otherwise)], vec![]]);
        assert_eq!(s.atoms[2].obs, 1);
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
        let s = solve(f, &point_at(f, loc(5, 0)), &Hit(loc(10, 0), Phase::After), Budget::default());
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
        expect(&s, vec![vec![]], vec![]);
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
                (MarkRef::DotOutput(second), Cut::AfterNormal(loc(5, 2))),
            ] {
                assert_eq!(witness(&model, mark).1, MarkWitness::Point(cut));
            }
            let stroke = MarkRef::Stroke { lane: LaneId(u32::MAX), from: first, to: second };
            assert_eq!(witness(&model, stroke).1, MarkWitness::Union(vec![]));
            assert_eq!(
                endpoint_span(&model, first, second),
                MarkWitness::Span { from: vec![Cut::AfterNormal(loc(1, 6))], to: vec![Cut::Before(loc(5, 2))] }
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
