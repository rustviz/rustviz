//! Revisit the original MIR. Build the expected identities before asking
//! for the inventory. No plan, witnesses, names, spans or labels from SVG.
use super::*;
use mir::{Rvalue, StatementKind as Stmt, TerminatorKind as Term};
use serde_json::{json, Value as Json};

#[path = "drops.rs"]
mod drops;
#[path = "loans.rs"]
mod loans;
#[path = "operands.rs"]
mod operands;

type Counts = BTreeMap<&'static str, usize>;

fn kind(id: StepId) -> &'static str {
    match id {
        Entry(_) => "entry",
        Access(_) => "access",
        Field(..) => "field",
        Scope(..) => "scope",
        OffGraph(..) => "off_graph",
        Issue(_) => "issue",
        End(_) => "end",
        Drop(_) => "drop",
        Cleanup(_) => "cleanup",
        Member(_) => "member",
        FieldEnd(_) => "field_end",
        Saved(_) => "saved",
    }
}

#[derive(Default)]
struct Expected {
    keys: BTreeSet<StepId>,
    detail: Counts,
    fields: BTreeMap<Slot, BTreeSet<Slot>>,
    parents: BTreeMap<(Point, Slot), StepId>,
    drops: BTreeSet<Point>,
}

impl Expected {
    fn expect(&mut self, id: StepId) {
        assert!(self.keys.insert(id), "duplicate expected {id:?}");
    }

    fn note(&mut self, key: &'static str, n: usize) {
        *self.detail.entry(key).or_default() += n;
    }

    fn compare(self, t: &Table, exhaustive: bool) -> Json {
        let mut expected = Counts::new();
        for &id in &self.keys {
            *expected.entry(kind(id)).or_default() += 1;
        }
        let steps = t.inventory();
        let got: Vec<_> = steps.iter().collect();
        let mut actual = Counts::new();
        for &id in &got {
            *actual.entry(kind(id)).or_default() += 1;
            if let Scope(at, slot) = id {
                assert_eq!(steps.scope_owner(at, slot), self.parents.get(&(at, slot)).copied());
            }
        }
        if !self.keys.iter().copied().eq(got.iter().copied()) {
            let mut diff = vec![];
            for id in self.keys.symmetric_difference(&got.iter().copied().collect()) {
                diff.push((*id, self.keys.contains(id)));
                if let Entry(s) = *id {
                    let v = &t.vars[s];
                    eprintln!(
                        "{s}: {:?} {} storage={:?} captured={:?} base={:?} written={:?}",
                        v.key,
                        v.label,
                        v.storage,
                        v.captured,
                        t.vars[v.root()].storage,
                        v.written
                    );
                }
            }
            return json!({"def": t.def.index.as_u32(),"name":t.name,"expected":expected,"actual":actual,
                "faults":{},"detail":self.detail,"diff":diff});
        }
        assert_eq!(expected, actual, "counts in {}", t.name);
        assert!(self.keys.iter().copied().eq(got.iter().copied()), "wrong identity in {}", t.name);
        let mut cleanup = BTreeSet::new();
        for at in self.drops {
            for (i, c) in steps.drop_sites(at) {
                assert!(cleanup.insert(i));
                assert!(std::ptr::eq(c, &t.cleanup[i]));
                assert_eq!(c.at, at);
            }
        }
        assert_eq!(cleanup.len(), t.cleanup.len());

        // Always check all keys together. On a corpus run also tamper
        // with every nonempty kind of every body. Small controls exercise
        // each individual deletion, repetition and substitution.
        assert_eq!(steps.check(self.keys.iter().rev().copied()), Ok(()));
        let mut faults = Counts::new();
        for (i, &id) in got.iter().enumerate() {
            if !exhaustive && faults.contains_key(kind(id)) {
                continue;
            }
            let others = || got[..i].iter().chain(&got[i + 1..]).copied();
            assert_eq!(steps.check(others()), Err(Mismatch::Missing(id)));
            assert_eq!(steps.check(got.iter().copied().chain([id])), Err(Mismatch::Doubled(id)));
            if got.len() > 1 {
                let other = got[(i + 1) % got.len()];
                assert_eq!(steps.check(others().chain([other])), Err(Mismatch::Doubled(other)));
                *faults.entry("same_size").or_default() += 1;
            }
            *faults.entry(kind(id)).or_default() += 1;
        }
        json!({"def": t.def.index.as_u32(), "name": t.name, "expected":expected, "actual":actual, "faults":faults, "detail":self.detail})
    }
}

