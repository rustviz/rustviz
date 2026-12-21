use super::*;

impl Compiler<'_, '_> {
    // A temporary used by a comparison stays borrowed across the
    // comparison itself. Its normal endpoint is the success edge of
    // this very assertion. Nothing here describes the failure path.
    pub(super) fn until_assertion(
        &self,
        maker: Location,
        after: Location,
        dest: &Named,
    ) -> Option<Bound> {
        let (producer, issue) = self.tracking_temp(dest.id.local)?;
        let (slot, Rvalue::Ref(_, BorrowKind::Shared, _)) = self.assignment(issue)? else {
            return None;
        };
        if maker != producer || after != issue || !dest.id.projection.is_empty() {
            return None;
        }
        let method = self.consumer(issue, *slot)?;
        self.activation_method(issue, method)?;
        let TerminatorKind::Call {
            args,
            target: Some(normal),
            ..
        } = self.term(method)?
        else {
            return None;
        };
        let receiver = self.mir.source_info(maker).span;
        let expr = self.mir.source_info(method).span;
        if args.len() != 1
            || args[0].span != receiver
            || self.mir.source_info(issue).span != receiver
            || expr.from_expansion()
            || receiver.from_expansion()
            || !expr.contains(receiver)
            || expr.lo() != receiver.lo()
            || self.tcx.row_of(expr) != self.tcx.row_of(expr.shrink_to_hi())
        {
            return None;
        }
        let mut split = normal.start_location();
        for _ in 0..self.next.len() {
            let [next] = self.next.get(&split)?.as_slice() else {
                break;
            };
            if !self.real_edge(split, *next)
                || self.prev.get(next)?.as_slice() != [split]
                || *next == issue
            {
                return None;
            }
            split = *next;
        }
        let span = self.mir.source_info(split).span;
        if !span.from_expansion() || !span.source_callsite().contains(expr) {
            return None;
        }
        let mut ends = self.next.get(&split)?.iter().filter_map(|&leg| {
            let Cue::AssertSuccess { mac, .. } = self.assertion_success(split, leg)? else {
                return None;
            };
            Some(Bound::new(
                View::Assertion(mac),
                self.tracking_end(issue, split, leg)?,
                vec![maker, issue, method, split, leg],
            ))
        });
        let end = ends.next()?;
        ends.next().is_none().then_some(end)
    }

    // Borrowing a Ref<T> and matching an Option<&U> produced through
    // its Deref chain can have two exits. Only print the pair if both
    // are proved, including the exact projection copied on Some.
    pub(super) fn copy_through_option(
        &self,
        maker: Location,
        after: Location,
        dest: &Named,
    ) -> Option<Bound> {
        use rustc_hir::LangItem;
        let local = dest.id.local;
        if dest.id != PlaceId::local(local)
            || self.tracking_temp(local)? != (maker, after)
            || !self.tcx.is_diagnostic_item(
                rustc_span::Symbol::intern("RefCellRef"),
                self.mir.local_decls[local].ty.ty_adt_def()?.did(),
            )
        {
            return None;
        }
        let mut route = vec![maker];
        let mut borrow = after;
        let mut option = None;
        for _ in 0..=2 {
            let (slot, Rvalue::Ref(_, BorrowKind::Shared, _)) = self.assignment(borrow)? else {
                return None;
            };
            let call = self.consumer(borrow, *slot)?;
            let TerminatorKind::Call {
                func,
                args,
                destination,
                target: Some(normal),
                ..
            } = self.term(call)?
            else {
                return None;
            };
            if args.len() != 1 || !matches!(args[0].node,Operand::Move(q) if q==*slot) {
                return None;
            }
            route.extend([borrow, call]);
            let id = func.const_fn_def()?.0;
            if self.tcx.trait_of_assoc(id) != Some(self.tcx.lang_items().deref_trait()?) {
                self.activation_method(borrow, call)?;
                if borrow == after
                    || self.definitions.get(&destination.as_local()?)?.as_slice() != [call]
                {
                    return None;
                }
                option = Some((*destination, self.mir.terminator_loc(*normal)));
                break;
            }
            borrow = self.follow_reborrow(call, *destination)?;
            self.run(call, borrow)?;
        }
        let (result, split) = option?;
        let adt = result.ty(self.mir, self.tcx).ty.ty_adt_def()?;
        if !self.tcx.is_lang_item(adt.did(), LangItem::Option)
            || self.exposed.contains(&result.local)
        {
            return None;
        }
        let [a, b] = self.next.get(&split)?.as_slice() else {
            return None;
        };
        let variant = |leg| {
            let Cue::Enum {
                source, selected, ..
            } = self.single_cue(split, leg)?
            else {
                return None;
            };
            (source == PlaceId::local(result.local) && self.real_edge(split, leg))
                .then_some(selected)
        };
        let mut legs = [(*a, variant(*a)?), (*b, variant(*b)?)];
        if self.tcx.is_lang_item(legs[0].1, LangItem::OptionSome) {
            legs.swap(0, 1)
        }
        let [(no, n), (yes, y)] = legs;
        if !self.tcx.is_lang_item(n, LangItem::OptionNone)
            || !self.tcx.is_lang_item(y, LangItem::OptionSome)
        {
            return None;
        }
        let mut copy = yes;
        for _ in 0..self.next.len() {
            if self.assignment(copy).is_some() {
                break;
            }
            if !matches!(
                self.mir[copy.block]
                    .statements
                    .get(copy.statement_index)
                    .map(|s| &s.kind),
                Some(StatementKind::StorageLive(_) | StatementKind::StorageDead(_))
            ) && !matches!(self.term(copy), Some(TerminatorKind::FalseEdge { .. }))
            {
                return None;
            }
            copy = self
                .next
                .get(&copy)?
                .iter()
                .copied()
                .find(|&x| self.real_edge(copy, x))?;
        }
        self.run(yes, copy)?;
        let (_, Rvalue::Use(Operand::Copy(p))) = self.assignment(copy)? else {
            return None;
        };
        if p.local != result.local
            || !matches!(&p.projection[..],
            [ProjectionElem::Downcast(_,v),ProjectionElem::Field(field,t),ProjectionElem::Deref]
            if adt.variant(*v).def_id==y && field.index()==0 && t.is_ref())
        {
            return None;
        }
        let next = copy.successor_within_block();
        route.extend([split, no, yes, copy, next]);
        Some(Bound {
            view: View::OptionCopy,
            loans: vec![
                self.tracking_end(after, split, no)?,
                self.tracking_end(after, copy, next)?,
            ],
            route,
            activation: None,
        })
    }
}
