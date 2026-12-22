//! Local path names when a prefix from function entry would be
//! incomplete. A match arm names its own HIR region. A for-loop
//! iteration starts at the successful next call, not at entry to
//! this function (there can be other loops on the way).
use super::*;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    ExprKind,
};
type Edge = (Location, Location);
mod distinct;
mod lazy;

// A return written by itself can never be mistaken for another action
// on its row. Require the written if, a single straight run through the
// copy and the result write, then retirement of that same scalar slot.
#[derive(Serialize)]
pub(in super::super) struct ReturnOperand {
    test_row: usize,
    #[serde(serialize_with = "location")]
    split: Location,
    #[serde(serialize_with = "location")]
    entry: Location,
    #[serde(serialize_with = "location")]
    copy: Location,
    #[serde(serialize_with = "location")]
    write: Location,
    #[serde(serialize_with = "location")]
    end: Location,
}

impl Compiler<'_, '_> {
    pub(super) fn return_copy_end(&self, p: &Proven, out: &[Proven]) -> Option<Box<ReturnOperand>> {
        use crate::row_space::RowOf;
        let &[(row, false, write)] = p.execution.early_exits.as_slice() else { return None };
        let Fact::StorageEnd { place, parameter: false, initialized: Some(true) } = p.fact() else {
            return None;
        };
        let MarkWitness::Point(Cut::At(end)) = p.domain.witness else { return None };
        let (split, entry) = p.arm()?;
        if !p.execution.on_exit_row || p.execution.jump_origin.is_some()
            || !place.id.projection.is_empty() || !self.mir.local_decls[place.id.local].ty.is_integral()
            || !matches!(self.term(split), Some(TerminatorKind::SwitchInt { .. }))
            || !self.real_edge(split, entry)
            || self.prev.get(&entry)?.iter().any(|&q| q != split && self.real_edge(q, entry))
        {
            return None;
        }
        // A for pass establishes the local. Only the following
        // comparison selects the return within that pass.
        let Some(Cue::All(parts)) = p.cue() else { return None };
        let [(_, _, Cue::Enum { choice: Choice::Next(item), .. }),
             (_, _, Cue::Comparison { value: true, .. })] = parts.as_slice() else { return None };
        // The scope request and the exit request can certify the same
        // StorageDead before the per-mark deduplication in svg. Count
        // their identical witness once, never a second retirement.
        let mut same = out.iter().filter(|r| r.node == p.node
            && (r.fact != p.fact || r.domain.witness != p.domain.witness));
        let head = same.next()?;
        if item != "Some" || same.next().is_some()
            || head.arm() != p.arm() || head.cue() != p.cue()
            || !matches!(head.fact(), Fact::Copy { source, to: Destination::Unspecified, .. }
                if source == place)
        {
            return None;
        }
        let MarkWitness::Point(Cut::At(copy)) = head.domain.witness else { return None };
        self.run(entry, copy)?;
        self.run(copy, write)?;
        self.run(write, end)?;
        let test = self.mir.source_info(split).span;
        let use_at = self.mir.source_info(copy).span;
        let store = self.mir.source_info(write).span;
        if [test, use_at, store].iter().any(|s| s.is_dummy() || s.from_expansion()) {
            return None;
        }
        let test_row = self.rows.get(&self.tcx.row_of(test).0)?.0;
        let id = self.mir.source.def_id().as_local()?;
        let mut search = Matches::default();
        search.visit_body(self.tcx.hir_maybe_body_owned_by(id)?);
        let mut written = search.exits.iter().filter(|branch| {
            let ExprKind::If(condition, then, _) = branch.kind else { return false };
            let ExprKind::Block(block, _) = then.kind else { return false };
            let [stmt] = block.stmts else { return false };
            let hir::StmtKind::Semi(ret) = stmt.kind else { return false };
            let ExprKind::Ret(Some(value)) = ret.kind else { return false };
            let line = self.tcx.row_of(ret.span);
            block.expr.is_none() && !ret.span.from_expansion() && !then.span.from_expansion()
                && condition.span.source_equal(test) && test_row < row
                && self.tcx.end_row_of(condition.span) < line
                && self.tcx.row_of(then.span) < line && line < self.tcx.end_row_of(then.span)
                && self.tcx.end_row_of(stmt.span) == line && self.rows.get(&line.0).map(|r| r.0) == Some(row)
                && value.span.contains(use_at) && value.span.contains(store)
        });
        written.next()?;
        written.next().is_none().then(|| Box::new(ReturnOperand {
            test_row, split, entry, copy, write, end,
        }))
    }
}

#[derive(Default)]
struct Matches<'a> {
    binary: Vec<&'a hir::Expr<'a>>,
    questions: Vec<&'a hir::Expr<'a>>,
    branches: Vec<&'a hir::Expr<'a>>,
    conditionals: Vec<&'a hir::Expr<'a>>,
    loops: Vec<&'a hir::Expr<'a>>,
    tests: Vec<&'a hir::Expr<'a>>,
    exits: Vec<&'a hir::Expr<'a>>,
    breaks: Vec<(hir::HirId, &'a hir::Expr<'a>)>,
}

fn ends_with_jump(body: &hir::Expr<'_>) -> bool {
    let ExprKind::Block(block, _) = body.kind else {
        return false;
    };
    let tail = block.expr.or_else(|| match block.stmts.last()?.kind {
        hir::StmtKind::Expr(e) | hir::StmtKind::Semi(e) => Some(e),
        _ => None,
    });
    tail.is_some_and(|e| {
        !e.span.from_expansion() && matches!(e.kind, ExprKind::Break(..) | ExprKind::Ret(..)
            | ExprKind::Continue(..))
    })
}
impl<'a> Visitor<'a> for Matches<'a> {
    fn visit_expr(&mut self, e: &'a hir::Expr<'a>) {
        if matches!(e.kind, ExprKind::Binary(..)) && !e.span.from_expansion() {
            self.binary.push(e);
        }
        if matches!(e.kind, ExprKind::Match(_, _, hir::MatchSource::TryDesugar(_))) {
            self.questions.push(e);
        }
        if matches!(e.kind, ExprKind::Match(_, _, hir::MatchSource::Normal))
            && !e.span.from_expansion()
        {
            self.branches.push(e)
        }
        if matches!(e.kind, ExprKind::Loop(_, _, hir::LoopSource::Loop, _))
            && !e.span.from_expansion()
        {
            self.loops.push(e)
        }
        if let ExprKind::If(test, then, _) = e.kind {
            if !e.span.from_expansion() && !test.span.from_expansion() {
                self.conditionals.push(e);
            }
            let test = match test.kind {
                ExprKind::DropTemps(t) => t,
                _ => test,
            };
            if ends_with_jump(then) && !e.span.from_expansion() && !test.span.from_expansion() {
                self.exits.push(e);
            }
            // A built-in ! can reverse the two targets without ever
            // writing a negated temporary. Name the actual input of
            // SwitchInt. Its value, not the enclosing if's, is tested.
            let test = match test.kind {
                ExprKind::Unary(hir::UnOp::Not, arg) if !test.span.from_expansion() => arg,
                _ => test,
            };
            if !test.span.from_expansion() && !e.span.from_expansion() {
                let mut keep = |part: &'a hir::Expr<'a>| {
                    if matches!(part.kind, ExprKind::MethodCall(..) | ExprKind::Call(..))
                        && !part.span.from_expansion()
                    {
                        self.tests.push(part)
                    }
                };
                match test.kind {
                    ExprKind::Binary(op, a, b) if matches!(op.node, hir::BinOpKind::And | hir::BinOpKind::Or) => {
                        keep(a);
                        keep(b);
                    }
                    _ => keep(test),
                }
            }
        }
        if let ExprKind::Break(target, _) = e.kind {
            if let Ok(id) = target.target_id {
                self.breaks.push((id, e));
            }
        }
        intravisit::walk_expr(self, e);
    }
}

