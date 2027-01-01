//! The initialization of a pointer, that of the owner and the contents
//! reached through the pointer are different questions. Check every named
//! root against the analyses run by borrowck, even on a silent instruction.
use super::{Check, Error, History, Machine};
use crate::steps::history::{Action::*, Cause, Family, Id, Mode};
use rustc_middle::mir::StatementKind;
use rustc_mir_dataflow::{
    impls::{EverInitializedPlaces, MaybeUninitializedPlaces},
    move_paths::{InitIndex, InitLocation, MoveData, MovePathIndex},
    Analysis,
};
use std::collections::{BTreeMap, BTreeSet};

struct Root {
    path: MovePathIndex,
    // The parent's own bit can be clear of uninitializations
    // while a tracked child is missing.
    installation: Option<Id>,
    children: Vec<Child>,
    installed: Option<InitIndex>,
}

#[derive(Default)]
struct Child {
    path: Option<MovePathIndex>,
    receipt: Option<Id>,
    // A direct write of a field has its own InitIndex. A whole
    // installation sets its contents using the root's index.
    written: Option<InitIndex>,
}

impl Root {
    fn full(&self) -> bool {
        self.children.iter().all(|c| c.receipt.is_some())
    }
}

pub(super) fn check(m: &Machine<'_, '_>, h: &History) -> Check<()> {
    let b = &m.facts.body;
    let data = MoveData::gather_moves(b, m.tcx, |_| true);
    let mut uninit = MaybeUninitializedPlaces::new(m.tcx, b, &data)
        .iterate_to_fixpoint(m.tcx, b, None)
        .into_results_cursor(b);
    let mut ever = EverInitializedPlaces::new(b, &data)
        .iterate_to_fixpoint(m.tcx, b, None)
        .into_results_cursor(b);

    // Index by the successor cut. A destination of a call gets
    // its initialization on the successful edge. An unwind store
    // belongs to neither this path nor its installation inventory.
    let mut roots = Vec::new();
    let mut installs = BTreeMap::new();
    let mut takes = BTreeSet::new();
    let after: BTreeMap<_, _> = m
        .path
        .iter()
        .enumerate()
        .map(|(i, &p)| (p, i + 1))
        .collect();
    for (slot, var) in m.outline.vars.iter().enumerate() {
        let path = data
            .rev_lookup
            .find_local(var.local)
            .ok_or(Error::Binding)?;
        let mut children: Vec<_> = var.owned().iter().map(|_| Child::default()).collect();
        // Every tracked projection witnesses its own parent. The
        // closest tracked prefix supplies untracked initialization
        // bits, never the identity of the selected place.
        let members = var.owned();
        let mut todo = vec![(path, None)];
        while let Some((parent, prefix)) = todo.pop() {
            let mut child = data.move_paths[parent].first_child;
            while let Some(k) = child {
                let node = &data.move_paths[k];
                let (route, _, _) =
                    super::lowered::member(m.tcx, b, node.place).ok_or(Error::Binding)?;
                let index = members.index_of(&route).ok_or(Error::Binding)?;
                if node.place.local != var.local
                    || node.parent != Some(parent)
                    || members.parent_of(index) != prefix
                    || children
                        .get_mut(index)
                        .ok_or(Error::Binding)?
                        .path
                        .replace(k)
                        .is_some()
                {
                    return Err(Error::Binding);
                }
                for &write in &data.init_path_map[k] {
                    let InitLocation::Statement(loc) = data.inits[write].location else {
                        return Err(Error::Binding);
                    };
                    if let Some(&point) = after.get(&loc) {
                        if installs.insert((point, slot, Some(index)), write).is_some() {
                            return Err(Error::Order);
                        }
                    }
                }
                for &moved in &data.path_map[k] {
                    if let Some(&point) = after.get(&data.moves[moved].source) {
                        if !takes.insert((point, slot, Some(index))) {
                            return Err(Error::Order);
                        }
                    }
                }
                todo.push((k, Some(index)));
                child = node.next_sibling;
            }
        }
        for i in 0..children.len() {
            if children[i].path.is_none() {
                children[i].path = members.parent_of(i).and_then(|p| children[p].path);
            }
        }
        for &index in &data.init_path_map[path] {
            let point = match data.inits[index].location {
                InitLocation::Argument(l) if l == var.local => 0,
                InitLocation::Argument(_) => return Err(Error::Binding),
                InitLocation::Statement(loc) => {
                    let Some(&point) = after.get(&loc) else {
                        continue;
                    };
                    point
                }
            };
            if installs.insert((point, slot, None), index).is_some() {
                return Err(Error::Order);
            }
        }
        for &index in &data.path_map[path] {
            if let Some(&point) = after.get(&data.moves[index].source) {
                if !takes.insert((point, slot, None)) {
                    return Err(Error::Order);
                }
            }
        }
        roots.push(Root {
            path,
            installation: None,
            children,
            installed: None,
        });
    }
    if m.points.len() != h.events.len() || !m.points.is_sorted() {
        return Err(Error::Order);
    }
    let mut events = h.events.iter().enumerate().peekable();
    for (step, &loc) in m.path.iter().enumerate() {
        let bad = |slot| Error::Initialization { step, slot };
        uninit.seek_before_primary_effect(loc);
        ever.seek_before_primary_effect(loc);
        if let Some(&prev) = step.checked_sub(1).map(|i| &m.path[i]) {
            if let Some(s) = b[prev.block].statements.get(prev.statement_index) {
                if let StatementKind::StorageDead(local) = s.kind {
                    if let Some(slot) = m.outline.named(local) {
                        let root = &mut roots[slot];
                        if !takes.remove(&(step, slot, None))
                            || data.init_path_map[root.path]
                                .iter()
                                .any(|&k| ever.get().contains(k))
                        {
                            return Err(bad(slot));
                        }
                        root.installation = None;
                        root.installed = None;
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
                    roots[slot].installation = Some(id);
                    for child in &mut roots[slot].children {
                        child.receipt = Some(id);
                    }
                    roots[slot].installed = Some(
                        installs
                            .remove(&(step, slot, None))
                            .ok_or_else(|| bad(slot))?,
                    );
                }
                WriteField {
                    target, ref field, ..
                } => {
                    let slot = target.slot;
                    let root = &mut roots[slot];
                    if root.installation.is_none() {
                        return Err(bad(slot));
                    }
                    let child = root
                        .children
                        .get_mut(field.index)
                        .ok_or_else(|| bad(slot))?;
                    child.written = Some(
                        installs
                            .remove(&(step, slot, Some(field.index)))
                            .ok_or_else(|| bad(slot))?,
                    );
                    for i in m.outline.vars[slot].members.subtree(Some(field.index)) {
                        root.children[i].receipt = Some(id);
                    }
                }
                Read {
                    source,
                    receipt,
                    ref field,
                    mode: Mode::Move,
                } => {
                    let root = &mut roots[source.slot];
                    let index = field.as_ref().map(|s| s.index);
                    if root.installation.is_none() || !takes.remove(&(step, source.slot, index)) {
                        return Err(bad(source.slot));
                    }
                    if let Some(i) = index {
                        if root.children[i].receipt != Some(receipt) {
                            return Err(bad(source.slot));
                        }
                        for j in m.outline.vars[source.slot].members.subtree(Some(i)) {
                            root.children[j]
                                .receipt
                                .take()
                                .ok_or_else(|| bad(source.slot))?;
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
                    if roots[slot].installation.is_none()
                        || roots[slot].children[index].receipt != Some(value)
                    {
                        return Err(bad(slot));
                    }
                    for j in m.outline.vars[slot].members.subtree(Some(index)) {
                        roots[slot].children[j].receipt = None;
                    }
                }
                Drop {
                    value,
                    cause: Cause::Exit(slot) | Cause::Replace(slot),
                } => {
                    if roots[slot].installation.take() != Some(value) {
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
                    let root = &roots[source.slot];
                    let selected = match field {
                        Some(member) if !root.children.is_empty() => {
                            root.children.get(member.index).and_then(|c| c.receipt)
                        }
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
                    if roots[source.slot].installation != Some(receipt) {
                        return Err(bad(source.slot));
                    }
                }
                Empty { slot } if roots[slot].installed.is_some() => return Err(bad(slot)),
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
                        let root = &mut roots[slot];
                        let members = m.outline.vars[slot].owned();
                        let projected = if place.projection.is_empty() {
                            None
                        } else {
                            let (route, _, _) =
                                super::lowered::member(m.tcx, b, place).ok_or_else(|| bad(slot))?;
                            Some(members.index_of(&route).ok_or_else(|| bad(slot))?)
                        };
                        let still_here = match projected {
                            None => root.installation.take().is_some(),
                            Some(i) => {
                                root.installation.is_some() && root.children[i].receipt.is_some()
                            }
                        };
                        if still_here {
                            for j in members.subtree(projected) {
                                if root.children[j].receipt.take().is_some()
                                    && members.leaf(j)
                                    && members[j].drops()
                                {
                                    return Err(bad(slot));
                                }
                            }
                            if members.is_empty() {
                                return Err(bad(slot));
                            }
                        }
                    }
                }
            }
        }
        for (slot, root) in roots.iter().enumerate() {
            // Compare every node's own bit, even at a partial ancestor.
            for child in &root.children {
                let expected = root.installation.is_none() || child.receipt.is_none();
                if expected != uninit.get().contains(child.path.unwrap_or(root.path))
                    || child.written.is_some_and(|k| !ever.get().contains(k))
                {
                    return Err(bad(slot));
                }
            }
            // All normal inits must be accounted for. After the first,
            // the latest one is a witness even after a move. Only
            // StorageDead clears the set for this root on a chain.
            if uninit.get().contains(root.path) != root.installation.is_none()
                || root.installed.is_some_and(|k| !ever.get().contains(k))
                || (step == 0
                    && root.installed.is_none()
                    && data.init_path_map[root.path]
                        .iter()
                        .any(|&k| ever.get().contains(k)))
            {
                return Err(bad(slot));
            }
        }
    }
    if !takes.is_empty() || !installs.is_empty() || events.next().is_some() {
        return Err(Error::Ownership);
    }
    Ok(())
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
        check(&m, &h).unwrap();
        let Borrow {
            source: Place { slot, token },
            ..
        } = h.events[2].action
        else {
            panic!()
        };
        h.events[2].action = Write {
            target: Place { slot, token },
            input: super::Input::Constant,
        };
        assert!(matches!(
            check(&m, &h),
            Err(Error::Initialization { slot: 0, .. })
        ));
    })
}
