//! A replacement can be lowered to a drop and a store through an unnamed
//! mutable reference. The reference still has no source variable. Name the
//! destination of these two operations without changing its MIR place.
use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Targets<'tcx> {
    replaces: BTreeMap<Slot, Option<&'tcx hir::Expr<'tcx>>>,
    writes: BTreeMap<Slot, Option<&'tcx hir::Expr<'tcx>>>,
}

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
        self.replaces
            .entry(s)
            .and_modify(|prior| {
                if prior.map(|e| e.hir_id) != target.map(|e| e.hir_id) {
                    *prior = None;
                }
            })
            .or_insert(target);
    }

    pub(super) fn record_write(
        &mut self,
        map: &Lowering<'_, 'tcx>,
        store: Point,
        assignment: Span,
        left: &'tcx hir::Expr<'tcx>,
    ) {
        let Some(s) = map.steps[store].dest() else {
            return;
        };
        let v = &map.vars[s];
        if v.storage != Storage::Temporary
            || v.behind_ref != Some(How::Mutable)
            || map.vars[v.root()].ty.reference != Some(How::Mutable)
        {
            return;
        }
        let span = map.graph.nodes[store].span;
        let target = (span.source_equal(left.span) || span.source_equal(assignment)).then_some(left);
        self.writes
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
    ) -> (BTreeMap<Slot, Name>, BTreeMap<Slot, Name>) {
        let mut receivers = BTreeMap::new();
        let mut write_targets = BTreeMap::new();
        if self.replaces.is_empty() && self.writes.is_empty() {
            return (receivers, write_targets);
        }
        let slots = syntax.tokens.destinations(vars, bindings);
        for (s, target) in self.replaces {
            let Some(left) = target else { continue };
            let Some(Destination { column, text, through }) = destination(syntax, vars, &slots, left) else {
                continue;
            };
            let var = column.and_then(|owner| vars[owner].name.var.clone());
            let v = &vars[s];
            if column.is_none() && !v.can_move_out && !v.ty.copy {
                if let Some(text) = through {
                    receivers.insert(s, Name {
                        text,
                        place: Some(vars[v.root()].key.source()),
                        var: None,
                    });
                }
            }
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
        for (s, target) in self.writes {
            if vars[s].storage != Storage::Temporary {
                continue;
            }
            let Some(left) = target else { continue };
            let Some(Destination { column, text, .. }) = destination(syntax, vars, &slots, left) else {
                continue;
            };
            let var = column.and_then(|owner| vars[owner].name.var.clone());
            write_targets.insert(s, Name {
                text,
                place: Some(vars[s].key.source()),
                var,
            });
        }
        (receivers, write_targets)
    }
}

/// The spelling on the left side and, for a projection through a
/// reference, the spelling of the expression supplying that reference.
struct Destination {
    column: Option<Slot>,
    text: String,
    through: Option<String>,
}

/// Follow only written projections back to a base column. In particular,
/// a call can select any of several arguments, or none of them.
fn destination(
    syntax: &Surface<'_>,
    vars: &[Variable],
    slots: &HashMap<tokens::Access, Slot>,
    mut left: &hir::Expr<'_>,
) -> Option<Destination> {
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
    let mut dest = projection(syntax, vars, slots, pointer.unwrap_or(left))?;
    if let Some(p) = pointer {
        let name = Name::from(dest.text);
        dest.text = if syntax.types.expr_ty(p).is_box() {
            name.inside().text
        } else {
            dest.through = Some(name.text.clone());
            name.pointed_to().text
        };
    }
    Some(dest)
}

/// Resolve the longest named prefix by identity. An element need not have
/// a source span of its own, e.g. when a macro adds brackets to its input.
fn projection(
    syntax: &Surface<'_>,
    vars: &[Variable],
    slots: &HashMap<tokens::Access, Slot>,
    expr: &hir::Expr<'_>,
) -> Option<Destination> {
    use rustc_middle::ty::adjustment::Adjust;
    let resolve = |e: &hir::Expr<'_>| {
        let access = tokens::Access::expression(syntax.types, e)?;
        slots.get(&access).copied()
    };
    if let Some(s) = resolve(expr) {
        return Some(Destination {
            column: Some(s),
            text: vars[s].name.text.clone(),
            through: None,
        });
    }
    let descend = |e: &hir::Expr<'_>| projection(syntax, vars, slots, e);
    match expr.kind {
        E::Index(base, index, _) => {
            let mut dest = descend(base)?;
            let sub = match resolve(index) {
                Some(s) => vars[s].name.text.clone(),
                None => operand(syntax, index)?,
            };
            dest.text = format!("{}[{sub}]", dest.text);
            Some(dest)
        }
        E::Field(base, field) => {
            let mut dest = descend(base)?;
            if !syntax.types.expr_ty(base).is_box()
                && syntax.types.expr_adjustments(base).iter().any(|a| matches!(a.kind, Adjust::Deref(_)))
            {
                dest.through = Some(dest.text.clone());
            }
            dest.text = format!("{}.{field}", dest.text);
            Some(dest)
        }
        E::Unary(hir::UnOp::Deref, base) => {
            let mut dest = descend(base)?;
            if !syntax.types.expr_ty(base).is_box() {
                dest.through = Some(dest.text.clone());
            }
            dest.text = format!("(*{})", dest.text);
            Some(dest)
        }
        E::DropTemps(base) => descend(base),
        _ => Some(Destination {
            column: None,
            text: operand(syntax, expr)?,
            through: None,
        }),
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
