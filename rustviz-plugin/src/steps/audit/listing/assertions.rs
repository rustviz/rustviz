//! Recover each comparison from the expanded source, including ones
//! inside a short-circuit operand. In the macro itself the two
//! borrowed expressions are written in tuple order, before the test.
use super::*;
use crate::steps::{formatting::Consumer, history::Action};
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    ExprKind as E,
};
use rustc_span::Symbol;

struct Comparisons<'tcx> {
    tcx: TyCtxt<'tcx>,
    calls: Vec<(&'tcx hir::Expr<'tcx>, bool)>,
}
impl<'tcx> Visitor<'tcx> for Comparisons<'tcx> {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if let E::Match(..) = e.kind {
            if let Some(id) = e.span.ctxt().outer_expn_data().macro_def_id {
                for (name, equal) in [("assert_eq_macro", true), ("assert_ne_macro", false)] {
                    if Some(id) == self.tcx.get_diagnostic_item(Symbol::intern(name)) {
                        self.calls.push((e, equal));
                    }
                }
            }
        }
        intravisit::walk_expr(self, e);
    }
}

pub(super) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    record: &Record,
    locate: impl Fn(Span) -> Option<Site>,
) -> Result<()> {
    let Some(Ok(proof)) = &record.proof else {
        return Ok(());
    };
    let mut found = Comparisons { tcx, calls: vec![] };
    found.visit_body(tcx.hir_body_owned_by(record.def));
    for path in proof.iter() {
        let h = &path.value.observed;
        let mut claims = BTreeMap::new();
        for event in &h.events {
            if let Action::Call {
                path,
                definition,
                args,
                format: Some(Consumer::Compare { equal }),
                ..
            } = &event.action
            {
                ensure!(
                    claims.insert(*path, (definition, args, *equal)).is_none(),
                    "repeated assertion"
                );
            }
        }
        for &(expr, equal) in &found.calls {
            let expansion = expr.span.ctxt().outer_expn_data();
            let site = locate(expansion.call_site).context("comparison site")?;
            if !super::entered(h, site) {
                continue;
            }
            let (head, _) = printed::invocation(file, site)?;
            let (definition, args, polarity) = claims.remove(&head).context("missing assertion")?;
            ensure!(
                equal == polarity
                    && *definition
                        == tcx
                            .def_path_str(expansion.macro_def_id.context("comparison definition")?),
                "wrong comparison"
            );
            let E::Match(tuple, [_], hir::MatchSource::Normal) = expr.kind else {
                bail!("comparison bindings")
            };
            let E::Tup(fields) = tuple.kind else {
                bail!("comparison tuple")
            };
            ensure!(
                fields.len() == 2 && args.len() == fields.len(),
                "comparison arity"
            );
            let mut start = head.end;
            for (field, input) in fields.iter().zip(args) {
                let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, source) = field.kind
                else {
                    bail!("comparison address")
                };
                let arg = locate(source.span.source_callsite()).context("comparison argument")?;
                ensure!(
                    start < arg.start && arg.end < site.end,
                    "misplaced comparison argument"
                );
                printed::supplier(h, input, arg)?;
                start = arg.end;
            }
        }
        ensure!(claims.is_empty(), "extra assertion");
    }
    Ok(())
}