impl Compiler<'_, '_> {
    // The switch for a let-chain is not the decision for the whole
    // if. Its successful successor can still lead into the else arm.
    // Locate the exact pattern tested by this switch inside an HIR
    // conjunction. The row is for display, never for deciding liveness.
    pub(super) fn chain_test_line(&self, split: Location) -> Option<usize> {
        use crate::row_space::RowOf;
        let test = self.mir.source_info(split).span;
        if test.is_dummy() || test.from_expansion() {
            return None;
        }
        let id = self.mir.source.def_id().as_local()?;
        let mut search = Matches::default();
        search.visit_body(self.tcx.hir_maybe_body_owned_by(id)?);
        for expr in search.binary {
            let ExprKind::Binary(op, left, right) = expr.kind else { continue };
            if op.node == hir::BinOpKind::And && [left, right].into_iter().any(|side| {
                matches!(side.kind, ExprKind::Let(binding) if binding.pat.span == test)
            }) {
                return self.rows.get(&self.tcx.row_of(test).0).map(|(line, _)| *line);
            }
        }
        None
    }

    // Two break expressions may share a single scope end on the
    // same brace as the loop backedge. Retain the separate backedge
    // proof. Use "either break" only if both writes to the result
    // slot lead here and no other path can join this suffix.
    pub(super) fn name_shared_breaks(&self, out: &mut [Proven]) {
        let Some(body) = self
            .mir
            .source
            .def_id()
            .as_local()
            .and_then(|id| self.tcx.hir_maybe_body_owned_by(id))
        else {
            return;
        };
        let mut source = None;
        for p in out {
            let Fact::StorageEnd {
                place,
                parameter: false,
                initialized: Some(true),
            } = &p.fact
            else {
                continue;
            };
            let MarkWitness::Point(Cut::At(end)) = p.domain.witness else {
                continue;
            };
            if p.arm.is_some()
                || p.cue.is_some()
                || !p.execution.early_exits.is_empty()
                || p.departure.is_some()
                || p.capture.is_some()
                || p.expansion.is_some()
                || self.uses.storage.iter().all(|&(l, at)| {
                    l != place.id.local
                        || at == end
                        || !self
                            .mir
                            .source_info(at)
                            .span
                            .source_equal(self.mir.source_info(end).span)
                })
            {
                continue;
            }
            let index = source.get_or_insert_with(|| {
                let mut index = Matches::default();
                index.visit_body(body);
                index
            });
            p.execution.break_values = self.shared_breaks(index, end);
        }
    }

    fn shared_breaks(&self, source: &Matches<'_>, end: Location) -> Option<[Location; 2]> {
        let span = self.mir.source_info(end).span;
        if span.from_expansion() || self.tcx.sess.source_map().span_to_snippet(span).ok()? != "}" {
            return None;
        }
        let scope = source.loops.iter().find(|e| e.span.hi() == span.hi())?;
        let mut values = Vec::new();
        for &(_, e) in source
            .breaks
            .iter()
            .filter(|(dest, _)| *dest == scope.hir_id)
        {
            let ExprKind::Break(_, Some(v)) = e.kind else {
                return None;
            };
            if e.span.from_expansion() || v.span.from_expansion() || v.span.is_empty() {
                return None;
            }
            values.push(v.span);
        }
        let &[x, y] = values.as_slice() else {
            return None;
        };
        let assignment = |value: rustc_span::Span| {
            let mut sites = self.reachable.iter().copied().filter(|&q| {
                !self.mir[q.block].is_cleanup
                    && self.mir.source_info(q).span.source_equal(value)
                    && self.assignment(q).is_some()
            });
            let q = sites.next()?;
            (sites.next().is_none() && self.forces_test(q.block, end.block)).then_some(q)
        };
        let a = assignment(x)?;
        let b = assignment(y)?;
        let result = self.assignment(a)?.0.as_local()?;
        if a == b || self.assignment(b)?.0.as_local() != Some(result) {
            return None;
        }
        let mut todo = vec![end];
        let mut seen = BTreeSet::new();
        let mut found = BTreeSet::new();
        while let Some(q) = todo.pop() {
            if q == START_BLOCK.start_location() || !seen.insert(q) {
                return None;
            }
            let mut incoming = 0;
            for &u in self.prev.get(&q)? {
                if !self.real_edge(u, q) || self.mir[u.block].is_cleanup {
                    continue;
                }
                if !self.normal_step(u, q) {
                    return None;
                }
                incoming += 1;
                if u == a || u == b {
                    found.insert(u);
                } else if self.assignment(u).is_some()
                    || !matches!(
                        self.term(u),
                        None | Some(TerminatorKind::Goto { .. } | TerminatorKind::Drop { .. })
                    )
                {
                    return None;
                } else {
                    todo.push(u)
                }
            }
            if incoming == 0 {
                return None;
            }
        }
        (found.len() == 2).then_some([a, b])
    }

    // Do not infer an arm from a closing brace. On failure, rustc
    // can locate cleanup at the end of an if-let's successful block.
    // Compare HIR constructor identities with the MIR discriminant.
    fn selected_pattern(&self, cue: &Cue, pat: &hir::Pat<'_>) -> bool {
        use hir::{PatKind,PatExpr,PatExprKind};
        if let PatKind::Expr(PatExpr { kind: PatExprKind::Lit { lit, negated:false }, .. }) = pat.kind {
            return matches!((&lit.node,cue),
                (rustc_ast::LitKind::Int(value,_),Cue::Pattern{number,otherwise:false,..})
                if value.get().to_string()==*number)
        }
        let Cue::Enum { selected, .. } = cue else { return false };
        self.pattern_constructor(pat) == Some(*selected)
    }

    pub(super) fn pattern_constructor(&self, pat: &hir::Pat<'_>) -> Option<hir::def_id::DefId> {
        use hir::def::{DefKind,Res};
        use hir::{PatKind,PatExpr,PatExprKind};
        let (path, node) = match pat.kind {
            PatKind::TupleStruct(ref q,..) | PatKind::Struct(ref q,..) => (q,pat.hir_id),
            PatKind::Expr(PatExpr { kind: PatExprKind::Path(ref q),hir_id,.. }) => (q,*hir_id),
            _ => return None,
        };
        match self.tcx.typeck(node.owner).qpath_res(path,node) {
            Res::Def(DefKind::Ctor(..), id) => Some(self.tcx.parent(id)),
            Res::Def(DefKind::Variant, id) => Some(id),
            _ => None,
        }
    }

    // A switch may select the sole surviving path of a match. The
    // return value, later calls and scope ends on it can all lie
    // outside the arm. A let-else has no written match arms at all.
    fn in_arm(&self, p: &Proven, edge: Edge, choice: &Cue, source: &Matches<'_>,
              declaration: Option<rustc_span::Span>) -> bool {
        let Some(at) = self.selected_operation(p,edge) else { return false };
        let test = self.mir.source_info(edge.0).span;
        let site = self.mir.source_info(at).span.source_callsite();
        if test.is_dummy() || test.is_empty() || test.from_expansion()
            || site.is_dummy() || site.is_empty() || site.from_expansion() {
            return false;
        }
        source.branches.iter().any(|e| {
            let ExprKind::Match(value, arms, _) = e.kind else { return false };
            e.span.contains(test) && test.contains(value.span)
                && arms.iter().any(|arm| {
                    (arm.pat.span.contains(site) || arm.body.span.source_callsite().contains(site))
                        && declaration.is_none_or(|decl| {
                            arm.pat.span.contains(decl) || arm.body.span.source_callsite().contains(decl)
                        })
                        && self.selected_pattern(choice,arm.pat)
                })
        }) || source.conditionals.iter().any(|e| {
            let ExprKind::If(value, yes, _) = e.kind else { return false };
            let test_expr = match value.kind {
                ExprKind::DropTemps(t) => t,
                _ => value,
            };
            let ExprKind::Let(binding) = test_expr.kind else { return false };
            binding.pat.span.contains(test) && (binding.pat.span.contains(site)
                || yes.span.source_callsite().contains(site))
                && declaration.is_none_or(|decl| {
                    binding.pat.span.contains(decl) || yes.span.source_callsite().contains(decl)
                })
                && self.selected_pattern(choice,binding.pat)
        })
    }

