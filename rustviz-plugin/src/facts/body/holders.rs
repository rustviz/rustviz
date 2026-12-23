//! Stage 4 of `body_facts`: direct holder tracing (`DirectHolders` + `installations`),
//! call write sources and strong stores, via-call holder chains and reborrow provenance,
//! `end_provenance`, and drop/region holder attachment onto `BorrowEnd` events.

use super::*;
use super::loans::LoansData;
use super::polonius::PoloniusData;
use super::setup::{BodyEnv, ColumnsData, FlowCursors};

/// Direct holder metadata, call holder maps, drop/region holder sets, and reborrow children.
pub(super) struct HoldersData<'tcx> {
    pub(super) returned_reference_loans: BTreeMap<Location, BTreeSet<usize>>,
    pub(super) closure_result_loans: ClosureResults,
    pub(super) call_holders: BTreeMap<Location, CallHolders>,
    pub(super) published: BTreeSet<usize>,
    pub(super) array_offsets: BTreeMap<u64, BTreeSet<u64>>,
    pub(super) installations: Vec<Installation<'tcx>>,
    pub(super) holder_columns: BTreeMap<usize, Vec<(Place<'tcx>, Place<'tcx>, String)>>,
    pub(super) payload_holders: BTreeMap<String, crate::facts::place_wording::PlacePhrase>,
    pub(super) iterators: Vec<Local>,
    pub(super) tracked_children: BTreeMap<usize, Vec<usize>>,
    pub(super) drop_origins: BTreeMap<Local, Vec<Origin>>,
    pub(super) drop_holders: BTreeMap<usize, BTreeSet<PlaceId>>,
    pub(super) reassign_drop_holders: BTreeMap<Local, BTreeSet<usize>>,
    pub(super) inherited_holders: BTreeMap<usize, BTreeSet<PlaceId>>,
    pub(super) region_holders: BTreeMap<usize, PlaceId>,
}

/// Builds `HolderPath` and `IncomingStores` on the stack in `body_facts` so `DirectHolders`
/// can borrow both for all downstream stages.
pub(super) fn build_holder_stores<'a, 'bwf, 'tcx>(
    env: &'a BodyEnv<'a, 'bwf, 'tcx>,
) -> (crate::facts::holder_path::HolderPath<'a, 'tcx>, crate::facts::repoints::IncomingStores<'a, 'tcx>)
where
    'bwf: 'a,
{
    let tcx = env.tcx;
    let body = env.body;
    let runs = env.runs;
    let cx = env.cx;
    let move_data = env.move_data;
    let addressed = crate::facts::repoints::addressed_slots(tcx, body);
    let source_slots = crate::facts::holder_path::HolderPath {
        tcx, body, runs,
        borrowed_slots: rustc_mir_dataflow::impls::borrowed_locals(body).iter().collect(),
        writable_slots: addressed.iter().map(|p| p.local).collect(),
    };
    let stores = {
        let mut preds: BTreeMap<Location, Vec<Location>> = BTreeMap::new();
        for &loc in cx.rows.row.keys().filter(|l| env.executes_at(l.block)) {
            for next in env.executed_successors(loc) { preds.entry(next).or_default().push(loc); }
        }
        // (fubatch1 item 1: a swap's slots, like every store through a
        // reference that definitely points to one slot, come from
        // `slot_writes`, the rule the value flow uses too.)
        let writes = crate::facts::slot_writes::slot_writes(tcx, body);
        let address_reach = crate::facts::repoints::address_reach(tcx, body);
        crate::facts::repoints::IncomingStores { tcx, body, preds, addressed, address_reach, writes, moves: move_data, memo: Default::default(), order: Default::default() }
    };
    (source_slots, stores)
}

/// Stage 4a: populates `DirectHolders::issues`, traces direct installations into user
/// reference slots across executable blocks, and records `holder_columns` and `payload_holders`.
pub(super) fn collect_direct_holders_and_installations<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    pol_data: &PoloniusData<'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
    source_slots: &'a crate::facts::holder_path::HolderPath<'a, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
) -> (DirectHolders<'a, 'tcx>, HoldersData<'tcx>) {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    let table = bwf.location_table.as_ref();
    let base = pol_data.base;
    let untracked = &pol_data.untracked;
    let loans = &mut loans_data.loans;
    let taken_at = |loan: usize| pol_data.taken_at(env, loan);
    let held_by_place = |place: Place<'tcx>, p: Point| pol_data.held_by_place(env, place, p);
    let published: BTreeSet<usize> = loans.iter().map(|l| l.loan).collect();
    let _ = (table, held_by_place);
    let mut direct = DirectHolders { stores: &stores, paths: &source_slots, tracked: base, issues: BTreeMap::new(), shapes: Default::default(), known: Default::default() };
    for l in loans.iter() {
        let place = if l.loan < base {
            bwf.borrow_set.location_map().get_index(l.loan).map(|(_, bd)| bd.assigned_place())
        } else {
            untracked.get(l.loan - base).map(|u| u.assigned)
        };
        let Some(place) = place else { continue };
        direct.issues.entry(taken_at(l.loan)).or_default().push((place, l.loan));
    }
    let array_offsets = direct_holders::array_offsets(&stores);
    // Pick the drawn column after resolving the projected place. Array
    // elements and enum payloads share the containing value's column.
    let drawn_slot = |p: Place<'tcx>| {
        let (_, skip, _) = cx.names.root(p)?;
        let n = p.projection.iter().skip(skip).position(|step| !matches!(step, ProjectionElem::Field(..)))
            .map_or(p.projection.len(), |n| skip + n);
        let shown = Place { local: p.local, projection: tcx.mk_place_elems(&p.projection[..n]) };
        Some((shown, cx.name(shown)?))
    };
    let mut installations = Vec::new();
    for &bb in body.basic_blocks.reverse_postorder().iter().filter(|bb| runs.contains(bb)) {
        for (i, stmt) in body[bb].statements.iter().enumerate() {
            let StatementKind::Assign(pair) = &stmt.kind else { continue };
            let at = Location { block: bb, statement_index: i };
            let Some(dst) = stores.slot_before(at, pair.0).filter(|p| cx.is_user(*p)) else { continue };
            let mut slots = Vec::new();
            direct_holders::reference_slots(tcx, body, dst, &array_offsets, &mut slots);
            for place in slots {
                let origins = direct.installed(at, place);
                installations.push(Installation {
                    place, occurrence: Occurrence { at, exit: None, successor: None },
                    complete: !origins.unknown && !origins.unpictured && origins.calls.is_empty(),
                    retained: origins.retained, loans: origins.loans,
                });
            }
        }
    }
    for (&at, writes) in &stores.writes.at {
        // (A store through a reference into a slot, `*p = value`, installs
        // what the value carries there, as an assignment to the slot does.)
        if at.statement_index < body[at.block].statements.len() {
            if !runs.contains(&at.block) { continue; }
            for write in writes.iter().filter(|w| cx.is_user(w.slot)) {
                let mut slots = Vec::new();
                direct_holders::reference_slots(tcx, body, write.slot, &array_offsets, &mut slots);
                for place in slots {
                    let origins = direct.installed(at, place);
                    installations.push(Installation {
                        place, occurrence: Occurrence { at, exit: None, successor: None },
                        complete: !origins.unknown && !origins.unpictured && origins.calls.is_empty(),
                        retained: origins.retained, loans: origins.loans,
                    });
                }
            }
            continue;
        }
        let TerminatorKind::Call { target: Some(target), .. } = body[at.block].terminator().kind else { continue };
        if !runs.contains(&at.block) { continue; }
        let occurrence = Occurrence { at, exit: None, successor: Some(target.start_location()) };
        // (A swap's two slots; a replace's slot keeps its via-call holder,
        // `Immutable borrow from b to r (via std::mem::replace)`.)
        if stores.swap_at(at).is_none() { continue; }
        for slot in writes.iter().map(|w| w.slot).filter(|&slot| cx.is_user(slot)) {
            let mut fields = Vec::new();
            direct_holders::reference_slots(tcx, body, slot, &array_offsets, &mut fields);
            for place in fields {
                let origins = direct.reaching(&[occurrence], place);
                installations.push(Installation {
                    place, occurrence,
                    complete: !origins.unknown && !origins.unpictured && origins.calls.is_empty(),
                    retained: origins.retained, loans: origins.loans,
                });
            }
        }
    }
    let opaque = |place| {
        let ty = decl_place_ty(tcx, body, place);
        place.is_indirect() || ty.is_closure()
            || ty.ty_adt_def().is_some_and(|adt| adt.is_box() || adt.is_struct() && !adt.did().is_local())
    };
    // The enclosing column controls liveness; the stored reference slot keeps
    // its exact projection for holder identity and end provenance.
    let mut holder_columns: BTreeMap<usize, Vec<(Place<'tcx>, Place<'tcx>, String)>> = BTreeMap::new();
    let mut payload_holders: BTreeMap<String, crate::facts::place_wording::PlacePhrase> = BTreeMap::new();
    for (&at, issues) in &direct.issues {
        for &(place, loan) in issues {
            let label = if at.is_none() || place.is_indirect() {
                cx.name(place).map(|n| (place, n))
            } else {
                let (_, _, dest) = cx.destination(place, at.unwrap(), 0);
                dest.filter(|&p| opaque(p) && cx.is_user(p)).and_then(|p| cx.name(p).map(|name| (p, name)))
            };
            if let Some(holder) = label {
                if let Some(info) = loans.iter_mut().find(|info| info.loan == loan) {
                    let slot = PlaceId::new(tcx, holder.0);
                    info.direct_holder_focus.get_or_insert_with(|| slot.clone());
                    info.direct_holders.insert(slot);
                }
                holder_columns.entry(loan).or_default().push((holder.0, holder.0, holder.1));
            }
        }
    }
    for install in &installations {
        let Some((shown, name)) = drawn_slot(install.place) else { continue };
        let alias = if install.place.projection.iter().any(|p| matches!(p, ProjectionElem::Downcast(..)))
            && !install.place.projection.iter().any(|p| matches!(p, ProjectionElem::ConstantIndex { .. }))
        {
            // The aggregate may have a payload label even when its only
            // column is the enclosing enum. Omit the variant in that label.
            let projection = tcx.mk_place_elems_from_iter(install.place.projection.iter()
                .filter(|p| !matches!(p, ProjectionElem::Downcast(..))));
            let mut ty = body.local_decls[install.place.local].ty;
            cx.names.locals.get(&install.place.local).map(|root| {
                let alias = crate::facts::places::name_projections(root.clone(), &mut ty, projection.as_slice());
                // (The alias names no Rust place, `o.0` for `o`'s Some
                // payload: what the student reads is the typed payload.)
                if let Some(phrase) = crate::facts::place_wording::spell_phrase(tcx, crate::facts::place_wording::Root::code(root.clone()),
                    body.local_decls[install.place.local].ty, install.place.projection, crate::facts::place_wording::Style::Words) {
                    let words = phrase.to_plain();
                    if let Some(label) = cx.name(install.place) { payload_holders.insert(label, phrase.clone()); }
                    payload_holders.insert(alias.clone(), phrase.clone());
                    payload_holders.insert(words, phrase);
                }
                alias
            })
        } else { None };
        let kind = const_kind(decl_place_ty(tcx, body, install.place));
        let at = install.occurrence.at;
        let held = table.map_or_else(BTreeSet::new, |t| held_by_place(install.place, t.mid_index(at)));
        for &id in install.loans.iter().chain(install.retained.keys().filter(|id| !install.loans.contains(id) && held.contains(id))) {
            let Some(loan) = loans.iter_mut().find(|l| l.loan == id) else { continue };
            let direct = install.loans.contains(&id);
            if loan.lender_place.as_ref() == Some(&PlaceId::new(tcx, install.place)) || !direct && loan.kind != FactBorrowKind::Mut && !install.retained[&id] { continue; }
            if direct {
                loan.holder_stores.push(HolderStore {
                    place: EndPlace::new(tcx, install.place, name.clone()), occurrence: install.occurrence, kind,
                    complete: install.complete,
                });
            }
            // The reference slot is distinct from the column that displays
            // its enclosing value (an enum payload has no separate column).
            let slot = PlaceId::new(tcx, if alias.is_some() { install.place } else { shown });
            loan.direct_holder_focus.get_or_insert_with(|| slot.clone());
            loan.direct_holders.insert(slot);
            let holders = holder_columns.entry(id).or_default();
            if !holders.iter().any(|(_, p, _)| *p == install.place) {
                holders.push((shown, install.place, alias.as_ref().unwrap_or(&name).clone()));
            }
        }
    }
    for loan in loans.iter_mut() {
        for (p, _, _) in holder_columns.get(&loan.loan).into_iter().flatten() {
            loan.direct_locals.insert(p.local);
        }
    }

    let _ = opaque;
    let iterators: Vec<_> = body.local_decls.indices().filter(|l| pol_data.for_iter(*l) && !cx.names.locals.contains_key(l)).collect();
    let holders_data = HoldersData {
        returned_reference_loans: BTreeMap::new(),
        closure_result_loans: ClosureResults::default(),
        call_holders: BTreeMap::new(),
        published,
        array_offsets,
        installations,
        holder_columns,
        payload_holders,
        iterators,
        tracked_children: BTreeMap::new(),
        drop_origins: BTreeMap::new(),
        drop_holders: BTreeMap::new(),
        reassign_drop_holders: BTreeMap::new(),
        inherited_holders: BTreeMap::new(),
        region_holders: BTreeMap::new(),
    };
    (direct, holders_data)
}

