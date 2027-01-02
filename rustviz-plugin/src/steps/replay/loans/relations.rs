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
type Suppliers = BTreeMap<Local, BTreeSet<usize>>;
type Uses = BTreeMap<Local, BTreeSet<Local>>;

pub(super) fn element_region(t: ty::Ty<'_>) -> Option<usize> {
    let ty::Ref(_, element, mir::Mutability::Not) = *t.kind() else {
        return None;
    };
    let ty::Ref(r, _, mir::Mutability::Not) = *element.kind() else {
        return None;
    };
    let ty::ReVar(v) = r.kind() else { return None };
    Some(v.as_usize())
}

struct Transfers {
    users: Uses,
    calls: Vec<(Local, Local)>,
}

fn users(w: &Walk<'_, '_>) -> Check<Transfers> {
    use mir::{Operand as O, Rvalue as R, StatementKind as S};
    let b = &w.facts.body;
    let mut users = BTreeMap::<Local, BTreeSet<Local>>::new();
    let mut calls = Vec::new();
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
        let ty::FnDef(def, params) = *func.const_.ty().kind() else {
            return Err(bad(0, "indirect reference call"));
        };
        let library;
        let selected: &[usize] = if let Some(local) = def.as_local() {
            &w.interfaces
                .get(&local.local_def_index.as_u32())
                .ok_or(bad(0, "no call interface"))?
                .selected
        } else {
            let sig = w
                .tcx
                .fn_sig(def)
                .instantiate(w.tcx, params)
                .skip_norm_wip()
                .skip_binder();
            library = crate::steps::call_types::required(sig)
                .ok_or(bad(0, "unresolved result lifetime"))?;
            &library
        };
        for &n in selected {
            match &args.get(n).ok_or(bad(0, "missing contributor"))?.node {
                O::Constant(_) => (),
                O::Move(p) | O::Copy(p)
                    if p.projection.is_empty() && b.local_decls[p.local].ty.is_ref() =>
                {
                    users.entry(p.local).or_default().insert(dst);
                    calls.push((p.local, dst));
                }
                _ => return Err(bad(0, "expected contributing pointer")),
            }
        }
    }
    Ok(Transfers { users, calls })
}

fn spread(
    users: &Uses,
    seeds: impl IntoIterator<Item = (Local, usize)>,
    retain: impl Fn(Local, usize) -> bool,
) -> Suppliers {
    let mut result = Suppliers::new();
    for (dest, index) in seeds {
        let mut stack = vec![dest];
        while let Some(l) = stack.pop() {
            if retain(l, index) && result.entry(l).or_default().insert(index) {
                if let Some(next) = users.get(&l) {
                    stack.extend(next);
                }
            }
        }
    }
    result
}

pub(super) fn transfers(w: &Walk<'_, '_>) -> Check<Suppliers> {
    let seeds = w
        .facts
        .borrow_set
        .location_map()
        .values()
        .enumerate()
        .map(|(i, d)| (d.assigned_place().local, i));
    Ok(spread(&users(w)?.users, seeds, |_, _| true))
}

