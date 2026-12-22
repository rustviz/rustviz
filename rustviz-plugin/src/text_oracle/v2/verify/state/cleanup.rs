//! When a guard is destroyed at an arm's closing brace, its lender
//! can have two adjacent pieces with identical source endpoints.
//! The slant *after* the loan-end dot no longer belongs to the loan.
//! Identify it geometrically and resample the actual normal exit.
use super::*;
use crate::row_space::RowOf;
use roxmltree::Node;

fn only<T>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let first = it.next()?;
    it.next().is_none().then_some(first)
}

type Position = (f64, f64);
struct Segment {
    start: Position,
    end: Position,
}
fn coords(node: Node<'_, '_>, a: &str, b: &str) -> Option<Position> {
    Some((
        node.attribute(a)?.parse().ok()?,
        node.attribute(b)?.parse().ok()?,
    ))
}

fn piece(nodes: &[Node<'_, '_>], center: Node<'_, '_>) -> Option<Segment> {
    if center.tag_name().name() != "polygon"
        || center.has_attribute("data-rv-part")
        || center.has_attribute("transform")
    {
        return None;
    }
    let id = center.attribute("data-rv-id")?;
    let vertices: Vec<_> = center
        .attribute("points")?
        .split_whitespace()
        .map(|pair| {
            let (x, y) = pair.split_once(',')?;
            Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))
        })
        .collect::<Option<_>>()?;
    let &[a, b, c, d] = vertices.as_slice() else {
        return None;
    };
    // Recompute the axis from the hit polygon. The paint underneath
    // must run along that axis, or along both of the polygon's sides.
    let mid = |u: Position, v: Position| ((u.0 + v.0) / 2., (u.1 + v.1) / 2.);
    let start = mid(a, d);
    let end = mid(b, c);
    if a == d || b == c || start.1 >= end.1 {
        return None;
    }
    let mut rails = 0u8;
    for n in nodes {
        let Some((parent, part)) = n.attribute("data-rv-id").and_then(|k| k.rsplit_once('/'))
        else {
            continue;
        };
        if parent != id {
            continue;
        }
        let (bit, x, y) = match part {
            "line" => (1, start, end),
            "side1" => (2, a, b),
            "side2" => (4, d, c),
            "bevel1" | "bevel2" => continue,
            _ => return None,
        };
        if rails & bit != 0
            || n.attribute("data-rv-part") != Some(part)
            || n.tag_name().name() != "line"
            || n.has_attribute("transform")
            || coords(*n, "x1", "y1")? != x
            || coords(*n, "x2", "y2")? != y
            || ![
                "data-rv-leg",
                "data-rv-state",
                "data-rv-mark",
                "data-rv-kind",
                "data-hash",
                "data-rv-var",
                "data-rv-line",
                "data-rv-line-end",
                "data-rv-from-site",
                "data-rv-to-site",
            ]
            .iter()
            .all(|&k| center.has_attribute(k) && n.attribute(k) == center.attribute(k))
        {
            return None;
        }
        rails |= bit;
    }
    matches!(rails, 1 | 6).then_some(Segment { start, end })
}

fn touches(center: Node<'_, '_>, point: Position, dot: Node<'_, '_>) -> bool {
    dot.tag_name().name() == "circle"
        && !dot.has_attribute("transform")
        && dot.attribute("data-rv-kind") == Some("dot")
        && ["data-hash", "data-rv-var"]
            .iter()
            .all(|&k| dot.attribute(k) == center.attribute(k))
        && coords(dot, "cx", "cy") == Some(point)
}

