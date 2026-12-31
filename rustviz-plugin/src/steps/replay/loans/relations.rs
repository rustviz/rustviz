//! Compare the input relations with the MIR and with the actual
//! outlives graph used by the default borrow checker.
use super::{bad, Check, Origin, PoloniusInput, Regions, Walk};
use rustc_borrowck::consumers::PoloniusLocationTable;
use rustc_middle::{
    mir::{
        self,
        visit::{MutatingUseContext, NonUseContext, PlaceContext, Visitor},
        Local, Location,
    },
    ty,
};
use std::collections::BTreeSet;

type Accesses = BTreeSet<(Local, Location)>;

#[derive(Default)]
struct Census {
    uses: Accesses,
    defs: Accesses,
    drops: Accesses,
}

impl<'tcx> Visitor<'tcx> for Census {
    fn visit_local(&mut self, local: Local, context: PlaceContext, loc: Location) {
        // On this language these are the cases of borrowck's def_use.
        // In particular a type ascription uses the value despite its
        // NonUse label. Debug information has no such effect.
        let relation = match context {
            c if c.is_storage_marker() || c.is_place_assignment() => &mut self.defs,
            PlaceContext::MutatingUse(MutatingUseContext::Drop) => &mut self.drops,
            PlaceContext::NonUse(NonUseContext::AscribeUserTy(_)) => &mut self.uses,
            c if c.is_use() => &mut self.uses,
            _ => return,
        };
        relation.insert((local, loc));
    }
}

pub(super) fn locations(
    w: &Walk<'_, '_>,
    raw: &PoloniusInput,
    table: &PoloniusLocationTable,
) -> Check<()> {
    let mut accesses = Census::default();
    accesses.visit_body(&w.facts.body);
    let points = |s: Accesses| {
        s.into_iter()
            .map(|(l, p)| (l, table.mid_index(p)))
            .collect::<BTreeSet<_>>()
    };
    if points(accesses.uses) != raw.var_used_at.iter().copied().collect()
        || points(accesses.defs) != raw.var_defined_at.iter().copied().collect()
        || points(accesses.drops) != raw.var_dropped_at.iter().copied().collect()
    {
        return Err(bad(0, "MIR accesses"));
    }

    // In the compiler's CFG every location has two points. One step
    // takes Start to Mid. Its normal successor starts at the next Start.
    let edges: BTreeSet<_> = raw.cfg_edge.iter().copied().collect();
    if w.path.first() != Some(&Location::START) {
        return Err(bad(0, "path entry"));
    }
    for (i, &loc) in w.path.iter().enumerate() {
        let mid = table.mid_index(loc);
        if !edges.contains(&(table.start_index(loc), mid)) {
            return Err(bad(i, "missing primary effect"));
        }
        if let Some(&next) = w.path.get(i + 1) {
            if !edges.contains(&(mid, table.start_index(next)))
                || w.facts.body[next.block].is_cleanup
            {
                return Err(bad(i, "not a normal edge"));
            }
        } else if w.facts.body.terminator_loc(loc.block) != loc
            || !matches!(
                w.facts.body[loc.block].terminator().kind,
                mir::TerminatorKind::Return
            )
        {
            return Err(bad(i, "path exit"));
        }
    }
    Ok(())
}

// For an ordinary reference we need only distinguish one particular
// issue from zero or several. The graph itself can have joins.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Roots {
    None,
    One(usize),
    Several,
}

impl Roots {
    fn add(&mut self, other: Self) {
        if *self == Roots::None {
            *self = other;
        } else if other != Roots::None && *self != other {
            *self = Roots::Several;
        }
    }
}

