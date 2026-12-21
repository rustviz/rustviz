//! The renderer may use the edge that starts the next iteration
//! as the beginning of a segment that ends on loop exit. It need
//! not be possible to walk from this edge to that particular exit.
//! Prove the state at the real source boundary instead.
use super::*;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;

type Points = BTreeMap<usize, BTreeSet<Location>>;

fn drops_local(c: &Compiler<'_, '_>, l: Local, at: Location) -> bool {
    matches!(c.term(at),Some(TerminatorKind::Drop{place,..}) if place.as_local()==Some(l))
}

// A labelled break can be the last statement before two adjacent
// braces, with no MIR statement on either. If there is no break,
// the inner iterator is exhausted and the outer iterator advances.
// Check the latch as well as the normal exit for the displayed rows.
fn nested_latch(c: &Compiler<'_, '_>, r: &Request, lo: usize, hi: usize) -> Option<MarkWitness> {
    let MarkWitness::DrawnSpan {
        from: Cut::OnEdge(a, z),
        to,
        ..
    } = &r.domain.witness
    else {
        return None;
    };
    let [Cut::Before(exit)] = to.as_slice() else {
        return None;
    };
    if !c.real_edge(*a, *z)
        || !z.dominates(*a, c.mir.basic_blocks.dominators())
        || !c.reachable.contains(exit)
        || c.mir[exit.block].is_cleanup
    {
        return None;
    }
    let owner = c
        .tcx
        .local_def_id_to_hir_id(c.mir.source.def_id().expect_local())
        .owner;
    let back = c.mir.source_info(*a).span.source_callsite();
    let end = c.rows.get(&c.tcx.end_row_of(back).0)?.0;
    if hi > end || lo + 1 != hi {
        return None;
    }
    only(c.tcx.hir_owner_nodes(owner).nodes.iter().filter_map(|h| {
        let hir::Node::Expr(jump) = h.node else {
            return None;
        };
        let ExprKind::Break(dest, None) = jump.kind else {
            return None;
        };
        let hir::Node::Expr(target) = c.tcx.hir_node(dest.target_id.ok()?) else {
            return None;
        };
        let ExprKind::Loop(_, _, LoopSource::ForLoop, _) = target.kind else {
            return None;
        };
        let span = target.span.source_callsite();
        if jump.span.from_expansion()
            || !span.contains(jump.span)
            || !span.source_equal(back)
            || c.rows.get(&c.tcx.end_row_of(jump.span).0)?.0 > lo
        {
            return None;
        }
        let tail = c
            .tcx
            .sess
            .source_map()
            .span_to_snippet(span.with_lo(jump.span.hi()))
            .ok()?;
        (tail.split_whitespace().collect::<String>() == ";}}").then_some(())
    }))?;
    Some(MarkWitness::Union(vec![
        MarkWitness::Edge(*a, *z),
        MarkWitness::Point(Cut::Before(*exit)),
    ]))
}

