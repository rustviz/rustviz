//! A heading names one test: the last one before the event. Reaching it
//! implies the tests before it, so nothing is lost, and two moments are
//! never joined. Its source text is quoted only on its own row; elsewhere a
//! name could mean another variable, or an older value.
use super::*;
use rustc_hir::{ExprKind, HirId, LoopSource, MatchSource, Node};
use rustc_utils::BodyExt;

fn same(a: &[SourceArm], b: &[SourceArm]) -> bool { a == b }

impl<'tcx> Account<'_, 'tcx> {
    /// The arms every way to this event has taken, outer first.
    pub(super) fn arms_of(&self, ev: &Ev) -> Vec<SourceArm> {
        let at = ev.occurrence.exit.unwrap_or(ev.occurrence.at);
        let mut arms = self.required.get(&at.block).cloned().unwrap_or_default();
        if ev.occurrence.exit.is_none() {
            if let Some(a) = self.facts.entered(at, ev.occurrence.successor).filter(|a| !arms.contains(a)) { arms.push(a); }
        }
        arms
    }

    /// Per row, the arms all of its code is in and whose test is on an
    /// earlier row: the reader has passed them.
    pub(super) fn row_arms(&self) -> BTreeMap<usize, Vec<SourceArm>> {
        let mut out: BTreeMap<usize, Option<Vec<SourceArm>>> = BTreeMap::new();
        let mut add = |row: usize, arms: Vec<SourceArm>| {
            let slot = out.entry(row).or_insert(None);
            match slot { None => *slot = Some(arms), Some(old) => old.retain(|a| arms.contains(a)) }
        };
        for row in &self.facts.rows {
            for ev in &row.facts {
                if ev.drop_route == crate::facts::DropRoute::Unwind { continue; }
                add(row.line, self.arms_of(ev));
            }
            for at in &row.provenance_points {
                add(row.line, self.required.get(&at.block).cloned().unwrap_or_default());
            }
        }
        out.into_iter().map(|(row, arms)| {
            let mut arms = arms.unwrap_or_default();
            arms.retain(|a| self.test_row(*a).is_some_and(|r| r < row));
            (row, arms)
        }).collect()
    }

    /// The row of the test that picks this arm.
    fn test_row(&self, a: SourceArm) -> Option<usize> {
        use crate::row_space::RowOf;
        let span = match self.tcx.hir_node(a.branch) {
            Node::Expr(e) => match e.kind {
                ExprKind::If(c, ..) => c.span,
                ExprKind::Match(s, ..) => s.span,
                _ => e.span,
            },
            Node::LetStmt(l) => l.span,
            _ => return None,
        };
        Some(self.tcx.row_of(span.source_callsite()).0)
    }

    fn quote(&self, span: rustc_span::Span) -> Option<String> {
        if span.from_expansion() { return None; }
        let s = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        (s.chars().count() <= 32 && !s.contains('\n')).then_some(s)
    }

    /// Sets of ways that together are every way shrink to what they share.
    fn merge(&self, mut ways: Vec<Vec<SourceArm>>) -> Vec<Vec<SourceArm>> {
        loop {
            let mut once: Vec<Vec<SourceArm>> = vec![];
            for w in ways {
                if !once.iter().any(|o| same(o, &w)) { once.push(w); }
            }
            // What happens on the common way needs no word about an arm of it.
            let kept: Vec<_> = once.iter().filter(|w| !once.iter().any(|o| o.len() < w.len() && w.starts_with(o))).cloned().collect();
            ways = kept;
            let full = ways.iter().find_map(|w| {
                let (last, prefix) = w.split_last()?;
                let live = self.live_arms(last.branch);
                live.iter().all(|&index| ways.iter().any(|o| o.split_last()
                    .is_some_and(|(l, p)| same(p, prefix) && *l == SourceArm { branch: last.branch, index })))
                    .then(|| (prefix.to_vec(), last.branch))
            });
            let Some((prefix, branch)) = full else { return ways };
            ways.retain(|w| !w.split_last().is_some_and(|(l, p)| l.branch == branch && same(p, &prefix)));
            ways.push(prefix);
        }
    }

    fn live_arms(&self, branch: HirId) -> std::collections::BTreeSet<usize> {
        let dead = self.facts.dead_arms.get(&branch);
        self.facts.switches.iter().filter(|s| s.branch == Some(branch)).filter_map(|s| s.arm)
            .filter(|a| !dead.is_some_and(|d| d.contains(a))).collect()
    }

    /// The heading for these ways: `Some("")` if they are every way, `None`
    /// if there is no short true name.
    pub(super) fn heading(&self, ways: Vec<Vec<SourceArm>>, row: usize, at: Location) -> Option<String> {
        let ways = self.merge(ways);
        if ways.iter().any(Vec::is_empty) { return Some(String::new()); }
        let last: Vec<SourceArm> = ways.iter().map(|w| *w.last().unwrap()).collect();
        if let [one] = last.as_slice() { return self.name(*one, row, at); }
        if last.len() > 3 || last.iter().any(|a| a.branch != last[0].branch) { return None; }
        let arms: Option<Vec<String>> = last.iter().map(|a| self.arm_pattern(*a)).collect();
        let mut arms = arms?;
        let end = arms.pop()?;
        Some(format!("In the {} and {end} arms, ", arms.join(", ")))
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

    fn name(&self, a: SourceArm, row: usize, at: Location) -> Option<String> {
        let tcx = self.tcx;
        let here = self.test_row(a)? == row;
        let on = if here { String::new() } else { format!(" on L{}", self.line(self.test_row(a)?)?) };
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
                ExprKind::Loop(_, _, LoopSource::While, _) => Some(if a.index == 0 { "On each pass, " } else { "After the loop, " }.into()),
                ExprKind::Match(_, arms, MatchSource::ForLoopDesugar) => {
                    let binds = arms.get(a.index)?.pat.walk_short_binds();
                    Some(if binds { "On each pass, " } else { "After the last pass, " }.into())
                }
                _ if foreign => None,
                ExprKind::Match(operand, arms, MatchSource::TryDesugar(_)) => {
                    let leaves = matches!(arms.get(a.index)?.body.kind, ExprKind::Ret(_) | ExprKind::Break(..));
                    let row_of = self.test_row(a);
                    let mut others: Vec<HirId> = self.facts.switches.iter().filter_map(|s| s.branch).filter(|b| *b != a.branch
                        && matches!(tcx.hir_node(*b), Node::Expr(x) if matches!(x.kind, ExprKind::Match(_, _, MatchSource::TryDesugar(_))))
                        && self.test_row(SourceArm { branch: *b, index: 0 }) == row_of).collect();
                    others.dedup();
                    let which = if others.is_empty() { "?".to_owned() } else {
                        // `f(x)?` : the desugared operand is `branch(f(x))`.
                        let ExprKind::Call(_, [inner]) = operand.kind else { return None };
                        format!("{}?", self.quote(inner.span)?)
                    };
                    Some(if leaves { format!("When {which} returns early{on}, ") } else { format!("When {which} succeeds{on}, ") })
                }
                ExprKind::Match(..) => {
                    let p = self.arm_pattern(a)?;
                    Some(if here || self.line(row).is_some() { format!("In the {p} arm, ") } else { return None })
                }
                ExprKind::If(cond, ..) => {
                    let cond = cond.peel_drop_temps();
                    if let ExprKind::Let(l) = cond.kind {
                        let verb = if a.index == 0 { "matches" } else { "doesn’t match" };
                        return Some(match (self.quote(l.init.span), self.quote(l.pat.span)) {
                            (Some(init), Some(pat)) if here => format!("When {init} {verb} {pat}, "),
                            _ => format!("When the if let{on} {verb}, "),
                        });
                    }
                    let value = a.index == 0;
                    Some(match self.quote(cond.span) {
                        Some(c) if here => format!("When {c} is {value}, "),
                        _ if here => format!("When this condition is {value}, "),
                        _ => format!("When the condition{on} is {value}, "),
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

trait Binds { fn walk_short_binds(&self) -> bool; }
impl Binds for rustc_hir::Pat<'_> {
    /// The `Some(x)` arm of a `for` loop's hidden match, by its shape.
    fn walk_short_binds(&self) -> bool {
        matches!(self.kind, rustc_hir::PatKind::Struct(_, [_, ..], _) | rustc_hir::PatKind::TupleStruct(_, [_, ..], _))
    }
}
