//! A reborrow can meet one point on a folded line even though another
//! point belongs to a different referent. Check the same loan at each
//! source gap before making a statement about the reference here.
use super::*;
use crate::row_space::RowOf;

impl<'tcx> State<'_, 'tcx> {
    pub(super) fn reference_window(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        k: usize,
        visit: &BTreeSet<Location>,
        witness: &MarkWitness,
        range: std::ops::Range<usize>,
        rows: &marks::Rows,
        visible: &BTreeMap<usize, BTreeSet<Location>>,
        reserved: bool,
    ) -> Option<Box<ReferenceWindow>> {
        let (&issue, loan) = c.bwf.borrow_set.location_map().get_index(k)?;
        if !c.reachable.contains(&issue)
            || !c.raw.issued.contains(&(k as u32, loc(issue)))
            || range.end < range.start
            || visit.is_empty()
        {
            return None;
        }
        let region = c.raw.regions.get(&loan.region().as_u32())?;
        let mut samples = Vec::new();
        let mut through = None;
        if reserved {
            let TwoPhaseActivation::ActivatedAt(call) = loan.activation_location() else {
                return None;
            };
            let span = c.mir.source_info(call).span.source_callsite();
            // As well as a method receiver, rustc reserves implicit
            // reborrows in arguments to functions and enum constructors.
            let (arg, _) = c.assignment(issue)?;
            let consumes = |op: &Operand<'tcx>| matches!(op, Operand::Move(q) if q == arg);
            let passed = match c.term(call) {
                Some(TerminatorKind::Call { args, .. }) => args.iter().any(|a| consumes(&a.node)),
                None => matches!(c.assignment(call),
                    Some((_, Rvalue::Aggregate(k, args))) if matches!(&**k, AggregateKind::Adt(..))
                        && args.iter().any(consumes)),
                _ => false,
            };
            if span.is_dummy()
                || !passed
                || rows.get(&c.tcx.row_of(span).0)?.0 > range.start
                || rows.get(&c.tcx.end_row_of(span).0)?.0 < range.end
            {
                return None;
            }
            through = Some(call);
        }
        // Reassigning a reference can release access through its current
        // spelling while a call still reserves the old referent. Only
        // describe the full interval if the same restriction reaches
        // activation on every path.
        let until_call = through.is_some_and(|call| {
            self.in_scope(k, call, false)
                && c.phase_at(k, call) == Some(Phase::Active)
                && c.continuous(k, call)
        });
        let bounds = |q: Location| {
            let span = c.mir.source_info(q).span.source_callsite();
            if span.is_dummy() {
                return None;
            }
            Some((
                rows.get(&c.tcx.row_of(span).0)?.0,
                rows.get(&c.tcx.end_row_of(span).0)?.0,
            ))
        };
        let end = range.end.max(range.start + 1);
        for row in range.start..end {
            // A sibling case can start on a later row. Its entry crosses
            // this gap in the source, but not on the selected CFG path.
            let mut sites: BTreeSet<_> = visible
                .get(&row)
                .into_iter()
                .flatten()
                .filter(|p| visit.contains(*p))
                .copied()
                .collect();
            if range.is_empty() {
                sites = match witness {
                    // The first event on the leg is the reborrow itself.
                    MarkWitness::Span { from, to }
                        if from.is_empty()
                            && to.as_slice() == [Cut::Before(issue)]
                            && bounds(issue)?.0 == row =>
                    {
                        BTreeSet::from([issue.successor_within_block()])
                    }
                    // A folded arrow up to a release describes the
                    // incoming edge, not the state after the release.
                    MarkWitness::Span { from, to }
                        if from.is_empty()
                            && matches!(to.as_slice(),[Cut::OnEdge(x,y)] if c.normal_step(*x,*y)) =>
                    {
                        let [Cut::OnEdge(x, _)] = to.as_slice() else {
                            return None;
                        };
                        BTreeSet::from([*x])
                    }
                    // A selected leg can stop at the first pattern edge,
                    // before the release dot on that same row. The next
                    // source row can be outside this binding's scope.
                    MarkWitness::Span { from, to }
                        if from.is_empty()
                            && matches!(to.as_slice(), [Cut::Before(stop)]
                            if stop.statement_index == 0 && matches!(c.term(*stop),
                                Some(TerminatorKind::FalseEdge { .. }))
                            && bounds(*stop).is_some_and(|(lo,_)|lo == row)
                            && c.prev.get(stop).is_some_and(|preds|preds.iter().any(|&prev|
                                visit.contains(&prev) && c.real_edge(prev,*stop)
                                && matches!(c.term(prev), Some(TerminatorKind::SwitchInt { .. }))))) =>
                    {
                        visit.clone()
                    }
                    _ => {
                        // At a fork insist on both the incoming and outgoing
                        // answers. One side can release the restriction.
                        let mut both = visit.clone();
                        both.extend(visible.get(&row)?.iter().copied());
                        both
                    }
                };
            } else if let Some(call) = through {
                // The argument can be a multiline block whose first
                // StorageLive spans the entire block. Check immediately
                // after the reservation, before evaluating that argument.
                if row == bounds(issue)?.1 && visit.contains(&issue) {
                    sites.insert(issue.successor_within_block());
                }
                // The last argument is evaluated before activation. A
                // StorageDead *after* the call can also have that span.
                // It belongs to a different gap.
                if bounds(call)?.1 == row + 1 && call.statement_index > 0 {
                    let prev = Location {
                        block: call.block,
                        statement_index: call.statement_index - 1,
                    };
                    if visit.contains(&prev)
                        && bounds(prev)?.1 == row
                        && c.normal_step(prev, call)
                        && c.phase_at(k, prev) == Some(Phase::Reserved)
                    {
                        sites.retain(|p| !call.dominates(*p, c.mir.basic_blocks.dominators()));
                        sites.insert(prev);
                    }
                }
            }
            if sites.is_empty() && !range.is_empty() {
                // A straight edge can skip blank lines or an expression
                // evaluated in a separate closure body. Require actual
                // source spans either side, and the selected visit.
                for &q in visit {
                    if bounds(q).is_some_and(|(lo, _)| lo > row)
                        && c.prev.get(&q).into_iter().flatten().any(|&prev| {
                            c.real_edge(prev, q) && bounds(prev).is_some_and(|(_, hi)| hi <= row)
                        })
                    {
                        sites.insert(q);
                    }
                }
            }
            if sites.is_empty() && !range.is_empty() {
                sites = Self::closing_cuts(c, rows, visit, row);
                if let MarkWitness::DrawnSpan {
                    from: Cut::AfterNormal(prev),
                    ..
                } = witness
                {
                    if c.term(*prev).is_none() && visit.contains(&prev.successor_within_block()) {
                        let mut joined = visit.clone();
                        joined.insert(*prev);
                        sites.extend(Self::closing_cuts(c, rows, &joined, row).intersection(visit));
                    }
                }
            }
            if sites.is_empty() && !range.is_empty() {
                for &q in visit {
                    // On a loop's last row the scope-exit bookkeeping
                    // can point to the entire desugared for loop.
                    if let Some(i) = q.statement_index.checked_sub(1) {
                        let prev = Location {
                            block: q.block,
                            statement_index: i,
                        };
                        let span = c.mir.source_info(q).span;
                        if visit.contains(&prev)
                            && bounds(prev).is_some_and(|(_, hi)| hi == row)
                            && bounds(q).is_some_and(|(lo, hi)| lo <= row && hi == row + 1)
                            && span.is_desugaring(rustc_span::DesugaringKind::ForLoop)
                            && c.mir[q.block]
                                .statements
                                .get(q.statement_index)
                                .is_some_and(|s| matches!(s.kind, StatementKind::StorageDead(_)))
                        {
                            sites.insert(q);
                        }
                    }
                    // A callback argument is evaluated in its own body.
                    // The loan of the source spans that callback only
                    // when it is active at the consuming call.
                    if let Some(TerminatorKind::Call { args, .. }) = c.term(q) {
                        if args.iter().any(|a| {
                            let ty::Closure(id, _) = a.node.ty(c.mir, c.tcx).kind() else {
                                return false;
                            };
                            let span = c.tcx.def_span(*id);
                            !span.from_expansion()
                                && !span.is_dummy()
                                && rows
                                    .get(&c.tcx.row_of(span).0)
                                    .is_some_and(|&(lo, _)| lo <= row)
                                && rows
                                    .get(&c.tcx.end_row_of(span).0)
                                    .is_some_and(|&(hi, _)| row < hi)
                        }) {
                            sites.insert(q);
                        }
                    }
                }
            }
            if sites.is_empty()
                || !sites.iter().all(|&q| {
                    region.contains(&loc(q))
                        && self.in_scope(k, q, false)
                        && c.phase_at(k, q)
                            == Some(if reserved {
                                Phase::Reserved
                            } else {
                                Phase::Active
                            })
                })
            {
                return None;
            }
            samples.push(ReferenceGap {
                row,
                sites: sites.into_iter().collect(),
            });
        }
        Some(Box::new(ReferenceWindow {
            issue,
            loan: k,
            until_call,
            samples,
        }))
    }
}
