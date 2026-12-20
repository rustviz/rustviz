//! A copied raw argument can feed a call that returns a raw pointer
//! of the same type. Prove the input and normal result independently.
//! The same type says nothing about equality of pointer values.
use super::*;
use rustc_hir::{ExprKind, Node};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::text_oracle::v2) struct Returned {
    #[serde(serialize_with = "location")]
    copy: Location,
    source: PlaceId,
    slot: PlaceId,
    #[serde(serialize_with = "location")]
    call: Location,
    #[serde(serialize_with = "location")]
    normal: Location,
    result: PlaceId,
    pub label: String,
    pub pointer: String,
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn copied_pointer(&self, p: &Proven, md: &MoveData<'tcx>) -> Option<Returned> {
        let Fact::Copy {
            source,
            to:
                Destination::Call {
                    argument: 1,
                    explicit_drop: false,
                    for_loop: false,
                    ..
                },
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(copy)) = p.domain.witness else {
            return None;
        };
        let (stage, Rvalue::Use(Operand::Copy(from))) = self.assignment(copy)? else {
            return None;
        };
        let src = from.as_local()?;
        let pointer = self.raw_type(src)?;
        let call = p.delivery()?;
        let TerminatorKind::Call {
            args,
            destination,
            target: Some(bb),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let result = destination.as_local()?;
        let normal = bb.start_location();
        if args.len() != 1
            || !self.real_edge(call, normal)
            || !self.reachable.contains(&call)
            || self.definitions.get(&result)?.as_slice() != [call]
            || self.mir.local_decls[result].is_user_variable()
            || self.raw.mir.names.contains_key(&result.as_u32())
            || result.index() <= self.mir.arg_count
            || self.named(*from)?.ne(source)
            || self.consumer(copy, *stage)? != call
            || copy.successor_within_block() != call
            || !self.real_edge(copy, call)
        {
            return None;
        }
        let operand::Target {
            slot,
            expression,
            label,
            comparison,
            ..
        } = self.pointer_target(call, 0, md)?;
        if comparison
            || *stage != slot
            || !self
                .mir
                .source_info(copy)
                .span
                .source_equal(expression.span)
            || self.pointer_spelling(expression.span)? != source.name
        {
            return None;
        }
        let ExprKind::Path(ref path) = expression.kind else {
            return None;
        };
        let Node::Expr(application) = self.tcx.parent_hir_node(expression.hir_id) else {
            return None;
        };
        if !self
            .mir
            .source_info(call)
            .span
            .source_equal(application.span)
        {
            return None;
        }
        let tabs = self.tcx.typeck(expression.hir_id.owner.def_id);
        let same = |t| self.tcx.erase_and_anonymize_regions(t);
        let ty = same(self.mir.local_decls[src].ty);
        if !matches!(
            tabs.qpath_res(path, expression.hir_id),
            rustc_hir::def::Res::Local(_)
        ) || same(tabs.expr_ty_opt(expression)?) != ty
            || same(tabs.expr_ty_adjusted_opt(expression)?) != ty
            || same(stage.ty(self.mir, self.tcx).ty) != ty
            || same(tabs.expr_ty_opt(application)?) != ty
            || same(self.mir.local_decls[result].ty) != ty
        {
            return None;
        }
        Some(Returned {
            copy,
            source: source.id.clone(),
            slot: PlaceId::new(self.tcx, slot),
            call,
            normal,
            result: PlaceId::local(result),
            label,
            pointer,
        })
    }
}
