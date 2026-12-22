//! A release on the last test of a lazy guard is conditional on reaching
//! that test. Match the HIR evaluation order to every normal MIR outcome.
//! A shortcut may enter the body with the same loan still alive.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{self as hir, ExprKind};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Next {
    Test(Location),
    Accept,
    Reject,
}

struct Test {
    at: Location,
    to: [Location; 2],
    outcome: [Next; 2],
}

struct Flow {
    view: Location,
    binding: Named,
    line: usize,
    arm: usize,
    pattern: rustc_span::Span,
    body: rustc_span::Span,
    tests: Vec<Test>,
    ends: BTreeSet<Location>,
    entry: Location,
    retire: Location,
    rejected: Vec<(Location, Location)>,
    successes: Vec<Location>,
}

#[derive(Serialize)]
pub(in super::super) struct Release {
    pub(in super::super) line: usize,
    pub(in super::super) arm: usize,
    #[serde(serialize_with = "location")]
    view: Location,
    #[serde(serialize_with = "location")]
    entry: Location,
    #[serde(serialize_with = "location")]
    retire: Location,
    #[serde(serialize_with = "locations")]
    tests: Vec<Location>,
    #[serde(serialize_with = "locations")]
    successes: Vec<Location>,
    pub(in super::super) operands: Option<[(Named, bool); 2]>,
}

impl Compiler<'_, '_> {
    // Descend in reverse evaluation order. Each leaf is the unique
    // bool switch for this exact expression. Only a lazy operator or a
    // negation can change where its result leads.
    fn guard_tree(
        &self,
        e: &hir::Expr<'_>,
        mut outcome: [Next; 2],
        tests: &mut Vec<Test>,
    ) -> Option<Next> {
        if e.span.is_dummy() || e.span.from_expansion() {
            return None;
        }
        match e.kind {
            ExprKind::Unary(hir::UnOp::Not, inner) => {
                self.guard_tree(inner, [outcome[1], outcome[0]], tests)
            }
            ExprKind::Binary(op, left, right)
                if matches!(op.node, hir::BinOpKind::And | hir::BinOpKind::Or) =>
            {
                let rhs_if = op.node == hir::BinOpKind::And;
                outcome[usize::from(rhs_if)] = self.guard_tree(right, outcome, tests)?;
                self.guard_tree(left, outcome, tests)
            }
            _ => {
                let (at, to) = self.guard_switch(e)?;
                tests.push(Test { at, to, outcome });
                Some(Next::Test(at))
            }
        }
    }

    // Reach the body without crossing another test, an early exit
    // or a retirement of the matched reference.
    fn guard_entry(
        &self,
        mut at: Location,
        body: rustc_span::Span,
        ends: &BTreeSet<Location>,
    ) -> Option<Location> {
        for _ in 0..=self.next.len() {
            if ends.contains(&at) {
                return None;
            }
            let span = self.mir.source_info(at).span.source_callsite();
            if !span.is_dummy() && !span.is_empty() && body.contains(span) {
                return Some(at);
            }
            at = self
                .next
                .get(&at)?
                .iter()
                .copied()
                .find(|&b| self.normal_step(at, b))?;
        }
        None
    }

    fn release_operands(&self, tests: &[Test]) -> Option<[(Named, bool); 2]> {
        let [a, b] = tests else { return None };
        let operand = |test: &Test, next: Next| {
            let take = test.outcome.iter().position(|&goal| goal == next)?;
            let Cue::Boolean { tested, value } = self.cue(test.at, test.to[take])? else {
                return None;
            };
            (value == (take == 1) && self.guard_input(&tested)).then_some((tested, value))
        };
        let left = operand(a, Next::Test(b.at))?;
        let right = operand(b, Next::Reject)?;
        (left.0.id != right.0.id && left.0.name != right.0.name).then_some([left, right])
    }

