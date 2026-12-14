//! Keep argument identity separate from the regions in a function signature.
use super::*;
use crate::facts::{
    call_relationships::{self, Projection, ReturnSource},
    direct_holders,
    draw_model::release_ends::stored_once,
};
use rustc_middle::mir::visit::{PlaceContext, Visitor};
use rustc_span::sym;

// Prove that the only writable address of the slot follows the closed
// chain &mut slot -> &mut *pointer -> call. Reject even a potential
// escape of either pointer. Reading *slot (e.g. ptr::eq) addresses the
// referent, not the reference stored in the slot.
struct SlotUses {
    slot: Local,
    borrow: Location,
    pointer: Local,
    reborrow: Location,
    arg: Local,
    call: Location,
    stable: bool,
}

impl<'tcx> Visitor<'tcx> for SlotUses {
    fn visit_place(&mut self, p: &Place<'tcx>, cx: PlaceContext, at: Location) {
        if !cx.is_use() {
            return;
        }
        if p.local == self.pointer {
            self.stable &= at == self.borrow || at == self.reborrow;
        } else if p.local == self.arg {
            self.stable &= at == self.reborrow || at == self.call;
        } else if p.as_local() == Some(self.slot) && !cx.is_place_assignment() {
            self.stable &= at == self.borrow || !(cx.is_mutating_use() || cx.is_address_of());
        }
    }
}

// The state table knows the new contents of a resolved slot store.
// Use that definition for lender labels only if the address cannot also
// escape to an unmodelled writer. This never authorizes an oracle PASS.
struct WriteUses {
    pointer: Local,
    sites: BTreeSet<Location>,
    closed: bool,
}

impl<'tcx> Visitor<'tcx> for WriteUses {
    fn visit_statement(&mut self, s: &Statement<'tcx>, at: Location) {
        if !matches!(s.kind, StatementKind::FakeRead(..)) {
            self.super_statement(s, at);
        }
    }
    fn visit_place(&mut self, p: &Place<'tcx>, cx: PlaceContext, at: Location) {
        if p.local == self.pointer && cx.is_use() && !self.sites.contains(&at) {
            // A read of the pointee cannot change the slot.
            self.closed &= p.is_indirect()
                && (!cx.is_mutating_use() && !cx.is_address_of()
                // Writing **p changes the referent, not the reference in *p.
                || p.projection.starts_with(&[ProjectionElem::Deref, ProjectionElem::Deref]));
        }
    }
}

fn closed_write(b: &Body<'_>, slot: Local, borrow: Location, writes: &[Location]) -> bool {
    let Some(s) = b[borrow.block].statements.get(borrow.statement_index) else {
        return false;
    };
    let StatementKind::Assign(a) = &s.kind else {
        return false;
    };
    if !matches!(a.1, Rvalue::Ref(_, BorrowKind::Mut {..}, p) if p.local == slot && !p.is_indirect())
    {
        return false;
    }
    let Some(pointer) = a.0.as_local() else {
        return false;
    };
    // Follow only whole reborrows into a local, including the
    // temporaries rustc passes to swap and replace. Check all their
    // uses too. Never allow a returned pointer or an aggregate escape.
    let mut todo = vec![(pointer, borrow)];
    let mut seen = BTreeSet::new();
    while let Some((pointer, def)) = todo.pop() {
        if pointer == RETURN_PLACE || !seen.insert(pointer) {
            return false;
        }
        let mut uses = WriteUses {
            pointer,
            sites: writes.iter().copied().collect(),
            closed: true,
        };
        uses.sites.insert(def);
        for (block, bb) in b.basic_blocks.iter_enumerated() {
            for (statement_index, s) in bb.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &s.kind else {
                    continue;
                };
                if matches!(a.1,Rvalue::Ref(_,BorrowKind::Mut {..},p)
                    if p.local == pointer && p.projection.as_slice()==[ProjectionElem::Deref])
                {
                    let Some(next) = a.0.as_local() else {
                        return false;
                    };
                    let at = Location {
                        block,
                        statement_index,
                    };
                    uses.sites.insert(at);
                    todo.push((next, at));
                }
            }
        }
        uses.visit_body(b);
        if !uses.closed {
            return false;
        }
    }
    true
}

