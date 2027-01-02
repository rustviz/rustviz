//! Account for every installation and take on each ordinary walk.
//! At an instruction, rustc sees the union over arriving prefixes.
//! On a successful incoming edge it sees just that edge's prefixes.
//! Keep all initialization indices until StorageDead, even across moves.
use super::{control::Cut, lowered, Body, Check, Error, History, Local, Machine, TyCtxt};
use crate::steps::history::{Action::*, Cause, Family, Id, Mode};
use rustc_middle::mir::StatementKind;
use rustc_mir_dataflow::{
    impls::{
        EverInitializedPlaces, EverInitializedPlacesDomain as Prior, MaybeUninitializedPlaces,
    },
    move_paths::{InitLocation, LookupResult, MoveData, MovePathIndex},
    Analysis,
};
use std::collections::{BTreeMap, BTreeSet};

// A tracked projection gets its own bit. An untracked descendant
// follows its nearest tracked ancestor. Keep distinct receipts even
// for names or fields with identical bits.
struct Child {
    path: MovePathIndex,
    exact: bool,
    /// Whose initialized state is represented by the bit? Below
    /// a destructor, a replacing drop can retire a field without
    /// ever clearing the bit of the enclosing object.
    owner: Option<usize>,
}
struct Revision {
    installation: Option<Id>,
    children: Vec<Option<Id>>,
}
impl Revision {
    fn full(&self) -> bool {
        self.children.iter().all(Option::is_some)
    }
}

struct Point {
    // Number of completed operations on the first visit, for diagnostics.
    step: usize,
    ways: u64,
    missing: Vec<bool>,
    children: Vec<bool>,
    prior: Prior,
}

pub(super) struct Census<'tcx> {
    data: MoveData<'tcx>,
    roots: Vec<MovePathIndex>,
    fields: Vec<Vec<Child>>,
    points: BTreeMap<Cut, Point>,
    next: u32,
}

struct Arrivals {
    ways: u64,
    bits: Vec<(bool, bool)>,
    children: Vec<bool>,
}
pub(super) struct Verified(BTreeMap<Cut, Arrivals>, Vec<std::ops::Range<usize>>);

impl Verified {
    pub(super) fn children(&self, cut: Cut, slot: usize) -> Check<&[bool]> {
        let range = self.1.get(slot).ok_or(Error::Order)?;
        self.0
            .get(&cut)
            .and_then(|a| a.children.get(range.clone()))
            .ok_or(Error::Order)
    }

    // Even when two prefixes have identical initialization bits,
    // neither can stand in for the other at a shared instruction.
    pub(super) fn ways(&self, cut: Cut) -> Check<u64> {
        self.0.get(&cut).map(|p| p.ways).ok_or(Error::Order)
    }

    pub(super) fn bits(&self, cut: Cut, slot: usize) -> Check<(bool, bool)> {
        self.0
            .get(&cut)
            .and_then(|a| a.bits.get(slot))
            .copied()
            .ok_or(Error::Order)
    }
}

impl<'tcx> Census<'tcx> {
    pub(super) fn new(
        tcx: TyCtxt<'tcx>,
        body: &Body<'tcx>,
        program: &lowered::Program,
    ) -> Check<Self> {
        let data = MoveData::gather_moves(body, tcx, |_| true);
        let mut roots = Vec::new();
        let mut fields = Vec::new();
        for var in &program.roots {
            let path = data
                .rev_lookup
                .find_local(Local::from_usize(var.local))
                .ok_or(Error::Binding)?;
            let members = if var.ty.is_reference() {
                &[][..]
            } else {
                var.members.as_slice()
            };
            let local = Local::from_usize(var.local);
            let mut paths = vec![None; members.len()];
            let mut todo = vec![(path, None)];
            while let Some((parent, prefix)) = todo.pop() {
                let mut child = data.move_paths[parent].first_child;
                while let Some(k) = child {
                    let node = &data.move_paths[k];
                    let (route, _, _) =
                        lowered::component(tcx, body, node.place).ok_or(Error::Binding)?;
                    let index = members.index_of(&route).ok_or(Error::Binding)?;
                    if node.place.local != local
                        || node.parent != Some(parent)
                        || members.parent_of(index) != prefix
                        || paths[index].replace(k).is_some()
                    {
                        return Err(Error::Binding);
                    }
                    todo.push((k, Some(index)));
                    child = node.next_sibling;
                }
            }
            let mut children = Vec::<Child>::new();
            for (i, actual) in paths.into_iter().enumerate() {
                let nearest = match actual {
                    Some(k) => k,
                    None => match members.parent_of(i) {
                        Some(j) => children.get(j).ok_or(Error::Binding)?.path,
                        None => path,
                    },
                };
                let owner = match members.parent_of(i) {
                    Some(j) if members[j].destructor() || children[j].owner != Some(j) => {
                        children[j].owner
                    }
                    None if var.ty.destructor() && !members.sum() => None,
                    _ => Some(i),
                };
                if owner != Some(i) && actual.is_some() {
                    return Err(Error::Binding);
                }
                children.push(Child {
                    path: nearest,
                    owner,
                    exact: actual.is_some(),
                });
            }
            fields.push(children);
            roots.push(path);
        }
        Ok(Self {
            data,
            roots,
            fields,
            points: BTreeMap::new(),
            next: 0,
        })
    }

