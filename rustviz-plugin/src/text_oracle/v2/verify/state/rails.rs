//! Check access through a mutable reference independently of whether
//! the local that holds it can be reassigned. A loan of a field also
//! prevents an exclusive reborrow of the entire referent.
use super::super::captions::Label;
use super::*;
use crate::row_space::RowOf;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use rustc_hir as hir;

#[derive(Default)]
struct Scope {
    blocks: Vec<(rustc_span::Span, usize, usize)>,
    alternatives: Vec<rustc_span::Span>,
    guards: Vec<(rustc_span::Span, usize)>,
}

impl Scope {
    fn read(c: &Compiler<'_, '_>) -> Self {
        let mut scope = Self::default();
        let def = c.mir.source.def_id().expect_local();
        let owner = c.tcx.local_def_id_to_hir_id(def).owner;
        for n in c.tcx.hir_owner_nodes(owner).nodes.iter() {
            match n.node {
                hir::Node::LetStmt(l) => {
                    scope.alternatives.extend(l.els.map(|b| b.span));
                }
                hir::Node::Expr(e) if !e.span.from_expansion() => match e.kind {
                    hir::ExprKind::If(_, yes, no) => {
                        scope.alternatives.push(yes.span);
                        scope.alternatives.extend(no.map(|n| n.span));
                    }
                    hir::ExprKind::Match(_, arms, hir::MatchSource::Normal) => {
                        scope.alternatives.extend(arms.iter().map(|a| a.body.span));
                    }
                    _ => {}
                },
                hir::Node::Block(b) => {
                    let Some(&(l, _)) = c.rows.get(&c.tcx.row_of(b.span).0) else {
                        continue;
                    };
                    let Some(&(h, _)) = c.rows.get(&c.tcx.end_row_of(b.span).0) else {
                        continue;
                    };
                    scope.blocks.push((b.span, l, h));
                }
                hir::Node::Arm(arm) => {
                    let Some(g) = arm.guard else { continue };
                    let Some(&(h, _)) = c.rows.get(&c.tcx.end_row_of(g.span).0) else {
                        continue;
                    };
                    scope.guards.push((arm.pat.span, h));
                }
                _ => {}
            }
        }
        scope
    }

    fn encloses(&self, span: rustc_span::Span, lo: usize, hi: usize) -> bool {
        self.blocks
            .iter()
            .filter(|(s, _, _)| s.contains(span))
            .min_by_key(|(s, _, _)| s.hi() - s.lo())
            .is_some_and(|(_, a, z)| *a <= lo && hi <= *z)
    }
}

struct Segment<'a> {
    index: usize,
    id: &'a PlaceId,
    lo: usize,
    hi: usize,
    arm: bool,
    selected: Option<rustc_span::Span>,
    guarded: bool,
    jump: bool,
}

// A span witness can include the join, the split and every
// alternative. Resolve the last selected HIR arm independently. A
// guard's failure path may carry StorageDead at the closing brace
// without entering the body.
pub(super) fn selection(c: &Compiler<'_, '_>, branch: u32, index: usize) -> Option<(rustc_span::Span, bool)> {
    let owner = c
        .tcx
        .local_def_id_to_hir_id(c.mir.source.def_id().as_local()?)
        .owner;
    let node = c
        .tcx
        .hir_owner_nodes(owner)
        .nodes
        .get(hir::ItemLocalId::from_u32(branch))?
        .node;
    let (body, guarded) = match node {
        hir::Node::LetStmt(stmt) if index == 0 => (stmt.els?.span, false),
        hir::Node::Expr(expr) => {
            let body = super::arrivals::body_of(expr, index)?;
            let guarded = matches!(expr.kind,hir::ExprKind::Match(_,arms,_)
                if arms.get(index)?.guard.is_some());
            (body.span, guarded)
        }
        _ => return None,
    };
    let written = body.source_callsite();
    (!written.is_dummy()).then_some((written, guarded))
}

impl<'a> Segment<'a> {
    fn on_arm(&self, c: &Compiler<'_, '_>, at: Location) -> bool {
        let Some(selected) = self.selected else {
            return true;
        };
        // (A `continue`'s jump goes round the loop, so its witness can hold
        // the other arm too: the unit an `if` without `else` gives there,
        // an empty span at the end of this body.)
        let on = |at| {
            let span = c.mir.source_info(at).span.source_callsite();
            selected.contains(span)
                && !(self.jump && span.is_empty() && span.hi() == selected.hi())
        };
        if !on(at) {
            return false;
        }
        if self.guarded
            && c.mir[at.block]
                .statements
                .get(at.statement_index)
                .is_some_and(|s| matches!(s.kind, StatementKind::StorageDead(_)))
            && !c.prev.get(&at).is_some_and(|v| v.iter().copied().any(on))
        {
            return false;
        }
        true
    }

