//! The row model: which source row each MIR location belongs to, the
//! locations a row's state is read at, early-exit drop chains and the
//! arms of one-line branches.
//!
//! Rules (RustViz 3 spike, SPIKE.md "Where MIR → source mapping got
//! hard"; Aquascope's `stepper/hir_steps.rs` makes the same calls for
//! its steps):
//!
//! 1. **CFG-monotone rows.** A location's row is never above the row of
//!    the code that runs just before it on its only way in. MIR gives
//!    `drop(h); h = move tmp;` for `h = if c {..} else {..};` the span of
//!    `h`, the first row, though it runs after the arms.
//! 2. **Multi-row statements** take effect on their last row (an
//!    assignment, a call, a drop; an assignment expression's whole span
//!    counts, not just its place's); desugared code (`for`'s `next()`,
//!    `?`) and everything else on its first.
//! 3. **State after row L** is read at the row's exits that go on to the
//!    next row of the same path: not a `?`'s or `break`'s jump further
//!    down, nor the way out of a loop head. Loans are read where the
//!    next row starts (NLL kills a loan before the next location). A
//!    match arm continues through its `FalseEdge`'s real target. The
//!    imaginary edge into another arm is never a row exit.
//! 4. **Early exits.** The drops on a `return` / `break` / `continue` /
//!    `?` path carry the span of the scope's `}`; a drop that only an
//!    exit reaches belongs to the exit's row, for its events and for the
//!    state rows (so the `};` of a `let ... else { return }` shows the
//!    path that goes on, not the one that returned).
//! 5. **Several arms on one row** (`if c { a } else { b }`): each arm's
//!    locations and exits are recorded with its source columns.

