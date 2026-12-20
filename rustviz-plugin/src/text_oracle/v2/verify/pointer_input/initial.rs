//! A live loan of b does not tell us which field, if any, once
//! received &b. For that separate claim follow the initializing
//! operand from the indexed Ref through its reborrow into the field.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) struct Initial {
    #[serde(serialize_with = "location")]
    issue: Location,
    #[serde(serialize_with = "location")]
    reborrow: Location,
    #[serde(serialize_with = "location")]
    aggregate: Location,
    operand: usize,
    pub written: String,
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn initial_borrow(
        &self,
        input: &Input<'tcx>,
        prior: usize,
        md: &MoveData<'tcx>,
    ) -> Option<Initial> {
        let root = input.reference.local;
        let [ProjectionElem::Field(index, _)] = input.reference.projection.as_slice() else {
            return None;
        };
        let &[aggregate] = self.definitions.get(&root)?.as_slice() else {
            return None;
        };
        let (dest, Rvalue::Aggregate(kind, parts)) = self.assignment(aggregate)? else {
            return None;
        };
        let operand = index.index();
        if dest.as_local() != Some(root)
            || !self.mir.local_decls[root].is_user_variable()
            || !matches!(
                self.component(kind, operand, parts.len())?,
                Component::Field { .. } | Component::Tuple(_)
            )
            || !self.prefix_from(input.site.address, |at| at == aggregate)
        {
            return None;
        }
        let Operand::Move(saved) = parts.get(*index)? else {
            return None;
        };
        let slot = saved.as_local()?;
        let &[reborrow] = self.definitions.get(&slot)?.as_slice() else {
            return None;
        };
        let (value, Rvalue::Ref(_, BorrowKind::Shared, from)) = self.assignment(reborrow)? else {
            return None;
        };
        let (&issue, loan) = self.bwf.borrow_set.location_map().get_index(prior)?;
        let (first, Rvalue::Ref(_, BorrowKind::Shared, source)) = self.assignment(issue)? else {
            return None;
        };
        if value != saved
            || self.mir.local_decls[slot].is_user_variable()
            || !self.independent_slot(slot)
            || self.prior_value(*saved, aggregate, true)? != reborrow
            || md.loc_map[aggregate]
                .iter()
                .filter(|&&j| md.move_paths[md.moves[j].path].place == *saved)
                .count()
                != 1
            || first.as_local() != Some(from.local)
            || from.projection.as_slice() != [ProjectionElem::Deref]
            || issue.successor_within_block() != reborrow
            || !self.real_edge(issue, reborrow)
            || loan.assigned_place() != *first
            || loan.borrowed_place() != *source
            || self.issues.contains_key(&reborrow)
            || !self
                .mir
                .source_info(issue)
                .span
                .source_equal(self.mir.source_info(reborrow).span)
            || !self
                .mir
                .source_info(aggregate)
                .span
                .contains(self.mir.source_info(issue).span)
            || self.mir.source_info(aggregate).span.from_expansion()
        {
            return None;
        }
        let expr = self.written_pointer(issue)?;
        let rustc_hir::ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, Mutability::Not, inner) =
            expr.kind
        else {
            return None;
        };
        let name = self.named(*source)?;
        let written = self.pointer_spelling(expr.span)?;
        if source.as_local().is_none()
            || !matches!(inner.kind, rustc_hir::ExprKind::Path(..))
            || written != format!("&{}", name.name)
        {
            return None;
        }
        Some(Initial {
            issue,
            reborrow,
            aggregate,
            operand,
            written,
        })
    }
}
