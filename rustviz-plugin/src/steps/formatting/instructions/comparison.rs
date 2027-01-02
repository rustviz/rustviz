//! The panic branch identifies both private bindings. Follow the
//! comparison itself back to the same pair and the two written places.
use super::*;
use lowered::assertions::Test;

impl Reader<'_, '_> {
    fn equality(
        &mut self,
        loc: Location,
        answer: Local,
        switch: Location,
    ) -> Option<([Local; 2], bool)> {
        if self.body.terminator_loc(loc.block) != loc {
            let R::BinaryOp(mir::BinOp::Eq, pair) = self.set(answer)? else {
                return None;
            };
            return Some(([moved(&pair.0)?, moved(&pair.1)?], false));
        }
        self.pop()?;
        self.define(answer)?;
        let T::Call {
            func: O::Constant(f),
            args,
            call_source: mir::CallSource::OverloadedOperator,
            destination,
            target: Some(next),
            ..
        } = &self.body[loc.block].terminator().kind
        else {
            return None;
        };
        let ty::FnDef(def, _) = *f.const_.ty().kind() else {
            return None;
        };
        let [x, y] = args.as_ref() else { return None };
        if f.span.ctxt() != self.ctx
            || self.tcx.get_diagnostic_name(def)?.as_str() != "cmp_partialeq_eq"
            || destination.as_local() != Some(answer)
            || *next != switch.block
        {
            return None;
        }
        Some(([moved(&x.node)?, moved(&y.node)?], true))
    }

    fn field(&mut self, l: Local, index: usize) -> Option<Local> {
        if !self.bindings.insert(l) {
            return None;
        }
        let R::Use(O::Copy(p)) = self.set(l)? else {
            return None;
        };
        let [P::Field(i, ty)] = p.projection.as_ref() else {
            return None;
        };
        let ty::Tuple(types) = *self.ty(p.local).kind() else {
            return None;
        };
        (i.index() == index && self.same(*ty, self.ty(l)) && self.same(*types.get(index)?, *ty))
            .then_some(p.local)
    }

    // The successful arm stores () before dropping any argument owners.
    // As with printing, expose it after the drops. No written operation
    // may intervene between the assignment and the end of the tuple.
    fn close(&self, tuple: Local, finish: Location) -> Option<(Local, Location)> {
        let (to, value) = assigned(self.body, finish)?;
        if !self.ty(to).is_unit()
            || self.body.source_info(finish).span.ctxt() != self.ctx
            || !matches!(value,R::Use(O::Constant(c)) if c.const_.ty().is_unit())
        {
            return None;
        }
        let mut loc = finish.successor_within_block();
        let mut seen = BTreeSet::new();
        while seen.insert(loc) {
            let block = &self.body[loc.block];
            match block.statements.get(loc.statement_index).map(|s| &s.kind) {
                Some(S::StorageDead(l)) if *l == tuple => return Some((to, loc)),
                Some(S::StorageDead(_)) => loc = loc.successor_within_block(),
                None => {
                    let T::Drop {
                        place,
                        replace: false,
                        target,
                        ..
                    } = block.terminator().kind
                    else {
                        return None;
                    };
                    // The ordinary storage pass will reclaim the
                    // drops of earlier, borrowed producers. Leave
                    // all others subject to the formatter's check
                    // of its whole inputs in reverse order.
                    let owner = place.as_local()?;
                    if owner.index() <= self.body.arg_count
                        || self.body.local_decls[owner].is_user_variable()
                        || self.body.source_info(loc).span.ctxt() != self.ctx
                    {
                        return None;
                    }
                    loc = Location {
                        block: target,
                        statement_index: 0,
                    };
                }
                _ => return None,
            }
        }
        None
    }

    pub(super) fn compare(
        &mut self,
        test: Test,
        sink: Location,
        finish: Location,
    ) -> Option<(Expansion, Vec<usize>)> {
        if finish.block != test.success {
            return None;
        }
        let T::SwitchInt { discr, .. } = &self.body[sink.block].terminator().kind else {
            return None;
        };
        let operation = *self.before.last()?;
        let (operands, overloaded) = self.equality(operation, moved(discr)?, sink)?;
        for (&input, &pointer) in operands.iter().zip(test.fields.iter()).rev() {
            if overloaded {
                if self.reborrow(input)? != pointer {
                    return None;
                }
            } else {
                let R::Use(O::Copy(p)) = self.set(input)? else {
                    return None;
                };
                if !matches!(p.projection.as_ref(), [P::Deref])
                    || p.local != pointer
                    || !self.same(pointee(self.ty(pointer))?, self.ty(input))
                {
                    return None;
                }
            }
        }
        let tuple = self.field(test.fields[1], 1)?;
        if self.field(test.fields[0], 0)? != tuple {
            return None;
        }
        let at = self.pop()?;
        let S::PlaceMention(p) = &self.body[at.block].statements.get(at.statement_index)?.kind
        else {
            return None;
        };
        if p.as_local() != Some(tuple) {
            return None;
        }
        let sites = self.tokens.pair(self.file, test.span)?;
        let (issues, addresses) = self.addresses(tuple, 2, Some(&sites))?.into_iter().unzip();
        let (to, deliver) = self.close(tuple, finish)?;
        Some((
            Expansion {
                site: self.file.written(test.span).ok()?,
                path: self.tokens.path,
                definition: self.tcx.def_path_str(test.definition),
                to,
                output: to,
                result: Kind::UNIT,
                addresses,
                usage: Use::Comparison {
                    tuple,
                    fields: test.fields,
                    operation,
                    reborrows: overloaded.then_some(operands),
                },
                format: super::super::Consumer::Compare { equal: test.equal },
                sink,
                deliver,
            },
            issues,
        ))
    }
}
