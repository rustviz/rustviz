//! The initialization of a pointer, that of the owner and the contents
//! reached through the pointer are different questions. Check every named
//! root against the analyses run by borrowck, even on a silent instruction.
use super::{Check, Error, History, Machine};
use crate::steps::history::{Action::*, Cause, Id, Mode};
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
    children: Vec<Option<MovePathIndex>>,
    missing: Vec<bool>,
    installed: Option<InitIndex>,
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
        let mut children = vec![None; var.members.len()];
        let mut child = data.move_paths[path].first_child;
        while let Some(k) = child {
            let node = &data.move_paths[k];
            let (index, _, _) =
                super::lowered::member(m.tcx, b, node.place).ok_or(Error::Binding)?;
            if node.place.local != var.local
                || node.parent != Some(path)
                || node.first_child.is_some()
                || !data.init_path_map[k].is_empty()
                || children
                    .get_mut(index)
                    .ok_or(Error::Binding)?
                    .replace(k)
                    .is_some()
            {
                return Err(Error::Binding);
            }
            for &moved in &data.path_map[k] {
                if let Some(&point) = after.get(&data.moves[moved].source) {
                    if !takes.insert((point, slot, Some(index))) {
                        return Err(Error::Order);
                    }
                }
            }
            child = node.next_sibling;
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
            if installs.insert((point, slot), index).is_some() {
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
            missing: vec![false; children.len()],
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
                    roots[slot].missing.fill(false);
                    roots[slot].installed =
                        Some(installs.remove(&(step, slot)).ok_or_else(|| bad(slot))?);
                }
                Read {
                    source,
                    receipt,
                    ref field,
                    mode: Mode::Move,
                } => {
                    let root = &mut roots[source.slot];
                    let index = field.as_ref().map(|s| s.index);
                    if root.installation != Some(receipt)
                        || !takes.remove(&(step, source.slot, index))
                    {
                        return Err(bad(source.slot));
                    }
                    if let Some(i) = index {
                        if std::mem::replace(&mut root.missing[i], true) {
                            return Err(bad(source.slot));
                        }
                    } else {
                        if root.missing.contains(&true) {
                            return Err(bad(source.slot));
                        }
                        root.installation = None;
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
                    if root.installation != Some(receipt)
                        || match field {
                            Some(member) if !root.children.is_empty() => {
                                root.missing.get(member.index) != Some(&false)
                            }
                            _ => root.missing.contains(&true),
                        }
                    {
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
                    if let Some(slot) = place.as_local().and_then(|l| m.outline.named(l)) {
                        let root = &mut roots[slot];
                        if root.installation.take().is_some()
                            && (root.missing.is_empty()
                                || m.outline.vars[slot]
                                    .members
                                    .iter()
                                    .zip(&root.missing)
                                    .any(|(member, &gone)| member.drops() && !gone))
                        {
                            return Err(bad(slot));
                        }
                    }
                }
            }
        }
        for (slot, root) in roots.iter().enumerate() {
            // If no child path exists, a separate move was impossible.
            // In that case only the parent's own bit reaches this child.
            for (index, path) in root.children.iter().enumerate() {
                let expected = root.installation.is_none() || root.missing[index];
                if expected != uninit.get().contains(path.unwrap_or(root.path)) {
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
