//! A lazy Boolean expression can give a block two entrances and no
//! individual dominating edge. Require both switches, their HIR operands
//! and the block containing the marked operation.
use super::*;

fn bare<'tcx>(e: &'tcx hir::Expr<'tcx>) -> &'tcx hir::Expr<'tcx> {
    match e.kind {
        ExprKind::DropTemps(x) => x,
        _ => e,
    }
}

impl Compiler<'_, '_> {
    // A join prevents a bidirectional straight-run proof. From *this*
    // move, however, the store is certain if a goto and unrelated
    // storage markers are the only intervening instructions.
    pub(super) fn joined_payload(&self, p: &Proven) -> Option<()> {
        let Fact::Handoff { delivery: d } = p.fact() else {
            return None;
        };
        let Some(Parcel::Pending { store }) = &d.parcel else {
            return None;
        };
        let ItemOrigin::Binding {
            place,
            mode: Pass::Move,
        } = &d.origin
        else {
            return None;
        };
        let Recipient::Binding { root, .. } = &d.destination else {
            return None;
        };
        let &[read, pack] = p.route.as_slice() else {
            return None;
        };
        if !d.source_side
            || d.reborrow.is_some()
            || d.read != read
            || *store != format!("{pack:?}")
            || p.domain.witness != MarkWitness::Point(Cut::At(read))
        {
            return None;
        }
        let (temp, Rvalue::Use(Operand::Move(src))) = self.assignment(read)? else {
            return None;
        };
        let (dest, Rvalue::Aggregate(_, args)) = self.assignment(pack)? else {
            return None;
        };
        let local = temp.as_local()?;
        if PlaceId::new(self.tcx, *src) != place.id
            || PlaceId::new(self.tcx, *dest) != *root
            || args.len() != 1
            || !matches!(args.iter().next()?,Operand::Move(m) if m==temp)
        {
            return None;
        }
        let exit = self.mir.terminator_loc(read.block);
        let TerminatorKind::Goto { target } = self.term(exit)? else {
            return None;
        };
        let clear = |s: &rustc_middle::mir::Statement<'_>| match s.kind {
            StatementKind::StorageDead(q) | StatementKind::StorageLive(q) => q != local,
            StatementKind::Nop => true,
            _ => false,
        };
        (*target == pack.block
            && read.block != pack.block
            && self.mir[read.block].statements[read.statement_index + 1..]
                .iter()
                .all(clear)
            && self.mir[pack.block].statements[..pack.statement_index]
                .iter()
                .all(clear))
        .then_some(())
    }

    // The chain itself is checked in full by condition_chain. This is
    // only permission to give the last test a shorter local caption.
    pub(super) fn lazy_rhs(&self, p: &Proven, edge: Edge, source: &Matches<'_>) -> bool {
        let Some(Cue::All(parts)) = p.cue.as_ref() else {
            return false;
        };
        let [prior @ .., (
            _,
            _,
            Cue::Boolean {
                tested,
                value: false,
            },
        )] = parts.as_slice()
        else {
            return false;
        };
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return false;
        };
        let Fact::Copy {
            source: operand, ..
        } = &p.fact
        else {
            return false;
        };
        if prior.is_empty()
            || !prior.iter().all(|(_, _, cue)| {
                matches!(
                    cue,
                    Cue::Enum {
                        choice: Choice::Continue,
                        ..
                    }
                )
            })
            || !tested.id.projection.is_empty()
            || !operand.id.projection.is_empty()
            || !self.mir.local_decls[operand.id.local].ty.is_bool()
            || self.run(edge.1, at).is_none()
        {
            return false;
        }
        let split = self.mir.source_info(edge.0).span;
        let read = self.mir.source_info(at).span;
        source.binary.iter().any(|e| {
            matches!(e.kind, ExprKind::Binary(op, left, right)
            if op.node == hir::BinOpKind::Or
                && matches!(left.kind, ExprKind::Path(_))
                && matches!(right.kind, ExprKind::Path(_))
                && !e.span.from_expansion()
                && left.span.source_equal(split) && right.span.source_equal(read))
        })
    }

    pub(super) fn lazy_arm(&self, p: &Proven, source: &Matches<'_>) -> Option<Cue> {
        if source.binary.is_empty() {
            return None;
        }
        let at = match p.domain.witness {
            MarkWitness::Point(Cut::At(x)) => x,
            MarkWitness::Edge(x, y) if self.normal_step(x, y) => x,
            _ => return None,
        };
        let span = self.mir.source_info(at).span;
        if span.is_dummy() || span.is_empty() || span.from_expansion() {
            return None;
        }
        let mut arms = source
            .conditionals
            .iter()
            .filter_map(|e| {
                let ExprKind::If(cond, then, other) = e.kind else {
                    return None;
                };
                let selected = if then.span.contains(span) {
                    true
                } else if other?.span.contains(span) {
                    false
                } else {
                    return None;
                };
                Some((*e, cond, selected))
            })
            .collect::<Vec<_>>();
        arms.sort_by_key(|(e, ..)| e.span.hi() - e.span.lo());
        let &(inner, cond, value) = arms.first()?;
        let nested = match &arms[..] {
            [_] => false,
            [_, (outer, _, _)] if outer.span.contains(inner.span) && outer.span != inner.span => {
                true
            }
            _ => return None,
        };
        let (left, right) = {
            let ExprKind::Binary(op, left, right) = bare(cond).kind else {
                return None;
            };
            if !matches!(
                (op.node, value),
                (hir::BinOpKind::Or, true) | (hir::BinOpKind::And, false)
            ) {
                return None;
            }
            (left, right)
        };
        if !self.reachable.contains(&at) {
            return None;
        }
        let cuts = self.entering_cuts(at.block)?;
        let [a, b] = cuts.as_slice() else { return None };
        let operand = |e: &hir::Expr<'_>| {
            let (expr, expected) = match e.kind {
                ExprKind::Unary(hir::UnOp::Not, x) => (x, !value),
                _ => (e, value),
            };
            if !matches!(expr.kind, ExprKind::Path(_)) || expr.span.from_expansion() {
                return None;
            }
            let mut choices = [*a, *b]
                .into_iter()
                .filter(|&(split, _)| expr.span.source_equal(self.mir.source_info(split).span));
            let edge = choices.next()?;
            let test = self.single_cue(edge.0, edge.1)?;
            let Cue::Boolean {
                tested,
                value: actual,
            } = &test
            else {
                return None;
            };
            if choices.next().is_some()
                || expected != *actual
                || !tested.id.projection.is_empty()
                || self.shadowed.contains(&tested.id.local)
            {
                return None;
            }
            Some((edge, test))
        };
        let (first, one) = operand(left)?;
        let (last, two) = operand(right)?;
        let (earlier, rhs) = self.branch(last.0)?;
        if earlier != first.0
            || rhs == first.1
            || first.1 != last.1
            || self.run(rhs, last.0).is_none()
            || self.run(first.1, at).is_none()
            || !nested && !self.prerequisites(first.0)?.is_empty()
        {
            return None;
        }
        Some(Cue::Frontier {
            // The checked frontier starts at the common entry. The
            // individual effects keep their own point or edge witnesses.
            target: format!("{:?}", first.1),
            edges: [first, last]
                .map(|(x, y)| (format!("{x:?}"), format!("{y:?}")))
                .to_vec(),
            label: Some(if nested {
                ArmLabel::Inner {
                    expression: inner.hir_id.local_id.as_u32(),
                    yes: value,
                    tests: Box::new([one, two]),
                }
            } else {
                ArmLabel::ShortCircuit(Box::new([one, two]))
            }),
        })
    }
}
