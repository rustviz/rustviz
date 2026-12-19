//! A match on &v[..] receives a separate reference to the slice.
//! A match on v[..] mentions the indexed place directly instead.
use super::{project::Access, *};
use rustc_hir::{
    intravisit::{self, Visitor},
    Expr, ExprKind, MatchSource,
};
use rustc_span::Span;

struct Scrutinee {
    reference: Span,
    brackets: Span,
    found: usize,
}

impl<'h> Visitor<'h> for Scrutinee {
    fn visit_expr(&mut self, e: &'h Expr<'h>) {
        if let ExprKind::Match(value, _, MatchSource::Normal) = e.kind {
            if let ExprKind::AddrOf(_, _, indexed) = value.kind {
                if let ExprKind::Index(_, _, brackets) = indexed.kind {
                    if !e.span.from_expansion()
                        && !value.span.from_expansion()
                        && !indexed.span.from_expansion()
                        && value.span.source_equal(self.reference)
                        && brackets.source_equal(self.brackets)
                    {
                        self.found += 1;
                    }
                }
            }
        }
        intravisit::walk_expr(self, e);
    }
}

impl Compiler<'_, '_> {
    // projected_use already tied the Ref to the direct return of
    // this operator. Also check how that reference is consumed.
    pub(super) fn match_recipient(
        &self,
        issue: Location,
        call: Location,
        store: Location,
    ) -> Option<Named> {
        let (dst, Rvalue::Ref(_, BorrowKind::Shared, q)) = self.assignment(store)? else {
            return None;
        };
        let holder = dst.as_local()?;
        let decl = &self.mir.local_decls[holder];
        if holder.index() <= self.mir.arg_count
            || self.names.contains_key(&holder)
            || decl.is_user_variable()
            || !matches!(decl.ty.kind(), ty::Ref(_, inner, m) if inner.is_slice() && !m.is_mut())
            || self.definitions.get(&holder)?.as_slice() != [store]
            || self.mir[store.block].is_cleanup
        {
            return None;
        }
        let mention = self.mir[store.block]
            .statements
            .get(store.statement_index + 1)?;
        if !matches!(&mention.kind, StatementKind::PlaceMention(p) if **p == *dst) {
            return None;
        }
        let (_, Rvalue::Ref(_, BorrowKind::Shared, base)) = self.assignment(issue)? else {
            return None;
        };
        if !base
            .projection
            .iter()
            .all(|e| matches!(e, ProjectionElem::Field(..)))
        {
            return None;
        }
        self.run(issue, store)?;
        let target = self.indexed_target(*q, store, Access::Reference(store))?;
        if target.route != [issue, call] || self.operator_expression(call)? != target.dest.name {
            return None;
        }
        let mut site = Scrutinee {
            reference: self.mir.source_info(store).span,
            brackets: self.mir.source_info(call).span,
            found: 0,
        };
        if site.reference.is_dummy() || site.reference.from_expansion() {
            return None;
        }
        site.visit_body(
            self.tcx
                .hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?,
        );
        (site.found == 1).then(|| Named {
            id: PlaceId::local(holder),
            name: "the match".into(),
            ty: Category::SharedRef,
            components: vec![],
        })
    }
}
