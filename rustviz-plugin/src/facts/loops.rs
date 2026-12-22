//! The loops of a body as they are written, and how each is left.
use crate::row_space::RowOf;
use rustc_middle::ty::TyCtxt;
use serde::Serialize;

/// A loop of the body, as written (`loop`, `while`, `for`): the rows of
/// its head and its closing brace, whether control can get past it (a
/// `while` or `for`, or a `loop` a `break` leaves), and whether a `return`
/// (written, or a `?`'s) leaves the function from inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LoopSpan {
    pub head: usize,
    pub end: usize,
    /// A `loop` (no condition: only a `break` gets past it).
    pub bare: bool,
    /// lfQ: a `loop` whose block has no code at all (`loop {}`): MIR has
    /// no statement in it, so no place is observed on its rows, and
    /// nothing in it can leave it, return or unwind.
    pub empty: bool,
    pub ends: bool,
    pub returns: bool,
    /// The body can reach its end and go round again: a back edge from a
    /// block that runs (`for s in v { return s.len(); }` never does).
    pub goes_round: bool,
    #[serde(skip)]
    pub span: rustc_span::Span,
    /// The body a pass runs: a `loop`'s block, a `while`'s block after its
    /// condition, a `for`'s body after the item is bound (D33: an exit in
    /// the condition or the iterator's `next` ends no pass).
    #[serde(skip)]
    pub body_span: rustc_span::Span,
    /// The loop's head: the first location of the block its back edges
    /// return to, where the state on entry and the state the body goes
    /// round with meet.
    #[serde(skip)]
    pub head_at: Option<rustc_middle::mir::Location>,
    /// txfix6 item 3: a written exit in the body leaves this loop for
    /// somewhere other than its own end: a `break` or `continue` of an
    /// enclosing loop or labelled block (`break 'search`), or a `return`
    /// (written, or a `?`'s). Its path never arrives where the loop's own
    /// exits meet.
    pub exits_elsewhere: bool,
    /// How a pass leaves a `while` or `for` by its own test, for the words
    /// of the join where those exits meet (`None` for a `loop`).
    pub test_exit: Option<&'static str>,
    /// A `break` of this loop written in its body (not a `while`'s or
    /// `for`'s desugared one): its path arrives where the loop's own exits
    /// meet.
    pub own_break: bool,
}

pub(crate) fn body_loops(tcx: TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> Vec<LoopSpan> {
    use rustc_hir::{ExprKind, LoopSource};
    // (`inner`: the loops and labelled blocks written inside the body, whose
    // own `break`s and `continue`s stay in it. A `break` or `continue` of
    // any other target leaves this loop elsewhere, txfix6 item 3.)
    struct Exits { target: rustc_hir::HirId, breaks: bool, returns: bool, elsewhere: bool, written: bool, inner: Vec<rustc_hir::HirId> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Exits {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            match e.kind {
                ExprKind::Closure(..) => return,
                ExprKind::Ret(_) => { self.returns = true; self.elsewhere = true; }
                ExprKind::Break(dest, _) if dest.target_id.ok() == Some(self.target) => { self.breaks = true; self.written |= !e.span.from_expansion(); }
                ExprKind::Break(dest, _) | ExprKind::Continue(dest)
                    if dest.target_id.ok().is_none_or(|t| t != self.target && !self.inner.contains(&t)) => self.elsewhere = true,
                ExprKind::Loop(..) => self.inner.push(e.hir_id),
                ExprKind::Block(block, Some(_)) => { self.inner.push(e.hir_id); self.inner.push(block.hir_id); }
                _ => {}
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    struct V<'tcx> { tcx: TyCtxt<'tcx>, out: Vec<LoopSpan> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            if let ExprKind::Closure(..) = e.kind { return; }
            if let ExprKind::Loop(block, _, source, _) = e.kind {
                let span = e.span.source_callsite();
                if !span.from_expansion() {
                    let mut exits = Exits { target: e.hir_id, breaks: false, returns: false, elsewhere: false, written: false, inner: Vec::new() };
                    rustc_hir::intravisit::Visitor::visit_block(&mut exits, block);
                    let line = |pos| self.tcx.row_at(pos).0;
                    // (The desugared `if cond { body } else { break }` of a
                    // `while`, the `match next(..) { None => break, Some(x)
                    // => body }` of a `for`: the arm that isn't the break.)
                    let exprs = block.stmts.iter().filter_map(|st| match st.kind {
                        rustc_hir::StmtKind::Expr(e) | rustc_hir::StmtKind::Semi(e) => Some(e), _ => None }).chain(block.expr);
                    let body_span = exprs.into_iter().find_map(|e| match e.kind {
                        ExprKind::If(_, then, _) if source == LoopSource::While => Some(then.span),
                        ExprKind::Match(_, arms, _) if source == LoopSource::ForLoop =>
                            arms.iter().find(|arm| !matches!(arm.body.kind, ExprKind::Break(..))).map(|arm| arm.body.span),
                        _ => None,
                    }).unwrap_or(block.span).source_callsite();
                    let empty = source == LoopSource::Loop && block.stmts.is_empty() && block.expr.is_none();
                    // (A `while let`'s desugared test is a `let`: its pattern
                    // fails to match, rather than a condition being false.)
                    let pattern_test = block.stmts.iter().filter_map(|st| match st.kind {
                        rustc_hir::StmtKind::Expr(e) | rustc_hir::StmtKind::Semi(e) => Some(e), _ => None }).chain(block.expr)
                        .any(|e| matches!(e.kind, ExprKind::If(cond, ..) if matches!(cond.kind, ExprKind::Let(_))));
                    let test_exit = match source {
                        LoopSource::While if pattern_test => Some("when its pattern doesn't match"),
                        LoopSource::While => Some("when its condition is false"),
                        LoopSource::ForLoop => Some("when its iterator runs out of items"),
                        LoopSource::Loop => None,
                    };
                    self.out.push(LoopSpan { head: line(span.lo()), end: line(span.hi()), bare: source == LoopSource::Loop, empty,
                        ends: source != LoopSource::Loop || exits.breaks, returns: exits.returns, goes_round: true, span, body_span, head_at: None,
                        exits_elsewhere: exits.elsewhere, test_exit, own_break: exits.written });
                }
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut v = V { tcx, out: Vec::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    v.out
}
