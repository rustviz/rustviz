//! Replacing an unnamed referent. Keep the slot, its old destructor
//! and the incoming value distinct. The written expression names the
//! destination, without assuming an arbitrary trait call returns a
//! reference into its receiver.
use super::*;
use rustc_hir::{
    intravisit::{self, Visitor},
    Expr, ExprKind,
};
use rustc_span::Span;

struct Assignment(Span, Vec<Span>);

impl<'v> Visitor<'v> for Assignment {
    fn visit_expr(&mut self, e: &'v Expr<'v>) {
        if let ExprKind::Assign(lhs, _, _) = e.kind {
            if lhs.span.source_equal(self.0) {
                self.1.push(lhs.span);
            }
        }
        intravisit::walk_expr(self, e);
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Require both MIR operations to identify exactly the same
    // left-hand expression. No span covering a parent expression or
    // another operand, even on the same source row, qualifies.
    fn replacement_label(&self, drop: Location, store: Location) -> Option<String> {
        let span = self.mir.source_info(store).span;
        if span.is_dummy()
            || span.from_expansion()
            || !self.mir.source_info(drop).span.source_equal(span)
        {
            return None;
        }
        let mut matches = Assignment(span, Vec::new());
        matches.visit_body(
            self.tcx
                .hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?,
        );
        let &[lhs] = matches.1.as_slice() else {
            return None;
        };
        let label = self.tcx.sess.source_map().span_to_snippet(lhs).ok()?;
        // Do not interpolate arbitrary programs or comments into
        // prose. This is a display limit, never evidence of a write.
        (label.len() <= 80
            && label.chars().all(|c| {
                c.is_alphanumeric() || matches!(c, '_' | '.' | '*' | '[' | ']' | '(' | ')' | ':')
            }))
        .then_some(label)
    }

    fn replacement_value(
        &self,
        p: Place<'tcx>,
        store: Location,
    ) -> Option<(WrittenValue, Location)> {
        let producer = self.prior(p, store)?;
        if let Some((out, expr)) = self.assignment(producer) {
            if *out != p {
                return None;
            }
            let value = match expr {
                Rvalue::Use(op @ Operand::Move(q)) if self.passing(op) == Some(Pass::Move) => {
                    WrittenValue::Moved(self.named(*q)?)
                }
                Rvalue::Aggregate(kind, _) => {
                    let AggregateKind::Adt(id, tag, _, _, None) = **kind else {
                        return None;
                    };
                    let adt = self.tcx.adt_def(id);
                    if !adt.is_enum() {
                        return None;
                    }
                    WrittenValue::Constructed(adt.variant(tag).name.to_string())
                }
                _ => return None,
            };
            return Some((value, producer));
        }
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(_),
            ..
        } = self.term(producer)?
        else {
            return None;
        };
        if *destination != p {
            return None;
        }
        Some((
            WrittenValue::Returned(self.callee(producer, func)?),
            producer,
        ))
    }

    // Which binding supplies the receiver? This is only a location
    // for the caption. Do not resolve the old value to that binding.
    fn receiver_anchor(
        &self,
        mut ptr: Local,
        mut at: Location,
        route: &mut Vec<Location>,
    ) -> Option<Named> {
        let mut seen = BTreeSet::new();
        while seen.insert(ptr) {
            if self.names.contains_key(&ptr) {
                return self.named(Place::from(ptr));
            }
            let point = self.prior(Place::from(ptr), at)?;
            if let Some((_, Rvalue::Ref(_, BorrowKind::Mut { .. } | BorrowKind::Shared, q))) =
                self.assignment(point)
            {
                ptr = q.local;
            } else {
                let TerminatorKind::Call {
                    func,
                    args,
                    destination,
                    target: Some(_),
                    ..
                } = self.term(point)?
                else {
                    return None;
                };
                let id = func.const_fn_def()?.0;
                if destination.as_local() != Some(ptr)
                    || !self
                        .tcx
                        .opt_associated_item(id)
                        .is_some_and(|a| a.is_method())
                {
                    return None;
                }
                ptr = args.first()?.node.place()?.local;
            }
            at = point;
            route.push(at);
        }
        None
    }

    pub(super) fn replaced_value(
        &self,
        store: Location,
    ) -> Option<(Named, ReplacedValue, Vec<Location>)> {
        let (place, Rvalue::Use(Operand::Move(input))) = self.assignment(store)? else {
            return None;
        };
        if place.projection.first() != Some(&ProjectionElem::Deref)
            || self.names.contains_key(&place.local)
            || self.mir[store.block].is_cleanup
        {
            return None;
        }
        let &[drop] = self.prev.get(&store)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Drop {
            place: old,
            target,
            replace: true,
            ..
        } = self.term(drop)?
        else {
            return None;
        };
        if place != old
            || target.start_location() != store
            || !self.real_edge(drop, store)
            || !place
                .ty(self.mir, self.tcx)
                .ty
                .needs_drop(self.tcx, self.mir.typing_env(self.tcx))
        {
            return None;
        }
        let lhs = self.replacement_label(drop, store)?;
        let (value, producer) = self.replacement_value(*input, store)?;
        let mut route = Vec::new();
        let info = self.mir.local_decls[place.local].local_info();
        let anchor = if let LocalInfo::StaticRef {
            def_id,
            is_thread_local: false,
        } = *info
        {
            let address = self.prior(Place::from(place.local), drop)?;
            let (_, Rvalue::Use(Operand::Constant(k))) = self.assignment(address)? else {
                return None;
            };
            if k.check_static_ptr(self.tcx) != Some(def_id) || !def_id.is_local() {
                return None;
            }
            route.push(address);
            let WrittenValue::Moved(source) = &value else {
                return None;
            };
            source.clone()
        } else {
            self.receiver_anchor(place.local, drop, &mut route)?
        };
        route.reverse();
        route.insert(0, producer);
        let block = runtime::Replay::new(self)?.replaced_referent(self, drop, *place)?;
        Some((
            anchor,
            ReplacedValue {
                drop,
                block,
                lhs,
                value,
            },
            route,
        ))
    }
}
