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

pub(super) fn written_branch<'tcx>(
    c: &Compiler<'_, 'tcx>,
    node: roxmltree::Node<'_, '_>,
) -> Option<(&'tcx hir::Expr<'tcx>, usize)> {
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
    if expr.span.from_expansion() {
        return None;
    }
    Some((expr, index))
}

pub(in super::super) fn body_of<'tcx>(expr: &'tcx hir::Expr<'tcx>, index: usize) -> Option<&'tcx hir::Expr<'tcx>> {
    match expr.kind {
        ExprKind::If(_, yes, _) if index == 0 => Some(yes),
        ExprKind::If(_, _, Some(no)) if index == 1 => Some(no),
        ExprKind::Match(_, arms, hir::MatchSource::Normal) => Some(arms.get(index)?.body),
        _ => None,
    }
}

// A last gap after the arm body has no earlier source visits. The
// compiler span can nevertheless start before its last statement or
// include a neighbour. Require the actual completion of the selected
// expression, including the closing brace of a block.
fn terminal<'a>(
    c: &Compiler<'_, '_>,
    w: &'a MarkWitness,
    node: roxmltree::Node<'_, '_>,
    rows: &marks::Rows,
    subject: Local,
) -> Option<(Location, &'a [Choice])> {
    if let MarkWitness::Union(ws) = w {
        let candidate = terminal(c, ws.first()?, node, rows, subject)?;
        return ws
            .iter()
            .all(|w| terminal(c, w, node, rows, subject) == Some(candidate))
            .then_some(candidate);
    }
    let MarkWitness::DrawnSpan { from, to, arms, .. } = w else {
        return None;
    };
    let [Cut::Before(end)] = to.as_slice() else {
        return None;
    };
    let (expr, index) = written_branch(c, node)?;
    let body = body_of(expr, index)?;
    let lo = node.attribute("data-rv-line")?.parse::<usize>().ok()?;
    let hi = node.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
    let last = match body.kind {
        ExprKind::Block(block, _) => match block.expr {
            Some(tail) => tail.span,
            None => block.stmts.last()?.span,
        },
        _ => body.span,
    };
    if lo >= hi
        || last.is_dummy()
        || last.from_expansion()
        || rows.get(&c.tcx.end_row_of(last).0)?.0 != lo
        || rows.get(&c.tcx.end_row_of(body.span).0)?.0 > lo + 1
    {
        return None;
    }
    let at = match c.term(*end) {
        Some(TerminatorKind::Goto { target }) => target.start_location(),
        _ if end.statement_index == 0 => *end,
        // A branch can return directly into the join. The shared
        // prefix may only end unrelated storage before the next cut.
        _ if matches!(*from, Cut::Before(a) | Cut::OnEdge(_,a)
                if a == end.block.start_location())
            && c.mir[end.block].statements[..end.statement_index]
                .iter()
                .all(|s| matches!(s.kind, StatementKind::StorageDead(l) if l != subject)) =>
        {
            end.block.start_location()
        }
        _ => return None,
    };
    Some((at, arms.last()?))
}

