//! Compare the input relations with the MIR and with the actual
//! outlives graph used by the default borrow checker.
use super::{bad, Check, PoloniusInput, Regions, Walk};
use crate::steps::history::{Action, History, Id, Input, Origin};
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
        } else if body.terminator_loc(loc.block) != loc
            || !match body[loc.block].terminator().kind {
                mir::TerminatorKind::Return => w.continuation.is_none(),
                mir::TerminatorKind::Goto { target }
                | mir::TerminatorKind::FalseEdge {
                    real_target: target,
                    ..
                } => {
                    Some(target) == w.continuation
                        && matches!(
                            body[target].terminator().kind,
                            mir::TerminatorKind::FalseUnwind { .. }
                        )
                }
                mir::TerminatorKind::SwitchInt { ref targets, .. } => {
                    w.continuation.is_some_and(|to| {
                        targets.all_targets().contains(&to)
                            && matches!(
                                body[to].terminator().kind,
                                mir::TerminatorKind::FalseUnwind { .. }
                            )
                    })
                }
                mir::TerminatorKind::FalseUnwind { real_target, .. } => {
                    Some(real_target) == w.continuation
                }
                _ => false,
            }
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
        if !body.local_decls[l].ty.is_ref() {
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
    // A use makes the incoming value live, even when the
    // instruction also defines the next value. A later use cannot
    // cross the definition. Apply the stop only on predecessors.
    let propagate = |mut pending: Vec<(Local, Location)>, needed: &mut Accesses| {
        while let Some((l, loc)) = pending.pop() {
            if needed.insert((l, loc)) {
                pending.extend(
                    back.get(&loc)
                        .into_iter()
                        .flatten()
                        .map(|&p| (l, p))
                        .filter(|key| !accesses.defs.contains(key)),
                );
            }
        }
    };
    let mut needed = Accesses::new();
    propagate(reads, &mut needed);
    let without_mentions = (!mentions.is_empty()).then(|| needed.clone());
    propagate(mentions, &mut needed);
    Ok(Live {
        twins,
        without_mentions,
        needed,
        uses: accesses.uses,
        defs: accesses.defs,
        next,
    })
}

#[derive(Default)]
pub(super) struct Live {
    twins: BTreeMap<Location, Location>,
    without_mentions: Option<Accesses>,
    needed: Accesses,
    uses: Accesses,
    defs: Accesses,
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

    pub fn needed(&self, l: Local, p: Location) -> bool {
        self.needed.contains(&(l, p))
    }

    // A mention can precede the installation that will eventually
    // supply this local. Check this interval separately. Its witnesses
    // must be lifetime-only uses and stop before that instruction.
    pub fn declared(
        &self,
        b: &mir::Body<'_>,
        path: &[Location],
        local: Local,
        stop: usize,
    ) -> Check<()> {
        let mut current = false;
        let mut begun = false;
        for (i, &loc) in path[..stop].iter().enumerate() {
            let live = self.needed(local, loc);
            if live && (!current || self.requires_value(local, loc)) {
                return Err(bad(i, "use before first installation"));
            }
            current = live;
            if matches!(b[loc.block].statements.get(loc.statement_index).map(|s|&s.kind),
                        Some(mir::StatementKind::StorageLive(l)) if *l==local)
            {
                if begun {
                    return Err(bad(i, "reopened reference"));
                }
                begun = true;
                current = true;
            }
        }
        if !begun {
            return Err(bad(stop, "reference declaration"));
        }
        Ok(())
    }