fn audit(tcx: TyCtxt<'_>, exhaustive: bool) -> Vec<Json> {
    let mut records = Vec::new();
    let mut owners = BTreeSet::new();
    for def in tcx.hir_body_owners() {
        if !session::has_body(tcx, def) || !session::captured(def) {
            continue;
        }
        assert!(owners.insert(def.local_def_index.as_u32()));
        let raw = session::facts(tcx, def);
        let t = read(tcx, def);
        let mut e = Expected::default();
        let mut fields = BTreeSet::new();
        if tcx.is_closure_like(t.def) {
            for info in &raw.body.var_debug_info {
                if let mir::VarDebugInfoContents::Place(p) = info.value {
                    if p.local.index() == 1 {
                        if let Some(f) = p.projection.iter().find_map(|x| {
                            if let mir::ProjectionElem::Field(f, _) = x {
                                Some(f.index())
                            } else {
                                None
                            }
                        }) {
                            fields.insert(f);
                        }
                    }
                }
            }
            let raw_count = tcx.closure_captures(def).len();
            e.note("upvars", raw_count);
            e.note("unnamed_upvars", (0..raw_count).filter(|f| !fields.contains(f)).count());
        }
        operands::read_mir(tcx, &raw.body, &t, &mut e);
        loans::lifetimes(tcx, raw, &t, &mut e);
        drops::destruction(tcx, &raw.body, &t, &mut e);
        records.push(e.compare(&t, exhaustive));
    }
    assert_eq!(records.len(), inventory::owners(tcx).len());
    records
}

// Use the production driver's metadata-only mode. Asking rustc for
// codegen can request layout even where borrow checking needs none.
fn compile(path: &str, exhaustive: bool) -> Vec<Json> {
    struct Run {
        exhaustive: bool,
        records: Option<Vec<Json>>,
    }
    impl rustc_driver::Callbacks for Run {
        fn config(&mut self, cfg: &mut rustc_interface::Config) {
            cfg.override_queries = Some(session::install::<false>);
        }
        fn after_analysis<'tcx>(
            &mut self,
            _: &rustc_interface::interface::Compiler,
            tcx: TyCtxt<'tcx>,
        ) -> rustc_driver::Compilation {
            let _session = session::SessionGuard;
            self.records = Some(audit(tcx, self.exhaustive));
            rustc_driver::Compilation::Stop
        }
    }
    let sysroot = std::process::Command::new("rustc").args(["--print", "sysroot"]).output().unwrap();
    assert!(sysroot.status.success());
    let args = [
        "rustc",
        path,
        "--crate-type=lib",
        "--emit=metadata",
        "--sysroot",
        std::str::from_utf8(&sysroot.stdout).unwrap().trim(),
        "--edition=2024",
        "-Awarnings",
        "-Zidentify-regions",
        "-Zmir-opt-level=0",
        "-Zmaximal-hir-to-mir-coverage",
    ]
    .map(str::to_string);
    let mut run = Run { exhaustive, records: None };
    rustc_driver::run_compiler(&args, &mut run);
    run.records.expect("borrow checking completed")
}

#[test]
fn inventory_agrees_with_mir() {
    let external = std::env::var("RV_STEP_SOURCE").ok();
    let source = external
        .as_deref()
        .unwrap_or(concat!(env!("CARGO_MANIFEST_DIR"), "/../core.artifacts/step-inventory/controls/steps.rs"));
    let exhaustive = external.is_none() || std::env::var_os("RV_STEP_EXHAUSTIVE").is_some();
    let records = compile(source, exhaustive);
    if external.is_none() {
        assert!(!records.is_empty());
    } else {
        println!("RV_STEPS {}", json!(records));
    }
    let failed: Vec<_> = records.iter().filter(|r| r.get("diff").is_some()).collect();
    assert!(failed.is_empty(), "{failed:?}");
}