/// Whether a place that holds a loan after a call (`after`) got it from the
/// call: it didn't hold it before (`before`), or what it held before was an
/// earlier pass's. (vfix14b NC15: Polonius names a loan by its borrow
/// expression, not by the pass that ran it. In a loop, `keys.push(key)` of
/// `for line in &lines` finds `keys` already holding last pass's borrow of
/// `*key`. Where this pass takes the borrow again on every path to the call
/// (`issue` dominates it) and the place already held the loan before that
/// borrow ran (`held_at`), it held the earlier pass's reference, and the
/// call stores this pass's anew.)
pub(super) fn newly_held_at_call(body: &Body<'_>, call: Location, issue: Option<Location>, before: bool, after: bool,
    held_at: impl FnOnce(Location) -> bool) -> bool {
    after && (!before || issue.is_some_and(|i| i != call && i.dominates(call, body.basic_blocks.dominators()) && held_at(i)))
}

/// Stage 4b: resolves `made_through` reborrow chains, scans calls that store references
/// into writable arguments (`call_holders.stores`), and computes reaching issues for
/// each write source (returning `writable_addresses` for Stage 4c).
pub(super) fn collect_call_write_sources_and_stores<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    pol_data: &PoloniusData<'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    direct: &DirectHolders<'a, 'tcx>,
    holders_data: &mut HoldersData<'tcx>,
) -> Vec<(Location, Place<'tcx>)> {
    let Some(t) = env.bwf.location_table.as_ref() else { return Vec::new() };
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    let typing_env = env.typing_env;
    let base = pol_data.base;
    let untracked = &pol_data.untracked;
    let loans = &mut loans_data.loans;
    let published = &holders_data.published;
    let call_holders = &mut holders_data.call_holders;
    let held_in = |os: &[Origin], p: Point| pol_data.held_in(os, p);
    let held_by_place = |place: Place<'tcx>, p: Point| pol_data.held_by_place(env, place, p);
    let _ = (typing_env, held_in);
    let lmap = bwf.borrow_set.location_map();
    for l in loans.iter_mut() {
        if l.through.is_none() {
            continue;
        }
        let at = if l.loan < base {
            lmap.get_index(l.loan).map(|(loc, bd)| (*loc, bd.borrowed_place()))
        } else {
            untracked.get(l.loan - base).and_then(|u| Some((u.at?, u.place?)))
        };
        let Some((loc, bp)) = at else { continue };
        // The reference it is reached through (`k.1` of `*k.1`): the loans
        // that reference holds, not its local's other fields'. (Only
        // loans listed here: a MIR temporary's isn't.)
        let last_deref = bp.projection.iter().rposition(|e| e == ProjectionElem::Deref).unwrap_or(0);
        let refp = Place { local: bp.local, projection: tcx.mk_place_elems(&bp.projection[..last_deref]) };
        let mut v: Vec<usize> = held_by_place(refp, t.start_index(loc)).into_iter().filter(|x| *x != l.loan && published.contains(x)).collect();
        // When `u.place` already resolved a temporary reborrow (`_9 = copy _2;
        // _6 = &(*_9)`) back to `*_2`, `_2` may already be dead at `loc` while
        // the statement's actual `Rvalue::Ref` local `_9` (or `_2` at its copy
        // site) still carries the underlying loan in Polonius (txfix11: C004).
        if v.is_empty() {
            let actual_refp = body[loc.block].statements.get(loc.statement_index).and_then(|st| {
                let StatementKind::Assign(assign) = &st.kind else { return None };
                let Rvalue::Ref(_, _, actual_bp) = assign.1 else { return None };
                let ld = actual_bp.projection.iter().rposition(|e| e == ProjectionElem::Deref)?;
                Some(Place { local: actual_bp.local, projection: tcx.mk_place_elems(&actual_bp.projection[..ld]) })
            }).unwrap_or(refp);
            if actual_refp != refp {
                v = held_by_place(actual_refp, t.start_index(loc)).into_iter().filter(|x| *x != l.loan && published.contains(x)).collect();
                if v.is_empty() && actual_refp.projection.is_empty() {
                    let mut cur = actual_refp.local;
                    let mut cur_si = loc.statement_index;
                    let mut depth = 0;
                    while v.is_empty() && depth < 4 {
                        depth += 1;
                        let prev = body[loc.block].statements[..cur_si].iter().enumerate().rev().find_map(|(si, st)| {
                            let StatementKind::Assign(assign) = &st.kind else { return None };
                            let (lhs, rhs) = &**assign;
                            if *lhs != Place::from(cur) { return None; }
                            match rhs {
                                Rvalue::Use(Operand::Copy(src) | Operand::Move(src)) | Rvalue::CopyForDeref(src) => Some((si, *src)),
                                _ => None,
                            }
                        });
                        let Some((si, src)) = prev else { break };
                        let def_loc = Location { block: loc.block, statement_index: si };
                        v = held_by_place(src, t.start_index(def_loc)).into_iter().filter(|x| *x != l.loan && published.contains(x)).collect();
                        if src.projection.is_empty() {
                            cur = src.local;
                            cur_si = si;
                        } else {
                            break;
                        }
                    }
                }
            }
        }
        v.sort();
        l.made_through = v;
    }
    let mut callees = std::collections::HashMap::new();
    let mut no_indirect_writes = std::collections::HashMap::new();
    let mut write_sources = Vec::new();
    let mut strong_stores: BTreeMap<_, _> = stores.writes.swaps().into_iter()
        .map(|(at, [left, right])| (at, vec![(left, right), (right, left)]))
        .collect();
    let writable_addresses = crate::facts::call_stores::writable_addresses(body);
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        let term = data.terminator();
        let TerminatorKind::Call { func, args, target: Some(return_to), .. } = &term.kind else { continue };
        if !runs.contains(&bb) || args.len() < 2 { continue; }
        let loc = Location { block: bb, statement_index: data.statements.len() };
        let callee = crate::facts::call_stores::resolved_callee(tcx, body, func.const_fn_def());
        let callee = callee.filter(|_| args.iter().any(|arg| arg.node.place()
            .is_some_and(|p| decl_place_ty(tcx, body, p).is_mutable_ptr())));
        if let Some(def) = callee {
            let writes = callees.entry(def).or_insert_with(|| crate::facts::call_stores::argument_stores(tcx, def));
            for write in writes.iter() {
                let operand = |index: usize| args.get(index).and_then(|a| a.node.place());
                let (Some(dst), Some(source)) = (operand(write.destination), operand(write.source)) else { continue };
                let swap = stores.swap_at(loc);
                let source = if let Some(slots) = swap {
                    slots[write.source]
                } else if let Some(path) = &write.through_source {
                    let p = resolve_write_deref(tcx, body, tcx.mk_place_deref(source));
                    let Some(p) = crate::facts::call_relationships::project(tcx, body, p, path) else { continue };
                    p
                } else {
                    source
                };
                if !decl_place_ty(tcx, body, dst).is_mutable_ptr() { continue; }
                let argument = swap.map_or_else(
                    || resolve_write_deref(tcx, body, tcx.mk_place_deref(dst)),
                    |slots| slots[write.destination],
                );
                let Some(target) = crate::facts::call_relationships::project(tcx, body, argument, &write.projection) else { continue };
                let Some((root, skip, _)) = cx.names.root(target) else { continue };
                let visible = column_projection(body, target, skip);
                if !visible && swap.is_none() { continue; }
                let holder = if visible { cx.name(target).unwrap_or_default() } else { String::new() };
                if write.replaces && !target.is_indirect() && swap.is_none() {
                    strong_stores.entry(loc).or_default().push((target, source));
                }
                let kept = held_by_place(target, t.mid_index(loc));
                let carried = held_by_place(source, t.start_index(loc));
                let ids: BTreeSet<_> = kept.intersection(&carried).filter(|id| published.contains(id)).copied().collect();
                if !ids.is_empty() || swap.is_some() && decl_place_ty(tcx, body, source).is_ref() {
                    let sibling_use = target.projection.iter().enumerate().skip(skip).any(|(i, elem)| {
                        if !matches!(elem, ProjectionElem::Field(..)) { return false; }
                        let prefix = Place { local: target.local, projection: tcx.mk_place_elems(&target.projection[..i]) };
                        match decl_place_ty(tcx, body, prefix).kind() {
                            TyKind::Tuple(fields) => fields.len() > 1,
                            TyKind::Adt(def, _) if def.is_struct() => def.non_enum_variant().fields.len() > 1,
                            _ => false,
                        }
                    });
                    let source_name = cx.names.root(source)
                        .filter(|(_, skip, _)| column_projection(body, source, *skip))
                        .and_then(|_| cx.name(source))
                        .or_else(|| {
                            write.through_source.as_ref().filter(|path| path.is_empty())?;
                            let p = resolve_temp_deref(tcx, body, tcx.mk_place_deref(operand(write.source)?));
                            // A pattern binding can expose a slot that has no
                            // column of its own. Name the dereferenced binding.
                            (p.projection.as_slice() == [ProjectionElem::Deref]
                                && body.local_decls[p.local].is_user_variable()
                                && body.local_decls[p.local].ty.is_ref()).then(|| cx.name(p)).flatten()
                        });
                    let stores = &mut call_holders.entry(loc).or_default().stores;
                    write_sources.push((loc, stores.len(), source, swap.is_some()));
                    stores.push(CallStore {
                        argument: write.source,
                        destination_argument: write.destination,
                        source: EndPlace::new(tcx, source, source_name.unwrap_or_default()),
                        target_argument: EndPlace::new(tcx, argument, if visible { cx.name(argument).unwrap_or_default() } else { String::new() }),
                        destination: EndPlace::new(tcx, target, holder),
                        holder_place: PlaceId::new(tcx, Place { local: target.local, projection: tcx.mk_place_elems(&target.projection[..skip]) }),
                        holder: root,
                        sibling_use,
                        loans: ids,
                        replaces: write.replaces,
                        guaranteed: write.guaranteed && (!write.iterator || nonempty_extend_input(&cx, loc, source)),
                        iterator: write.iterator,
                        through_source: write.through_source.is_some(),
                        reference_value: decl_place_ty(tcx, body, source).is_ref(),
                        exact: write.exact,
                        effective_loan: None,
                    });
                }
            }
        }
        let Some((receiver, inputs)) = args.split_first() else { continue };
        let Some((method, _)) = func.const_fn_def() else { continue };
        if tcx.opt_associated_item(method).is_none_or(|item| !item.is_method()) { continue; }
        let Some(p) = receiver.node.place() else { continue };
        let TyKind::Ref(_, inner, m) = decl_place_ty(tcx, body, p).kind() else { continue };
        if !m.is_mut() || inputs.is_empty() { continue; }
        let regions = regions_of(*inner);
        if regions.is_empty() { continue; }
        let dest = resolve_temp_deref(tcx, body, tcx.mk_place_deref(p));
        let Some(name) = cx.name(dest) else { continue };
        // The referent's origins at the call include its instantiated
        // lifetime constraints, even if the receiver is dead on return.
        let retained = held_in(&regions, t.mid_index(loc));
        let before = held_by_place(dest, t.start_index(loc));
        let after = held_by_place(dest, t.start_index(Location { block: *return_to, statement_index: 0 }));
        let tied = crate::facts::call_stores::receiver_ties(tcx, body, func.const_fn_def());
        let mut stored = Vec::new();
        for (index, arg) in inputs.iter().enumerate() {
            let Some(place) = arg.node.place() else { continue };
            let ty = decl_place_ty(tcx, body, place);
            let carried = held_by_place(place, t.start_index(loc));
            let ids: Vec<_> = carried.intersection(&retained).copied()
                .filter(|id| loans.iter().any(|l| l.loan == *id && matches!(l.source, LoanSource::Borrow | LoanSource::Caller | LoanSource::Untracked)))
                .collect();
            // A direct borrow operand has a known target, even if that
            // target itself holds other loans (e.g. push(&x), x: &T).
            // A call result need not identify a single referent.
            let direct = |id: usize| {
                if id < base {
                    bwf.borrow_set.location_map().get_index(id).is_some_and(|(_, bd)| bd.assigned_place() == place)
                } else {
                    untracked.get(id - base).is_some_and(|u| u.assigned == place)
                }
            };
            #[expect(clippy::disallowed_methods, reason = "only tests membership among MIR destinations")]
            let literal = cx.vec_results.values().any(|(_, result)| *result == place);
            let direct_operand = ty.is_ref() && ids.iter().any(|&id| direct(id));
            let shared = matches!(ty.kind(), TyKind::Ref(_, _, m) if !m.is_mut());
            for &id in &ids {
                let exclusive = loans.iter().any(|l| l.loan == id && l.kind == FactBorrowKind::Mut);
                if direct_operand && !direct(id) && !exclusive { continue; }
                let operand = if shared && (!direct_operand || exclusive) {
                    StoredOperand::SharedReference
                } else if ty.is_mutable_ptr() && !inner.walk().filter_map(|a| a.as_type()).any(|t|
                    tcx.erase_and_anonymize_regions(t) == tcx.erase_and_anonymize_regions(ty)) {
                    StoredOperand::Carrier
                } else if !ty.is_ref() && !ty.is_closure() && !literal &&
                    (!matches!(ty.kind(), TyKind::Array(..) | TyKind::Tuple(..)) || ids.len() > 1) {
                    // E.g. extend with a filtered iterator: the receiver
                    // keeps the loan even if no element was yielded.
                    StoredOperand::Carrier
                } else {
                    StoredOperand::Direct
                };
                // A shared reborrow through a shared reference can outlive
                // that binding. Follow the loan it actually points through.
                let mut stack = vec![id];
                let issued = if id < base { bwf.borrow_set.location_map().get_index(id).map(|(l, _)| *l) }
                    else { untracked.get(id - base).and_then(|u| u.at) };
                let newly_held = newly_held_at_call(body, loc, issued, before.contains(&id), after.contains(&id),
                    |i| held_by_place(dest, t.start_index(i)).contains(&id));
                let signature_tied = tied.contains(&(index + 1));
                if !newly_held && !signature_tied { continue; }
                let mut visited = BTreeSet::new();
                while let Some(source) = stack.pop() {
                    if !visited.insert(source) { continue; }
                    let Some(l) = loans.iter().find(|l| l.loan == source) else { continue };
                    if l.source == LoanSource::Untracked && l.implicit && l.through.is_some() && !l.made_through.is_empty() {
                        stack.extend(l.made_through.iter().copied());
                    } else if matches!(l.source, LoanSource::Borrow | LoanSource::Caller | LoanSource::Untracked) {
                        let operand = if shared && l.kind == FactBorrowKind::Mut { StoredOperand::SharedReference } else { operand };
                        stored.push(ReceiverLoan { loan: source, argument: index + 1, operand, newly_held, signature_tied });
                    }
                }
            }
        }
        if !stored.is_empty() {
            let unchanged = callee.is_some_and(|def| *no_indirect_writes.entry(def).or_insert_with(||
                crate::facts::call_stores::no_indirect_writes(tcx, def)));
            let entry = call_holders.entry(loc).or_default();
            let vec_method = callee.and_then(|def| crate::facts::call_stores::vec_method(tcx, def));
            let extends_vec = vec_method.is_some_and(|name| name.as_str() == "extend");
            let stored_arguments = stored.iter().filter_map(|loan| {
                let arg = inputs.get(loan.argument - 1)?.node.place()?;
                let known_vec_write = vec_method.is_some_and(|name| matches!(name.as_str(), "push" | "insert"))
                    || extends_vec && nonempty_extend_input(&cx, loc, arg);
                let proved_write = entry.stores.iter().any(|write|
                    write.guaranteed && write.destination_argument == 0 && write.argument == loan.argument
                        && write.loans.contains(&loan.loan));
                (known_vec_write || proved_write).then_some(loan.argument)
            }).collect();
            let stored_exact = stored.iter().filter_map(|loan| {
                let pushed = vec_method.is_some_and(|name| matches!(name.as_str(), "push" | "insert"));
                let proved_exact = entry.stores.iter().any(|write|
                    write.guaranteed && write.exact && write.destination_argument == 0 && write.argument == loan.argument
                        && write.loans.contains(&loan.loan));
                (pushed || proved_exact).then_some(loan.argument)
            }).collect();
            entry.receiver = Some(ReceiverHolds {
                place: EndPlace::new(tcx, dest, name),
                loans: stored,
                unchanged,
                stored_arguments,
                stored_exact,
                extends_vec,
                operands: Vec::new(),
            });
        }
    }
    for (loc, index, source, swap) in write_sources {
        if !decl_place_ty(tcx, body, source).is_ref() { continue; }
        let loan = swap.then(|| direct.before(loc, source).definite_loan()).flatten().or_else(|| {
            let issue = crate::facts::call_stores::reaching_issue(tcx, body, &runs, loc, source, &strong_stores, &writable_addresses)?;
            loans.iter().find(|loan| loan.issue == Some(issue)).map(|loan| loan.loan)
        });
        let store = &mut call_holders.get_mut(&loc).unwrap().stores[index];
        store.effective_loan = loan.filter(|loan| swap || store.loans.contains(loan));
    }

    writable_addresses
}

