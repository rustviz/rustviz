//! A stroke beside an executable last line can describe the state on
//! leaving a loop. Check *both* the outgoing state and that last line.
//! A return does not reach the merge. A for loop can reach it without
//! executing the body containing a reinitialization.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{ExprKind, LoopSource, Node};
use rustc_span::{DesugaringKind, Span};

// Only the unique normal continuation is useful here. In particular,
// a decision in the body can make the reinitialization conditional.
fn straight(c: &Compiler<'_, '_>, mut at: Location, stop: Location) -> Option<BTreeSet<Location>> {
    let mut seen = BTreeSet::new();
    while at != stop {
        if !seen.insert(at) {
            return None;
        }
        let mut next = c
            .next
            .get(&at)?
            .iter()
            .copied()
            .filter(|&q| c.real_edge(at, q) && !c.mir[q.block].is_cleanup);
        let only = next.next()?;
        if next.next().is_some() {
            return None;
        }
        at = only;
    }
    Some(seen)
}

fn pair(c: &Compiler<'_, '_>, exit: Location, join: Location) -> Option<Location> {
    if join.statement_index != 0
        || !c.real_edge(exit, join)
        || !matches!(c.term(exit), Some(TerminatorKind::Goto { target }) if target.start_location() == join)
    {
        return None;
    }
    let mut incoming = c
        .prev
        .get(&join)?
        .iter()
        .copied()
        .filter(|&q| q != exit && c.real_edge(q, join) && !c.mir[q.block].is_cleanup);
    let other = incoming.next()?;
    (incoming.next().is_none()
        && matches!(c.term(other), Some(TerminatorKind::Goto { target })
          if target.start_location() == join))
    .then_some(other)
}

