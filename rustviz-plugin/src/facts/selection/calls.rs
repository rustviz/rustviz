//! Only the normal results of known methods and small, fully inspected
//! helper bodies. Unknown calls invalidate any exposed caller state.
use super::*;
impl<'a, 'tcx> Walk<'a, 'tcx> {
    // Interpret just straight-line stores between reference arguments.
    // Every assignment, and the sole terminator, must be understood.
    pub(super) fn simple_store(&mut self, id: DefId, at: Location, args: &[Value], drop: bool) -> Option<()> {
        if !id.is_local()
            || !matches!(self.tcx.def_kind(id), rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn)
            || !self.tcx.is_mir_available(id)
        {
            return None;
        }
        let b = self.tcx.optimized_mir(id);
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

    // A local scalar-to-enum function may build its result in a
    // different arm for each argument. Evaluate only a pure path of
    // scalar tests and aggregates, with no calls, loops or indirect stores.
    fn scalar_result(&self, id: DefId, values: &[Value]) -> Option<Value> {
        let [Value::Number(n)] = values else { return None };
        let tcx = self.tcx;
        if !matches!(tcx.def_kind(id), rustc_hir::def::DefKind::Fn) || !tcx.is_mir_available(id) {
            return None;
        }
        let b = tcx.optimized_mir(id);
        let arg = Local::from_usize(1);
        if b.arg_count != 1
            || !b.local_decls[arg].ty.is_integral()
            || b.basic_blocks.len() > 16
            || !b.return_ty().ty_adt_def().is_some_and(|d| d.is_enum())
        {
            return None;
        }
        let mut sub = Walk {
            tcx,
            body: b,
            exposed: BTreeSet::new(),
            memory: BTreeMap::from([(arg, Value::Number(*n))]),
            named: BTreeSet::new(),
            result: Selection::default(),
        };
        let mut bb = START_BLOCK;
        let mut seen = BTreeSet::new();
        while seen.insert(bb) {
            for st in &b[bb].statements {
                match &st.kind {
                    StatementKind::StorageDead(l) | StatementKind::StorageLive(l) => {
                        sub.memory.remove(l);
                    }
                    StatementKind::Assign(a) => {
                        let l = a.0.as_local()?;
                        if matches!(a.1, Rvalue::Ref(..) | Rvalue::RawPtr(..)) {
                            return None;
                        }
                        let value = sub.evaluate(&a.1)?;
                        if value.size() > 32 {
                            return None;
                        }
                        sub.memory.insert(l, value);
                    }
                    _ => return None,
                }
            }
            match &b[bb].terminator().kind {
                TerminatorKind::Goto { target } => bb = *target,
                TerminatorKind::SwitchInt { discr, targets } => {
                    bb = targets.target_for_value(sub.read(discr).number()?)
                }
                TerminatorKind::Return => {
                    let Value::Fields(v, f, _) = sub.memory.remove(&RETURN_PLACE)? else { return None };
                    return Some(Value::Fields(v, f, None));
                }
                _ => return None,
            }
        }
        None
    }

    pub(super) fn call(&mut self, at: Location) -> Option<Value> {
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
            return Some(Value::Unknown);
        }
        if id.is_local() {
            if args.len() == 1 && matches!(first, Value::Number(_)) {
                return self.scalar_result(id, &values);
            }
            if tcx.trait_of_assoc(id).is_none() && args.len() == 2 && args[0].node.ty(body, tcx).is_mutable_ptr() {
                self.simple_store(id, at, &values, false)?;
                return Some(Value::Unknown);
            }
            return None;
        }
        if tcx.trait_of_assoc(id).is_some_and(|d| tcx.is_diagnostic_item(sym::From, d))
            && types.get(0).and_then(|t| t.as_type()).is_some_and(|t| string(tcx, t))
            && matches!(types.get(1).and_then(|t|t.as_type()).map(|t|t.kind()),Some(ty::Ref(_,t,_)) if t.is_str())
        {
            return Some(first.clone());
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
                return Some(Value::Unknown);
            }
            let Value::Text(n) = self.get(&slot) else { return None };
            return match name.as_str() {
                "len" => Some(Value::Number(*n as u128)),
                "is_empty" if slot.1.is_empty() => Some(Value::Empty(slot.0, *n == 0)),
                _ => None,
            };
        }
        if tcx.is_diagnostic_item(rustc_span::Symbol::intern("option_unwrap"), id) {
            return Some(match first {
                Value::Next(s) => Value::Pointer(s.clone()),
                _ => first.field(0).cloned().unwrap_or_default(),
            });
        }
        if inherent && receiver.is_some_and(|t| option(tcx, t)) && name.as_str() == "as_mut" {
            let mut s = first.slot()?;
            if !matches!(self.get(&s), Value::Fields(Some(1), ..)) {
                return None;
            }
            s.1.push(0);
            return Some(Value::Fields(Some(1), vec![Value::Pointer(s)], None));
        }
        let error = t.ty_adt_def().is_some_and(|d| tcx.is_diagnostic_item(sym::Result, d.did()));
        if inherent && ((option(tcx, t) && name.as_str() == "map") || (error && name.as_str() == "unwrap_or_else")) {
            let ty::Closure(def, _) = *args.get(1)?.node.ty(body, tcx).kind() else { return None };
            // A static closure frame covers every iteration. The
            // discriminant can change even on a deterministic back edge.
            if structural::cyclic(body, at.block) {
                return None;
            }
            let Value::Fields(Some(1), _, from) = first else { return None };
            // Some(number) can copy a mutable binding. A later write
            // changes number without changing the closure argument.
            let argument = from.filter(|&l| {
                self.named.contains(&l) && !body.local_decls[l].mutability.is_mut() && !self.exposed.contains(&l)
            });
            self.result
                .closures
                .push((def, Invocation { holder: self.source(args[0].node.place()?.as_local()?), error, argument }));
            return None;
        }
        if inherent && name.as_str() == "iter_mut" && receiver.is_some_and(|v| v.is_slice()) {
            return Some(Value::First(first.slot()?));
        }
        if tcx.is_lang_item(id, LangItem::IteratorNext) {
            let slot = first.slot()?;
            let Value::First(mut s) = self.get(&slot).clone() else { return None };
            self.memory.remove(&slot.0);
            s.1.push(0);
            return Some(Value::Next(s));
        }
        if receiver.and_then(|v| v.ty_adt_def()).is_some_and(|d| tcx.is_diagnostic_item(sym::Vec, d.did())) {
            let protocol = crate::facts::draw_model::call_protocol(tcx, func);
            if protocol == Some("deref") && t.is_mutable_ptr() {
                return Some(first.clone());
            }
            if protocol == Some("index")
                && t.is_mutable_ptr()
                && types.get(1).and_then(|a| a.as_type()).is_some_and(|t| t.is_usize())
            {
                let mut s = first.slot()?;
                s.1.push(usize::try_from(values.get(1)?.number()?).ok()?);
                return Some(Value::Pointer(s));
            }
        }
        None
    }
}
