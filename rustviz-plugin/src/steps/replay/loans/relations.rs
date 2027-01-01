//! Compare the input relations with the MIR and with the actual
//! outlives graph used by the default borrow checker.
use super::{bad, Check, PoloniusInput, Regions, Walk};
use crate::steps::history::{Origin, Results};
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
) -> Check<Live> {
    let mut accesses = Census::default();
    accesses.visit_body(&w.facts.body);
    let points = |s: &Accesses| {
        s.iter()
            .copied()
            .map(|(l, p)| (l, table.mid_index(p)))
            .collect::<BTreeSet<_>>()
    };
    if points(&accesses.uses) != raw.var_used_at.iter().copied().collect()
        || points(&accesses.defs) != raw.var_defined_at.iter().copied().collect()
        || points(&accesses.drops) != raw.var_dropped_at.iter().copied().collect()
    {
        return Err(bad(0, "MIR accesses"));
    }

    // In the compiler's CFG every location has two points. One step
    // takes Start to Mid. Its normal successor starts at the next Start.
    // Check the entire relation. A missing imaginary edge could
    // change liveness at a candidate on an ordinary walk.
    let body = &w.facts.body;
    let mut expected = Vec::new();
    let mut twins = BTreeMap::new();
    let mut next = BTreeMap::new();
    let mut back = BTreeMap::<Location, Vec<Location>>::new();
    for (bb, block) in body.basic_blocks.iter_enumerated() {
        // lowered::flow has required an identical first assignment
        // (operands, destination and SourceInfo) on both edges of
        // every replacement. Keep both in the liveness equations.
        if let mir::TerminatorKind::Drop {
            replace: true,
            target,
            unwind: mir::UnwindAction::Cleanup(other),
            ..
        } = block.terminator().kind
        {
            twins.insert(other.start_location(), target.start_location());
        }
        // The matched scalar's PlaceMention and the immediately
        // following SwitchInt use one written pointer token. The
        // former does not copy the value. Keep both in liveness.
        if let mir::TerminatorKind::SwitchInt {
            discr: mir::Operand::Copy(p),
            ..
        } = block.terminator().kind
        {
            if !p.projection.is_empty() {
                let before = block
                    .statements
                    .len()
                    .checked_sub(1)
                    .ok_or(bad(0, "missing mention"))?;
                if !matches!(&block.statements[before].kind,
                    mir::StatementKind::PlaceMention(q) if **q == p)
                {
                    return Err(bad(0, "wrong test place"));
                }
                twins.insert(
                    Location {
                        block: bb,
                        statement_index: before,
                    },
                    body.terminator_loc(bb),
                );
            }
        }
        for statement_index in 0..=block.statements.len() {
            let loc = Location {
                block: bb,
                statement_index,
            };
            expected.push((table.start_index(loc), table.mid_index(loc)));
            let successors: Vec<_> = if statement_index == block.statements.len() {
                block
                    .terminator()
                    .successors()
                    .map(|b| b.start_location())
                    .collect()
            } else {
                vec![loc.successor_within_block()]
            };
            for &p in &successors {
                expected.push((table.mid_index(loc), table.start_index(p)));
                back.entry(p).or_default().push(loc);
            }
            next.insert(loc, successors);
        }
    }
    let mut actual = raw.cfg_edge.clone();
    expected.sort_unstable();
    actual.sort_unstable();
    if actual != expected {
        return Err(bad(0, "MIR successors"));
    }
    if w.path.first() != Some(&Location::START) {
        return Err(bad(0, "path entry"));
    }
    for (i, &loc) in w.path.iter().enumerate() {
        if let Some(&to) = w.path.get(i + 1) {
            if !next.get(&loc).is_some_and(|edges| edges.contains(&to)) || body[to.block].is_cleanup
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
    // Both questions stop at definitions. Whether the value can
    // be taken uses only accesses needing the value. Region liveness
    // additionally counts PlaceMention of the local. A projected
    // place would still have to compute its base.
    let mut reads = vec![];
    let mut mentions = vec![];
    for &(l, loc) in &accesses.uses {
        if !body.local_decls[l].ty.is_ref()
            && !w
                .outline
                .named(l)
                .is_some_and(|s| !w.outline.vars[s].kind.inner_lifetimes().is_empty())
        {
            continue;
        }
        let here = body[loc.block].statements.get(loc.statement_index);
        if matches!(here.map(|s| &s.kind), Some(mir::StatementKind::PlaceMention(p)) if p.as_local()==Some(l))
        {
            mentions.push((l, loc));
        } else {
            reads.push((l, loc));
        }
    }
    let propagate = |mut pending: Vec<(Local, Location)>, needed: &mut Accesses| -> Check<()> {
        while let Some((l, loc)) = pending.pop() {
            if accesses.defs.contains(&(l, loc)) {
                if accesses.uses.contains(&(l, loc)) {
                    return Err(bad(0, "simultaneous definition and use"));
                }
            } else if needed.insert((l, loc)) {
                pending.extend(back.get(&loc).into_iter().flatten().map(|&p| (l, p)));
            }
        }
        Ok(())
    };
    let mut needed = Accesses::new();
    propagate(reads, &mut needed)?;
    let without_mentions = (!mentions.is_empty()).then(|| needed.clone());
    propagate(mentions, &mut needed)?;
    Ok(Live {
        twins,
        without_mentions,
        needed,
        uses: accesses.uses,
        next,
    })
}

#[derive(Default)]
pub(super) struct Live {
    twins: BTreeMap<Location, Location>,
    without_mentions: Option<Accesses>,
    needed: Accesses,
    uses: Accesses,
    next: BTreeMap<Location, Vec<Location>>,
}

impl Live {
    pub fn uses(&self, local: Local, at: Location) -> bool {
        self.uses.contains(&(local, at))
    }

    pub fn requires_value(&self, l: Local, at: Location) -> bool {
        self.without_mentions
            .as_ref()
            .unwrap_or(&self.needed)
            .contains(&(l, at))
    }

    // A carrier with one definition has one contiguous interval on
    // any ordinary walk. It can include a switch, even when there
    // isn't a single actual use on the rest of *this* walk.
    pub fn last(&self, path: &[Location], local: Local, first: usize) -> Check<Option<usize>> {
        let mut end = first;
        for (i, &p) in path.iter().enumerate() {
            if self.needed.contains(&(local, p)) {
                if i != end {
                    return Err(bad(i, "broken reaching value"));
                }
                end += 1;
            }
        }
        Ok((end > first).then(|| end - 1))
    }

    // A matched *p can use p at the switch itself. Only later
    // uses keep a carrier across dispatch.
    pub fn across(&self, local: Local, dispatch: Location) -> bool {
        self.next[&dispatch]
            .iter()
            .any(|&p| self.needed.contains(&(local, p)))
    }

    // Follow only edges along which the current carrier is
    // demanded. This cannot cross a definition.
    pub fn after(&self, local: Local, dispatch: Location) -> BTreeSet<Location> {
        let mut uses = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut pending = self.next[&dispatch].clone();
        while let Some(p) = pending.pop() {
            if seen.insert(p) && self.needed.contains(&(local, p)) {
                if self.uses.contains(&(local, p)) {
                    // Group paired uses only for identifying their tokens.
                    uses.insert(self.twins.get(&p).copied().unwrap_or(p));
                }
                pending.extend(&self.next[&p]);
            }
        }
        uses
    }
}

// A definition of l may live on a different normal path. Read
// every reference transfer in the body. A reborrow contributes
// its base's edges as well as its own BorrowIndex, if present.
// This graph has compiler *locals* as vertices. It cannot use the
// region graph to decide which ancestors we ought to find in it.
fn transfers(w: &Walk<'_, '_>) -> Check<BTreeMap<Local, BTreeSet<usize>>> {
    use mir::{Operand as O, Rvalue as R, StatementKind as S};
    let b = &w.facts.body;
    let mut users = BTreeMap::<Local, BTreeSet<Local>>::new();
    for block in b.basic_blocks.iter() {
        for stmt in &block.statements {
            let S::Assign(a) = &stmt.kind else { continue };
            let Some(dst) = a.0.as_local() else { continue };
            if !b.local_decls[dst].ty.is_ref() || w.formats.private.contains_key(&dst) {
                continue;
            }
            let source = match &a.1 {
                R::Use(O::Copy(p) | O::Move(p)) if p.projection.is_empty() => p.local,
                R::Ref(_, _, p)
                    if matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref]) =>
                {
                    p.local
                }
                _ => continue,
            };
            users.entry(source).or_default().insert(dst);
        }
        // Include instructions on other normal paths. A call sends
        // lifetime constraints from each selected *operand local* to
        // its own result, including temporaries without a local loan.
        let mir::TerminatorKind::Call {
            func: O::Constant(func),
            args,
            destination,
            ..
        } = &block.terminator().kind
        else {
            continue;
        };
        let Some(dst) = destination.as_local() else {
            continue;
        };
        if !b.local_decls[dst].ty.is_ref() || w.formats.private.contains_key(&dst) {
            continue;
        }
        let ty::FnDef(def, _) = *func.const_.ty().kind() else {
            return Err(bad(0, "indirect reference call"));
        };
        let selected: &[usize] = if let Some(local) = def.as_local() {
            &w.interfaces
                .get(&local.local_def_index.as_u32())
                .ok_or(bad(0, "no call interface"))?
                .selected
        } else {
            // The admitted library calls returning references are
            // String views, trim, Deref and Index. All use input zero.
            &[0]
        };
        for &n in selected {
            match &args.get(n).ok_or(bad(0, "missing contributor"))?.node {
                O::Constant(_) => (),
                O::Move(p) | O::Copy(p)
                    if p.projection.is_empty() && b.local_decls[p.local].ty.is_ref() =>
                {
                    users.entry(p.local).or_default().insert(dst);
                }
                _ => return Err(bad(0, "expected contributing pointer")),
            }
        }
    }
    let mut result = BTreeMap::<Local, BTreeSet<usize>>::new();
    for (index, data) in w.facts.borrow_set.location_map().values().enumerate() {
        let mut stack = vec![data.assigned_place().local];
        while let Some(l) = stack.pop() {
            if result.entry(l).or_default().insert(index) {
                if let Some(next) = users.get(&l) {
                    stack.extend(next);
                }
            }
        }
    }
    Ok(result)
}