/// Stage 4c: records returned-reference and closure-result loans at calls and computes
/// each loan's `via_call` carrier chains (plus `tracked_children` for reborrows).
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_call_holder_chains_and_reborrows<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    cols: &ColumnsData<'tcx>,
    pol_data: &mut PoloniusData<'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    direct: &DirectHolders<'a, 'tcx>,
    holders_data: &mut HoldersData<'tcx>,
    writable_addresses: &[(Location, Place<'tcx>)],
) {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    let columns = &cols.columns;
    let synth = &cols.synth;
    let mut call_relationships = std::mem::take(&mut pol_data.call_relationships);
    let base = pol_data.base;
    let untracked = &pol_data.untracked;
    let pol = &pol_data.pol;
    let spol = &pol_data.spol;
    let for_loops = &pol_data.for_loops;
    let loans = &mut loans_data.loans;
    let published = &holders_data.published;
    let holder_columns = &mut holders_data.holder_columns;
    let call_holders = &mut holders_data.call_holders;
    let returned_reference_loans = &mut holders_data.returned_reference_loans;
    let closure_result_loans = &mut holders_data.closure_result_loans;
    let held_in = |os: &[Origin], p: Point| pol_data.held_in(os, p);
    let held_by = |local: Local, p: Point| pol_data.held_by(local, p);
    let held_by_place = |place: Place<'tcx>, p: Point| pol_data.held_by_place(env, place, p);
    let _ = (for_loops, stores, columns, synth, pol, spol, held_in);
    if let Some(t) = env.bwf.location_table.as_ref() {
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if !runs.contains(&bb) { continue; }
        let term = data.terminator();
        let TerminatorKind::Call { func, args, destination, target: Some(return_to), .. } = &term.kind else { continue };
        let loc = Location { block: bb, statement_index: data.statements.len() };
        let successor = Location { block: *return_to, statement_index: 0 };
        let before = t.start_index(loc);
        let after = t.start_index(successor);
        let dest_ty = decl_place_ty(tcx, body, *destination);
        if dest_ty.is_ref() && func.const_fn_def().is_some_and(|(def, _)| tcx.is_diagnostic_item(rustc_span::Symbol::intern("mem_replace"), def)) {
            let prior = stores.writes.at(loc).iter()
                .find(|w| matches!(w.from, crate::facts::slot_writes::WriteFrom::Argument(_))).map(|w| w.slot)
                .and_then(|slot| direct.before(loc, slot).definite_loan())
                .and_then(|loan| bwf.borrow_set.location_map().get_index(loan))
                .map(|(_, borrow)| borrow.borrowed_place());
            if let Some(call) = call_relationships.calls.iter_mut().find(|call| call.location == loc) {
                call.return_lender = prior.and_then(|place| Some(EndPlace::new(tcx, place, cx.name(place)?)));
            }
        }
        let returned = held_by_place(*destination, after);
        let stored = if cx.name(*destination).is_some() {
            Some((*destination, loc))
        } else {
            call_result_store(&cx, *destination, successor, &writable_addresses)
        };
        if let Some((holder, arrival)) = stored {
            let slots = columns.iter().chain(synth).filter_map(|(_, place, name)| {
                if place.local != holder.local { return None; }
                let fields = place.projection.strip_prefix(holder.projection.as_slice())?;
                let source = destination.project_deeper(fields, tcx);
                let loans = held_in(&regions_of(decl_place_ty(tcx, body, source)), after)
                    .intersection(&published).copied().collect();
                Some(CallHolderSlot { place: EndPlace::new(tcx, *place, name.clone()), loans })
            }).collect();
            call_holders.entry(loc).or_default().result = Some(CallHolderResult {
                destination: EndPlace::new(tcx, holder, cx.name(holder).unwrap_or_default()),
                arrival,
                slots,
                argument_loans: args.iter().filter_map(|arg| arg.node.place())
                    .flat_map(|place| held_by_place(place, before))
                    .filter(|loan| published.contains(loan)).collect(),
            });
        }
        if let TyKind::Ref(region, ..) = *dest_ty.kind() {
            if destination.as_local().is_some_and(|l| cx.names.locals.contains_key(&l)) {
                if let Some(vid) = region_vid(region) {
                    let held = held_in(&[Origin::from(vid)], t.start_index(return_to.start_location()));
                    if !held.is_empty() { returned_reference_loans.insert(loc, held); }
                }
            }
            continue;
        }
        if dest_ty.is_closure() { continue; }
        if !args.iter().filter_map(|a| a.node.place()).any(|p| decl_place_ty(tcx, body, p).is_closure()) { continue; }
        // Even a call with no retained loan is a distinct occurrence
        // of a repeated guard. One recoverable result cannot identify
        // the HIR expression if another occurrence has no result facts.
        let sites = closure_result_loans.entry(body.location_to_hir_id(loc)).or_default()
            .entry(destination.local).or_default();
        sites.push(None);
        if returned.is_empty() { continue; }
        let mut captured = BTreeSet::new();
        let mut ordinary = BTreeSet::new();
        for arg in args {
            let Some(operand) = arg.node.place() else { continue };
            let TyKind::Closure(def, args) = *decl_place_ty(tcx, body, operand).kind() else {
                ordinary.extend(held_by_place(operand, before));
                continue;
            };
            let output = args.as_closure().sig().skip_binder().output();
            let TyKind::Ref(region, ..) = *output.kind() else { continue };
            let Some(origin) = region_vid(region) else { continue };
            if dest_ty.walk().any(|a| a.as_type().is_some_and(|ty|
                matches!(ty.kind(), TyKind::Closure(d, _) if *d == def))) { continue; }
            // The outer origin names the reference the closure can
            // return. For `&mut slot` it carries the loan of the slot,
            // while the inner origin carries the slot's own reference.
            captured.extend(held_in(&[Origin::from(origin)], before).intersection(&held_by_place(operand, before)).copied());
        }
        if captured.is_disjoint(&returned) { continue; }
        let Some((holder, arrival)) = stored else { continue };
        let (Some(_), Some(&row)) = (cx.name(holder), cx.rows.row.get(&arrival)) else { continue };
        let mut holders = BTreeMap::new();
        for (_, place, name) in columns.iter().chain(synth) {
            if place.local != holder.local { continue; }
            let Some(fields) = place.projection.strip_prefix(&holder.projection[..]) else { continue };
            let Some(ty) = fields.iter().try_fold(dest_ty, |ty, field| {
                let ProjectionElem::Field(index, _) = field else { return None };
                match ty.kind() {
                    TyKind::Tuple(tys) => tys.get(index.index()).copied(),
                    TyKind::Adt(def, args) if def.is_struct() =>
                        def.non_enum_variant().fields.get(*index).map(|fd| crate::facts::type_parts::field_ty(tcx, body, fd, args)),
                    _ => None,
                }
            }) else { continue };
            // Consult this field's own origins. A field without origins
            // cannot carry the loans of a sibling field.
            let returned = held_in(&regions_of(ty), after);
            let loans: BTreeSet<_> = returned.intersection(&captured).filter(|id| published.contains(id)).copied().collect();
            if !loans.is_empty() {
                let argument_loans = returned.intersection(&ordinary).filter(|id| published.contains(id)).copied().collect();
                holders.insert(name.clone(), ClosureResultHolder { loans, argument_loans });
            }
        }
        if !holders.is_empty() {
            *sites.last_mut().unwrap() = Some(ClosureResultLoans {
                call_location: loc, destination: destination.local, holder: holder.local, arrival, row, holders,
            });
        }
    }
    closure_result_loans.retain(|_, sites| sites.values().flatten().any(Option::is_some));
    // Holders by a call's result. Per loan, the locals that carry it as
    // their value (`copy`: the reference itself, through copies, moves
    // and field reads; `call`: out of a call's result), and those that
    // are a reference to a carrier (`&iter`, which a call like `next`
    // may read it out of). A reborrow through a carrier (`&*r`) is a
    // loan of its own (`made_through`), not carried.
    let lmap = bwf.borrow_set.location_map();
    for l in loans.iter_mut() {
        let first: Option<Local> = if l.loan < base {
            lmap.get_index(l.loan).map(|(_, bd)| bd.assigned_place().local)
        } else {
            untracked.get(l.loan - base).map(|u| u.param.unwrap_or(u.assigned.local))
        };
        let Some(first) = first else { continue };
        // 0: copy carrier, 1: call carrier, 2: reference to a carrier.
        let mut how: BTreeMap<Local, u8> = BTreeMap::new();
        // Where a call carrier got it (to name the fields that hold it).
        let mut got_at: BTreeMap<Local, Point> = BTreeMap::new();
        // (lfS: the locals that carry it out of a std deref coercion's
        // result, `let r: &str = &s`, and their copies: the holder
        // facts (`direct_holders`) prove they hold it, and the call's
        // carrier names them too, for the borrow's arrow.)
        let mut deref_carried: BTreeSet<Local> = BTreeSet::new();
        how.insert(first, 0);
        let mut changed = true;
        let mut rounds = 0;
        while changed && rounds < 64 {
            changed = false;
            rounds += 1;
            for &bb in body.basic_blocks.reverse_postorder() {
                if !runs.contains(&bb) {
                    continue;
                }
                let data = &body.basic_blocks[bb];
                let mut set = |how: &mut BTreeMap<Local, u8>, local: Local, k: u8, at: Point| {
                    // (A copy beats a call result, which beats a reference.)
                    let e = how.entry(local).or_insert(u8::MAX);
                    if k < *e {
                        *e = k;
                        changed = true;
                        got_at.insert(local, at);
                    }
                };
                for (i, st) in data.statements.iter().enumerate() {
                    let loc = Location { block: bb, statement_index: i };
                    let StatementKind::Assign(asg) = &st.kind else { continue };
                    let (lhs, rv) = &**asg;
                    let no_deref = |p: &Place<'tcx>| !p.projection.iter().any(|e| e == ProjectionElem::Deref);
                    let through_ref = |p: &Place<'tcx>| {
                        p.projection.iter().enumerate().any(|(i, e)| {
                            e == ProjectionElem::Deref && {
                                let base = Place { local: p.local, projection: tcx.mk_place_elems(&p.projection[..i]) };
                                !decl_place_ty(tcx, body, base).is_box()
                            }
                        })
                    };
                    let gets = held_by(lhs.local, t.mid_index(loc)).contains(&l.loan);
                    let carried = |how: &BTreeMap<Local, u8>, p: &Place<'tcx>| -> Option<u8> {
                        let k = *how.get(&p.local)?;
                        (gets && k < 2 && no_deref(p) && held_by(p.local, t.start_index(loc)).contains(&l.loan)).then_some(k)
                    };
                    match rv {
                        // (A store through a reference, `*z = &c`, puts it in
                        // what z points to; z's own value stays the same. A
                        // Box's contents are its own: `vec![&row]`.)
                        Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Cast(_, Operand::Copy(p) | Operand::Move(p), _) if !through_ref(lhs) => {
                            if let Some(k) = carried(&how, p) {
                                set(&mut how, lhs.local, k, t.mid_index(loc));
                                if deref_carried.contains(&p.local) { deref_carried.insert(lhs.local); }
                            } else if p.projection.first() == Some(&ProjectionElem::Deref)
                                && !cx.names.locals.contains_key(&p.local)
                                && gets
                                && held_by(p.local, t.start_index(loc)).contains(&l.loan)
                            {
                                // A reference copied out of a dereferenced call-result
                                // temporary (`let r = refs[0];`, where `Index::index`
                                // returns `&&T` into a temporary and `r = *_tmp` copies
                                // the `&T` out).
                                if let Some(k) = how.get(&p.local).copied().filter(|&k| k < 2) {
                                    set(&mut how, lhs.local, k, t.mid_index(loc));
                                    if deref_carried.contains(&p.local) { deref_carried.insert(lhs.local); }
                                }
                            }
                        }
                        Rvalue::Aggregate(_, ops) if !through_ref(lhs) => {
                            for o in ops {
                                if let Operand::Copy(p) | Operand::Move(p) = o {
                                    if let Some(k) = carried(&how, p) {
                                        set(&mut how, lhs.local, k, t.mid_index(loc));
                                        if deref_carried.contains(&p.local) { deref_carried.insert(lhs.local); }
                                    }
                                }
                            }
                        }
                        Rvalue::Ref(_, _, p) if lhs.projection.is_empty() => {
                            if carried(&how, p).is_some() {
                                set(&mut how, lhs.local, 2, t.mid_index(loc));
                            } else if p.projection.first() == Some(&ProjectionElem::Deref)
                                && !cx.names.locals.contains_key(&p.local)
                                && gets
                                && held_by(p.local, t.start_index(loc)).contains(&l.loan)
                            {
                                // A MIR temporary reborrowed to pass it on
                                // (`holder(&*m)`'s argument) or a part of
                                // what it points to (`[x, ..] =
                                // v.as_slice()`): no loan of its own.
                                if let Some(k) = how.get(&p.local).copied() {
                                    set(&mut how, lhs.local, k, t.mid_index(loc));
                                    if deref_carried.contains(&p.local) { deref_carried.insert(lhs.local); }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if let TerminatorKind::Call { args, destination, target: Some(tb), .. } = &data.terminator().kind {
                    let loc = Location { block: bb, statement_index: data.statements.len() };
                    let given = args.iter().any(|a| match &a.node {
                        Operand::Copy(p) | Operand::Move(p) => {
                            how.contains_key(&p.local) && held_by(p.local, t.start_index(loc)).contains(&l.loan)
                        }
                        _ => false,
                    });
                    let after = Location { block: *tb, statement_index: 0 };
                    if given && held_by(destination.local, t.start_index(after)).contains(&l.loan) {
                        // A local callee may return the actual reference
                        // operand unchanged. Its signature alone would
                        // only establish that the result keeps the loan.
                        let forwarded = call_relationships.call(loc)
                            .filter(|call| call.kind == crate::facts::call_relationships::CallKind::Direct)
                            .and_then(|call| call.return_sources.as_ref())
                            .and_then(|sources| {
                                use crate::facts::call_relationships::ReturnSource;
                                let mut sources = sources.iter();
                                let ReturnSource::Input { index, projection, string_contents: false, within: false } = sources.next()? else {
                                    return None;
                                };
                                if !projection.is_empty() || sources.next().is_some() { return None; }
                                args.get(*index)?.node.place()
                            })
                            .is_some_and(|src| {
                                let ty = destination.ty(&body.local_decls, tcx).ty;
                                destination.projection.is_empty() && src.projection.is_empty()
                                    && ty.is_ref() && tcx.erase_and_anonymize_regions(ty)
                                        == tcx.erase_and_anonymize_regions(src.ty(&body.local_decls, tcx).ty)
                                    && how.get(&src.local) == Some(&0)
                                    && held_by(src.local, t.start_index(loc)).contains(&l.loan)
                            });
                        set(&mut how, destination.local, u8::from(!forwarded), t.start_index(after));
                        if direct_holders::std_deref_argument(tcx, body, loc).is_some() { deref_carried.insert(destination.local); }
                    }
                    // Stored into a `&mut` argument's referent (`v.extend([&p.0])`,
                    // `v.push(r)`): the variable it points to holds it now.
                    if given {
                        for a in args.iter() {
                            let (Operand::Copy(p) | Operand::Move(p)) = &a.node else { continue };
                            if !p.projection.is_empty() || !matches!(body.local_decls[p.local].ty.kind(), TyKind::Ref(_, _, m) if m.is_mut()) {
                                continue;
                            }
                            let target = resolve_temp_deref(tcx, body, tcx.mk_place_deref(*p));
                            // (`v.push(r)`: v; through a `&mut` variable
                            // `vr.push(r)`: vr, whose referent keeps it.)
                            let whole = target.projection.is_empty() || (target.projection.len() == 1 && target.projection[0] == ProjectionElem::Deref);
                            if target.local == p.local || !whole {
                                continue;
                            }
                            let u = target.local;
                            if newly_held_at_call(body, loc, l.issue, held_by(u, t.start_index(loc)).contains(&l.loan),
                                held_by(u, t.start_index(after)).contains(&l.loan), |i| held_by(u, t.start_index(i)).contains(&l.loan)) {
                                set(&mut how, u, 1, t.start_index(after));
                            }
                        }
                    }
                }
            }
        }
        // A temporary that keeps a call's result past its row (a `for`
        // loop's hidden iterator over `s.chars()`): "<temp>".
        let anon = how.iter().filter(|(local, k)| {
            **k == 1 && !cx.names.locals.contains_key(*local) && **local != RETURN_PLACE && {
                let from = got_at.get(local).map(|p| cx.row_of(t.to_location(*p)));
                cx.rows.row.iter().any(|(loc, row)| Some(*row) != from && held_by(**local, t.start_index(*loc)).contains(&l.loan))
            }
        }).map(|(local, _)| PlaceId::local(*local));
        // (Also when a variable holds the loan too: the `for` loop's
        // iterator over a parameter `xs` keeps it while `xs` does.)
        l.via_call.extend(anon);
        for (local, k) in &how {
            let Some(n) = cx.names.locals.get(local) else { continue };
            let root_direct = holder_columns.get(&l.loan).is_some_and(|places|
                places.iter().any(|(p, _, _)| p.local == *local)) && !deref_carried.contains(local);
            if root_direct || l.lender_place.as_ref() == Some(&PlaceId::local(*local)) {
                continue;
            }
            if *k == 0 && !matches!(body.local_decls[*local].ty.kind(), TyKind::Ref(..) | TyKind::Tuple(..) | TyKind::Array(..))
                && !body.local_decls[*local].ty.ty_adt_def().is_some_and(|def| def.is_struct() && def.did().is_local() || def.is_enum())
            {
                l.direct_locals.insert(*local);
                l.direct_holder_focus.get_or_insert_with(|| PlaceId::local(*local));
                l.direct_holders.insert(PlaceId::local(*local));
                holder_columns.entry(l.loan).or_default().push((Place::from(*local), Place::from(*local), n.clone()));
            }
            if *k != 1 {
                continue;
            }
            // The fields whose types carry it (`t.0` and `t.1` of `pair(&mut
            // a, &mut b)`), else the variable.
            let mut names = Vec::new();
            if let Some(at) = got_at.get(local) {
                let with: BTreeSet<Origin> = [pol.as_deref(), spol.as_ref()]
                    .into_iter()
                    .flatten()
                    .filter_map(|o| o.origin_contains_loan_at.get(at))
                    .flat_map(|m| m.iter().filter(|(_, ls)| ls.contains(&BorrowIndex::from_usize(l.loan))).map(|(o, _)| *o))
                    .collect();
                field_paths_with(tcx, body, Place::from(*local), &with, 0, &mut names);
            }
            if names.is_empty() {
                names.push(PlaceId::local(*local));
            }
            l.via_call.extend(names);
        }
    }

    }
    pol_data.call_relationships = call_relationships;
    let mut tracked_children = BTreeMap::<usize, Vec<usize>>::new();
    for child in loans.iter().filter(|l| l.source == LoanSource::Borrow) {
        for &parent in &child.made_through { tracked_children.entry(parent).or_default().push(child.loan); }
    }
    holders_data.tracked_children = tracked_children;
}

/// Stage 4d: resolves the exact holder provenance (`places`, `transfers`, `caller_slot`,
/// `exact`, `retained`, `proofs`, `operands`, and `(inherited, region_only)`) for a single
/// borrow-end or holder-end location `loc` and loan `bi`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn compute_end_provenance<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    cols: &ColumnsData<'tcx>,
    pol_data: &PoloniusData<'tcx>,
    loans_data: &LoansData<'_, 'tcx>,
    source_slots: &'a crate::facts::holder_path::HolderPath<'a, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    direct: &DirectHolders<'a, 'tcx>,
    holders_data: &HoldersData<'tcx>,
    flow: &mut Flow<'_, '_, 'tcx>,
    loc: Location,
    bi: BorrowIndex,
    li: &LoanInfo,
    only: Option<Place<'tcx>>,
    repoint: bool,
) -> (
    Vec<EndPlace>,
    Vec<Vec<HolderStep>>,
    Option<EndPlace>,
    Vec<EndPlace>,
    BTreeSet<EndPlace>,
    Vec<HolderEndProof>,
    Vec<EndPlace>,
    (Vec<PlaceId>, Option<PlaceId>),
) {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    let move_data = env.move_data;
    let table = bwf.location_table.as_ref();
    let columns = &cols.columns;
    let synth = &cols.synth;
    let base = pol_data.base;
    let untracked = &pol_data.untracked;
    let pol = &pol_data.pol;
    let spol = &pol_data.spol;
    let unused = &loans_data.unused;
    let holder_columns = &holders_data.holder_columns;
    let iterators = &holders_data.iterators;
    let tracked_children = &holders_data.tracked_children;
    let out_for = |loan: BorrowIndex| pol_data.out_for(loan);
    let held_in = |os: &[Origin], p: Point| pol_data.held_in(os, p);
    let held_by_place = |place: Place<'tcx>, p: Point| pol_data.held_by_place(env, place, p);
    let executes_at = |block| env.executes_at(block);
    let executed_successors = |loc: Location| env.executed_successors(loc);
    let _ = (runs, columns, synth, pol, spol, unused, source_slots, stores, out_for, held_in, executes_at, executed_successors);
    let caller_slot = bi.index().checked_sub(base).and_then(|id| untracked[id].param).and_then(|param| {
        // A mutable binding may already contain a different reference.
        if body.local_decls[param].mutability.is_mut() { return None; }
        let mpi = move_data.rev_lookup.find_local(param)?;
        (flow.state(&[loc], false, mpi).history() == Init::Own)
            .then(|| EndPlace::new(tcx, Place::from(param), cx.names.locals[&param].clone()))
    });
    let mut places = BTreeSet::new();
    let mut transfers = BTreeSet::new();
    let mut exact = BTreeSet::new();
    let mut retained = BTreeSet::new();
    let mut proofs = BTreeSet::new();
    let mut operands = BTreeSet::new();
    let mut inherited = Vec::new();
    // The loan's own whole variable, given another reference, when no
    // other place carries the loan here: only its lifetime keeps it.
    let mut region_only = None;
    if let Some(t) = table {
        let issued = if bi.index() < base {
            bwf.borrow_set.location_map().get_index(bi.index()).map(|(at, _)| *at)
        } else {
            untracked[bi.index() - base].at
        };
        let tested = only.is_none().then(|| source_slots.discriminant_input(loc)).flatten();
        // Stores through references can leave a loan in a container
        // that was never a direct assignment target. Its own origin
        // must still carry this loan at the discriminant or its input.
        let can_name = |p: Place<'tcx>| {
            let id = PlaceId::new(tcx, p);
            li.via_call.contains(&id) || tested.is_some() && li.holders.contains(&id)
        };
        let direct_slots = holder_columns.get(&li.loan).map(Vec::as_slice).unwrap_or(&[]);
        // A reborrow made through this loan that the compiler has already
        // killed (`n = &mut *w2` once w2's storage ends) no longer gives
        // the parent back: the reborrow's holder keeps the parent loan
        // through its own lifetime, so its slots name this loan too.
        let at_point = t.start_index(loc);
        let children = tracked_children.get(&li.loan).map(Vec::as_slice).unwrap_or(&[]);
        let child_slots: Vec<(Place<'tcx>, Place<'tcx>, String)> = children.iter().copied()
            .filter(|&c| out_for(BorrowIndex::from_usize(c))
                .is_some_and(|o| !o.loans_in_scope_at(at_point).contains(&BorrowIndex::from_usize(c))))
            .flat_map(|c| holder_columns.get(&c).into_iter().flatten().cloned()).collect();
        // A reference variable given another reference (`gx8 = &d8` after
        // `s8 = &*gx8`) no longer holds this loan's reference; its single
        // lifetime may still cover the loan, but another place carrying
        // the loan holds the reference. With `repoint`, such a whole
        // variable is not named and the other carriers are (the caller
        // falls back when none is found).
        let repointed = |slot: Place<'tcx>| {
            if !slot.projection.is_empty() { return false; }
            let value = direct.before(loc, slot);
            !value.unknown && value.calls.is_empty() && !value.loans.is_empty()
                && !value.loans.contains(&li.loan) && !value.retained.contains_key(&li.loan)
                && !value.loans.iter().any(|id| children.contains(id))
        };
        let slots_repointed = repoint && !direct_slots.is_empty() && direct_slots.iter().all(|(slot, _, _)| repointed(*slot));
        let own_slot = |p: Place<'tcx>| direct_slots.iter().any(|(slot, _, _)|
            slot.projection.len() == p.projection.len() && place_under(p, *slot));
        let child_slot = |p: Place<'tcx>| child_slots.iter().any(|(slot, _, _)|
            slot.projection.len() == p.projection.len() && place_under(p, *slot));
        let carried_on = |p: Place<'tcx>| slots_repointed
            && !direct_slots.iter().any(|(slot, _, _)| place_under(p, *slot) || place_under(*slot, p));
        let belongs = |p: Place<'tcx>| (own_slot(p) && !slots_repointed) || child_slot(p);
        let named = |p: Place<'tcx>| {
            if iterators.contains(&p.local) && p.projection.is_empty() { return Some(EndPlace::new(tcx, p, "<iterator>".into())); }
            let name = cx.name(p)?;
            (belongs(p) || carried_on(p) || li.via_call.contains(&PlaceId::new(tcx, p)) || tested.is_some() && li.holders.contains(&PlaceId::new(tcx, p)))
                .then_some(EndPlace::new(tcx, p, name))
        };
        let any_column = |p: Place<'tcx>| Some(EndPlace::new(tcx, p, cx.name(p)?));
        let carries = |p, at| held_by_place(p, t.start_index(at)).contains(&bi.index());
        let mut record = |trace: crate::facts::holder_path::Trace<'tcx>| {
            let mut path = trace.steps;
            if let Some(((input, slot), head)) = trace.head.zip(path.first()) {
                direct.end_proofs(input, slot, &head.place.name, bi.index(), &mut proofs);
            }
            if let Some(last) = path.first().filter(|_| trace.exact) { exact.insert(last.place.clone()); }
            if let Some(last) = path.first().filter(|_| trace.retains_issue) { retained.insert(last.place.clone()); }
            if let Some(last) = path.first() { places.insert(last.place.clone()); }
            if path.len() > 1 {
                path.reverse();
                transfers.insert(path);
            }
        };
        let holding = |place: Place<'tcx>| {
            let start = carries(place, loc);
            let mid = held_by_place(place, t.mid_index(loc)).contains(&bi.index());
            (start || mid && loc.statement_index < body[loc.block].statements.len()).then_some(start)
        };
        // The loan's own slots and call results name its holders. When
        // none of them holds it here, a drawn column whose place holds
        // the loan just before the edge (`held_by_place`) does: a slot
        // filled by an untracked reborrow (`h.r = &*q`), a value that a
        // store through a reference filled.
        let all: Vec<_> = columns.iter().chain(synth).map(|(_, p, name)| (*p, Some(name)))
            .chain(iterators.iter().map(|l| (Place::from(*l), None)))
            .filter(|(p, _)| only.is_none_or(|only| only == *p))
            .filter_map(|(p, name)| holding(p).map(|start| (p, start, name))).collect();
        let named_holders: Vec<_> = all.iter()
            .filter(|(p, _, name)| name.is_none() || belongs(*p) || name.is_some() && can_name(*p))
            .map(|&(p, start, _)| (p, start)).collect();
        let fallback = named_holders.is_empty();
        // A projected place whose own type has no lifetime (`shared.left:
        // String` through `shared: &Pair`) holds no loan of its own: its
        // local's origins are not its value's.
        // A place that holds this loan only as the parent of its own
        // tracked reborrow (`m = &mut *r` keeps r's loan) is that
        // reborrow's holder; the reborrow gives the parent back.
        let children = tracked_children.get(&li.loan).map(Vec::as_slice).unwrap_or(&[]);
        let reborrows = |p: Place<'tcx>| {
            let held = held_by_place(p, t.start_index(loc));
            children.iter().any(|c| held.contains(c))
        };
        // A reference to a reference slot (`q: &mut &String` borrowing `z`) carries
        // the inner reference's loans only in its nested referent region, not in its
        // own outer region: `q` itself borrows `z` and never refers to `z`'s referent.
        let inner_ref_loan_only = |p: Place<'tcx>, start: bool| {
            let TyKind::Ref(outer, inner, _) = decl_place_ty(tcx, body, p).kind() else { return false };
            if !inner.is_ref() { return false; }
            let Some(vid) = region_vid(*outer) else { return false };
            let pt = if start { t.start_index(loc) } else { t.mid_index(loc) };
            !held_in(&[Origin::from(vid)], pt).contains(&bi.index())
        };
        let held: Vec<_> = if fallback {
            all.iter().filter(|(p, ..)| p.projection.is_empty() || !regions_of(decl_place_ty(tcx, body, *p)).is_empty())
                .filter(|(p, ..)| !reborrows(*p))
                .filter(|(p, start, _)| !inner_ref_loan_only(*p, *start))
                .map(|&(p, start, _)| (p, start)).collect()
        } else { named_holders };
        for &(place, start) in &held {
            // A struct holds the loan through its field: the field's
            // column is the holder (`h.r`, not `h`).
            if fallback && held.iter().any(|&(other, _)| other != place && place_under(other, place)) { continue; }
            let before = if start { loc } else { loc.successor_within_block() };
            record(if fallback { source_slots.trace(before, place, issued, &any_column, &carries) }
                else { source_slots.trace(before, place, issued, &named, &carries) });
        }
        if let Some((read, input)) = tested {
            if carries(input, read) { record(source_slots.trace(read, input, issued, &named, &carries)); }
        }
        // Calls consume argument temporaries. Follow the value actually
        // passed there, even if its last named holder is no longer live.
        for arg in source_slots.call_args(loc).filter(|p| only.is_none() && carries(*p, loc)) {
            record(source_slots.trace(loc, arg, issued, &named, &carries));
            let reference_column = |slot: Place<'tcx>| {
                if !decl_place_ty(tcx, body, slot).is_ref() { return None; }
                let (_, _, name) = columns.iter().chain(synth).find(|(_, column, _)| same_place(*column, slot))?;
                Some(EndPlace::new(tcx, slot, name.clone()))
            };
            let argument = source_slots.trace(loc, arg, issued, &reference_column, &carries);
            if let Some(slot) = argument.steps.first() {
                operands.insert(slot.place.clone());
            }
        }
        // The loop binding represents its hidden iterator in the drawing.
        // It can stand for that iterator on an exit only if its value
        // still exists and its assignment came from this same iterator.
        if only.is_none() && places.iter().any(|p| p.name == "<iterator>") {
            for (mpi, p, _n) in columns {
                if !li.via_call.contains(&PlaceId::new(tcx, *p)) || flow.state(&[loc], false, *mpi).history() != Init::Own { continue; }
                let mut chain = source_slots.trace(loc, *p, issued, &named, &carries).steps;
                if chain.iter().skip(1).any(|s| s.place.name == "<iterator>" && places.contains(&s.place)) {
                    chain.reverse();
                    transfers.insert(chain);
                }
            }
        }
        // The holders named only through a killed reborrow or past a
        // repointed variable: the walk's own slots never held them.
        inherited = places.iter().filter(|ep| ep.name != "<iterator>"
            && !direct_slots.iter().any(|(slot, _, _)| ep.matches(tcx, *slot))
            && (child_slots.iter().any(|(slot, _, _)| ep.matches(tcx, *slot)) || slots_repointed))
            .map(EndPlace::id).collect();
        // D2: no place carries the loan here. One of its holders held its
        // reference, then got another value (`o = &b`, `o = id(&q)`), on
        // every path here: that variable's single lifetime still covers
        // the loan, so rustc keeps it until the variable's last use.
        // Not a caller's loan (a parameter's borrow never ends in the
        // body), nor one a reborrow made through it still carries here
        // (`q.push({ q = &mut b; .. })`: push's reservation holds it).
        let child_live = children.iter().any(|&c| out_for(BorrowIndex::from_usize(c))
            .is_some_and(|o| o.loans_in_scope_at(at_point).contains(&BorrowIndex::from_usize(c))));
        if repoint && places.is_empty() && li.source == LoanSource::Borrow && !child_live {
            let dominators = body.basic_blocks.dominators();
            let assigned_at = |local: Local| body.basic_blocks.iter_enumerated().flat_map(|(bb, data)| {
                let statements = data.statements.iter().enumerate().filter_map(move |(i, st)| match &st.kind {
                    StatementKind::Assign(pair) if pair.0.as_local() == Some(local) => Some(Location { block: bb, statement_index: i }),
                    _ => None,
                });
                let call = match &data.terminator().kind {
                    TerminatorKind::Call { destination, .. } if destination.as_local() == Some(local) =>
                        Some(Location { block: bb, statement_index: data.statements.len() }),
                    _ => None,
                };
                statements.chain(call)
            }).collect::<Vec<_>>();
            let repointed_after_holding = |local: Local| {
                let slot = Place::from(local);
                assigned_at(local).into_iter().filter(|a| *a != loc && a.dominates(loc, dominators)).any(|a|
                    body.basic_blocks.iter_enumerated().any(|(bb, data)| (0..=data.statements.len()).any(|i| {
                        let at = Location { block: bb, statement_index: i };
                        at != a && at.dominates(a, dominators) && carries(slot, at)
                    })))
            };
            let mut roots: BTreeSet<PlaceId> = cx.names.locals.iter()
                .filter(|(local, _)| li.holders.contains(&PlaceId::local(**local)) || direct_slots.iter().any(|(slot, _, _)| slot.local == **local))
                .filter(|(local, _)| repointed_after_holding(**local))
                .map(|(local, _)| PlaceId::local(*local)).collect();
            if roots.len() == 1 { region_only = roots.pop_first(); }
        }
    }
    (places.into_iter().collect::<Vec<_>>(), transfers.into_iter().collect::<Vec<_>>(), caller_slot,
        exact.into_iter().collect(), retained, proofs.into_iter().collect::<Vec<_>>(), operands.into_iter().collect::<Vec<_>>(), (inherited, region_only))

}