use crate::row_space::RowOf;
use rustc_hir as hir;
use rustc_middle::mir::{BasicBlock, Body, Location, Place, StatementKind, Terminator, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use rustc_span::Span;
use rustc_utils::{BodyExt, SpanExt};
use std::collections::{BTreeMap, BTreeSet};

pub struct ArmSpec {
    /// The `SwitchInt` terminator.
    pub edge: super::SwitchEdge,
    pub branch: usize,
    pub arm: usize,
    pub parent: Option<usize>,
    pub locs: BTreeSet<Location>,
    pub exits: Vec<Location>,
    pub col_lo: usize,
    pub col_hi: usize,
}

pub struct RowModel {
    /// Reverse postorder index of each reachable block (evaluation order).
    pub rpo: BTreeMap<BasicBlock, usize>,
    /// Row of each non-cleanup location, for states (rule 1).
    pub row: BTreeMap<Location, usize>,
    /// Row an event at the location is shown on (rule 4).
    pub event_row: BTreeMap<Location, usize>,
    /// The exit (its row and its own location) whose path alone runs the
    /// location (rule 4).
    pub early_exit: BTreeMap<Location, (usize, Location)>,
    /// Single-exit locations, including exits on the drop's own row.
    pub exit_site: BTreeMap<Location, Location>,
    /// Early exits (row, the exit's own location) that share the
    /// location with the normal path or with each other: the drop runs
    /// on each of those paths too.
    pub shared_exits: BTreeMap<Location, Vec<(usize, Location)>>,
    /// Locations only early exits reach (several of them): no event of
    /// their own on the `}` row, only each exit's.
    pub exit_only: BTreeSet<Location>,
    /// Source column (1-based) the location's span starts at.
    pub col: BTreeMap<Location, usize>,
    /// Per row: the locations its state is read after (rule 3).
    pub exits: BTreeMap<usize, Vec<Location>>,
    /// Per row: arms of one-line branches (rule 5).
    pub arms: BTreeMap<usize, Vec<ArmSpec>>,
    /// geo6 (a): rule 1's exemptions, the locations that never raise the
    /// row of the code after them: storage statements, a temporary's drop,
    /// plain jumps and locations that show nothing (`is_silent`,
    /// `is_quiet`).
    pub floor_exempt: BTreeSet<Location>,
    /// geo6 (a): a closure's captures, drawn on the closure's own row
    /// whatever ran before them (rule 1's `capture`).
    pub capture: BTreeSet<Location>,
}

pub struct Rows<'a, 'tcx> {
    pub tcx: TyCtxt<'tcx>,
    pub body: &'a Body<'tcx>,
}

impl<'a, 'tcx> Rows<'a, 'tcx> {
    pub fn span_of(&self, l: Location) -> Span {
        let sp = self.body.source_info(l).span;
        sp.as_local(self.body.span).unwrap_or(sp)
    }

    pub fn line_lo(&self, sp: Span) -> usize {
        self.tcx.row_of(sp.source_callsite()).0
    }

    pub fn line_hi(&self, sp: Span) -> usize {
        self.tcx.end_row_of(sp.source_callsite()).0
    }

    pub fn col_lo(&self, sp: Span) -> usize {
        self.tcx.start_of(sp.source_callsite()).1
    }

    pub fn col_hi(&self, sp: Span) -> usize {
        self.tcx.row_col_at(sp.source_callsite().hi()).1 + 1
    }

    /// The uninitialized boxed buffer allocated by this `vec!` expansion.
    pub fn vec_buffer(&self, term: &Terminator<'tcx>) -> Option<Place<'tcx>> {
        let TerminatorKind::Call { destination, .. } = term.kind else { return None };
        let boxed = destination.ty(&self.body.local_decls, self.tcx).ty.boxed_ty()?.ty_adt_def()?;
        (Some(boxed.did()) == self.tcx.lang_items().maybe_uninit()
            && super::is_vec_expansion(self.tcx, term.source_info.span.ctxt().outer_expn())).then_some(destination)
    }

    /// Rule 2, before rule 1 is applied.
    fn raw_row(&self, l: Location) -> usize {
        let sp = self.span_of(l);
        let data = &self.body.basic_blocks[l.block];
        // A `for` loop's own drops on its way out (its hidden iterator, its
        // last `next()` value): the desugaring spans them at the loop's `}`,
        // whose call site is the whole loop.
        let drop = l.statement_index == data.statements.len() && matches!(data.terminator().kind, TerminatorKind::Drop { .. });
        if drop && sp.desugaring_kind() == Some(rustc_span::DesugaringKind::ForLoop) {
            return self.tcx.end_row_of(sp).0;
        }
        // The storage end of what a pass of a `for` loop binds (its
        // pattern's bindings, its `next()` value) runs at the body's closing
        // `}`, where the desugaring spans it; its call site is the whole
        // loop, whose first row is the loop's head. (On the pass's way back
        // to the head: its block jumps back to a block that dominates it.
        // A `break` runs the same storage ends on its way out, rule 4.)
        // (The single renderer's rows: the default's are left as they are.)
        let back_edge = matches!(data.terminator().kind, TerminatorKind::Goto { target }
                if self.body.basic_blocks.dominators().dominates(target, l.block));
        if back_edge && sp.desugaring_kind() == Some(rustc_span::DesugaringKind::ForLoop)
            && matches!(data.statements.get(l.statement_index).map(|s| &s.kind), Some(StatementKind::StorageDead(_))) {
            return self.tcx.row_of(sp).0;
        }
        // vec![a, b] allocates uninitialized storage before evaluating a.
        // The allocation's span covers the entire macro. Giving it the last
        // row would push every intervening element past its actual move.
        if l.statement_index == data.statements.len() && self.vec_buffer(data.terminator()).is_some() {
            return self.line_lo(sp);
        }
        // The drop of the old value before `x = <rhs>;` runs once the
        // right-hand side is done: on the assignment's row.
        if l.statement_index == data.statements.len() {
            if let TerminatorKind::Drop { place, target, .. } = &data.terminator().kind {
                if let Some(store) = super::places::replacement_store(self.body, *place, *target) {
                    return self.raw_row(store);
                }
            }
        }
        // A binding a `let .. else { .. };` makes (`x2 = (o2 as Some).0`)
        // takes effect when the statement is done, past its `else` block: on
        // its `};` row, which so shows the path that goes on (rule 4).
        if let Some(els) = self.let_else_end(l) {
            return self.line_hi(els).max(self.line_lo(sp));
        }
        // An assignment takes effect when its whole expression is done:
        // MIR gives `h = move tmp` (and the drop of the old `h` before it)
        // the span of `h`, but in `h = if c {..} else {..};` it runs
        // after the arms, on the statement's last row.
        if let Some(StatementKind::Assign(..)) = data.statements.get(l.statement_index).map(|s| &s.kind) {
            let hir_id = self.body.location_to_hir_id(l);
            // (txfix28 C017: and the lowered `let (lhs, _) = rhs` pattern's
            // own stores, `lhs = move (rhs.0)`, spanned at the `a` they
            // bind: they run once the right-hand side is done too, so the
            // temporary's drop after them isn't drawn on the first row.)
            if let Some(block) = self.assign_desugar_pattern_block(hir_id) {
                return self.line_hi(block).max(self.line_lo(sp));
            }
            if let hir::Node::Expr(e @ hir::Expr { kind: hir::ExprKind::Assign(..) | hir::ExprKind::AssignOp(..), .. }) = self.tcx.hir_node(hir_id) {
                if !e.span.from_expansion() {
                    // (A destructuring assignment `(a, _) = rhs;` is
                    // lowered to `{ let (lhs, _) = rhs; a = lhs; }`, its
                    // `a = lhs` spanned at the `a` it writes: it runs once
                    // the whole right-hand side is done, on the row where
                    // the lowered block ends. Single renderer only.)
                    let whole = self.assign_desugar_block(e.hir_id).unwrap_or(e.span);
                    return self.line_hi(whole).max(self.line_lo(sp));
                }
            }
        }
        // A closure's captures are borrowed, and its by-value captures moved
        // into it, where its expression starts (its `|..|` head): its body's
        // rows don't run here.
        if self.is_capture(l) {
            return self.line_lo(sp);
        }
        // The aggregate that builds the closure, and an operand moved (or
        // copied) into a temporary for one of its by-value captures: MIR can
        // span them at a capture's use inside the body, but they run where
        // the closure expression starts.
        if let Some(aggregate) = self.closure_aggregate(l).or_else(|| self.capture_operand(l))
            .or_else(|| self.inside_closure_built_later(l)) {
            return self.closure_head(aggregate).unwrap_or_else(|| self.line_lo(sp));
        }
        // CR14: the receiver's autoref of an indexing (`v[i]` is
        // `*Index::index(&v, i)`, `&v` spanned at `v`) is part of the
        // indexing, which takes effect, as its call does, on its last row
        // (`&v\n    [0]`): the lend and what holds it share that row.
        if let Some(row) = self.index_receiver_row(l) { return row.max(self.line_lo(sp)); }
        let desugared = self.body.source_info(l).span.desugaring_kind().is_some();
        let effect_at_end = !desugared
            && match data.statements.get(l.statement_index) {
                Some(st) => matches!(st.kind, StatementKind::Assign(..)),
                None => matches!(data.terminator().kind, TerminatorKind::Call { .. } | TerminatorKind::Drop { .. }),
            };
        if effect_at_end { self.line_hi(sp) } else { self.line_lo(sp) }
    }

    /// CR14: for `l` the borrow (`_t = &v`) a call to `Index::index` /
    /// `IndexMut::index_mut` in its block takes as its receiver (moved in
    /// as its first argument), that call's row.
    fn index_receiver_row(&self, l: Location) -> Option<usize> {
        use rustc_middle::mir::{Operand, Rvalue};
        let data = &self.body.basic_blocks[l.block];
        let Some(StatementKind::Assign(assign)) = data.statements.get(l.statement_index).map(|s| &s.kind) else { return None };
        let (lhs, Rvalue::Ref(..)) = &**assign else { return None };
        let TerminatorKind::Call { func, args, .. } = &data.terminator().kind else { return None };
        if !matches!(args.first().map(|a| &a.node), Some(Operand::Move(p)) if p == lhs) { return None; }
        let (def_id, _) = func.const_fn_def()?;
        let trait_id = self.tcx.trait_of_assoc(def_id)?;
        if ![hir::LangItem::Index, hir::LangItem::IndexMut].into_iter().any(|item| self.tcx.is_lang_item(trait_id, item)) { return None; }
        Some(self.raw_row(self.body.terminator_loc(l.block)))
    }

    /// For a store of the pattern a destructuring assignment lowers to
    /// (`{ let (lhs, _) = rhs; a = lhs; }`, HIR `LocalSource::AssignDesugar`),
    /// reached from the pattern's own nodes (not the right-hand side's),
    /// the lowered block's span, as `assign_desugar_block` gives it.
    fn assign_desugar_pattern_block(&self, id: hir::HirId) -> Option<Span> {
        let mut parents = self.tcx.hir_parent_iter(id);
        match self.tcx.hir_node(id) {
            hir::Node::LetStmt(l) if matches!(l.source, hir::LocalSource::AssignDesugar) => {}
            hir::Node::Pat(_) | hir::Node::PatField(_) => loop {
                match parents.next()? {
                    (_, hir::Node::Pat(_) | hir::Node::PatField(_)) => {}
                    (_, hir::Node::LetStmt(l)) if matches!(l.source, hir::LocalSource::AssignDesugar) => break,
                    _ => return None,
                }
            },
            // (The `lhs` read of the lowered `a = lhs`.)
            hir::Node::Expr(_) => return match parents.next()? {
                (_, hir::Node::Expr(e @ hir::Expr { kind: hir::ExprKind::Assign(_, rhs, _), .. })) if rhs.hir_id == id && !e.span.from_expansion() =>
                    self.assign_desugar_block(e.hir_id),
                _ => None,
            },
            _ => return None,
        }
        let block = parents.take(2).find_map(|(_, n)| match n { hir::Node::Block(b) => Some(b), _ => None })?;
        let assign = block.expr.or_else(|| block.stmts.iter().rev().find_map(|st| match st.kind {
            hir::StmtKind::Expr(e) | hir::StmtKind::Semi(e) => Some(e),
            _ => None,
        }))?;
        if block.span.from_expansion() { return None; }
        self.assign_desugar_block(assign.hir_id)
    }

    /// For an assignment a destructuring assignment with a conditional
    /// right-hand side lowers to (`a = lhs` in `{ let (lhs, _) = if c { .. }
    /// else { .. }; a = lhs; }`), the lowered block's span: the whole
    /// `(a, _) = if ..` the student wrote.
    fn assign_desugar_block(&self, assign: hir::HirId) -> Option<Span> {
        // (A `loop`'s or labelled block's ways out: the `break`s that
        // target it, and a labelled block's tail. With one, the value is
        // complete where that way out is, and the rows after it follow it.)
        fn ways_out(init: &hir::Expr<'_>) -> usize {
            struct Breaks { target: hir::HirId, block: Option<hir::HirId>, n: usize }
            impl<'v> hir::intravisit::Visitor<'v> for Breaks {
                fn visit_expr(&mut self, e: &'v hir::Expr<'v>) {
                    if let hir::ExprKind::Break(dest, _) = e.kind {
                        if dest.target_id.is_ok_and(|t| t == self.target || Some(t) == self.block) { self.n += 1; }
                    }
                    hir::intravisit::walk_expr(self, e);
                }
            }
            let block = match init.kind { hir::ExprKind::Block(b, _) => Some(b), _ => None };
            let mut v = Breaks { target: init.hir_id, block: block.map(|b| b.hir_id), n: 0 };
            hir::intravisit::walk_expr(&mut v, init);
            v.n + usize::from(block.is_some_and(|b| b.expr.is_some()))
        }
        for (_, n) in self.tcx.hir_parent_iter(assign).take(4) {
            match n {
                hir::Node::Stmt(_) => {}
                hir::Node::Block(b) => {
                    // (Only a right-hand side whose paths run on the rows in
                    // between: a conditional's arms, or the ways out of a
                    // `loop` or labelled block that has several (agg5,
                    // #1253: MIR stores `n = lhs` after those paths join, so
                    // it runs where the block ends, never on the tail's row,
                    // which the `break` path skips). The value each way out
                    // builds is staged on its own row. With one way out, the
                    // store follows it, rule 1.)
                    let branch = b.stmts.iter().any(|s| matches!(s.kind,
                        hir::StmtKind::Let(l) if matches!(l.source, hir::LocalSource::AssignDesugar)
                            && l.init.is_some_and(|init| matches!(init.kind,
                                hir::ExprKind::If(..) | hir::ExprKind::Match(_, _, hir::MatchSource::Normal))
                                || matches!(init.kind, hir::ExprKind::Loop(..) | hir::ExprKind::Block(_, Some(_))) && ways_out(init) > 1)));
                    return (branch && !b.span.from_expansion()).then_some(b.span);
                }
                _ => return None,
            }
        }
        None
    }

    /// For a binding a `let .. else { .. };` makes (`x2 = (o2 as Some).0`,
    /// `r = &mut (o as Some).0` for `ref mut r`), the span of its `else`
    /// block: the binding takes effect where that block ends.
    pub(crate) fn let_else_end(&self, l: Location) -> Option<Span> {
        let data = &self.body.basic_blocks[l.block];
        let Some(StatementKind::Assign(asg)) = data.statements.get(l.statement_index).map(|s| &s.kind) else { return None };
        if !asg.0.projection.is_empty() || !self.body.local_decls[asg.0.local].is_user_variable() {
            return None;
        }
        let hir_id = self.body.location_to_hir_id(l);
        let els = |n: hir::Node<'tcx>| match n {
            hir::Node::LetStmt(ls) if !ls.span.from_expansion() => ls.els.map(|b| b.span),
            _ => None,
        };
        match self.tcx.hir_node(hir_id) {
            n @ hir::Node::LetStmt(_) => els(n),
            hir::Node::Pat(_) => {
                for (_, n) in self.tcx.hir_parent_iter(hir_id).take(16) {
                    match n {
                        hir::Node::LetStmt(_) => return els(n),
                        hir::Node::Pat(_) | hir::Node::PatField(_) | hir::Node::PatExpr(_) => {}
                        _ => break,
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// The construct an early exit at `l` leaves: the loop or block a
    /// `break` / `continue` (or a `?` in a `try` block) targets, else the
    /// whole body.
    fn exit_scope(&self, l: Location) -> Span {
        let hir_id = self.body.location_to_hir_id(l);
        let nodes = std::iter::once(self.tcx.hir_node(hir_id)).chain(self.tcx.hir_parent_iter(hir_id).map(|(_, n)| n));
        for n in nodes.take(12) {
            match n {
                hir::Node::Expr(e @ hir::Expr { kind: hir::ExprKind::Break(dest, _) | hir::ExprKind::Continue(dest), .. }) => {
                    if self.returned_break(e) { break; }
                    if let Ok(target) = dest.target_id {
                        let sp = self.tcx.hir_span(target);
                        return sp.as_local(self.body.span).unwrap_or(sp);
                    }
                    break;
                }
                hir::Node::Expr(hir::Expr { kind: hir::ExprKind::Ret(_) | hir::ExprKind::Closure(..), .. }) => break,
                hir::Node::Expr(_) | hir::Node::Arm(_) | hir::Node::Stmt(_) | hir::Node::LetStmt(_) | hir::Node::Block(_) => {}
                _ => break,
            }
        }
        self.body.span
    }

    /// A `break` out of a loop whose value a `return` returns, `return loop
    /// { break b; }`: MIR stores the value straight into the return place
    /// and the path leaves the function from the `break`.
    fn returned_break(&self, e: &hir::Expr<'_>) -> bool {
        // (The single renderer's rows only: the default output is 2.x's.)
        match e.kind {
            hir::ExprKind::Break(hir::Destination { target_id: Ok(target), .. }, Some(_)) =>
                self.tcx.hir_parent_iter(target).map(|(_, n)| n).find(|n| !matches!(n,
                    hir::Node::Expr(hir::Expr { kind: hir::ExprKind::DropTemps(_), .. })))
                    .is_some_and(|n| matches!(n, hir::Node::Expr(hir::Expr { kind: hir::ExprKind::Ret(_), .. }))),
            _ => false,
        }
    }

    /// A closure's capture borrow (`_4 = &mut _2` for the closure
    /// expression, before its aggregate).
    fn is_capture(&self, l: Location) -> bool {
        let data = &self.body.basic_blocks[l.block];
        let Some(StatementKind::Assign(asg)) = data.statements.get(l.statement_index).map(|s| &s.kind) else { return false };
        matches!(asg.1, rustc_middle::mir::Rvalue::Ref(..))
            && matches!(self.tcx.hir_node(self.body.location_to_hir_id(l)), hir::Node::Expr(hir::Expr { kind: hir::ExprKind::Closure(..), .. }))
    }

    /// The statement that builds a closure (or coroutine) value from its
    /// captures: by-value captures move into it where the closure
    /// expression starts, as capture borrows are taken there. Its body's
    /// rows don't run here.
    fn closure_aggregate(&self, l: Location) -> Option<Location> {
        use rustc_middle::mir::{AggregateKind, Rvalue};
        let data = &self.body.basic_blocks[l.block];
        let Some(StatementKind::Assign(asg)) = data.statements.get(l.statement_index).map(|s| &s.kind) else { return None };
        matches!(&asg.1, Rvalue::Aggregate(kind, _) if matches!(**kind,
            AggregateKind::Closure(..) | AggregateKind::Coroutine(..) | AggregateKind::CoroutineClosure(..))).then_some(l)
    }

    /// The first row of the closure expression an aggregate builds.
    fn closure_head(&self, aggregate: Location) -> Option<usize> {
        use rustc_middle::mir::{AggregateKind, Rvalue};
        let Some(StatementKind::Assign(asg)) = self.body.basic_blocks[aggregate.block].statements
            .get(aggregate.statement_index).map(|s| &s.kind) else { return None };
        let Rvalue::Aggregate(kind, _) = &asg.1 else { return None };
        let def = match **kind {
            AggregateKind::Closure(def, _) | AggregateKind::Coroutine(def, _) | AggregateKind::CoroutineClosure(def, _) => def,
            _ => return None,
        };
        let span = self.tcx.def_span(def);
        (!span.from_expansion()).then(|| self.line_lo(span))
    }

    /// A statement, before a closure aggregate in the same block, spanned
    /// inside that closure's expression (a capture's operand temporary, a
    /// `FakeRead` of a captured place): it runs where the closure is built.
    /// That aggregate.
    fn inside_closure_built_later(&self, l: Location) -> Option<Location> {
        use rustc_middle::mir::{AggregateKind, Rvalue};
        let data = &self.body.basic_blocks[l.block];
        data.statements.get(l.statement_index)?;
        let sp = self.span_of(l).source_callsite();
        data.statements.iter().enumerate().skip(l.statement_index + 1).find_map(|(i, st)| {
            let StatementKind::Assign(asg) = &st.kind else { return None };
            let Rvalue::Aggregate(kind, _) = &asg.1 else { return None };
            let def = match **kind {
                AggregateKind::Closure(def, _) | AggregateKind::Coroutine(def, _) | AggregateKind::CoroutineClosure(def, _) => def,
                _ => return None,
            };
            // (The closure expression's whole span, body included; its
            // definition span is only the `|..|` head.)
            let hir::Node::Expr(expr) = self.tcx.hir_node(self.tcx.local_def_id_to_hir_id(def.as_local()?)) else { return None };
            expr.span.contains(sp).then_some(Location { block: l.block, statement_index: i })
        })
    }

    /// `tmp = move v` whose `tmp` a later closure aggregate in the same block
    /// takes as a capture operand: that aggregate.
    fn capture_operand(&self, l: Location) -> Option<Location> {
        use rustc_middle::mir::{AggregateKind, Operand, Rvalue};
        let data = &self.body.basic_blocks[l.block];
        let Some(StatementKind::Assign(asg)) = data.statements.get(l.statement_index).map(|s| &s.kind) else { return None };
        if !matches!(asg.1, Rvalue::Use(Operand::Move(_) | Operand::Copy(_))) { return None; }
        let tmp = asg.0.as_local()?;
        if self.body.local_decls[tmp].is_user_variable() { return None; }
        data.statements.iter().enumerate().skip(l.statement_index + 1).find_map(|(i, st)| match &st.kind {
            StatementKind::Assign(next) => match &next.1 {
                Rvalue::Aggregate(kind, ops) if matches!(**kind,
                    AggregateKind::Closure(..) | AggregateKind::Coroutine(..) | AggregateKind::CoroutineClosure(..))
                    && ops.iter().any(|op| matches!(op, Operand::Move(p) | Operand::Copy(p) if p.as_local() == Some(tmp)))
                    => Some(Location { block: l.block, statement_index: i }),
                _ => None,
            },
            _ => None,
        })
    }

    fn locations(&self, bb: BasicBlock) -> impl Iterator<Item = Location> {
        let n = self.body.basic_blocks[bb].statements.len();
        (0..=n).map(move |i| Location { block: bb, statement_index: i })
    }

    /// The non-cleanup successors this path can take.
    pub(super) fn real_succs(&self, l: Location) -> Vec<Location> {
        let data = &self.body.basic_blocks[l.block];
        if l.statement_index < data.statements.len() {
            return vec![l.successor_within_block()];
        }
        real_successor_blocks(self.body, l.block).into_iter()
            .map(|block| Location { block, statement_index: 0 })
            .collect()
    }

    /// A location that shows nothing of its own on a row: a `StorageDead`
    /// / `StorageLive`, or the drop of a temporary.
    pub fn is_quiet(&self, l: Location) -> bool {
        let body = self.body;
        let data = &body.basic_blocks[l.block];
        match data.statements.get(l.statement_index) {
            Some(st) => matches!(st.kind, StatementKind::StorageDead(_) | StatementKind::StorageLive(_) | StatementKind::Nop),
            None => matches!(&data.terminator().kind, TerminatorKind::Drop { place, .. }
                if place.projection.is_empty() && !body.local_decls[place.local].is_user_variable()
                    && place.local.index() > body.arg_count),
        }
    }

    /// A location that does nothing on any row: the unit value of a block
    /// stored in a MIR temporary (`_5 = const ()` of an empty `{ }` arm,
    /// spanned over the arm's braces). The path's next row is past it.
    fn is_silent(&self, l: Location) -> bool {
        let body = self.body;
        match body.basic_blocks[l.block].statements.get(l.statement_index).map(|s| &s.kind) {
            Some(StatementKind::Assign(asg)) => {
                let (lhs, rv) = &**asg;
                // (Not the return place: `_0 = const ()` is a `return;`'s
                // own code, on its row.)
                lhs.projection.is_empty()
                    && lhs.local != rustc_middle::mir::RETURN_PLACE
                    && !body.local_decls[lhs.local].is_user_variable()
                    && matches!(rv, rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Constant(c)) if c.ty().is_unit())
            }
            _ => false,
        }
    }

    /// A plain jump (`goto`; MIR gives it the span of the whole branch or
    /// loop it leaves, or a row its floor pushed it to): no row of its own.
    fn is_jump(&self, l: Location) -> bool {
        let data = &self.body.basic_blocks[l.block];
        l.statement_index == data.statements.len()
            && matches!(data.terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. } | TerminatorKind::FalseUnwind { .. })
    }

    /// The next row of the path from `start` (a successor of a location
    /// on row `from`): the first row other than `from` its code reaches,
    /// past quiet locations (temporaries' drops, `StorageDead`s); `from`
    /// if the path never leaves it.
    pub fn next_row(&self, rows: &RowModel, start: Location, from: usize) -> usize {
        // A quiet location counts unless it is out of order: the let-else
        // scrutinee's temporaries die at `};` before the `else` block's
        // first row runs; a `} else {` row's StorageDead is in order.
        let any = self.next_row_by(rows, start, from, false);
        let loud = self.next_row_by(rows, start, from, true);
        if any != from && (any <= loud || loud == from) { any } else { loud }
    }

    fn next_row_by(&self, rows: &RowModel, start: Location, from: usize, skip_quiet: bool) -> usize {
        let mut seen: BTreeSet<Location> = BTreeSet::new();
        let mut work = vec![start];
        let mut best: Option<usize> = None;
        while let Some(l) = work.pop() {
            if !seen.insert(l) || seen.len() > 4096 {
                continue;
            }
            let Some(&r) = rows.row.get(&l) else { continue };
            // An empty arm's unit value is where its block starts: the arm's
            // own row (`None => {}`), or the branch's row itself (`if a {`
            // with its `}` on the `} else if b {` row: the path goes on to
            // where the branch rejoins).
            let silent = self.is_silent(l);
            let r = if silent { self.line_lo(self.span_of(l)) } else { r };
            let counts = if silent { r > from } else { r != from && !self.is_jump(l) && !(skip_quiet && self.is_quiet(l)) };
            if counts {
                best = Some(best.map_or(r, |b: usize| if (r > from) == (b > from) { b.min(r) } else if r > from { r } else { b }));
                continue;
            }
            work.extend(self.real_succs(l));
        }
        best.unwrap_or(from)
    }

    /// A location that only ends scopes: `StorageDead`, a `Drop`, a
    /// `Goto` or the `return` (what MIR runs on the way out of a scope).
    fn is_scope_end(&self, l: Location) -> bool {
        let data = &self.body.basic_blocks[l.block];
        match data.statements.get(l.statement_index) {
            Some(st) => matches!(st.kind, StatementKind::StorageDead(_) | StatementKind::Nop),
            None => matches!(data.terminator().kind, TerminatorKind::Drop { .. } | TerminatorKind::Goto { .. } | TerminatorKind::Return),
        }
    }

    /// The location is the jump of a `return`, `break`, `continue` or
    /// `?` (rule 4).
    /// Whether the location belongs to an early exit: `Some(true)` for
    /// one that leaves the function (`return`, `?`), `Some(false)` for a
    /// `break` / `continue`.
    fn exit_kind(&self, l: Location) -> Option<bool> {
        let sp = self.body.source_info(l).span;
        // `?` desugars to `match Try::branch(x) { .., Break(r) => return
        // from_residual(r) }` (in a `try` block, `break 'try
        // <residual>(r)`, with `residual_into_try_type` or, for a typed
        // block, `from_residual`): only that arm exits (the `branch` call
        // runs on both paths). Whether it leaves the function or the block
        // is the HIR's `return` or `break` around the call (the value's
        // destination can't tell: a `try` block in tail position writes the
        // return place too).
        if sp.desugaring_kind() == Some(rustc_span::DesugaringKind::QuestionMark) {
            let data = &self.body.basic_blocks[l.block];
            let jump = || {
                let hir_id = self.body.location_to_hir_id(l);
                let nodes = std::iter::once(self.tcx.hir_node(hir_id)).chain(self.tcx.hir_parent_iter(hir_id).map(|(_, n)| n));
                for n in nodes.take(8) {
                    match n {
                        hir::Node::Expr(hir::Expr { kind: hir::ExprKind::Ret(_), .. }) => return Some(true),
                        hir::Node::Expr(hir::Expr { kind: hir::ExprKind::Break(..), .. }) => return Some(false),
                        hir::Node::Expr(hir::Expr { kind: hir::ExprKind::Match(..) | hir::ExprKind::Block(..) | hir::ExprKind::Closure(..), .. }) => return None,
                        hir::Node::Expr(_) | hir::Node::Arm(_) => {}
                        _ => return None,
                    }
                }
                None
            };
            return match data.statements.get(l.statement_index) {
                Some(st) => match &st.kind {
                    StatementKind::Assign(asg) if asg.0.local == rustc_middle::mir::RETURN_PLACE => Some(jump().unwrap_or(true)),
                    _ => None,
                },
                None => match &data.terminator().kind {
                    TerminatorKind::Call { func, destination, .. }
                        if func.const_fn_def().is_some_and(|(d, _)| {
                            matches!(self.tcx.item_name(d).as_str(), "from_residual" | "residual_into_try_type")
                        }) =>
                    {
                        Some(jump().unwrap_or(destination.local == rustc_middle::mir::RETURN_PLACE))
                    }
                    _ => None,
                },
            };
        }
        // The location computes a `return` / `break` value or is the jump:
        // its HIR node is, or is inside, the `return` / `break` /
        // `continue` expression (before any statement or block).
        let hir_id = self.body.location_to_hir_id(l);
        // Not the `break` a `for` / `while` desugars to: leaving the loop
        // that way is its normal end.
        let jump = |n: hir::Node<'_>| match n {
            hir::Node::Expr(hir::Expr { kind: hir::ExprKind::Ret(_), .. }) => Some(true),
            hir::Node::Expr(e @ hir::Expr { kind: hir::ExprKind::Break(..) | hir::ExprKind::Continue(_), .. }) => {
                (!matches!(e.span.desugaring_kind(), Some(rustc_span::DesugaringKind::ForLoop | rustc_span::DesugaringKind::WhileLoop)))
                    .then_some(self.returned_break(e))
            }
            _ => None,
        };
        if let Some(k) = jump(self.tcx.hir_node(hir_id)) {
            return Some(k);
        }
        for (_, n) in self.tcx.hir_parent_iter(hir_id) {
            if let Some(k) = jump(n) {
                return Some(k);
            }
            if !matches!(n, hir::Node::Expr(_)) {
                break;
            }
            if let hir::Node::Expr(e) = n {
                if matches!(e.kind, hir::ExprKind::Block(..) | hir::ExprKind::Loop(..) | hir::ExprKind::Closure(..)) {
                    break;
                }
            }
        }
        if sp.from_expansion() {
            return None;
        }
        let text = self.tcx.sess.source_map().span_to_snippet(sp).unwrap_or_default();
        let kw = |k: &str| text.strip_prefix(k).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'));
        if kw("return") {
            Some(true)
        } else if kw("break") || kw("continue") {
            Some(false)
        } else {
            None
        }
    }

    pub fn exit_span(&self, loc: Location) -> Span {
        let raw = self.body.source_info(loc).span;
        if raw.desugaring_kind() == Some(rustc_span::DesugaringKind::QuestionMark) {
            return raw.source_callsite();
        }
        let id = self.body.location_to_hir_id(loc);
        let nodes = std::iter::once(self.tcx.hir_node(id)).chain(self.tcx.hir_parent_iter(id).map(|(_, node)| node));
        nodes.map_while(|node| match node {
            hir::Node::Expr(expr) => Some(expr),
            _ => None,
        }).find(|expr| matches!(expr.kind, hir::ExprKind::Ret(_) | hir::ExprKind::Break(..) | hir::ExprKind::Continue(..)))
            .map_or(raw, |expr| expr.span).source_callsite()
    }

    /// Whether `loc` is a compiler temporary's `StorageLive`/`StorageDead` or whole-local `Drop`.
    fn is_temp_quiet(&self, l: Location) -> bool {
        let body = self.body;
        let data = &body.basic_blocks[l.block];
        let temp = |local: rustc_middle::mir::Local| {
            !body.local_decls[local].is_user_variable() && local.index() > body.arg_count
        };
        match data.statements.get(l.statement_index) {
            Some(st) => matches!(st.kind, StatementKind::StorageDead(x) | StatementKind::StorageLive(x) if temp(x)),
            None => matches!(&data.terminator().kind, TerminatorKind::Drop { place, .. } if place.projection.is_empty() && temp(place.local)),
        }
    }

    /// Stage 1 of `Rows::build` (Rules 1 and 2): assigns initial per-location rows in
    /// reverse postorder with a monotonic floor from single-predecessor blocks, recording
    /// floor-exempt locations and closure-capture locations.
    fn assign_forward_rows(
        &self,
        rpo_v: &[BasicBlock],
        rpo: &BTreeMap<BasicBlock, usize>,
    ) -> ForwardRows {
        let body = self.body;
        let preds = body.basic_blocks.predecessors();
        let mut row: BTreeMap<Location, usize> = BTreeMap::new();
        let mut floor_exempt: BTreeSet<Location> = BTreeSet::new();
        let mut capture_at: BTreeSet<Location> = BTreeSet::new();
        // The floor each block passes on (the last row that counts in it).
        let mut floor_out: BTreeMap<BasicBlock, usize> = BTreeMap::new();
        for &bb in rpo_v {
            let data = &body.basic_blocks[bb];
            if data.is_cleanup {
                continue;
            }
            let fwd: Vec<BasicBlock> = preds[bb]
                .iter()
                .copied()
                .filter(|p| !body.basic_blocks[*p].is_cleanup && rpo.get(p).is_some_and(|o| *o < rpo[&bb]))
                .collect();
            let mut floor = 0;
            if fwd.len() == 1 && preds[bb].len() == 1 {
                floor = floor_out.get(&fwd[0]).copied().unwrap_or(0);
            }
            for loc in self.locations(bb) {
                // (A capture borrow, and a by-value capture, is on the
                // closure's first row even when the closure's own `FakeRead`s
                // of matched places, spanned inside its body, run just before
                // it.)
                let capture = self.is_capture(loc) || self.closure_aggregate(loc).is_some() || self.capture_operand(loc).is_some()
                    || self.inside_closure_built_later(loc).is_some();
                let r = if capture { self.raw_row(loc) } else { self.raw_row(loc).max(floor) };
                row.insert(loc, r);
                if capture { capture_at.insert(loc); }
                // A `StorageDead` / `StorageLive` does nothing a row shows
                // and may carry a later span than the code after it (the
                // let-else scrutinee's temporary dies at `};` before the
                // `else` block runs): it doesn't push what follows down.
                // Nor does the drop of a temporary (the let-else scrutinee's
                // `args()` is dropped at `};` before the `else` block runs).
                let data = &body.basic_blocks[bb];
                let storage = match data.statements.get(loc.statement_index) {
                    Some(st) => matches!(st.kind, StatementKind::StorageDead(_) | StatementKind::StorageLive(_)),
                    None => matches!(&data.terminator().kind, TerminatorKind::Drop { place, .. }
                        if place.projection.is_empty() && !body.local_decls[place.local].is_user_variable()
                            && place.local.index() > body.arg_count),
                };
                if !storage {
                    floor = r;
                }
                if storage || self.is_silent(loc) || self.is_quiet(loc) || self.is_jump(loc) {
                    floor_exempt.insert(loc);
                }
            }
            floor_out.insert(bb, floor);
        }
        ForwardRows { row, floor_exempt, capture_at }
    }

    /// Stage 2 of `Rows::build` (Rule 1 from below): lowers temporary drops and storage
    /// ends whose span lies below the code they precede onto the common predecessor row,
    /// and computes per-location start columns (`col`).
    fn lower_temp_quiet_rows(
        &self,
        rpo_v: &[BasicBlock],
        rpo: &BTreeMap<BasicBlock, usize>,
        row: &mut BTreeMap<Location, usize>,
    ) -> BTreeMap<Location, usize> {
        let body = self.body;
        let preds = body.basic_blocks.predecessors();
        let real_preds = |bb: BasicBlock| -> Vec<BasicBlock> {
            preds[bb]
                .iter()
                .copied()
                .filter(|p| {
                    !body.basic_blocks[*p].is_cleanup
                        && !matches!(&body.basic_blocks[*p].terminator().kind,
                            TerminatorKind::FalseEdge { imaginary_target, real_target } if *imaginary_target == bb && *real_target != bb)
                })
                .collect()
        };
        // Locations that do nothing on a row: storage, unit values, jumps
        // (a `goto` carries the span of the whole branch or loop).
        let passes = |l: Location| {
            self.is_temp_quiet(l)
                || self.is_silent(l)
                || self.is_quiet(l)
                || self.is_jump(l)
        };
        let mut lowered: BTreeMap<Location, usize> = BTreeMap::new();
        for &bb in rpo_v {
            if body.basic_blocks[bb].is_cleanup {
                continue;
            }
            for l in self.locations(bb) {
                if !self.is_temp_quiet(l) {
                    continue;
                }
                // The next rows this location's code goes on to, on the paths
                // that run (no imaginary edges) and go forward (a loop's back
                // edge goes up by design: it tells nothing). A search that
                // can't finish decides nothing.
                let mut next: Option<usize> = None;
                let mut complete = true;
                let mut seen: BTreeSet<Location> = BTreeSet::new();
                let mut work: Vec<(Location, Location)> = self.real_succs(l).into_iter().map(|s| (l, s)).collect();
                while let Some((from, s)) = work.pop() {
                    if s.block != from.block && rpo.get(&s.block).is_none_or(|o| *o <= rpo[&from.block]) {
                        continue;
                    }
                    if !seen.insert(s) {
                        continue;
                    }
                    if seen.len() > 4096 {
                        complete = false;
                        break;
                    }
                    if passes(s) {
                        work.extend(self.real_succs(s).into_iter().map(|t| (s, t)));
                        continue;
                    }
                    if let Some(r) = row.get(&s) {
                        next = Some(next.map_or(*r, |n| n.max(*r)));
                    }
                }
                let Some(next) = next.filter(|_| complete) else { continue };
                if next >= row[&l] {
                    continue;
                }
                // The row of the code before it, on every real way in (not a
                // loop's back edge).
                let mut before: BTreeSet<usize> = BTreeSet::new();
                let mut seen: BTreeSet<Location> = BTreeSet::new();
                let mut work = vec![l];
                while let Some(x) = work.pop() {
                    if !seen.insert(x) {
                        continue;
                    }
                    if seen.len() > 4096 {
                        complete = false;
                        break;
                    }
                    let prev: Vec<Location> = if x.statement_index > 0 {
                        vec![Location { block: x.block, statement_index: x.statement_index - 1 }]
                    } else {
                        real_preds(x.block)
                            .into_iter()
                            .filter(|p| rpo.get(p).is_some_and(|o| *o < rpo[&x.block]))
                            .map(|p| Location { block: p, statement_index: body.basic_blocks[p].statements.len() })
                            .collect()
                    };
                    for p in prev {
                        if passes(p) {
                            match lowered.get(&p) {
                                Some(r) => {
                                    before.insert(*r);
                                }
                                None => work.push(p),
                            }
                        } else if let Some(r) = row.get(&p) {
                            before.insert(*r);
                        }
                    }
                }
                if !complete {
                    continue;
                }
                if before.len() == 1 {
                    let b = *before.iter().next().unwrap();
                    if b <= next && b < row[&l] {
                        lowered.insert(l, b);
                    }
                }
            }
        }
        row.extend(lowered);
        // (A `let .. else` binding moved to its `};` row: at the `}` that
        // ends the `else` block, before anything after the `;`.)
        row.iter()
            .map(|(l, r)| match self.let_else_end(*l) {
                Some(els) if self.line_hi(els) == *r => (*l, self.col_hi(els).saturating_sub(1).max(1)),
                _ => (*l, self.col_lo(self.span_of(*l))),
            })
            .collect()
    }

    /// Stage 3 of `Rows::build` (Rule 4): propagates exit origins (`return`, `?`,
    /// `break`, `continue`) through scope-ending locations to compute `event_row`,
    /// `early_exit`, `exit_site`, `shared_exits`, `exit_only`, and the sets of
    /// function-leaving locations (`leaves_fn`, `leaves_fn_shared`).
    fn propagate_exit_origins(
        &self,
        rpo_v: &[BasicBlock],
        row: &mut BTreeMap<Location, usize>,
    ) -> ExitOrigins {
        let body = self.body;
        let preds = body.basic_blocks.predecessors();
        const NORMAL: usize = usize::MAX;
        // Added to the row of a `break` / `continue` (it stays in the
        // function), to tell it from a `return` / `?`.
        const LOOP_EXIT: usize = 1 << 40;
        let mut origin: BTreeMap<Location, BTreeSet<usize>> = BTreeMap::new();
        // The exits' own locations, per scope-ending location.
        let mut origin_at: BTreeMap<Location, BTreeSet<(usize, Location)>> = BTreeMap::new();
        let mut changed = true;
        while changed {
            changed = false;
            for &bb in rpo_v {
                if body.basic_blocks[bb].is_cleanup {
                    continue;
                }
                for loc in self.locations(bb) {
                    if !self.is_scope_end(loc) {
                        continue;
                    }
                    let before: Vec<Location> = if loc.statement_index > 0 {
                        vec![Location { block: bb, statement_index: loc.statement_index - 1 }]
                    } else {
                        preds[bb]
                            .iter()
                            .filter(|p| !body.basic_blocks[**p].is_cleanup)
                            .map(|p| Location { block: *p, statement_index: body.basic_blocks[*p].statements.len() })
                            .collect()
                    };
                    let mut set: BTreeSet<usize> = BTreeSet::new();
                    let mut at: BTreeSet<(usize, Location)> = BTreeSet::new();
                    for p in before {
                        if self.is_scope_end(p) {
                            // An exit's path runs this scope end as the exit's
                            // own only inside the construct it leaves (a `break`'s
                            // loop, a `try` block a `?` leaves): past it, the
                            // path goes on like the normal one (the fn's `}`
                            // after a `try` block in tail position). A jump with
                            // no span of its own passes it on.
                            let here = self.span_of(loc);
                            let inherited: Vec<(usize, Location)> = origin_at.get(&p).into_iter().flatten().copied().collect();
                            let kept: Vec<(usize, Location)> =
                                inherited.iter().copied().filter(|(_, x)| here.is_dummy() || self.exit_scope(*x).contains(here)).collect();
                            if kept.len() == inherited.len() {
                                if let Some(s) = origin.get(&p) {
                                    set.extend(s.iter().copied());
                                }
                            } else {
                                if origin.get(&p).is_some_and(|s| s.contains(&NORMAL)) || kept.len() < inherited.len() {
                                    set.insert(NORMAL);
                                }
                                for (r, x) in &kept {
                                    set.insert(if self.exit_kind(*x) == Some(false) { *r + LOOP_EXIT } else { *r });
                                }
                            }
                            at.extend(kept);
                        }
                        if let Some(leaves) = self.exit_kind(p) {
                            if let Some(r) = row.get(&p) {
                                set.insert(if leaves { *r } else { *r + LOOP_EXIT });
                                // One location per exit: its first (`_0 = ..`
                                // of `return 0`, not also the jump after it).
                                let inherited = self.is_scope_end(p) && origin_at.get(&p).is_some_and(|a| !a.is_empty());
                                if !inherited {
                                    at.insert((*r, p));
                                }
                            }
                        } else if !self.is_scope_end(p) {
                            set.insert(NORMAL);
                        }
                    }
                    if origin.get(&loc) != Some(&set) || origin_at.get(&loc) != Some(&at) {
                        origin.insert(loc, set);
                        origin_at.insert(loc, at);
                        changed = true;
                    }
                }
            }
        }
        let mut event_row = row.clone();
        let mut early_exit = BTreeMap::new();
        let mut exit_site = BTreeMap::new();
        let mut shared_exits: BTreeMap<Location, Vec<(usize, Location)>> = BTreeMap::new();
        // Locations only a `return` / `?` reaches leave the function: their
        // state is not what the `}` row shows (`let ... else { return }`).
        // A `break`'s path goes on after the loop, so only its events move.
        let mut leaves_fn: BTreeSet<Location> = BTreeSet::new();
        let mut exit_only: BTreeSet<Location> = BTreeSet::new();
        // Locations only (several) `return`s / `?`s reach.
        let mut leaves_fn_shared: BTreeSet<Location> = BTreeSet::new();
        for (loc, set) in &origin {
            let exits: Vec<usize> = set.iter().copied().filter(|r| *r != NORMAL).map(|r| r % LOOP_EXIT).collect();
            if exits.is_empty() {
                continue;
            }
            let all_at: Vec<(usize, Location)> = origin_at.get(loc).into_iter().flatten().copied().collect();
            if set.contains(&NORMAL) || all_at.len() > 1 {
                // Every exit that runs it (two returns on one row are two).
                shared_exits.insert(*loc, all_at.clone());
                if !set.contains(&NORMAL) {
                    // Only exits run it: no path reaches it otherwise. Its
                    // events go on the exits' rows (`exit_only`); its state
                    // row stays (moving it onto one exit's row would put
                    // another exit's path into that row's state).
                    let last = exits.iter().copied().max().unwrap_or(row[loc]);
                    exit_only.insert(*loc);
                    if set.iter().all(|r| *r < LOOP_EXIT) {
                        leaves_fn_shared.insert(*loc);
                    }
                    if last < row[loc] {
                        event_row.insert(*loc, last);
                    }
                }
            } else if let [(_, at)] = all_at.as_slice() {
                exit_site.insert(*loc, *at);
                if exits[0] >= row[loc] {
                    continue;
                }
                event_row.insert(*loc, exits[0]);
                // The exit's first location (`_0 = ..` of `return`, the
                // `break` value), not a jump with no span of its own.
                early_exit.insert(*loc, (exits[0], *at));
                if set.iter().all(|r| *r < LOOP_EXIT) {
                    leaves_fn.insert(*loc);
                }
            }
        }

        for l in &leaves_fn {
            row.insert(*l, early_exit[l].0);
        }

        ExitOrigins { event_row, early_exit, exit_site, shared_exits, exit_only, leaves_fn, leaves_fn_shared }
    }

    /// Stage 4 of `Rows::build` (Rule 3): computes the exit locations of each row
    /// from `row` and the exit-origin classification, filtering function-leaving paths
    /// when continuing paths exist and following loop-closing `}` rows to the loop exit.
    fn compute_row_exits(
        &self,
        row: &BTreeMap<Location, usize>,
        early_exit: &BTreeMap<Location, (usize, Location)>,
        leaves_fn: &BTreeSet<Location>,
        leaves_fn_shared: &BTreeSet<Location>,
    ) -> BTreeMap<usize, Vec<Location>> {
        let mut row_exits_all: BTreeMap<usize, Vec<(Location, Vec<usize>)>> = BTreeMap::new();
        for (&loc, &r) in row {
            // Not into code only a `break` / `continue` runs (its drops keep
            // the `}` row for states, rule 4): that path leaves the row's
            // scope, it doesn't go on to the next row (`if c { break l.name; }`).
            let succ_rows: Vec<usize> = self.real_succs(loc).iter()
                .filter(|s| early_exit.contains_key(&loc) || !early_exit.contains_key(*s))
                .filter_map(|s| row.get(s).copied())
                .collect();
            if succ_rows.is_empty() || succ_rows.iter().any(|x| *x != r) {
                row_exits_all.entry(r).or_default().push((loc, succ_rows));
            }
        }
        // A path that leaves the function on this row (`let ... else {
        // return; };` on one line) has no next row: the state after the row
        // is the continuing paths' (Q3), when there are any.
        // (Drops several returns share count too.)
        let leaves = |l: &Location| leaves_fn.contains(l) || leaves_fn_shared.contains(l);
        for ex in row_exits_all.values_mut() {
            if ex.iter().any(|(l, _)| !leaves(l)) {
                ex.retain(|(l, _)| !leaves(l));
            }
        }
        let mut exits: BTreeMap<usize, Vec<Location>> = BTreeMap::new();
        for (r, ex) in &row_exits_all {
            let nxt = ex.iter().flat_map(|(_, rs)| rs.iter().copied()).filter(|x| x > r).min();
            let keep: Vec<Location> = match nxt {
                Some(n) => ex.iter().filter(|(_, rs)| rs.contains(&n)).map(|(l, _)| *l).collect(),
                // Every exit goes back up from a row with nothing but the
                // loop body's closing `}` on it (its `StorageDead`s and the
                // jump back): what the next row sees is the loop's way
                // out, reached from here (`s` may be unassigned after `for
                // _ in v { s = .. }`, #1789). A row of code in the body
                // keeps the back edge's state: the next iteration is its
                // next row.
                None if row.iter().filter(|(_, rr)| *rr == r).all(|(l, _)| {
                    let data = &self.body.basic_blocks[l.block];
                    self.is_quiet(*l)
                        || match data.statements.get(l.statement_index).map(|s| &s.kind) {
                            // (`_ = ()`: the loop's own value.)
                            Some(StatementKind::Assign(asg)) => {
                                matches!(&asg.1, rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Constant(c)) if c.ty().is_unit())
                            }
                            Some(_) => false,
                            None => matches!(data.terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseUnwind { .. }),
                        }
                }) => {
                    let mut seen: BTreeSet<Location> = BTreeSet::new();
                    let mut work: Vec<Location> = ex.iter().map(|(l, _)| *l).collect();
                    let mut out: Vec<(usize, Location)> = Vec::new();
                    while let Some(l) = work.pop() {
                        if !seen.insert(l) || seen.len() > 4096 {
                            continue;
                        }
                        for sc in self.real_succs(l) {
                            match row.get(&sc) {
                                Some(sr) if sr > r => out.push((*sr, l)),
                                Some(_) => work.push(sc),
                                None => {}
                            }
                        }
                    }
                    match out.iter().map(|(sr, _)| *sr).min() {
                        Some(n) => out.iter().filter(|(sr, _)| *sr == n).map(|(_, l)| *l).collect(),
                        None => ex.iter().map(|(l, _)| *l).collect(),
                    }
                }
                None => ex.iter().map(|(l, _)| *l).collect(),
            };
            exits.insert(*r, keep);
        }
        exits
    }

    /// Stage 5 of `Rows::build` (Rule 5): collects per-row `ArmSpec` entries for
    /// multi-target `SwitchInt` terminators, orders branches by RPO, and links
    /// nested branches to their enclosing arm.
    fn collect_row_arms(
        &self,
        switches: &[super::SwitchExit],
        rpo: &BTreeMap<BasicBlock, usize>,
        row: &BTreeMap<Location, usize>,
    ) -> BTreeMap<usize, Vec<ArmSpec>> {
        let body = self.body;
        let doms = body.basic_blocks.dominators();
        let mut arms: BTreeMap<usize, Vec<ArmSpec>> = BTreeMap::new();
        let mut common_entries = BTreeMap::new();
        for (&loc, &r) in row {
            let data = &body.basic_blocks[loc.block];
            if loc.statement_index != data.statements.len() {
                continue;
            }
            let TerminatorKind::SwitchInt { .. } = data.terminator().kind else { continue };
            let mut targets: Vec<BasicBlock> = Vec::new();
            for s in data.terminator().successors() {
                if !body.basic_blocks[s].is_cleanup && !is_unreachable(body, s) && !targets.contains(&s) {
                    targets.push(s);
                }
            }
            if targets.len() < 2 {
                continue;
            }
            let sw_span = self.span_of(loc);
            let mut specs: Vec<ArmSpec> = Vec::new();
            for (i, t) in targets.iter().enumerate() {
                // Several values can use one edge. Several different tests
                // can also enter the same source arm (e.g. either false
                // operand of &&). A general CFG join is not an arm.
                let incoming = real_predecessors(body, *t);
                if incoming.len() != 1 && super::control::common_entry(self.tcx, switches, body, *t, &incoming).is_none() {
                    continue;
                }
                let locs: BTreeSet<Location> = row
                    .iter()
                    .filter(|(l, lr)| **lr == r && doms.dominates(*t, l.block))
                    .map(|(l, _)| *l)
                    .collect();
                if locs.is_empty() {
                    continue;
                }
                let edge = super::SwitchEdge { switch: loc, successor: *t };
                // Alternative patterns can join in the same arm before the
                // row ends. Their common tail is outside either target's
                // dominance region. Sample its effects on both paths, while
                // keeping instruction-to-edge identity on the exclusive code.
                let mut through = locs.clone();
                if let Some(arm) = super::control::entered(switches, edge) {
                    let mut next: Vec<_> = locs.iter().filter(|&&l| l == body.terminator_loc(l.block))
                        .flat_map(|&l| self.real_succs(l)).collect();
                    while let Some(l) = next.pop() {
                        if row.get(&l) != Some(&r) || through.contains(&l) { continue; }
                        if l.statement_index == 0 {
                            let common = common_entries.entry(l.block).or_insert_with(|| {
                                let preds = real_predecessors(body, l.block);
                                super::control::common_entry(self.tcx, switches, body, l.block, &preds)
                            });
                            if *common != Some(arm) { continue; }
                        }
                        through.insert(l);
                        next.extend(self.real_succs(l));
                    }
                }
                let arm_exits: Vec<Location> = through
                    .iter()
                    .copied()
                    .filter(|l| {
                        let ss = self.real_succs(*l);
                        ss.is_empty() || ss.iter().any(|s| !through.contains(s))
                    })
                    .collect();
                // The arm's own code: spans on this row that don't cover
                // the whole branch (MIR gives some gotos the `if`'s span).
                let mut lo = usize::MAX;
                let mut hi = 0;
                for l in &locs {
                    let sp = self.span_of(*l);
                    if sp.contains(sw_span) || self.line_lo(sp) != r || self.line_hi(sp) != r {
                        continue;
                    }
                    let start = self.col_lo(sp);
                    let end = self.col_hi(sp);
                    lo = lo.min(start);
                    hi = hi.max(end);
                }
                if lo == usize::MAX {
                    lo = 0;
                }
                specs.push(ArmSpec { edge, branch: 0, arm: i, parent: None, locs, exits: arm_exits,
                    col_lo: lo, col_hi: hi });
            }
            if specs.len() >= 2 {
                arms.entry(r).or_default().extend(specs);
            }
        }
        for specs in arms.values_mut() {
            // Branches in evaluation order; nested ones get their parent.
            specs.sort_by_key(|s| (rpo.get(&s.edge.switch.block).copied().unwrap_or(usize::MAX), s.arm));
            let mut branch_of: Vec<Location> = Vec::new();
            for s in specs.iter_mut() {
                if !branch_of.contains(&s.edge.switch) {
                    branch_of.push(s.edge.switch);
                }
                s.branch = branch_of.iter().position(|x| *x == s.edge.switch).unwrap();
            }
            let n = specs.len();
            for i in 0..n {
                let sw = specs[i].edge.switch;
                // The innermost other arm containing this branch's switch.
                let parent = (0..n)
                    .filter(|&j| specs[j].edge.switch != sw && specs[j].locs.contains(&sw))
                    .min_by_key(|&j| specs[j].locs.len());
                specs[i].parent = parent;
            }
        }
        arms
    }

    /// Stage 6 of `Rows::build`: clamps desugared-construct temporary `StorageDead`
    /// locations so they never appear above the predecessor rows reaching them, and
    /// extends `floor_exempt` with all `is_temp_quiet` locations.
    fn clamp_expanded_storage_dead(
        &self,
        row: &mut BTreeMap<Location, usize>,
        event_row: &mut BTreeMap<Location, usize>,
        floor_exempt: &mut BTreeSet<Location>,
    ) {
        let body = self.body;
        let preds = body.basic_blocks.predecessors();
        let doms = body.basic_blocks.dominators();
        for (bb, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup || bb == rustc_middle::mir::START_BLOCK || !doms.is_reachable(bb) { continue; }
            let l = Location { block: bb, statement_index: 0 };
            let Some(StatementKind::StorageDead(local)) = data.statements.first().map(|st| &st.kind) else { continue };
            if body.local_decls[*local].is_user_variable() || !self.span_of(l).from_expansion() { continue; }
            let preds: Vec<Location> = preds[bb].iter().filter(|p| !body.basic_blocks[**p].is_cleanup && doms.is_reachable(**p))
                .map(|p| body.terminator_loc(*p)).collect();
            if preds.is_empty() || preds.iter().any(|p| doms.dominates(bb, p.block)) { continue; }
            let Some(from) = preds.iter().map(|p| row.get(p).copied()).collect::<Option<Vec<usize>>>().and_then(|r| r.into_iter().min()) else { continue };
            if row.get(&l).is_some_and(|r| *r < from) {
                row.insert(l, from);
                event_row.insert(l, from);
            }
        }
        // (And a temporary's storage statements, `temp_quiet`.)
        floor_exempt.extend(row.keys().copied().filter(|l| self.is_temp_quiet(*l)));
    }

    pub fn build(&self, switches: &[super::SwitchExit]) -> RowModel {
        let rpo_v: Vec<BasicBlock> = self.body.basic_blocks.reverse_postorder().to_vec();
        let rpo: BTreeMap<BasicBlock, usize> = rpo_v.iter().enumerate().map(|(i, b)| (*b, i)).collect();

        let ForwardRows { mut row, mut floor_exempt, capture_at } = self.assign_forward_rows(&rpo_v, &rpo);
        let col = self.lower_temp_quiet_rows(&rpo_v, &rpo, &mut row);
        let ExitOrigins {
            mut event_row,
            early_exit,
            exit_site,
            shared_exits,
            exit_only,
            leaves_fn,
            leaves_fn_shared,
        } = self.propagate_exit_origins(&rpo_v, &mut row);
        let exits = self.compute_row_exits(&row, &early_exit, &leaves_fn, &leaves_fn_shared);
        let arms = self.collect_row_arms(switches, &rpo, &row);
        self.clamp_expanded_storage_dead(&mut row, &mut event_row, &mut floor_exempt);

        RowModel { rpo, row, event_row, early_exit, exit_site, shared_exits, exit_only, col, exits, arms, floor_exempt, capture: capture_at }
    }
}

/// Output of stage 1 (`Rows::assign_forward_rows`).
struct ForwardRows {
    row: BTreeMap<Location, usize>,
    floor_exempt: BTreeSet<Location>,
    capture_at: BTreeSet<Location>,
}

/// Output of stage 3 (`Rows::propagate_exit_origins`).
struct ExitOrigins {
    event_row: BTreeMap<Location, usize>,
    early_exit: BTreeMap<Location, (usize, Location)>,
    exit_site: BTreeMap<Location, Location>,
    shared_exits: BTreeMap<Location, Vec<(usize, Location)>>,
    exit_only: BTreeSet<Location>,
    leaves_fn: BTreeSet<Location>,
    leaves_fn_shared: BTreeSet<Location>,
}

pub(super) fn real_predecessors(body: &Body<'_>, target: BasicBlock) -> BTreeSet<BasicBlock> {
    body.basic_blocks.predecessors()[target].iter().copied()
        .filter(|&bb| real_successor_blocks(body, bb).contains(&target)).collect()
}

/// The non-cleanup successors the terminator can take at runtime.
pub(crate) fn real_successor_blocks(body: &Body<'_>, bb: BasicBlock) -> Vec<BasicBlock> {
    let term = body.basic_blocks[bb].terminator();
    let targets = match term.kind {
        TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => vec![real_target],
        _ => term.successors().collect(),
    };
    targets.into_iter()
        .filter(|s| !body.basic_blocks[*s].is_cleanup && !is_unreachable(body, *s))
        .collect()
}

/// A block from which every path ends in MIR's `unreachable` (the
/// fall-through of a slice pattern's length test, a match's impossible
/// `otherwise`), with nothing on the way but bookkeeping: no path runs it.
pub fn is_unreachable(body: &Body<'_>, bb: BasicBlock) -> bool {
    fn dead(body: &Body<'_>, bb: BasicBlock, depth: usize) -> bool {
        let data = &body.basic_blocks[bb];
        let quiet = data.statements.iter().all(|s| {
            matches!(
                s.kind,
                StatementKind::StorageDead(_) | StatementKind::StorageLive(_) | StatementKind::Nop | StatementKind::FakeRead(..) | StatementKind::PlaceMention(..)
            )
        });
        if !quiet || depth > 8 {
            return false;
        }
        match &data.terminator().kind {
            TerminatorKind::Unreachable => true,
            TerminatorKind::Goto { target } => dead(body, *target, depth + 1),
            TerminatorKind::FalseEdge { real_target, .. } => dead(body, *real_target, depth + 1),
            _ => false,
        }
    }
    dead(body, bb, 0)
}

impl RowModel {
    /// The innermost arm (index into the row's arms) a location is in.
    pub fn arm_of(&self, l: Location) -> Option<usize> {
        let r = self.row.get(&l)?;
        let specs = self.arms.get(r)?;
        specs.iter().enumerate().filter(|(_, s)| s.locs.contains(&l)).min_by_key(|(_, s)| s.locs.len()).map(|(i, _)| i)
    }

    pub fn edge_at(&self, loc: Location) -> Option<super::SwitchEdge> {
        let arm = self.arm_of(loc)?;
        let specs = &self.arms[&self.row[&loc]];
        let edge = specs[arm].edge;
        // A loan issued in a shared target has no unique incoming edge.
        (!specs.iter().any(|s| s.edge != edge && s.edge.successor == edge.successor)).then_some(edge)
    }

    /// Evaluation order of a location: (reverse postorder of its block,
    /// statement index).
    pub fn order(&self, l: Location) -> (usize, usize, u8) {
        (self.rpo.get(&l.block).copied().unwrap_or(usize::MAX), l.statement_index, 0)
    }
}