// The original source cuts are shared by an upright piece and a slope.
// Only the slope starts at the intermediate dot. Require the actual
// incident segments, their common lane, and the visible outer join.
fn bend(
    p: &Proven,
    proofs: &[Proven],
    nodes: &[Node<'_, '_>],
    incoming: &str,
) -> Option<(Segment, Segment)> {
    let center = *nodes.get(p.node)?;
    let slope = piece(nodes, center)?;
    if slope.start.0 == slope.end.0 {
        return None;
    }
    let prev = only(proofs.iter().filter(|s| {
        s.node != p.node
            && s.fact == p.fact
            && s.domain.witness == p.domain.witness
            && nodes.get(s.node).is_some_and(|n| {
                n.attribute("data-rv-state") == Some(incoming)
                    && [
                        "data-rv-leg",
                        "data-rv-kind",
                        "data-hash",
                        "data-rv-var",
                        "data-rv-line",
                        "data-rv-line-end",
                    ]
                    .iter()
                    .all(|&k| n.attribute(k) == center.attribute(k))
            })
    }))?;
    let approach = piece(nodes, nodes[prev.node])?;
    if approach.start.0 != approach.end.0 || approach.end != slope.start {
        return None;
    }
    only(nodes.iter().filter(|n| {
        n.attribute("data-rv-event") == Some("branch_join")
            && n.attribute("data-rv-line") == center.attribute("data-rv-line-end")
            && touches(center, slope.end, **n)
    }))?;
    Some((approach, slope))
}

// The outer branch join must have another real predecessor.
fn outer_join(c: &Compiler<'_, '_>, after: Location) -> Option<Location> {
    let tail = &c.mir[after.block];
    if after.statement_index != 0 || tail.is_cleanup {
        return None;
    }
    let TerminatorKind::Goto { target } = tail.terminator().kind else {
        return None;
    };
    let join = target.start_location();
    let exit = Location {
        block: after.block,
        statement_index: tail.statements.len(),
    };
    if !c.real_edge(exit, join)
        || !c
            .prev
            .get(&join)?
            .iter()
            .any(|&q| q != exit && c.real_edge(q, join) && !c.mir[q.block].is_cleanup)
    {
        return None;
    }
    Some(join)
}