impl<'tcx> State<'_, 'tcx> {
    // A whole MoveOut on an imaginary arm can coexist with
    // a real conditional field move. Neither evidence substitutes
    // for the other. Require the checked leg and executable entries
    // to the same join and no intervening write on either.
    fn checked_with_part(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        proof: &mut Proven,
        node: roxmltree::Node<'_, '_>,
        rows: &marks::Rows,
    ) -> Option<()> {
        let Fact::Access { place, access, .. } = &proof.fact
        else {
            return None;
        };
        let partial = matches!(access, Access::PartMoved {
            missing: Some(_), readable: Some(_),
        });
        if !partial && !matches!(access, Access::Moved { possible: true }) {
            return None;
        }
        let w = &proof.domain.witness;
        let (at, after) = match w {
            MarkWitness::Span { from, to } => {
                let ([Cut::OnEdge(a, at)], [Cut::Before(z)]) = (from.as_slice(), to.as_slice())
                else {
                    return None;
                };
                if at != z || at.statement_index != 0 || !c.real_edge(*a, *at) {
                    return None;
                }
                (at, false)
            }
            MarkWitness::Union(ws) if node.attribute("data-rv-kind") == Some("line") => {
                let MarkWitness::DrawnSpan {
                    from: Cut::OnEdge(_, at),
                    ..
                } = ws.first()?
                else {
                    return None;
                };
                let mut entries = BTreeSet::new();
                for item in ws {
                    let MarkWitness::DrawnSpan {
                        from: Cut::OnEdge(a, z),
                        arms,
                        ..
                    } = item
                    else {
                        return None;
                    };
                    if z != at || !arms.is_empty() || !c.next.get(a)?.contains(z) {
                        return None;
                    }
                    entries.insert(*a);
                }
                if at.statement_index != 0 || entries != c.prev.get(at)?.iter().copied().collect() {
                    return None;
                }
                (at, true)
            }
            _ => return None,
        };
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
        let mut checked_parts = BTreeSet::new();
        let mut real = BTreeSet::new();
        while let Some(q) = work.pop() {
            if !seen.insert(q) {
                continue;
            }
            if q == START_BLOCK.start_location() {
                continue;
            }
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
                    } else {
                        checked_parts.insert((k, r));
                    }
                }
                work.push(r);
            }
        }
        // An irrefutable pattern can also have *only* a checked
        // field move. The actual arm keeps the entire owner, but
        // the compiler rejects a whole use starting at the merge.
        // Require the same incoming edges for parent and child.
        if checked.is_empty() && real.is_empty() && checked_parts.len() == 1 {
            let &(path, moved) = checked_parts.first()?;
            let field = c.named(self.md.move_paths[path].place)?;
            let span = c.mir.source_info(moved).span;
            if span.is_dummy() || span.from_expansion() || c.mir[moved.block].is_cleanup
                || !matches!(field.id.projection.as_slice(), [crate::facts::EndProjection::Field(_)])
                || !preds.iter().any(|&q| c.real_edge(q, *at))
                || !preds.iter().filter(|&&q| c.real_edge(q, *at)).all(|&q| {
                    self.seek(q, true);
                    paths.iter().all(|&i| self.init.get().contains(i) && !self.uninit.get().contains(i))
                }) {
                return None;
            }
            let line = rows.get(&c.tcx.row_of(span).0)?.0;
            let lo = node.attribute("data-rv-line")?.parse::<usize>().ok()?;
            let hi = node.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
            if lo >= hi || if after { line >= lo } else { !(lo..hi).contains(&line) } {
                return None;
            }
            // "That line never runs" is stronger than absence of the
            // MoveOut on executable paths. Reject a shared source row.
            if c.reachable.iter().any(|&q| {
                let src = c.mir.source_info(q).span.source_callsite();
                !src.is_dummy() && rows.get(&c.tcx.row_of(src).0).is_some_and(|r| r.0 == line)
            }) {
                return None;
            }
            let other = match access {
                Access::PartMoved { missing: Some(m), readable: Some(r) }
                    if m == &field && place == &whole && r.id.local == field.id.local
                    && r.id != field.id && matches!(r.id.projection.as_slice(),
                        [crate::facts::EndProjection::Field(_)]) => Some(r.clone()),
                Access::Moved { possible: true } if place == &field => None,
                _ => return None,
            };
            let (run, _) = Self::sampling_points(c, w)?;
            if !run.contains(at) {
                return None;
            }
            for &q in &run {
                self.seek(q, false);
                if !self.init.get().contains(path) || !self.uninit.get().contains(path)
                    || !self.moved_before(c, path, q) || self.reaching_move(c, path, q, true)
                    || !at.dominates(q, c.mir.basic_blocks.dominators())
                {
                    return None;
                }
                if let Some(r) = &other {
                    self.field_readable(c, Self::product_place(c, &r.id)?)?;
                }
            }
            proof.evidence.push_str(&format!(
                "; checked field MoveOut {path:?} at {moved:?}, real entries to {at:?} initialized, merged cuts {run:?}"
            ));
            if let Fact::Access { access, .. } = &mut proof.fact {
                *access = match other {
                    Some(readable) => Access::CheckedField { field, readable, line, merge: if after { lo } else { hi } },
                    None => Access::CheckedMove { line, only_dead: true },
                };
            }
            return Some(());
        }
        if partial || checked.len() != 1 || real.len() != 1 {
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
        if taken >= lo {
            return None;
        }
        if after {
            if row(*at)? != lo || line >= lo || hi <= lo {
                return None;
            }
            let (run, _) = Self::sampling_points(c, w)?;
            if !run.contains(at)
                || !run.iter().all(|&q| {
                    self.seek(q, false);
                    [paths[0], k]
                        .iter()
                        .all(|&i| self.init.get().contains(i) && self.uninit.get().contains(i))
                        && self.reaching_move(c, k, q, true)
                        && self.moved_before(c, paths[0], q)
                        && !self.reaching_move(c, paths[0], q, true)
                })
            {
                return None;
            }
        } else if !(lo..hi).contains(&line) {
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
    // Check the exact path from the owner, including an owned Box
    // projection. A reference to an enum is not itself the owner.
    fn variant_field(c: &Compiler<'_, 'tcx>, raw: Place<'tcx>) -> bool {
        let ty = c.mir.local_decls[raw.local].ty;
        match raw.projection[..] {
            [ProjectionElem::Downcast(..), ProjectionElem::Field(..)] => ty.is_enum(),
            [ProjectionElem::Deref, ProjectionElem::Downcast(..), ProjectionElem::Field(..)] => {
                ty.boxed_ty().is_some_and(|inner| inner.is_enum())
            }
            _ => false,
        }
    }

    // A checked join can be missing different variants, or a Box's
    // whole payload, on different incoming paths. For the printed arm
    // require the exact MoveOut to dominate the entire selected interval.
    fn moved_on_lane(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &mut Proven,
        node: roxmltree::Node<'_, '_>,
        rows: &marks::Rows,
    ) -> Option<()> {
        let Fact::Access {
            place,
            access:
                access @ (Access::Moved { possible: true }
                | Access::PartMoved { .. }
                | Access::BoxContents { possible: true }),
            readable_fields,
            ..
        } = &p.fact
        else {
            return None;
        };
        if node.attribute("data-rv-kind") != Some("branch_line")
            || !place.id.projection.is_empty()
            || !readable_fields.is_empty()
        {
            return None;
        }
        let MarkWitness::DrawnSpan {
            from, to, avoid, ..
        } = &p.domain.witness
        else {
            return None;
        };
        let &[Cut::Before(end)] = to.as_slice() else {
            return None;
        };
        let (expr, index) = written_branch(c, node)?;
        let ExprKind::Match(_, arms, hir::MatchSource::Normal) = expr.kind else {
            return None;
        };
        let arm = arms.get(index)?;
        let pattern = arm.pat.span;
        if pattern.from_expansion() || pattern.is_dummy() || !expr.span.contains(pattern) {
            return None;
        }
        let lo = node.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = node.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if hi <= lo || rows.get(&c.tcx.end_row_of(pattern).0)?.0 > lo {
            return None;
        }
        let (mut run, _) = Self::sampling_points(c, &p.domain.witness)?;
        let is_goto = |q| {
            c.real_edge(q, end)
                && matches!(c.term(q),
            Some(TerminatorKind::Goto { target }) if target.start_location()==end)
        };
        if from.at() == end {
            // A slant after the last corner can have its own start
            // cut at the join. Trace back to the selected arm's exit
            // in that case. The corner's edge must be real and the
            // exact pattern move must dominate that predecessor.
            let exit = match *from {
                Cut::OnEdge(exit, z) if z == end => exit,
                Cut::Before(_) => {
                    let mut incoming = avoid.iter().filter_map(|cut| match *cut {
                        Cut::OnEdge(exit, z) if z == end => Some(exit),
                        _ => None,
                    });
                    let q = incoming.next()?;
                    let span = c.mir.source_info(q).span.source_callsite();
                    if incoming.next().is_some()
                        || span.is_dummy()
                        || !arm.body.span.source_callsite().contains(span)
                    {
                        return None;
                    }
                    q
                }
                _ => return None,
            };
            if !is_goto(exit) {
                return None;
            }
            run = BTreeSet::from([exit]);
        } else if run.contains(&end) && end.statement_index == 0 {
            // The last point of a positive-length stroke may be
            // shared. Only leave it out for proven inert Gotos on
            // every exit of the observed region.
            let preds = c.prev.get(&end)?;
            if preds
                .iter()
                .any(|q| !run.contains(q) && c.real_edge(*q, end))
            {
                let selected = preds
                    .iter()
                    .filter(|q| run.contains(q) && c.real_edge(**q, end));
                if selected.clone().next().is_some() && selected.cloned().all(is_goto) {
                    run.remove(&end);
                }
            }
        }
        if run.is_empty() {
            return None;
        }
        let mut fields = Vec::new();
        let dom = c.mir.basic_blocks.dominators();
        if matches!(access, Access::BoxContents { .. }) {
            // A binding introduced by the arm itself may move *b.
            // The fallthrough after its destructor is still on the
            // same leg. Check the written operation and every visit
            // through the Goto, including before and after that drop.
            let root = Place::from(place.id.local);
            if !root.ty(c.mir, c.tcx).ty.is_box() {
                return None;
            }
            let inner = root.project_deeper(&[ProjectionElem::Deref], c.tcx);
            let LookupResult::Exact(k) = self.md.rev_lookup.find(inner.as_ref()) else {
                return None;
            };
            let paths = self.field_paths(root)?;
            let mut moves = self
                .md
                .moves
                .iter()
                .filter(|m| {
                    let span = c.mir.source_info(m.source).span;
                    m.path == k
                        && !span.is_dummy()
                        && !span.from_expansion()
                        && arm.body.span.contains(span)
                        && c.reachable.contains(&m.source)
                })
                .map(|m| m.source);
            let at = moves.next()?;
            let (_, Rvalue::Use(Operand::Move(source))) = c.assignment(at)? else {
                return None;
            };
            if moves.next().is_some()
                || *source != inner
                || rows.get(&c.tcx.end_row_of(c.mir.source_info(at).span).0)?.0 > lo
            {
                return None;
            }
            for &q in &run {
                if q == at
                    || !at.dominates(q, dom)
                    || !self.moved_in_execution(c, k, q)
                    || self.sample(c, root, &paths, q)
                        != Some(Access::BoxContents { possible: false })
                {
                    return None;
                }
            }
            let witness = MarkWitness::Union(
                run.iter()
                    .map(|&q| MarkWitness::Point(Cut::Before(q)))
                    .collect(),
            );
            let (_, checked) = Self::sampling_points(c, &witness)?;
            p.domain.witness = witness;
            if let Fact::Access { access, span, .. } = &mut p.fact {
                *access = Access::BoxContents { possible: false };
                *span = checked;
            }
            p.evidence = format!(
                "match arm {}: {inner:?} MoveOut at {at:?} dominates all {} samples before {end:?}",
                index + 1,
                run.len()
            );
            return Some(());
        }
        for movement in self.md.moves.iter() {
            let k = movement.path;
            let at = movement.source;
            let raw = self.md.move_paths[k].place;
            if raw.local != place.id.local || !c.reachable.contains(&at) {
                continue;
            }
            let span = c.mir.source_info(at).span;
            if span.is_dummy() || !pattern.contains(span) {
                continue;
            }
            // Recheck the operand itself. A StorageDead or an
            // uninitialized declaration can also be in the move data.
            let Some((_, Rvalue::Use(Operand::Move(source)))) = c.assignment(at) else {
                return None;
            };
            if *source != raw || !Self::variant_field(c, raw) {
                return None;
            }
            let field = c.named(raw)?;
            for &q in &run {
                if q == at || !at.dominates(q, dom) || !self.moved_in_execution(c, k, q) {
                    return None;
                }
            }
            fields.push((field, at));
        }
        fields.sort_by(|(a, _), (b, _)| a.id.cmp(&b.id));
        let (first, _) = fields.first()?;
        if p.execution.real_partial.is_some() || !p.execution.moved_elements.is_empty() {
            return None;
        }
        p.execution.real_partial = Some(first.clone());
        if fields.len() > 1 {
            p.execution.moved_elements = fields.iter().map(|(f, _)| f.clone()).collect()
        }
        let (long, short) = templates::render(p);
        if long.split_whitespace().count() > 25 || short.split_whitespace().count() > 25 {
            p.execution.real_partial = None;
            p.execution.moved_elements.clear();
            return None;
        }
        p.evidence.push_str(&format!(
            "; pattern of match arm {}: {fields:?} dominate {run:?} on this lane before {end:?}",
            index + 1
        ));
        Some(())
    }

    // An enum may lose both fields through an or-pattern. When a
    // guard can instead take one field, the move of that field is
    // definite within its variant. An independently chosen "maybe"
    // field can give the opposite impression.
    fn variant_pairs(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &mut Proven,
        node: roxmltree::Node<'_, '_>,
    ) -> Option<()> {
        let Fact::Access {
            place,
            access: Access::PartMoved { readable: None, .. },
            readable_fields,
            ..
        } = &p.fact
        else {
            return None;
        };
        if !place.id.projection.is_empty() || !readable_fields.is_empty() {
            return None;
        }
        let local = place.id.local;
        let ty::Adt(adt, _) = *c.mir.local_decls[local].ty.kind() else {
            return None;
        };
        if !adt.is_enum() || adt.variants().len() != 2 || !adt.did().is_local() {
            return None;
        }
        let mut variant = Vec::new();
        for def in adt.variants() {
            if def.fields.len() != 2 || !matches!(def.ctor, Some((rustc_hir::def::CtorKind::Fn, _)))
            {
                return None;
            }
            variant.push(format!("{}(…)", def.name));
        }
        let [left, right]: [String; 2] = variant.try_into().ok()?;
        if node
            .attribute("data-rv-line")?
            .parse::<usize>()
            .ok()?
            .checked_add(1)?
            != node.attribute("data-rv-line-end")?.parse::<usize>().ok()?
        {
            return None;
        }
        // Name every path explicitly. Prove a statement for a branch
        // at its last Goto, and a statement for a trunk at the common
        // successor of the complete incoming edge set.
        let at = match (&p.domain.witness, node.attribute("data-rv-kind")?) {
            (
                MarkWitness::DrawnSpan {
                    from: Cut::OnEdge(x, y),
                    ..
                },
                "branch_line",
            ) => {
                let (join, _) = shared(&p.domain.witness)?;
                if join != *y
                    || !c.real_edge(*x, *y)
                    || !matches!(c.term(*x),Some(TerminatorKind::Goto{target}) if target.start_location()==*y)
                {
                    return None;
                }
                let (expr, index) = written_branch(c, node)?;
                let ExprKind::Match(_, _, hir::MatchSource::Normal) = expr.kind else {
                    return None;
                };
                let arm = body_of(expr, index)?.span.source_callsite();
                if Self::arm_ends(c, arm, join)? != BTreeSet::from([*x]) {
                    return None;
                }
                *x
            }
            (MarkWitness::Union(legs), "line") => {
                let MarkWitness::Edge(_, at) = legs.first()? else {
                    return None;
                };
                let mut from = BTreeSet::new();
                for leg in legs {
                    let MarkWitness::Edge(x, y) = leg else {
                        return None;
                    };
                    if y != at || !c.real_edge(*x, *y) || !from.insert(*x) {
                        return None;
                    }
                }
                if from.len() < 2
                    || c.prev
                        .get(at)?
                        .iter()
                        .any(|&q| c.real_edge(q, *at) && !from.contains(&q))
                {
                    return None;
                }
                *at
            }
            _ => return None,
        };
        if !c.reachable.contains(&at) {
            return None;
        }
        let mut slots = [[None; 2]; 2];
        for k in self.field_paths(Place::from(local))? {
            let raw = self.md.move_paths[k].place;
            match raw.projection[..] {
                [] | [ProjectionElem::Downcast(..)] => (),
                [ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, ..)] => {
                    c.named(raw)?;
                    self.seek(at, false);
                    if !self.uninit.get().contains(k) || !self.reaching_move(c, k, at, true) {
                        return None;
                    }
                    if slots
                        .get_mut(v.index())?
                        .get_mut(f.index())?
                        .replace(k)
                        .is_some()
                    {
                        return None;
                    }
                }
                _ => return None,
            }
        }
        // A candidate is either definitely both fields of its variant,
        // or always one particular field with the other optional. Each
        // case must be witnessed, and both histories must disappear for
        // the other variant.
        let mut selected = Vec::new();
        let mut first = Vec::new();
        for [lo, hi] in slots {
            let (a, b) = (lo?, hi?);
            let histories = self.histories(c, a, b, at);
            if !histories.contains(&[false, false]) || !histories.contains(&[true, true]) {
                return None;
            }
            let (fixed, ordinal) = match (
                histories.contains(&[true, false]),
                histories.contains(&[false, true]),
            ) {
                (false, false) => (a, None),
                (true, false) => (a, Some("first")),
                (false, true) => (b, Some("second")),
                _ => return None,
            };
            first.push(fixed);
            selected.push(ordinal);
        }
        let pair = match selected.as_slice() {
            [None, None] => None,
            [Some(x), Some(y)] => Some([*x, *y]),
            _ => return None,
        };
        // The two conditional statements are exhaustive only if every
        // real path loses its variant's required field, never both.
        if self.histories(c, first[0], first[1], at)
            != BTreeSet::from([[true, false], [false, true]])
        {
            return None;
        }
        p.execution.variant_pairs = Some(([left, right], pair));
        let (long, short) = templates::render(p);
        if long.split_whitespace().count() > 25 || short.split_whitespace().count() > 25 {
            p.execution.variant_pairs = None;
            return None;
        }
        p.evidence.push_str(&format!("; variant fields {slots:?} at {at:?}, exactly one of {first:?}, fixed ordinals {pair:?}"));
        Some(())
    }
    // One pattern binding can take its value from either of two
    // components. Neither individual MoveOut dominates the arm. A
    // possible move of the owner would omit the fact that *some*
    // component is gone on every entry. Keep the joint histories,
    // including the cuts between a binding and its first merge.
    fn alternative_binding(
        &self,
        c: &Compiler<'_, 'tcx>,
        p: &mut Proven,
        node: roxmltree::Node<'_, '_>,
        rows: &marks::Rows,
    ) -> Option<()> {
        let Fact::Access {
            place,
            access: Access::PartMoved { readable, .. },
            readable_fields,
            ..
        } = &p.fact
        else {
            return None;
        };
        if node.attribute("data-rv-kind") != Some("branch_line") || !place.id.projection.is_empty()
        {
            return None;
        }
        let (expr, index) = written_branch(c, node)?;
        let pattern = match expr.kind {
            ExprKind::Match(_, arms, hir::MatchSource::Normal) => arms.get(index)?.pat,
            ExprKind::If(condition, _, _) if index == 0 => {
                // A let-chain can bind from several owners. Select
                // the unique pattern whose MoveOuts are on this one.
                let mut work = vec![condition];
                let mut found = None;
                while let Some(test) = work.pop() {
                    match test.kind {
                        ExprKind::Binary(op, left, right) if op.node == hir::BinOpKind::And => {
                            work.extend([left, right]);
                        }
                        ExprKind::Let(binding)
                            if self.md.moves.iter().any(|mv| {
                                self.md.move_paths[mv.path].place.local == place.id.local
                                    && binding.pat.span.contains(c.mir.source_info(mv.source).span)
                            }) =>
                        {
                            if found.replace(binding.pat).is_some() {
                                return None;
                            }
                        }
                        _ => (),
                    }
                }
                found?
            }
            _ => return None,
        };
        let lo = node.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = node.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if hi <= lo
            || pattern.span.from_expansion()
            || pattern.span.is_dummy()
            || !expr.span.contains(pattern.span)
            || rows.get(&c.tcx.end_row_of(pattern.span).0)?.0 > lo
        {
            return None;
        }
        let mut operands = Vec::new();
        for movement in self.md.moves.iter() {
            let at = movement.source;
            let raw = self.md.move_paths[movement.path].place;
            let span = c.mir.source_info(at).span;
            if raw.local != place.id.local
                || !c.reachable.contains(&at)
                || span.is_dummy()
                || !pattern.span.contains(span)
            {
                continue;
            }
            let (dest, Rvalue::Use(Operand::Move(source))) = c.assignment(at)? else {
                return None;
            };
            if *source != raw || raw.projection.is_empty() || !Self::component_path(c, raw, true) {
                return None;
            }
            operands.push((movement.path, dest.as_local()?, c.named(raw)?));
        }
        operands.sort_by(|a, b| a.2.id.cmp(&b.2.id));
        let [(a, dest, x), (b, other, y)] = operands.as_slice() else {
            return None;
        };
        if dest != other || x.id.contains(&y.id) || y.id.contains(&x.id) || x.name == y.name {
            return None;
        }
        if readable.iter().chain(readable_fields).any(|f| {
            [x, y]
                .iter()
                .any(|n| f.id.contains(&n.id) || n.id.contains(&f.id))
        }) {
            return None;
        }
        let (mut run, _) = Self::sampling_points(c, &p.domain.witness)?;
        if let Some((at, _)) = shared(&p.domain.witness) {
            let arm = body_of(expr, index)?.span.source_callsite();
            let entries = Self::arm_ends(c, arm, at)?;
            let MarkWitness::DrawnSpan {
                from: Cut::OnEdge(q, z),
                ..
            } = p.domain.witness
            else {
                return None;
            };
            if at != z
                || entries != BTreeSet::from([q])
                || !matches!(c.term(q),Some(TerminatorKind::Goto{target}) if target.start_location()==at)
            {
                return None;
            }
            run = entries;
        }
        let mut seen = BTreeSet::new();
        for &q in &run {
            let histories = self.histories(c, *a, *b, q);
            if histories.is_empty() || histories.iter().any(|[l, r]| l == r) {
                return None;
            }
            seen.extend(histories);
        }
        if seen.len() != 2 {
            return None;
        }
        p.execution.exclusive_moves = vec![vec![x.clone()], vec![y.clone()]];
        p.execution.one_moved = true;
        let (long, short) = templates::render(p);
        if long.split_whitespace().count() > 25 || short.split_whitespace().count() > 25 {
            p.execution.exclusive_moves.clear();
            p.execution.one_moved = false;
            return None;
        }
        p.evidence.push_str(&format!(
            "; pattern {:?} moves exactly one of {a:?}, {b:?} into {dest:?} at {run:?}",
            pattern.hir_id
        ));
        Some(())
    }

    pub(super) fn arm_ends(
        c: &Compiler<'_, 'tcx>,
        arm: rustc_span::Span,
        at: Location,
    ) -> Option<BTreeSet<Location>> {
        let mut complete = BTreeSet::new();
        let mut visited = BTreeSet::new();
        let mut work = c
            .reachable
            .iter()
            .copied()
            .filter(|&q| {
                let span = c.mir.source_info(q).span.source_callsite();
                // The implicit empty else can be placed at the end
                // of the then expression. A failed guard also ends
                // storage at the closing token of its skipped body.
                // Neither is an evaluation of this arm. Keep them
                // in the walk, but do not seed it from those markers.
                !span.is_dummy()
                    && span.lo() < span.hi()
                    && arm.contains(span)
                    && !c.mir[q.block].is_cleanup
                    && q != at
                    && !c.mir[q.block]
                        .statements
                        .get(q.statement_index)
                        .is_some_and(|s| {
                            matches!(
                                s.kind,
                                StatementKind::StorageDead(_) | StatementKind::StorageLive(_)
                            )
                        })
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
        if complete.is_empty()
            || !c
                .prev
                .get(&at)?
                .iter()
                .any(|&q| c.real_edge(q, at) && !complete.contains(&q))
        {
            return None;
        }
        Some(complete)
    }

    // The stroke entering a merge is labelled by the incoming side
    // of each inert Goto. Rust can deny a whole read here even though
    // only one branch of a nested condition moved the component.
    fn incoming_parts(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        slot: &PlaceId,
        at: Location,
        entries: &BTreeSet<Location>,
    ) -> Option<(Fact, String, MarkWitness, Vec<Named>)> {
        if !entries.iter().all(|&q|c.real_edge(q,at)
            && matches!(c.term(q),Some(TerminatorKind::Goto{target}) if target.start_location()==at)){
            return None
        }
        self.exit_parts(
            c,
            slot,
            entries,
            format!("normal Gotos {entries:?} into {at:?}"),
        )
    }

    fn exit_parts(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        slot: &PlaceId,
        entries: &BTreeSet<Location>,
        source: String,
    ) -> Option<(Fact, String, MarkWitness, Vec<Named>)> {
        if entries.is_empty() || c.shadowed.contains(&slot.local) {
            return None;
        }
        // A tuple or struct field has its own MovePath. At a shared
        // entry that field can look only possibly moved even when its
        // payload was taken on every normal exit from this very arm.
        // Never substitute the ancestor's initialization or a sibling.
        let field = !slot.projection.is_empty();
        if !slot.projection.iter().all(|x| matches!(x, crate::facts::EndProjection::Field(_))) {
            return None;
        }
        let exact = Self::product_place(c, slot)?;
        let place = c.named(exact)?;
        let paths = self.field_paths(exact)?;
        let root = *paths.first()?;
        if paths.len() < 2 || place.ty != Category::Value {
            return None;
        }
        if field && (place.id != *slot || self.md.move_paths[root].place != exact) {
            return None;
        }
        let mut all = BTreeSet::new();
        let mut definite = None;
        for &q in entries {
            self.seek(q, false);
            self.dead.seek_before_primary_effect(q);
            if self.dead.get().contains(exact.local)
                || self.uninit.get().contains(root)
                || !self.init.get().contains(root)
            {
                return None;
            }
            let mut certain = BTreeSet::new();
            for &k in &paths[1..] {
                let field = self.md.move_paths[k].place;
                if !self.uninit.get().contains(k) || !self.reaching_move(c, k, q, true) {
                    continue;
                }
                if !Self::component_path(c, field, true) {
                    return None;
                }
                all.insert(k);
                if self.last_move(c, k, q, true, false) {
                    certain.insert(k);
                }
            }
            if let Some(previous) = &mut definite {
                BTreeSet::retain(previous, |k| certain.contains(k));
            } else {
                definite = Some(certain)
            }
        }
        let certain = definite?;
        let possible = certain.is_empty();
        // A field with different moves on the alternatives retains
        // its original conditional proof. There is no universal move.
        if field && (possible || all != certain) {
            return None;
        }
        // Separate possible moves do not establish co-occurrence.
        if possible && all.len() != 1 {
            return None;
        }
        let selected = if possible { &all } else { &certain };
        let mut names = selected
            .iter()
            .map(|&k| c.named(self.md.move_paths[k].place))
            .collect::<Option<Vec<_>>>()?;
        names.sort_by(|a, b| a.id.cmp(&b.id));
        let missing = names.first()?.clone();
        let mut readable_fields = Vec::new();
        self.readable_components(c, exact, entries, &mut readable_fields);
        if readable_fields.iter().any(|n| {
            names
                .iter()
                .any(|m| m.id.contains(&n.id) || n.id.contains(&m.id))
        }) {
            return None;
        }
        let witness = MarkWitness::Union(
            entries
                .iter()
                .map(|&q| MarkWitness::Point(Cut::Before(q)))
                .collect(),
        );
        let (_, mut span) = Self::sampling_points(c, &witness)?;
        span.filtered = true;
        let access = if c.mir.local_decls[slot.local].ty.is_box()
            && names.len() == 1
            && missing.id.projection.as_slice() == [crate::facts::EndProjection::Deref]
        {
            Access::BoxContents { possible }
        } else if possible {
            Access::PartMoved {
                missing: Some(missing),
                readable: None,
            }
        } else {
            Access::Partial {
                missing,
                readable: None,
            }
        };
        let fact = Fact::Access {
            place,
            access,
            span,
            readable_fields,
            iterator: c.iterators.contains(&slot.local),
            copy: false,
            gap: None,
            cleanup_holder: None,
            holder: None,
            owned_type: None,
        };
        let proof =
            format!("{source}, reaching field MoveOuts {all:?}, universal {certain:?}, {names:?}");
        if names.len() == 1 {
            names.clear()
        }
        Some((fact, proof, witness, names))
    }

    // Destructuring can introduce a local which is dropped on the
    // arm's closing brace. Sample just before the first such drop.
    // There must be a single cut dominating all normal completions
    // of the body, including the next destructor in a drop ladder.
    fn before_brace(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &mut Proven,
        n: roxmltree::Node<'_, '_>,
        rows: &marks::Rows,
    ) -> Option<()> {
        let Fact::Access { place, .. } = &p.fact else {
            return None;
        };
        if n.attribute("data-rv-kind") != Some("branch_line") || !place.id.projection.is_empty() {
            return None;
        }
        let MarkWitness::DrawnSpan { to, .. } = &p.domain.witness else {
            return None;
        };
        let &[Cut::Before(end)] = to.as_slice() else {
            return None;
        };
        let Some(TerminatorKind::Drop { place: other, .. }) = c.term(end) else {
            return None;
        };
        if other.local == place.id.local
            || c.mir[end.block].is_cleanup
            || !c.reachable.contains(&end)
        {
            return None;
        }
        let (expr, index) = written_branch(c, n)?;
        let body = body_of(expr, index)?;
        let ExprKind::Block(block, _) = body.kind else {
            return None;
        };
        let last = if let Some(tail) = block.expr {
            tail.span
        } else {
            block.stmts.last()?.span
        };
        let span = c.mir.source_info(end).span;
        let lo = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if hi != lo + 1
            || span.is_dummy()
            || span.from_expansion()
            || body.span.from_expansion()
            || !body.span.contains(span)
            || body.span.hi() != span.hi()
            || c.tcx.sess.source_map().span_to_snippet(span).ok()?.trim() != "}"
            || rows.get(&c.tcx.end_row_of(span).0)?.0 != hi
            || rows.get(&c.tcx.end_row_of(last).0)?.0 != lo
            || !Self::sampling_points(c, &p.domain.witness)?
                .0
                .contains(&end)
        {
            return None;
        }
        let dom = c.mir.basic_blocks.dominators();
        let mut rivals = Vec::new();
        for &q in &c.reachable {
            if !c.mir[q.block].is_cleanup
                && c.mir.source_info(q).span.source_equal(span)
                && matches!(c.term(q), Some(TerminatorKind::Drop { .. }))
                && !end.dominates(q, dom)
            {
                rivals.push(q)
            }
        }
        // A failed let chain can drop earlier bindings on this very
        // brace. Exclude a rival only if no point in the body can
        // reach it, even around a back edge. Storage markers count
        // here too. The brace itself proves no visit to the body.
        let mut visited = BTreeSet::new();
        while let Some(q) = rivals.pop() {
            if !visited.insert(q) {
                continue;
            }
            let site = c.mir.source_info(q).span.source_callsite();
            if !site.is_dummy() && body.span.contains(site) && !site.source_equal(span) {
                return None;
            }
            rivals.extend(c.prev.get(&q).into_iter().flatten().copied().filter(|&x| {
                c.reachable.contains(&x) && c.real_edge(x, q) && !c.mir[x.block].is_cleanup
            }));
        }
        let entries = BTreeSet::from([end]);
        let (fact, reason, witness, group) = self.exit_parts(
            c,
            &place.id,
            &entries,
            format!(
                "arm {}.{index} before closing brace Drop at {end:?}",
                expr.hir_id.local_id.as_u32()
            ),
        )?;
        p.domain.witness = witness;
        p.fact = fact;
        p.evidence = reason;
        p.execution.moved_elements = group;
        self.mixed_fields(c, p, &entries);
        Some(())
    }

    // A nested conditional can give the last stroke of an arm a
    // start on an edge and a stop just before the same Goto. Resolve
    // every normal completion of the source expression in this arm.
    pub(in super::super) fn folded_arm(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        slot: &PlaceId,
        r: &Request,
        nodes: &[roxmltree::Node<'_, '_>],
        rows: &marks::Rows,
    ) -> Option<(Fact, String, MarkWitness, Vec<Named>)> {
        let MarkWitness::Span { from, to } = &r.domain.witness else {
            return None;
        };
        if !slot.projection.is_empty() {
            return None;
        }
        let ([Cut::OnEdge(exit, at)], [Cut::Before(stop)]) = (from.as_slice(), to.as_slice())
        else {
            return None;
        };
        if exit != stop || !c.real_edge(*exit, *at) {
            return None;
        }
        let n = *nodes.get(r.node)?;
        if n.attribute("data-rv-kind") != Some("branch_line")
            || n.attribute("data-rv-state")?.ends_with("_gray")
        {
            return None;
        }
        let (expr, index) = written_branch(c, n)?;
        let arm = body_of(expr, index)?.span;
        let end = c.mir.source_info(*exit).span;
        if arm.is_dummy()
            || arm.from_expansion()
            || end.is_dummy()
            || end.from_expansion()
            || !arm.contains(end)
            || !expr.span.contains(arm)
        {
            return None;
        }
        let lo = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if lo >= hi
            || rows.get(&c.tcx.end_row_of(end).0)?.0 != lo
            || rows.get(&c.tcx.end_row_of(arm).0)?.0 < hi
        {
            return None;
        }
        let entries = Self::arm_ends(c, arm, *at)?;
        if !entries.contains(exit)
            || !entries
                .iter()
                .all(|&q| c.mir.source_info(q).span.source_equal(end))
        {
            return None;
        }
        let (fact, proof, witness, fields) = self.incoming_parts(c, slot, *at, &entries)?;
        Some((
            fact,
            format!(
                "end of arm {}.{index}: {proof}",
                expr.hir_id.local_id.as_u32()
            ),
            witness,
            fields,
        ))
    }

    // For an arm returning a value, the event chosen as the
    // beginning of the gap can be on a sibling that continues the
    // loop. Bind the source arm and the exact result edge instead.
    // The binding's spelling alone is especially unsafe in a match
    // such as Some(msg) on an outer column also named msg.
    pub(in super::super) fn pattern_exit(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        slot: &PlaceId,
        r: &Request,
        nodes: &[roxmltree::Node<'_, '_>],
        extra: &marks::Extra<'_>,
    ) -> Option<(Fact, String, MarkWitness)> {
        let n = *nodes.get(r.node)?;
        if !slot.projection.is_empty()
            || n.attribute("data-rv-kind") != Some("branch_line")
            || !n.attribute("data-rv-state")?.ends_with("_uninit")
            || n.attribute("data-rv-part").is_some()
        {
            return None;
        }
        let hash = n.attribute("data-hash")?.parse().ok()?;
        let (owner, columns) = extra.columns.get(&hash)?;
        if *owner != c.mir.source.def_id().index.as_u32()
            || columns.as_slice() != std::slice::from_ref(slot)
        {
            return None;
        }
        let captions::Label::Column { place, .. } = c.column_label(n, hash, slot, false)? else {
            return None;
        };
        if place.ty != Category::Value
            || place.id != *slot
            || c.names.values().filter(|s| **s == place.name).count() != 1
        {
            return None;
        }
        let (expr, index) = written_branch(c, n)?;
        let ExprKind::Match(_, arms, hir::MatchSource::Normal) = expr.kind else {
            return None;
        };
        let arm = arms.get(index)?;
        let pattern = arm.pat.span;
        let body = arm.body.span;
        if pattern.from_expansion()
            || pattern.is_dummy()
            || body.is_dummy()
            || body.from_expansion()
            || !expr.span.contains(pattern)
            || !expr.span.contains(body)
        {
            return None;
        }
        let lo = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if lo >= hi
            || extra.rows.get(&c.tcx.end_row_of(body).0)?.0 > lo
            || extra.rows.get(&c.tcx.end_row_of(expr.span).0)?.0 < hi
        {
            return None;
        }
        let (from, stop) = match &r.domain.witness {
            MarkWitness::DrawnSpan { from, to, .. } => {
                let [Cut::Before(stop)] = to.as_slice() else {
                    return None;
                };
                (*from, *stop)
            }
            MarkWitness::Span { from, to } => {
                let ([from], [Cut::Before(stop)]) = (from.as_slice(), to.as_slice()) else {
                    return None;
                };
                (*from, *stop)
            }
            _ => return None,
        };
        // Insist on the exact edge out of the arm's result, with
        // uniqueness at the block referred to by the stop marker.
        let end = match from {
            Cut::OnEdge(exit, at) if stop == exit => at,
            _ => stop.block.start_location(),
        };
        let mut exits=c.prev.get(&end)?.iter().copied().filter(|&q|{
            let span=c.mir.source_info(q).span;
            !span.is_dummy() && !span.from_expansion() && body.contains(span) && span.lo()<span.hi()
                && c.real_edge(q,end) && matches!(c.term(q),Some(TerminatorKind::Goto{target}|TerminatorKind::Drop{target,..}) if target.start_location()==end)
        });
        let exit = exits.next()?;
        if exits.next().is_some()
            || !matches!(from,Cut::OnEdge(q,z) if q==exit && z==end)
                && !matches!(from, Cut::AfterNormal(_) | Cut::Before(_))
        {
            return None;
        }
        let mut moves = self.md.moves.iter().filter(|m| {
            let span = c.mir.source_info(m.source).span;
            self.md.move_paths[m.path].place.local == slot.local
                && !span.is_dummy()
                && !span.from_expansion()
                && pattern.contains(span)
                && c.reachable.contains(&m.source)
        });
        let movement = moves.next()?;
        if moves.next().is_some() {
            return None;
        }
        let at = movement.source;
        let path = movement.path;
        let raw = self.md.move_paths[path].place;
        let (dest, Rvalue::Use(Operand::Move(source))) = c.assignment(at)? else {
            return None;
        };
        if let Some(TerminatorKind::Drop { place, .. }) = c.term(exit) {
            // A loop arm can move the binding straight into the
            // result. Its emptied local still has a Drop terminator.
            // Require a definite MoveOut of that exact destination.
            if place != dest || place.as_local().is_none() || place.local == slot.local {
                return None;
            }
            let LookupResult::Exact(k) = self.md.rev_lookup.find(place.as_ref()) else {
                return None;
            };
            self.seek(exit, false);
            if self.init.get().contains(k)
                || !self.uninit.get().contains(k)
                || !self.last_move(c, k, exit, true, false)
            {
                return None;
            }
        }
        if *source != raw
            || !Self::variant_field(c, raw)
            || !at.dominates(exit, c.mir.basic_blocks.dominators())
            || !self.moved_in_execution(c, path, exit)
        {
            return None;
        }
        let root = self.field_paths(Place::from(slot.local))?[0];
        self.dead.seek_before_primary_effect(exit);
        if self.dead.get().contains(slot.local)
            || self.uninit.get().contains(root)
            || !self.init.get().contains(root)
        {
            return None;
        }
        let missing = c.named(raw)?;
        let witness = MarkWitness::Point(Cut::Before(exit));
        let (_, span) = Self::sampling_points(c, &witness)?;
        let fact = Fact::Access {
            place,
            access: Access::Partial {
                missing,
                readable: None,
            },
            span,
            readable_fields: vec![],
            iterator: false,
            copy: false,
            gap: None,
            cleanup_holder: None,
            holder: None,
            owned_type: None,
        };
        let proof = format!(
            "pattern {}.{index}: MoveOut {raw:?} at {at:?} dominates result edge {exit:?} to {end:?}",
            expr.hir_id.local_id.as_u32()
        );
        Some((fact, proof, witness))
    }

    // Exiting a labelled block can share a join with an assignment
    // that the break skipped. Conversely, a tail expression can take
    // the contents that the break left alone. Both incoming Gotos
    // have the same source span, covering the entire block.
    fn boxed_block_exit(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &mut Proven,
        node: roxmltree::Node<'_, '_>,
        rows: &marks::Rows,
    ) -> Option<()> {
        let Fact::Access {
            place,
            access: Access::BoxContents { possible: true },
            ..
        } = &p.fact
        else {
            return None;
        };
        if !place.id.projection.is_empty()
            || !c.mir.local_decls[place.id.local].ty.is_box()
            || p.arm.is_some()
            || p.cue.is_some()
            || node.attribute("data-rv-leg").is_some_and(|g| !g.is_empty())
        {
            return None;
        }
        let MarkWitness::DrawnSpan { from, to, arms, .. } = &p.domain.witness else {
            return None;
        };
        let [Cut::Before(end)] = to.as_slice() else {
            return None;
        };
        let (exit, tail) = match *from {
            Cut::OnEdge(q, z) if z == *end => (q, None),
            Cut::AfterNormal(q) if c.term(q).is_none() => (q.successor_within_block(), Some(q)),
            _ => return None,
        };
        let TerminatorKind::Goto { target } = c.term(exit)? else {
            return None;
        };
        let at = target.start_location();
        let scope = c.mir.source_info(exit).span;
        if scope.is_dummy()
            || scope.from_expansion()
            || end.block != at.block
            || !c.real_edge(exit, at)
            || !c.prev.get(&at)?.iter().any(|&other| {
                other != exit
                    && c.real_edge(other, at)
                    && c.mir.source_info(other).span == scope
                    && matches!(c.term(other), Some(TerminatorKind::Goto { .. }))
            })
        {
            return None;
        }
        let (split, leg) = c.branch(exit)?;
        if leg.block != exit.block
            || !c.real_edge(split, leg)
            || !scope.contains(c.mir.source_info(split).span)
        {
            return None;
        }
        let owner = c
            .tcx
            .local_def_id_to_hir_id(c.mir.source.def_id().as_local()?)
            .owner;
        let hir = &c.tcx.hir_owner_nodes(owner).nodes;
        let (block, expr) = hir.iter().find_map(|h| {
            let Node::Expr(expr) = h.node else {
                return None;
            };
            let ExprKind::Block(b, Some(_)) = expr.kind else {
                return None;
            };
            (expr.span == scope).then_some((b, expr))
        })?;
        let lo = node.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = node.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if lo >= hi || rows.get(&c.tcx.end_row_of(scope).0)?.0 != hi {
            return None;
        }
        let inner = Place::from(place.id.local).project_deeper(&[ProjectionElem::Deref], c.tcx);
        let LookupResult::Exact(path) = self.md.rev_lookup.find(inner.as_ref()) else {
            return None;
        };
        if let Some(q) = tail {
            let (_, Rvalue::Use(Operand::Move(source))) = c.assignment(q)? else {
                return None;
            };
            let span = block.expr?.span;
            if *source != inner
                || span != c.mir.source_info(q).span
                || span.from_expansion()
                || rows.get(&c.tcx.end_row_of(span).0)?.0 != lo
                || !self.md.loc_map[q]
                    .iter()
                    .any(|&m| self.md.moves[m].path == path)
            {
                return None;
            }
        } else {
            if !arms.last()?.contains(&(split, leg, true)) {
                return None;
            }
            let mut breaks = hir.iter().filter_map(|h| {
                let Node::Expr(e) = h.node else { return None };
                let ExprKind::Break(dest, _) = e.kind else {
                    return None;
                };
                let id = dest.target_id.ok()?;
                if id != block.hir_id && id != expr.hir_id
                    || e.span.from_expansion()
                    || !scope.contains(e.span)
                    || rows.get(&c.tcx.end_row_of(e.span).0)?.0 != lo
                {
                    return None;
                }
                (leg.statement_index..exit.statement_index)
                    .map(|statement_index| Location {
                        block: exit.block,
                        statement_index,
                    })
                    .find(|&q| c.mir.source_info(q).span == e.span)
            });
            let taken = breaks.next()?;
            if breaks.next().is_some() || !self.moved_in_execution(c, path, taken) {
                return None;
            }
        }
        let exact = Place::from(place.id.local);
        let paths = self.field_paths(exact)?;
        if !self.moved_in_execution(c, path, exit)
            || self.sample(c, exact, &paths, exit) != Some(Access::BoxContents { possible: false })
        {
            return None;
        }
        let witness = MarkWitness::Point(Cut::Before(exit));
        let (_, new_span) = Self::sampling_points(c, &witness)?;
        // Direct tests are qualified here. The shared path pass names
        // a call result after resolving its HIR target and condition.
        p.arm = Some((split, leg));
        p.cue = c.cue(split, leg);
        p.domain.witness = witness;
        if let Fact::Access { access, span, .. } = &mut p.fact {
            *access = Access::BoxContents { possible: false };
            *span = new_span;
        }
        p.evidence = format!(
            "labelled block {:?}, {inner:?} moved on all paths to {exit:?} via {split:?} → {leg:?} before {at:?}",
            block.hir_id
        );
        c.qualify_paths(std::slice::from_mut(p));
        Some(())
    }

    // A break with a value can share the drawn height of an
    // executable tail which it skips. Locate the actual labelled
    // block by its two Gotos and the resolved HIR destination.
    pub(in super::super) fn block_join(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &Proven,
        node: roxmltree::Node<'_, '_>,
        rows: &marks::Rows,
    ) -> Option<[Location; 4]> {
        let Fact::Access { place, access: Access::Moved { possible: true }, .. } = &p.fact else {
            return None;
        };
        let MarkWitness::DrawnSpan { from: Cut::OnEdge(exit, join), to, avoid, .. } = &p.domain.witness else {
            return None;
        };
        if !place.id.projection.is_empty() || p.cue.is_some() || p.arm.is_some()
            || node.attribute("data-rv-kind") != Some("branch_line")
            || node.attribute("data-rv-leg").is_some_and(|s| !s.is_empty())
            || !matches!(to.as_slice(), [Cut::Before(target)] if target == join)
            || !c.real_edge(*exit, *join) || join.statement_index != 0
        {
            return None;
        }
        let mut prior = c.prev.get(join)?.iter().copied()
            .filter(|&q| q != *exit && c.real_edge(q, *join) && !c.mir[q.block].is_cleanup);
        let tail = prior.next()?;
        let scope = c.mir.source_info(*exit).span;
        if prior.next().is_some() || !avoid.contains(&Cut::OnEdge(tail, *join))
            || scope.is_dummy() || scope.from_expansion() || scope != c.mir.source_info(tail).span
            || [tail, *exit].iter().any(|&q| !matches!(c.term(q), Some(TerminatorKind::Goto { target })
                if target.start_location() == *join))
        {
            return None;
        }
        let owner = c.tcx.local_def_id_to_hir_id(c.mir.source.def_id().as_local()?).owner;
        let nodes = &c.tcx.hir_owner_nodes(owner).nodes;
        let mut blocks = nodes.iter().filter_map(|n| {
            let Node::Expr(e) = n.node else { return None };
            let ExprKind::Block(b, Some(_)) = e.kind else { return None };
            (e.span == scope).then_some((b, e.hir_id))
        });
        let (block, id) = blocks.next()?;
        let value = block.expr?.span;
        if blocks.next().is_some() || value.from_expansion() || !(0..tail.statement_index).any(|i|
            c.mir.source_info(Location { block: tail.block, statement_index: i }).span == value)
        {
            return None;
        }
        let mut jumps = nodes.iter().filter_map(|n| {
            let Node::Expr(e) = n.node else { return None };
            let ExprKind::Break(dest, Some(arg)) = e.kind else { return None };
            let to = dest.target_id.ok()?;
            (to == id || to == block.hir_id).then_some((e.span, arg.span))
        });
        let (jump, arg) = jumps.next()?;
        let lo = node.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = node.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if jumps.next().is_some() || jump.from_expansion() || arg.from_expansion()
            || !scope.contains(jump) || rows.get(&c.tcx.end_row_of(jump).0)?.0 != lo
            || rows.get(&c.tcx.end_row_of(scope).0)?.0 != hi || lo >= hi
        {
            return None;
        }
        let LookupResult::Exact(path) = self.md.rev_lookup.find(Place::from(place.id.local).as_ref()) else {
            return None;
        };
        let mut moves = c.reachable.iter().copied().filter(|&q| {
            !c.mir[q.block].is_cleanup && arg.contains(c.mir.source_info(q).span)
                && self.md.loc_map[q].iter().any(|&m| self.md.moves[m].path == path)
        });
        let issue = moves.next()?;
        if moves.next().is_some() { return None }
        // The only normal continuation of this occurrence reaches
        // the break edge. A move elsewhere in the block cannot qualify.
        let mut at = issue;
        let mut seen = BTreeSet::new();
        while at != *exit {
            if !seen.insert(at) { return None }
            let mut next = c.next.get(&at)?.iter().copied()
                .filter(|&q| c.real_edge(at, q) && !c.mir[q.block].is_cleanup);
            let one = next.next()?;
            if next.next().is_some() { return None }
            at = one;
        }
        self.seek(tail, false);
        if self.uninit.get().contains(path) || !self.init.get().contains(path) { return None }
        for &at in [exit, join] {
            self.seek(at, false);
            if !self.uninit.get().contains(path) || !self.init.get().contains(path)
                || !self.reaching_move(c, path, at, true)
            {
                return None;
            }
        }
        Some([issue, *exit, tail, *join])
    }

    pub(super) fn resolve_arrival(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &mut Proven,
        node: roxmltree::Node<'_, '_>,
        rows: &marks::Rows,
    ) -> Option<()> {
        if self.boxed_block_exit(c, p, node, rows).is_some() {
            return Some(());
        }
        if self.moved_on_lane(c, p, node, rows).is_some() {
            return Some(());
        }
        if self.variant_pairs(c, p, node).is_some() {
            return Some(());
        }
        if self.alternative_binding(c, p, node, rows).is_some() {
            return Some(());
        }
        let Fact::Access { place, access, .. } = &p.fact else {
            return None;
        };
        let partial = matches!(access, Access::PartMoved { .. } | Access::Partial { .. });
        let boxed = matches!(access, Access::BoxContents { possible: true });
        if !partial && !boxed && !matches!(access, Access::Moved { possible: true }) {
            return None;
        }
        let exact = Self::product_place(c, &place.id)?;
        let paths = self.field_paths(exact)?;
        if partial && self.before_brace(c, p, node, rows).is_some() {
            return Some(());
        }
        if !boxed && self.checked_with_part(c, p, node, rows).is_some() {
            return Some(());
        }
        let Fact::Access { place, .. } = &p.fact else {
            return None;
        };
        let w = &p.domain.witness;
        if let MarkWitness::Span { from, to } = w {
            if partial || boxed {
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
                let only_dead = !c.reachable.iter().any(|&q| {
                    let src = c.mir.source_info(q).span.source_callsite();
                    !src.is_dummy() && rows.get(&c.tcx.row_of(src).0).is_some_and(|r| r.0 == line)
                });
                *access = Access::CheckedMove { line, only_dead };
            }
            p.evidence.push_str(&format!(
                "; MoveOut at {moved:?} only checked, all real entries to {at:?} initialized"
            ));
            return Some(());
        }

        let (at, choices) = shared(w).or_else(|| terminal(c, w, node, rows, exact.local))?;
        if at.statement_index != 0
            || place.ty != Category::Value
            || node.attribute("data-rv-kind") != Some("branch_line")
        {
            return None;
        }
        let (expr, index) = written_branch(c, node)?;
        let branch = expr.hir_id.local_id.as_u32();
        let arm = body_of(expr, index)?.span;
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
        let complete = Self::arm_ends(c, arm, at)?;
        if !touches_arm || entries != complete {
            return None;
        }
        // The field unavailable at the join may come solely from
        // another arm. Report the status at the incoming Gotos, not
        // the first missing child in the joined MovePath table.
        if let Some((fact, reason, witness, group)) =
            self.incoming_parts(c, &place.id, at, &entries)
        {
            if boxed
                && matches!(
                    fact,
                    Fact::Access {
                        access: Access::Partial { .. },
                        ..
                    }
                )
            {
                p.execution.retained_box = true;
            }
            p.domain.witness = witness;
            p.fact = fact;
            p.execution.moved_elements = group;
            p.evidence = format!("HIR arm {branch}.{index}: {reason}");
            self.mixed_fields(c, p, &entries);
            return Some(());
        }
        // A partial move from the other arm can also pollute the
        // singleton. For an untouched owner, require a complete
        // path table, a separate reaching MoveOut at the merge,
        // and full initialization on *every* selected arrival.
        if (partial || boxed)
            && (!place.id.projection.is_empty()
                || c.shadowed.contains(&place.id.local)
                || !paths[1..]
                    .iter()
                    .any(|&k| self.reaching_move(c, k, at, true)))
        {
            return None;
        }
        if !entries
            .iter()
            .all(|&q| self.owns_on_arrival(c, q, at, exact.local, &paths))
        {
            return None;
        }
        let arm = c.leg_name(hir::Node::Expr(expr), index)?;
        p.domain.witness =
            MarkWitness::Union(entries.iter().map(|&q| MarkWitness::Edge(q, at)).collect());
        p.evidence = format!(
            "HIR arm {branch}.{index}, all normal arrivals {entries:?} to {at:?} leave {exact:?} initialized"
        );
        if let Fact::Access {
            access,
            owned_type,
            readable_fields,
            span,
            ..
        } = &mut p.fact
        {
            *access = Access::ArmValue { arm };
            readable_fields.clear();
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
