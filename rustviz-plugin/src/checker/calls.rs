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
    /// Does the adjustment select a place in the written expression?
    adjustments: HashMap<(Span, DefId),bool>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct WrittenCall {
    pub name: Callee,
    #[serde(skip)]
    pub token: Option<Span>,
    #[serde(skip)]
    pub(super) span: Span,
    /// The HIR call includes the receiver even when the lowered span
    /// starts at the method name. A called value keeps its variable
    /// link in the code panel and its own spelling on the sign.
    #[serde(skip)]
    pub expression: Span,
    /// Single input including a method receiver, in the written call.
    #[serde(skip)]
    pub sole: Option<Span>,
    #[serde(skip)]
    indirect: Option<(String,Span)>,
}

impl WrittenCall {
    /// A compiler operation with no named callee (such as the comparison
    /// in a string pattern) belongs to the syntax that caused the call.
    pub fn spelling(&self)->(&str,Span) {
        if let Some((s,span))=&self.indirect {return (s,*span);}
        (self.name.spelling(),self.token.unwrap_or(self.span))
    }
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

/// HIR keeps parentheses in the span of a unary expression. The
/// operator is the first non-trivia token after those parentheses.
/// Restrict the lexer to the prefix before the operand, even when the
/// operand is another call to the same operator.
fn unary(tcx: TyCtxt<'_>, expr: Span, operand: Span) -> Option<(Callee, Span)> {
    use rustc_lexer::{FrontmatterAllowed, TokenKind, tokenize};

    let prefix = text(tcx, expr.until(operand.source_callsite()))?;
    let mut end = 0;
    for token in tokenize(&prefix, FrontmatterAllowed::No) {
        let start = end;
        end += token.len as usize;
        match token.kind {
            TokenKind::OpenParen | TokenKind::Whitespace
            | TokenKind::LineComment { .. } | TokenKind::BlockComment { .. } => continue,
            TokenKind::Star | TokenKind::Minus | TokenKind::Bang => {
                let at = expr.lo() + BytePos(start as u32);
                let sign = expr.with_lo(at).with_hi(at + BytePos(token.len));
                return Some((Callee::operator(&prefix, start..end)?, sign));
            }
            _ => return None,
        }
    }
    None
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
                        span: e.span,expression:e.span,sole:None,indirect:None,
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
        E::Unary(_, arg) => (e.span, unary(tcx, e.span, arg.span)),
        _ => return None,
    };
    let (name, token) = match token {
        Some((name, at)) => (name, Some(at)),
        None => (Callee::indirect(), None),
    };
    let indirect=match (token,e.kind) {
        (None,E::Call(callee,_))=>text(tcx,callee.span).map(|s|(s,callee.span)),
        _=>None,
    };
    let sole=match e.kind {
        // Calling a value also supplies the callable itself.
        E::Call(_, [arg]) if indirect.is_none()=>Some(arg.span),
        E::MethodCall(_,receiver,[],_)|E::Unary(_,receiver)=>Some(receiver.span),
        _=>None,
    };
    Some(WrittenCall { name, token, span,expression:e.span,sole,indirect })
}

/// Only a direct argument is passed to the function. The body
/// of a callable expression in receiver position belongs to itself.
pub(super) fn recipient(tcx:TyCtxt<'_>,types:&ty::TypeckResults<'_>,parent:&Expr<'_>,id:rustc_hir::HirId)->Option<Callee> {
    let args=match parent.kind {
        E::Call(_,args)|E::MethodCall(_,_,args,_)=>args,
        _=>return None,
    };
    if !args.iter().any(|arg|arg.hir_id==id) {return None;}
    Some(syntax(tcx,types,parent)?.name)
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
                let place=matches!(tcx.parent_hir_node(e.hir_id),rustc_hir::Node::Expr(parent)
                    if matches!(parent.kind,E::Field(base,_)|E::Index(base,..) if base.hir_id==e.hir_id));
                self.adjustments.insert((deref.span,deref.method_call(tcx)),place);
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
        let definition=f.const_fn_def();
        let callee=definition.map(|v|v.0);
        let success=definition.and_then(|(d,args)| {
            if !tcx.is_lang_item(d,rustc_hir::LangItem::TryTraitBranch) {return None}
            let ty::Adt(adt,_)=args.types().next()?.kind() else {return None};
            let items=tcx.lang_items();
            [items.option_some_variant(),items.result_ok_variant(),items.cf_continue_variant()]
                .into_iter().flatten().find(|&v|tcx.parent(v)==adt.did())
                .map(|v|tcx.item_name(v).to_string())
        });
        let signature = callee.map_or_else(Vec::new, |d| signature::read(tcx, d));
        let adjustment=callee.and_then(|d|self.adjustments.get(&(span,d)));
        // A method receiver can also need a hidden Deref. Only an operator
        // or a projected field denotes a written place behind that address.
        let projection=if operator && adjustment.copied().unwrap_or(true) {
            use rustc_hir::LangItem;
            callee.and_then(|d|tcx.trait_of_assoc(d)).and_then(|id| {
                if tcx.is_lang_item(id,LangItem::Deref) || tcx.is_lang_item(id,LangItem::DerefMut) {
                    Some(ProjectionOp::Deref)
                } else if tcx.is_lang_item(id,LangItem::Index) || tcx.is_lang_item(id,LangItem::IndexMut) {
                    Some(ProjectionOp::Index)
                } else {None}
            })
        } else {None};
        let written = if adjustment.is_some() {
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
            Some(WrittenCall { name, token, span,expression:span,sole:None,indirect:None })
        };
        Call {
            success,
            signature,
            written,
            callee,
            generated: span.from_expansion(),
            operator,
            projection,
            #[cfg(test)]
            name: callee
                .and_then(|d| tcx.opt_item_name(d))
                .map_or(String::new(), |sym| sym.to_string()),
        }
    }
}