    fn read(
        def: u32,
        index: usize,
        node: Node<'_, '_>,
        extra: &'a marks::Extra<'_>,
        facts: &[&Proven],
        c: &Compiler<'_, '_>,
        scope: &Scope,
    ) -> Option<Self> {
        if node.has_attribute("data-rv-part")
            || !matches!(node.attribute("data-rv-kind"), Some("line" | "branch_line"))
            || node.attribute("data-rv-state")? != "full_privilege"
            || !(node.has_tag_name("g") || node.has_tag_name("polygon"))
        {
            return None;
        }
        let token = node.attribute("data-rv-mark")?;
        let handle = MarkHandle::parse(token)?;
        let MarkHandle::Stroke {
            body,
            hash,
            row,
            end,
            leg,
            state: Some(s),
            inactive: None,
        } = &handle
        else {
            return None;
        };
        use crate::facts::table::Init;
        // A let-chain consumes its input on the test. The approach
        // *to* its terminal dot is before the move, while the state
        // on the handle describes the outcome of the test.
        let entering = row == end
            && !leg.0.is_empty()
            && matches!(s.init, Init::Moved | Init::Maybe)
            && facts.iter().any(|p| {
                matches!(
                    p.fact(),
                    Fact::Caption {
                        label: Label::Arm { gray: false, .. } | Label::Holding { .. }
                    }
                )
            });
        if *body != def
            || token != handle.token()
            || s.init != Init::Own && !entering
            || s.partial
            || s.shared
            || s.mutable
            || s.reserved
            || s.reference_live.is_none() && !entering
        {
            return None;
        }
        let (owner, subjects) = extra.columns.get(hash)?;
        let lo = extra.rows.get(row)?.0;
        let hi = extra.rows.get(end)?.0;
        if *owner != def
            || lo > hi
            || lo != node.attribute("data-rv-line")?.parse::<usize>().ok()?
            || hi
                != node
                    .attribute("data-rv-line-end")
                    .unwrap_or(node.attribute("data-rv-line")?)
                    .parse::<usize>()
                    .ok()?
            || !leg.0.is_empty() && node.attribute("data-rv-kind")? != "branch_line"
        {
            return None;
        }
        let mut exact = None;
        for p in facts {
            if p.execution.connector_loan.is_some()
                || p.execution.field_borrows.is_some()
                || p.execution.holder_conflict.is_some()
                || p.execution.owner_after_call.is_some()
                || p.execution.shared_target.is_some()
                || p.execution.reborrow_entry.is_some()
            {
                return None;
            }
            let place = match p.fact() {
                Fact::Access {
                    place,
                    access: Access::ReferenceSlot | Access::Read | Access::SharedDuring,
                    ..
                }
                | Fact::Caption {
                    label: Label::Holding { place, .. },
                } => &place.id,
                Fact::Caption {
                    label:
                        Label::Arm {
                            subject,
                            gray: false,
                            ..
                        },
                } => subject,
                Fact::Caption {
                    label: Label::Declaration { .. },
                } => continue,
                _ => return None,
            };
            if exact.replace(place).is_some_and(|q| q != place) {
                return None;
            }
        }
        let mut choices = subjects.iter().filter(|q| {
            if let Some(id) = exact {
                return id == *q;
            }
            if subjects.len() == 1 {
                return true;
            }
            let span = c.mir.local_decls[q.local].source_info.span;
            !span.from_expansion()
                && scope.encloses(span, lo, hi)
                && c.rows
                    .get(&c.tcx.row_of(span).0)
                    .is_some_and(|&(l, _)| l <= lo)
        });
        let id = choices.next()?;
        if choices.any(|p| p != id) {
            return None;
        }
        let selected = leg
            .0
            .last()
            .and_then(|(branch, i)| selection(c, branch.0, *i));
        let lo = if !leg.0.is_empty()
            && hi > lo + 1
            && extra
                .rows
                .values()
                .any(|&(row, y)| row + 1 == hi && marks::outlet(node, y, extra.rows[end].1))
        {
            hi - 1
        } else {
            lo
        };
        Some(Self {
            index,
            id,
            lo,
            hi,
            arm: !leg.0.is_empty(),
            selected: selected.map(|(span, _)| span),
            guarded: selected.is_some_and(|(_, guarded)| guarded),
            jump: node.attribute("data-rv-jump") == Some("true"),
        })
    }
}