// Starting with the actual input occurrences, check the private
// reborrows of intermediate results too. A forwarded address need
// never have been installed in a named variable.
fn result_trail(w: &Walk<'_, '_>, h: &History, call: Id, first: usize) -> Check<BTreeSet<usize>> {
    let mut pending = vec![call];
    let mut seen = BTreeSet::new();
    let mut expected = BTreeSet::new();
    while let Some(k) = pending.pop() {
        if !seen.insert(k) {
            continue;
        }
        if let Some(loan) = w.evidence.issues.get(&k) {
            expected.insert(loan.index);
        }
        for link in w.evidence.forwarded.get(&k).into_iter().flatten() {
            // The result local itself precedes the forwarding operation.
            if w.path[..first]
                .iter()
                .any(|&at| super::position(at) == link.reserve)
            {
                expected.insert(link.index);
            }
        }
        match &h.events[k].action {
            Action::Call { args, requires, .. } => {
                for need in requires {
                    if let Input::From(v) = *args[need.position].address(&h.events) {
                        if v >= k {
                            return Err(bad(first, "forward argument source"));
                        }
                        pending.push(v);
                    }
                }
            }
            Action::Read { receipt, .. }
            | Action::Borrow {
                receipt,
                access: super::Access { through: true, .. },
                ..
            } => match h.shared.references[receipt].origin {
                Origin::Issue(v) | Origin::Result(v) => pending.push(v),
                Origin::Literal | Origin::Parameter(_) | Origin::Element(_) => {}
            },
            _ => {}
        }
    }
    Ok(expected)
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
    // Only an actual projected copy can bring obligations from
    // inside the list to the first lifetime of a pointer.
    let body = &w.facts.body;
    let mut seeds = Vec::new();
    for block in body.basic_blocks.iter() {
        for stmt in &block.statements {
            let mir::StatementKind::Assign(a) = &stmt.kind else {
                continue;
            };
            let Some(place) = crate::steps::lowered::indexing::read(body, &a.1) else {
                continue;
            };
            let Some(dst) = a.0.as_local() else { continue };
            if !body.local_decls[dst].ty.is_ref() || w.formats.private.contains_key(&dst) {
                continue;
            }
            let r = element_region(body.local_decls[place.local].ty)
                .ok_or(bad(0, "projected lifetime"))?;
            seeds.extend(reach[component(r)?.as_usize()].iter().map(|&k| (dst, k)));
        }
    }
    let transfers = users(w)?;
    let opened = if seeds.is_empty() {
        Suppliers::new()
    } else {
        spread(&transfers.users, seeds, |_, _| true)
    };
    let mut result = Suppliers::new();
    let inner = super::pointer_arguments::transfers(w, tcx, raw)?;
    for (&l, &r) in &inner {
        let expected = w.temporaries.addresses.locals[&l]
            .and_then(|source| w.origins.get(&source))
            .into_iter()
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>();
        let mut expected = expected;
        if let Some(src) = w.temporaries.addresses.locals[&l] {
            if let Some(extra) = opened.get(&src).cloned() {
                expected.extend(&extra);
                // This occurrence is one level inside a saved
                // pointer, no longer at its first position.
                result.entry(l).or_default().extend(extra);
            }
        }
        if !actual.contains(&(l, r)) || reach[component(r)?.as_usize()] != expected {
            return Err(bad(
                w.carriers
                    .first(l)
                    .ok_or(bad(0, "missing pointer address"))?
                    .first
                    - 1,
                "inner address loans",
            ));
        }
    }
    for (l, r) in actual {
        if inner.get(&l) == Some(&r)
            || w.formats.private.contains_key(&l)
            || w.carriers.first(l).is_some_and(|c| c.region == r)
            || w.outline
                .named(l)
                .is_some_and(|s| w.outline.vars[s].kind.is_reference())
                && w.region(l, regions)? == r
        {
            continue;
        }
        let issues = &reach[component(r)?.as_usize()];
        if !issues.is_empty() {
            result.entry(l).or_default().extend(issues);
        }
    }
    // The element lifetime can reach the outer lifetime of a
    // borrowed view, including a copy or reborrow of that view.
    // Follow this second route only while the same issue is
    // already required at an interior position of every pointer.
    let mut roots = Vec::new();
    for &(ref source, dest) in &transfers.calls {
        if let Some(indices) = result.get(source) {
            roots.extend(indices.iter().map(|&k| (dest, k)));
        }
    }
    let redundant = if roots.is_empty() {
        Suppliers::new()
    } else {
        spread(&transfers.users, roots, |l, k| {
            result.get(&l).is_some_and(|set| set.contains(&k))
        })
    };
    let all = &w.origins;
    let none = BTreeSet::new();
    // The region promised to the caller receives the issues
    // of *all* arms. On one visit the return place holds a
    // selected address. Check both sets against local transfers.
    let mut from_promise = vec![false; graph.num_sccs()];
    // Even a visit copying a shared parameter has to account for a
    // reborrow reaching the promised lifetime on another visit.
    let returned = all.get(&mir::RETURN_PLACE).unwrap_or(&none);
    let outgoing = if !returned.is_empty() || !shared.returned.is_empty() {
        let output = w
            .carriers
            .first(mir::RETURN_PLACE)
            .ok_or(bad(0, "missing return carrier"))?;
        let [r, promise] = w.evidence.promise.ok_or(bad(0, "missing return promise"))?;
        let every = returned;
        if promise == 0
            || output.region != r
            || output
                .origin
                .is_none_or(|origin| shared.obligations(origin) != shared.returned)
            || output
                .trail
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .iter()
                .ne(every.intersection(&w.reserved))
        {
            return Err(bad(0, "wrong loans at the return place"));
        }
        // The output lifetime can also flow into a different, shorter
        // reborrow of the same parameter. Follow this direction only.
        let group = component(promise)?;
        from_promise[group.as_usize()] = true;
        for node in graph.all_sccs().collect::<Vec<_>>().into_iter().rev() {
            if from_promise[node.as_usize()] {
                for &next in graph.successors(node) {
                    from_promise[next.as_usize()] = true;
                }
            }
        }
        Some((promise, group, &output.trail, every))
    } else {
        None
    };
    for (l, c) in w.carriers.all() {
        let actual = &reach[component(c.region)?.as_usize()];
        // The selected heads are the immediate requirements.
        // Independently follow each head to the root, then include
        // the private adjustments on every contributing loan.
        let mut public = c.trail.iter().filter_map(|k| w.issued.get(k));
        let supplied = match &c.origin {
            Some(Origin::Issue(k)) => public.next_back() == Some(k),
            Some(Origin::Parameter(_) | Origin::Literal | Origin::Element(_)) | None => {
                public.next().is_none()
            }
            Some(origin @ Origin::Result(call)) => {
                let required = shared.obligations(*origin);
                let expected = result_trail(w, h, *call, c.first)?;
                public.copied().collect::<BTreeSet<_>>() == required
                    && c.trail.iter().copied().collect::<BTreeSet<_>>() == expected
            }
        };
        let selected = c.trail.iter().copied().collect::<BTreeSet<_>>();
        let node = component(c.region)?;
        if let Some((_, _, path, every)) = outgoing.filter(|&(_, group, _, _)| group == node) {
            let generated = all
                .get(&l)
                .unwrap_or(&none)
                .intersection(&w.reserved)
                .copied();
            if !supplied
                || selected.len() != c.trail.len()
                || selected.iter().copied().ne(generated)
                || !selected.iter().all(|k| path.contains(k))
                || actual != every
            {
                return Err(bad(c.first, "unrelated issue on return path"));
            }
            continue;
        }
        // Deref can also relate an element of a borrowed list to
        // the outer address. Both input and output must already
        // carry each extra loan at an interior position.
        let expected = all.get(&l).unwrap_or(&none);
        let through = opened.get(&l).unwrap_or(&none);
        if !supplied
            || selected.len() != c.trail.len()
            || !selected.is_subset(expected)
            || !expected.is_subset(actual)
            || !through.is_subset(actual)
            || !actual.difference(expected).all(|k| {
                through.contains(k)
                    || redundant.get(&l).is_some_and(|set| set.contains(k))
                    || from_promise[node.as_usize()]
                        && outgoing.is_some_and(|(_, _, _, every)| every.contains(k))
            })
        {
            return Err(bad(c.first, "unrelated loan"));
        }
        if expected != &selected {
            w.evidence.joint.insert(l.index(), expected.clone());
        }
    }
    // Even an uninstalled slot can carry demand before a bare
    // mention. Check its region despite the absence of a Carrier.
    for v in &w.outline.vars {
        if v.kind.is_reference() && w.carriers.first(v.local).is_none() {
            let region = w.region(v.local, regions)?;
            let expected = all.get(&v.local).unwrap_or(&none);
            let through = opened.get(&v.local).unwrap_or(&none);
            if reach[component(region)?.as_usize()] != expected.union(through).copied().collect() {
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
    for &(_, r) in &raw.drop_of_var_derefs_origin {
        if !reach[component(r.as_usize())?.as_usize()].is_empty() {
            return Err(bad(0, "destruction requires a loan"));
        }
    }
    for (l, extra) in opened {
        result.entry(l).or_default().extend(extra);
    }
    w.interior = result;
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