    // All syntax and MIR checks for a single attempted binding are
    // shared by loan releases and the later scope instructions.
    fn guard_flow(&self, p: &Proven, rows: &marks::Rows, scope: bool) -> Option<Flow> {
        let Fact::Borrow {
            loan: view_loan,
            usage: Some(BorrowUse::Guard { slot, .. }),
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(view)) = p.domain.witness else {
            return None;
        };
        if !matches!(view_loan.source.ty, Category::SharedRef | Category::MutRef) {
            return None;
        }
        let LocalInfo::User(BindingForm::RefForGuard(dst)) =
            self.mir.local_decls[slot.local].local_info()
        else {
            return None;
        };
        let (target, Rvalue::Ref(_, BorrowKind::Shared, from)) = self.assignment(view)? else {
            return None;
        };
        if target.as_local() != Some(slot.local)
            || from.as_local() != Some(*dst)
            || PlaceId::local(*dst) != view_loan.source.id
        {
            return None;
        }
        let which = p.execution.guard_attempt?;
        let hir::Node::Expr(expr) = self.tcx.hir_node(which.branch) else {
            return None;
        };
        let ExprKind::Match(_, arms, hir::MatchSource::Normal) = expr.kind else {
            return None;
        };
        let arm = arms.get(which.index)?;
        let guard = arm.guard?;
        if [arm.pat.span, guard.span, arm.body.span]
            .iter()
            .any(|s| s.is_dummy() || s.from_expansion())
            || !arm.pat.span.contains(self.mir.source_info(view).span)
            || !arm
                .pat
                .span
                .contains(self.mir.local_decls[*dst].source_info.span)
            || self.tcx.row_of(guard.span) != self.tcx.end_row_of(guard.span)
        {
            return None;
        }
        let line = rows.get(&self.tcx.row_of(guard.span).0)?.0;
        let mut tests = Vec::new();
        let Next::Test(first) = self.guard_tree(guard, [Next::Reject, Next::Accept], &mut tests)?
        else {
            return None;
        };
        tests.reverse();
        if tests.len() < 2 && !(scope && tests.len()==1 && view_loan.source.ty==Category::SharedRef
            && matches!(guard.kind,ExprKind::Path(_) | ExprKind::Unary(hir::UnOp::Not,_)))
            || tests.iter().map(|t| t.at).collect::<BTreeSet<_>>().len() != tests.len()
            || self.guard_retirement(view, &BTreeSet::from([first]))? != first
        {
            return None;
        }
        let ends = scope_exit::storage_ends(self.mir, *dst);
        let mut successes = Vec::new();
        let mut entry = None;
        let mut failure = None;
        let mut rejected = Vec::new();
        for t in &tests {
            for (to, outcome) in t.to.into_iter().zip(t.outcome) {
                match outcome {
                    Next::Test(next) => {
                        self.guard_retirement(to, &BTreeSet::from([next]))?;
                    }
                    Next::Reject => {
                        let stop = self.guard_retirement(to, &ends)?;
                        if failure.is_some_and(|s| s != stop) {
                            return None;
                        }
                        failure = Some(stop);
                        rejected.push((t.at, to));
                    }
                    Next::Accept => {
                        let start = self.guard_entry(to, arm.body.span, &ends)?;
                        if entry.is_some_and(|before| before != start) {
                            return None;
                        }
                        entry = Some(start);
                        successes.push(to);
                    }
                }
            }
        }
        let retire = failure?;
        let entry = entry?;
        if !self.prefix(view, retire) || !self.prefix(view, entry) {
            return None;
        }
        Some(Flow {
            view,
            binding: view_loan.source.clone(),
            line,
            arm: which.index,
            pattern: arm.pat.span,
            body: arm.body.span,
            tests,
            ends,
            entry,
            retire,
            rejected,
            successes,
        })
    }

