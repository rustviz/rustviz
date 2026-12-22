//! Only the normal results of known methods and small, fully inspected
//! helper bodies. Unknown calls invalidate any exposed caller state.
use super::*;
impl<'a, 'tcx> Walk<'a, 'tcx> {
    // Interpret just straight-line stores between reference arguments.
    // Every assignment, and the sole terminator, must be understood.
    pub(super) fn simple_store(&mut self, id: DefId, at: Location, args: &[Origin], drop: bool) -> Option<()> {
        if !id.is_local()
            || !matches!(self.tcx.def_kind(id), rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn)
            || !crate::portable::has_body(self.tcx, id.expect_local())
        {
            return None;
        }
        let b = &crate::portable::get_body_with_borrowck_facts(self.tcx, id.expect_local()).body;
        let block = &b[START_BLOCK];
        if b.basic_blocks.len() != 1
            || !matches!(block.terminator().kind, TerminatorKind::Return)
            || b.arg_count != args.len()
            || block.statements.len() > 12
        {
            return None;
        }
        let mut locals = BTreeMap::new();
        for (i, arg) in b.args_iter().zip(args) {
            locals.insert(i, arg.clone());
        }
        let mut write = None;
        for st in &block.statements {
            if matches!(st.kind, StatementKind::StorageLive(_) | StatementKind::StorageDead(_) | StatementKind::Nop) {
                continue;
            }
            let StatementKind::Assign(a) = &st.kind else { return None };
            if a.0.as_local() == Some(RETURN_PLACE)
                && matches!(&a.1,Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit())
            {
                continue;
            }
            let (to, rv) = &**a;
            let Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) = rv else { return None };
            let read = |p: Place<'tcx>| {
                let mut v = locals.get(&p.local)?;
                for e in p.projection {
                    v = match e {
                        ProjectionElem::Deref => self.get(&v.slot()?),
                        ProjectionElem::Field(f, _) => v.field(f.index())?,
                        _ => return None,
                    };
                }
                Some(v.clone())
            };
            let value = read(*p)?;
            if to.projection.is_empty() {
                locals.insert(to.local, value);
            } else {
                if write.is_some() {
                    return None;
                }
                let (base, ProjectionElem::Deref) = to.iter_projections().last()? else { return None };
                let slot = read(base.to_place(self.tcx))?.slot()?;
                if value.referent().is_none() {
                    return None;
                }
                write = Some((slot, value));
            }
        }
        let (slot, value) = write?;
        let how = if drop { Change::Destructor } else { Change::Call(self.tcx.item_name(id).to_string()) };
        self.put(at, slot, value, how);
        Some(())
    }

    pub(super) fn call(&mut self, at: Location) -> Option<Origin> {
        let tcx = self.tcx;
        let body = self.body;
        let TerminatorKind::Call { func, args, .. } = &body[at.block].terminator().kind else { return None };
        let (id, types) = func.const_fn_def()?;
        let values = args.iter().map(|a| self.read(&a.node)).collect::<Vec<_>>();
        let first = values.first()?;
        if tcx.is_diagnostic_item(sym::mem_swap, id) {
            let (left, right) = (first.slot()?, values.get(1)?.slot()?);
            let l = self.get(&left).clone();
            let r = self.get(&right).clone();
            self.put(at, left, r, Change::Swap);
            self.put(at, right, l, Change::Swap);
            return Some(Origin::Unknown);
        }
        if id.is_local() {
            if tcx.trait_of_assoc(id).is_none() && args.len() == 2 && args[0].node.ty(body, tcx).is_mutable_ptr() {
                self.simple_store(id, at, &values, false)?;
                return Some(Origin::Unknown);
            }
            return None;
        }
        if !matches!(tcx.crate_name(id.krate).as_str(), "core" | "alloc" | "std") {
            return None;
        }
        let t = args[0].node.ty(body, tcx);
        let receiver = t.builtin_deref(true);
        let name = tcx.opt_item_name(id)?;
        // Only inherent methods on the actual library type, never a
        // trait method with the same spelling, or an arbitrary free call.
        let inherent = tcx.impl_of_assoc(id).is_some_and(|d| {
            tcx.impl_opt_trait_ref(d).is_none() && {
                let own = tcx.type_of(d).skip_binder();
                let target = receiver.unwrap_or(t);
                (own.is_slice() && target.is_slice())
                    || own.ty_adt_def().is_some_and(|v| Some(v) == target.ty_adt_def())
            }
        });
        if inherent && receiver.is_some_and(|v| string(tcx, v)) {
            let slot = first.slot()?;
            if name.as_str() == "push" && slot.1.is_empty() {
                self.result.pushes.insert(at, slot.0);
                self.memory.remove(&slot.0);
                return Some(Origin::Unknown);
            }
            return None;
        }
        if tcx.is_diagnostic_item(rustc_span::Symbol::intern("option_unwrap"), id) {
            return first.field(0).cloned();
        }
        if inherent && receiver.is_some_and(|t| option(tcx, t)) && name.as_str() == "as_mut" {
            let mut s = first.slot()?;
            if !matches!(self.get(&s), Origin::Fields(Some(1), ..)) {
                return None;
            }
            s.1.push(0);
            return Some(Origin::Fields(Some(1), vec![Origin::Pointer(s)]));
        }
        let error = t.ty_adt_def().is_some_and(|d| tcx.is_diagnostic_item(sym::Result, d.did()));
        if inherent && ((option(tcx, t) && name.as_str() == "map") || (error && name.as_str() == "unwrap_or_else")) {
            let ty::Closure(def, _) = *args.get(1)?.node.ty(body, tcx).kind() else { return None };
            self.result
                .closures
                .push((def, Invocation { holder: self.source(args[0].node.place()?.as_local()?), error }));
            return None;
        }
        if receiver.and_then(|v| v.ty_adt_def()).is_some_and(|d| tcx.is_diagnostic_item(sym::Vec, d.did()))
            && t.is_mutable_ptr()
        {
            match crate::facts::draw_model::call_protocol(tcx, func) {
                Some("deref") => return Some(first.clone()),
                Some("index") if types.get(1).and_then(|a| a.as_type()).is_some_and(|t| t.is_usize()) => {
                    // Quote the MIR index operand. Never use it to read a value.
                    let operand = args.get(1)?.node.constant()?;
                    let index = operand.const_.try_to_scalar_int()?.to_bits_unchecked();
                    let mut s = first.slot()?;
                    s.1.push(usize::try_from(index).ok()?);
                    return Some(Origin::Pointer(s));
                }
                _ => {}
            }
        }
        None
    }
}