pub(super) fn origins(w: &Walk<'_, '_>, raw: &PoloniusInput, regions: &Regions) -> Check<()> {
    let graph = w.facts.region_inference_context.constraint_sccs();
    let component = |r| {
        graph
            .scc_indices()
            .get(ty::RegionVid::from_usize(r))
            .copied()
            .ok_or(bad(0, "unknown region"))
    };
    // The positive paths from the input must also be present in
    // rustc's graph, up to mutual outlives within each component.
    for (&from, targets) in &regions.edges {
        let a = component(from)?;
        for &to in targets {
            let b = component(to)?;
            if a != b && !graph.successors(a).contains(&b) {
                return Err(bad(0, "foreign constraint"));
            }
        }
    }

    // Propagate over *all* compiler edges, including those not
    // needed to witness a copy. A path from any unrelated issue
    // could make a future use revive a second, unreported loan.
    let mut reach = vec![Roots::None; graph.num_sccs()];
    for &(r, loan, _) in &raw.loan_issued_at {
        let i = component(r.as_usize())?.as_usize();
        reach[i].add(Roots::One(w.issued[&loan.as_usize()]));
    }
    // all_sccs is in dependency order, with successors first.
    for a in graph.all_sccs().collect::<Vec<_>>().into_iter().rev() {
        let roots = reach[a.as_usize()];
        for &b in graph.successors(a) {
            reach[b.as_usize()].add(roots);
        }
    }
    for c in w.carriers.values() {
        let expected = match c.origin {
            Origin::Issue(k) => Roots::One(k),
            Origin::Parameter(_) | Origin::Literal => Roots::None,
        };
        if reach[component(c.region)?.as_usize()] != expected {
            return Err(bad(c.first, "unrelated loan"));
        }
    }
    for &r in &raw.universal_region {
        if reach[component(r.as_usize())?.as_usize()] != Roots::None {
            return Err(bad(0, "loan reaches a universal region"));
        }
    }
    Ok(())
}

#[test]
fn every_carrier_use_and_every_edge_on_the_path_matters() {
    use super::{prove, Error, Machine};
    use crate::steps::{compiler_test::with_compiler, file::File, lowered};
    with_compiler("10/copies", |tcx| {
        let file = File::select(tcx, None).unwrap();
        for name in ["siblings", "separate"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut m = Machine::from_compiler(tcx, &file, def, &chain.arithmetic).unwrap();
            let mut h = m.trace().unwrap();
            let raw = m.facts.input_facts.as_deref().unwrap();
            let mut damaged = raw.clone();
            let local = |name| {
                m.outline
                    .vars
                    .iter()
                    .find(|v| v.name == name)
                    .unwrap()
                    .local
            };
            if name == "siblings" {
                // Removing q's uses leaves the loan live through s.
                let q = local("q");
                damaged.var_used_at.retain(|&(l, _)| l != q);
                assert!(matches!(
                    prove(&m, &damaged, &mut h),
                    Err(Error::Loan {
                        reason: "MIR accesses",
                        ..
                    })
                ));
            } else {
                // a is used entirely within s's lifetime. The false
                // dependency matters only if we add a later use of a.
                let region = |name| {
                    raw.use_of_var_derefs_origin
                        .iter()
                        .find(|&&(l, _)| l == local(name))
                        .unwrap()
                        .1
                };
                let point = raw.loan_issued_at[1].2;
                damaged.subset_base.push((region("s"), region("a"), point));
                assert!(matches!(
                    prove(&m, &damaged, &mut h),
                    Err(Error::Loan {
                        reason: "foreign constraint",
                        ..
                    })
                ));
            }
            let i = m
                .path
                .iter()
                .position(|l| {
                    m.body[l.block]
                        .statements
                        .get(l.statement_index)
                        .is_some_and(|s| matches!(s.kind, mir::StatementKind::StorageDead(_)))
                })
                .unwrap();
            m.path.swap(i, i + 1);
            assert!(matches!(
                prove(&m, raw, &mut h),
                Err(Error::Loan {
                    reason: "not a normal edge",
                    ..
                })
            ));
        }
    });
}

#[test]
fn a_literal_and_a_parameter_need_evidence_at_the_first_local() {
    use super::{prove, Error, Machine};
    use crate::steps::{compiler_test::with_compiler, file::File, lowered};
    with_compiler("10/inputs", |tcx| {
        let file = File::select(tcx, None).unwrap();
        for name in ["incoming", "literals"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut m = Machine::from_compiler(tcx, &file, def, &chain.arithmetic).unwrap();
            let mut raw = m.facts.input_facts.as_deref().unwrap().clone();
            let mut h = m.trace().unwrap();
            let proof = prove(&m, &raw, &mut h).unwrap();
            let path = &proof.flows[&m.outline.vars[0].local.index()];
            raw.subset_base
                .retain(|&(a, b, _)| (a.as_usize(), b.as_usize()) != (path[0], path[1]));
            let mut m = Machine::from_compiler(tcx, &file, def, &chain.arithmetic).unwrap();
            let mut h = m.trace().unwrap();
            assert!(matches!(prove(&m, &raw, &mut h), Err(Error::Loan { .. })));
        }
    });
}
