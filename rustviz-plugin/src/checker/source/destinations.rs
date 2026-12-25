//! A replacement can be lowered to a drop and a store through an unnamed
//! mutable reference. The reference still has no source variable. Name the
//! destination of these two operations without changing its MIR place.
use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Targets<'tcx>(BTreeMap<Slot, Option<&'tcx hir::Expr<'tcx>>>);

impl<'tcx> Targets<'tcx> {
    pub(super) fn record(
        &mut self,
        map: &Lowering<'_, 'tcx>,
        n: Point,
        left: &'tcx hir::Expr<'tcx>,
    ) {
        let [e] = map.graph.nodes[n].after[..] else {
            return;
        };
        let store = map.graph.edges[e].to;
        let Some(s) = map.steps[store].dest() else {
            return;
        };
        let v = &map.vars[s];
        if v.storage != Storage::Temporary
            || v.behind_ref != Some(How::Mutable)
            || map.vars[v.root()].ty.reference != Some(How::Mutable)
            || !map.steps[n]
                .uses
                .iter()
                .any(|u| u.op == Operation::Drop && u.slot == s)
        {
            return;
        }
        // Both halves identify this left side, even inside a larger
        // assignment. A reused place must have a single written identity.
        let target = [n, store]
            .iter()
            .all(|&p| map.graph.nodes[p].span.source_equal(left.span))
            .then_some(left);
        self.0
            .entry(s)
            .and_modify(|prior| {
                if prior.map(|e| e.hir_id) != target.map(|e| e.hir_id) {
                    *prior = None;
                }
            })
            .or_insert(target);
    }

    pub(super) fn name(
        self,
        syntax: &Surface<'tcx>,
        vars: &mut [Variable],
        bindings: &BTreeMap<Slot, Binding>,
    ) {
        if self.0.is_empty() {
            return;
        }
        let slots = syntax.tokens.destinations(vars, bindings);
        for (s, target) in self.0 {
            let Some(left) = target else { continue };
            let Some((column, text)) = destination(syntax, vars, &slots, left) else {
                continue;
            };
            let var = column.and_then(|owner| vars[owner].name.var.clone());
            let v = &mut vars[s];
            v.storage = Storage::Indirect;
            v.written = column;
            v.name = Name {
                text,
                place: Some(v.key.source()),
                var,
            };
            v.field = false;
            v.span = left.span;
            v.row = syntax.start(left.span);
        }
    }
}

/// Follow only written projections back to a base column. In particular,
/// a call can select any of several arguments, or none of them.
fn destination(
    syntax: &Surface<'_>,
    vars: &[Variable],
    slots: &HashMap<tokens::Access, Slot>,
    mut left: &hir::Expr<'_>,
) -> Option<(Option<Slot>, String)> {
    use hir::UnOp::Deref;
    while let E::Unary(Deref, base) = left.kind {
        let E::AddrOf(hir::BorrowKind::Ref, _, referent) = base.kind else {
            break;
        };
        left = referent;
    }
    let pointer = if let E::Unary(Deref, base) = left.kind {
        Some(base)
    } else {
        None
    };
    let (column, text) = projection(syntax, vars, slots, pointer.unwrap_or(left))?;
    let mut name = Name::from(text);
    if let Some(p) = pointer {
        name = if syntax.types.expr_ty(p).is_box() {
            name.inside()
        } else {
            name.pointed_to()
        };
    }
    Some((column, name.text))
}

/// Resolve the longest named prefix by identity. An element need not have
/// a source span of its own, e.g. when a macro adds brackets to its input.
fn projection(
    syntax: &Surface<'_>,
    vars: &[Variable],
    slots: &HashMap<tokens::Access, Slot>,
    expr: &hir::Expr<'_>,
) -> Option<(Option<Slot>, String)> {
    let resolve = |e: &hir::Expr<'_>| {
        let access = tokens::Access::expression(syntax.types, e)?;
        slots.get(&access).copied()
    };
    if let Some(s) = resolve(expr) {
        return Some((Some(s), vars[s].name.text.clone()));
    }
    let descend = |e: &hir::Expr<'_>| projection(syntax, vars, slots, e);
    match expr.kind {
        E::Index(base, index, _) => {
            let (column, text) = descend(base)?;
            let sub = match resolve(index) {
                Some(s) => vars[s].name.text.clone(),
                None => operand(syntax, index)?,
            };
            Some((column, format!("{text}[{sub}]")))
        }
        E::Field(base, field) => {
            let (column, text) = descend(base)?;
            Some((column, format!("{text}.{field}")))
        }
        E::Unary(hir::UnOp::Deref, base) => {
            let (column, text) = descend(base)?;
            Some((column, format!("(*{text})")))
        }
        E::DropTemps(base) => descend(base),
        _ => Some((None, operand(syntax, expr)?)),
    }
}

fn operand(syntax: &Surface<'_>, expr: &hir::Expr<'_>) -> Option<String> {
    if expr.span.is_dummy() {
        return None;
    }
    if expr.span.from_expansion() && expansion(expr.span).is_some() {
        if let E::Lit(hir::Lit {
            node: rustc_ast::LitKind::Int(n, _),
            ..
        }) = expr.kind
        {
            return Some(n.to_string());
        }
        return None;
    }
    let code = syntax
        .tcx
        .sess
        .source_map()
        .span_to_snippet(expr.span.source_callsite())
        .ok()?;
    Some(spelling(&code))
}

/// Keep the tokens inside subscripts and call arguments, including the
/// contents of literals. Comments and line breaks are not part of a name.
fn spelling(code: &str) -> String {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};
    let mut out = String::new();
    let mut end = 0;
    let mut gap = false;
    for token in tokenize(code, FrontmatterAllowed::No) {
        let start = end;
        end += token.len as usize;
        match token.kind {
            TokenKind::Whitespace
            | TokenKind::LineComment { .. }
            | TokenKind::BlockComment { .. } => gap = true,
            _ => {
                if gap && !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(&code[start..end]);
                gap = false;
            }
        }
    }
    out
}
