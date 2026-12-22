//! One written exit can share a return block with both the implicit
//! return and other early exits. Prove the selected write independently.
//! A parameter survives to Return even if its value has already moved.
use super::*;

impl Compiler<'_, '_> {
    pub(in super::super) fn exit_scope_dots(
        &self,
        body: u32,
        extra: &marks::Extra<'_>,
        proofs: &mut Vec<Proven>,
    ) {
        for q in &extra.exit_dots {
            if q.domain.body.def_index() != body
                || self.mir.source.def_id().as_local() != Some(q.hir.owner.def_id)
            {
                continue;
            }
            // Do not replace an existing scope, destruction or transfer.
            // The copy may already have its own arrow. Its presence
            // there cannot establish or refute scope on this dot.
            let mut on_dot = proofs.iter().filter(|p| p.node == q.node);
            if let Some(p) = on_dot.next() {
                if !q.copy || on_dot.next().is_some() || !matches!(p.fact(), Fact::Store { .. }) {
                    continue;
                }
            }
            let Some(mut p) = self.exit_scope_dot(q, extra, q.other.is_some()) else {
                continue;
            };
            if let Some(next) = &q.other {
                if next.hir.owner != q.hir.owner
                    || q.node != next.node
                    || q.line != next.line
                    || q.kind != next.kind
                    || q.subject != next.subject
                    || q.hir == next.hir
                    || next.other.is_some()
                {
                    continue;
                }
                let Some(second) = self.exit_scope_dot(next, extra, true) else {
                    continue;
                };
                if p.fact() != second.fact() {
                    continue;
                }
                let (Some(a), Some(b)) = (&mut p.execution.bound_exit, second.execution.bound_exit)
                else {
                    continue;
                };
                if a.site == b.site
                    || a.departure == b.departure
                    || a.anchor == b.anchor
                    || a.end != b.end
                    || !matches!(
                        (q.kind, &a.trigger, &b.trigger),
                        (ExitCause::Return, None, None)
                    ) && !matches!((q.kind, &a.trigger, &b.trigger),
                            (ExitCause::Question, Some(x), Some(y)) if x != y)
                {
                    continue;
                }
                p.evidence.push_str(" | ");
                p.evidence.push_str(&second.evidence);
                p.context.push(Cut::At(b.departure));
                a.other = Some(b);
                let (full, short) = templates::render(&p);
                if [full, short]
                    .iter()
                    .any(|s| s.split_whitespace().count() > 25)
                {
                    continue;
                }
            }
            proofs.push(p);
        }
    }

    // Follow only a written result's successful edge. The path must
    // include this mark, depart on the proposed edge, and finish at the
    // exact StorageDead (or the parameter's normal Return). No second
    // write, test or other user code can intervene.
    fn result_departure(&self, q: &ExitDot, source: Span) -> Option<(Location, Location)> {
        let question = q.kind == ExitCause::Question;
        only(q.own.iter().copied().filter_map(|op| {
            let Some(start) = self.next.get(&op).and_then(|next| {
                only(next.iter().copied().filter(|&dst| {
                    self.real_edge(op, dst)
                        && !self.mir[dst.block].is_cleanup
                        && self
                            .return_origin(op, dst)
                            .is_some_and(|(s, k)| k == question && source.source_equal(s))
                }))
            }) else {
                return None;
            };
            let end = self.normal_scope_end(q.subject.local, start)?;
            let mut pair = (op, start);
            let mut seen = BTreeSet::new();
            let mut visited = op == q.anchor;
            let mut departed = false;
            while seen.insert(pair.1) {
                let at = pair.1;
                if self.mir[at.block].is_cleanup || !self.real_edge(pair.0, at) {
                    return None;
                }
                visited |= at == q.anchor;
                departed |= q.departures.contains(&pair);
                if at == end {
                    return (visited && departed && q.tail.contains(&end)).then_some((op, end));
                }
                let next = if let Some(s) = self.mir[at.block].statements.get(at.statement_index) {
                    if !matches!(s.kind, StatementKind::StorageDead(_) | StatementKind::Nop) {
                        return None;
                    }
                    at.successor_within_block()
                } else {
                    match self.term(at) {
                        Some(
                            TerminatorKind::Drop {
                                target,
                                replace: false,
                                ..
                            }
                            | TerminatorKind::Goto { target }
                            | TerminatorKind::FalseEdge {
                                real_target: target,
                                ..
                            }
                            | TerminatorKind::FalseUnwind {
                                real_target: target,
                                ..
                            },
                        ) => target.start_location(),
                        _ => return None,
                    }
                };
                pair = (at, next);
            }
            None
        }))
    }