    // A previous ? succeeding can cause the *next* ? to consume
    // its operand. Name the earlier expression, including on the
    // handoff. The second operation need not itself succeed.
    fn subsequent_question(&self, p: &Proven, source: &Matches<'_>) -> Option<()> {
        let Cue::Enum { source: decision, choice: Choice::Continue, .. } = p.cue.as_ref()? else {
            return None;
        };
        let &[prior] = self.definitions.get(&decision.local)?.as_slice() else { return None };
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else { return None };
        let (moved, input) = match p.fact() {
            Fact::Consumed { source, .. } => (at, &source.id),
            Fact::Handoff { delivery } if delivery.read == at && delivery.mode == Pass::Move
                && matches!(delivery.destination, Recipient::Argument { slot: 0, .. }) => {
                let ItemOrigin::Binding { place, mode: Pass::Move } = &delivery.origin
                else { return None };
                let &[write] = delivery.definitions.as_slice() else { return None };
                (write, &place.id)
            }
            _ => return None,
        };
        let (slot, Rvalue::Use(Operand::Move(place))) = self.assignment(moved)? else { return None };
        let next = self.consumer(moved, *slot)?;
        if prior == next || (moved != at && next != at) || PlaceId::new(self.tcx, *place) != *input {
            return None;
        }
        let TerminatorKind::Call { func, args, target: Some(normal), .. } = self.term(next)? else {
            return None;
        };
        let span = self.mir.source_info(next).span;
        let written = span.source_callsite();
        if !self.tcx.is_lang_item(func.const_fn_def()?.0, hir::LangItem::TryTraitBranch)
            || args.len() != 1 || !matches!(args[0].node, Operand::Move(q) if q == *slot)
            || !self.real_edge(next, normal.start_location())
            || !span.is_desugaring(rustc_span::DesugaringKind::QuestionMark)
            || written.is_dummy() || written.from_expansion()
            || self.mir.source_info(prior).span.source_callsite().source_equal(written)
        {
            return None;
        }
        (source.questions.iter().filter(|q|
            q.span.source_callsite().source_equal(written)).count() == 1).then_some(())
    }

