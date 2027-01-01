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
    full: Option<Id>,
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
        if data.move_paths[path].first_child.is_some() {
            return Err(Error::Binding);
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
                if !takes.insert((point, slot)) {
                    return Err(Error::Order);
                }
            }
        }
        roots.push(Root {
            path,
            full: None,
            installed: None,
        });
    }
    if m.points.len() != h.events.len() || !m.points.is_sorted() {
        return Err(Error::Order);
    }
    // Read installations at their physical points even for unit.
    // An outward delivery can wait through anonymous destructions.
    let point = |id: usize| m.unit_inits.get(&id).copied().unwrap_or(m.points[id]);
    let mut events: Vec<_> = h.events.iter().enumerate().collect();
    if !m.unit_inits.is_empty() {
        events.sort_by_key(|&(id, _)| point(id));
    }
    let mut events = events.into_iter().peekable();
    for (step, &loc) in m.path.iter().enumerate() {
        let bad = |slot| Error::Initialization { step, slot };
        uninit.seek_before_primary_effect(loc);
        ever.seek_before_primary_effect(loc);
        if let Some(&prev) = step.checked_sub(1).map(|i| &m.path[i]) {
            if let Some(s) = b[prev.block].statements.get(prev.statement_index) {
                if let StatementKind::StorageDead(local) = s.kind {
                    if let Some(slot) = m.outline.named(local) {
                        let root = &mut roots[slot];
                        if !takes.remove(&(step, slot))
                            || data.init_path_map[root.path]
                                .iter()
                                .any(|&k| ever.get().contains(k))
                        {
                            return Err(bad(slot));
                        }
                        root.full = None;
                        root.installed = None;
                    }
                }
            }
        }
        while let Some((id, e)) = events.next_if(|&(id, _)| point(id) == step) {
            match e.action {
                Enter { slot }
                | Write {
                    target: super::Place { slot, .. },
                    ..
                } => {
                    roots[slot].full = Some(id);
                    roots[slot].installed =
                        Some(installs.remove(&(step, slot)).ok_or_else(|| bad(slot))?);
                }
                Read {
                    source,
                    receipt,
                    mode: Mode::Move,
                } => {
                    if roots[source.slot].full.take() != Some(receipt)
                        || !takes.remove(&(step, source.slot))
                    {
                        return Err(bad(source.slot));
                    }
                }
                Drop {
                    value,
                    cause: Cause::Exit(slot) | Cause::Replace(slot),
                } => {
                    if roots[slot].full.take() != Some(value) {
                        return Err(bad(slot));
                    }
                }
                Read {
                    source, receipt, ..
                }
                | Borrow {
                    source, receipt, ..
                }
                | Load {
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
                    if roots[source.slot].full != Some(receipt) {
                        return Err(bad(source.slot));
                    }
                }
                Empty { slot } if roots[slot].installed.is_some() => return Err(bad(slot)),
                _ => {}
            }
        }
        for (slot, root) in roots.iter().enumerate() {
            // All normal inits must be accounted for. After the first,
            // the latest one is a witness even after a move. Only
            // StorageDead clears the set for this root on a chain.
            if uninit.get().contains(root.path) != root.full.is_none()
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
