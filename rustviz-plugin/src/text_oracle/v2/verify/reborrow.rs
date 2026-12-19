//! A binding can receive a reborrow of an unnamed reference, e.g.
//! let r: &T = &mut x. The mutable borrow of x and the shared borrow
//! of *tmp are different loans. StorageDead(tmp) can kill the latter
//! in Borrows while BOTH inferred regions continue.
use super::*;
use crate::row_space::RowOf;

#[derive(Debug, Serialize)]
pub(in super::super) struct Binding {
    pub parent: Loan,
    reference: PlaceId,
    #[serde(serialize_with = "location")]
    issue: Location,
    borrowed: PlaceId,
    holder: Named,
    pub kind: LoanKind,
    region: u32,
    pub end: Option<End>,
}

#[derive(Debug, Serialize)]
pub(in super::super) struct End {
    index: usize,
    #[serde(serialize_with = "location")]
    from: Location,
    #[serde(serialize_with = "location")]
    to: Location,
    pub tracking_only: bool,
}

impl state::State<'_, '_> {
    pub(super) fn bound_reborrow(
        &mut self,
        c: &Compiler<'_, '_>,
        p: &Proven,
        rows: &marks::Rows,
    ) -> Option<Binding> {
        let Fact::Store {
            dest,
            origin: None,
            stored: None,
            iterator: false,
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(issue)) = p.domain.witness else {
            return None;
        };
        if p.execution.interval.is_some()
            || p.execution.static_ref.is_some()
            || p.execution.phrase.is_some()
            || p.execution.result_type.is_some()
            || !matches!(dest.ty, Category::SharedRef | Category::MutRef)
        {
            return None;
        }
        let (slot, Rvalue::Ref(region, kind, place)) = c.assignment(issue)? else {
            return None;
        };
        let ty::ReVar(vid) = region.kind() else {
            return None;
        };
        let region = vid.as_u32();
        let kind = match (kind, dest.ty) {
            (BorrowKind::Shared, Category::SharedRef) => LoanKind::Shared,
            (
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                Category::MutRef,
            ) => LoanKind::Mutable,
            _ => return None,
        };
        let borrowed = PlaceId::new(c.tcx, *place);
        let tmp = place.local;
        if !matches!(place.projection.as_slice(), [ProjectionElem::Deref])
            || slot.as_local() != Some(dest.id.local)
            || c.named(*slot).as_ref() != Some(dest)
            || c.shadowed.contains(&slot.local)
            || c.exposed.contains(&tmp)
            || tmp.index() <= c.mir.arg_count
            || c.mir.local_decls[tmp].is_user_variable()
            || c.names.contains_key(&tmp)
            || c.raw.mir.names.contains_key(&tmp.as_u32())
            || c.uses.refs.get(&format!("{issue:?}"))
                != Some(&(issue, region, borrowed.clone(), kind))
        {
            return None;
        }

        // No join, call, intervening statement or other definition of
        // the intermediate slot. Do not infer the lender from the arrow.
        let &[first] = c.definitions.get(&tmp)?.as_slice() else {
            return None;
        };
        let (receiver, Rvalue::Ref(_, _, source)) = c.assignment(first)? else {
            return None;
        };
        let span = c.mir.source_info(issue).span;
        if receiver.as_local() != Some(tmp)
            || first.successor_within_block() != issue
            || !c.real_edge(first, issue)
            || span.from_expansion()
            || c.mir.source_info(first).span != span
            || c.shadowed.contains(&source.local)
            || !c.names.contains_key(&source.local)
            || source
                .projection
                .iter()
                .any(|q| !matches!(q, ProjectionElem::Deref | ProjectionElem::Field(..)))
        {
            return None;
        }
        let parent = c.at_issue(first)?;
        let ty::Ref(_, _, mutability) = c.mir.local_decls[tmp].ty.kind() else {
            return None;
        };
        if parent.receiver.is_some()
            || parent.source != c.named(*source)?
            || parent.region == region
            || parent.kind == LoanKind::Unique
            || (parent.kind == LoanKind::Mutable) != mutability.is_mut()
        {
            return None;
        }
        let mut result = Binding {
            parent,
            reference: PlaceId::new(c.tcx, *receiver),
            issue,
            borrowed,
            holder: dest.clone(),
            kind,
            region,
            end: None,
        };
        if result.parent.kind == LoanKind::Shared {
            // BorrowSet deliberately omits this kind of reborrow.
            if kind != LoanKind::Shared || c.bwf.borrow_set.location_map().contains_key(&issue) {
                return None;
            }
        } else {
            let index = *c.issues.get(&issue)?;
            let data = c.bwf.borrow_set.location_map().get(&issue)?;
            if !c.raw.issued.contains(&(index as u32, loc(issue)))
                || data.borrowed_place() != *place
                || data.assigned_place() != *slot
                || data.region().as_u32() != region
            {
                return None;
            }
            let line = rows.get(&c.tcx.row_of(span).0)?.0;
            let boundary = p.execution.pending_let.unwrap_or(line);
            result.end = Some(self.reborrow_end(c, &result, index, rows, boundary)?);
        }
        Some(result)
    }

    // Follow the actual statements until the first loss of the
    // tracked child. A later merge or a kill elsewhere is insufficient.
    fn reborrow_end(
        &mut self,
        c: &Compiler<'_, '_>,
        binding: &Binding,
        index: usize,
        rows: &marks::Rows,
        line: usize,
    ) -> Option<End> {
        let parent = &binding.parent;
        let issue = binding.issue;
        let tmp = binding.reference.local;
        let outer = parent.index?;
        let child = c.raw.regions.get(&binding.region)?;
        let original = c.raw.regions.get(&parent.region)?;
        if !self.in_scope(index, issue, true) {
            return None;
        }
        let mut from = issue;
        for _ in issue.statement_index..c.mir[issue.block].statements.len() {
            let to = from.successor_within_block();
            if !c.real_edge(from, to)
                || !self.in_scope(outer, from, false)
                || !original.contains(&loc(from))
                || !child.contains(&loc(from))
            {
                return None;
            }
            if !self.in_scope(index, to, false) {
                let span = c.mir.source_info(from).span.source_callsite();
                if rows.get(&c.tcx.row_of(span).0)?.0 != line {
                    return None;
                }
                let tracking_only = child.contains(&loc(to));
                if tracking_only {
                    if !c.uses.storage.contains(&(tmp, from))
                        || self.in_scope(index, from, true)
                        || !original.contains(&loc(to))
                        || !self.in_scope(outer, to, false)
                    {
                        return None;
                    }
                } else if !self.in_scope(index, from, true) {
                    return None;
                }
                return Some(End {
                    index,
                    from,
                    to,
                    tracking_only,
                });
            }
            from = to;
        }
        None
    }
}