    pub(super) fn guard_pair(
        &self,
        p: &Proven,
        rows: &marks::Rows,
    ) -> Option<(Named, guard_exits::GuardExits)> {
        let f = self.guard_flow(p, rows, true)?;
        let first = f.tests.first()?;
        let second = f.tests.get(1);
        let rhs_if = if let Some(right) = second {
            Some(first.outcome.iter().position(|&o| o==Next::Test(right.at))? == 1)
        } else {
            if f.ends.len()!=2 || !first.outcome.contains(&Next::Reject)
                || !first.outcome.contains(&Next::Accept) {
                return None;
            }
            None
        };
        let failure = f.retire;
        let (success, continuing) = match f.ends.len() {
            2 => (self.guard_retirement(f.entry, &f.ends)?, None),
            3 => {
                // The arm itself can return early. At the common closing
                // brace, distinguish the remaining successful continuation
                // from a guard failure. Require one real test, its actual
                // Boolean operand and all three distinct retirements.
                let at = self.mir.terminator_loc(f.entry.block);
                if f.entry.statement_index > at.statement_index
                    || !f.body.contains(self.mir.source_info(at).span)
                    || f.ends.iter().any(|e| e.block == at.block)
                {
                    return None;
                }
                let TerminatorKind::SwitchInt { targets, .. } = self.term(at)? else {
                    return None;
                };
                let yes = targets.target_for_value(1).start_location();
                let no = targets.target_for_value(0).start_location();
                let Cue::Boolean {
                    tested,
                    value: false,
                } = self.cue(at, no)?
                else {
                    return None;
                };
                if yes == no
                    || !self.guard_input(&tested)
                    || !self.real_edge(at, yes)
                    || !self.real_edge(at, no)
                    || self.next.get(&at)?.len() != 2
                {
                    return None;
                }
                let after = self.guard_retirement(no, &f.ends)?;
                let early = self.guard_retirement(yes, &f.ends)?;
                // All three StorageDead statements can share the
                // closing brace. Identify the return by its _0 write.
                let exits = self.retiring_sites(early, |row| rows.get(&row).map(|v| v.0))?;
                let &[(_, false, write)] = exits.as_slice() else {
                    return None;
                };
                if BTreeSet::from([after, early, failure]) != f.ends
                    || !self.prefix(yes, write)
                    || self.retiring_sites(after, Some).is_some()
                    || self.retiring_sites(failure, Some).is_some()
                    || !self.prefix(f.entry, after)
                    || !self.prefix(f.entry, early)
                {
                    return None;
                }
                (after, Some(tested))
            }
            _ => return None,
        };
        let span = self.mir.source_info(success).span;
        if success == failure
            || !span.source_equal(self.mir.source_info(failure).span)
            || !f.body.contains(span)
            || rows.get(&self.tcx.row_of(span).0)?.0 <= f.line
            || !f.ends.iter().all(|&at| self.prefix(f.view, at))
        {
            return None;
        }
        let pair = guard_exits::GuardExits {
            line: f.line,
            view: f.view,
            first: first.at,
            second: second.map(|t|format!("{:?}",t.at)),
            success,
            failure,
            rhs_if,
            passed: None,
            continuing,
            mutable: f.binding.ty == Category::MutRef,
            tests: f.tests.iter().map(|t| t.at).collect(),
            paths: f
                .tests
                .iter()
                .map(|test| {
                    test.outcome.map(|goal| match goal {
                        Next::Reject => "fail".into(),
                        Next::Accept => "pass".into(),
                        Next::Test(at) => format!("{at:?}"),
                    })
                })
                .collect(),
            targets: f
                .tests
                .iter()
                .map(|test| test.to.map(|at| format!("{at:?}")))
                .collect(),
        };
        Some((f.binding, pair))
    }