    pub(super) fn visit(&mut self, m: &Machine<'_, 'tcx>, h: &History) -> Check<()> {
        let Self {
            data,
            roots,
            fields,
            points,
            next,
        } = self;
        let way = 1u64.checked_shl(*next).ok_or(Error::Choices)?;
        *next += 1;
        let b = m.body;
        let mut values = fields
            .iter()
            .map(|c| Revision {
                installation: None,
                children: vec![None; c.len()],
            })
            .collect::<Vec<_>>();
        let width = fields.iter().map(Vec::len).sum();
        let mut prior = Prior::new_empty(data.inits.len());

        // Index by the successor cut. A destination of a call gets
        // its initialization on the successful edge. An unwind store
        // belongs to neither this path nor its installation inventory.
        let mut installs = BTreeMap::new();
        let mut takes = BTreeSet::new();
        let after: BTreeMap<_, _> = m
            .path
            .iter()
            .enumerate()
            .map(|(i, &p)| (p, i + 1))
            .collect();
        if m.outline.vars.len() != roots.len() {
            return Err(Error::Binding);
        }
        for (slot, var) in m.outline.vars.iter().enumerate() {
            let path = roots[slot];
            if data.rev_lookup.find_local(var.local) != Some(path) {
                return Err(Error::Binding);
            }
            if var.owned().len() != fields[slot].len() {
                return Err(Error::Binding);
            }
            for (member, path) in std::iter::once((None, path)).chain(
                fields[slot]
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.exact)
                    .map(|(i, c)| (Some(i), c.path)),
            ) {
                for &index in &data.init_path_map[path] {
                    let point = match data.inits[index].location {
                        InitLocation::Argument(l) if member.is_none() && l == var.local => 0,
                        InitLocation::Argument(_) => return Err(Error::Binding),
                        InitLocation::Statement(loc) => {
                            let Some(&point) = after.get(&loc) else {
                                continue;
                            };
                            point
                        }
                    };
                    if installs
                        .insert((point, slot, member), Some(index))
                        .is_some()
                    {
                        return Err(Error::Order);
                    }
                }
                for &index in &data.path_map[path] {
                    if let Some(&point) = after.get(&data.moves[index].source) {
                        if !takes.insert((point, slot, member)) {
                            return Err(Error::Order);
                        }
                    }
                }
            }
        }
        // move_path_for stops at a destructor. A write inside
        // that object has no InitIndex. Enumerate its destinations
        // from the instructions, requiring the exact prefix where
        // the compiler stopped. Keep the bijection with receipts.
        if fields
            .iter()
            .any(|xs| xs.iter().enumerate().any(|(i, c)| c.owner != Some(i)))
        {
            for (&loc, &point) in &after {
                let block = &b[loc.block];
                let p = match block.statements.get(loc.statement_index) {
                    Some(s) => match &s.kind {
                        StatementKind::Assign(pair) => pair.0,
                        _ => continue,
                    },
                    None => match block.terminator().kind {
                        super::T::Call { destination, .. } => destination,
                        _ => continue,
                    },
                };
                if p.projection.is_empty() || p.is_indirect() {
                    continue;
                }
                let Some(slot) = m.outline.named(p.local) else {
                    continue;
                };
                let (route, _, _) = lowered::component(m.tcx, b, p).ok_or(Error::Binding)?;
                let i = m.outline.vars[slot]
                    .owned()
                    .index_of(&route)
                    .ok_or(Error::Binding)?;
                let child = &fields[slot][i];
                if child.owner == Some(i) {
                    continue;
                }
                let path = match child.owner {
                    Some(j) if fields[slot][j].exact => fields[slot][j].path,
                    None => roots[slot],
                    _ => return Err(Error::Binding),
                };
                if child.path != path
                    || !matches!(data.rev_lookup.find(p.as_ref()), LookupResult::Parent(Some(k)) if k==path)
                    || !data.init_loc_map[loc].is_empty()
                    || installs.insert((point, slot, Some(i)), None).is_some()
                {
                    return Err(Error::Initialization { step: point, slot });
                }
            }
        }
        if m.points.len() != h.events.len() || !m.points.is_sorted() {
            return Err(Error::Order);
        }
        let mut events = h.events.iter().enumerate().peekable();
        for (step, &loc) in m.path.iter().enumerate() {
            let bad = |slot| Error::Initialization { step, slot };
            if let Some(&prev) = step.checked_sub(1).map(|i| &m.path[i]) {
                if let Some(s) = b[prev.block].statements.get(prev.statement_index) {
                    if let StatementKind::StorageDead(local) = s.kind {
                        if let Some(slot) = m.outline.named(local) {
                            if !takes.remove(&(step, slot, None)) {
                                return Err(bad(slot));
                            }
                            values[slot].installation = None;
                            // EverInitialized kills exactly this local's
                            // own indices. Child indices stay recorded.
                            for &k in &data.init_path_map[roots[slot]] {
                                prior.remove(k);
                            }
                        }
                    }
                }
            }
            while let Some((id, e)) = events.next_if(|&(id, _)| m.points[id] == step) {
                match e.action {
                    Enter { slot }
                    | Write {
                        target: super::Place { slot, .. },
                        ..
                    } => {
                        values[slot].installation = Some(id);
                        values[slot].children.fill(Some(id));
                        if !prior.insert(
                            installs
                                .remove(&(step, slot, None))
                                .flatten()
                                .ok_or_else(|| bad(slot))?,
                        ) {
                            return Err(bad(slot));
                        }
                    }
                    WriteField {
                        target, ref field, ..
                    } => {
                        let slot = target.slot;
                        let state = &values[slot];
                        let index = installs
                            .remove(&(step, slot, Some(field.index)))
                            .ok_or_else(|| bad(slot))?;
                        let c = &fields[slot][field.index];
                        if state.installation.is_none()
                            || match index {
                                Some(k) => !c.exact || !prior.insert(k),
                                None => {
                                    c.owner == Some(field.index)
                                        || c.owner.is_some_and(|i| state.children[i].is_none())
                                }
                            }
                        {
                            return Err(bad(slot));
                        }
                        values[slot].children
                            [m.outline.vars[slot].members.subtree(Some(field.index))]
                        .fill(Some(id));
                    }
                    Borrow {
                        source,
                        receipt,
                        access,
                        field: None,
                    } if source.slot >= roots.len() => {
                        // This root has no binding. The call must be
                        // its one installation. Even an otherwise
                        // unobserved move would separate its address
                        // from the value dropped after the call.
                        let failed = || bad(source.slot);
                        let start = m.points.get(receipt).copied().ok_or_else(failed)?;
                        if !access.direct_shared() || start == 0 || start >= step {
                            return Err(failed());
                        }
                        let made = m.path[start - 1];
                        let super::T::Call { destination, .. } = &b[made.block].terminator().kind
                        else {
                            return Err(failed());
                        };
                        let local = destination.as_local().ok_or_else(failed)?;
                        let path = data.rev_lookup.find_local(local).ok_or_else(failed)?;
                        let mut installed = data.init_path_map[path]
                            .iter()
                            .map(|&k| data.inits[k].location);
                        if m.outline.named(local).is_some()
                            || !matches!(installed.next(), Some(InitLocation::Statement(at)) if at == made)
                            || installed.next().is_some()
                            || data.path_map[path].iter().any(|&k| {
                                let loc = data.moves[k].source;
                                !matches!(b[loc.block].statements.get(loc.statement_index),
                                    Some(s) if matches!(s.kind, StatementKind::StorageDead(l) if l==local))
                            })
                        {
                            return Err(failed());
                        }
                    }
                    Read {
                        source,
                        receipt,
                        ref field,
                        mode: Mode::Move,
                    } => {
                        let root = &mut values[source.slot];
                        let index = field.as_ref().map(|s| s.index);
                        if root.installation.is_none() || !takes.remove(&(step, source.slot, index))
                        {
                            return Err(bad(source.slot));
                        }
                        if let Some(i) = index {
                            if root.children[i] != Some(receipt) {
                                return Err(bad(source.slot));
                            }
                            for j in m.outline.vars[source.slot].members.subtree(Some(i)) {
                                root.children[j].take().ok_or_else(|| bad(source.slot))?;
                            }
                        } else {
                            if !root.full() || root.installation != Some(receipt) {
                                return Err(bad(source.slot));
                            }
                            root.installation = None;
                        }
                    }
                    Drop {
                        value,
                        cause: Cause::Field { slot, index },
                    } => {
                        if values[slot].installation.is_none()
                            || values[slot].children[index] != Some(value)
                        {
                            return Err(bad(slot));
                        }
                        for j in m.outline.vars[slot].members.subtree(Some(index)) {
                            values[slot].children[j] = None;
                        }
                    }
                    Drop {
                        value,
                        cause: Cause::Exit(slot) | Cause::Replace(slot),
                    } => {
                        if values[slot].installation.take() != Some(value) {
                            return Err(bad(slot));
                        }
                    }
                    Read {
                        source,
                        receipt,
                        ref field,
                        ..
                    }
                    | Borrow {
                        source,
                        receipt,
                        ref field,
                        ..
                    } => {
                        let root = &values[source.slot];
                        let selected = match field {
                            Some(member) if !root.children.is_empty() => root
                                .children
                                .get(member.index)
                                .copied()
                                .flatten()
                                .filter(|_| {
                                    root.children[m.outline.vars[source.slot]
                                        .members
                                        .subtree(Some(member.index))]
                                    .iter()
                                    .all(Option::is_some)
                                }),
                            _ if root.full() => root.installation,
                            _ => None,
                        };
                        if root.installation.is_none() || selected != Some(receipt) {
                            return Err(bad(source.slot));
                        }
                    }
                    Load {
                        source, receipt, ..
                    }
                    | Store {
                        target: source,
                        receipt,
                        ..
                    }
                    | DropThrough {
                        target: source,
                        receipt,
                        ..
                    } => {
                        if values[source.slot].installation != Some(receipt) {
                            return Err(bad(source.slot));
                        }
                    }
                    Mention {
                        source, receipt, ..
                    } if values[source.slot].installation != receipt => {
                        return Err(bad(source.slot))
                    }
                    Inspect { slot, receipt } if values[slot].installation != Some(receipt) => {
                        return Err(bad(slot))
                    }
                    Empty { slot }
                        if data.init_path_map[roots[slot]]
                            .iter()
                            .any(|&k| prior.contains(k)) =>
                    {
                        return Err(bad(slot))
                    }
                    _ => {}
                }
            }
            // A scheduled Drop also clears the checking graph when the
            // last child needing glue has moved and no runtime Drop remains.
            if let Some(loc) = step.checked_sub(1).map(|i| m.path[i]) {
                if loc == b.terminator_loc(loc.block) {
                    if let rustc_middle::mir::TerminatorKind::Drop { place, .. } =
                        b[loc.block].terminator().kind
                    {
                        if let Some(slot) = m
                            .outline
                            .named(place.local)
                            .filter(|_| !place.is_indirect())
                        {
                            let root = &mut values[slot];
                            let members = m.outline.vars[slot].owned();
                            let projected = if place.projection.is_empty() {
                                None
                            } else {
                                let (route, _, _) = super::lowered::component(m.tcx, b, place)
                                    .ok_or_else(|| bad(slot))?;
                                Some(members.index_of(&route).ok_or_else(|| bad(slot))?)
                            };
                            let unpaid = root.installation.and_then(|k| h.parts.ladders.get(&k));
                            let still_here = match projected {
                                None => root.installation.take().is_some(),
                                Some(i) => {
                                    root.installation.is_some() && root.children[i].is_some()
                                }
                            };
                            if still_here {
                                let empty = if members.sum() {
                                    let table = unpaid.ok_or_else(|| bad(slot))?;
                                    if table.0.is_empty() || table.0.values().any(|p| p.retained())
                                    {
                                        return Err(bad(slot));
                                    }
                                    true
                                } else {
                                    false
                                };
                                for j in members.subtree(projected) {
                                    if root.children[j].take().is_some()
                                        && members.unit(projected, j)
                                        && !empty
                                    {
                                        return Err(bad(slot));
                                    }
                                }
                                if members.is_empty()
                                    || projected.is_none() && m.outline.vars[slot].kind.destructor()
                                {
                                    return Err(bad(slot));
                                }
                            }
                        }
                    }
                }
            }
            // The same successor state contributes to an incoming edge
            // and to the possibly shared instruction just beyond it.
            let mut add = |cut| {
                let p = points.entry(cut).or_insert_with(|| Point {
                    step,
                    ways: 0,
                    missing: vec![false; roots.len()],
                    children: vec![false; width],
                    prior: Prior::new_empty(data.inits.len()),
                });
                p.ways |= way;
                let mut start = 0;
                for ((missing, value), descendants) in
                    p.missing.iter_mut().zip(&values).zip(fields.iter())
                {
                    *missing |= value.installation.is_none();
                    for child in descendants {
                        p.children[start] |= value.installation.is_none()
                            || child.owner.is_some_and(|i| value.children[i].is_none());
                        start += 1;
                    }
                }
                p.prior.union(&prior);
            };
            if loc.statement_index == 0 && step != 0 {
                add(Cut::incoming(b, m.path[step - 1], loc)?);
            }
            add(Cut::before(loc));
        }
        // There is no successor point of Return in the place
        // analysis. All and only the terminal parameter retirements
        // must remain. These neither take nor install a value.
        for slot in (0..b.arg_count).rev() {
            let var = &m.outline.vars[slot];
            if !b.return_ty().is_ref() && var.mutable && var.kind.is_mutable_reference() {
                let (id, e) = events.next().ok_or(Error::Ownership)?;
                if !matches!(e.action, Retire { slot: s } if s == slot)
                    || m.points[id] != m.path.len()
                {
                    return Err(Error::Ownership);
                }
            }
        }
        if !takes.is_empty() || !installs.is_empty() || events.next().is_some() {
            return Err(Error::Ownership);
        }
        Ok(())
    }

    /// Compare *each* init bit, including superseded assignments.
    /// Only after equality can the edit question use "any prior init".
    pub(super) fn verify(self, tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> Check<Verified> {
        let Self {
            data,
            roots,
            fields,
            points,
            ..
        } = self;
        let mut uninit = MaybeUninitializedPlaces::new(tcx, body, &data)
            .iterate_to_fixpoint(tcx, body, None)
            .into_results_cursor(body);
        let mut ever = EverInitializedPlaces::new(body, &data)
            .iterate_to_fixpoint(tcx, body, None)
            .into_results_cursor(body);
        let mut start = 0;
        let ranges: Vec<_> = fields
            .iter()
            .map(|xs| {
                let from = start;
                start += xs.len();
                from..start
            })
            .collect();
        let mut verified = BTreeMap::new();
        for (cut, p) in points {
            cut.seek(body, &mut uninit)?;
            cut.seek(body, &mut ever)?;
            let mut bits = Vec::with_capacity(roots.len());
            for (slot, &root) in roots.iter().enumerate() {
                let missing = uninit.get().contains(root);
                if missing != p.missing[slot]
                    || data.init_path_map[root]
                        .iter()
                        .any(|&k| p.prior.contains(k) != ever.get().contains(k))
                {
                    return Err(Error::Initialization { step: p.step, slot });
                }
                for (child, &absent) in fields[slot].iter().zip(&p.children[ranges[slot].clone()]) {
                    if uninit.get().contains(child.path) != absent
                        || (child.exact
                            && data.init_path_map[child.path]
                                .iter()
                                .any(|&i| p.prior.contains(i) != ever.get().contains(i)))
                    {
                        return Err(Error::Initialization { step: p.step, slot });
                    }
                }
                let seen = data.init_path_map[root]
                    .iter()
                    .any(|&k| ever.get().contains(k));
                bits.push((missing, seen));
            }
            verified.insert(
                cut,
                Arrivals {
                    bits,
                    children: p.children,
                    ways: p.ways,
                },
            );
        }
        Ok(Verified(verified, ranges))
    }
}