#[derive(Default)]
pub(crate) struct References {
    // A read of the result field doesn't use this argument's loan.
    pub other_input: BTreeSet<(PlaceId, Location)>,
    pub selections: BTreeMap<Location, (String, usize, Local)>,
    pub replacements: Vec<Replacement>,
    // A mutable alias can supply a different input. Neither the result
    // nor its later read identifies which argument loan was installed.
    pub exposure: crate::holders::Exposures,
    pub exact_writes: BTreeSet<Local>,
    pub uncertain_stores: BTreeMap<Location, PlaceId>,
}

pub(crate) struct Replacement {
    pub call: Location,
    pub original_stable: bool,
    pub slot_stable: bool,
    pub untouched: Local,
    pub original: (Location, Local),
    pub slot: Local,
    pub before: (Location, Local),
    pub after: (Location, Local, Local),
}

impl References {
    pub(crate) fn exposed(&self, m: &BodyModel, local: Local, at: Location) -> bool {
        self.exposure
            .at
            .get(&local)
            .is_some_and(|points| points.iter().any(|&p| m.exec_order.can_reach(p, at)))
    }

    pub(crate) fn uncertain_result(&self, m: &BodyModel, holder: &PlaceId, at: Location) -> bool {
        self.uncertain_stores.iter().any(|(&store, p)| {
            p.local == holder.local
                && (holder.projection.is_empty() || p == holder)
                && m.exec_order.dominates(store, at)
        })
    }
}

impl Operands {
    pub(crate) fn later_than_result(&self, m: &BodyModel, local: Local, issue: Location) -> bool {
        self.unique(local).is_some_and(|d| {
            self[&d].call && m.exec_order.dominates(d, issue) && !m.exec_order.can_reach(issue, d)
        }) && !self.values().any(|e| {
            e.dest
                .as_ref()
                .is_some_and(|p| p.local == local && !p.projection.is_empty())
        })
    }

    // After an indirect reassignment, the initial loan may still be
    // live in the region without being the reference the holder uses.
    pub(crate) fn exposed_input(&self, p: &PlaceId, issue: Location) -> bool {
        self.references.exposure.at.contains_key(&p.local)
            && !self.references.uncertain_stores.is_empty()
            && self.get(&issue).and_then(|e| e.dest.as_ref()) == Some(p)
    }

    pub(crate) fn copied_value(&self, local: Local) -> bool {
        self.unique(local).is_some_and(|at| {
            let e = &self[&at];
            !e.call
                && e.aggregate.is_none()
                && matches!(e.inputs.as_slice(), [(_, _, Kind::Copy, _)])
        })
    }

