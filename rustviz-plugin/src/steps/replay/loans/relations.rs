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
use std::collections::{BTreeMap, BTreeSet};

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

pub(super) fn origins<'tcx>(
    w: &Walk<'_, 'tcx>,
    tcx: ty::TyCtxt<'tcx>,
    raw: &PoloniusInput,
    regions: &Regions,
) -> Check<BTreeMap<Local, BTreeSet<usize>>> {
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
    let mut reach = vec![BTreeSet::new(); graph.num_sccs()];
    for &(r, loan, _) in &raw.loan_issued_at {
        let i = component(r.as_usize())?.as_usize();
        reach[i].insert(loan.as_usize());
    }
    // all_sccs is in dependency order, with successors first.
    for a in graph.all_sccs().collect::<Vec<_>>().into_iter().rev() {
        let roots = reach[a.as_usize()].clone();
        for &b in graph.successors(a) {
            reach[b.as_usize()].extend(roots.iter().copied());
        }
    }
    for &r in &raw.universal_region {
        if !reach[component(r.as_usize())?.as_usize()].is_empty() {
            return Err(bad(0, "loan reaches a universal region"));
        }
    }
    // Account for every use position, including the lifetimes of
    // containers and the private boxes in the expansion. A direct
    // pointer has already proved its outer region and supplier.
    let mut actual = BTreeSet::new();
    for (l, d) in w.facts.body.local_decls.iter_enumerated() {
        tcx.for_each_free_region(&d.ty, |r| {
            if let ty::ReVar(v) = r.kind() {
                actual.insert((l, v.as_usize()));
            }
        });
    }
    if actual != regions.locals {
        return Err(bad(0, "use lifetime inventory"));
    }
    let inner = super::pointer_arguments::transfers(w, tcx, raw)?;
    for (&l, &r) in &inner {
        let expected = w.temporaries.addresses.locals[&l]
            .and_then(|source| w.carriers.get(&source))
            .into_iter()
            .flat_map(|pointer| pointer.trail.iter().copied())
            .collect::<BTreeSet<_>>();
        if !actual.contains(&(l, r)) || reach[component(r)?.as_usize()] != expected {
            return Err(bad(w.carriers[&l].first - 1, "inner address loans"));
        }
    }
    let mut result = BTreeMap::<Local, BTreeSet<usize>>::new();
    for (l, r) in actual {
        if inner.get(&l) == Some(&r)
            || w.formats.private.contains_key(&l)
            || w.carriers.get(&l).is_some_and(|c| c.region == r)
        {
            continue;
        }
        let issues = &reach[component(r)?.as_usize()];
        if !issues.is_empty() {
            result.entry(l).or_default().extend(issues);
        }
    }
    for (&local, c) in &w.carriers {
        let actual = &reach[component(c.region)?.as_usize()];
        let supplier = c.trail.iter().rev().find_map(|k| w.issued.get(k));
        let expected = match &c.origin {
            Some(Origin::Issue(k)) => Some(k),
            Some(Origin::Parameter(_) | Origin::Literal) | None => None,
        };
        let address: BTreeSet<_> = c.trail.iter().copied().collect();
        // A view of a list of references has a second route from
        // each element to its outer lifetime via the Deref call.
        // Each extra dependency must already be required by this
        // local's interior and by the actual input's interior.
        let redundant = |issue: &usize| {
            w.temporaries
                .views
                .private
                .get(&local)
                .is_some_and(|input| {
                    [input, &local]
                        .iter()
                        .all(|l| result.get(*l).is_some_and(|set| set.contains(issue)))
                })
        };
        if supplier != expected
            || address.len() != c.trail.len()
            || !address.is_subset(actual)
            || !actual.difference(&address).all(redundant)
        {
            return Err(bad(c.first, "unrelated loan"));
        }
    }
    for &(_, r) in &raw.drop_of_var_derefs_origin {
        if !reach[component(r.as_usize())?.as_usize()].is_empty() {
            return Err(bad(0, "destruction requires a loan"));
        }
    }
    Ok(result)
}

#[test]
fn every_carrier_use_and_every_edge_on_the_path_matters() {
    use super::{prove, Error, Machine};
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("10/copies", |tcx, file| {
        for name in ["siblings", "separate"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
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
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("10/inputs", |tcx, file| {
        for name in ["incoming", "literals"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut raw = m.facts.input_facts.as_deref().unwrap().clone();
            let mut h = m.trace().unwrap();
            let proof = prove(&m, &raw, &mut h).unwrap();
            let path = &proof.flows[&m.outline.vars[0].local.index()];
            raw.subset_base
                .retain(|&(a, b, _)| (a.as_usize(), b.as_usize()) != (path[0], path[1]));
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            assert!(matches!(prove(&m, &raw, &mut h), Err(Error::Loan { .. })));
        }
    });
}
