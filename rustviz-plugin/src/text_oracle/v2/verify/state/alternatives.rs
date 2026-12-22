//! Outgoing alternatives can retain a move from either payload. The
//! generated interval can start on just one guard, or at a different
//! arm’s merge. Use the written arm to identify the real result cuts.
use super::*;
use crate::row_space::RowOf;
use roxmltree::Node;
use rustc_hir::{self as hir, ExprKind};

mod fallthrough;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Boundary {
    GuardedResult,
    Residual,
    Incoming,
    InnerJoin,
    Retry,
}

struct Take {
    at: Location,
    path: MovePathIndex,
    dest: Local,
    part: Named,
}

impl<'tcx> State<'_, 'tcx> {
    // Count actual moves under the selected pattern. Both alternatives
    // must initialize the very same binding from disjoint enum payloads.
    fn pair_moves(
        &self,
        c: &Compiler<'_, 'tcx>,
        slot: &PlaceId,
        pattern: rustc_span::Span,
    ) -> Option<[Take; 2]> {
        let mut takes = Vec::new();
        for m in self.md.moves.iter() {
            let raw = self.md.move_paths[m.path].place;
            let at = m.source;
            if raw.local != slot.local || !c.reachable.contains(&at) {
                continue;
            }
            let span = c.mir.source_info(at).span;
            if !pattern.contains(span) {
                continue;
            }
            let (to, Rvalue::Use(Operand::Move(source))) = c.assignment(at)? else {
                return None;
            };
            if span.is_dummy()
                || span.from_expansion()
                || *source != raw
                || !matches!(
                    raw.projection.as_slice(),
                    [
                        ProjectionElem::Field(..),
                        ProjectionElem::Downcast(..),
                        ProjectionElem::Field(..)
                    ]
                )
            {
                return None;
            }
            takes.push(Take {
                at,
                path: m.path,
                dest: to.as_local()?,
                part: c.named(raw)?,
            });
        }
        let [mut a, mut b]: [Take; 2] = takes.try_into().ok()?;
        if slot.contains(&b.part.id) {
            std::mem::swap(&mut a, &mut b)
        }
        if a.dest != b.dest
            || a.dest == slot.local
            || !slot.contains(&a.part.id)
            || slot.contains(&b.part.id)
        {
            return None;
        }
        Some([a, b])
    }

    // The guard switch selecting each move is identified by the arm’s
    // positive edges. The only entry to the join from that arm must be
    // the terminator of this particular body, after the pattern moves.
    fn guard_result(
        c: &Compiler<'_, 'tcx>,
        r: &Request,
        n: Node<'_, '_>,
        arm: &hir::Arm<'_>,
        takes: &[Take; 2],
    ) -> Option<Location> {
        let MarkWitness::DrawnSpan {
            from: Cut::AfterNormal(start),
            to,
            arms,
            ..
        } = &r.domain.witness
        else {
            return None;
        };
        let [Cut::Before(end)] = to.as_slice() else {
            return None;
        };
        let guard = arm.guard?.span;
        let body = arm.body.span;
        if guard.from_expansion()
            || body.from_expansion()
            || body.is_dummy()
            || c.rows.get(&c.tcx.end_row_of(body).0)?.0
                != n.attribute("data-rv-line")?.parse::<usize>().ok()?
            || n.attribute("data-rv-line-end")?.parse::<usize>().ok()?
                <= c.rows.get(&c.tcx.end_row_of(body).0)?.0
        {
            return None;
        }
        let edges = takes
            .iter()
            .map(|m| c.branch(m.at))
            .collect::<Option<BTreeSet<_>>>()?;
        if edges.len() != 2
            || !edges.iter().any(|(a, _)| a == start)
            || edges
                .iter()
                .any(|&(a, b)| !c.real_edge(a, b) || !guard.contains(c.mir.source_info(a).span))
            || !arms.iter().any(|choices| {
                choices
                    .iter()
                    .filter_map(|&(a, b, yes)| yes.then_some((a, b)))
                    .collect::<BTreeSet<_>>()
                    == edges
            })
        {
            return None;
        }
        Self::result_edge(c, body, *end)
    }

    fn result_edge(
        c: &Compiler<'_, 'tcx>,
        body: rustc_span::Span,
        end: Location,
    ) -> Option<Location> {
        let mut incoming = c.prev.get(&end)?.iter().copied().filter(|&at| {
            let s = c.mir.source_info(at).span;
            let Some(TerminatorKind::Goto { target }) = c.term(at) else {
                return false;
            };
            !s.is_dummy()
                && !s.from_expansion()
                && body.contains(s)
                && c.real_edge(at, end)
                && target.start_location() == end
        });
        let exit = incoming.next()?;
        incoming.next().is_none().then_some(exit)
    }

    fn field_exit(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        r: &Request,
        n: Node<'_, '_>,
        slot: &PlaceId,
        branch: &'tcx hir::Expr<'tcx>,
        index: usize,
        residual: bool,
    ) -> Option<(Fact, MarkWitness, String)> {
        let ExprKind::Match(_, arms, hir::MatchSource::Normal) = branch.kind else {
            return None;
        };
        let arm = arms.get(index)?;
        if slot.projection.len() != 1
            || arm.pat.span.from_expansion()
            || !matches!(arm.pat.kind, hir::PatKind::Or(_))
        {
            return None;
        }
        let moves = self.pair_moves(c, slot, arm.pat.span)?;
        let [a, b] = &moves;
        let exit = if residual {
            let MarkWitness::Span { from, to } = &r.domain.witness else {
                return None;
            };
            let [Cut::Before(stop)] = to.as_slice() else {
                return None;
            };
            let TerminatorKind::Call {
                func,
                destination,
                target: Some(_),
                ..
            } = c.term(*stop)?
            else {
                return None;
            };
            let span = c.mir.source_info(*stop).span.source_callsite();
            if !from.is_empty()
                || destination.as_local() != Some(RETURN_PLACE)
                || arm.guard.is_some()
                || !arm.body.span.contains(span)
                || !c
                    .tcx
                    .is_lang_item(func.const_fn_def()?.0, hir::LangItem::TryTraitFromResidual)
                || c.rows.get(&c.tcx.row_of(span).0)?.0
                    != n.attribute("data-rv-line")?.parse::<usize>().ok()?
            {
                return None;
            }
            *stop
        } else {
            Self::guard_result(c, r, n, arm, &moves)?
        };
        if self.histories(c, a.path, b.path, exit) != BTreeSet::from([[true, false], [false, true]])
        {
            return None;
        }
        let witness = MarkWitness::Point(Cut::Before(exit));
        let (fact, evidence) = self.access(c, slot, &witness)?;
        let Fact::Access {
            place,
            access:
                Access::PartMoved {
                    missing: Some(missing),
                    readable: None,
                },
            ..
        } = &fact
        else {
            return None;
        };
        if place.id != *slot || missing.id != a.part.id {
            return None;
        }
        Some((
            fact,
            witness,
            format!(
                "{evidence}; pattern {:?}, exclusive moves {:?} or {:?} to {:?} before {exit:?}",
                arm.pat.hir_id, a.at, b.at, a.dest
            ),
        ))
    }

    // A nested tail match can end on the very same block as the
    // enclosing decision. One recorded predecessor describes just one
    // inner arm. Read both inner results before the outer arm joins.
    pub(super) fn inner_result(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        r: &Request,
        n: Node<'_, '_>,
        slot: &PlaceId,
        branch: &hir::Expr<'_>,
        index: usize,
    ) -> Option<(Fact, MarkWitness, String)> {
        if !slot.projection.is_empty() || index != 1 {
            return None;
        }
        let ExprKind::If(_, _, Some(no)) = branch.kind else {
            return None;
        };
        let ExprKind::Block(block, _) = no.kind else {
            return None;
        };
        let inner = block.expr?;
        let ExprKind::Match(_, arms, hir::MatchSource::Normal) = inner.kind else {
            return None;
        };
        if arms.len() != 2
            || inner.span.from_expansion()
            || c.rows.get(&c.tcx.end_row_of(inner.span).0)?.0
                != n.attribute("data-rv-line")?.parse::<usize>().ok()?
            || c.rows.get(&c.tcx.end_row_of(no.span).0)?.0
                != n.attribute("data-rv-line-end")?.parse::<usize>().ok()?
        {
            return None;
        }
        let MarkWitness::Span { from, to } = &r.domain.witness else {
            return None;
        };
        let ([Cut::OnEdge(observed, join)], [Cut::Before(stop)]) = (from.as_slice(), to.as_slice())
        else {
            return None;
        };
        if observed != stop || !c.real_edge(*observed, *join) {
            return None;
        }
        let place = Self::product_place(c, slot)?;
        let paths = self.field_paths(place)?;
        let mut exits = BTreeSet::new();
        let mut taken = None;
        let mut intact = None;
        for arm in arms {
            if arm.guard.is_some()
                || arm.body.span.from_expansion()
                || arm.pat.span.from_expansion()
            {
                return None;
            }
            let at = Self::result_edge(c, arm.body.span, *join)?;
            if !exits.insert(at) {
                return None;
            }
            // Sample the exact predecessor result. There is no
            // unconditional read at the common join.
            match self.sample(c, place, &paths, at)? {
                Access::Read if intact.is_none() => intact = Some(at),
                Access::Partial { missing, .. } if taken.is_none() => {
                    let mut moves = self.md.moves.iter().filter(|m| {
                        let raw = self.md.move_paths[m.path].place;
                        let s = c.mir.source_info(m.source).span;
                        raw.local == slot.local
                            && !s.is_dummy()
                            && !s.from_expansion()
                            && arm.pat.span.contains(s)
                            && matches!(
                                raw.projection.as_slice(),
                                [ProjectionElem::Downcast(..), ProjectionElem::Field(..)]
                            )
                            && PlaceId::new(c.tcx, raw) == missing.id
                            && m.source.dominates(at, c.mir.basic_blocks.dominators())
                    });
                    let movement = moves.next()?;
                    if moves.next().is_some() || !self.moved_in_execution(c, movement.path, at) {
                        return None;
                    }
                    taken = Some((missing, movement.source, at));
                }
                _ => return None,
            }
        }
        let (missing, moved, exit) = taken?;
        let kept = intact?;
        if !exits.contains(observed) {
            return None;
        }
        let witness = MarkWitness::Union(
            exits
                .into_iter()
                .map(|at| MarkWitness::Point(Cut::Before(at)))
                .collect(),
        );
        let fact = self.mixed_part(c, slot, *join, &witness, &missing)?;
        let evidence = format!(
            "nested match {:?}: move at {moved:?} reaches {exit:?}, intact at {kept:?} before {join:?}",
            inner.hir_id
        );
        Some((fact, witness, evidence))
    }

    // The incoming alternatives must explain the actual denial at the
    // merge, including the exact missing projection. Retain the visits
    // on this arm as the proof domain, excluding other incoming arms.
    pub(super) fn mixed_part(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        slot: &PlaceId,
        join: Location,
        witness: &MarkWitness,
        missing: &Named,
    ) -> Option<Fact> {
        let (mut fact, _) = self.access(c, slot, &MarkWitness::Point(Cut::Before(join)))?;
        let Fact::Access {
            access:
                Access::PartMoved {
                    missing: Some(part),
                    readable: None,
                },
            span,
            readable_fields,
            ..
        } = &mut fact
        else {
            return None;
        };
        if part.id != missing.id || !readable_fields.is_empty() {
            return None;
        }
        *span = Self::sampling_points(c, witness)?.1;
        Some(fact)
    }

    // Only follow a unique normal continuation. In particular a MIR
    // FalseEdge has one real target and an imaginary borrowck edge.
    fn route_to(c: &Compiler<'_, 'tcx>, mut at: Location, end: Location) -> Option<Vec<Location>> {
        let mut route = Vec::new();
        loop {
            route.push(at);
            if at == end {
                return Some(route);
            }
            if route.len() > c.next.len() {
                return None;
            }
            let mut choices = c
                .next
                .get(&at)?
                .iter()
                .copied()
                .filter(move |&b| c.real_edge(at, b) && !c.mir[b.block].is_cleanup);
            at = choices.next()?;
            if choices.next().is_some() {
                return None;
            }
        }
    }

    // The first arm moves only on guard success. On failure its shared
    // loan ends instead. A second binding can take that same payload
    // later. Require the actual end and move dots on the selected leg.
    fn before_retry(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        r: &Request,
        n: Node<'_, '_>,
        slot: &PlaceId,
        branch: &hir::Expr<'_>,
        index: usize,
        nodes: &[Node<'_, '_>],
        out: &[Proven],
    ) -> Option<String> {
        use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
        let ExprKind::Match(_, arms, hir::MatchSource::Normal) = branch.kind else {
            return None;
        };
        let prior = arms.get(index.checked_sub(1)?)?;
        let guard = prior.guard?;
        let next = arms.get(index)?;
        if !slot.projection.is_empty()
            || next.guard.is_some()
            || guard.span.from_expansion()
            || prior.pat.span.from_expansion()
            || next.pat.span.from_expansion()
        {
            return None;
        }
        let MarkWitness::Span { from, to } = &r.domain.witness else {
            return None;
        };
        let ([Cut::AfterNormal(other)], [Cut::Before(stop)]) = (from.as_slice(), to.as_slice())
        else {
            return None;
        };
        let MarkHandle::Stroke {
            hash,
            leg,
            row,
            end,
            body,
            ..
        } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        let (switch, success) = c.branch(*other)?;
        if row >= end
            || !guard.span.contains(c.mir.source_info(switch).span)
            || !prior.pat.span.contains(c.mir.source_info(*other).span)
            || !c.real_edge(switch, success)
        {
            return None;
        }
        let dot = |p: &Proven| {
            let d = nodes.get(p.node)?;
            let MarkHandle::Dot {
                body: b,
                hash: h,
                leg: ref g,
                row: line,
                ..
            } = MarkHandle::parse(d.attribute("data-rv-mark")?)?
            else {
                return None;
            };
            (b == body && h == hash && *g == leg && p.domain.body == r.domain.body).then_some(line)
        };
        let mut ready = out.iter().filter_map(|p| {
            let (Fact::End { loan, .. }, MarkWitness::Edge(at, failed)) =
                (&p.fact, &p.domain.witness)
            else {
                return None;
            };
            (*at == switch && *failed != success && dot(p)? == row && c.real_edge(switch, *failed))
                .then_some((*failed, loan))
        });
        let (failed, loan) = ready.next()?;
        if ready.next().is_some() || !slot.contains(&loan.source.id) {
            return None;
        }
        let mut ends = out.iter().filter_map(|p| {
            let (Fact::PartTaken { place, part, .. }, MarkWitness::Point(Cut::At(at))) =
                (&p.fact, &p.domain.witness)
            else {
                return None;
            };
            (place.id == *slot
                && part.id == loan.source.id
                && dot(p)? == end
                && next.pat.span.contains(c.mir.source_info(*at).span))
            .then_some(*at)
        });
        let take = ends.next()?;
        if ends.next().is_some() {
            return None;
        }
        let moved_path = |at| {
            let (_, Rvalue::Use(Operand::Move(source))) = c.assignment(at)? else {
                return None;
            };
            if PlaceId::new(c.tcx, *source) != loan.source.id
                || c.mir.source_info(at).span.from_expansion()
            {
                return None;
            }
            let LookupResult::Exact(k) = self.md.rev_lookup.find(source.as_ref()) else {
                return None;
            };
            if !self.md.loc_map[at]
                .iter()
                .any(|&m| self.md.moves[m].path == k)
            {
                return None;
            }
            Some(k)
        };
        if moved_path(*other)? != moved_path(take)? {
            return None;
        }
        Self::route_to(c, success, *other)?;
        Self::route_to(c, take, *stop)?;
        let route = Self::route_to(c, failed, take)?;
        let place = Self::product_place(c, slot)?;
        let parts = self.field_paths(place)?;
        // There is a single real corridor here. Require the whole
        // value at every point through the input to the later move.
        for &at in &route {
            if self.in_scope(loan.index?, at, false)
                || self.sample(c, place, &parts, at)? != Access::Read
            {
                return None;
            }
        }
        Some(format!("guard loan {} ends on {switch:?} to {failed:?}, whole available through {route:?} until move at {take:?}, sibling move at {other:?}",loan.index?))
    }

    pub(in super::super) fn alternative_fields(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        out: &mut Vec<Proven>,
        requests: &[Request],
        nodes: &[Node<'_, '_>],
        extra: &mut marks::Extra<'_>,
    ) {
        let body = c.mir.source.def_id().index.as_u32();
        // One neutral arm label may be refined. Never replace a
        // teaching clause or a second proof that shares the polygon.
        let mut by_node = BTreeMap::new();
        for (i, p) in out.iter().enumerate() {
            by_node
                .entry(p.node)
                .and_modify(|old| *old = None)
                .or_insert(Some(i));
        }
        for r in requests {
            if r.domain.body.def_index() != body || r.domain.view != View::Borrowck {
                continue;
            }
            let Some(&n) = nodes.get(r.node) else {
                continue;
            };
            if n.attribute("data-rv-kind") != Some("branch_line") || n.has_attribute("data-rv-part")
            {
                continue;
            }
            let (slot, boundary) = match (
                &r.question,
                n.attribute("data-rv-rule"),
                n.attribute("data-rv-state"),
            ) {
                (Question::Access(slot), Some("exit"), Some("full_privilege"))
                    if !slot.projection.is_empty() =>
                {
                    (slot, Boundary::GuardedResult)
                }
                (
                    Question::MergedAccess(slot, paths),
                    Some("fork_cell"),
                    Some("full_privilege"),
                ) if paths.is_empty() && n.attribute("data-rv-incoming") == Some("true") => {
                    (slot, Boundary::Residual)
                }
                (
                    Question::Access(slot),
                    Some("observed"),
                    Some("full_privilege" | "full_privilege_uninit"),
                ) if slot.projection.is_empty() => (slot, Boundary::InnerJoin),
                (Question::Access(slot), Some("entry"), Some("full_privilege"))
                    if slot.projection.is_empty() =>
                {
                    (slot, Boundary::Incoming)
                }
                (Question::Access(slot), Some("exit"), Some("full_privilege_uninit"))
                    if slot.projection.is_empty() =>
                {
                    (slot, Boundary::Retry)
                }
                _ => continue,
            };
            let residual = boundary == Boundary::Residual;
            let Some((hash, branch, index)) = Self::registered(c, extra, n, r, slot, residual)
            else {
                continue;
            };
            let prior = match by_node.get(&r.node) {
                None if residual => None,
                Some(Some(i)) if !residual => {
                    let Fact::Caption {
                        label:
                            captions::Label::Arm {
                                hash: h,
                                branch: br,
                                index: j,
                                subject,
                                gray: false,
                                ..
                            },
                    } = &out[*i].fact
                    else {
                        continue;
                    };
                    if hash != *h
                        || *br != branch.hir_id.local_id.as_u32()
                        || *j != index
                        || subject != slot
                    {
                        continue;
                    }
                    Some(*i)
                }
                _ => continue,
            };
            if matches!(boundary, Boundary::Incoming | Boundary::InnerJoin) {
                if let Some((fact, witness, evidence, partial)) =
                    self.fallthrough(c, r, n, slot, branch, index)
                {
                    let Some(i) = prior else { continue };
                    if extra
                        .alternatives
                        .possible_move(nodes, n, partial)
                        .is_some()
                    {
                        let p = &mut out[i];
                        p.domain = r.domain.clone();
                        p.domain.witness = witness;
                        p.fact = fact;
                        p.evidence = evidence;
                        p.context.clear();
                    }
                    continue;
                }
                if boundary == Boundary::Incoming {
                    continue;
                }
            }
            if boundary == Boundary::Retry {
                let Some(proof) = self.before_retry(c, r, n, slot, branch, index, nodes, out)
                else {
                    continue;
                };
                if let Some(i) = prior {
                    if extra.alternatives.prepare(nodes, n, false).is_none() {
                        continue;
                    }
                    out[i].evidence.push_str(&format!("; {proof}"));
                }
                continue;
            }
            let Some((fact, witness, evidence)) = (if boundary == Boundary::InnerJoin {
                self.inner_result(c, r, n, slot, branch, index)
            } else {
                self.field_exit(c, r, n, slot, branch, index, residual)
            }) else {
                continue;
            };
            if extra.alternatives.prepare(nodes, n, true).is_none() {
                continue;
            }
            if let Some(i) = prior {
                let p = &mut out[i];
                p.domain = r.domain.clone();
                p.domain.witness = witness;
                p.fact = fact;
                p.evidence = evidence;
                p.context.clear();
            } else if residual {
                let restriction = super::denied::Restriction { fact, witness, evidence };
                out.push(restriction.prove(r.node, r.domain.clone()));
            }
        }
    }

    // Cross-check the registered handle and both sites against the
    // original request. A name or an overlapping row cannot select it.
    pub(super) fn registered(
        c: &Compiler<'_, 'tcx>,
        extra: &marks::Extra<'_>,
        n: Node<'_, '_>,
        r: &Request,
        slot: &PlaceId,
        residual: bool,
    ) -> Option<(u64, &'tcx hir::Expr<'tcx>, usize)> {
        use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
        let (MarkRef::Piece { from, to } | MarkRef::Stroke { from, to, .. }) = r.domain.mark else {
            return None;
        };
        let MarkHandle::Stroke {
            body, hash, leg, ..
        } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        let (def, cols) = extra.columns.get(&hash)?;
        if body != r.domain.body.def_index()
            || *def != body
            || cols.as_slice() != std::slice::from_ref(slot)
            || n.attribute("data-hash")?.parse::<u64>().ok()? != hash
            || n.attribute("data-rv-from-site")? != format!("{body}:{}", from.0)
            || n.attribute("data-rv-to-site")? != format!("{body}:{}", to.0)
            || n.attribute("data-rv-leg")?
                != leg
                    .0
                    .iter()
                    .map(|(br, i)| format!("{}.{i}", br.0))
                    .collect::<Vec<_>>()
                    .join("/")
        {
            return None;
        }
        let owner = c
            .tcx
            .local_def_id_to_hir_id(c.mir.source.def_id().as_local()?)
            .owner;
        let expr = |id| {
            let hir::Node::Expr(e) = c
                .tcx
                .hir_owner_nodes(owner)
                .nodes
                .get(hir::ItemLocalId::from_u32(id))?
                .node
            else {
                return None;
            };
            Some(e)
        };
        let mut legs = leg.0.iter().rev();
        if residual {
            let (inner, which) = legs.next()?;
            let expression = expr(inner.0)?;
            let ExprKind::Match(_, arms, hir::MatchSource::TryDesugar(_)) = expression.kind else {
                return None;
            };
            let MarkWitness::Span { to, .. } = &r.domain.witness else {
                return None;
            };
            let [Cut::Before(op)] = to.as_slice() else {
                return None;
            };
            if !matches!(arms.get(*which)?.body.kind, ExprKind::Ret(Some(_)))
                || !expression
                    .span
                    .source_callsite()
                    .source_equal(c.mir.source_info(*op).span.source_callsite())
            {
                return None;
            }
        }
        let (br, index) = legs.next()?;
        let e = expr(br.0)?;
        if e.span.from_expansion() || c.shadowed.contains(&slot.local) {
            return None;
        }
        Some((hash, e, *index))
    }
}