impl<'tcx> State<'_, 'tcx> {
    // An exit from a branch need not retain an original loan. A
    // conflicting access on that edge bars extending the reference,
    // even if an alternate route to a later use keeps it live.
    fn conflicting_rows(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        locals: &BTreeSet<Local>,
        scope: &Scope,
    ) -> BTreeMap<Local, BTreeSet<usize>> {
        let mut rows = BTreeMap::<Local, BTreeSet<usize>>::new();
        let (Some(input), Some(table)) = (&c.bwf.input_facts, &c.bwf.location_table) else {
            return rows;
        };
        let mut subsets = BTreeMap::<_, Vec<_>>::new();
        for &(a, b, _) in &input.subset_base {
            subsets.entry(a.as_u32()).or_default().push(b.as_u32());
        }
        let mut holders = BTreeMap::new();
        for &(point, token) in &input.loan_invalidated_at {
            let at = table.to_location(point);
            if point != table.start_index(at)
                || !c.reachable.contains(&at)
                || c.mir[at.block].is_cleanup
            {
                continue;
            }
            let Some((&issue, loan)) = c.bwf.borrow_set.location_map().get_index(token.index())
            else {
                continue;
            };
            if at == issue
                || !matches!(loan.kind(), BorrowKind::Mut { .. })
                || !issue.dominates(at, c.mir.basic_blocks.dominators())
                || self.in_scope(token.index(), at, false)
            {
                continue;
            }
            let span = c.mir.source_info(at).span.source_callsite();
            if span.is_dummy()
                || c.term(at).is_some() && !matches!(c.term(at), Some(TerminatorKind::Call { .. }))
            {
                continue;
            }
            if c.assignment(at).is_none() && c.term(at).is_none() {
                continue;
            }
            // After replacing an exclusive reference the same
            // syntactic dereference can denote a different referent.
            // The saved child keeps the old one. Require a definite
            // whole-slot assignment between the two operations.
            let src = loan.borrowed_place();
            let dom = c.mir.basic_blocks.dominators();
            if matches!(src.projection.first(), Some(ProjectionElem::Deref))
                && matches!(c.mir.local_decls[src.local].ty.kind(),ty::Ref(_,_,m) if m.is_mut())
                && c.definitions
                    .get(&src.local)
                    .into_iter()
                    .flatten()
                    .any(|&def| {
                        def != issue
                            && def != at
                            && issue.dominates(def, dom)
                            && def.dominates(at, dom)
                            && c.assignment(def)
                                .is_some_and(|(q, _)| q.as_local() == Some(src.local))
                    })
            {
                continue;
            }
            let Some(&(row, _)) = c.rows.get(&c.tcx.row_of(span).0) else {
                continue;
            };
            let carried = holders.entry(token.index()).or_insert_with(|| {
                let mut origins = BTreeSet::new();
                let mut pending = vec![loan.region().as_u32()];
                while let Some(o) = pending.pop() {
                    if origins.insert(o) {
                        pending.extend(subsets.get(&o).into_iter().flatten().copied());
                    }
                }
                locals
                    .iter()
                    .copied()
                    .filter(|&l| {
                        let Some(defs) = c.definitions.get(&l) else {
                            return false;
                        };
                        let [def] = defs.as_slice() else { return false };
                        *def != at
                            && issue.dominates(*def, c.mir.basic_blocks.dominators())
                            && (loan.assigned_place().as_local() == Some(l)
                                || self.use_origins.as_ref().is_some_and(|all| {
                                    all[l.index()].iter().any(|k| origins.contains(k))
                                }))
                    })
                    .collect::<Vec<_>>()
            });
            for &l in carried.iter() {
                let def = c.definitions[&l][0];
                if def.dominates(at, c.mir.basic_blocks.dominators()) {
                    // A main rail can cross an invalidating sibling
                    // whose control flow never reaches the use. Keep
                    // the restriction through that sibling, ending at
                    // the outermost block that excludes the definition.
                    // The remainder of a one-line diverging sibling
                    // occupies no following source gap.
                    let origin = c.mir.source_info(def).span.source_callsite();
                    if let Some(stop) = scope
                        .alternatives
                        .iter()
                        .filter(|b| b.contains(span) && !b.contains(origin))
                        .filter_map(|b| c.rows.get(&c.tcx.end_row_of(*b).0).map(|&(z, _)| z))
                        .max()
                    {
                        rows.entry(l).or_default().extend(row..stop);
                    }
                }
            }
        }
        rows
    }

    fn can_repeat(c: &Compiler<'_, 'tcx>, at: Location, to: Location) -> bool {
        let mut seen = BTreeSet::new();
        let mut pending = vec![at];
        while let Some(q) = pending.pop() {
            if q == to {
                return true;
            }
            if seen.insert(q) {
                pending.extend(
                    c.next
                        .get(&q)
                        .into_iter()
                        .flatten()
                        .copied()
                        .filter(|&p| c.real_edge(q, p) && !c.mir[p.block].is_cleanup),
                );
            }
        }
        false
    }
    fn restricted_at(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        id: &PlaceId,
        at: Location,
        stop: usize,
    ) -> bool {
        self.loans.seek_before_primary_effect(at);
        self.loans.get().iter().any(|loan| {
            let Some((&issue, b)) = c.bwf.borrow_set.location_map().get_index(loan.index()) else {
                return true;
            };
            if matches!(b.kind(), BorrowKind::Fake(..)) || b.borrowed_place().local != id.local {
                return false;
            }
            let source = PlaceId::new(c.tcx, b.borrowed_place());
            let span = c.mir.source_info(issue).span.source_callsite();
            // The next row can itself begin or return a reborrow.
            // A cut reached only *after* that operation is on the
            // far side of the endpoint. Keep loop-carried loans.
            if c.rows
                .get(&c.tcx.row_of(span).0)
                .is_some_and(|&(row, _)| row >= stop)
                && !Self::can_repeat(c, at, issue)
            {
                return false;
            }
            source.contains(id) || id.contains(&source)
        })
    }

    pub(in super::super) fn mutable_rails(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        nodes: &[Node<'_, '_>],
        extra: &mut marks::Extra<'_>,
        proofs: &[Proven],
    ) {
        let def = c.mir.source.def_id().index.as_u32();
        let mut relevant = BTreeSet::new();
        for (owner, ids) in extra.columns.values() {
            if *owner != def {
                continue;
            }
            for id in ids {
                if let Some(place) =
                    Self::typed_fields(c, Place::from(id.local), &id.projection, true)
                {
                    if matches!(place.ty(c.mir,c.tcx).ty.kind(),ty::Ref(_,_,m) if m.is_mut()) {
                        relevant.insert(id);
                    }
                }
            }
        }
        if relevant.is_empty() {
            return;
        }
        let mut claims: BTreeMap<usize, Vec<&Proven>> = BTreeMap::new();
        let mut tests = BTreeSet::new();
        for p in proofs {
            claims.entry(p.node).or_default().push(p);
            if matches!(
                p.fact(),
                Fact::Access {
                    access: Access::Constraint { .. },
                    ..
                }
            ) {
                if let Some(MarkHandle::Stroke { hash, row, end, .. }) = nodes
                    .get(p.node)
                    .and_then(|n| n.attribute("data-rv-mark"))
                    .and_then(MarkHandle::parse)
                {
                    if row == end {
                        tests.insert((hash, row));
                    }
                }
            }
        }
        let scope = Scope::read(c);
        let mut cuts = Self::visible_cuts(c, extra.rows);
        // Some reborrows start in a subexpression, then cross a
        // newline into an enclosing operation whose span runs back
        // over the issue. Include this second kind of exit as well.
        for &at in &c.reachable {
            let prior = c.mir.source_info(at).span.source_callsite();
            if c.mir[at.block].is_cleanup || prior.is_dummy() {
                continue;
            }
            let Some(&(row, _)) = extra.rows.get(&c.tcx.end_row_of(prior).0) else {
                continue;
            };
            for &to in c.next.get(&at).into_iter().flatten() {
                if !c.real_edge(at, to) || c.mir[to.block].is_cleanup {
                    continue;
                }
                let outer = c.mir.source_info(to).span.source_callsite();
                if !outer.is_dummy()
                    && outer.contains(prior)
                    && extra
                        .rows
                        .get(&c.tcx.end_row_of(outer).0)
                        .is_some_and(|&(z, _)| row < z)
                {
                    cuts.entry(row).or_default().insert(to);
                }
            }
        }
        let conflicts = self.conflicting_rows(
            c,
            &relevant
                .iter()
                .filter(|q| q.projection.is_empty())
                .map(|q| q.local)
                .collect(),
            &scope,
        );
        let mut certified = BTreeMap::new();
        for (index, &n) in nodes.iter().enumerate() {
            let group = claims.get(&index).map(Vec::as_slice).unwrap_or_default();
            let Some(s) = Segment::read(def, index, n, extra, group, c, &scope) else {
                continue;
            };
            if !relevant.contains(s.id) || extra.alternatives.waiting(def, s.id.local, s.lo) {
                continue;
            }
            let declaration = c.mir.local_decls[s.id.local].source_info.span;
            if !s.arm
                && s.id.projection.is_empty()
                && conflicts
                    .get(&s.id.local)
                    .is_some_and(|events| events.range(s.lo..s.hi).next().is_some())
            {
                continue;
            }
            let guard_end = scope.guards.iter()
                .filter(|(pat, _)| pat.contains(declaration))
                .map(|(_, end)| *end).max();
            if guard_end.is_some_and(|end| s.lo <= end && s.hi <= end) {
                continue;
            }
            if s.lo==s.hi && n.attribute("data-rv-mark").and_then(MarkHandle::parse).is_some_and(|m|
                matches!(m,MarkHandle::Stroke{hash,row,..} if tests.contains(&(hash,row)))){continue}
            // A fork may change the permissions on one arm only. Only
            // a compiler edge in the same loan witness selects a branch.
            let span = s
                .arm
                .then(|| {
                    group.iter().find_map(|p| {
                        matches!(p.fact(), Fact::Access { .. })
                            .then(|| Self::sampling_points(c, &p.domain.witness))?
                    })
                })
                .flatten()
                .map(|p| p.0);
            for row in s.lo..s.hi {
                let gap = cuts.entry(row).or_insert_with(|| Self::closing_cuts(c, extra.rows, &c.reachable, row));
                // (`let x = loop {`: the next row starts inside this statement.
                // A jump's rows are not its own.)
                if gap.is_empty() && !n.has_attribute("data-rv-jump") {
                    *gap = Self::spanning(c, row);
                }
            }
            // A mutable reference can be shared only in the guard,
            // or reborrowed through one field until the last write.
            // Retain the read-only prefix. Require an actual cut in
            // this arm at every row of the restored suffix.
            let mut last_restricted = guard_end.filter(|&end| s.lo < end);
            let mut proven = BTreeSet::new();
            for (&row, points) in cuts.range(s.lo..s.hi) {
                let mut found = false;
                // Beside its arm the lane passes the points of others. Ask
                // on its own way into the arm, or out of it.
                let own = s.selected.filter(|_| !points.iter().any(|&at| {
                    span.as_ref().is_none_or(|run| run.contains(&at)) && s.on_arm(c, at)
                })).and_then(|arm| Self::of_arm(c, extra.rows, arm, row, false, points));
                if let Some(own) = own {
                    if own.iter().any(|&at| self.restricted_at(c, s.id, at, s.hi)) {
                        last_restricted = last_restricted.max(Some(row + 1));
                    } else {
                        proven.insert(row);
                    }
                    continue;
                }
                let blocked = points.iter().any(|&at| {
                    if span.as_ref().is_some_and(|run| !run.contains(&at)) || !s.on_arm(c, at)
                        || !s.arm && c.returned_before_retirement(at, row + 1, extra.rows)
                    {
                        return false;
                    }
                    found = true;
                    self.restricted_at(c, s.id, at, s.hi)
                });
                if blocked {
                    last_restricted = last_restricted.max(Some(row + 1));
                } else if found {
                    proven.insert(row);
                }
            }
            let split = if let Some(first) = last_restricted {
                if !s.arm || s.selected.is_none() || first >= s.hi
                    || !(first..s.hi).all(|r| proven.contains(&r))
                {
                    continue;
                }
                let Some(&(_, y)) = extra.rows.values().find(|&&(r, _)| r == first) else {
                    continue;
                };
                Some(y - 5)
            } else {
                None
            };
            certified.insert(s.index, split);
        }
        extra.alternatives.mutable.extend(certified);
    }

    /// A grey lane is a path beside rows it does not run. What rustc accepts
    /// on it is known all the same: what the test sends into its arm, or
    /// what the arm leaves behind. Dashes of a reference or field that can
    /// be changed there are those of a full line, and a value that is lent
    /// mutably there looks lent.
    pub(in super::super) fn grey_lanes(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        nodes: &[Node<'_, '_>],
        extra: &mut marks::Extra<'_>,
    ) {
        use crate::facts::table::Init;
        let cuts = Self::visible_cuts(c, extra.rows);
        let def = c.mir.source.def_id().index.as_u32();
        let none = BTreeSet::new();
        let mut looks = Vec::new();
        for (index, &n) in nodes.iter().enumerate() {
            if !n.has_tag_name("polygon") || n.attribute("data-rv-state") != Some("full_privilege_gray") {
                continue;
            }
            let Some(MarkHandle::Stroke { body, hash, row, end, leg, state: Some(s), .. }) =
                n.attribute("data-rv-mark").and_then(MarkHandle::parse)
            else {
                continue;
            };
            let Some((owner, ids)) = extra.columns.get(&hash) else { continue };
            let ([id], Some(&(branch, i))) = (ids.as_slice(), leg.0.last()) else { continue };
            // (The handle's loans are those at the test. An arm can end them.)
            if body != def || *owner != def || s.init != Init::Own || s.partial
                || c.shadowed.contains(&id.local) || c.exposed.contains(&id.local)
            {
                continue;
            }
            let (Some(&(lo, _)), Some(&(hi, _))) = (extra.rows.get(&row), extra.rows.get(&end)) else {
                continue;
            };
            let points = if let Some((arm, _)) = selection(c, branch.0, i) {
                let rows = (lo..hi).map(|row| Self::of_arm(c, extra.rows, arm, row, false, cuts.get(&row).unwrap_or(&none)));
                rows.collect::<Option<Vec<_>>>().into_iter().flatten().flatten().collect::<BTreeSet<_>>()
            } else {
                // No code of its own (an `if` without `else`, the way past
                // a loop): from the test on, nothing happens on it.
                let tests = extra.entries.get(&(def, branch.0, i)).into_iter().flatten();
                tests.map(|&(test, to)| {
                    let only = c.prev.get(&to).is_some_and(|from| from.iter().all(|&p| p == test || !c.real_edge(p, to)));
                    if only { to } else { test }
                }).collect()
            };
            if points.is_empty() {
                continue;
            }
            if points.iter().all(|&at| self.lent_at(c, id, at)) {
                looks.push((index, true));
            } else if points.iter().all(|&at| self.changes_at(c, id, at, hi)) {
                looks.push((index, false));
            }
        }
        extra.alternatives.grey.extend(looks);
    }

    /// Whether `id`, a part of it or what holds it is lent mutably at `at`.
    fn lent_at(&mut self, c: &Compiler<'_, 'tcx>, id: &PlaceId, at: Location) -> bool {
        self.loans.seek_before_primary_effect(at);
        self.loans.get().iter().any(|loan| {
            c.bwf.borrow_set.location_map().get_index(loan.index()).is_some_and(|(_, data)| {
                let source = PlaceId::new(c.tcx, data.borrowed_place());
                matches!(data.kind(), BorrowKind::Mut { .. })
                    && (source.contains(id) || id.contains(&source))
                    && c.phase_at(loan.index(), at).is_some_and(|p| !p.reserved())
                    && !matches!(data.activation_location(), TwoPhaseActivation::ActivatedAt(call) if call == at)
            })
        })
    }

    /// Whether rustc accepts a change at `at` through the `&mut` reference
    /// `id`, or of the field `id` behind one.
    fn changes_at(&mut self, c: &Compiler<'_, 'tcx>, id: &PlaceId, at: Location, stop: usize) -> bool {
        let Some(q) = Self::typed_fields(c, Place::from(id.local), &id.projection, true) else {
            return false;
        };
        let Some(paths) = self.paths(id.local) else { return false };
        if matches!(id.projection.first(), Some(crate::facts::EndProjection::Deref)) {
            return Self::assignable(c, q).is_some() && self.permits_field_assignment(c, id, &paths, at).is_some();
        }
        id.projection.is_empty()
            && matches!(q.ty(c.mir, c.tcx).ty.kind(), ty::Ref(_, _, m) if m.is_mut())
            && self.reference_slot(c, q, &paths, at).is_some()
            && !self.restricted_at(c, id, at, stop)
            && self.outlives_its_loans(c, id.local, at) != Some(false)
    }
}
