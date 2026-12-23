//! A heading names one test: the last one before the event. Reaching it
//! implies the tests before it, so nothing is lost, and two moments are
//! never joined. Its source text is quoted only on its own row; elsewhere a
//! name could mean another variable, or an older value.
use super::*;
use rustc_hir::{ExprKind, HirId, LoopSource, MatchSource, Node};
use rustc_middle::mir::{BasicBlock, TerminatorKind};
use rustc_utils::BodyExt;
use crate::facts::graph;

/// An instruction, or one way out of its block.
pub(crate) type Point = super::ways::Spot;

/// A decision an event depends on: an arm of the source, or a bare test
/// (one side of `&&`, a pattern before its guard).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step { Arm(SourceArm), Test(BasicBlock, BasicBlock) }

impl<'tcx> Account<'_, 'tcx> {
    pub(super) fn site(ev: &Ev) -> Location { ev.occurrence.exit.unwrap_or(ev.occurrence.at) }

    pub(super) fn preds(&self, b: BasicBlock) -> Vec<BasicBlock> {
        self.body.basic_blocks.predecessors()[b].iter().copied()
            .filter(|&p| !self.body[p].is_cleanup && !self.facts.dead_blocks.contains(&p) && self.executable(p).contains(&b)).collect()
    }

    /// The arm every real way into this block has just taken.
    fn arm_in(&self, b: BasicBlock, depth: usize) -> Option<SourceArm> {
        let preds = self.preds(b);
        let mut found = None;
        for p in &preds {
            let arm = match self.body[*p].terminator().kind {
                TerminatorKind::SwitchInt { .. } => self.facts.entered(self.body.terminator_loc(*p), Some(b.start_location())),
                TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. } | TerminatorKind::Drop { .. } if depth < 6 && self.preds(*p).len() <= 1 => self.arm_in(*p, depth + 1),
                _ => None,
            }?;
            if found.replace(arm).is_some_and(|f| f != arm) { return None; }
        }
        found
    }

    /// The ways out of a block that run.
    pub(super) fn executable(&self, b: BasicBlock) -> Vec<BasicBlock> { self.ways_on(b).to_vec() }
    pub(super) fn ways_on(&self, b: BasicBlock) -> &[BasicBlock] {
        &self.memo.next.get_or_init(|| self.body.basic_blocks.indices().map(|b| graph::executable(self.body, b).into_iter().collect()).collect())[b.as_usize()]
    }
    /// Can one block come behind another? `pass`: before a loop's next pass.
    pub(super) fn comes(&self, from: BasicBlock, to: BasicBlock, pass: bool) -> bool {
        self.memo.reach.get_or_init(|| [false, true].map(|pass| {
            let n = self.body.basic_blocks.len();
            let backs = self.backs();
            self.body.basic_blocks.indices().map(|b| {
                let mut seen = DenseBitSet::new_empty(n);
                let mut work = vec![b];
                while let Some(b) = work.pop() {
                    for to in self.executable(b) { if !(pass && backs.contains(&(b, to))) && seen.insert(to) { work.push(to); } }
                }
                seen
            }).collect()
        }))[usize::from(pass)][from.as_usize()].contains(to)
    }
    /// Every decision all ways to this point have taken, in source order.
    pub(super) fn steps(&self, at: Location, to: Option<Location>) -> Vec<Step> {
        if let Some(s) = self.memo.steps.borrow().get(&(at, to)) { return s.clone(); }
        let s = self.steps_there(at, to);
        self.memo.steps.borrow_mut().insert((at, to), s.clone());
        s
    }
    fn steps_there(&self, at: Location, to: Option<Location>) -> Vec<Step> {
        let dom = self.body.basic_blocks.dominators();
        let mut steps: Vec<Step> = vec![];
        let mut next = Some(at.block);
        while let Some(b) = next {
            if let Some(a) = self.arm_in(b, 0) { steps.push(Step::Arm(a)); }
            else if let [p] = self.preds(b)[..] {
                if matches!(self.body[p].terminator().kind, TerminatorKind::SwitchInt { .. }) && self.executable(p).len() > 1 { steps.push(Step::Test(p, b)); }
            }
            next = dom.immediate_dominator(b);
        }
        steps.reverse();
        // (Code in an arm that several tests lead to: rustc's own scopes.)
        let single = |a: &SourceArm| matches!(self.tcx.hir_node(a.branch), Node::Expr(e) if matches!(e.kind, ExprKind::Match(_, arms, _) if arms.len() < 2));
        let mut outer: Vec<Step> = crate::facts::location_arms(self.tcx, self.body, self.facts, at).into_iter().map(Step::Arm).filter(|s| !steps.contains(s)).collect();
        outer.append(&mut steps);
        // (A match with one arm decides nothing: the outer half of a `for`.)
        outer.retain(|s| !matches!(s, Step::Arm(a) if single(a)));
        steps = outer;
        if let Some(to) = to.filter(|_| at == self.body.terminator_loc(at.block)) {
            // (Of `a && let Some(x) = b` each part can lead to the other arm: which one
            // did, the edge says.)
            let several = |a: &SourceArm| self.facts.switches.iter().filter(|s| s.branch == Some(a.branch) && s.arm == Some(a.index)).map(|s| s.edge.switch).collect::<std::collections::BTreeSet<_>>().len() > 1;
            if let Some(a) = self.facts.entered(at, Some(to)).filter(|a| !several(a)) { steps.push(Step::Arm(a)); }
            else if matches!(self.body[at.block].terminator().kind, TerminatorKind::SwitchInt { .. }) { steps.push(Step::Test(at.block, to.block)); }
        }
        steps.sort_by_key(|s| self.test_span(*s).map(|s| s.source_callsite().lo()));
        steps.dedup();
        steps
    }
    fn steps_of(&self, ev: &Ev) -> Vec<Step> {
        self.steps(Self::site(ev), ev.occurrence.successor.filter(|_| ev.occurrence.exit.is_none()))
    }

    fn test_span(&self, s: Step) -> Option<rustc_span::Span> {
        Some(match s {
            Step::Test(b, _) => self.body[b].terminator().source_info.span,
            Step::Arm(a) => match self.tcx.hir_node(a.branch) {
                Node::Expr(e) => match e.kind {
                    ExprKind::If(c, ..) => c.span,
                    ExprKind::Match(s, ..) => s.span,
                    ExprKind::Loop(_, _, _, head) => head,
                    _ => e.span,
                },
                Node::LetStmt(l) => l.span,
                _ => return None,
            },
        })
    }
    pub(super) fn test_row(&self, s: Step) -> Option<usize> {
        use crate::row_space::RowOf;
        Some(self.tcx.row_of(self.test_span(s)?.source_callsite()).0)
    }

    /// Bodies of a branch, by arm.
    fn bodies(&self, a: SourceArm) -> Vec<&'tcx rustc_hir::Expr<'tcx>> {
        match self.tcx.hir_node(a.branch) {
            Node::Expr(e) => match e.kind {
                ExprKind::If(_, t, els) => std::iter::once(t).chain(els).collect(),
                ExprKind::Match(_, arms, MatchSource::Normal | MatchSource::TryDesugar(_)) => arms.iter().map(|a| a.body).collect(),
                _ => vec![],
            },
            _ => vec![],
        }
    }
    /// `if let P = x && …`: one `let` of the chain, by its own outcome. Empty if
    /// this test doesn't decide it alone (`(Some(_), Some(r))`).
    fn let_in_chain(&self, b: BasicBlock, to: BasicBlock, here: bool, on: &str) -> Option<String> {
        let at = self.body.location_to_hir_id(self.body.terminator_loc(b));
        let (l, chain) = std::iter::once((at, self.tcx.hir_node(at))).chain(self.tcx.hir_parent_iter(at)).take(8).find_map(|(id, n)| match n {
            Node::Expr(e) => match e.kind { ExprKind::Let(l) => Some((l, id)), _ => None }, _ => None })?;
        // Where the chain goes on: the rest of the condition, or the body.
        let (_, whole) = self.tcx.hir_parent_iter(chain).find(|(_, n)| matches!(n, Node::Expr(e) if matches!(e.kind, ExprKind::If(..))))?;
        let Node::Expr(e) = whole else { return None };
        let ExprKind::If(cond, then, _) = e.kind else { return None };
        let goes_on = |l: Location| { let s = self.body.source_info(l).span.source_callsite(); then.span.contains(s) || cond.span.contains(s) && s.lo() > l_end(self.tcx, chain) };
        fn l_end(tcx: TyCtxt<'_>, id: HirId) -> rustc_span::BytePos { tcx.hir_span(id).hi() }
        let mut at = to;
        // (An edge into the body has matched, one into `else` hasn't.)
        let arm = self.facts.entered(self.body.terminator_loc(b), Some(to.start_location())).filter(|a| a.branch == e.hir_id).map(|a| a.index == 0);
        // Every way from here goes into what the match lets through, or none does.
        // (In between, other parts of the pattern are still to be tested.)
        let backs: Vec<Point> = self.backs().iter().map(|&(b, h)| (self.body.terminator_loc(b), Some(h))).collect();
        let behind = || self.body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup).flat_map(|(b, d)| (0..=d.statements.len()).map(move |i| Location { block: b, statement_index: i })).filter(|l| goes_on(*l)).collect::<Vec<_>>();
        for _ in 0..if arm.is_some() { 0 } else { 8 } {
            // (The bindings are part of the match.)
            let end = self.body.terminator_loc(at);
            if (0..=end.statement_index).any(|i| goes_on(Location { block: at, statement_index: i })) { break; }
            let [one] = self.executable(at)[..] else { break };
            at = one;
        }
        let matched = match arm {
            Some(m) => m,
            None => {
                let inside = behind();
                if (0..=self.body.terminator_loc(at).statement_index).any(|i| goes_on(Location { block: at, statement_index: i })) { true }
                else if inside.iter().any(|l| self.slips(at.start_location(), *l, &backs)) { return Some(String::new()); }
                else { false }
            }
        };
        let verb = if matched { "matches" } else { "doesn’t match" };
        Some(match (self.quote(l.init.span), self.quote(l.pat.span)) {
            (Some(init), Some(pat)) if here => format!("When {init} {verb} {pat}, "),
            (_, Some(pat)) => format!("When {pat} {verb}{on}, "),
            _ => format!("When the let{on} {verb}, "),
        })
    }
    /// The rows of each arm of a branch, by its index.
    pub(super) fn arm_rows(&self, branch: HirId) -> Vec<(usize, std::ops::RangeInclusive<usize>)> {
        use crate::row_space::RowOf;
        let rows = |s: rustc_span::Span| { let s = s.source_callsite(); (self.tcx.row_of(s).0, self.tcx.end_row_of(s).0) };
        match self.tcx.hir_node(branch) {
            Node::Expr(e) => match e.kind {
                // (Between its braces: they share their rows with the test and `else`.)
                ExprKind::If(..) => self.bodies(SourceArm { branch, index: 0 }).into_iter().enumerate().map(|(i, b)| {
                    let (a, z) = rows(b.span);
                    (i, if z > a + 1 { a + 1..=z - 1 } else { a..=z })
                }).collect(),
                ExprKind::Match(_, arms, _) => arms.iter().enumerate().map(|(i, a)| { let (a, z) = rows(a.span); (i, a..=z) }).collect(),
                _ => vec![],
            },
            _ => vec![],
        }
    }
    /// The arm's code never goes on past itself (`{ return x; }`), and the
    /// row is below it: this way was told where it left.
    fn left(&self, s: Step, row: usize) -> bool {
        use crate::row_space::RowOf;
        let Step::Arm(a) = s else { return false };
        if let Node::LetStmt(l) = self.tcx.hir_node(a.branch) {
            // `let … else { return; }`: rustc makes sure the else leaves.
            let Some(b) = l.els.filter(|_| a.index == 0) else { return false };
            let mut jumps = Jumps(false);
            rustc_hir::intravisit::Visitor::visit_block(&mut jumps, b);
            return !jumps.0 && self.tcx.end_row_of(b.span.source_callsite()).0 < row;
        }
        let Some(body) = self.bodies(a).get(a.index).copied() else { return false };
        let never = self.tcx.typeck(body.hir_id.owner.def_id).expr_ty_opt(body).is_some_and(|t| t.is_never())
            || matches!(body.kind, ExprKind::Block(b, _) if b.targeted_by_break == false && b.expr.is_none() && b.stmts.last().is_some_and(|s| matches!(s.kind,
                rustc_hir::StmtKind::Semi(e) | rustc_hir::StmtKind::Expr(e) if self.tcx.typeck(e.hir_id.owner.def_id).expr_ty_opt(e).is_some_and(|t| t.is_never()))));
        // (A `break` goes on below.)
        let mut jumps = Jumps(false);
        rustc_hir::intravisit::Visitor::visit_expr(&mut jumps, body);
        never && !jumps.0 && self.tcx.end_row_of(body.span.source_callsite()).0 < row
    }
    /// The outcome of a test that is written as `true` or `false`.
    fn known(&self, s: Step) -> Option<bool> {
        let Step::Arm(a) = s else { return None };
        let Node::Expr(e) = self.tcx.hir_node(a.branch) else { return None };
        let ExprKind::If(cond, ..) = e.kind else { return None };
        match cond.peel_drop_temps().kind { ExprKind::Lit(l) => match l.node { rustc_ast::LitKind::Bool(b) => Some(b == (a.index == 0)), _ => None }, _ => None }
    }
    /// Only a way that never runs has this event (`if false { … }`).
    pub(super) fn never_comes(&self, e: &Event<'_>) -> bool { self.steps_of(e.ev).iter().any(|s| self.never(*s)) }
    fn never(&self, s: Step) -> bool { self.known(s) == Some(false) }
    fn always(&self, s: Step) -> bool { self.known(s) == Some(true) }
    /// The event belongs only to a way that left above this row.
    pub(super) fn gone_before(&self, e: &Event<'_>) -> bool {
        e.ev.occurrence.exit.is_none() && self.steps_of(e.ev).iter().any(|s| self.left(*s, e.row))
    }

    /// The reader has passed this test: the row lies wholly in the arm's own
    /// code, or every other arm has left.
    fn implied(&self, s: Step, row: usize) -> bool {
        use crate::row_space::RowOf;
        let Step::Arm(a) = s else { return false };
        let others: Vec<Step> = self.live_arms(a.branch).into_iter().filter(|i| *i != a.index).map(|index| Step::Arm(SourceArm { branch: a.branch, index })).collect();
        if self.test_row(s).is_some_and(|r| r < row) && !others.is_empty() && others.iter().all(|o| self.left(*o, row)) { return true; }
        let on = |sp: rustc_span::Span| { let sp = sp.source_callsite(); (self.tcx.row_of(sp).0..=self.tcx.end_row_of(sp).0).contains(&row) };
        if self.test_row(s).is_none_or(|r| r >= row) { return false; }
        let bodies: Vec<rustc_span::Span> = match self.tcx.hir_node(a.branch) {
            Node::Expr(e) => match e.kind {
                ExprKind::If(_, t, els) => std::iter::once(t.span).chain(els.map(|e| e.span)).collect(),
                ExprKind::Match(_, arms, MatchSource::Normal) => arms.iter().map(|a| a.span).collect(),
                ExprKind::Loop(b, _, LoopSource::While, _) => vec![b.span],
                ExprKind::Match(_, arms, MatchSource::ForLoopDesugar) => arms.iter().map(|a| a.body.span).collect(),
                _ => return false,
            },
            _ => return false,
        };
        bodies.iter().enumerate().all(|(i, b)| on(*b) == (i == a.index)) && bodies.len() > a.index
    }

    /// The points of the graph that make up each row.
    pub(super) fn row_points(&self) -> BTreeMap<usize, Vec<Location>> {
        let mut out: BTreeMap<usize, Vec<Location>> = BTreeMap::new();
        for e in &self.events { out.entry(e.row).or_default().push(Self::site(e.ev)); }
        for row in &self.facts.rows { out.entry(row.line).or_default().extend(&row.provenance_points); }
        for s in &self.facts.switches {
            if let Some(r) = self.test_row(Step::Test(s.edge.switch.block, s.edge.successor)) { out.entry(r).or_default().push(s.edge.switch); }
        }
        for v in out.values_mut() {
            v.sort(); v.dedup();
            v.retain(|l| !self.facts.dead_blocks.contains(&l.block) && !self.body[l.block].is_cleanup);
        }
        out
    }

    /// The code of the rows from `line` to `end`.
    pub(super) fn code_between(&self, line: usize, end: usize) -> BTreeMap<usize, &Vec<Location>> {
        self.points.range(line..=end).map(|(r, l)| (*r, l)).collect()
    }

    /// The rows on which a `return`, `break` or `continue` stands.
    pub(super) fn jump_rows(&self) -> std::collections::BTreeSet<usize> {
        use crate::row_space::RowOf;
        use rustc_hir::{intravisit::{walk_expr, Visitor}, Expr, ExprKind};
        struct Jumps(Vec<rustc_span::Span>);
        impl<'v> Visitor<'v> for Jumps {
            fn visit_expr(&mut self, e: &'v Expr<'v>) {
                if matches!(e.kind, ExprKind::Ret(_) | ExprKind::Break(..) | ExprKind::Continue(_)) && !e.span.from_expansion() { self.0.push(e.span); }
                walk_expr(self, e);
            }
        }
        let mut jumps = Jumps(vec![]);
        if let Some(d) = self.facts.def_id.as_local() { if let Some(b) = self.tcx.hir_maybe_body_owned_by(d) { jumps.visit_expr(b.value); } }
        jumps.0.into_iter().map(|s| self.tcx.row_of(s).0).collect()
    }

    /// Can `to` be reached from `from` without passing one of `avoid`?
    pub(super) fn slips(&self, from: Location, to: Location, avoid: &[Point]) -> bool {
        // (The two questions asked most are known for all blocks.)
        let pass = !avoid.is_empty() && avoid.len() == self.backs().len() && avoid.iter().zip(self.backs()).all(|(a, b)| a.0.block == b.0 && a.1 == Some(b.1));
        if avoid.is_empty() || pass { return from.block == to.block && from.statement_index <= to.statement_index || self.comes(from.block, to.block, pass); }
        let at = self.place_in(to);
        self.on_ways(from, avoid, &mut |piece, begin, stop| at.is_some_and(|(p, i)| p == piece && i >= begin && stop.is_none_or(|s| i <= (s.0, s.1))), &mut |_, _| false)
    }
    /// An instruction's place in the graph's straight pieces.
    fn place_in(&self, l: Location) -> Option<(usize, (usize, usize))> { self.pieces().of[l.block].map(|(p, i)| (p, (i, l.statement_index))) }
    /// Goes on from an instruction, piece by piece, until `avoid`: `here` gets
    /// the piece, where in it the way begins, and where it is stopped, if it
    /// is; `end` the last block of a piece and the ways on. Whether one of the
    /// two said that it has its answer.
    fn on_ways(&self, from: Location, avoid: &[Point], here: &mut dyn FnMut(usize, (usize, usize), Option<(usize, usize, u8)>) -> bool, end: &mut dyn FnMut(BasicBlock, &[BasicBlock]) -> bool) -> bool {
        // (An edge that is stopped at lies behind all of its block.)
        let mut stops: Vec<(usize, (usize, usize, u8))> = avoid.iter().filter_map(|p| {
            let (piece, i) = self.pieces().of[p.0.block]?;
            match p.1 { None => Some((piece, (i, p.0.statement_index, 0))), Some(n) => (self.pieces().blocks[piece].get(i + 1) == Some(&n)).then_some((piece, (i, usize::MAX, 1))) }
        }).collect();
        stops.sort_unstable();
        let mut edges: Vec<(BasicBlock, BasicBlock)> = avoid.iter().filter_map(|p| Some((p.0.block, p.1?))).collect();
        edges.sort_unstable();
        let Some((first, begin)) = self.place_in(from) else { return false };
        let mut work = vec![(first, begin)];
        // (Only the first piece can begin in its middle.)
        let mut seen = vec![false; self.pieces().blocks.len()];
        while let Some((piece, begin)) = work.pop() {
            if begin == (0, 0) && std::mem::replace(&mut seen[piece], true) { continue; }
            crate::work::work(crate::work::Work::Ways, 1);
            let stop = stops.get(stops.partition_point(|s| *s < (piece, (begin.0, begin.1, 0)))).filter(|s| s.0 == piece).map(|s| s.1);
            if here(piece, begin, stop) { return true; }
            if stop.is_some() { continue; }
            let last = *self.pieces().blocks[piece].last().unwrap();
            let on: Vec<BasicBlock> = self.ways_on(last).iter().copied().filter(|b| edges.binary_search(&(last, *b)).is_err()).collect();
            if end(last, &on) { return true; }
            work.extend(on.into_iter().filter_map(|b| Some((self.pieces().of[b]?.0, (0, 0)))));
        }
        false
    }
    /// Every way to `at` has passed one of these.
    pub(super) fn passed(&self, at: Location, these: &[Point]) -> bool {
        !these.is_empty() && !self.slips(rustc_middle::mir::START_BLOCK.start_location(), at, these)
    }
    /// Every way that has code on this row passes one of these points: what
    /// happens there is certain on it. (A `continue` alone has no code.)
    pub(super) fn whoever_comes(&self, row: usize, these: &[Point]) -> bool {
        !these.is_empty() && self.points.get(&row).is_none_or(|l| l.iter().filter(|l| !self.facts.dead_blocks.contains(&l.block)).all(|l| these.iter().any(|e| e.0.block == l.block) || self.reaches_always(*l, these) || self.passed(*l, these)))
    }
    pub(super) fn can_reach(&self, from: Location, to: Location) -> bool { self.slips(from, to, &[]) }
    /// Every normal way on from `from` passes one of these.
    pub(super) fn reaches_always(&self, from: Location, these: &[Point]) -> bool { self.reaches(from, these, None, false) }
    /// With a row: before the next pass of a loop around it.
    fn reaches(&self, from: Location, these: &[Point], row: Option<usize>, panics: bool) -> bool {
        let dom = self.body.basic_blocks.dominators();
        let outside = |h: BasicBlock| row.is_some_and(|r| !self.points.get(&r).into_iter().flatten().any(|l| l.block == h));
        !self.on_ways(from, these, &mut |_, _, _| false, &mut |b, on| {
            // (A way that only ends in a panic isn't one the reader follows.)
            if self.ways_on(b).is_empty() { return panics || matches!(self.body[b].terminator().kind, TerminatorKind::Return | TerminatorKind::TailCall { .. }); }
            on.iter().any(|h| dom.dominates(*h, b) && outside(*h))
        })
    }

    /// Where an event is: an instruction, or one way out of it.
    pub(super) fn point(&self, ev: &Ev) -> Point { self.point_of(ev) }
    pub(super) fn point_of(&self, ev: &Ev) -> Point {
        let at = Self::site(ev);
        let to = ev.occurrence.successor.filter(|_| ev.occurrence.exit.is_none() && at == self.body.terminator_loc(at.block)
            && self.ways_on(at.block).len() > 1);
        (at, to.map(|t| t.block))
    }

    /// Every way through this row (that has taken `given`) has the event.
    /// `panics`: with those that end in a panic.
    fn every_way(&self, row: usize, these: &[Point], given: &[Step], panics: bool) -> bool {
        self.points.get(&row).into_iter().flatten()
            .filter(|q| { let s = self.steps(**q, None); given.iter().all(|g| s.contains(g)) && !s.iter().any(|x| self.left(*x, row)) })
            .all(|q| self.reaches(*q, these, Some(row), panics) || self.passed(*q, these))
    }

    /// The heading for one sentence that holds at these events: `Some("")`
    /// if every way to the row has it, `None` if its ways have no short name.
    pub(super) fn heading(&self, events: &[&Event<'_>], line: usize) -> Option<String> {
        let first = events.first()?;
        let row = first.row;
        let points: Vec<Point> = events.iter().map(|e| self.point(e.ev)).collect();
        let steps: Vec<Vec<Step>> = events.iter().map(|e| self.steps_of(e.ev)).collect();
        // (`if false { … }`: no way of the program.)
        if steps.iter().all(|w| w.iter().any(|s| self.never(*s))) { return None; }
        // A variable exists only in the arm that declares it.
        let home = first.ev.place.as_ref().map(|p| self.declared_in(p.local)).unwrap_or_default();
        let given: Vec<Step> = steps[0].iter().copied().filter(|s| steps.iter().all(|o| o.contains(s)))
              .filter(|s| self.always(*s) || line == row && self.implied(*s, row) || self.implied(*s, line) || home.contains(s) && self.test_row(*s).is_some_and(|r| r < row)).collect();
        if events.iter().all(|e| matches!(e.ev.fact, crate::facts::Fact::BorrowEnd { .. } | crate::facts::Fact::TempDrop { .. } | crate::facts::Fact::HoldEnd { .. }) && self.exhausted(e.ev)) { return self.loops_end(first.ev); }
        // (A guard on this row can still refuse the arm.)
        let guard = self.guard_before(first.ev, row);
        if self.every_way(row, &points, &given, false) {
            // (The other side only panics: it is still a way of this row's own test.)
            let other = guard.is_none() && !self.every_way(row, &points, &given, true);
            let own = |s: &Step| matches!(s, Step::Arm(_)) && self.test_row(*s) == Some(row);
            let named = if other && steps.iter().all(|w| w.iter().rev().find(|s| !given.contains(s)).is_some_and(own)) { self.last_tests(&steps, &points, &given, row, line) } else { None };
            return Some(guard.or(named).unwrap_or_default());
        }
        match (self.last_tests(&steps, &points, &given, row, line), guard) {
            (Some(h), Some(g)) if !h.is_empty() && !h.starts_with("When ") => Some(format!("{h}{}{}", g[..1].to_lowercase(), &g[1..])),
            (_, Some(g)) => Some(g),
            (h, None) => h,
        }
    }
    /// The name of the ways that have the event, by the tests they passed, for
    /// a reader on `line`.
    fn last_tests(&self, steps: &[Vec<Step>], points: &[Point], given: &[Step], row: usize, line: usize) -> Option<String> {
        // Else the last test of each way, if all it leads to here has the event.
        let mut last: Vec<Step> = vec![];
        for way in steps {
            let step = *way.iter().rev().find(|s| !given.contains(s))?;
            if last.contains(&step) { continue; }
            let mut within = given.to_vec();
            within.push(step);
            if !self.every_way(row, points, &within, false) {
                if super::why() {
                    let bad: Vec<_> = self.points.get(&row).into_iter().flatten().filter(|q| { let s = self.steps(**q, None); within.iter().all(|g| s.contains(g)) })
                        .filter(|q| !self.reaches_always(**q, points) && !self.passed(**q, points)).collect();
                    eprintln!("ACCOUNT no heading: row {row} events {points:?} step {step:?} missed at {bad:?} preds {:?}", bad.iter().map(|q| self.preds(q.block)).collect::<Vec<_>>());
                }
                return None;
            }
            last.push(step);
        }
        if let [one] = last.as_slice() {
            let ways: Vec<&Vec<Step>> = steps.iter().filter(|w| w.contains(one)).collect();
            let shared: Vec<Step> = ways[0].iter().copied().filter(|s| !given.contains(s) && ways.iter().all(|w| w.contains(s))).collect();
            return self.whole_name(&shared, *one, row, line, points[0].0);
        }
        let arms: Vec<SourceArm> = last.iter().filter_map(|s| match s { Step::Arm(a) => Some(*a), _ => None }).collect();
        if arms.len() != last.len() || arms.len() > 3 || arms.iter().any(|a| a.branch != arms[0].branch) { return None; }
        let mut names = arms.iter().map(|a| self.arm_pattern(*a)).collect::<Option<Vec<_>>>()?;
        let end = names.pop()?;
        Some(format!("In the {} and {end} arms, ", names.join(", ")))
    }

    /// The event is in an arm's body, and the arm's guard stands on this row.
    pub(super) fn guard_before(&self, ev: &Ev, row: usize) -> Option<String> {
        use crate::row_space::RowOf;
        let span = self.body.source_info(Self::site(ev)).span.source_callsite();
        self.steps_of(ev).into_iter().rev().find_map(|s| {
            let Step::Arm(a) = s else { return None };
            let Node::Expr(e) = self.tcx.hir_node(a.branch) else { return None };
            let ExprKind::Match(_, arms, MatchSource::Normal) = e.kind else { return None };
            let g = arms.get(a.index)?.guard?;
            // (The pattern's variables get their values once the guard has let it through.)
            let on = |l: Location| g.span.source_callsite().contains(self.body.source_info(l).span.source_callsite());
            let behind = || self.body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup && matches!(d.terminator().kind, TerminatorKind::SwitchInt { .. })).map(|(b, _)| self.body.terminator_loc(b))
                .any(|t| on(t) && self.passed(Self::site(ev), &[(t, None)]) && !on(Self::site(ev)));
            if self.tcx.row_of(g.span.source_callsite()).0 != row || !arms[a.index].body.span.source_callsite().contains(span) && !(arms[a.index].pat.span.contains(span) && behind()) { return None; }
            Some(match self.quote(g.span).filter(|_| !matches!(g.kind, ExprKind::Let(_))) { Some(q) => format!("When {q} is true, "), None => "When the guard lets it through, ".into() })
        })
    }
    fn live_arms(&self, branch: HirId) -> std::collections::BTreeSet<usize> {
        let dead = self.facts.dead_arms.get(&branch);
        self.facts.switches.iter().filter(|s| s.branch == Some(branch)).filter_map(|s| s.arm)
            .filter(|a| !dead.is_some_and(|d| d.contains(a))).collect()
    }

    /// `?` hands on what is inside: the variant's name, if this local is
    /// the hidden one that `?` binds.
    pub(super) fn unwrapped(&self, ev: &Ev, from: &PlaceId) -> Option<&'static str> {
        let id = self.declared.get(&from.local)?;
        if !self.tcx.hir_parent_iter(*id).take(7).any(|(_, n)| matches!(n, Node::Expr(e) if matches!(e.kind, ExprKind::Match(_, _, MatchSource::TryDesugar(_))))) { return None; }
        self.steps_of(ev).iter().rev().find_map(|s| {
            let Step::Arm(a) = s else { return None };
            let Node::Expr(e) = self.tcx.hir_node(a.branch) else { return None };
            let ExprKind::Match(operand, _, MatchSource::TryDesugar(_)) = e.kind else { return None };
            let ExprKind::Call(_, [inner]) = operand.kind else { return None };
            let ty = self.tcx.typeck(e.hir_id.owner.def_id).expr_ty_opt(inner)?;
            let def = ty.ty_adt_def()?.did();
            if self.tcx.is_diagnostic_item(rustc_span::sym::Option, def) { Some("Some") } else if self.tcx.is_diagnostic_item(rustc_span::sym::Result, def) { Some("Ok") } else { None }
        })
    }

    /// The last row of the innermost loop around this place.
    pub(super) fn loop_closes(&self, at: Location) -> Option<usize> {
        use crate::row_space::RowOf;
        *self.memo.closes.borrow_mut().entry(at).or_insert_with(|| {
            let id = self.body.location_to_hir_id(at);
            std::iter::once(self.tcx.hir_node(id)).chain(self.tcx.hir_parent_iter(id).map(|x| x.1)).find_map(|n| match n { Node::Expr(e) if matches!(e.kind, ExprKind::Loop(..)) => Some(self.tcx.end_row_of(e.span.source_callsite()).0), _ => None })
        })
    }
    /// The loop with this head is a plain `loop`.
    pub(super) fn always_enters(&self, head: BasicBlock) -> bool {
        let backs: Vec<BasicBlock> = self.backs().iter().filter(|b| b.1 == head).map(|b| b.0).collect();
        backs.iter().map(|b| self.body.location_to_hir_id(self.body.terminator_loc(*b))).any(|id| std::iter::once(self.tcx.hir_node(id)).chain(self.tcx.hir_parent_iter(id).map(|x| x.1)).find_map(|n| match n {
            Node::Expr(e) => match e.kind { ExprKind::Loop(_, _, s, _) => Some(matches!(s, LoopSource::Loop)), _ => None },
            _ => None,
        }) == Some(true))
    }
    /// This test of a `for` loop comes once only: every pass leaves the loop.
    fn runs_once(&self, a: SourceArm) -> bool {
        !self.facts.switches.iter().filter(|s| s.branch == Some(a.branch)).any(|s| self.next_of((s.edge.switch, None)).into_iter().any(|l| self.can_reach(l, s.edge.switch)))
    }
    /// The loop's own test has ended it. Inside another loop: which one.
    fn behind_loop(&self, a: SourceArm) -> Option<String> {
        let is = |n: &Node<'_>, all: bool| matches!(n, Node::Expr(e) if matches!(e.kind, ExprKind::Loop(..)) && all || matches!(e.kind, ExprKind::Closure(..)) && !all);
        let hidden = matches!(self.tcx.hir_node(a.branch), Node::Expr(e) if matches!(e.kind, ExprKind::Match(..)));
        let around = self.tcx.hir_parent_iter(a.branch).take_while(|(_, n)| !is(n, false)).filter(|(_, n)| is(n, true)).count();
        let l = self.line(self.test_row(Step::Arm(a))?)?;
        Some(if self.runs_once(a) { format!("When the loop on L{l} doesn’t run, ") } else if around > usize::from(hidden) { format!("After the loop on L{l}, ") }
            else if hidden { "After the last pass, ".into() } else { "After the loop, ".into() })
    }
    /// The same for an event on the very edge out of a `for` loop.
    fn loops_end(&self, ev: &Ev) -> Option<String> {
        let s = self.facts.switches.iter().find(|s| s.edge.switch == ev.occurrence.at && s.arm.is_some())?;
        let (branch, index) = s.branch.zip(s.arm)?;
        let index = if self.no_more(SourceArm { branch, index }) { index } else { 1 - index.min(1) };
        self.behind_loop(SourceArm { branch, index })
    }
    /// The hidden `None => break` of a `for` loop.
    fn no_more(&self, a: SourceArm) -> bool {
        matches!(self.tcx.hir_node(a.branch), Node::Expr(e) if matches!(e.kind, ExprKind::Match(_, arms, MatchSource::ForLoopDesugar)
            if arms.get(a.index).is_some_and(|x| matches!(x.body.peel_blocks().kind, ExprKind::Break(..)))))
    }
    /// The very edge out of a `for` loop when there is no next element.
    pub(super) fn exhausted(&self, ev: &Ev) -> bool {
        let Some(to) = ev.occurrence.successor else { return false };
        // (Only one of the two sides may be known as an arm.)
        self.facts.switches.iter().filter(|s| s.edge.switch == ev.occurrence.at).any(|s| {
            let Some(branch) = s.branch else { return false };
            let Node::Expr(e) = self.tcx.hir_node(branch) else { return false };
            let ExprKind::Match(_, arms, MatchSource::ForLoopDesugar) = e.kind else { return false };
            let Some(index) = s.arm.filter(|_| arms.len() > 1) else { return false };
            self.no_more(SourceArm { branch, index }) == (s.edge.successor == to.block)
        })
    }

    /// The borrow that ends here was made on this same row (`while let Some(x) = v.pop()`).
    pub(super) fn made_on_its_row(&self, e: &super::Event<'_>) -> bool {
        matches!(e.ev.fact, crate::facts::Fact::BorrowEnd { loan, .. } if self.events.iter().any(|b| b.row == e.row && matches!(b.ev.fact, crate::facts::Fact::Borrow { loan: l, .. } if l == loan)))
    }
    /// A loop begins on this row of the source.
    pub(super) fn loop_begins(&self, row: usize) -> bool {
        use crate::row_space::RowOf;
        self.backs().iter().map(|b| self.body.location_to_hir_id(self.body.terminator_loc(b.0))).any(|id| std::iter::once(self.tcx.hir_node(id)).chain(self.tcx.hir_parent_iter(id).map(|x| x.1))
            .any(|n| matches!(n, Node::Expr(e) if matches!(e.kind, ExprKind::Loop(..)) && self.tcx.row_of(e.span.source_callsite()).0 == row)))
    }
    /// The value read here reaches the function's result on a straight way,
    /// and the caller's loan in `param` never ends after it.
    pub(super) fn handed_back(&self, from: Location, param: rustc_middle::mir::Local) -> bool {
        use rustc_middle::mir::{Operand, Rvalue, StatementKind, RETURN_PLACE};
        let Some(loan) = self.facts.loans.iter().find(|l| l.source == crate::facts::schema::LoanSource::Caller && l.lender_local == Some(param)) else { return false };
        if self.ends_of(loan.loan).any(|e| self.can_reach(from, e.ev.occurrence.at)) { return false; }
        let mut carried: Vec<rustc_middle::mir::Local> = vec![];
        let has = |c: &[rustc_middle::mir::Local], o: &Operand<'_>| o.place().is_some_and(|p| c.contains(&p.local));
        let (mut b, mut i) = (from.block, from.statement_index);
        for _ in 0..40 {
            for (n, st) in self.body[b].statements.iter().enumerate().skip(i) {
                let StatementKind::Assign(a) = &st.kind else { continue };
                let here = b == from.block && n == from.statement_index;
                let uses = here || match &a.1 {
                    Rvalue::Use(o) | Rvalue::Cast(_, o, _) => has(&carried, o),
                    Rvalue::Ref(_, _, p) => carried.contains(&p.local),
                    Rvalue::Aggregate(_, ops) => ops.iter().any(|o| has(&carried, o)),
                    _ => false,
                };
                if uses { if a.0.local == RETURN_PLACE { return true; } carried.push(a.0.local); }
            }
            let term = self.body[b].terminator();
            if let TerminatorKind::Call { args, destination, .. } = &term.kind {
                if args.iter().any(|a| has(&carried, &a.node)) { if destination.local == RETURN_PLACE { return true; } carried.push(destination.local); }
            }
            let [next] = self.executable(b)[..] else { return false };
            (b, i) = (next, 0);
        }
        false
    }

    /// A quoted test reads as a statement about its variables. So the tests
    /// of this row that lead to the last one are named with it ("When a is
    /// false and b is false"): with `a` true, `b` may be false as well.
    fn whole_name(&self, way: &[Step], last: Step, row: usize, line: usize, at: Location) -> Option<String> {
        if self.test_row(last) != Some(row) { return self.name(last, line, at); }
        let mut whens: Vec<String> = vec![];
        let mut front = String::new();
        for (i, s) in way.iter().enumerate().filter(|(_, s)| self.test_row(**s) == Some(row)) {
            // `a && b` is true says that a is.
            let told = matches!(s, Step::Test(..)) && way[i + 1..].iter().any(|t| self.says_all(*t, *s));
            if told { continue; }
            let n = self.name(*s, line, at)?;
            match n.strip_prefix("When ") { Some(w) => whens.push(w.trim_end_matches(", ").to_owned()), None => { if !front.is_empty() || !whens.is_empty() { return None; } front = n; } }
        }
        if whens.is_empty() { return Some(front); }
        let cond = whens.join(" and ");
        if whens.len() > 3 || cond.chars().count() > 70 { return None; }
        Some(if front.is_empty() { format!("When {cond}, ") } else { format!("{front}when {cond}, ") })
    }
    /// The arm's whole condition implies the outcome of this test in it.
    fn says_all(&self, arm: Step, test: Step) -> bool {
        let Step::Arm(a) = arm else { return false };
        let Node::Expr(e) = self.tcx.hir_node(a.branch) else { return false };
        let ExprKind::If(cond, ..) = e.kind else { return false };
        let Some(t) = self.test_span(test) else { return false };
        fn all(e: &rustc_hir::Expr<'_>, op: rustc_hir::BinOpKind) -> bool {
            let e = e.peel_drop_temps();
            match e.kind { ExprKind::Binary(o, l, r) if matches!(o.node, rustc_hir::BinOpKind::And | rustc_hir::BinOpKind::Or) => o.node == op && all(l, op) && all(r, op), _ => true }
        }
        cond.span.contains(t) && all(cond, if a.index == 0 { rustc_hir::BinOpKind::And } else { rustc_hir::BinOpKind::Or })
    }
    /// A variable of this test gets another value on the test's own row.
    fn overtaken(&self, cond: &rustc_hir::Expr<'_>, row: usize) -> bool {
        struct Names(Vec<HirId>);
        impl<'h> rustc_hir::intravisit::Visitor<'h> for Names {
            fn visit_expr(&mut self, e: &'h rustc_hir::Expr<'h>) {
                if let ExprKind::Path(rustc_hir::QPath::Resolved(_, p)) = e.kind { if let rustc_hir::def::Res::Local(id) = p.res { self.0.push(id); } }
                rustc_hir::intravisit::walk_expr(self, e);
            }
        }
        let mut names = Names(vec![]);
        // (The visitor needs the arena's lifetime.)
        if let Node::Expr(c) = self.tcx.hir_node(cond.hir_id) { rustc_hir::intravisit::Visitor::visit_expr(&mut names, c); }
        let locals: Vec<_> = names.0.iter().filter_map(|id| self.facts.bindings.declarations.get(id)).collect();
        self.events_in(row).iter().any(|e| matches!(e.ev.fact, crate::facts::Fact::Init { reassign: true, .. } | crate::facts::Fact::Borrow { kind: crate::facts::FactBorrowKind::Mut, .. })
            && e.ev.place.as_ref().is_some_and(|p| locals.contains(&&p.local)) && !cond.span.contains(self.body.source_info(e.ev.occurrence.at).span))
    }

    fn declared_in(&self, local: rustc_middle::mir::Local) -> Vec<Step> {
        let Some(id) = self.declared.get(&local) else { return vec![] };
        crate::facts::enclosing_arms(self.tcx, *id, false).into_iter().map(Step::Arm).collect()
    }

    /// The arms a variable's pattern stands in, with those of `if let`,
    /// guards and `let … else`: without them the variable doesn't exist.
    pub(super) fn home(&self, local: rustc_middle::mir::Local) -> Vec<Step> {
        let Some(id) = self.declared.get(&local) else { return vec![] };
        // (A `let` inside a guard or a condition is there before the arm is chosen.)
        let own = |a: &SourceArm| self.tcx.hir_parent_iter(*id).take_while(|(p, _)| *p != a.branch).any(|(_, n)| matches!(n, Node::LetStmt(_)));
        let inside = crate::facts::enclosing_arms(self.tcx, *id, false);
        crate::facts::enclosing_arms(self.tcx, *id, true).into_iter().filter(|a| inside.contains(a) || !own(a)).map(Step::Arm).collect()
    }
    /// The variable exists on the ways to this point.
    pub(super) fn exists(&self, local: rustc_middle::mir::Local, at: Location, to: Option<Location>) -> bool {
        let home = self.home(local);
        if home.is_empty() { return true; }
        let here = self.steps(at, to);
        home.iter().all(|s| here.contains(s) || matches!(s, Step::Arm(a) if matches!(self.tcx.hir_node(a.branch), Node::Expr(e) if matches!(e.kind, ExprKind::Match(_, arms, _) if arms.len() < 2))))
    }
    pub(super) fn exists_at(&self, local: rustc_middle::mir::Local, ev: &Ev) -> bool {
        self.exists(local, Self::site(ev), ev.occurrence.successor.filter(|_| ev.occurrence.exit.is_none()))
    }
    /// It is what a guard on this row does itself: done whenever its pattern fits.
    pub(super) fn in_a_guard(&self, ev: &Ev, row: usize) -> bool {
        use crate::row_space::RowOf;
        let at = Self::site(ev);
        if self.body[at.block].statements.get(at.statement_index).is_some_and(|s| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if self.body.local_decls[a.0.local].is_ref_for_guard())) { return true; }
        let span = self.body.source_info(at).span.source_callsite();
        matches!(ev.fact, crate::facts::Fact::Borrow { .. } | crate::facts::Fact::Copy { .. }) && self.facts.switches.iter().filter_map(|s| s.branch).any(|b| match self.tcx.hir_node(b) {
            Node::Expr(e) => matches!(e.kind, ExprKind::Match(_, arms, MatchSource::Normal) if arms.iter().filter_map(|a| a.guard).any(|g| self.tcx.row_of(g.span.source_callsite()).0 == row && g.span.source_callsite().contains(span) && !matches!(g.kind, ExprKind::Binary(op, ..) if op.node.is_lazy()))),
            _ => false,
        })
    }
    /// The variants whose `match` arms these variables belong to, as written: `Some`, `Shape::Circle`.
    pub(super) fn arms_of(&self, locals: &[rustc_middle::mir::Local]) -> Vec<String> {
        let mut out: Vec<(usize, String)> = vec![];
        for l in locals {
            let name = self.home(*l).first().and_then(|s| {
                let Step::Arm(a) = s else { return None };
                let Node::Expr(e) = self.tcx.hir_node(a.branch) else { return None };
                let ExprKind::Match(_, arms, MatchSource::Normal) = e.kind else { return None };
                let text = self.tcx.sess.source_map().span_to_snippet(arms.get(a.index)?.pat.span).ok()?;
                let head = text.split(['(', '{']).next()?.trim().to_owned();
                (!text.contains('|') && !head.is_empty() && head.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':')).then_some((a.index, head))
            });
            let Some(name) = name else { return vec![] };
            if !out.contains(&name) { out.push(name); }
        }
        out.into_iter().map(|x| x.1).collect()
    }
    /// The test whose pattern binds this variable, in words.
    pub(super) fn tested_by(&self, local: rustc_middle::mir::Local) -> &'static str {
        match self.home(local).first() {
            Some(Step::Arm(a)) => match self.tcx.hir_node(a.branch) {
                Node::Expr(e) => match e.kind { ExprKind::Match(..) => "the match", ExprKind::If(..) => "the if let", ExprKind::Loop(..) => "the while let", _ => "this line" },
                _ => "this line",
            },
            _ => "this line",
        }
    }
    /// A variable only the compiler wrote: what `?` binds.
    pub(super) fn hidden(&self, local: rustc_middle::mir::Local) -> bool {
        let Some(id) = self.declared.get(&local) else { return false };
        self.tcx.hir_parent_iter(*id).take(4).any(|(p, n)| matches!(n, Node::Arm(_)) && self.tcx.hir_parent_iter(p).next().is_some_and(|(_, m)|
            matches!(m, Node::Expr(e) if matches!(e.kind, ExprKind::Match(_, _, MatchSource::TryDesugar(_))))))
    }
    /// The event is in one arm of the value a `let` waits for: is it an arm
    /// of a `match`?
    pub(super) fn inside_value(&self, ev: &Ev, span: rustc_span::Span) -> Option<bool> {
        self.steps_of(ev).iter().rev().find_map(|s| {
            let Step::Arm(a) = s else { return None };
            let Node::Expr(e) = self.tcx.hir_node(a.branch) else { return matches!(self.tcx.hir_node(a.branch), Node::LetStmt(l) if span.contains(l.span) && l.span != span).then_some(false) };
            // (Behind the match its arms are over.)
            if !span.contains(e.span) { return None; }
            if !e.span.source_callsite().contains(self.body.source_info(Self::site(ev)).span.source_callsite()) { return Some(false); }
            match e.kind { ExprKind::Match(_, _, MatchSource::Normal) => Some(true), ExprKind::If(..) => Some(false), _ => None }
        })
    }
    /// Where the ways go on from a point.
    pub(super) fn next_of(&self, p: Point) -> Vec<Location> {
        match p.1 {
            Some(to) => vec![to.start_location()],
            None if p.0.statement_index < self.body[p.0.block].statements.len() => vec![p.0.successor_within_block()],
            None => self.executable(p.0.block).into_iter().map(|b| b.start_location()).collect(),
        }
    }
    /// Can `to` be reached from just behind `from` without one of `avoid`?
    pub(super) fn goes_on(&self, from: Point, to: Location, avoid: &[Point]) -> bool {
        self.next_of(from).into_iter().any(|s| self.slips(s, to, avoid))
    }
    /// A guard of the match stands on this row: other ways than its arm's can
    /// have run it.
    pub(super) fn guard_on(&self, branch: HirId, row: usize) -> bool {
        use crate::row_space::RowOf;
        matches!(self.tcx.hir_node(branch), Node::Expr(e) if matches!(e.kind, ExprKind::Match(_, arms, _) if arms.iter().filter_map(|a| a.guard)
            .any(|g| (self.tcx.row_of(g.span.source_callsite()).0..=self.tcx.end_row_of(g.span.source_callsite()).0).contains(&row))))
    }
    /// The function's end can come from here.
    pub(super) fn returns(&self, from: Location) -> bool {
        self.body.basic_blocks.iter_enumerated().filter(|(_, d)| matches!(d.terminator().kind, TerminatorKind::Return | TerminatorKind::TailCall { .. })).any(|(b, _)| self.can_reach(from, self.body.terminator_loc(b)))
    }
    /// From here the loop's test can't come again: the way leaves the loop.
    fn leaves(&self, a: SourceArm, at: Location) -> bool {
        !self.facts.switches.iter().filter(|s| s.branch == Some(a.branch)).any(|s| self.can_reach(at, s.edge.switch))
    }
    /// A guard can still refuse an arm whose pattern fits: the last test
    /// doesn't tell which arm ran.
    pub(super) fn guarded(&self, branch: HirId) -> bool {
        matches!(self.tcx.hir_node(branch), Node::Expr(e) if matches!(e.kind, ExprKind::Match(_, arms, _) if arms.iter().any(|a| a.guard.is_some())))
    }
    /// These outcomes of one test, in words.
    pub(super) fn arms_name(&self, branch: HirId, arms: &std::collections::BTreeSet<usize>, row: usize, at: Location) -> Option<String> {
        let one = |index: usize| SourceArm { branch, index };
        if let [i] = arms.iter().copied().collect::<Vec<_>>()[..] { return self.name(Step::Arm(one(i)), row, at); }
        if arms.len() > 3 { return None; }
        let names = arms.iter().map(|i| self.arm_pattern(one(*i))).collect::<Option<Vec<_>>>()?;
        let (end, front) = names.split_last()?;
        // (The rule for a loop this place isn't in is the one of `name`.)
        self.name(Step::Arm(one(*arms.iter().next()?)), row, at)?;
        let below = matches!(self.tcx.hir_node(branch), Node::Expr(e) if { use crate::row_space::RowOf; self.tcx.end_row_of(e.span.source_callsite()).0 < row });
        Some(if below { format!("When the {} or {end} arm ran, ", front.join(", ")) } else { format!("In the {} and {end} arms, ", front.join(", ")) })
    }

    /// On a line of a condition that goes on below, only its parts down to there
    /// are decided: they say what way this is.
    pub(super) fn so_far(&self, branch: HirId, index: usize, row: usize) -> Option<Option<String>> {
        use crate::row_space::RowOf;
        let Node::Expr(e) = self.tcx.hir_node(branch) else { return None };
        let ExprKind::If(cond, ..) = e.kind else { return None };
        let rows = |e: &rustc_hir::Expr<'_>| { let s = e.span.source_callsite(); (self.tcx.row_of(s).0, self.tcx.end_row_of(s).0) };
        let (from, to) = rows(cond);
        if row < from || row >= to { return None; }
        let (mut parts, mut rest) = (vec![], cond.peel_drop_temps());
        while let ExprKind::Binary(op, l, r) = rest.kind { if op.node != rustc_hir::BinOpKind::And { break; } parts.push(r); rest = l.peel_drop_temps(); }
        parts.push(rest);
        parts.reverse();
        let done: Vec<_> = parts.into_iter().filter(|p| rows(p).1 <= row).collect();
        let last = rows(done.last()?).1;
        if let [one] = done[..] { if let ExprKind::Let(l) = one.kind {
            let verb = if index == 0 { "matches" } else { "doesn’t match" };
            return Some(Some(match (self.quote(l.init.span), self.quote(l.pat.span)) {
                (Some(init), Some(pat)) if from == row => format!("When {init} {verb} {pat}, "),
                (_, Some(pat)) => format!("When {pat} {verb} on L{}, ", self.line(from)?),
                _ => format!("When the let on L{} {verb}, ", self.line(from)?),
            }));
        } }
        let value = index == 0;
        Some(Some(if from == last { format!("When the condition on L{} is {value}, ", self.line(from)?) } else { format!("When the condition on L{} to L{} is {value}, ", self.line(from)?, self.line(last)?) }))
    }
    /// How the condition of an `if` is called without its words: "this
    /// condition", "the second condition"; and its lines, if it has several.
    fn which_condition(&self, s: Step, tested: usize, row: usize) -> (String, Option<(usize, usize)>) {
        use crate::row_space::RowOf;
        let span = |b: HirId| match self.tcx.hir_node(b) { Node::Expr(e) => match e.kind { ExprKind::If(c, ..) if !e.span.from_expansion() => Some(c.peel_drop_temps().span.source_callsite()), _ => None }, _ => None };
        let plain = ("this condition".to_owned(), None);
        let Step::Arm(a) = s else { return plain };
        let Some(own) = span(a.branch) else { return plain };
        let last = self.tcx.end_row_of(own).0;
        // (A line of the condition says "this" only of itself.)
        let whole = if last > tested { self.line(tested).zip(self.line(last)) } else { None };
        let mut all: Vec<rustc_span::Span> = vec![];
        for b in self.facts.switches.iter().filter_map(|s| s.branch) { if let Some(s) = span(b) { if self.tcx.row_of(s).0 == tested && !all.contains(&s) { all.push(s); } } }
        all.sort_by_key(|s| s.lo());
        match all.iter().position(|s| *s == own).filter(|_| all.len() > 1) {
            Some(i) => (format!("the {} condition", ["first", "second", "third", "fourth"].get(i).copied().unwrap_or("last")), whole),
            None => ("this condition".into(), whole),
        }
    }
    /// Several tests lead into this arm, and this place comes behind only some
    /// of them: which. (`Some(None)`: it can't be said shortly.)
    pub(super) fn one_way_in(&self, branch: HirId, index: usize, spot: Point, row: usize) -> Option<Option<String>> {
        let ins: Vec<Point> = self.facts.switches.iter().filter(|s| s.branch == Some(branch) && s.arm == Some(index)).map(|s| (s.edge.switch, Some(s.edge.successor))).collect();
        let behind: Vec<Point> = ins.iter().copied().filter(|i| *i == spot || !ins.contains(&spot) && self.goes_on(*i, spot.1.map_or(spot.0, |b| b.start_location()), &[])).collect();
        if behind.is_empty() || behind.len() == ins.len() { return None; }
        let [(at, Some(to))] = behind[..] else { return Some(None) };
        Some(self.name(Step::Test(at.block, to), row, at))
    }
    /// The event is what a test further up decides, before any code of the
    /// source runs on that way: the row of the test.
    pub(super) fn decided_above(&self, ev: &Ev, row: usize) -> Option<usize> {
        use crate::row_space::RowOf;
        use rustc_middle::mir::StatementKind as S;
        let mut at = Self::site(ev);
        for _ in 0..20 {
            // (A guard's borrow lasts until the arm is entered: rustc reads it there.)
            let quiet = |s: &S<'_>| !matches!(s, S::FakeRead(f) if f.0 == rustc_middle::mir::FakeReadCause::ForGuardBinding) && matches!(s, S::StorageLive(_) | S::StorageDead(_) | S::FakeRead(..) | S::PlaceMention(_) | S::Nop | S::AscribeUserType(..));
            // (On the edge itself, or behind it before anything is done.)
            let end = self.body.terminator_loc(at.block);
            let on = at == end && matches!(self.body[at.block].terminator().kind, TerminatorKind::SwitchInt { .. });
            if !on && !self.body[at.block].statements.iter().take(at.statement_index + 1).all(|s| quiet(&s.kind)) { return None; }
            if !on && at == end && !matches!(self.body[at.block].terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. } | TerminatorKind::FalseUnwind { .. }) { return None; }
            let from = if on { at.block } else { let [p] = self.preds(at.block)[..] else { return None }; p };
            match self.body[from].terminator().kind {
                TerminatorKind::SwitchInt { ref discr, .. } => {
                    // (A test over several lines is decided where its last value is made.)
                    let of = |i: rustc_middle::mir::SourceInfo| self.tcx.row_of(i.span.source_callsite()).0;
                    let made = discr.place().filter(|d| !self.facts.bindings.locals.contains_key(&d.local)).into_iter().flat_map(|d| self.body.basic_blocks.iter().flat_map(move |b| {
                        let call = matches!(&b.terminator().kind, TerminatorKind::Call { destination, .. } if destination.local == d.local).then(|| b.terminator().source_info);
                        b.statements.iter().filter(move |s| matches!(&s.kind, S::Assign(a) if a.0.local == d.local)).map(|s| s.source_info).chain(call)
                    })).map(of).filter(|r| *r < row).max();
                    let tested = made.unwrap_or(0).max(of(self.body[from].terminator().source_info));
                    return (tested < row).then_some(tested);
                }
                TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. } | TerminatorKind::FalseUnwind { .. } => at = self.body.terminator_loc(from),
                _ => return None,
            }
        }
        None
    }
    fn quote(&self, span: rustc_span::Span) -> Option<String> {
        if span.from_expansion() { return None; }
        let s = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        (s.chars().count() <= 32 && !s.contains('\n')).then_some(s)
    }

    fn arm_pattern(&self, a: SourceArm) -> Option<String> {
        let Node::Expr(e) = self.tcx.hir_node(a.branch) else { return None };
        let ExprKind::Match(_, arms, MatchSource::Normal) = e.kind else { return None };
        let arm = arms.get(a.index)?;
        let text = self.quote(arm.pat.span)?;
        // The same pattern twice: told apart by its line.
        let twin = arms.iter().filter(|b| self.quote(b.pat.span).as_ref() == Some(&text)).count() > 1;
        if twin {
            use crate::row_space::RowOf;
            return Some(format!("{text} (L{})", self.line(self.tcx.row_of(arm.span).0)?));
        }
        Some(text)
    }

    pub(super) fn name(&self, step: Step, row: usize, at: Location) -> Option<String> {
        let tcx = self.tcx;
        let tested = self.test_row(step)?;
        let here = tested == row;
        let on = if here { String::new() } else { format!(" on L{}", self.line(tested)?) };
        let (which, whole) = self.which_condition(step, tested, row);
        let a = match step {
            Step::Arm(a) => a,
            // A plain yes/no test: `stop && ...`.
            Step::Test(b, to) => {
                let TerminatorKind::SwitchInt { discr, targets } = &self.body[b].terminator().kind else { return None };
                // The way on from a `for` loop's hidden test that has an element.
                if self.facts.switches.iter().any(|s| s.edge.switch.block == b && s.edge.successor != to
                    && s.branch.zip(s.arm).is_some_and(|(branch, index)| self.no_more(SourceArm { branch, index }))) { return Some("On each pass, ".into()); }
                if let Some(s) = self.let_in_chain(b, to, here, &on) { return Some(s).filter(|s| !s.is_empty()); }
                // (A pattern's test isn't a condition: `(x, false)` says nothing by itself.)
                let test = tcx.hir_node(self.body.location_to_hir_id(self.body.terminator_loc(b)));
                if !matches!(test, Node::Expr(x) if x.span == self.body[b].terminator().source_info.span && tcx.typeck(x.hir_id.owner.def_id).expr_ty_opt(x).is_some_and(|t| t.is_bool())) { return None; }
                if !here || !discr.ty(&self.body.local_decls, tcx).is_bool() || targets.target_for_value(0) == targets.target_for_value(1) { return None; }
                let c = self.quote(self.test_span(step)?)?;
                return Some(format!("When {c} is {}, ", to != targets.target_for_value(0)));
            }
        };
        // Inside a loop this event isn't in, the test has run many times.
        let around: Vec<HirId> = tcx.hir_parent_id_iter(self.body.location_to_hir_id(at)).collect();
        let foreign = tcx.hir_parent_iter(a.branch).take_while(|(_, n)| !matches!(n, Node::Expr(e) if matches!(e.kind, ExprKind::Closure(..))))
            .any(|(id, n)| matches!(n, Node::Expr(e) if matches!(e.kind, ExprKind::Loop(..))) && !around.contains(&id) && self.body.location_to_hir_id(at) != id);
        match tcx.hir_node(a.branch) {
            Node::LetStmt(l) => {
                if foreign { return None; }
                let pat = self.quote(l.pat.span)?;
                Some(if a.index == 0 { format!("When {pat} doesn’t match{on}, ") } else { format!("When {pat} matches{on}, ") })
            }
            Node::Expr(e) => match e.kind {
                ExprKind::Loop(_, _, LoopSource::While, _) => Some(if a.index != 0 { self.behind_loop(a)? } else if self.leaves(a, at) { format!("When the loop{on} runs, ") } else { "On each pass, ".into() }),
                ExprKind::Match(_, _, MatchSource::ForLoopDesugar) => Some(if self.no_more(a) { self.behind_loop(a)? } else if self.leaves(a, at) { format!("When the loop{on} runs, ") } else { "On each pass, ".into() }),
                _ if foreign => None,
                ExprKind::Match(operand, arms, MatchSource::TryDesugar(_)) => {
                    if !here { return None; }
                    let leaves = matches!(arms.get(a.index)?.body.kind, ExprKind::Ret(_) | ExprKind::Break(..));
                    let row_of = Some(tested);
                    let mut others: Vec<HirId> = self.facts.switches.iter().filter_map(|s| s.branch).filter(|b| *b != a.branch
                        && matches!(tcx.hir_node(*b), Node::Expr(x) if matches!(x.kind, ExprKind::Match(_, _, MatchSource::TryDesugar(_))))
                        && self.test_row(Step::Arm(SourceArm { branch: *b, index: 0 })) == row_of).collect();
                    others.dedup();
                    let which = if others.is_empty() { "?".to_owned() } else {
                        // `f(x)?` : the desugared operand is `branch(f(x))`.
                        let ExprKind::Call(_, [inner]) = operand.kind else { return None };
                        format!("{}?", self.quote(inner.span)?)
                    };
                    Some(if leaves { format!("When {which} returns early{on}, ") } else { format!("When {which} succeeds{on}, ") })
                }
                ExprKind::Match(..) => {
                    use crate::row_space::RowOf;
                    let p = self.arm_pattern(a)?;
                    let ExprKind::Match(_, arms, _) = e.kind else { return None };
                    let own = self.tcx.row_of(arms.get(a.index)?.span).0;
                    // (Below the match no line is in the arm any more.)
                    if self.tcx.end_row_of(e.span.source_callsite()).0 < row { return Some(if p.contains("(L") { format!("When the {p} arm ran, ") } else { format!("When the {p} arm on L{} ran, ", self.line(own)?) }); }
                    Some(if own == row || p.contains("(L") { format!("In the {p} arm, ") } else { format!("In the {p} arm on L{}, ", self.line(own)?) })
                }
                ExprKind::If(cond, ..) => {
                    let cond = cond.peel_drop_temps();
                    if here && whole.is_none() && self.overtaken(cond, row) { return Some(format!("When {which} was {}, ", a.index == 0)); }
                    if let ExprKind::Let(l) = cond.kind {
                        let verb = if a.index == 0 { "matches" } else { "doesn’t match" };
                        return Some(match (self.quote(l.init.span), self.quote(l.pat.span)) {
                            (Some(init), Some(pat)) if here => format!("When {init} {verb} {pat}, "),
                            _ => format!("When the if let{on} {verb}, "),
                        });
                    }
                    // (The test inside `assert!` isn't in the source.)
                    if cond.span.from_expansion() || e.span.from_expansion() { return None; }
                    let value = a.index == 0;
                    Some(match self.quote(cond.span) {
                        Some(c) if here => format!("When {c} is {value}, "),
                        _ if here && whole.is_none() => format!("When {which} is {value}, "),
                        _ => match whole { Some((a, z)) => format!("When the condition on L{a} to L{z} is {value}, "), None => format!("When {}{on} is {value}, ", which.replacen("this ", "the ", 1)) },
                    })
                }
                ExprKind::Binary(op, lhs, _) => {
                    let value = op.node == rustc_hir::BinOpKind::And;
                    Some(match self.quote(lhs.span).filter(|_| here) {
                        Some(c) => format!("When {c} is {value}, "),
                        None => format!("When the left side{on} is {value}, "),
                    })
                }
                _ => None,
            },
            _ => None,
        }
    }
}

/// A `break` or `continue` somewhere in this code: the way goes on below.
struct Jumps(bool);
impl<'h> rustc_hir::intravisit::Visitor<'h> for Jumps {
    fn visit_expr(&mut self, e: &'h rustc_hir::Expr<'h>) {
        self.0 |= matches!(e.kind, ExprKind::Break(..) | ExprKind::Continue(..));
        rustc_hir::intravisit::walk_expr(self, e);
    }
}