    fn guard_contrast(&self, p: &Proven, q: &Proven, rows: &marks::Rows) -> Option<Release> {
        let Fact::End { loan, .. } = q.fact() else {
            return None;
        };
        let MarkWitness::Edge(split, dead) = q.domain.witness else {
            return None;
        };
        let c = q.contrast.as_ref()?;
        if p.domain.body != q.domain.body
            || q.arm.is_some()
            || q.cue.is_some()
            || c.chain_test_line.is_some()
            || c.recipient.is_some()
            || c.use_at.is_some()
        {
            return None;
        }
        let f = self.guard_flow(p, rows, false)?;
        let (&issue, borrow) = self.bwf.borrow_set.location_map().get_index(loan.index?)?;
        if loan.receiver.as_ref() != Some(&f.binding)
            || borrow.assigned_place().as_local() != Some(f.binding.id.local)
            || self.at_issue(issue).as_ref() != Some(loan)
            || self.run(issue, f.view)? == 0
            || !f.pattern.contains(self.mir.source_info(issue).span)
            || f.rejected != [(split, dead)]
            || !self.ends(issue, loan, split, dead)
            || !self.prefix(split, f.retire)
            || !f.successes.contains(&c.other)
            || !f
                .successes
                .iter()
                .chain([&f.entry])
                .all(|&at| self.live_since(issue, loan.index, loan.region, at))
        {
            return None;
        }
        Some(Release {
            line: f.line,
            arm: f.arm,
            view: f.view,
            entry: f.entry,
            retire: f.retire,
            tests: f.tests.iter().map(|t| t.at).collect(),
            successes: f.successes,
            operands: self.release_operands(&f.tests),
        })
    }

    pub(super) fn short_guard_releases(
        &self,
        out: &mut [Proven],
        nodes: &[roxmltree::Node<'_, '_>],
        rows: &marks::Rows,
    ) {
        for i in 0..out.len() {
            let q = &out[i];
            if q.contrast.is_none() {
                continue;
            }
            let mut found = out.iter().filter_map(|p| self.guard_contrast(p, q, rows));
            let Some(guard) = found.next() else { continue };
            if found.next().is_some()
                || nodes
                    .get(q.node)
                    .and_then(|n| n.attribute("data-rv-line"))
                    .and_then(|s| s.parse().ok())
                    != Some(guard.line)
            {
                continue;
            }
            let q = &mut out[i];
            q.evidence.push_str(&format!(
                "; guard tests {:?}, success via {:?} to {:?}, failed binding ends at {:?}",
                guard.tests, guard.successes, guard.entry, guard.retire
            ));
            q.contrast.as_mut().unwrap().guard = Some(Box::new(guard));
        }
    }
}

// The release and continuation have different witnesses. Emit the
// entry claim on the same target only after the release survived layout.
// "It" must refer to the immediately preceding complete release.
pub(in super::super) fn continuations(
    out: &mut Vec<Proven>,
    first: usize,
    failed: &mut BTreeMap<usize, &'static str>,
) {
    let mut occupied = BTreeSet::new();
    for i in first..out.len() {
        let p = &out[i];
        let Some(guard) = p.contrast.as_ref().and_then(|c| c.guard.as_ref()) else {
            continue;
        };
        let Fact::End { loan, .. } = p.fact() else {
            failed.insert(p.node, "guard release without a loan");
            continue;
        };
        if !occupied.insert(p.node) || out[i + 1..].iter().any(|q| q.node == p.node) {
            failed.insert(p.node, "interleaved guard outcomes");
            continue;
        }
        let entry = Cut::Before(guard.entry);
        let mut domain = p.domain.clone();
        domain.witness = MarkWitness::Point(entry);
        out.push(Proven {
            execution: Default::default(),
            node: p.node,
            domain,
            context: vec![entry],
            route: vec![],
            order: p.order,
            arm: None,
            cue: None,
            both: None,
            expansion: None,
            capture: None,
            departure: None,
            last_read: None,
            approach: None,
            contrast: None,
            evidence: format!(
                "region '?{} remains live at {:?} via {:?}, release {i}",
                loan.region, guard.entry, guard.successes
            ),
            fact: Fact::Caption {
                label: captions::Label::GuardContinuation {
                    release: i,
                    issue: loan.issue.clone(),
                    arm: guard.arm,
                },
            },
        });
    }
}