pub(super) fn origins(
    w: &mut Walk<'_, '_>,
    raw: &PoloniusInput,
    regions: &Regions,
    results: &Results,
    returned: Option<usize>,
) -> Check<()> {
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
    let tcx = w.tcx;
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
    let all = transfers(w)?;
    let none = BTreeSet::new();
    // At a mutable return, all the reborrows on the path
    // from the parameter to _0 have its one promised lifetime.
    // Their common component also reaches the earlier carriers.
    // The instruction walk checks generation, kills and the full
    // set at every point. Older carriers have a prefix of the path.
    let outgoing = if let Some(k) = returned {
        let output = &w.carriers[&mir::RETURN_PLACE];
        let [r, promise] = w
            .evidence
            .promise
            .ok_or(bad(0, "missing mutable promise"))?;
        if promise == 0
            || output.region != r
            || output.origin != Some(Origin::Issue(k))
            || output.trail.iter().copied().collect::<BTreeSet<_>>() != w.reserved
        {
            return Err(bad(0, "wrong loans at the return place"));
        }
        Some((promise, component(promise)?, &output.trail))
    } else {
        None
    };
    for (&l, c) in &w.carriers {
        let actual = &reach[component(c.region)?.as_usize()];
        // Compare the public obligations. A mutable result also
        // carries each compiler reborrow of its one argument.
        let mut public = c.trail.iter().filter_map(|k| w.issued.get(k));
        let supplied = match &c.origin {
            Some(Origin::Issue(k)) => public.next_back() == Some(k),
            Some(Origin::Parameter(_) | Origin::Literal) | None => public.next().is_none(),
            Some(Origin::Result(_)) => {
                let required = c.issues(results);
                public.eq(required)
                    && c.trail
                        .iter()
                        .copied()
                        .eq(required.iter().flat_map(|issue| {
                            let forwarded = w
                                .evidence
                                .forwarded
                                .get(issue)
                                .into_iter()
                                .flatten()
                                .map(|v| v.index);
                            w.evidence
                                .issues
                                .get(issue)
                                .into_iter()
                                .map(|v| v.index)
                                .chain(forwarded)
                        }))
            }
        };
        let selected = c.trail.iter().copied().collect::<BTreeSet<_>>();
        if let Some((_, group, path)) = outgoing {
            if !supplied
                || selected.len() != c.trail.len()
                || selected != *all.get(&l).unwrap_or(&none)
                || !path.starts_with(&c.trail)
                || component(c.region)? != group
                || actual != &w.reserved
            {
                return Err(bad(c.first, "unrelated issue on return path"));
            }
            continue;
        }
        // Deref can also relate an element of a borrowed list to
        // the outer address. Both input and output must already
        // carry each extra loan at an interior position.
        let expected = all.get(&l).unwrap_or(&none);
        let redundant = |issue: &usize| {
            w.temporaries.views.private.get(&l).is_some_and(|input| {
                [*input, l]
                    .iter()
                    .all(|v| result.get(v).is_some_and(|set| set.contains(issue)))
            })
        };
        if !supplied
            || selected.len() != c.trail.len()
            || !selected.is_subset(expected)
            || !expected.is_subset(actual)
            || !actual.difference(expected).all(redundant)
        {
            return Err(bad(c.first, "unrelated loan"));
        }
        if expected != &selected {
            w.evidence.joint.insert(l.index(), expected.clone());
        }
    }
    // While 28 is the only admitted multiple installation, also
    // reconcile the old lowering witness against the general test.
    if let Some(pair) = w.pair {
        let map = w.facts.borrow_set.location_map();
        let mut both = BTreeSet::new();
        for p in &pair.issues {
            both.insert(map.get_full(p).ok_or(bad(0, "no arm reservation"))?.0);
        }
        // Recover the sequence from the actual installation points.
        // Equal lengths and membership would allow one local twice.
        let mut chain: Vec<_> = w
            .carriers
            .iter()
            .filter(|(l, _)| w.evidence.joint.contains_key(&l.index()))
            .map(|(&l, c)| (c.first, l))
            .collect();
        chain.sort_unstable();
        if both.len() != 2
            || map.len() != 2
            || w.reserved.len() != 1
            || !w.reserved.is_subset(&both)
            || chain
                .into_iter()
                .map(|(_, l)| l)
                .ne(pair.joint.iter().copied())
            || w.evidence.joint.values().any(|indices| indices != &both)
            || w.carriers
                .values()
                .any(|c| c.trail.iter().copied().ne(w.reserved.iter().copied()))
        {
            return Err(bad(0, "wrong arm reservations"));
        }
    } else if !w.evidence.joint.is_empty() {
        return Err(bad(0, "missing multiple installation"));
    }
    for &r in &raw.universal_region {
        let arrived = &reach[component(r.as_usize())?.as_usize()];
        if outgoing.is_some_and(|(u, _, _)| u == r.as_usize()) {
            if arrived != &w.reserved {
                return Err(bad(0, "missing returned loans"));
            }
        } else if !arrived.is_empty() {
            return Err(bad(0, "loan reaches a universal region"));
        }
    }
    for &(_, r) in &raw.drop_of_var_derefs_origin {
        if !reach[component(r.as_usize())?.as_usize()].is_empty() {
            return Err(bad(0, "destruction requires a loan"));
        }
    }
    w.interior = result;
    Ok(())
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
            let mut altered = raw.clone();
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
                altered.var_used_at.retain(|&(l, _)| l != q);
                assert!(matches!(
                    prove(&m, &altered, &mut h),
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
                altered.subset_base.push((region("s"), region("a"), point));
                assert!(matches!(
                    prove(&m, &altered, &mut h),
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