    // Keep a complete existing path. Use a local label only where
    // we previously had no conjunction that could reach back to
    // entry. A previous failed prerequisite is never silently lost
    // from a claim about the whole function.
    pub(super) fn name_selected_paths(&self, out: &mut [Proven]) {
        let mut matches = None;
        let index = || {
            let mut v = Matches::default();
            if let Some(body) = self.mir.source.def_id().as_local()
                .and_then(|b| self.tcx.hir_maybe_body_owned_by(b))
            {
                v.visit_body(body);
            }
            v
        };
        let joint = scope_exit::joint_ends(self.mir,out);
        for (i,p) in out.iter_mut().enumerate() {
            if p.arm.is_none() && p.cue.is_none() && p.contrast.is_none() && p.both.is_none()
                && matches!(p.fact, Fact::DirectLimit { .. } | Fact::Reserve { .. }
                    | Fact::Activate { .. } | Fact::Store { .. } | Fact::End { .. }
                    | Fact::Borrow { .. } | Fact::Handoff { .. } | Fact::Caption { .. }
                    | Fact::Consumed { .. } | Fact::Move { .. })
            {
                p.cue = self.lazy_arm(p,matches.get_or_insert_with(index));
                if matches!(p.cue,Some(Cue::Frontier{label:Some(ArmLabel::Inner{..}),..}))
                    && self.joined_payload(p).is_some()
                {
                    p.execution.joined_payload=true;
                    p.evidence.push_str("; the only exit is a goto to the matching aggregate, with the moved temporary intact");
                }
                if p.cue.is_none() && matches!(p.fact, Fact::Consumed { .. }|Fact::Move{..}) {
                    if let MarkWitness::Point(Cut::At(at))=p.domain.witness {
                        p.cue=self.path_union(at).filter(|cue|
                            matches!(cue, Cue::Frontier{label:Some(ArmLabel::Wildcard),..}));
                    }
                }
            }
            let Some(edge) = p.arm else { continue };
            if matches!(p.fact, Fact::Copy { to:Destination::Unspecified, .. })
                && matches!(p.cue,Some(Cue::All(..))) {
                p.execution.lazy_rhs=self.lazy_rhs(p,edge,matches.get_or_insert_with(index));
            }
            let choice = match p.cue.as_ref() {
                Some(Cue::All(terms)) => terms.last().map(|(_,_,last)| last),
                direct => direct,
            };
            if let Some(c @ (Cue::Pattern { otherwise: false, .. }
                    | Cue::Enum { choice: Choice::Variant(_), .. })) = choice {
                let arms = matches.get_or_insert_with(index);
                p.execution.in_arm = self.in_arm(p, edge, c, arms, None);
                // A variant test may also guard a later return outside
                // its arm. Share that heading for a local scope end only
                // if this declaration and endpoint belong to the same arm.
                if let Fact::StorageEnd { place, parameter: false, .. }
                    | Fact::Drop { place, scope_resource: Some(_), .. }
                    | Fact::NoPayload { place, .. } = p.fact()
                {
                    let local = place.id.local;
                    let decl = &self.mir.local_decls[local];
                    let span = decl.source_info.span;
                    if place.id.projection.is_empty() && decl.is_user_variable()
                        && !span.is_dummy() && !span.is_empty() && !span.from_expansion()
                        && self.in_arm(p, edge, c, arms, Some(span))
                    {
                        p.execution.arm_local_exit = Some(local);
                    }
                }
            }
            let route = matches!(p.cue, Some(Cue::Route { .. }));
            if p.contrast.is_some() || p.both.is_some() {
                continue;
            }
            // A second bound tested after a failed bound on the
            // same local can read as an impossible interval. Name
            // the written exit branch. Keep both tests in the proof
            // and never use their literal values to prune the CFG.
            let retested = matches!(p.cue.as_ref(),Some(Cue::All(terms))
                if matches!(terms.as_slice(), [..,(_,_,Cue::Comparison{
                    condition:Some((a, "<" | "<=" | ">" | ">=",_)),value:false,..}),
                    (_,_,Cue::Comparison{condition:Some((b, "<" | "<=" | ">" | ">=",_)),value:true,..})]
                    if a.id==b.id));
            let name_branch = retested || matches!(
                p.cue,
                Some(Cue::All(..) | Cue::Comparison { written: None, .. })
            ) && matches!(
                templates::prefix(p).as_deref(),
                Some(
                    "On this path, "
                        | "When the comparison is true, "
                        | "On each pass where the comparison is true, "
                )
            );
            if p.cue.is_some() && !route && !name_branch
                && (!matches!(p.cue, Some(Cue::Enum { choice: Choice::Continue, .. }))
                    || self.subsequent_question(p, matches.get_or_insert_with(index)).is_none())
            {
                continue;
            }
            let Some(at) = self.selected_operation(p, edge) else {
                continue;
            };
            if !self.forces_test(edge.1.block, at.block) {
                continue;
            }
            if name_branch && matches!(p.fact(), Fact::Consumed { .. })
                && self.after_exit_test(p, edge, at, matches.get_or_insert_with(index)).is_some()
            {
                p.execution.pass_heading = Some(PassHeading::AfterExitTest);
                let (a, b) = templates::render(p);
                if [a, b].iter().all(|s| s.split_whitespace().count() <= 25) {
                    p.evidence.push_str(" | false comparison edge moves the operand into the call, true edge exits");
                    continue;
                }
                p.execution.pass_heading = None;
            }
            // A written exit still takes priority, but never split
            // a common end into two evaluations of the same test.
            // Apply this to both an old and a newly recovered chain.
            let local=|index:&Matches<'_>, prior:Option<&Cue>| {
                self.exit_condition(edge,index,prior).or_else(||{
                    if joint.contains(&i) {return None}
                    self.evaluated(edge,index,prior?)
                })
            };
            let label = (p.cue.is_none())
                .then(|| self.pass_condition(edge))
                .flatten()
                .or_else(|| {
                    let arms = matches.get_or_insert_with(index);
                    if self.mir.source_info(edge.0).span.from_expansion() {
                        return self.question_condition(edge, arms, p.cue.as_ref());
                    }
                    if name_branch {
                        return local(arms,p.cue.as_ref())
                    }
                    if route {
                        if self.match_selection(p,at).is_some() {
                            if let Some(selected @ Cue::SourceArm{inside:true,..}) =
                                self.arm_condition(edge,at,arms) {
                                return Some(selected);
                            }
                        }
                        return self
                            .call_condition(edge, arms, p.cue.as_ref())
                            .or_else(|| self.exit_condition(edge, arms, p.cue.as_ref()));
                    }
                    self.arm_condition(edge, at, arms)
                        .or_else(|| self.loop_condition(edge, arms))
                        .or_else(|| self.call_condition(edge, arms, None))
                        .or_else(|| self.exit_condition(edge, arms, None))
                });
            let Some(label) = label else { continue };
            // A successful lazy operand and a failed one can share
            // exactly the same end. Extending just one caption would
            // split the pair if the other conjunction is too long.
            // Keep the stronger joint claim in that case. The final
            // merge must still prove both occurrences on one mark.
            if joint.contains(&i) && matches.as_ref().is_some_and(|source| {
                let site=self.mir.source_info(edge.0).span;
                source.binary.iter().any(|e| matches!(e.kind,
                    ExprKind::Binary(op,a,b) if matches!(op.node,hir::BinOpKind::And|hir::BinOpKind::Or)
                    && [a,b].iter().any(|arg|arg.span.source_equal(site) &&
                        matches!(arg.kind,ExprKind::Call(..)|ExprKind::MethodCall(..)))))
            }) {
                continue;
            }
            let old = p.cue.replace(label);
            // The full conjunction can exceed the length cap on a
            // heading. Retain that proof and name the exact branch.
            if matches!(p.cue, Some(Cue::All(..)))
                && templates::prefix(p).as_deref() == Some("On this path, ")
            {
                if let Some(local) = matches
                    .as_ref()
                    .and_then(|index| local(index,p.cue.as_ref()))
                {
                    p.cue = Some(local);
                } else {
                    p.cue = old;
                    continue;
                }
            }
            let (a, b) = templates::render(p);
            if [a, b].iter().any(|s| s.split_whitespace().count() > 25) {
                p.cue = old
            }
        }
    }

    // Keep the whole conjunction for replay and for the matching
    // destination record. Qualify the move by its own comparison only
    // if that false edge feeds the call and the opposite edge exits.
    fn after_exit_test(
        &self,
        p: &Proven,
        (split, leg): Edge,
        at: Location,
        index: &Matches<'_>,
    ) -> Option<()> {
        let Fact::Consumed {
            source,
            recipient: None,
            resource: true,
            replaced: false,
            macro_name: None,
            expansion_input: None,
            ..
        } = p.fact()
        else {
            return None;
        };
        let Cue::All(terms) = p.cue()? else {
            return None;
        };
        let (
            from,
            to,
            Cue::Comparison {
                value: false,
                written: Some(test),
                slice: None,
                ..
            },
        ) = terms.last()?
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(site)) = p.domain.witness else {
            return None;
        };
        if site != at
            || at.block != leg.block
            || leg != leg.block.start_location()
            || *from != format!("{split:?}")
            || *to != format!("{leg:?}")
            || p.capture.is_some()
            || p.expansion.is_some()
            || p.execution.poll.is_some()
            || !source.id.projection.is_empty()
            || self.mir.source_info(at).span.from_expansion()
        {
            return None;
        }
        // Re-evaluate the Boolean switch and require the source form
        // to identify just one written comparison in this body.
        let TerminatorKind::SwitchInt { targets, .. } = self.term(split)? else {
            return None;
        };
        let jump = targets.target_for_value(1).start_location();
        if targets.target_for_value(0) != leg.block || jump == leg || !self.real_edge(split, leg) {
            return None;
        }
        let Cue::ExitBranch {
            branch, written, ..
        } = self.exit_condition((split, jump), index, None)?
        else {
            return None;
        };
        self.check_exit_branch((split, jump), branch, &written, jump)?;
        let span = self.mir.source_info(split).span;
        let expr = index.binary.iter().find(|e| e.span.source_equal(span))?;
        if written != *test || self.distinguish(expr, &index.binary, test)?.is_some() {
            return None;
        }
        // A later call or another use of the same name cannot identify
        // this occurrence. Require a fresh operand for the very next call.
        let (slot, Rvalue::Use(Operand::Move(src))) = self.assignment(at)? else {
            return None;
        };
        let local = slot.as_local()?;
        let call = self.mir.terminator_loc(at.block);
        let TerminatorKind::Call { args, .. } = self.term(call)? else {
            return None;
        };
        (PlaceId::new(self.tcx, *src) == source.id
            && at.statement_index + 1 == call.statement_index
            && self.definitions.get(&local)?.as_slice() == [at]
            && !self.exposed.contains(&local)
            && args
                .iter()
                .filter(|arg| matches!(arg.node, Operand::Move(v) if v == *slot))
                .count()
                == 1)
            .then_some(())
    }

    // Select a particular evaluation, not an expression that
    // might have been skipped. Keep its prerequisites for replay.
    fn evaluated(&self, edge: Edge, index:&Matches<'_>, chain:&Cue) -> Option<Cue> {
        let Cue::All(terms) = chain else { return None };
        let span = self.mir.source_info(edge.0).span;
        let (text,sites) = match &terms.last()?.2 {
            Cue::Comparison { written:Some(text), .. } => (&**text, &index.binary),
            Cue::CallTest { written, value:false, .. } if index.exits.iter().any(|e|
                matches!(e.kind,ExprKind::If(test,..) if test.span.source_equal(span))) =>
                (&**written, &index.tests),
            _ => return None,
        };
        if text.split_whitespace().count()>4 {return None}
        let mut found = sites.iter().filter(|e| e.span.source_equal(span));
        let expr = found.next()?;
        if found.next().is_some() || self.tcx.sess.source_map().span_to_snippet(span).ok()?!=text {
            return None
        }
        if matches!(expr.kind,ExprKind::Binary(..)) && !index.binary.iter().any(|e|
            matches!(e.kind,ExprKind::Binary(op,_,r) if
                matches!(op.node,hir::BinOpKind::And | hir::BinOpKind::Or) &&
                r.hir_id == expr.hir_id)) {return None}
        let line=self.distinguish(expr,sites,text)?;
        if line.is_some() && matches!(terms.as_slice(),[..,(_,_,Cue::Boolean{..}),_]) {return None}
        Some(Cue::Evaluated { expression:expr.hir_id.local_id.as_u32(), line, chain:Box::new(chain.clone()) })
    }

    // Printed line numbers belong to the panel, which can omit
    // hidden lines. Two lookalikes on one row remain ambiguous.
    fn distinguish(&self,site:&hir::Expr<'_>,sites:&[&hir::Expr<'_>],text:&str)->Option<Option<usize>>{
        use crate::row_space::RowOf;
        let span=site.span.source_callsite();
        let mut line=None;
        for other in sites {
            if other.hir_id==site.hir_id { continue }
            let at=other.span.source_callsite();
            if self.tcx.sess.source_map().span_to_snippet(at).ok()?==text {
                if self.tcx.row_of(at)==self.tcx.row_of(span) {return None}
                line=Some(self.rows.get(&self.tcx.row_of(span).0)?.0);
            }
        }
        Some(line)
    }

    // The full conjunction can be unavailable when alternative
    // routes converge before a ?. Name a local outcome only if it
    // *forces* this operation once execution reaches the expression.
    // The type and the arm come from the ControlFlow discriminant.
    fn question_condition(
        &self,
        edge: Edge,
        arms: &Matches<'_>,
        prior: Option<&Cue>,
    ) -> Option<Cue> {
        let Cue::Enum { source, choice, .. } = self.cue(edge.0, edge.1)? else { return None };
        let success = match choice {
            Choice::Continue => true,
            Choice::Residual => false,
            _ => return None,
        };
        let &[call] = self.definitions.get(&source.local)?.as_slice() else { return None };
        let span = self.mir.source_info(call).span.source_callsite();
        if span.is_dummy() || span.from_expansion() || !source.projection.is_empty() {
            return None;
        }
        let mut sites = arms.questions.iter().filter(|e| e.span.source_callsite().source_equal(span));
        let site = sites.next()?;
        if sites.next().is_some() { return None }
        let text = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        if text.len()>42 || !text.ends_with('?') || text.split_whitespace().count()>4
            || !text.chars().all(|c| c.is_alphanumeric() || "_?*().:&<> ,\"".contains(c)) {
            return None;
        }
        let line = self.distinguish(site,&arms.questions,&text)?;
        Some(Cue::Question {
            expression: site.hir_id.local_id.as_u32(),
            call, written: text, line, success, prior: prior.cloned().map(Box::new),
        })
    }

    // A call used directly as an if test can have a compiler
    // temporary as its only MIR name. The source spelling is useful
    // only if the *whole* condition is this exact invocation.
    pub(super) fn tested_call(&self, edge: Edge) -> Option<Cue> {
        let owner = self.mir.source.def_id().as_local()?;
        let mut source = Matches::default();
        source.visit_body(self.tcx.hir_maybe_body_owned_by(owner)?);
        self.call_test(edge, &source)
    }

    fn call_test(&self, (split, leg): Edge, source: &Matches<'_>) -> Option<Cue> {
        let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
            return None;
        };
        let local = discr.place()?.as_local()?;
        let &[call] = self.definitions.get(&local)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Call {
            destination,
            func,
            call_source: CallSource::Normal,
            target: Some(target),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let ty = &self.mir.local_decls[local];
        let span = self.mir.source_info(call).span;
        if ty.is_user_variable()
            || !ty.ty.is_bool()
            || self.exposed.contains(&local)
            || destination.as_local() != Some(local)
            || target.start_location() != split
            || self.straight(call, split) != Some(1)
            || targets.target_for_value(0) == targets.target_for_value(1)
            || !self.real_edge(split, leg)
            || span.is_dummy()
            || span.from_expansion()
            || !span.source_equal(self.mir.source_info(split).span)
        {
            return None;
        }
        let mut ifs = source.tests.iter().filter(|e| e.span.source_equal(span));
        let test = ifs.next()?;
        if ifs.next().is_some() {
            return None;
        }
        let typeck = self.tcx.typeck(test.hir_id.owner);
        let called = typeck.type_dependent_def_id(test.hir_id).or_else(|| {
            let ExprKind::Call(f, _) = test.kind else {
                return None;
            };
            let ty::FnDef(id, _) = typeck.expr_ty(f).kind() else {
                return None;
            };
            Some(*id)
        })?;
        if called != func.const_fn_def()?.0 {
            return None;
        }
        let written = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        let quoted = match test.kind {
            ExprKind::MethodCall(_, _, [arg], _)
                if written.contains('\'') && !arg.span.from_expansion() =>
            {
                let ExprKind::Lit(lit) = arg.kind else {
                    return None;
                };
                let rustc_ast::LitKind::Char(ch) = lit.node else {
                    return None;
                };
                let TerminatorKind::Call { args, .. } = self.term(call)? else {
                    return None;
                };
                let [_, arg] = &args[..] else { return None };
                let scalar = arg.node.constant()?;
                // Accept literal punctuation too. The complete token,
                // source character and lowered scalar must agree.
                if !(ch.is_alphanumeric() || ch.is_ascii_punctuation())
                    || matches!(ch, '\'' | '"' | '\\' | '&' | '<' | '>')
                    || scalar.const_.ty() != self.tcx.types.char
                    || scalar.const_.try_to_scalar_int()?.to_bits_unchecked()
                        != u128::from(ch as u32)
                {
                    return None;
                }
                Some(ch)
            }
            _ => None,
        };
        // A qualified name can be part of the actual test. Allow
        // separators only in the HIR callee path, never an argument,
        // type annotation or expansion. Keep quoting the whole test.
        let check = if let Some(ch) = quoted {
            written.strip_suffix(&format!("('{ch}')"))?.to_owned()
        } else if written.contains(':') {
            let ExprKind::Call(f, _) = test.kind else {
                return None;
            };
            if !matches!(f.kind, ExprKind::Path(_)) || f.span.from_expansion() {
                return None;
            }
            let path = self.tcx.sess.source_map().span_to_snippet(f.span).ok()?;
            let tail = written.strip_prefix(&path)?;
            if !tail.starts_with('(') || tail.contains(':') {
                return None;
            }
            written.replace("::", "")
        } else {
            written.clone()
        };
        if written.len() > 45
            || written.contains("..")
            || !check
                .chars()
                .all(|c| c.is_alphanumeric() || "._()".contains(c))
        {
            return None;
        }
        Some(Cue::CallTest {
            expression: test.hir_id.local_id.as_u32(),
            call,
            written,
            value: targets.target_for_value(1) == leg.block,
        })
    }

    fn call_condition(&self, last: Edge, source: &Matches<'_>, route: Option<&Cue>) -> Option<Cue> {
        if source.tests.is_empty() {
            return None;
        }
        let mut path = self.prerequisites(last.0)?;
        path.push(last);
        let mut terms = Vec::new();
        for (from, to) in path {
            let cue = self
                .cue(from, to)
                .or_else(|| self.call_test((from, to), source))?;
            if matches!(&cue,Cue::Enum { choice:Choice::Next(v),.. } if v=="Some")
                && terms.is_empty() && self.checked_next((from,to),true).is_some() {
                terms.push((format!("{from:?}"),format!("{to:?}"),cue));
                continue;
            }
            if !matches!(
                cue,
                Cue::Boolean { .. }
                    | Cue::Comparison {
                        written: Some(_),
                        ..
                    }
                    | Cue::CallTest { .. }
                    | Cue::Pattern {
                        otherwise: false,
                        ..
                    }
                    | Cue::Enum {
                        choice: Choice::Variant(_),
                        ..
                    }
            ) {
                return None;
            }
            terms.push((format!("{from:?}"), format!("{to:?}"), cue));
        }
        if !terms
            .iter()
            .any(|(_, _, c)| matches!(c, Cue::CallTest { .. }))
        {
            return None;
        }
        if let Some(Cue::Route { choices }) = route {
            if !choices
                .iter()
                .map(|(x, y)| (x, y))
                .eq(terms.iter().map(|(x, y, _)| (x, y)))
            {
                return None;
            }
        }
        if terms.len() == 1 {
            return Some(terms.pop()?.2);
        }
        // A jump selected by just one written call has a more
        // specific location than a general iteration condition.
        // Keep the full chain as well as the name of the branch.
        if matches!(terms.as_slice(), [(_,_,Cue::Enum { choice:Choice::Next(_), .. }),
            (_,_,Cue::CallTest { .. })]) {
            if let Some(label)=self.exit_condition(last,source,route) {
                return Some(label);
            }
        }
        if let [(_, _, first @ Cue::CallTest { .. }), (_, _, Cue::Enum {
            choice: Choice::Variant(_), subjects, ..
        })] = terms.as_mut_slice() {
            *subjects = self.separate_subjects(first, last.0).map(Box::new);
        }
        Some(Cue::All(terms))
    }

    // A method's Boolean result and an enum switch can both qualify
    // one operation. Follow the actual receiver and discriminant back
    // to distinct named places. A named pointer, a projection through
    // user code or a handle with several definitions cannot qualify.
    pub(super) fn separate_subjects(&self, first: &Cue, test: Location) -> Option<(Named, Named)> {
        let &Cue::CallTest { expression, call, .. } = first else { return None };
        let owner = self.mir.source.def_id().as_local()?;
        let hir::Node::Expr(expr) = self.tcx.hir_owner_nodes(self.tcx.local_def_id_to_hir_id(owner).owner)
            .nodes.get(hir::ItemLocalId::from_u32(expression))?.node else { return None };
        let ExprKind::MethodCall(_, recv, _, _) = expr.kind else { return None };
        let ExprKind::Path(ref path) = recv.kind else { return None };
        let hir::def::Res::Local(id) = self.tcx.typeck(owner).qpath_res(path, recv.hir_id) else {
            return None;
        };
        let TerminatorKind::Call { args, .. } = self.term(call)? else { return None };
        let shared = |temp, at| {
            let &[issue] = self.definitions.get(&temp)?.as_slice() else { return None };
            let (dest, Rvalue::Ref(_, BorrowKind::Shared, from)) = self.assignment(issue)? else {
                return None;
            };
            if dest.as_local()? != temp || self.mir.local_decls[temp].is_user_variable()
                || self.exposed.contains(&temp) || self.mir.source_info(issue).span.from_expansion()
            {
                return None;
            }
            self.straight(issue, at)?;
            Some((from.as_local()?, issue))
        };
        let (receiver, issue) = shared(args.first()?.node.place()?.as_local()?, call)?;
        let decl = self.mir.local_decls[receiver].source_info.span;
        if recv.span.from_expansion() || decl.from_expansion() || !decl.contains(self.tcx.hir_span(id))
            || !self.mir.source_info(issue).span.source_equal(recv.span)
        {
            return None;
        }
        let TerminatorKind::SwitchInt { discr, .. } = self.term(test)? else { return None };
        let &[def] = self.definitions.get(&discr.place()?.as_local()?)?.as_slice() else { return None };
        let (slot, Rvalue::Discriminant(source)) = self.assignment(def)? else { return None };
        if *slot != discr.place()? || self.mir.source_info(def).span.from_expansion() {
            return None;
        }
        self.straight(def, test)?;
        let target = match &source.projection[..] {
            [] => source.local,
            [ProjectionElem::Deref] => shared(source.local, def)?.0,
            _ => return None,
        };
        if receiver == target || !self.mir.local_decls[target].is_user_variable()
            || self.mir.local_decls[target].source_info.span.from_expansion()
        {
            return None;
        }
        let before = self.named(Place::from(receiver))?;
        let after = self.named(Place::from(target))?;
        if before.name == after.name || self.tcx.sess.source_map().span_to_snippet(recv.span).ok()? != before.name {
            return None;
        }
        Some((before, after))
    }

    pub(super) fn check_call_test(
        &self,
        split: Location,
        call: Location,
        expression: u32,
        written: &str,
    ) -> Option<()> {
        let TerminatorKind::SwitchInt { discr, .. } = self.term(split)? else {
            return None;
        };
        let tested = discr.place()?;
        let local = tested.as_local()?;
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(block),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if tested != *destination
            || block.start_location() != split
            || self.prev.get(&split)?.as_slice() != [call]
            || !tested.ty(self.mir, self.tcx).ty.is_bool()
            || self.exposed.contains(&local)
            || self.definitions.get(&local)?.as_slice() != [call]
        {
            return None;
        }
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        let hir::Node::Expr(e) = self
            .tcx
            .hir_owner_nodes(owner)
            .nodes
            .get(hir::ItemLocalId::from_u32(expression))?
            .node
        else {
            return None;
        };
        let typeck = self.tcx.typeck(e.hir_id.owner);
        let actual = func.const_fn_def()?.0;
        if !matches!(
            self.term(call)?,
            TerminatorKind::Call {
                call_source: CallSource::Normal,
                ..
            }
        ) || !matches!(e.kind, ExprKind::MethodCall(..) | ExprKind::Call(..))
            || !(typeck.type_dependent_def_id(e.hir_id) == Some(actual)
                || matches!(e.kind, ExprKind::Call(f, _) if matches!(typeck.expr_ty(f).kind(),ty::FnDef(id,_) if *id==actual)))
        {
            return None;
        }
        let mut parents = self.tcx.hir_parent_iter(e.hir_id);
        let mut id = e.hir_id;
        let (mut parent, mut node) = parents.next()?;
        if let hir::Node::Expr(hir::Expr {
            kind: ExprKind::Unary(hir::UnOp::Not, arg), span, ..
        }) = node {
            if arg.hir_id != id || span.from_expansion()
                || typeck.type_dependent_def_id(parent).is_some()
                || !typeck.expr_ty(arg).is_bool()
            {
                return None;
            }
            id = parent;
            (parent, node) = parents.next()?;
        }
        if let hir::Node::Expr(hir::Expr { kind: ExprKind::Binary(op, left, right), span, .. }) = node {
            // A direct operand of a short-circuit test has its own
            // switch. Only claim the value of this invocation, and
            // retain the earlier selected edges in the proof.
            if span.from_expansion()
                || !matches!(op.node, hir::BinOpKind::And | hir::BinOpKind::Or)
                || (id != left.hir_id && id != right.hir_id)
                || !typeck.expr_ty(left).is_bool() || !typeck.expr_ty(right).is_bool()
            {
                return None;
            }
            id = parent;
            (parent, node) = parents.next()?;
        }
        if matches!(node,hir::Node::Expr(p) if matches!(p.kind,ExprKind::DropTemps(_))) {
            id = parent;
            (parent, node) = parents.next()?;
        }
        let hir::Node::Expr(p) = node else {
            return None;
        };
        let ExprKind::If(test, ..) = p.kind else {
            return None;
        };
        if test.hir_id != id
            || p.hir_id != parent
            || e.span.from_expansion()
            || p.span.from_expansion()
            || !self.mir.source_info(call).span.source_equal(e.span)
            || !self.mir.source_info(split).span.source_equal(e.span)
            || self.tcx.sess.source_map().span_to_snippet(e.span).ok()? != written
        {
            return None;
        }
        Some(())
    }

    // Give a name to the *local* branch. A conjunction reaching all
    // the way to entry might need a disjunction, or several previous
    // iterations. The branch itself must end in a transfer of control
    // and lead to this very occurrence. Never do this for the other
    // side of the same test.
    fn exit_condition(&self, edge: Edge, source: &Matches<'_>, chain: Option<&Cue>) -> Option<Cue> {
        let span = self.mir.source_info(edge.0).span;
        let mut candidates = source.exits.iter().filter(
            |expr| matches!(expr.kind,ExprKind::If(test,..) if test.span.source_equal(span)),
        );
        let selected = candidates.next()?;
        if candidates.next().is_some() || span.is_dummy() || span.is_empty() {
            return None;
        }
        let condition = self
            .single_cue(edge.0, edge.1)
            .or_else(|| self.call_test(edge, source))?;
        if !matches!(
            condition,
            Cue::Boolean { value: true, .. }
                | Cue::Comparison { value: true, .. }
                | Cue::CallTest { value: true, .. }
        ) {
            return None;
        }
        let written = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        if written.len() > 52
            || written.split_whitespace().count() > 6
            || written.contains("..")
            || !written
                .chars()
                .all(|c| c.is_alphanumeric() || "._: \"()&<>!=-*+".contains(c)
                    || c=='\'' && matches!(&condition,Cue::CallTest{written:q,..} if *q==written))
        {
            return None;
        }
        Some(Cue::ExitBranch {
            branch: selected.hir_id.local_id.as_u32(),
            written,
            condition: Box::new(condition),
            chain: chain.cloned().map(Box::new),
        })
    }

    pub(super) fn check_exit_branch(
        &self,
        (split, leg): Edge,
        branch: u32,
        written: &str,
        operation: Location,
    ) -> Option<()> {
        let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
            return None;
        };
        let local = discr.place()?.as_local()?;
        if !self.mir.local_decls[local].ty.is_bool()
            || !self.real_edge(split, leg)
            || targets.target_for_value(1).start_location() != leg
            || targets.target_for_value(0) == leg.block
            || !self.forces_test(leg.block, operation.block)
        {
            return None;
        }
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        let hir::Node::Expr(e) = self
            .tcx
            .hir_owner_nodes(owner)
            .nodes
            .get(hir::ItemLocalId::from_u32(branch))?
            .node
        else {
            return None;
        };
        let ExprKind::If(test, then, _) = e.kind else {
            return None;
        };
        let expr = match test.kind {
            ExprKind::DropTemps(t) => t,
            _ => test,
        };
        let span = self.mir.source_info(split).span;
        if span.is_dummy()
            || span.from_expansion()
            || expr.span.from_expansion()
            || !expr.span.source_equal(span)
            || !ends_with_jump(then)
            || self.tcx.sess.source_map().span_to_snippet(expr.span).ok()? != written
        {
            return None;
        }
        if let ExprKind::Path(..) = expr.kind {
            let source = if let Some(named) = self.named(Place::from(local)) {
                named
            } else {
                let &[definition] = self.definitions.get(&local)?.as_slice() else {
                    return None;
                };
                let (slot, Rvalue::Use(Operand::Copy(source))) = self.assignment(definition)?
                else {
                    return None;
                };
                if slot.as_local() != Some(local)
                    || self.straight(definition, split) != Some(1)
                    || self.exposed.contains(&local)
                    || !self.mir.source_info(definition).span.source_equal(span)
                {
                    return None;
                }
                self.named(*source)?
            };
            if source.name != written {
                return None;
            }
        } else {
            let &[def] = self.definitions.get(&local)?.as_slice() else {
                return None;
            };
            if self.exposed.contains(&local)
                || self.straight(def, split) != Some(1)
                || !self.mir.source_info(def).span.source_equal(expr.span)
                || !matches!(
                    expr.kind,
                    ExprKind::Binary(..) | ExprKind::MethodCall(..) | ExprKind::Call(..)
                )
            {
                return None;
            }
        }
        Some(())
    }

    /// A guarded or-pattern can run one written operation for
    /// several alternatives. The real guard entry carries the HIR
    /// pattern span even when the switch tests a lowered comparison.
    pub(super) fn guard_alternative(&self, (test, entry): Edge, at: Location) -> Option<usize> {
        if !self.real_edge(test, entry)
            || !matches!(self.term(test), Some(TerminatorKind::SwitchInt { .. }))
            || !matches!(self.term(entry), Some(TerminatorKind::FalseEdge { .. }))
            || self.run(entry, at).is_none()
        {
            return None;
        }
        let pattern = self.mir.source_info(entry).span;
        let op = self.mir.source_info(at).span;
        if [pattern, op]
            .iter()
            .any(|s| s.is_dummy() || s.is_empty() || s.from_expansion())
        {
            return None;
        }
        let body = self
            .tcx
            .hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?;
        let mut index = Matches::default();
        index.visit_body(body);
        let mut found = None;
        for e in index.branches {
            let ExprKind::Match(_, arms, hir::MatchSource::Normal) = e.kind else {
                continue;
            };
            for arm in arms {
                let Some(guard) = arm.guard else { continue };
                let hir::PatKind::Or(parts) = arm.pat.kind else {
                    continue;
                };
                if !guard.span.contains(op)
                    || guard.span.from_expansion()
                    || !arm.pat.span.contains(pattern)
                    || arm.pat.span.from_expansion()
                    || parts.len() < 2
                    || parts.iter().any(|p| p.span.from_expansion() || p.span.is_dummy())
                    || parts.windows(2).any(|s| s[0].span.hi() > s[1].span.lo())
                {
                    continue;
                }
                for (i, p) in parts.iter().enumerate() {
                    if p.span.source_equal(pattern) {
                        if found.is_some() {
                            return None;
                        }
                        found = Some(i + 1);
                    }
                }
            }
        }
        found
    }

    fn arm_condition(
        &self,
        (test, entry): Edge,
        operation: Location,
        matches: &Matches<'_>,
    ) -> Option<Cue> {
        let split = self.mir.source_info(test).span;
        if split.is_dummy() || split.from_expansion() || split.is_empty() {
            return None;
        }
        for anchor in [entry, operation] {
            // A nested expansion (e.g. formatting) can use a span in
            // the macro definition. Require its entire invocation to
            // be inside one written arm, with a real MIR entry.
            let here = self.mir.source_info(anchor).span.source_callsite();
            if here.is_dummy() || here.from_expansion() || here.is_empty() {
                continue;
            }
            let mut chosen = None;
            for &expr in &matches.branches {
                let ExprKind::Match(scrutinee, arms, _) = expr.kind else {
                    continue;
                };
                if !expr.span.contains(split)
                    || !split.overlaps(scrutinee.span)
                    || split.hi() > arms.first()?.pat.span.lo()
                {
                    continue;
                }
                for (index, a) in arms.iter().enumerate() {
                    let body = a.body.span.source_callsite();
                    if a.guard.is_some()
                        || a.pat.span.from_expansion()
                        || !expr.span.contains(body)
                        || !(body.contains(here) || a.pat.span.contains(here))
                    {
                        continue;
                    }
                    if chosen.is_some() {
                        return None;
                    }
                    let label = self.leg_name(hir::Node::Expr(expr), index)?;
                    if !label.starts_with("the ") || !label.ends_with(" arm") {
                        return None;
                    }
                    // The first operation on this leg can be inside
                    // the arm even when the event being described is
                    // beyond the entire match (e.g. the other arms
                    // returned). Claim a location only for this event.
                    let actual = self.mir.source_info(operation).span.source_callsite();
                    let inside = !actual.is_dummy() && !actual.is_empty()
                        && (body.contains(actual) || a.pat.span.contains(actual));
                    chosen = Some(Cue::SourceArm {
                        inside,
                        label,
                        branch: expr.hir_id.local_id.as_u32(),
                        arm: index,
                        anchor,
                    });
                }
            }
            if chosen.is_some() {
                return chosen;
            }
        }
        None
    }

    // A plain loop can have a conditional entry and an exit with a
    // value. Its head, rather than a return or an outer condition, is
    // the point from which to establish a fact about each iteration.
    fn loop_condition(&self, edge: Edge, source: &Matches<'_>) -> Option<Cue> {
        if source.loops.is_empty() {
            return None;
        }
        let condition = self
            .cue(edge.0, edge.1)
            .or_else(|| self.call_test(edge, source))?;
        if !matches!(
            condition,
            Cue::Comparison {
                written: Some(_),
                ..
            } | Cue::Boolean { .. }
                | Cue::CallTest { .. }
        ) {
            return None;
        }
        let site = self.mir.source_info(edge.0).span;
        let scope = source
            .loops
            .iter()
            .filter(|e| e.span.contains(site))
            .min_by_key(|e| e.span.hi() - e.span.lo())?;
        let dom = self.mir.basic_blocks.dominators();
        for (bb, data) in self.mir.basic_blocks.iter_enumerated() {
            let header = bb.start_location();
            if !matches!(data.terminator().kind, TerminatorKind::FalseUnwind { .. })
                || !scope.span.source_equal(data.terminator().source_info.span)
                || !self.reachable.contains(&header)
                || !dom.dominates(bb, edge.0.block)
                || !self
                    .prev
                    .get(&header)?
                    .iter()
                    .any(|&p| self.real_edge(p, header) && dom.dominates(bb, p.block))
                || !self.forces_test(bb, edge.0.block)
            {
                continue;
            }
            return Some(Cue::LoopPass {
                header,
                branch: scope.hir_id.local_id.as_u32(),
                condition: Box::new(condition),
            });
        }
        None
    }

    pub(super) fn check_loop_pass(
        &self,
        (split, leg): Edge,
        head: Location,
        branch: u32,
        operation: Location,
    ) -> Option<()> {
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        let node = self
            .tcx
            .hir_owner_nodes(owner)
            .nodes
            .get(hir::ItemLocalId::from_u32(branch))?
            .node;
        let hir::Node::Expr(e) = node else {
            return None;
        };
        let ExprKind::Loop(block, _, hir::LoopSource::Loop, _) = e.kind else {
            return None;
        };
        if head.statement_index != 0
            || !block.span.contains(self.mir.source_info(split).span)
            || !e
                .span
                .source_equal(self.mir[head.block].terminator().source_info.span)
            || !self.setup_dominates(head, split)
            || !self.forces_test(head.block, split.block)
            || !self.forces_test(leg.block, operation.block)
        {
            return None;
        }
        Some(())
    }

    pub(super) fn pass_condition(&self, edge: Edge) -> Option<Cue> {
        let last = self.cue(edge.0, edge.1)?;
        let ((test, arrival), item, condition) = match last {
            Cue::Enum {
                choice: Choice::Next(v),
                ..
            } => (edge, v == "Some", None),
            Cue::Comparison {
                written: Some(_), ..
            }
            | Cue::Boolean { .. } => {
                let head = self.branch(edge.0)?;
                if !self.forces_test(head.1.block, edge.0.block) { return None }
                match self.single_cue(head.0,head.1)? {
                    Cue::Enum{choice: Choice::Next(v),..} if v=="Some" =>
                        (head,true,Some(Box::new(last))),
                    prior @ (Cue::Comparison{written:Some(_),..}|Cue::Boolean{..}) => {
                        let start=self.branch(head.0)?;
                        self.checked_next(start,true)?;
                        if !self.forces_test(start.1.block,head.0.block) {return None}
                        templates::alternative(&prior)?;
                        templates::alternative(&last)?;
                        let pair=self.full_cue(&[head],edge,last)?;
                        (start,true,Some(Box::new(pair)))
                    }
                    _=>return None,
                }
            }
            _ => return None,
        };
        if !self
            .mir
            .source_info(test)
            .span
            .is_desugaring(rustc_span::DesugaringKind::ForLoop)
        {
            return None;
        }
        Some(Cue::ForPass {
            test,
            arrival,
            item,
            condition,
        })
    }

    // Replay from the indicated local header. Read the Option
    // discriminants and next's actual destination independently of
    // the cue classifier. Return the exact next() that fed the test.
    pub(super) fn checked_next(&self, head: Edge, item: bool) -> Option<Location> {
        let (test, to) = head;
        let TerminatorKind::SwitchInt { discr, targets } = self.term(test)? else {
            return None;
        };
        let &[d] = self
            .definitions
            .get(&discr.place()?.as_local()?)?
            .as_slice()
        else {
            return None;
        };
        let (slot, Rvalue::Discriminant(opt)) = self.assignment(d)? else {
            return None;
        };
        if *slot != discr.place()? || self.straight(d, test).is_none() {
            return None;
        }
        let &[call] = self.definitions.get(&opt.as_local()?)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Call {
            func, destination, ..
        } = self.term(call)?
        else {
            return None;
        };
        if destination != opt
            || !self
                .tcx
                .is_lang_item(func.const_fn_def()?.0, hir::LangItem::IteratorNext)
            || !self
                .mir
                .source_info(call)
                .span
                .is_desugaring(rustc_span::DesugaringKind::ForLoop)
            || self.straight(call, d).is_none()
        {
            return None;
        }
        let ty::Adt(adt, _) = opt.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        if !self.tcx.is_lang_item(adt.did(), hir::LangItem::Option) {
            return None;
        }
        let mut seen = false;
        for (id, v) in adt.discriminants(self.tcx) {
            let selected = targets.target_for_value(v.val).start_location() == to;
            let some = self
                .tcx
                .is_lang_item(adt.variant(id).def_id, hir::LangItem::OptionSome);
            if selected != (some == item) {
                return None;
            }
            seen |= selected;
        }
        (seen && self.real_edge(test, to)).then_some(call)
    }

    // No forced path may have a second decision which can bypass
    // the stated comparison or the operation.
    pub(super) fn check_pass(
        &self,
        last: Edge,
        operation: Location,
        head: Edge,
        item: bool,
        condition: Option<&Cue>,
    ) -> Option<()> {
        self.checked_next(head, item)?;
        let (_, to) = head;
        if !self.forces_test(last.1.block, operation.block) {
            return None;
        }
        if let Some(c) = condition {
            if !item
                || head == last
                || !self.forces_test(to.block, last.0.block)
                || !matches!(
                    c,
                    Cue::Comparison {
                        written: Some(_),
                        ..
                    } | Cue::Boolean { .. }
                )
            {
                return None;
            }
        } else if head != last {
            return None;
        }
        Some(())
    }

    pub(super) fn check_source_arm(
        &self,
        (test, entry): Edge,
        op: Location,
        anchor: Location,
        (branch, index): (u32, usize),
        inside: bool,
        label: &str,
    ) -> Option<()> {
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().as_local()?)
            .owner;
        let node = self
            .tcx
            .hir_owner_nodes(owner)
            .nodes
            .get(hir::ItemLocalId::from_u32(branch))?
            .node;
        let hir::Node::Expr(expr) = node else {
            return None;
        };
        let ExprKind::Match(scrutinee, arms, hir::MatchSource::Normal) = expr.kind else {
            return None;
        };
        let a = arms.get(index)?;
        let split = self.mir.source_info(test).span;
        let here = self.mir.source_info(anchor).span.source_callsite();
        let body = a.body.span.source_callsite();
        let event = self.mir.source_info(op).span.source_callsite();
        let local = !event.is_dummy() && event.lo() < event.hi() &&
            [a.pat.span,body].iter().any(|s|s.lo()<=event.lo() && event.hi()<=s.hi());
        if !matches!(self.term(test), Some(TerminatorKind::SwitchInt { .. }))
            || inside != local
            || !self.real_edge(test, entry)
            || !self.forces_test(entry.block, op.block)
            || (anchor != entry && anchor != op)
            || a.guard.is_some()
            || split.is_dummy()
            || split.from_expansion()
            || !expr.span.contains(split)
            || !split.overlaps(scrutinee.span)
            || here.is_dummy()
            || here.is_empty()
            || here.from_expansion()
            || a.pat.span.from_expansion()
            || !expr.span.contains(body)
            || !(body.contains(here) || a.pat.span.contains(here))
            || arms.iter().enumerate().any(|(i, other)| i != index && (
                other.pat.span.contains(here) || other.body.span.source_callsite().contains(here)))
        {
            return None;
        }
        let text = self
            .tcx
            .sess
            .source_map()
            .span_to_snippet(a.pat.span)
            .ok()?;
        (label == format!("the {text} arm")).then_some(())
    }
}