/// Stage 4e: attaches resolved holder provenance, drop-use holders (`drop_holders`,
/// `reassign_drop_holders`), inherited holders, and region-only holders onto every
/// `Fact::BorrowEnd` event in `loans_data.evs`.
#[allow(clippy::too_many_arguments)]
pub(super) fn attach_drop_and_region_holders<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    cols: &ColumnsData<'tcx>,
    pol_data: &PoloniusData<'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
    source_slots: &'a crate::facts::holder_path::HolderPath<'a, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    direct: &DirectHolders<'a, 'tcx>,
    holders_data: &mut HoldersData<'tcx>,
    cursors: &mut FlowCursors<'_, '_, 'tcx>,
) {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let typing_env = env.typing_env;
    let cx = env.cx;
    let runs = env.runs;
    let pfacts = bwf.input_facts.as_ref();
    let table = bwf.location_table.as_ref();
    let move_data = env.move_data;
    let columns = &cols.columns;
    let synth = &cols.synth;
    let base = pol_data.base;
    let untracked = &pol_data.untracked;
    let for_loops = &pol_data.for_loops;
    let call_relationships = &pol_data.call_relationships;
    let mut flow = &mut cursors.flow;
    let inscope = &mut cursors.inscope;
    let drops_at_reassign = |place, target| env.drops_at_reassign(place, target);
    let executes_at = |block| env.executes_at(block);
    let executed_successors = |loc: Location| env.executed_successors(loc);
    let out_for = |loan: BorrowIndex| pol_data.out_for(loan);
    let held_in = |os: &[Origin], p: Point| pol_data.held_in(os, p);
    let held_by_place = |place: Place<'tcx>, p: Point| pol_data.held_by_place(env, place, p);
    let collection_place = |loan: usize| pol_data.collection_place(env, loan);
    let mut evs = std::mem::take(&mut loans_data.evs);
    let (drop_origins, reference_slots_empty_done) = {
        let reference_slots = &loans_data.reference_slots;
        let loans = &mut loans_data.loans;
    // Drop-use includes fields destroyed by drop glue, even when the
    // enclosing type has no Drop implementation.
    let mut drop_origins = BTreeMap::<_, Vec<_>>::new();
    if let Some(facts) = pfacts {
        for &(local, origin) in &facts.drop_of_var_derefs_origin {
            drop_origins.entry(local).or_default().push(origin);
        }
    }
    // A pending destructor can keep an origin live beyond the holder's
    // last explicit use. Require the loan in a drop-use origin at the Drop.
    if !reference_slots.is_empty() {
        let mut drop_uses = BTreeMap::<usize, BTreeSet<PlaceId>>::new();
        if let Some(t) = table {
            for &bb in runs {
                let TerminatorKind::Drop { place, .. } = body[bb].terminator().kind else { continue };
                if !place.projection.is_empty() || !place.ty(body, tcx).ty.needs_drop(tcx, typing_env) { continue; }
                let (Some(_), Some(origins)) = (cx.names.locals.get(&place.local), drop_origins.get(&place.local)) else { continue };
                let at = t.start_index(body.terminator_loc(bb));
                for loan in held_in(origins, at) {
                    if out_for(BorrowIndex::from_usize(loan)).is_some_and(|o| o.loans_in_scope_at(at).contains(&BorrowIndex::from_usize(loan))) {
                        drop_uses.entry(loan).or_default().insert(PlaceId::new(tcx, place));
                    }
                }
            }
        }
        for loan in loans {
            loan.reference_drop_holders = drop_uses.remove(&loan.loan).unwrap_or_default();
        }
    }

        (drop_origins, ())
    };
    let _ = reference_slots_empty_done;
    let reference_slots = &loans_data.reference_slots;
    let loans = &loans_data.loans;
    let unused = &loans_data.unused;
    let holder_columns = &holders_data.holder_columns;
    let end_provenance = |flow: &mut Flow<'_, '_, 'tcx>, loc: Location, bi: BorrowIndex, li: &LoanInfo, only: Option<Place<'tcx>>, repoint: bool| {
        compute_end_provenance(env, cols, pol_data, loans_data, source_slots, stores, direct, holders_data, flow, loc, bi, li, only, repoint)
    };
    let _ = (typing_env, columns, synth, untracked, for_loops, call_relationships, executes_at, executed_successors, out_for, collection_place, unused, holder_columns);
    let mut drop_holders = BTreeMap::<usize, BTreeSet<PlaceId>>::new();
    let mut reassign_drop_holders = BTreeMap::<_, BTreeSet<_>>::new();
    let mut moved_call_fields = BTreeMap::new();
    let has_projected_reference = reference_slots.iter().any(|(slot, ..)| !slot.projection.is_empty());
    let mut inherited_holders = BTreeMap::<usize, BTreeSet<PlaceId>>::new();
    let mut region_holders = BTreeMap::<usize, PlaceId>::new();
    for ev in evs.values_mut().flatten() {
        let Fact::BorrowEnd { loan, holder, why, .. } = &mut ev.fact else { continue };
        let Some(li) = loans.iter().find(|li| li.loan == *loan) else { continue };
        let (mut places, paths, caller_slot, exact, retained, mut proofs, operands, (inherited, _)) = {
            let with_repoint = end_provenance(&mut flow, ev.location, BorrowIndex::from_usize(*loan), li, None, true);
            if let Some(slot) = with_repoint.7 .1.clone().filter(|_| ev.drop_route == DropRoute::Normal) {
                region_holders.entry(*loan).or_insert(slot);
            }
            // D2: only a variable's single lifetime keeps the loan here; no
            // variable holds it, so none is named.
            let region_only = with_repoint.7 .1.is_some() && ev.drop_route == DropRoute::Normal;
            if with_repoint.0.is_empty() && !region_only { end_provenance(&mut flow, ev.location, BorrowIndex::from_usize(*loan), li, None, false) } else { with_repoint }
        };
        if !inherited.is_empty() { inherited_holders.entry(*loan).or_default().extend(inherited); }
        ev.operand_end_places = operands;
        if places.is_empty() && unused.contains(loan) {
            if let Some(param) = untracked[*loan - base].param {
                places.push(EndPlace::new(tcx, Place::from(param), cx.names.locals[&param].clone()));
            }
        }
        if why == "non-returning call" {
            ev.loan_holders = places.iter().map(EndPlace::id).collect();
            *holder = if places.is_empty() { "<temp>".into() }
                else { places.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join("|") };
        }
        let release = ev.occurrence;
        let call = release.at;
        let normal_call_args = match &body[call.block].terminator().kind {
            TerminatorKind::Call { args, target: Some(target), .. }
                if has_projected_reference && li.runs && ev.drop_route == DropRoute::Normal
                    && executes_at(call.block) && call == body.terminator_loc(call.block)
                    && release.successor == Some(target.start_location()) => Some(args),
            _ => None,
        };
        if let Some(args) = normal_call_args {
            let fields = moved_call_fields.entry(call).or_insert_with(|| {
                args.iter().flat_map(|arg| {
                    let Operand::Move(arg) = arg.node else { return None };
                    let sources = cx.moved_argument_sources(call, arg, &runs);
                    let &[(at_move, source)] = sources.as_slice() else { return None };
                    // Straight staging in this block fixes the operand's
                    // origin without choosing among incoming paths.
                    if at_move.block != call.block || !move_data.loc_map[at_move].iter().any(|&m|
                        move_data.move_paths[move_data.moves[m].path].place == source)
                    {
                        return None;
                    }
                    Some(reference_slots.iter().filter_map(move |(field, _, _)| {
                        let rest = field.projection.strip_prefix(source.projection.as_slice())?;
                        (field.local == source.local && !rest.is_empty()).then_some((at_move, *field))
                    }))
                }).flatten().collect::<Vec<_>>()
            });
            for &(at_move, field) in fields.iter() {
                let incoming = stores.definitions(at_move, field);
                if incoming.unknown || incoming.argument || incoming.uninitialized { continue; }
                let Some(&store) = incoming.sites.first().filter(|_| incoming.sites.len() == 1) else { continue };
                if direct.reaching(&[store], field).definite_loan() != Some(*loan) { continue; }
                let Some(name) = cx.name(field) else { continue };
                proofs.push(HolderEndProof {
                    slot: EndPlace::new(tcx, field, name), input: at_move, definition: Some(store), retains: false,
                });
            }
        }
        let at = ev.location;
        if let TerminatorKind::Drop { place, target, .. } = body[at.block].terminator().kind {
            let exit = ev.drop_route == DropRoute::Unwind || cx.rows.early_exit.contains_key(&at)
                || cx.rows.shared_exits.contains_key(&at);
            if at == body.terminator_loc(at.block) && place.projection.is_empty() {
                let ty = place.ty(&body.local_decls, tcx).ty;
                if exit && ty.ty_adt_def().is_some_and(|adt| adt.has_dtor(tcx)) {
                    drop_holders.entry(*loan).or_default().extend(
                        places.iter().filter(|p| p.local == place.local.index()).map(EndPlace::id)
                    );
                }
                let carries_at_drop = || table.zip(drop_origins.get(&place.local)).is_some_and(|(t, origins)| {
                    held_in(origins, t.start_index(at)).contains(loan)
                });
                if *loan < base && executes_at(at.block) && drops_at_reassign(place, target)
                    && ty.needs_drop(tcx, typing_env) && carries_at_drop()
                {
                    reassign_drop_holders.entry(place.local).or_default().insert(*loan);
                }
            }
        }
        ev.caller_slot = caller_slot;
        if let Some(to) = ev.occurrence.successor.filter(|s| env.executes_edge(ev.location, *s)) {
            ev.fieldless_operand = source_slots.fieldless_operand(ev.location, to).and_then(|place|
                Some(EndPlace::new(tcx, place, cx.name(place)?)));
            if ev.drop_route == DropRoute::Normal && !for_loops.is_empty() {
                if let Some(place) = collection_place(*loan) {
                    let place = resolve_temp_deref(tcx, body, place);
                    inscope.seek_before_primary_effect(to);
                    let mut overlaps = false;
                    let mut shared_holders = BTreeSet::new();
                    for other in inscope.get().iter() {
                        let (_, borrow) = bwf.borrow_set.location_map().get_index(other.index()).unwrap();
                        let borrowed = resolve_temp_deref(tcx, body, borrow.borrowed_place());
                        overlaps |= places_conflict(tcx, body, borrowed, place, PlaceConflictBias::Overlap);
                        if borrowed == place && borrow.kind() == BorrowKind::Shared {
                            shared_holders.extend(holder_columns.get(&other.index()).into_iter().flatten()
                                .filter(|(holder, _, _)| holder.as_local().is_some_and(|local| body.local_decls[local].ty.is_ref())
                                    && direct.before(to, *holder).definite_loan() == Some(other.index()))
                                .map(|(_, _, name)| name.clone()));
                        }
                    }
                    ev.collection_shared_holder = shared_holders.pop_first().filter(|_| shared_holders.is_empty());
                    let tracked = match move_data.rev_lookup.find(place.as_ref()) {
                        LookupResult::Exact(path) => Some((path, true)),
                        LookupResult::Parent(path) => path.map(|path| (path, false)),
                    };
                    ev.collection_released = !overlaps && tracked.is_some_and(|(path, exact)| {
                        let state = flow.state(&[to], false, path);
                        // An untracked projection has no tracked descendants.
                        // A sibling move can leave its ancestor partly moved.
                        state.may_init && !state.may_uninit && !state.payload_maybe && !state.payload_moved
                            && (!exact || state.history() == Init::Own)
                    });
                }
            }
        }
        ev.exact_end_places = exact;
        if let Some((table, to)) = table.zip(ev.occurrence.successor).filter(|(_, to)|
            ev.drop_route == DropRoute::Normal && env.executes_edge(at, *to))
        {
            inscope.seek_before_primary_effect(to);
            ev.stopped_references.extend(columns.iter().filter_map(|(_, place, _)| {
                (decl_place_ty(tcx, body, *place).is_ref()
                    && places.iter().any(|slot| slot.matches(tcx, *place))
                    && held_by_place(*place, table.start_index(to)).is_empty()
                    && !inscope.get().iter().any(|loan| {
                        let borrowed = bwf.borrow_set[loan].borrowed_place();
                        place_under(borrowed, *place) || place_under(*place, borrowed)
                    }))
                    .then(|| PlaceId::new(tcx, *place))
            }));
        }
        if li.runs && executes_at(at.block) && ev.drop_route != DropRoute::Unwind {
            let borrowed = bwf.borrow_set.location_map().get_index(*loan).map(|(_, data)| data.borrowed_place());
            ev.wording_end_places = columns.iter().chain(synth).filter_map(|(_, p, name)| {
                let named = places.iter().any(|slot| slot.matches(tcx, *p));
                if !named && !holder_columns.get(loan).is_some_and(|slots| slots.iter().any(|(slot, _, _)|
                    same_place(*slot, *p))) { return None; }
                let proves = match decl_place_ty(tcx, body, *p).kind() {
                    TyKind::Ref(..) => {
                        let origins = direct.before(at, *p);
                        retained.iter().any(|slot| slot.matches(tcx, *p))
                            || origins.definite_loan() == Some(*loan) || (|| {
                            let (next, slot) = origins.definite_call()?;
                            let [block] = crate::facts::graph::incoming(body, next.block) else { return None };
                            let call = call_relationships.call(body.terminator_loc(*block))?;
                            let lender = call.return_lender.as_ref()?;
                            let t = table?;
                            Some(lender.matches(tcx, borrowed?) && held_by_place(slot, t.start_index(next)).contains(loan))
                        })() == Some(true)
                    }
                    TyKind::Closure(def, args) if named => call_relationships.captures.iter().any(|capture| {
                        if capture.closure != *def || capture.issue != li.issue || li.issue.is_none() { return false; }
                        let field = rustc_abi::FieldIdx::from_usize(capture.field);
                        let ty = args.as_closure().upvar_tys()[capture.field];
                        let slot = tcx.mk_place_field(*p, field, ty);
                        direct.before(at, slot).definite_loan() == Some(*loan)
                    }),
                    _ => false,
                };
                proves.then(|| EndPlace::new(tcx, *p, name.clone()))
            }).collect();
        }
        if let Some((local, successor)) = bwf.borrow_set.location_map().get_index(*loan)
            .and_then(|(_, data)| data.borrowed_place().as_local()).zip(ev.occurrence.successor)
        {
            if let Some(mpi) = move_data.rev_lookup.find_local(local).filter(|_| body.local_decls[local].mutability.is_mut())
            {
                inscope.seek_before_primary_effect(successor);
                ev.lender_writable = flow.state(&[successor], false, mpi).history() == Init::Own
                    && !inscope.get().iter().any(|id| bwf.borrow_set.location_map().get_index(id.index())
                        .is_some_and(|(_, other)| other.borrowed_place().local == local));
            }
        }
        ev.end_places = places;
        proofs.sort();
        proofs.dedup();
        ev.holder_proofs = proofs;
        ev.transfer_paths = paths;
    }

    loans_data.evs = evs;
    let _ = (&mut flow, inscope);
    holders_data.drop_origins = drop_origins;
    holders_data.drop_holders = drop_holders;
    holders_data.reassign_drop_holders = reassign_drop_holders;
    holders_data.inherited_holders = inherited_holders;
    holders_data.region_holders = region_holders;
}