#[test]
fn a_borrow_cannot_reinitialize_the_receipt() {
    use super::super::{compiler_test::with_compiler, lowered};
    use crate::steps::written::Place;
    with_compiler("16/change", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "greeting")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
        let mut h = m.trace().unwrap();
        let check = |h: &History| {
            let mut census = Census::new(tcx, m.body, &chain)?;
            census.visit(&m, h)?;
            census.verify(tcx, m.body)
        };
        check(&h).unwrap();
        let Borrow {
            source: Place { slot, token, .. },
            ..
        } = h.events[2].action
        else {
            panic!()
        };
        h.events[2].action = Write {
            target: Place::named(slot, token),
            rhs: token,
            input: super::Input::Constant,
        };
        assert!(matches!(
            check(&h),
            Err(Error::Initialization { slot: 0, .. })
        ));
    })
}

#[test]
fn a_shared_instruction_needs_each_installation_and_each_edge_keeps_its_own_state() {
    use super::{runtime::Runtime, BasicBlock, T};
    use crate::steps::compiler_test::with_compiler;
    with_compiler("22/messages", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "start")
            .unwrap();
        let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let b = &facts.body;
        let elaboration = Runtime::new(tcx, b).unwrap();
        assert_eq!(program.normal.len(), 6);
        let slot = program.roots.iter().position(|v| v.name == "s").unwrap();
        for edit in ["neither", "missing installation", "edge only"] {
            let mut census = Census::new(tcx, b, &program).unwrap();
            for path in program.normal.iter() {
                Machine::for_path(tcx, &file, def, &program, &path.via, &elaboration)
                    .unwrap()
                    .visit(&path.value, &mut census)
                    .unwrap();
            }
            let at = census
                .points
                .iter()
                .find_map(|(&cut, p)| {
                    // Three ways to fill s and then a possible replacement.
                    // One of the original installations alone would still
                    // suffice to prove that s has been filled.
                    if !matches!(cut, Cut::Before { .. }) || p.missing[slot] {
                        return None;
                    }
                    let installed = census.data.init_path_map[census.roots[slot]]
                        .iter()
                        .filter(|&&k| p.prior.contains(k))
                        .collect::<Vec<_>>();
                    (installed.len() == 4).then(|| (cut, *installed[0]))
                })
                .unwrap();
            match edit {
                "neither" => {
                    assert_eq!(
                        census.verify(tcx, b).unwrap().bits(at.0, slot).unwrap(),
                        (false, true)
                    );
                    continue;
                }
                "missing installation" => {
                    assert!(census.points.get_mut(&at.0).unwrap().prior.remove(at.1))
                }
                _ => {
                    let point = census
                        .points
                        .iter_mut()
                        .find_map(|(cut, p)| match *cut {
                            Cut::Edge { from, .. }
                                if matches!(
                                    b[BasicBlock::from_usize(from)].terminator().kind,
                                    T::Call { .. }
                                ) =>
                            {
                                Some(p)
                            }
                            _ => None,
                        })
                        .unwrap();
                    point.missing[slot] = !point.missing[slot];
                }
            }
            assert!(
                matches!(census.verify(tcx,b), Err(Error::Initialization {slot:s,..}) if s==slot),
                "{edit}"
            );
        }
    });
}

#[test]
fn an_assignment_below_drop_still_needs_its_instruction() {
    use super::super::compiler_test::with_compiler;
    with_compiler("140/seals", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "plain")
            .unwrap();
        let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut m = Machine::from_compiler(tcx, &file, def, &program).unwrap();
        let mut h = m.trace().unwrap();
        let check = |h: &History| {
            let mut census = Census::new(tcx, m.body, &program)?;
            let field = &census.fields[0][0];
            assert!(!field.exact && field.owner.is_none() && field.path == census.roots[0]);
            census.visit(&m, h)?;
            census.verify(tcx, m.body)
        };
        check(&h).unwrap();
        // h.number is Copy. No move or initialization bit
        // distinguishes its assignment from a read of h.number.
        let WriteField {
            target, ref field, ..
        } = h.events[5].action
        else {
            panic!()
        };
        h.events[5].action = Read {
            source: target,
            field: Some(field.clone()),
            receipt: 0,
            mode: Mode::Copy,
        };
        assert!(matches!(check(&h), Err(Error::Ownership)));
    });
}
