//! What each MIR point is to a source row: the row it is written on, and
//! whether code runs there. Together with `graph_lines::rows`, which carries
//! rows down along the graph, this is the one map from points to rows.
//!
//! MIR has no row for some of this. The source says it: a `let` is done on
//! the last row of its right side, a loop's own scope ends run at its end,
//! and paths meet where the smallest expression that holds them all ends.
use super::Rows;
use crate::facts::graph_lines::{rows::Kind, states::looked_at};
use crate::row_space::RowOf;
use rustc_middle::mir::{BasicBlock, Body, CastKind, FakeReadCause, Local, Location, Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use rustc_span::Span;
use std::collections::BTreeSet;

pub(crate) struct Points<'r, 'a, 'tcx> {
    rows: &'r Rows<'a, 'tcx>,
    /// Points that raise no row (`RowModel::floor_exempt`).
    exempt: &'r BTreeSet<Location>,
    /// Each `let`'s pattern, and the last row of what is right of its `=`.
    lets: Vec<(Span, usize)>,
    /// Every expression and every `let`, as written.
    exprs: Vec<Span>,
}

struct Written<'tcx> { tcx: TyCtxt<'tcx>, lets: Vec<(Span, usize)>, exprs: Vec<Span> }

impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Written<'tcx> {
    fn visit_local(&mut self, l: &'tcx rustc_hir::LetStmt<'tcx>) {
        if let (Some(init), None, false) = (l.init, l.els, l.span.from_expansion()) {
            self.lets.push((l.pat.span, self.tcx.end_row_of(init.span.source_callsite()).0));
        }
        // (The alternatives of its pattern meet where it is done.)
        self.exprs.push(l.span.source_callsite());
        rustc_hir::intravisit::walk_local(self, l);
    }
    fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
        self.exprs.push(e.span.source_callsite());
        rustc_hir::intravisit::walk_expr(self, e);
    }
}

impl<'r, 'a, 'tcx> Points<'r, 'a, 'tcx> {
    pub(crate) fn new(rows: &'r Rows<'a, 'tcx>, exempt: &'r BTreeSet<Location>) -> Self {
        let mut written = Written { tcx: rows.tcx, lets: Vec::new(), exprs: Vec::new() };
        if let Some(def) = rows.body.source.def_id().as_local() {
            rustc_hir::intravisit::Visitor::visit_body(&mut written, rows.tcx.hir_body_owned_by(def));
        }
        Points { rows, exempt, lets: written.lets, exprs: written.exprs }
    }

    /// The row a point stands on by itself, and what it is to that row.
    pub(crate) fn of(&self, l: Location) -> (usize, Kind) {
        let body = self.rows.body;
        let statement = body[l.block].statements.get(l.statement_index);
        // Where a `let` binds, its variable begins.
        let binds = statement.filter(|s| matches!(&s.kind, StatementKind::Assign(_))
                || matches!(&s.kind, StatementKind::FakeRead(r) if matches!(r.0, FakeReadCause::ForLet(_))))
            .and_then(|s| self.lets.iter().find(|(pat, _)| pat.contains(s.source_info.span)));
        if let Some(&(_, row)) = binds { return (row, Kind::Code); }
        let ends_scope = match statement {
            Some(s) => matches!(s.kind, StatementKind::StorageDead(_)),
            None => matches!(body[l.block].terminator().kind, TerminatorKind::Drop { .. } | TerminatorKind::Return),
        };
        if ends_scope {
            // A loop's own are spanned where they run; their call site is
            // the whole loop.
            let sp = self.rows.span_of(l);
            let looped = sp.desugaring_kind() == Some(rustc_span::DesugaringKind::ForLoop);
            return (if looped { self.rows.tcx.end_row_of(sp).0 } else { self.rows.raw_row(l) }, Kind::ScopeEnd);
        }
        let silent = self.exempt.contains(&l) || unit_value(body, l) || adjustment(body, l) || self.adjusting_call(l)
            || statement.is_some_and(|s| !matches!(s.kind, StatementKind::Assign(_))) && looked_at(body, l).is_none();
        (self.rows.raw_row(l), if silent { Kind::Silent } else { Kind::Code })
    }