impl<'a, 'tcx> State<'a, 'tcx> {
    fn after_guard(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &Proven,
        proofs: &[Proven],
        nodes: &[Node<'_, '_>],
        rows: &marks::Rows,
    ) -> Option<(MarkWitness, Fact, String)> {
        let Fact::Access { place, access, .. } = &p.fact else {
            return None;
        };
        let (label, kind) = match access {
            Access::ExclusiveLoan
                if p.execution.exclusive.as_ref() == Some(place) && p.execution.mutable_owner =>
            {
                ("revoked_privilege", LoanKind::Mutable)
            }
            Access::SharedLoan if p.execution.exclusive.is_none() => {
                ("partial_privilege", LoanKind::Shared)
            }
            _ => return None,
        };
        let center = *nodes.get(p.node)?;
        if !place.id.projection.is_empty()
            || place.ty != Category::Value
            || center.attribute("data-rv-kind")? != "branch_line"
            || center.attribute("data-rv-state")? != "full_privilege"
            || p.execution.capture_loan.is_some()
            || p.cue.is_some()
            || !p.context.is_empty()
        {
            return None;
        }
        let MarkWitness::DrawnSpan { to, arms, .. } = &p.domain.witness else {
            return None;
        };
        let &[Cut::Before(drop)] = to.as_slice() else {
            return None;
        };
        let Some(TerminatorKind::Drop {
            place: guard,
            target,
            replace: false,
            ..
        }) = c.term(drop)
        else {
            return None;
        };
        let guard = guard.as_local()?;
        let after = target.start_location();
        let (expr, index) = arrivals::written_branch(c, center)?;
        let arm = arrivals::body_of(expr, index)?;
        let brace = c.mir.source_info(drop).span;
        let row = center.attribute("data-rv-line-end")?;
        if arms.is_empty()
            || !c.real_edge(drop, after)
            || c.prev.get(&after)?.as_slice() != [drop]
            || c.mir[after.block].is_cleanup
            || brace.from_expansion()
            || brace.is_dummy()
            || !arm.span.contains(brace)
            || brace.hi() != arm.span.hi()
            || rows.get(&c.tcx.end_row_of(brace).0)?.0 != row.parse::<usize>().ok()?
            || center.attribute("data-rv-line")?.parse::<usize>().ok()?
                >= row.parse::<usize>().ok()?
        {
            return None;
        }
        let (vertical, slope) = bend(p, proofs, nodes, label)?;
        let end=only(proofs.iter().filter(|s|
            matches!(&s.fact,Fact::End{loan,possible:None,..} if loan.source==*place && loan.kind==kind)
            && matches!(s.domain.witness,MarkWitness::Edge(a,b) if (a,b)==(drop,after))
            && nodes.get(s.node).is_some_and(|n|n.attribute("data-rv-line")==Some(row) && touches(center,slope.start,*n))
        ))?;
        let Fact::End { loan, .. } = &end.fact else {
            return None;
        };
        let (issue, reference) = c.bwf.borrow_set.location_map().get_index(loan.index?)?;
        if reference.borrowed_place() != Place::from(place.id.local)
            || !arm.span.contains(c.mir.source_info(*issue).span)
            || !c.ends(*issue, loan, drop, after)
            || !proofs.iter().any(|s| {
                matches!(&s.fact,Fact::Drop{place,flag:false,..}
                if place.id.local==guard && place.id.projection.is_empty())
                    && matches!(s.domain.witness,MarkWitness::Point(Cut::At(at)) if at==drop)
            })
        {
            return None;
        }
        let start = only(nodes.iter().filter(|n| {
            touches(center, vertical.start, **n)
                && n.attribute("data-rv-line") == center.attribute("data-rv-line")
                && n.attribute("data-rv-event")
                    == Some(if kind == LoanKind::Mutable {
                        "mutable_lend"
                    } else {
                        "static_lend"
                    })
        }))?;
        let same_borrow = |s: &&Proven| {
            matches!(&s.fact,Fact::Borrow{loan:other,..} if other==loan)
                && matches!(s.domain.witness,MarkWitness::Point(Cut::At(at)) if at==*issue)
        };
        only(
            proofs
                .iter()
                .filter(same_borrow)
                .filter(|s| nodes[s.node] == *start),
        )?;
        if kind == LoanKind::Shared {
            let opened = only(
                proofs
                    .iter()
                    .filter(same_borrow)
                    .filter(|s| nodes[s.node].attribute("data-rv-kind") == Some("call")),
            )?;
            // A shared method receiver is labelled on the call. Its
            // dot must coincide with the same borrow on this column.
            let MarkWitness::DrawnSpan {
                from: Cut::AfterNormal(call),
                ..
            } = p.domain.witness
            else {
                return None;
            };
            if issue.block != call.block
                || issue.statement_index + 1 != call.statement_index
                || nodes[opened.node].attribute("data-rv-line") != start.attribute("data-rv-line")
                || nodes[opened.node].attribute("data-rv-var") != start.attribute("data-rv-var")
                || !matches!(c.term(call),Some(TerminatorKind::Call{args,destination,..})
                    if destination.as_local()==Some(guard) && matches!(args.first()?.node,Operand::Move(arg)
                        if arg==reference.assigned_place()))
            {
                return None;
            }
        }
        // Nothing can intervene between the drop and the arm's
        // outgoing edge. Require a genuine join on the other end.
        let tail = &c.mir[after.block];
        if !tail
            .statements
            .iter()
            .all(|s| matches!(s.kind,StatementKind::StorageDead(l) if l==guard))
        {
            return None;
        }
        self.released(c, place, drop, after)
    }