impl<'tcx> State<'_, 'tcx> {
    pub(super) fn closing_restriction(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        r: &Request,
        n: Node<'_, '_>,
        extra: &marks::Extra<'_>,
        cache: &mut Option<Points>,
    ) -> Option<Restriction> {
        let rule = n.attribute("data-rv-rule")?;
        if !matches!(rule, "scope_end" | "observed" | "latch" | "observed latch")
            || n.attribute("data-rv-kind")? != "line"
            || n.has_attribute("data-rv-part")
            || n.attribute("data-rv-state")? != "full_privilege_uninit"
        {
            return None;
        }
        let token = n.attribute("data-rv-mark")?;
        let h = MarkHandle::parse(token)?;
        let MarkHandle::Stroke {
            hash,
            body,
            ref leg,
            row,
            end,
            inactive: None,
            ..
        } = h
        else {
            return None;
        };
        let (owner, places) = extra.columns.get(&hash)?;
        let lo = extra.rows.get(&row)?.0;
        let hi = extra.rows.get(&end)?.0;
        if *owner != body
            || body != r.domain.body.def_index()
            || !leg.0.is_empty()
            || h.token() != token
            || lo + 1 != hi
            || end != row + 1
            || n.attribute("data-rv-line")?.parse::<usize>().ok()? != lo
            || n.attribute("data-rv-line-end")?.parse::<usize>().ok()? != hi
        {
            return None;
        }
        let visible = cache.get_or_insert_with(|| Self::visible_cuts(c, extra.rows));
        let batch = visible.get(&lo);
        let column = matches!(&r.question, Question::Column(_));
        let id = match &r.question {
            Question::Access(id) if !places.is_empty() && places.iter().all(|p| p == id) => id,
            Question::Column(ids) if ids == places && ids.len() > 1 => {
                // A single shared header. All the other declarations
                // must be out of storage at every sample, not merely
                // uninitialized on some incoming paths.
                let run = batch?;
                only(ids.iter().filter(|id| {
                    run.iter().any(|&q| {
                        self.dead.seek_before_primary_effect(q);
                        !self.dead.get().contains(id.local)
                    })
                }))?
            }
            _ => return None,
        };
        let l = id.local;
        if !id.projection.is_empty() || c.shadowed.contains(&l) != column {
            return None;
        }
        let exact = Place::from(l);
        let at = if rule == "latch" {
            if !matches!(r.domain.mark, MarkRef::JoinSummary(_)) {
                return None;
            }
            // A break on another line can run cleanup on this same
            // brace. Demand the drop reached directly from the final
            // statement, with no intervening break or return.
            let drops = batch?
                .iter()
                .filter(|&&q| {
                    drops_local(c, l, q)
                        && c.prev.get(&q).is_some_and(|prev| {
                            prev.iter().any(|&a| {
                                c.real_edge(a, q)
                                    && c.rows
                                        .get(
                                            &c.tcx
                                                .end_row_of(
                                                    c.mir.source_info(a).span.source_callsite(),
                                                )
                                                .0,
                                        )
                                        .is_some_and(|v| v.0 == lo)
                            })
                        })
                })
                .map(|&q| MarkWitness::Point(Cut::Before(q)))
                .collect::<Vec<_>>();
            if drops.is_empty() {
                return None;
            }
            let mut proposed = r.clone();
            proposed.domain.witness = MarkWitness::Union(drops);
            if c.mir.local_kind(l) == LocalKind::Temp && !c.mir.local_decls[l].is_user_variable() {
                return self.conditional_temporary(c, &proposed, n, extra);
            }
            proposed.domain.witness
        } else if let Some(points) = batch {
            MarkWitness::Union(
                points
                    .iter()
                    .map(|&q| MarkWitness::Point(Cut::Before(q)))
                    .collect(),
            )
        } else if rule == "observed latch" {
            nested_latch(c, r, lo, hi)?
        } else if rule == "scope_end" {
            // A backwards jump can be the last *displayed* event
            // without being a predecessor of the post-loop drop.
            let MarkWitness::Span { from, to } = &r.domain.witness else {
                return None;
            };
            let ([Cut::Before(back)], [Cut::Before(exit)]) = (from.as_slice(), to.as_slice())
            else {
                return None;
            };
            let last = c.mir.terminator_loc(back.block);
            let TerminatorKind::Goto { target } = c.term(last)? else {
                return None;
            };
            let span = c.mir.source_info(last).span;
            let owner = c
                .tcx
                .local_def_id_to_hir_id(c.mir.source.def_id().expect_local())
                .owner;
            if !target
                .start_location()
                .dominates(*back, c.mir.basic_blocks.dominators())
                || !c.tcx.hir_owner_nodes(owner).nodes.iter().any(|h| {
                    matches!(h.node,hir::Node::Expr(e)
                    if e.span==span && matches!(e.kind,ExprKind::Loop(_,_,LoopSource::Loop,_)))
                })
                || extra.rows.get(&c.tcx.end_row_of(span).0)?.0 != lo
                || extra
                    .rows
                    .get(&c.tcx.row_of(c.mir.source_info(*exit).span).0)?
                    .0
                    != hi
                || c.prev
                    .get(exit)?
                    .iter()
                    .filter(|&&p| c.real_edge(p, *exit))
                    .count()
                    < 2
            {
                return None;
            }
            MarkWitness::Point(Cut::Before(*exit))
        } else {
            return None;
        };
        let (run, span) = Self::sampling_points(c, &at)?;
        let paths = self.field_paths(exact)?;
        let mut place = c.named(exact)?;
        if run.is_empty()
            || place.id != *id
            || place.ty != Category::Value
            || n.attribute("data-rv-label")
                .or_else(|| n.attribute("data-rv-var"))?
                != place.name
            || !run.iter().all(|&q| {
                self.sample(c, exact, &paths, q) == Some(Access::Moved { possible: true })
                    && self.moved_before(c, paths[0], q)
            })
        {
            return None;
        }
        if column {
            let site = c.column_site(l)?;
            place.name = site.qualified(&place.name);
        }
        // Borrow checking also follows the imaginary successors of a
        // match. If only those successors supply the move, Rust still
        // rejects a read at this join. Don't imply the move can run.
        let real = |&q: &Location| self.reaching_move(c, paths[0], q, true);
        let access = if run.iter().all(real) {
            Access::Moved { possible: true }
        } else {
            let MarkWitness::Union(edges) = &r.domain.witness else {
                return None;
            };
            let join = only(run.iter().copied())?;
            if real(&join)
                || edges.len() < 2
                || !edges.iter().all(|m| matches!(m, MarkWitness::Edge(_, q) if *q == join))
                || !edges.iter().any(|m| matches!(m, MarkWitness::Edge(a, q) if c.real_edge(*a,*q)))
            {
                return None;
            }
            Access::StaticReadDenied
        };
        let fact = Fact::Access {
            place,
            access,
            span,
            copy: false,
            holder: None,
            readable_fields: vec![],
            gap: None,
            iterator: false,
            cleanup_holder: None,
            owned_type: None,
        };
        Some(Restriction {
            fact,
            witness: at,
            evidence: format!(
                "column {hash} for {id:?}, move and initialized paths at closing cuts {run:?}"
            ),
        })
    }
}