    // The supplied slice ends at the next definition or Return.
    // Its contiguous interval can include a dispatch even with no
    // actual use on the rest of this walk.
    pub fn last(&self, path: &[Location], local: Local, first: usize) -> Check<Option<usize>> {
        let mut end = first;
        for (i, &p) in path.iter().enumerate().skip(first) {
            if self.needed.contains(&(local, p)) {
                if i != end {
                    return Err(bad(i, "broken reaching value"));
                }
                end += 1;
            }
            // A later visit can reuse this very MIR temporary.
            // Include reads on the defining instruction itself.
            if self.defs.contains(&(local, p)) {
                break;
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
                if !self.defs.contains(&(local, p)) {
                    pending.extend(&self.next[&p]);
                }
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
pub(super) fn transfers(w: &Walk<'_, '_>) -> Check<BTreeMap<Local, BTreeSet<usize>>> {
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

// The call identifies the value, but a move of a name starts a
// new operand with adjustments of its own. Work back through the
// actual receipts and contributing positions on this visit. A
// different copy of the same value cannot supply a private link.
fn operands(h: &History, first: Id) -> Check<BTreeSet<Id>> {
    use Action::*;
    let mut seen = BTreeSet::new();
    let mut pending = vec![first];
    while let Some(k) = pending.pop() {
        if !seen.insert(k) {
            continue;
        }
        let mut follow = |input: &Input| match *input.address(&h.events) {
            Input::Constant => Ok(()),
            Input::From(id) if id < k => {
                pending.push(id);
                Ok(())
            }
            _ => Err(bad(k, "late result operand")),
        };
        match &h
            .events
            .get(k)
            .ok_or(bad(k, "missing result operand"))?
            .action
        {
            Call { args, requires, .. } => {
                for r in requires {
                    follow(
                        args.get(r.position)
                            .ok_or(bad(k, "missing result argument"))?,
                    )?;
                }
            }
            Borrow { access, .. } if !access.through => (),
            Read { receipt, .. } | Borrow { receipt, .. } if *receipt < k => {
                match &h.events[*receipt].action {
                    Enter { .. } => (),
                    Write { input, .. } => follow(input)?,
                    _ => return Err(bad(k, "missing result receipt")),
                }
            }
            _ => return Err(bad(k, "missing result operand")),
        }
    }
    Ok(seen)
}

pub(super) fn origins(
    w: &mut Walk<'_, '_>,
    raw: &PoloniusInput,
    regions: &Regions,
    h: &History,
) -> Check<BTreeSet<super::Slot>> {
    let shared = &h.shared;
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
    let all = &w.origins;
    let none = BTreeSet::new();
    // The region promised to the caller receives the issues
    // of *all* arms. On one visit the return place holds a
    // single chain. Check both sets against local transfers.
    let outgoing = if let Some(k) = shared.returned {
        let output = w
            .carriers
            .first(mir::RETURN_PLACE)
            .ok_or(bad(0, "missing return carrier"))?;
        let [r, promise] = w.evidence.promise.ok_or(bad(0, "missing return promise"))?;
        let every = all
            .get(&mir::RETURN_PLACE)
            .ok_or(bad(0, "missing return transfers"))?;
        if promise == 0
            || output.region != r
            || !match output.origin {
                Origin::Issue(v) => v == k,
                Origin::Result(call) => shared.results.get(&call).is_some_and(|ks| ks == &[k]),
                Origin::Literal | Origin::Parameter(_) => false,
            }
            || output.trail.iter().copied().collect::<BTreeSet<_>>() != w.reserved
            || every.len() != w.facts.borrow_set.location_map().len()
            || !w.reserved.is_subset(every)
        {
            return Err(bad(0, "wrong loans at the return place"));
        }
        Some((promise, component(promise)?, &output.trail, every))
    } else {
        None
    };
    for (l, c) in w.carriers.all() {
        let actual = &reach[component(c.region)?.as_usize()];
        // The selected heads are the immediate requirements.
        // Independently follow each head to the root, then include
        // the private adjustments on every contributing loan.
        let mut public = c.trail.iter().filter(|k| w.issued.contains_key(k)).copied();
        let supplied = match &c.origin {
            Origin::Issue(k) => public.next_back() == Some(w.evidence.issues[k].index),
            Origin::Parameter(_) | Origin::Literal => public.next().is_none(),
            Origin::Result(call) => {
                let required = shared.obligations(c.origin);
                let mut expected = required
                    .iter()
                    .map(|issue| w.evidence.issues[issue].index)
                    .collect::<BTreeSet<_>>();
                let ids = operands(h, c.operand.ok_or(bad(c.first, "no result operand"))?)?;
                if !ids.contains(call) {
                    return Err(bad(c.first, "missing result supplier"));
                }
                // Only adjustments already made belong to this
                // carrier. The call's output precedes them, even
                // when the last adjustment writes a named place.
                for id in ids {
                    for link in w.evidence.forwarded.get(&id).into_iter().flatten() {
                        if w.path[..c.first]
                            .iter()
                            .any(|&at| super::position(at) == link.reserve)
                        {
                            expected.insert(link.index);
                        }
                    }
                }
                public.collect::<BTreeSet<_>>()
                    == required
                        .iter()
                        .map(|id| w.evidence.issues[id].index)
                        .collect()
                    && c.trail.iter().copied().collect::<BTreeSet<_>>() == expected
            }
        };
        let selected = c.trail.iter().copied().collect::<BTreeSet<_>>();
        if let Some((_, group, path, every)) = outgoing {
            let generated = all
                .get(&l)
                .unwrap_or(&none)
                .intersection(&w.reserved)
                .copied();
            if !supplied
                || (selected.len() != c.trail.len() && w.paid == 0)
                || selected.iter().copied().ne(generated)
                || !path.starts_with(&c.trail)
                || component(c.region)? != group
                || actual != every
            {
                return Err(bad(c.first, "unrelated issue on return path"));
            }
            continue;
        }
        if !supplied
            || (selected.len() != c.trail.len() && w.paid == 0)
            || !selected.is_subset(actual)
            || actual != all.get(&l).unwrap_or(&none)
        {
            return Err(bad(c.first, "unrelated loan"));
        }
        if actual != &selected {
            w.evidence.joint.insert(l.index(), actual.clone());
        }
    }
    // Even an uninstalled slot can carry demand before a bare
    // mention. Check its region despite the absence of a Carrier.
    for v in &w.outline.vars {
        if v.kind.is_reference() && w.carriers.first(v.local).is_none() {
            let region = w.region(v.local, regions)?;
            if &reach[component(region)?.as_usize()] != all.get(&v.local).unwrap_or(&none) {
                return Err(bad(0, "unsupported empty region"));
            }
        }
    }

    // Apart from the promised return, only a transfer into an
    // input can require an issue everywhere. Match the loan indices
    // reaching the compiler's universal regions, including private
    // links. Distinct input lifetimes have no outlives edge here.
    let mut inputs = BTreeSet::new();
    for l in w.facts.body.args_iter() {
        if let Some(indices) = all.get(&l) {
            let slot = w.outline.named(l).ok_or(bad(0, "input local"))?;
            let var = &w.outline.vars[slot];
            if !var.mutable || !var.kind.is_mutable_reference() {
                return Err(bad(0, "transfer to fixed lifetime"));
            }
            let region = w.carriers.first(l).ok_or(bad(0, "input lifetime"))?.region;
            let node = component(region)?;
            if !raw
                .universal_region
                .iter()
                .any(|&r| component(r.as_usize()).ok() == Some(node))
            {
                return Err(bad(0, "input without universal tie"));
            }
            for &index in indices {
                if !inputs.insert(index) || w.universal.insert(index, slot).is_some() {
                    return Err(bad(0, "issue reaches two input lifetimes"));
                }
            }
        }
    }
    let mut universal = BTreeSet::new();
    for &r in &raw.universal_region {
        let arrived = &reach[component(r.as_usize())?.as_usize()];
        if let Some((_, _, _, every)) = outgoing.filter(|(u, _, _, _)| *u == r.as_usize()) {
            if arrived != every {
                return Err(bad(0, "missing returned loans"));
            }
        } else {
            universal.extend(arrived.iter().copied());
        }
    }
    if universal != inputs {
        return Err(bad(0, "unexplained universal lifetime"));
    }

    // The offer of a replacement concerns the whole declaration.
    // Look even where there is no current value or no local loan.
    // The SCC graph gives every path to a universal region, with
    // successors visited first.
    let mut required = vec![false; graph.num_sccs()];
    for &r in &raw.universal_region {
        required[component(r.as_usize())?.as_usize()] = true;
    }
    for node in graph.all_sccs() {
        if graph
            .successors(node)
            .iter()
            .any(|c| required[c.as_usize()])
        {
            required[node.as_usize()] = true;
        }
    }
    let mut tied = BTreeSet::new();
    for (s, v) in w.outline.vars.iter().enumerate() {
        if v.kind.is_mutable_reference()
            && required[component(w.region(v.local, regions)?)?.as_usize()]
        {
            tied.insert(s);
        }
    }
    Ok(tied)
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
            let [path] = &proof.flows[&m.outline.vars[0].local.index()][..] else {
                panic!("one initial path")
            };
            raw.subset_base
                .retain(|&(a, b, _)| (a.as_usize(), b.as_usize()) != (path[0], path[1]));
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            assert!(matches!(prove(&m, &raw, &mut h), Err(Error::Loan { .. })));
        }
    });
}

#[test]
fn the_replacement_itself_has_to_kill_the_previous_dereference() {
    use super::{prove, Error, Machine};
    use crate::steps::{compiler_test::with_compiler, history::Holder, lowered};
    for (file_name, name) in [
        ("68/changed_base", "new_address"),
        ("68/caller_lifetime", "same"),
    ] {
        with_compiler(file_name, move |tcx, file| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let mut input = m.facts.input_facts.as_deref().unwrap().clone();
            let proof = prove(&m, &input, &mut h).unwrap();
            let end = &h.shared.ends[0];
            let use_ = end.last().unwrap();
            assert!(matches!(use_.by, Holder::Replaced { .. }));
            let index = proof.issues[&end.issue].index;
            let loc = m.path[m.points[use_.after] - 1];
            let at = m.facts.location_table.as_ref().unwrap().mid_index(loc);
            let n = input.loan_killed_at.len();
            input
                .loan_killed_at
                .retain(|&(l, p)| p != at || l.as_usize() != index);
            assert!(input.loan_killed_at.len() < n);
            let mut next = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut changed = next.trace().unwrap();
            assert!(matches!(
                prove(&next, &input, &mut changed),
                Err(Error::Loan {
                    reason: "missing pointer kill",
                    ..
                })
            ));
        });
    }
}