impl<'tcx> State<'_, 'tcx> {
    pub(in super::super) fn loop_join(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &Proven,
        node: roxmltree::Node<'_, '_>,
        rows: &marks::Rows,
    ) -> Option<LoopJoin> {
        let Fact::Access {
            place,
            access,
            copy: false,
            ..
        } = &p.fact
        else {
            return None;
        };
        let source = match access {
            Access::Moved { possible: true }
                if matches!(p.domain.witness, MarkWitness::Union(_)) =>
            {
                LoopSource::Loop
            }
            Access::Refilled {
                part: None,
                partial: false,
            } if matches!(p.domain.witness, MarkWitness::DrawnSpan { .. }) => LoopSource::ForLoop,
            _ => return None,
        };
        if !place.id.projection.is_empty()
            || p.cue.is_some()
            || p.arm.is_some()
            || node.attribute("data-rv-kind") != Some("line")
            || node.attribute("data-rv-leg").is_some_and(|s| !s.is_empty())
        {
            return None;
        }
        let lo = node.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = node.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if lo >= hi {
            return None;
        }
        let LookupResult::Exact(path) = self
            .md
            .rev_lookup
            .find(Place::from(place.id.local).as_ref())
        else {
            return None;
        };
        let owner = c
            .tcx
            .local_def_id_to_hir_id(c.mir.source.def_id().as_local()?)
            .owner;
        let nodes = &c.tcx.hir_owner_nodes(owner).nodes;
        let row = |span: Span| Some(rows.get(&c.tcx.end_row_of(span).0)?.0);
        let mut loops = nodes.iter().filter_map(|n| {
            let Node::Expr(e) = n.node else { return None };
            let ExprKind::Loop(b, _, kind, _) = e.kind else {
                return None;
            };
            let span = e.span.source_callsite();
            (kind == source && !span.is_dummy() && row(span)? == hi).then_some((e, b.hir_id, span))
        });
        let (expr, body, scope) = loops.next()?;
        if loops.next().is_some() {
            return None;
        }
        let mut jumps = nodes.iter().filter_map(|n| {
            let Node::Expr(e) = n.node else { return None };
            let ExprKind::Break(dest, arg) = e.kind else {
                return None;
            };
            let id = dest.target_id.ok()?;
            (id == expr.hir_id || id == body).then_some((e.span, arg))
        });
        let (jump, arg) = jumps.find(|(s, _)| !s.from_expansion() && *s != scope)?;
        if jumps.any(|(s, _)| !s.from_expansion() && s != scope) || !scope.contains(jump) {
            return None;
        }
        let (points, proof) = match (&p.domain.witness, arg, source) {
            (MarkWitness::Union(parts), Some(value), LoopSource::Loop) => {
                if expr.span.from_expansion() || value.span.from_expansion() || row(jump)? >= lo {
                    return None;
                }
                let mut returns = nodes.iter().filter_map(|n| {
                    let Node::Expr(e) = n.node else { return None };
                    (matches!(e.kind, ExprKind::Ret(None))
                        && !e.span.from_expansion()
                        && scope.contains(e.span)
                        && e.span.lo() > jump.hi()
                        && row(e.span)? == lo)
                        .then_some(e.span)
                });
                let tail = returns.next()?;
                if returns.next().is_some() {
                    return None;
                }
                let [MarkWitness::DrawnSpan {
                    from: Cut::OnEdge(first, join),
                    avoid,
                    arms,
                    to,
                }, MarkWitness::DrawnSpan {
                    from: Cut::OnEdge(second, merge),
                    avoid: rest,
                    arms: other,
                    to: end,
                }] = parts.as_slice()
                else {
                    return None;
                };
                if merge != join
                    || avoid != rest
                    || arms != other
                    || end != to
                    || arms.is_empty()
                    || pair(c, *first, *join)? != *second
                    || [first, second]
                        .iter()
                        .any(|&&at| c.mir.source_info(at).span != value.span)
                {
                    return None;
                }
                let mut skipped = avoid.iter().filter_map(|cut| {
                    let (Cut::Before(q) | Cut::AfterNormal(q)) = *cut else { return None };
                    (c.reachable.contains(&q) && c.mir.source_info(q).span == tail).then_some(q)
                });
                let ret = skipped.next()?;
                if skipped.next().is_some() {
                    return None;
                }
                let StatementKind::Assign(assign) =
                    &c.mir[ret.block].statements.get(ret.statement_index)?.kind
                else {
                    return None;
                };
                if assign.0.as_local() != Some(RETURN_PLACE) {
                    return None;
                }
                // A branch can delimit the skipped return on either
                // side of the unit store. Require both states, even
                // when the drawing asks about only one of them.
                self.seek(ret, true);
                if self.uninit.get().contains(path) || !self.init.get().contains(path) {
                    return None;
                }
                let mut moves = c.reachable.iter().copied().filter(|&q| {
                    !c.mir[q.block].is_cleanup
                        && value.span.contains(c.mir.source_info(q).span)
                        && self.md.loc_map[q]
                            .iter()
                            .any(|&m| self.md.moves[m].path == path)
                });
                let issue = moves.next()?;
                if moves.next().is_some() {
                    return None;
                }
                let (taken, other) = if straight(c, issue, *first).is_some() {
                    (*first, *second)
                } else {
                    straight(c, issue, *second)?;
                    (*second, *first)
                };
                for q in [other, ret] {
                    self.seek(q, false);
                    if self.uninit.get().contains(path) || !self.init.get().contains(path) {
                        return None;
                    }
                }
                self.seek(taken, false);
                if !self.uninit.get().contains(path)
                    || self.init.get().contains(path)
                    || !self.reaching_move(c, path, taken, true)
                {
                    return None;
                }
                ([*first,*second,*join,ret],format!("move at {issue:?} before {taken:?}, intact at {other:?} and return {ret:?}"))
            }
            (
                MarkWitness::DrawnSpan {
                    from: Cut::Before(check),
                    avoid,
                    arms,
                    ..
                },
                None,
                LoopSource::ForLoop,
            ) => {
                if !arms.is_empty() || row(jump)? != lo {
                    return None;
                }
                let TerminatorKind::SwitchInt { targets, .. } = c.term(*check)? else {
                    return None;
                };
                let mut edges = avoid.iter().filter_map(|cut| {
                    let Cut::OnEdge(exit, join) = *cut else {
                        return None;
                    };
                    (c.mir.source_info(exit).span == jump).then_some((exit, join))
                });
                let (exit, join) = edges.next()?;
                if edges.next().is_some() {
                    return None;
                }
                let empty = pair(c, exit, join)?;
                let span = c.mir.source_info(empty).span;
                if !span.is_desugaring(DesugaringKind::ForLoop) || span.source_callsite() != scope {
                    return None;
                }
                let mut legs = targets.iter().map(|(_, bb)| bb.start_location());
                let (left, right) = (legs.next()?, legs.next()?);
                if legs.next().is_some()
                    || left == right
                    || !c.real_edge(*check, left)
                    || !c.real_edge(*check, right)
                {
                    return None;
                }
                let items = if straight(c, left, empty).is_some() {
                    right
                } else {
                    straight(c, right, empty)?;
                    left
                };
                let route = straight(c, items, exit)?;
                if !avoid.contains(&Cut::OnEdge(*check, items)) {
                    return None;
                }
                let mut writes = route.iter().copied().filter(|&q| {
                    let s = c.mir.source_info(q).span;
                    !s.from_expansion()
                        && scope.contains(s)
                        && s.hi() < jump.lo()
                        && self.md.init_loc_map[q]
                            .iter()
                            .any(|&i| self.md.inits[i].path == path)
                });
                let write = writes.next()?;
                if writes.next().is_some() {
                    return None;
                }
                self.seek(exit, false);
                if self.uninit.get().contains(path) || !self.init.get().contains(path) {
                    return None;
                }
                self.seek(empty, false);
                if !self.uninit.get().contains(path) || !self.reaching_move(c, path, empty, true) {
                    return None;
                }
                ([items,exit,join,*check],format!("initialized at {write:?} before break {exit:?}, possible move on exhaustion {empty:?}"))
            }
            _ => return None,
        };
        self.seek(points[2], false);
        if !self.uninit.get().contains(path)
            || !self.init.get().contains(path)
            || !self.reaching_move(c, path, points[2], true)
        {
            return None;
        }
        Some(LoopJoin {
            lines: [lo, hi],
            points,
            proof,
        })
    }
}