    /// A `deref` rustc adds to reach a method (`words.sort_by(..)` on a `Vec`):
    /// it is spanned as the whole call, and runs before the arguments.
    fn adjusting_call(&self, l: Location) -> bool {
        let data = &self.rows.body[l.block];
        let TerminatorKind::Call { func, call_source, .. } = &data.terminator().kind else { return false };
        let items = self.rows.tcx.lang_items();
        l.statement_index == data.statements.len() && !matches!(call_source, rustc_middle::mir::CallSource::Normal)
            && func.const_fn_def().and_then(|(d, _)| self.rows.tcx.trait_of_assoc(d)).is_some_and(|t| [items.deref_trait(), items.deref_mut_trait()].contains(&Some(t)))
            && data.terminator().source_info.span.desugaring_kind().is_none()
    }

    /// The row on which the paths out of these blocks meet.
    pub(crate) fn meet(&self, from: impl Iterator<Item = BasicBlock> + Clone) -> usize {
        // (A `break`'s way out has no span of its own: what gave its value, or ran
        // last before it, has. Its scopes' ends say nothing: they are the braces.)
        let last = |mut b: BasicBlock| {
            for _ in 0..32 {
                let data = &self.rows.body[b];
                let end = data.terminator();
                let own = (!matches!(end.kind, TerminatorKind::Drop { .. })).then_some(end.source_info.span);
                let made = data.statements.iter().rev().filter(|s| matches!(s.kind, StatementKind::Assign(_))).map(|s| s.source_info.span);
                if let Some(s) = own.into_iter().chain(made).map(|s| s.source_callsite()).find(|s| !s.is_dummy()) { return Some(s); }
                let &[before] = crate::facts::graph::borrow_predecessors(self.rows.body, b) else { return None };
                b = before;
            }
            None
        };
        let spans = from.clone().filter_map(last);
        let all = spans.reduce(|a, b| a.with_lo(a.lo().min(b.lo())).with_hi(a.hi().max(b.hi())));
        let whole = all.and_then(|all| self.exprs.iter().filter(|e| e.contains(all)).min_by_key(|e| e.hi().0 - e.lo().0));
        whole.map_or_else(|| self.round(from), |e| self.rows.tcx.end_row_of(*e).0)
    }

    /// The row on which jumps back out of these blocks end their loop.
    pub(crate) fn round(&self, from: impl Iterator<Item = BasicBlock>) -> usize {
        from.map(|b| self.rows.body[b].terminator())
            .filter(|t| matches!(t.kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseUnwind { .. }) && !t.source_info.span.is_dummy())
            .map(|t| self.rows.tcx.end_row_of(t.source_info.span.source_callsite()).0).max().unwrap_or(0)
    }
}

/// A block's own `()`: nothing of it is written anywhere.
fn unit_value(body: &Body<'_>, at: Location) -> bool {
    matches!(body[at.block].statements.get(at.statement_index).map(|s| &s.kind), Some(StatementKind::Assign(a))
        if matches!(&a.1, Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit()))
}

/// A reborrow or a conversion rustc adds to a value just made. (Its span can
/// be another arm's: the one that decided the common type.)
fn adjustment(body: &Body<'_>, at: Location) -> bool {
    let Some(StatementKind::Assign(a)) = body[at.block].statements.get(at.statement_index).map(|s| &s.kind) else { return false };
    let made = |l: Local| !body.local_decls[l].is_user_variable() && l.index() > body.arg_count;
    match &a.1 {
        Rvalue::Ref(_, _, p) => p.projection.len() == 1 && matches!(p.projection[0], ProjectionElem::Deref) && made(p.local) && (made(a.0.local) || a.0.local == rustc_middle::mir::RETURN_PLACE),
        Rvalue::Cast(CastKind::PointerCoercion(..), op, _) => op.place().is_some_and(|p| made(p.local)),
        _ => false,
    }
}

/// Such a reborrow into what the function returns.
pub(crate) fn given_anew(body: &Body<'_>, at: Location) -> bool {
    adjustment(body, at) && matches!(&body[at.block].statements[at.statement_index].kind, StatementKind::Assign(a) if a.0.local == rustc_middle::mir::RETURN_PLACE)
}
