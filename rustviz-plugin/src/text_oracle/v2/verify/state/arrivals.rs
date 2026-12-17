//! A lane ends *before* it merges. A compiler observation at the
//! shared entry is insufficient evidence of a denial on that lane.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{self as hir, ExprKind, Node};

type Choice = (Location, Location, bool);

// Only a single shared cut qualifies. A positive-length visit keeps
// its ordinary universal check, including intervening boundaries.
fn shared(w: &MarkWitness) -> Option<(Location, &[Choice])> {
    match w {
        MarkWitness::DrawnSpan { from, to, arms, .. } => {
            let [Cut::Before(at)] = to.as_slice() else {
                return None;
            };
            if !matches!(*from, Cut::OnEdge(_, z) | Cut::Before(z) if z == *at) {
                return None;
            }
            Some((*at, arms.last()?))
        }
        MarkWitness::Union(ws) => {
            let candidate = shared(ws.first()?)?;
            ws.iter()
                .all(|w| shared(w) == Some(candidate))
                .then_some(candidate)
        }
        _ => None,
    }
}

impl<'tcx> State<'_, 'tcx> {
    // A whole MoveOut on an imaginary arm can coexist with
    // a real conditional field move. Neither evidence substitutes
    // for the other. Require the checked leg and executable entries
    // to this exact singleton and no intervening write on either.
    fn checked_with_part(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        proof: &mut Proven,
        node: roxmltree::Node<'_, '_>,
        rows: &marks::Rows,
    ) -> Option<()> {
        let Fact::Access {
            place,
            access: Access::Moved { possible: true },
            ..
        } = &proof.fact
        else {
            return None;
        };
        let MarkWitness::Span { from, to } = &proof.domain.witness else {
            return None;
        };
        let ([Cut::OnEdge(a, at)], [Cut::Before(z)]) = (from.as_slice(), to.as_slice()) else {
            return None;
        };
        if at != z || at.statement_index != 0 || !c.real_edge(*a, *at) {
            return None;
        }
        let owner = Place::from(place.id.local);
        let whole = c.named(owner)?;
        let paths = self.field_paths(owner)?;
        let preds = c.prev.get(at)?;
        if !preds.iter().any(|&q| !c.real_edge(q, *at)) {
            return None;
        }
        let mut work = vec![*at];
        let mut seen = BTreeSet::new();
        let mut checked = BTreeSet::new();
        let mut real = BTreeSet::new();
        while let Some(q) = work.pop() {
            if !seen.insert(q) {
                continue;
            }
            if q == START_BLOCK.start_location() { continue; }
            for &r in c.prev.get(&q)? {
                if self.md.init_loc_map[r].iter().any(|&i|
                        self.md.move_paths[self.md.inits[i].path].place.local==owner.local) ||
                    c.mir[r.block].statements.get(r.statement_index).is_some_and(|s|
                        matches!(s.kind,StatementKind::StorageLive(l)|StatementKind::StorageDead(l) if l==owner.local)){
                    continue
                }
                for &m in &self.md.loc_map[r] {
                    let k = self.md.moves[m].path;
                    if !paths.contains(&k) {
                        continue;
                    }
                    if c.reachable.contains(&r) {
                        real.insert((k, r));
                    } else if k == paths[0] {
                        checked.insert(r);
                    }
                }
                work.push(r);
            }
        }
        if checked.len() != 1 || real.len() != 1 {
            return None;
        }
        let moved = *checked.first()?;
        let &(k, event) = real.first()?;
        let child = c.named(self.md.move_paths[k].place)?;
        if !matches!(
            child.id.projection.as_slice(),
            [crate::facts::EndProjection::Field(_)]
        ) || !(place.id == whole.id || place.id == child.id)
        {
            return None;
        }
        self.seek(*at, false);
        if !self.uninit.get().contains(paths[0])
            || !self.init.get().contains(paths[0])
            || !self.uninit.get().contains(k)
            || !self.init.get().contains(k)
        {
            return None;
        }
        let row = |q| {
            rows.get(&c.tcx.row_of(c.mir.source_info(q).span.source_callsite()).0)
                .map(|x| x.0)
        };
        let line = row(moved)?;
        let taken = row(event)?;
        let lo = node.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = node.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if taken >= lo || !(lo..hi).contains(&line) {
            return None;
        }
        proof.evidence.push_str(&format!(
            "; checked whole MoveOut {moved:?}, real field MoveOut {event:?} at merge {at:?}"
        ));
        if let Fact::Access { access, .. } = &mut proof.fact {
            *access = Access::CheckedWithPart {
                whole,
                line,
                child,
                taken,
            };
        }
        Some(())
    }
    pub(super) fn resolve_arrival(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &mut Proven,
        node: roxmltree::Node<'_, '_>,
        rows: &marks::Rows,
    ) -> Option<()> {
        let Fact::Access { place, access, .. } = &p.fact else {
            return None;
        };
        let field = match access {
            Access::Moved { possible: true } => None,
            Access::PartMoved {
                missing: Some(name),
                ..
            } => Some(name),
            _ => return None,
        };
        let exact = Self::product_place(c, &place.id)?;
        let paths = self.field_paths(exact)?;
        if field.is_none() && self.checked_with_part(c, p, node, rows).is_some() {
            return Some(());
        }
        let Fact::Access { place, access, .. } = &p.fact else {
            return None;
        };
        let field = match access {
            Access::PartMoved {
                missing: Some(name),
                ..
            } => Some(name),
            _ => None,
        };
        let w = &p.domain.witness;
        if let MarkWitness::Span { from, to } = w {
            if field.is_some() {
                return None;
            }
            // A source move can be checked on an imaginary leg of an
            // irrefutable pattern. At run time all incoming edges keep
            // the value. Rust still checks the move at the merge.
            let ([Cut::OnEdge(a, at)], [Cut::Before(z)]) = (from.as_slice(), to.as_slice()) else {
                return None;
            };
            if at != z || at.statement_index != 0 || !c.real_edge(*a, *at) {
                return None;
            }
            let preds = c.prev.get(at)?;
            if !preds.iter().any(|&q| !c.real_edge(q, *at))
                || !preds.iter().filter(|&&q| c.real_edge(q, *at)).all(|&q| {
                    self.seek(q, true);
                    paths
                        .iter()
                        .all(|&k| self.init.get().contains(k) && !self.uninit.get().contains(k))
                })
            {
                return None;
            }
            let mut sites = BTreeSet::new();
            let mut work = vec![*at];
            let mut seen = BTreeSet::new();
            while let Some(y) = work.pop() {
                if !seen.insert(y) {
                    continue;
                }
                for &q in c.prev.get(&y)? {
                    if c.reachable.contains(&q) {
                        continue;
                    }
                    if self.md.init_loc_map[q].iter().any(|&i| {
                        self.md.move_paths[self.md.inits[i].path].place.local == exact.local
                    }) {
                        continue;
                    }
                    if self.md.loc_map[q]
                        .iter()
                        .any(|&m| self.md.moves[m].path == paths[0])
                    {
                        sites.insert(q);
                    } else {
                        work.push(q)
                    }
                }
            }
            if sites.len() != 1 {
                return None;
            }
            let moved = *sites.first()?;
            let span = c.mir.source_info(moved).span.source_callsite();
            if span.is_dummy() {
                return None;
            }
            let &(line, _) = rows.get(&c.tcx.row_of(span).0)?;
            let first = node.attribute("data-rv-line")?.parse::<usize>().ok()?;
            let last = node.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
            if !(first..last).contains(&line) {
                return None;
            }
            if let Fact::Access { access, .. } = &mut p.fact {
                *access = Access::CheckedMove { line };
            }
            p.evidence.push_str(&format!(
                "; MoveOut at {moved:?} only checked, all real entries to {at:?} initialized"
            ));
            return Some(());
        }

        let (at, choices) = shared(w)?;
        if at.statement_index != 0
            || place.ty != Category::Value
            || node.attribute("data-rv-kind") != Some("branch_line")
        {
            return None;
        }
        let (branch, index) = node
            .attribute("data-rv-leg")?
            .rsplit('/')
            .next()?
            .split_once('.')?;
        let owner = c
            .tcx
            .local_def_id_to_hir_id(c.mir.source.def_id().as_local()?)
            .owner;
        let h = c
            .tcx
            .hir_owner_nodes(owner)
            .nodes
            .get(hir::ItemLocalId::from_u32(branch.parse().ok()?))?;
        let Node::Expr(expr) = h.node else {
            return None;
        };
        let index = index.parse::<usize>().ok()?;
        let arm = match expr.kind {
            ExprKind::If(_, yes, _) if index == 0 => yes.span,
            ExprKind::If(_, _, Some(no)) if index == 1 => no.span,
            ExprKind::Match(_, arms, hir::MatchSource::Normal) => arms.get(index)?.body.span,
            _ => return None,
        };
        // The entire arm may be one macro call. Use the invocation's
        // source span only when this match is itself written in source.
        let arm = arm.source_callsite();
        if arm.is_dummy() || !expr.span.contains(arm) || expr.span.from_expansion() {
            return None;
        }
        let mut work = vec![];
        for &(split, leg, chosen) in choices {
            if !chosen {
                continue;
            }
            if !c.real_edge(split, leg)
                || !matches!(c.term(split), Some(TerminatorKind::SwitchInt { .. }))
                || !expr
                    .span
                    .contains(c.mir.source_info(split).span.source_callsite())
            {
                return None;
            }
            work.push(leg);
        }
        let mut visited = BTreeSet::new();
        let mut entries = BTreeSet::new();
        let mut touches_arm = false;
        while let Some(q) = work.pop() {
            if q == at || !visited.insert(q) {
                continue;
            }
            let span = c.mir.source_info(q).span.source_callsite();
            touches_arm |= !span.is_dummy() && arm.contains(span);
            for &z in c.next.get(&q)? {
                if !c.real_edge(q, z) || c.mir[z.block].is_cleanup {
                    continue;
                }
                if z == at {
                    entries.insert(q);
                } else {
                    work.push(z)
                }
            }
        }
        // Reconstruct the converse, too. Every executable exit of
        // this HIR arm must have been included, even on a break.
        let mut complete = BTreeSet::new();
        let mut visited = BTreeSet::new();
        let mut work = c
            .reachable
            .iter()
            .copied()
            .filter(|&q| {
                let span = c.mir.source_info(q).span.source_callsite();
                !span.is_dummy() && arm.contains(span) && !c.mir[q.block].is_cleanup && q != at
            })
            .collect::<Vec<_>>();
        while let Some(q) = work.pop() {
            if !visited.insert(q) {
                continue;
            }
            for &z in c.next.get(&q)? {
                if !c.real_edge(q, z) || c.mir[z.block].is_cleanup {
                    continue;
                }
                if z == at {
                    complete.insert(q);
                } else {
                    work.push(z)
                }
            }
        }
        if !touches_arm
            || entries.is_empty()
            || entries != complete
            || !c
                .prev
                .get(&at)?
                .iter()
                .any(|&q| c.real_edge(q, at) && !entries.contains(&q))
        {
            return None;
        }
        if let Some(part) = field {
            // On a singleton merged observation, the checked state at
            // the join cannot tell whether this lane moved the payload.
            // Demand the exact MoveOut on every entry to this arm's
            // Gotos, before the unrelated variant can join it.
            if !entries.iter().all(
                |&q| matches!(c.term(q),Some(TerminatorKind::Goto {target}) if target==&at.block),
            ) {
                return None;
            }
            let mut moved = Vec::new();
            for &k in paths.iter().skip(1) {
                let raw = self.md.move_paths[k].place;
                if !raw
                    .projection
                    .iter()
                    .all(|s| matches!(s, ProjectionElem::Field(..) | ProjectionElem::Downcast(..)))
                {
                    continue;
                }
                if !entries.iter().all(|&q| {
                    self.seek(q, false);
                    self.uninit.get().contains(k) && self.last_move(c, k, q, true, false)
                }) {
                    continue;
                }
                if let Some(n) = c.named(raw) {
                    moved.push(n)
                }
            }
            if !moved.contains(part) {
                return None;
            }
            moved.sort_by(|a, b| a.id.cmp(&b.id));
            p.evidence.push_str(&format!("; HIR arm {branch}.{index}: every Goto {entries:?} to {at:?} after {moved:?} moved"));
            p.execution.real_partial = Some(part.clone());
            if moved.len() > 1 {
                p.execution.moved_elements = moved
            }
            // Keep the distinct, checked Partial/PartMoved answer at
            // the join. It still controls whole-value usability.
            return Some(());
        }
        if !entries.iter().all(|&q| {
            if !matches!(c.term(q),Some(TerminatorKind::Goto {target}) if target==&at.block) {
                return false;
            }
            self.seek(q, false);
            self.dead.seek_before_primary_effect(q);
            !self.dead.get().contains(exact.local)
                && paths
                    .iter()
                    .all(|&k| self.init.get().contains(k) && !self.uninit.get().contains(k))
        }) {
            return None;
        }
        p.domain.witness =
            MarkWitness::Union(entries.iter().map(|&q| MarkWitness::Edge(q, at)).collect());
        p.evidence=format!("HIR arm {branch}.{index}, all normal Gotos {entries:?} to {at:?} leave {exact:?} initialized");
        if let Fact::Access {
            access,
            owned_type,
            span,
            ..
        } = &mut p.fact
        {
            *access = Access::ArmValue;
            *owned_type = c.value_label(exact);
            *span = SpanProof {
                samples: entries.len(),
                filtered: true,
                cyclic: false,
            };
        }
        Some(())
    }
}