    // Two different ? expressions on a single source line need the
    // actual operand. Only use a unique, verbatim expression from HIR.
    fn exit_trigger(
        &self,
        q: &ExitDot,
        span: Span,
        extra: &marks::Extra<'_>,
        paired: bool,
    ) -> Option<Option<String>> {
        let question = q.kind == ExitCause::Question;
        let line = |s: Span| {
            let row = if question {
                self.tcx.end_row_of(s)
            } else {
                self.tcx.row_of(s)
            };
            extra.rows.get(&row.0).map(|r| r.0)
        };
        if span.is_dummy() || span.from_expansion() || line(span)? != q.line {
            return None;
        }
        let other: Vec<_> = match q.kind {
            ExitCause::Question | ExitCause::Return => self
                .extents
                .exits
                .iter()
                .filter(|&&(s, k)| k == question && line(s) == Some(q.line))
                .map(|&(s, _)| s)
                .collect(),
            ExitCause::Break | ExitCause::Continue => self
                .extents
                .jumps
                .iter()
                .filter_map(|&id| {
                    let hir::Node::Expr(e) = self.tcx.hir_node(id) else {
                        return None;
                    };
                    (matches!(
                        (e.kind, q.kind),
                        (hir::ExprKind::Continue(_), ExitCause::Continue)
                            | (hir::ExprKind::Break(..), ExitCause::Break)
                    ) && line(e.span) == Some(q.line))
                    .then_some(e.span)
                })
                .collect(),
            ExitCause::DivergingCall => return None,
        };
        only(other.iter().filter(|s| s.source_equal(span)))?;
        if paired {
            if other.len() != 2 {
                return None;
            }
            if q.kind == ExitCause::Return {
                return Some(None);
            }
        } else if other.len() == 1 {
            return Some(None);
        }
        if !question {
            return None;
        }
        let map = self.tcx.sess.source_map();
        let written = map.span_to_snippet(span).ok()?;
        if written.len() > 42
            || !written.ends_with('?')
            || !written
                .chars()
                .all(|ch| ch.is_alphanumeric() || "_?*.():".contains(ch))
        {
            return None;
        }
        for s in other {
            if !s.source_equal(span) && map.span_to_snippet(s).ok()? == written {
                return None;
            }
        }
        Some(Some(written))
    }

    fn exit_scope_dot(
        &self,
        q: &ExitDot,
        extra: &marks::Extra<'_>,
        paired: bool,
    ) -> Option<Proven> {
        let local = q.subject.local;
        if !matches!(q.domain.witness,MarkWitness::Point(Cut::At(a)) if a == q.anchor)
            || !self.reachable.contains(&q.anchor)
            || self.mir[q.anchor.block].is_cleanup
            || !self.names.contains_key(&local)
            || !self.mir.local_decls[local].is_user_variable()
        {
            return None;
        }
        let place = self.named(state::State::product_place(self, &q.subject)?)?;
        if place.id != q.subject {
            return None;
        }
        let parameter = self.mir.args_iter().any(|l| l == local);
        let hir::Node::Expr(e) = self.tcx.hir_node(q.hir) else {
            return None;
        };
        let (span, departure, end) = match (q.kind, e.kind) {
            (ExitCause::Question, hir::ExprKind::Match(_, _, hir::MatchSource::TryDesugar(_)))
            | (ExitCause::Return, hir::ExprKind::Ret(_)) => {
                let span = e.span.source_callsite();
                let (write, end) = self.result_departure(q, span)?;
                if !parameter
                    && self.was_bound(local, write) != Some(true)
                    && !scope_exit::returns::in_scope_at(self.tcx, self.mir, local, write)
                {
                    return None;
                }
                (span, write, end)
            }
            (ExitCause::Break, hir::ExprKind::Break(..))
            | (ExitCause::Continue, hir::ExprKind::Continue(_))
                if !parameter =>
            {
                let end = self.normal_scope_end(local, q.anchor)?;
                let (span, _, at) = self.unique_jump(local, end)?;
                if !span.source_equal(e.span) || self.was_bound(local, end) != Some(true) {
                    return None;
                }
                (span, at, end)
            }
            _ => return None,
        };
        let trigger = self.exit_trigger(q, span, extra, paired)?;
        let MarkRef::DotEffect(site) = q.domain.mark else {
            return None;
        };
        let receipt = BoundExit {
            site: site.0,
            anchor: q.anchor,
            kind: q.kind,
            line: q.line,
            departure,
            end,
            parameter,
            trigger,
            other: None,
        };
        Some(Proven {
            execution: Execution {
                bound_exit: Some(Box::new(receipt)),
                ..Default::default()
            },
            node: q.node,
            domain: q.domain.clone(),
            order: (usize::MAX, 2, local.index()),
            fact: Fact::StorageEnd {
                parameter,
                initialized: None,
                place,
            },
            evidence: format!(
                "written {:?} {span:?}, {departure:?}, {:?} at {:?}, scope end {end:?}",
                q.kind, q.subject, q.anchor
            ),
            route: vec![q.anchor],
            context: vec![Cut::At(departure)],
            arm: None,
            cue: None,
            both: None,
            expansion: None,
            capture: None,
            departure: Some(departure),
            last_read: None,
            approach: None,
            contrast: None,
        })
    }
}