    // A borrow already present on entry to a one-row arm can end
    // inside it. Only the continuation of its last call is free.
    fn after_call(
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
                    loan: k,
                    mutable,
                    through,
                    guarded: false,
                    entire: true,
                    specific: true,
                    ..
                },
            ..
        } = &p.fact
        else {
            return None;
        };
        let MarkWitness::Edge(split, first) = p.domain.witness else {
            return None;
        };
        let center = *nodes.get(p.node)?;
        if center.attribute("data-rv-state")? != "full_privilege"
            || center.attribute("data-rv-kind")? != "branch_line"
            || p.cue.is_some()
            || !p.context.is_empty()
            || p.execution.capture_loan.is_some()
            || !place.id.projection.is_empty()
            || !c.real_edge(split, first)
            || !matches!(c.term(split), Some(TerminatorKind::SwitchInt { .. }))
        {
            return None;
        }
        let label = if *mutable {
            "revoked_privilege"
        } else {
            "partial_privilege"
        };
        let (_, slope) = bend(p, proofs, nodes, label)?;
        let row = center.attribute("data-rv-line-end")?;
        let end = only(proofs.iter().filter(|s| {
            matches!(&s.fact,Fact::End{loan,possible:None,..}
            if loan.index==Some(*k) && loan.source==*target)
                && nodes.get(s.node).is_some_and(|n| {
                    n.attribute("data-rv-line") == Some(row) && touches(center, slope.start, *n)
                })
        }))?;
        let Fact::End { loan, .. } = &end.fact else {
            return None;
        };
        let MarkWitness::Edge(at, after) = end.domain.witness else {
            return None;
        };
        let Some(TerminatorKind::Call {
            target: Some(dest), ..
        }) = c.term(at)
        else {
            return None;
        };
        let (expr, index) = arrivals::written_branch(c, center)?;
        let arm = arrivals::body_of(expr, index)?;
        let call = c.mir.source_info(at).span;
        let (issue, reference) = c.bwf.borrow_set.location_map().get_index(*k)?;
        let base = reference.borrowed_place();
        let local = place.id.local;
        let direct = base.as_local() == Some(local) && !through && place.ty == Category::Value;
        let reborrow = base.local == local
            && base.projection[..] == [ProjectionElem::Deref]
            && *through
            && place.ty == Category::MutRef;
        let line = row.parse::<usize>().ok()?;
        if !(direct || reborrow)
            || PlaceId::new(c.tcx, base) != target.id
            || !matches!(
                (loan.kind, *mutable),
                (LoanKind::Shared, false) | (LoanKind::Mutable, true)
            )
            || call.from_expansion()
            || call.is_dummy()
            || !arm.span.contains(call)
            || rows.get(&c.tcx.row_of(call).0)?.0 != line
            || rows.get(&c.tcx.end_row_of(arm.span).0)?.0 != line
            || center.attribute("data-rv-line")?.parse::<usize>().ok()? >= line
            || first != at.block.start_location()
            || c.prev.get(&first)?.as_slice() != [split]
            || !c.real_edge(at, after)
            || c.prev.get(&after)?.as_slice() != [at]
            || after != dest.start_location()
            || !c.ends(*issue, loan, at, after)
            || !self.in_scope(*k, at, false)
            || self.in_scope(*k, after, false)
        {
            return None;
        }
        // Restrict the suffix to retiring temporaries and producing
        // the block's unit value. Another access would need a new cut.
        for s in &c.mir[after.block].statements {
            match &s.kind {
                StatementKind::StorageDead(l) if *l != local => {}
                StatementKind::Assign(pair)
                    if pair
                        .0
                        .as_local()
                        .is_some_and(|x| x != local && c.mir.local_decls[x].ty.is_unit())
                        && matches!(&pair.1, Rvalue::Use(Operand::Constant(_))) => {}
                _ => return None,
            }
        }
        self.released(c, place, at, after)
    }

    fn released(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        place: &Named,
        at: Location,
        after: Location,
    ) -> Option<(MarkWitness, Fact, String)> {
        let join = outer_join(c, after)?;
        let w = MarkWitness::DrawnSpan {
            from: Cut::OnEdge(at, after),
            to: vec![Cut::Before(join)],
            avoid: vec![],
            arms: vec![],
        };
        let (mut fact, evidence) = self.access(c, &place.id, &w)?;
        let Fact::Access {
            access: Access::Read,
            copy: false,
            owned_type,
            ..
        } = &mut fact
        else {
            return None;
        };
        if !c.names.contains_key(&place.id.local) {
            return None;
        }
        match c.mir.local_decls[place.id.local].ty.kind() {
            ty::Adt(def, _) if !def.is_union() && place.ty == Category::Value => {
                *owned_type = Some(c.tcx.item_name(def.did()).to_string())
            }
            ty::Ref(_, _, m) if m.is_mut() && place.ty == Category::MutRef => {}
            _ => return None,
        }
        Some((
            w,
            fact,
            format!(
                "{evidence}; normal edge {at:?} -> {after:?} releases the arm loan before {join:?}"
            ),
        ))
    }

    // In a single-row else-if the inner join and the move may share
    // a dot. The vertical piece approaches the test. The slope leaves
    // the inner join, so both of the test's outcomes must be sampled.
    fn after_inner_join(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &Proven,
        proofs: &[Proven],
        nodes: &[Node<'_, '_>],
        rows: &marks::Rows,
    ) -> Option<(MarkWitness, Fact, String)> {
        use rustc_hir::ExprKind;
        let Fact::Access {
            place,
            access: Access::Initialized,
            copy: false,
            ..
        } = &p.fact
        else {
            return None;
        };
        let center = *nodes.get(p.node)?;
        if !place.id.projection.is_empty()
            || place.ty != Category::Value
            || center.attribute("data-rv-state")? != "full_privilege_uninit"
            || center.attribute("data-rv-kind")? != "branch_line"
            || p.cue.is_some()
            || !p.context.is_empty()
            || p.arm.is_some()
        {
            return None;
        }
        let MarkWitness::Union(cuts) = &p.domain.witness else {
            return None;
        };
        let [MarkWitness::Point(Cut::Before(entry))] = cuts.as_slice() else {
            return None;
        };
        let (_, slope) = bend(p, proofs, nodes, "full_privilege")?;
        let row = center.attribute("data-rv-line-end")?;
        let (outer, index) = arrivals::written_branch(c, center)?;
        let ExprKind::If(_, _, Some(inner)) = outer.kind else {
            return None;
        };
        let ExprKind::If(cond, yes, None) = inner.kind else {
            return None;
        };
        let line = row.parse::<usize>().ok()?;
        if index != 1
            || inner.span.from_expansion()
            || inner.span.is_dummy()
            || rows.get(&c.tcx.row_of(inner.span).0)?.0 != line
            || rows.get(&c.tcx.end_row_of(inner.span).0)?.0 != line
            || center.attribute("data-rv-line")?.parse::<usize>().ok()? >= line
            || entry.statement_index != 0
        {
            return None;
        }
        let dot = only(nodes.iter().filter(|n| {
            n.attribute("data-rv-line") == Some(row)
                && n.attribute("data-rv-event") == Some("move branch_join")
                && touches(center, slope.start, **n)
        }))?;
        let sites = dot.attribute("data-rv-site")?;
        let transition = only(proofs.iter().filter(|s| {
            matches!(&s.fact,Fact::Move{source,..} if source==place)
                && nodes.get(s.node).is_some_and(|n| {
                    n.attribute("data-rv-line") == Some(row)
                        && n.attribute("data-rv-kind") == Some("arrow")
                        && n.attribute("data-rv-var") == dot.attribute("data-rv-var")
                        && n.attribute("data-rv-from-site")
                            .is_some_and(|site| sites.split_whitespace().any(|other| other == site))
                })
        }))?;
        let MarkWitness::Point(Cut::At(at)) = transition.domain.witness else {
            return None;
        };
        let (test, taken) = transition.arm?;
        let Some(TerminatorKind::SwitchInt { targets, discr, .. }) = c.term(test) else {
            return None;
        };
        let bypass = targets.target_for_value(0).start_location();
        if test.block != entry.block
            || !discr.ty(&c.mir.local_decls, c.tcx).is_bool()
            || c.mir.source_info(test).span != cond.span
            || targets.target_for_value(1).start_location() != taken
            || taken == bypass
            || at.block != taken.block
            || !yes.span.contains(c.mir.source_info(at).span)
            || ![taken, bypass].iter().all(|q| {
                c.real_edge(test, *q)
                    && c.prev.get(q).is_some_and(|v| v.as_slice() == [test])
                    && !c.mir[q.block].is_cleanup
            })
        {
            return None;
        }
        let base = Place::from(place.id.local);
        let LookupResult::Exact(path) = self.md.rev_lookup.find(base.as_ref()) else {
            return None;
        };
        if !self.md.loc_map[at]
            .iter()
            .any(|&m| self.md.moves[m].path == path)
        {
            return None;
        }
        let (slot, Rvalue::Use(Operand::Move(moved))) = c.assignment(at)? else {
            return None;
        };
        let call = at.successor_within_block();
        let Some(TerminatorKind::Call {
            target: Some(next),
            args,
            ..
        }) = c.term(call)
        else {
            return None;
        };
        let tail = next.start_location();
        if *moved != base
            || slot.as_local().is_none()
            || !args
                .iter()
                .any(|arg| matches!(arg.node,Operand::Move(x) if x==*slot))
            || !yes.span.contains(c.mir.source_info(call).span)
            || !c.real_edge(call, tail)
            || c.prev.get(&tail)?.as_slice() != [call]
        {
            return None;
        }
        let incoming = |block: Location| {
            let data = &c.mir[block.block];
            let end = Location {
                block: block.block,
                statement_index: data.statements.len(),
            };
            let TerminatorKind::Goto { target } = data.terminator().kind else {
                return None;
            };
            (c.mir.source_info(end).span == inner.span
                && c.real_edge(end, target.start_location())
                && !data.is_cleanup)
                .then_some((end, target.start_location()))
        };
        let (missing, join) = incoming(tail)?;
        let (present, same) = incoming(bypass)?;
        if join != same
            || c.prev.get(&join)?.len() != 2
            || present == missing
            || !c.mir[join.block]
                .statements
                .iter()
                .all(|s| matches!(s.kind,StatementKind::StorageDead(l) if l!=base.local))
            || self.sample(c, base, &[path], missing) != Some(Access::Moved { possible: false })
            || self.sample(c, base, &[path], present) != Some(Access::Read)
            || self.sample(c, base, &[path], test) != Some(Access::Read)
        {
            return None;
        }
        let merged = outer_join(c, join)?;
        let w = MarkWitness::DrawnSpan {
            from: Cut::Before(join),
            to: vec![Cut::Before(merged)],
            avoid: vec![],
            arms: vec![],
        };
        let (fact, evidence) = self.access(c, &place.id, &w)?;
        if !matches!(&fact,Fact::Access{place:q,access:Access::Moved{possible:true},..} if q==place)
        {
            return None;
        }
        Some((w,fact,format!("{evidence}; consumed at {at:?} through {missing:?}, initialized at {present:?}, join {join:?} before {merged:?}")))
    }

    pub(in super::super) fn cleanup_slopes(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        out: &mut [Proven],
        nodes: &[Node<'_, '_>],
        rows: &marks::Rows,
    ) {
        for j in 0..out.len() {
            if let Some((w, fact, evidence)) = self
                .after_guard(c, &out[j], out, nodes, rows)
                .or_else(|| self.after_call(c, &out[j], out, nodes, rows))
                .or_else(|| self.on_match_arm(c, &out[j], out, nodes, rows))
                .or_else(|| self.after_inner_join(c, &out[j], out, nodes, rows))
            {
                let p = &mut out[j];
                p.domain.witness = w;
                p.fact = fact;
                p.evidence = evidence;
                p.execution.exclusive = None;
            }
        }
    }
}
