//! A spelling belongs to an expression, never to an implementation of
//! a trait. The compiler uses the expression span for calls and arithmetic,
//! the method span for methods, the brackets for indexing, and the
//! adjustment's own span for overloaded automatic dereference.
use super::*;
use rustc_hir::{def::Res, Expr, ExprKind as E, QPath};
use rustc_middle::ty::adjustment::{Adjust, DerefAdjustKind};
use rustc_span::BytePos;
use rustviz_words::Callee;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Calls {
    explicit: HashMap<Span, WrittenCall>,
    adjustments: std::collections::HashSet<(Span, DefId)>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct WrittenCall {
    pub name: Callee,
    #[serde(skip)]
    pub token: Option<Span>,
    #[serde(skip)]
    pub(super) span: Span,
}

fn text(tcx: TyCtxt<'_>, span: Span) -> Option<String> {
    tcx.sess.source_map().span_to_snippet(span).ok()
}

fn path(tcx: TyCtxt<'_>, span: Span) -> Option<(Callee, Span)> {
    if span.from_expansion() {
        return None;
    }
    let s = text(tcx, span)?;
    Some((Callee::written(&s, 0..s.len())?, span))
}

pub(super) fn path_token(tcx: TyCtxt<'_>, e: &Expr<'_>, q: &QPath<'_>) -> Option<(Callee, Span)> {
    let end = match q {
        QPath::Resolved(_, p) => p.segments.last()?.ident.span,
        QPath::TypeRelative(_, seg) => seg.ident.span,
    };
    if e.span.contains(end) {
        if let Some(name) = path(tcx, e.span.with_hi(end.hi())) {
            return Some(name);
        }
    }
    path(tcx, end)
}

fn operator(tcx: TyCtxt<'_>, token: Span) -> Option<(Callee, Span)> {
    let s = text(tcx, token)?;
    Some((Callee::operator(&s, 0..s.len())?, token))
}

fn syntax(tcx: TyCtxt<'_>, tc: &ty::TypeckResults<'_>, e: &Expr<'_>) -> Option<WrittenCall> {
    if e.span.from_expansion() {
        if matches!(e.kind, E::Call(..))
            && matches!(
                Written::origin(e.span).1,
                Some(super::source::Spelling::Keyword("try"))
            )
        {
            for (_, node) in tcx.hir_parent_iter(e.hir_id) {
                let rustc_hir::Node::Expr(block) = node else {
                    continue;
                };
                if !matches!(block.kind, E::Block(..)) {
                    continue;
                }
                if text(tcx, block.span).is_some_and(|s| s.starts_with("try")) {
                    let (name, token) =
                        path(tcx, block.span.with_hi(block.span.lo() + BytePos(3)))?;
                    return Some(WrittenCall {
                        name,
                        token: Some(token),
                        span: e.span,
                    });
                }
                break;
            }
        }
        return None;
    }
    let (span, token) = match e.kind {
        E::Call(callee, _) => {
            let name = match &callee.kind {
                E::Path(QPath::Resolved(_, p)) if matches!(p.res, Res::Local(_)) => None,
                E::Path(q) if matches!(tc.expr_ty(callee).kind(), ty::FnDef(..)) => {
                    path_token(tcx, callee, q)
                }
                _ => None,
            };
            (e.span, name)
        }
        E::MethodCall(segment, _, _, span) => (span, path(tcx, segment.ident.span)),
        E::Index(_, _, span) => (span, operator(tcx, span)),
        E::Binary(op, ..) => (e.span, operator(tcx, op.span)),
        E::AssignOp(op, ..) => (e.span, operator(tcx, op.span)),
        E::Unary(..) => (
            e.span,
            operator(tcx, e.span.with_hi(e.span.lo() + BytePos(1))),
        ),
        _ => return None,
    };
    let (name, token) = match token {
        Some((name, at)) => (name, Some(at)),
        None => (Callee::indirect(), None),
    };
    Some(WrittenCall { name, token, span })
}

fn expansion_name(tcx: TyCtxt<'_>, span: Span) -> Option<(Callee, Span)> {
    use super::source::Spelling::*;
    let (_, spelling) = Written::origin(span);
    let call = span.source_callsite();
    let code = text(tcx, call)?;
    let (start, end, sign) = match spelling? {
        Macro => (0, code.find('!')? + 1, false),
        Keyword(word) => {
            let i = code.match_indices(word).find_map(|(i, _)| {
                let prev = code[..i].chars().next_back();
                let next = code[i + word.len()..].chars().next();
                let ident = |ch: char| ch.is_alphanumeric() || ch == '_';
                (!prev.is_some_and(ident) && !next.is_some_and(ident)).then_some(i)
            })?;
            (i, i + word.len(), false)
        }
        Operator(sign) => {
            let i = code.rfind(sign)?;
            let eq = sign == ".." && code[i..].starts_with("..=");
            (i, i + sign.len() + usize::from(eq), true)
        }
    };
    let name = if sign {
        Callee::operator(&code, start..end)
    } else {
        Callee::written(&code, start..end)
    }?;
    Some((
        name,
        call.with_lo(call.lo() + BytePos(start as u32))
            .with_hi(call.lo() + BytePos(end as u32)),
    ))
}

impl Calls {
    pub(super) fn record<'tcx>(
        &mut self,
        tcx: TyCtxt<'tcx>,
        tc: &ty::TypeckResults<'tcx>,
        e: &'tcx Expr<'tcx>,
    ) {
        for a in tc.expr_adjustments(e) {
            if let Adjust::Deref(DerefAdjustKind::Overloaded(deref)) = a.kind {
                self.adjustments
                    .insert((deref.span, deref.method_call(tcx)));
            }
        }
        if let Some(call) = syntax(tcx, tc, e) {
            self.explicit.insert(call.span, call);
        }
    }

    pub(super) fn lower<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        f: &mir::Operand<'tcx>,
        span: Span,
        operator: bool,
    ) -> Call {
        let callee = f.const_fn_def().map(|v| v.0);
        let signature = callee.map_or_else(Vec::new, |d| signature::read(tcx, d));
        let written = if callee.is_some_and(|d| self.adjustments.contains(&(span, d))) {
            None
        } else if let Some(call) = self.explicit.get(&span) {
            Some(call.clone())
        } else {
            let visible = span
                .from_expansion()
                .then(|| expansion_name(tcx, span))
                .flatten();
            let (name, token) =
                visible.map_or((Callee::indirect(), None), |(name, at)| (name, Some(at)));
            Some(WrittenCall { name, token, span })
        };
        Call {
            signature,
            written,
            callee,
            generated: span.from_expansion(),
            operator,
            #[cfg(test)]
            name: callee
                .and_then(|d| tcx.opt_item_name(d))
                .map_or(String::new(), |sym| sym.to_string()),
        }
    }
}
