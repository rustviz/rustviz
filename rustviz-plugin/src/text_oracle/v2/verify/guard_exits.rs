//! The two StorageDead instructions for a guarded reference binding
//! can carry the same closing-brace span. Distinguish the failed guard
//! from completion of the arm by following the real switch targets.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{self as hir, ExprKind};

#[derive(Clone, Copy, Serialize)]
pub(in super::super) struct GuardExits {
    pub(in super::super) line: usize,
    #[serde(serialize_with = "location")]
    view: Location,
    #[serde(serialize_with = "location")]
    first: Location,
    #[serde(serialize_with = "location")]
    second: Location,
    #[serde(serialize_with = "location")]
    success: Location,
    #[serde(serialize_with = "location")]
    failure: Location,
    pub(in super::super) rhs_if: bool,
    // None denotes a limit on a failing edge, before the scope ends.
    pub(in super::super) passed: Option<bool>,
}

impl Compiler<'_, '_> {
    // After one selected decision, the next decision or the end
    // must follow without any further branch. Allow merged entries.
    pub(super) fn guard_retirement(&self, start: Location, ends: &BTreeSet<Location>) -> Option<Location> {
        let mut at = start;
        for _ in 0..=self.next.len() {
            if ends.contains(&at) {
                return Some(at);
            }
            let next = self
                .next
                .get(&at)?
                .iter()
                .copied()
                .find(|&next| self.real_edge(at, next))?;
            if !self.normal_step(at, next) {
                return None;
            }
            at = next;
        }
        None
    }

    fn operand_switch(&self, expr: &hir::Expr<'_>) -> Option<(Location, [Location; 2])> {
        if expr.span.from_expansion() || !matches!(expr.kind, ExprKind::Path(_)) {
            return None;
        }
        self.guard_switch(expr)
    }

    pub(super) fn guard_switch(&self, expr: &hir::Expr<'_>) -> Option<(Location, [Location; 2])> {
        if expr.span.is_dummy() || expr.span.from_expansion() {
            return None;
        }
        let mut switches = self
            .mir
            .basic_blocks
            .iter_enumerated()
            .filter_map(|(bb, block)| {
                let at = self.mir.terminator_loc(bb);
                let TerminatorKind::SwitchInt { discr, targets } = self.term(at)? else {
                    return None;
                };
                if block.is_cleanup
                    || !expr.span.source_equal(self.mir.source_info(at).span)
                    || !discr.ty(self.mir, self.tcx).is_bool()
                {
                    return None;
                }
                let edges = [0, 1].map(|v| targets.target_for_value(v).start_location());
                (edges[0] != edges[1] && edges.iter().all(|&to| self.real_edge(at, to)))
                    .then_some((at, edges))
            });
        let test = switches.next()?;
        switches.next().is_none().then_some(test)
    }

    fn guard_pair(&self, p: &Proven, rows: &marks::Rows) -> Option<(Named, GuardExits)> {
        let Fact::Borrow {
            loan,
            usage: Some(BorrowUse::Guard { slot, .. }),
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(view)) = p.domain.witness else {
            return None;
        };
        let LocalInfo::User(BindingForm::RefForGuard(dst)) =
            self.mir.local_decls[slot.local].local_info()
        else {
            return None;
        };
        let (tmp, Rvalue::Ref(_, BorrowKind::Shared, from)) = self.assignment(view)? else {
            return None;
        };
        if from.as_local() != Some(*dst)
            || tmp.as_local() != Some(slot.local)
            || loan.source.id != PlaceId::local(*dst)
            || loan.source.ty != Category::SharedRef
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
        let ExprKind::Binary(op, lhs, rhs) = guard.kind else {
            return None;
        };
        let rhs_if = match op.node {
            hir::BinOpKind::And => true,
            hir::BinOpKind::Or => false,
            _ => return None,
        };
        if arms.iter().filter(|a| a.guard.is_some()).count() != 1
            || [guard.span, arm.pat.span, arm.body.span]
                .iter()
                .any(|s| s.from_expansion())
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
        let (first, a) = self.operand_switch(lhs)?;
        let (second, b) = self.operand_switch(rhs)?;
        self.run(view, first)?;
        self.run(a[usize::from(rhs_if)], second)?;
        let ends = scope_exit::storage_ends(self.mir, *dst);
        if ends.len() != 2 {
            return None;
        }
        let success = self.guard_retirement(b[1], &ends)?;
        let failure = self.guard_retirement(b[0], &ends)?;
        let bypass = self.guard_retirement(a[usize::from(!rhs_if)], &ends)?;
        let span = self.mir.source_info(success).span;
        if success == failure
            || bypass != if rhs_if { failure } else { success }
            || !span.source_equal(self.mir.source_info(failure).span)
            || !arm.body.span.contains(span)
            || rows.get(&self.tcx.row_of(span).0)?.0 <= line
            || !ends.iter().all(|&at| self.prefix(view, at))
        {
            return None;
        }
        Some((
            loan.source.clone(),
            GuardExits {
                line,
                view,
                first,
                second,
                success,
                failure,
                rhs_if,
                passed: None,
            },
        ))
    }

