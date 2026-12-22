//! A cut at the join may include a loan from a sibling, even if a
//! different loan of the same local was released before this arm.
//! A cut on the other side of a pattern test is even less informative.
//! Sample the selected body up to, but not across, its normal Goto.
use super::*;
use crate::row_space::RowOf;
use roxmltree::Node;
use rustc_hir::{ExprKind, MatchSource};

impl<'a, 'tcx> State<'a, 'tcx> {
    pub(super) fn on_match_arm(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &Proven,
        proofs: &[Proven],
        nodes: &[Node<'_, '_>],
        rows: &marks::Rows,
    ) -> Option<(MarkWitness, Fact, String)> {
        let Fact::Access {
            place,
            access:
                Access::Constraint {
                    target,
                    mutable: true,
                    through: false,
                    entire: false,
                    guarded: false,
                    loan: k,
                    ..
                },
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Union(ws) = &p.domain.witness else {
            return None;
        };
        let [MarkWitness::Point(Cut::Before(old))] = ws.as_slice() else {
            return None;
        };
        if target != place
            || !place.id.projection.is_empty()
            || place.ty != Category::Value
            || c.exposed.contains(&place.id.local)
            || p.cue.is_some()
            || !p.context.is_empty()
            || p.execution.capture_loan.is_some()
            || !self.in_scope(*k, *old, false)
        {
            return None;
        }
        let n = *nodes.get(p.node())?;
        if n.attribute("data-rv-kind")? != "branch_line"
            || n.attribute("data-rv-state")? != "full_privilege"
            || n.has_attribute("data-rv-incoming")
        {
            return None;
        }
        let (expr, index) = arrivals::written_branch(c, n)?;
        let ExprKind::Match(_, arms, MatchSource::Normal) = expr.kind else {
            return None;
        };
        let arm = arms.get(index)?;
        if arm.guard.is_some() || !matches!(arm.body.kind, ExprKind::Block(..)) {
            return None;
        }
        let span = arm.body.span;
        let lo = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        let last = rows.get(&c.tcx.end_row_of(span).0)?.0;
        if hi != lo + 1
            || span.is_dummy()
            || span.from_expansion()
            || rows.get(&c.tcx.row_of(span).0)?.0 > lo
            || !(lo..=hi).contains(&last)
            || rows.get(&c.tcx.end_row_of(expr.span).0)?.0 < hi
        {
            return None;
        }
        // Prove the entire body as one straight normal block. The source
        // span of the final Goto must be exactly this HIR block. Exclude
        // even a second entry via an or-pattern clone.
        let mut blocks = c.mir.basic_blocks.iter_enumerated().filter_map(|(bb, b)| {
            let end = c.mir.terminator_loc(bb);
            let TerminatorKind::Goto { target } = c.term(end)? else {
                return None;
            };
            (!b.is_cleanup
                && c.reachable.contains(&end)
                && c.mir.source_info(end).span.source_equal(span))
            .then_some((bb.start_location(), end, target.start_location()))
        });
        let (entry, end, join) = blocks.next()?;
        if blocks.next().is_some()
            || entry == end
            || !c.real_edge(end, join)
            || Self::arm_ends(c, span, join)? != BTreeSet::from([end])
            || c.reachable.iter().copied().any(|at| {
                let s = c.mir.source_info(at).span;
                !c.mir[at.block].is_cleanup
                    && !s.is_dummy()
                    && !s.is_empty()
                    && span.contains(s)
                    && at.block != entry.block
            })
        {
            return None;
        }
        let (&issue, reference) = c.bwf.borrow_set.location_map().get_index(*k)?;
        if reference.borrowed_place() != Place::from(place.id.local)
            || !matches!(reference.kind(), BorrowKind::Mut { .. })
        {
            return None;
        }
        let sibling = |at: Location| {
            let s = c.mir.source_info(at).span.source_callsite();
            !s.is_dummy()
                && !s.is_empty()
                && arms.iter().enumerate().any(|(i, a)| {
                    i != index && !a.body.span.from_expansion() && a.body.span.contains(s)
                })
        };
        if *old != join && !sibling(*old) {
            return None;
        }
        // Either the same loan has a proven end on the way in, or its
        // issuance is confined to a different arm. The second case
        // cannot supply an end dot on this lane.
        let released = proofs.iter().any(|q| {
            let Fact::End {
                loan,
                possible: None,
                ..
            } = q.fact()
            else {
                return false;
            };
            let MarkWitness::Edge(at, after) = q.domain.witness else {
                return false;
            };
            loan.index == Some(*k)
                && loan.source == *place
                && loan.kind == LoanKind::Mutable
                && c.real_edge(at, after)
                && c.ends(issue, loan, at, after)
                && c.run(after, entry).is_some()
                && self.in_scope(*k, at, false)
                && !self.in_scope(*k, after, false)
        });
        if !released && !sibling(issue) {
            return None;
        }
        let w = MarkWitness::DrawnSpan {
            from: Cut::Before(entry),
            to: vec![Cut::Before(end)],
            avoid: vec![],
            arms: vec![],
        };
        let run = Self::sampling_points(c, &w)?.0;
        if run.len() != end.statement_index + 1
            || run
                .iter()
                .any(|&at| at.block != entry.block || self.in_scope(*k, at, false))
        {
            return None;
        }
        let (mut fact, why) = self.access(c, &place.id, &w)?;
        let Fact::Access {
            place: actual,
            access: Access::Read,
            copy,
            owned_type,
            ..
        } = &mut fact
        else {
            return None;
        };
        if actual != place {
            return None;
        }
        match c.mir.local_decls[place.id.local].ty.kind() {
            ty::Adt(def, _) if !def.is_union() && !*copy => {
                *owned_type = Some(c.tcx.item_name(def.did()).to_string());
            }
            ty::Int(_) | ty::Uint(_) | ty::Char | ty::Bool if *copy => {}
            _ => return None,
        }
        Some((w,fact,format!("{why}; arm {}.{index}, all cuts {entry:?}..={end:?} before {join:?}, excludes bw{k} at {issue:?}, release on entry {released}",expr.hir_id.local_id.as_u32())))
    }
}