    // Look through shared reborrows and the standard String -> str coercion.
    // Keep the issue, even when two arguments point at exactly the same place.
    fn argument<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        mut local: Local,
        exposure: &crate::holders::Exposures,
    ) -> Option<(BTreeSet<Location>, PlaceId)> {
        let mut issues = BTreeSet::new();
        let mut seen = BTreeSet::new();
        while seen.insert(local) {
            // A single definition does not exclude a later store through
            // &mut local (including a store in another function). Require
            // this separately at *every* step, including coercion inputs.
            // The actual argument already includes exposures propagated
            // through earlier copies. A later alias of the source cannot
            // retroactively change an argument snapshot.
            if seen.len() == 1 && exposure.at.contains_key(&local) {
                return None;
            }
            let at = self.unique(local)?;
            if local.index() <= b.arg_count
                || self.values().any(|e| {
                    e.dest
                        .as_ref()
                        .is_some_and(|p| p.local == local && !p.projection.is_empty())
                })
            {
                return None;
            }
            let event = &self[&at];
            if !event.call && event.aggregate.is_none() {
                if let [(_, src, Kind::Copy | Kind::Move, Some(_))] = event.inputs.as_slice() {
                    if !src.projection.is_empty() {
                        return None;
                    }
                    local = src.local;
                    continue;
                }
            }
            if let Some(arg) = direct_holders::std_deref_argument(tcx, b, at) {
                local = arg.as_local()?;
                continue;
            }
            let [(_, p, Kind::Shared, _)] = self[&at].inputs.as_slice() else {
                return None;
            };
            issues.insert(at);
            if p.projection != [EndProjection::Deref]
                || p.local.index() <= b.arg_count
                || self.unique(p.local).is_none()
            {
                return Some((issues, p.clone()));
            }
            local = p.local;
        }
        None
    }

    pub(super) fn references_in_calls<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
    ) -> References {
        let mut out = References {
            exposure: crate::holders::Exposures::collect(tcx, b),
            ..Default::default()
        };

        // The state table already has a definition at a resolved slot
        // write (including mem::swap). Keep teaching that new definition.
        // It cannot prove a winner or certify a read via region membership.
        if !out.exposure.at.is_empty() {
            let writes = crate::facts::slot_writes::slot_writes(tcx, b);
            for (&local, sites) in &out.exposure.at {
                let defs = writes.writing(local);
                if sites.len() == 1
                    && !defs.is_empty()
                    && closed_write(b, local, *sites.first().unwrap(), &defs)
                {
                    out.exact_writes.insert(local);
                }
            }
        }
        for (block, data) in b.basic_blocks.iter_enumerated() {
            let TerminatorKind::Call {
                func,
                args,
                destination,
                target: Some(_),
                ..
            } = &data.terminator().kind
            else {
                continue;
            };
            let Some((def, _)) = func.const_fn_def() else {
                continue;
            };
            if !def.is_local()
                || tcx.trait_of_assoc(def).is_some()
                || !tcx.is_mir_available(def)
                || args.len() < 2
                || tcx.hir_maybe_body_owned_by(def.expect_local()).is_none()
            {
                continue;
            }
            let at = b.terminator_loc(block);

            if args.len() == 3
                && args
                    .iter()
                    .filter(|a| a.node.ty(b, tcx).is_mutable_ptr())
                    .count()
                    == 2
            {
                if let Some(rep) = self.replacement(tcx, b, at, def, &out.exposure) {
                    out.replacements.push(rep);
                }
            }
            let Some(dst) = destination.as_local() else {
                continue;
            };
            if args.len() != 2 || !args.iter().all(|a| a.node.ty(b, tcx).is_ref()) {
                continue;
            }
            let arg = |i: usize| {
                self.argument(
                    tcx,
                    b,
                    args.get(i)?.node.place()?.as_local()?,
                    &out.exposure,
                )
            };
            let (Some(x), Some(y)) = (arg(0), arg(1)) else {
                if b.local_decls[dst].ty.is_ref()
                    && args.iter().all(|a| !a.node.ty(b, tcx).is_mutable_ptr())
                {
                    for (&store, e) in self.iter().filter(|(_, e)| e.projected) {
                        if self.installed_call(store) == Some(at) {
                            if let Some(p) = &e.dest {
                                out.uncertain_stores.insert(store, p.clone());
                            }
                        }
                    }
                }
                continue;
            };

            if b.local_decls[dst].ty.is_ref() {
                let winner = self.selection(tcx, b, def, [&x.1, &y.1]);
                for (&store, e) in self.iter().filter(|(_, e)| e.projected) {
                    if self.installed_call(store) != Some(at) {
                        continue;
                    }
                    let Some(p) = &e.dest else { continue };
                    if let Some(i) = winner {
                        if self.values().filter(|e| e.dest.as_ref() == Some(p)).count() != 1 {
                            continue;
                        }
                        let inputs = [&x.0, &y.0];
                        for issue in inputs[1 - i].difference(inputs[i]) {
                            out.other_input.insert((p.clone(), *issue));
                        }
                    } else {
                        out.uncertain_stores.insert(store, p.clone());
                    }
                }
                if let Some(i) = winner {
                    out.selections.insert(
                        at,
                        (tcx.item_name(def).to_string(), i, [&x.1, &y.1][i].local),
                    );
                }
            } else if self.unique(dst) == Some(at)
                && !out.exposure.at.contains_key(&dst)
                && !self.values().any(|e| {
                    e.dest
                        .as_ref()
                        .is_some_and(|p| p.local == dst && !p.projection.is_empty())
                })
            {
                // The same definition may execute in each loop iteration.
                // Require a fresh whole result and no other field writes.
                let fields: BTreeSet<_> = self
                    .values()
                    .flat_map(|e| &e.inputs)
                    .filter_map(|(_, p, ..)| match p.projection.as_slice() {
                        [EndProjection::Field(f)] if p.local == dst => Some((*f, p)),
                        _ => None,
                    })
                    .collect();
                for (f, p) in fields {
                    let Some(sources) =
                        call_relationships::result_slot_sources(tcx, func, &[Projection::Field(f)])
                    else {
                        continue;
                    };

                    if let [ReturnSource::Input {
                        index, projection, ..
                    }] = sources.into_iter().collect::<Vec<_>>().as_slice()
                    {
                        if *index >= 2
                            || !(projection.is_empty() || projection == &[Projection::Deref])
                        {
                            continue;
                        }
                        // Exclude the common suffix: a shared ancestor
                        // belongs to both inputs, the reborrows do not.
                        let args = [&x.0, &y.0];
                        for issue in args[1 - index].difference(args[*index]) {
                            out.other_input.insert((p.clone(), *issue));
                        }
                    }
                }
            }
        }

        out
    }

    // Both &mut arguments are reborrows of fresh, distinct local slots.
    // Require a straight-line callee with exactly one write, of its shared input.
    fn replacement<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        call: Location,
        def: rustc_hir::def_id::DefId,
        exposure: &crate::holders::Exposures,
    ) -> Option<Replacement> {
        let callee = &crate::portable::get_body_with_borrowck_facts(tcx, def.expect_local()).body;
        if callee.basic_blocks.len() != 1
            || !matches!(
                callee[START_BLOCK].terminator().kind,
                TerminatorKind::Return
            )
        {
            return None;
        }
        let mut assignments = callee[START_BLOCK]
            .statements
            .iter()
            .filter_map(|s| match &s.kind {
                StatementKind::Assign(a)
                    if !(a.0.as_local() == Some(RETURN_PLACE) && callee.return_ty().is_unit()) =>
                {
                    Some(a)
                }
                _ => None,
            });
        let copy = assignments.next()?;
        let write = assignments.next()?;
        let Rvalue::Use(Operand::Copy(src)) = copy.1 else {
            return None;
        };
        let Rvalue::Use(Operand::Move(tmp)) = write.1 else {
            return None;
        };
        if assignments.next().is_some()
            || tmp != copy.0
            || tmp.as_local()?.index() <= callee.arg_count
            || write.0.projection.as_slice() != [ProjectionElem::Deref]
        {
            return None;
        }
        let dest = write.0.local.index().checked_sub(1)?;
        let source = src.as_local()?.index().checked_sub(1)?;
        let other = (0..3).find(|&i| i != dest && i != source)?;
        let argument = |i| {
            self[&call]
                .inputs
                .iter()
                .find(|a| a.0 == i)
                .map(|a| a.1.local)
        };
        let slot = |i| {
            let arg = argument(i)?;
            let reborrow = self.unique(arg)?;
            let [(_, p, Kind::Mutable, _)] = self[&reborrow].inputs.as_slice() else {
                return None;
            };
            if p.projection != [EndProjection::Deref] {
                return None;
            }
            let borrow = self.unique(p.local)?;
            let [(_, q, Kind::Mutable, _)] = self[&borrow].inputs.as_slice() else {
                return None;
            };
            if !q.projection.is_empty() || q.local.index() <= b.arg_count {
                return None;
            }
            let mut check = SlotUses {
                slot: q.local,
                borrow,
                pointer: p.local,
                reborrow,
                arg,
                call,
                stable: true,
            };
            check.visit_body(b);
            Some((q.local, check.stable))
        };
        let direct = |l| {
            let at = self.unique(l)?;
            let [(_, p, Kind::Shared, _)] = self[&at].inputs.as_slice() else {
                return None;
            };
            p.projection.is_empty().then_some((at, p.local))
        };
        let (untouched, first_stable) = slot(other)?;
        let (slot, second_stable) = slot(dest)?;
        let (_, src) = self.argument(tcx, b, argument(source)?, exposure)?;
        let q = src.local;
        let (issue, target) = direct(q)?;
        let (_, init) = direct(slot)?;
        let (before, _) = direct(init)?;
        if !src.projection.is_empty()
            || !stored_once(b, init)
            || !stored_once(b, q)
            || slot == untouched
        {
            return None;
        }
        Some(Replacement {
            call,
            original_stable: first_stable,
            slot_stable: second_stable,
            untouched,
            original: direct(untouched)?,
            slot,
            before: (before, init),
            after: (issue, q, target),
        })
    }

    // Evaluate only a small closed MIR fragment. Unknown input, mutation,
    // other calls or a back edge leave just the checker's candidates.
    fn selection<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        def: rustc_hir::def_id::DefId,
        inputs: [&PlaceId; 2],
    ) -> Option<usize> {
        let length = |p: &PlaceId| {
            if !p.projection.is_empty()
                || b.local_decls[p.local].ty.ty_adt_def()?.did() != tcx.lang_items().string()?
            {
                return None;
            }
            let at = self.unique(p.local)?;
            if !self[&at].call || !stored_once(b, p.local) {
                return None;
            }
            let TerminatorKind::Call { func, args, .. } = &b[at.block].terminator().kind else {
                return None;
            };
            let (from, _) = func.const_fn_def()?;
            if !tcx.is_diagnostic_item(sym::From, tcx.trait_of_assoc(from)?) {
                return None;
            }
            let [arg] = &**args else { return None };
            let Operand::Constant(k) = &arg.node else {
                return None;
            };
            let Const::Val(ConstValue::Slice { meta, .. }, ty) = k.const_ else {
                return None;
            };
            ty.peel_refs().is_str().then_some(meta)
        };
        let lens = [length(inputs[0])?, length(inputs[1])?];

        let body = &crate::portable::get_body_with_borrowck_facts(tcx, def.expect_local()).body;
        if body.arg_count != 2 {
            return None;
        }
        #[derive(Clone, Copy)]
        enum Value {
            Arg(usize),
            Len(u64),
            Test(bool),
        }
        let mut values = BTreeMap::from([
            (Local::from_usize(1), Value::Arg(0)),
            (Local::from_usize(2), Value::Arg(1)),
        ]);
        let mut bb = START_BLOCK;
        let mut seen = BTreeSet::new();
        while seen.insert(bb) {
            for s in &body[bb].statements {
                match &s.kind {
                    StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => {
                        values.remove(l);
                    }
                    StatementKind::Assign(a) => {
                        let val = match &a.1 {
                            Rvalue::Use(op) => *values.get(&op.place()?.as_local()?)?,
                            Rvalue::Ref(_, BorrowKind::Shared, p)
                                if p.projection.as_slice() == [ProjectionElem::Deref] =>
                            {
                                *values.get(&p.local)?
                            }
                            Rvalue::BinaryOp(op, args) => {
                                let Value::Len(x) = *values.get(&args.0.place()?.as_local()?)?
                                else {
                                    return None;
                                };
                                let Value::Len(y) = *values.get(&args.1.place()?.as_local()?)?
                                else {
                                    return None;
                                };
                                Value::Test(match op {
                                    BinOp::Gt => x > y,
                                    BinOp::Ge => x >= y,
                                    BinOp::Lt => x < y,
                                    BinOp::Le => x <= y,
                                    BinOp::Eq => x == y,
                                    BinOp::Ne => x != y,
                                    _ => return None,
                                })
                            }
                            _ => return None,
                        };
                        values.insert(a.0.as_local()?, val);
                    }
                    _ => return None,
                }
            }
            bb = match &body[bb].terminator().kind {
                TerminatorKind::Call {
                    func,
                    args,
                    destination,
                    target: Some(next),
                    ..
                } => {
                    let (len, _) = func.const_fn_def()?;
                    let imp = tcx.impl_of_assoc(len)?;
                    let string = tcx.lang_items().string()?;
                    if imp.krate != string.krate
                        || tcx
                            .type_of(imp)
                            .instantiate_identity()
                            .skip_norm_wip()
                            .ty_adt_def()?
                            .did()
                            != string
                        || tcx.item_name(len) != sym::len
                    {
                        return None;
                    }
                    let [arg] = &**args else { return None };
                    let Value::Arg(i) = *values.get(&arg.node.place()?.as_local()?)? else {
                        return None;
                    };
                    values.insert(destination.as_local()?, Value::Len(lens[i]));
                    *next
                }
                TerminatorKind::SwitchInt { discr, targets } => {
                    let Value::Test(test) = *values.get(&discr.place()?.as_local()?)? else {
                        return None;
                    };
                    targets.target_for_value(test as u128)
                }
                TerminatorKind::Goto { target } => *target,
                TerminatorKind::Return => {
                    return match values.get(&RETURN_PLACE)? {
                        Value::Arg(i) => Some(*i),
                        _ => None,
                    };
                }
                _ => return None,
            };
        }
        None
    }
}