    fn guard_input(&self, name: &Named) -> bool {
        let l = name.id.local;
        let mut info = self
            .mir
            .var_debug_info
            .iter()
            .filter(|d| d.name.as_str() == name.name);
        l.index() > 0
            && l.index() <= self.mir.arg_count
            && self.mir.local_decls[l].ty.is_bool()
            && name.id.projection.is_empty()
            && info.next().is_some_and(
                |d| matches!(d.value, VarDebugInfoContents::Place(q) if q.as_local() == Some(l)),
            )
            && info.next().is_none()
    }

    pub(super) fn guarded_scope_ends(&self, out: &mut [Proven], rows: &marks::Rows) {
        let mut edits = Vec::new();
        for p in out.iter() {
            let Some((name, pair)) = self.guard_pair(p, rows) else {
                continue;
            };
            let indices = |at| {
                let mut candidates = out.iter().enumerate().filter_map(|(i, q)| {
                    (q.domain.witness == MarkWitness::Point(Cut::At(at))
                        && q.execution.phrase.is_none() && q.execution.early_exits.is_empty()
                        && matches!(q.fact(), Fact::StorageEnd { initialized: Some(true), place, parameter: false }
                            if *place == name)).then_some(i)
                });
                let id = candidates.next()?;
                candidates.next().is_none().then_some(id)
            };
            let (Some(i), Some(j)) = (indices(pair.success), indices(pair.failure)) else {
                continue;
            };
            edits.push((
                i,
                GuardExits {
                    passed: Some(true),
                    ..pair
                },
            ));
            edits.push((
                j,
                GuardExits {
                    passed: Some(false),
                    ..pair
                },
            ));
            for (k, q) in out.iter().enumerate() {
                let MarkWitness::Edge(from, to) = q.domain.witness else {
                    continue;
                };
                if from != pair.second
                    || q.arm != Some((from, to))
                    || !matches!(q.fact(), Fact::DirectLimit{holder, limit:ReferenceLimitKind::Branch, ..}
                        if *holder == name)
                {
                    continue;
                }
                let Some(Cue::All(terms)) = q.cue() else {
                    continue;
                };
                let [(
                    _,
                    _,
                    Cue::Enum {
                        choice: Choice::Variant(_),
                        ..
                    },
                ), (
                    test,
                    _,
                    Cue::Boolean {
                        tested: left,
                        value,
                    },
                ), (
                    other,
                    _,
                    Cue::Boolean {
                        tested: right,
                        value: false,
                    },
                )] = terms.as_slice()
                else {
                    continue;
                };
                if *value == pair.rhs_if
                    && self.guard_input(left)
                    && self.guard_input(right)
                    && left.id != right.id
                    && left.name != right.name
                    && *test == format!("{:?}", pair.first)
                    && *other == format!("{:?}", pair.second)
                {
                    edits.push((k, pair));
                }
            }
        }
        for (i, pair) in edits {
            out[i].execution.guard_exits = Some(Box::new(pair));
        }
    }
}
