//! Permission to assign a field at the gaps crossed by a rail.
//! The existing declaration and last-use facts say nothing about
//! permission. In particular, extending a local reference to a new
//! use after an intervening access to its origin can be illegal.
use super::*;
use crate::row_space::RowOf;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use rustc_hir::ExprKind;
use std::ops::Range;

type Boundaries = BTreeMap<usize, (usize, usize, bool)>;

impl<'tcx> State<'_, 'tcx> {
    // These are boundaries between source statements, not points
    // during the evaluation of a multiline expression. Entry has
    // no predecessor in MIR. Include the entire set of cuts across
    // the other boundaries, including implicit unit assignments.
    fn body_gaps(c: &Compiler<'_, 'tcx>, rows: &marks::Rows) -> Option<Boundaries> {
        let def = c.mir.source.def_id().expect_local();
        let body = c.tcx.hir_maybe_body_owned_by(def)?;
        let ExprKind::Block(block, _) = body.value.kind else {
            return None;
        };
        let mut gaps = Self::block_gaps(c, rows, block, true)?;
        let owner = c.tcx.local_def_id_to_hir_id(def).owner;
        for h in c.tcx.hir_owner_nodes(owner).nodes.iter() {
            let rustc_hir::Node::Block(inner) = h.node else {
                continue;
            };
            if inner.hir_id == block.hir_id
                || inner.span.from_expansion()
                || !block.span.contains(inner.span)
            {
                continue;
            }
            if let Some(extra) = Self::block_gaps(c, rows, inner, false) {
                for (i, bounds) in extra {
                    if gaps.insert(i, bounds).is_some() {
                        return None;
                    }
                }
            }
        }
        Some(gaps)
    }

    fn block_gaps(
        c: &Compiler<'_, 'tcx>,
        rows: &marks::Rows,
        block: &rustc_hir::Block<'_>,
        outer: bool,
    ) -> Option<Boundaries> {
        let bounds = |span: rustc_span::Span| {
            if span.is_dummy() || span.from_expansion() {
                return None;
            }
            Some((
                rows.get(&c.tcx.row_of(span).0)?.0,
                rows.get(&c.tcx.end_row_of(span).0)?.0,
            ))
        };
        let (open, close) = bounds(block.span)?;
        let mut gaps = BTreeMap::new();
        let mut end = open;
        let mut first = outer;
        for span in block
            .stmts
            .iter()
            .map(|s| s.span)
            .chain(block.expr.map(|e| e.span))
        {
            let (a, z) = bounds(span.source_callsite())?;
            if a < end || z < a || z > close {
                return None;
            }
            for i in end..a {
                gaps.insert(i, (end, a, first));
            }
            first = false;
            end = z;
        }
        for i in end..close {
            gaps.insert(i, (end, close, first));
        }
        Some(gaps)
    }

    // A proposed use of a local &mut can extend its original loan
    // through a gap. Require a loan of a whole owned local, with no
    // intervening access to it on any predecessor (including any use
    // of a projection, reborrow of the owner or end of storage).
    fn untouched_origin(c: &Compiler<'_, 'tcx>, def: Location, at: Location) -> bool {
        let Some((_, Rvalue::Ref(_, BorrowKind::Mut { .. }, source))) = c.assignment(def) else {
            return false;
        };
        let Some(owner) = source.as_local() else {
            return false;
        };
        if !c.mir.local_decls[owner].ty.is_adt() {
            return false;
        }
        let mut work = vec![at];
        let mut seen = BTreeSet::new();
        let mut found = false;
        while let Some(here) = work.pop() {
            if !seen.insert(here) {
                continue;
            }
            let Some(prev) = c.prev.get(&here).filter(|v| !v.is_empty()) else {
                return false;
            };
            for &p in prev {
                if p == def {
                    found = true;
                } else if c.uses.touches.get(&owner).is_some_and(|xs| xs.contains(&p)) {
                    return false;
                } else {
                    work.push(p);
                }
            }
        }
        found
    }

    // Walk only built-in mutable dereferences followed by real fields.
    // Struct and tuple projections can nest. Check visibility at each
    // level, even when rustc only saw access to the enclosing object.
    fn assignable(c: &Compiler<'_, 'tcx>, q: Place<'tcx>) -> Option<()> {
        let mut field = false;
        for (base, step) in q.iter_projections() {
            match (base.ty(c.mir, c.tcx).ty.kind(), step) {
                (ty::Ref(_, _, m), ProjectionElem::Deref) if !field && m.is_mut() => {}
                (ty::Adt(d, _), ProjectionElem::Field(i, _))
                    if d.is_struct()
                        && !d.repr().packed()
                        && d.non_enum_variant()
                            .fields
                            .get(i)?
                            .vis
                            .is_accessible_from(c.mir.source.def_id(), c.tcx) =>
                {
                    field = true
                }
                (ty::Tuple(ts), ProjectionElem::Field(i, _)) if i.index() < ts.len() => {
                    field = true
                }
                _ => return None,
            }
        }
        (field
            && q.ty(c.mir, c.tcx)
                .ty
                .is_sized(c.tcx, c.mir.typing_env(c.tcx)))
        .then_some(())
    }

    // An assignment to the parent slot can sever the spelling of a
    // reborrow from its source. The old reference still reaches the
    // old object. Require the replacement on every path before any
    // subsequent access to the parent. It must be a distinct input.
    fn replaced_origin(c: &Compiler<'_, 'tcx>, issue: Location, at: Location) -> bool {
        let Some((_, Rvalue::Ref(_, BorrowKind::Mut { .. }, source))) = c.assignment(issue) else {
            return false;
        };
        let root = source.local;
        if !matches!(&source.projection[..], [ProjectionElem::Deref])
            || !Self::initial_parameter(c, root, issue)
        {
            return false;
        }
        let dom = c.mir.basic_blocks.dominators();
        c.definitions.get(&root).into_iter().flatten().any(|&def| {
            let Some((target, Rvalue::Use(Operand::Move(value)))) = c.assignment(def) else {
                return false;
            };
            let Some(src) = value.as_local() else {
                return false;
            };
            let src = if Self::initial_parameter(c, src, def) {
                src
            } else {
                let Some(make) = c.unique_reference(src, def) else {
                    return false;
                };
                let Some((_, Rvalue::Ref(_, BorrowKind::Mut { .. }, q))) = c.assignment(make)
                else {
                    return false;
                };
                if !matches!(&q.projection[..], [ProjectionElem::Deref])
                    || !Self::initial_parameter(c, q.local, make)
                {
                    return false;
                }
                q.local
            };
            if def == at
                || target.as_local() != Some(root)
                || root == src
                || !Self::initial_parameter(c, src, def)
                || !issue.dominates(def, dom)
                || !def.dominates(at, dom)
            {
                return false;
            }
            let mut work = vec![def];
            let mut seen = BTreeSet::new();
            while let Some(q) = work.pop() {
                if !seen.insert(q) {
                    continue;
                }
                let Some(prev) = c.prev.get(&q) else {
                    return false;
                };
                for &p in prev {
                    if p == issue || !c.real_edge(p, q) {
                        continue;
                    }
                    if c.uses.touches.get(&root).is_some_and(|s| s.contains(&p)) {
                        return false;
                    }
                    work.push(p)
                }
            }
            true
        })
    }

    // The temporary matched by if/while let and for can carry the
    // exclusive item out of Some. Require precisely that projection.
    fn some_item(c: &Compiler<'_, 'tcx>, l: Local) -> Option<Location> {
        let &[def] = c.definitions.get(&l)?.as_slice() else {
            return None;
        };
        let (dest, Rvalue::Use(Operand::Move(src))) = c.assignment(def)? else {
            return None;
        };
        let [ProjectionElem::Downcast(_, v), ProjectionElem::Field(i, _)] = &src.projection[..]
        else {
            return None;
        };
        let ty::Adt(d, _) = c.mir.local_decls[src.local].ty.kind() else {
            return None;
        };
        (dest.as_local() == Some(l)
            && i.index() == 0
            && c.tcx
                .is_lang_item(d.variant(*v).def_id, rustc_hir::LangItem::OptionSome)
            && matches!(src.ty(c.mir,c.tcx).ty.kind(),ty::Ref(_,_,m) if m.is_mut()))
        .then_some(def)
    }

    // An iteration can continue after the final actual use. The
    // original loan must not have been invalidated between extraction
    // and this gap. Follow all region inclusions conservatively.
    fn item_available(&self, c: &Compiler<'_, 'tcx>, l: Local, at: Location) -> Option<()> {
        // (A reference made by one `&mut` too: after its last use.)
        let def = Self::some_item(c, l).or_else(|| {
            c.unique_reference(l, at).filter(|&def| {
                matches!(c.assignment(def), Some((dest, Rvalue::Ref(_, BorrowKind::Mut { .. }, _)))
                    if dest.as_local() == Some(l))
            })
        })?;
        if def == at || !def.dominates(at, c.mir.basic_blocks.dominators()) {
            return None;
        }
        let input = c.bwf.input_facts.as_ref()?;
        let table = c.bwf.location_table.as_ref()?;
        let mut regions: BTreeSet<_> = self
            .use_origins
            .as_ref()?
            .get(l.index())?
            .iter()
            .copied()
            .collect();
        if regions.is_empty() {
            return None;
        }
        let mut work = vec![at];
        let mut seen = BTreeSet::new();
        let mut run = BTreeSet::new();
        while let Some(q) = work.pop() {
            if !seen.insert(q) {
                continue;
            }
            for &p in c.prev.get(&q)? {
                if p == def || !c.real_edge(p, q) {
                    continue;
                }
                if c.uses.storage.contains(&(l, p)) {
                    return None;
                }
                run.insert(p);
                work.push(p);
            }
        }
        loop {
            let n = regions.len();
            for &(a, b, _) in &input.subset_base {
                if regions.contains(&b.as_u32()) {
                    regions.insert(a.as_u32());
                }
            }
            if n == regions.len() {
                break;
            }
        }
        for &(point, token) in &input.loan_invalidated_at {
            let site = table.to_location(point);
            if !run.contains(&site) {
                continue;
            }
            let (&issue, loan) = c.bwf.borrow_set.location_map().get_index(token.index())?;
            if regions.contains(&loan.region().as_u32())
                && issue != site
                && issue.dominates(def, c.mir.basic_blocks.dominators())
            {
                return None;
            }
        }
        Some(())
    }

    // A multiline expression, a nested block or the omitted arm of a
    // decision can occupy rows with no MIR point of their own. Replay
    // each real edge that spans the gap. Include the transition to an
    // enclosing unit expression at a block end.
    pub(super) fn spanning(c: &Compiler<'_, 'tcx>, row: usize) -> BTreeSet<Location> {
        let mut set = BTreeSet::new();
        for &p in &c.reachable {
            if c.mir[p.block].is_cleanup {
                continue;
            }
            let span = c.mir.source_info(p).span.source_callsite();
            if span.is_dummy() {
                continue;
            }
            let opening = c
                .rows
                .get(&c.tcx.row_of(span).0)
                .is_some_and(|a| a.0 == row)
                && matches!(
                    c.mir[p.block]
                        .statements
                        .get(p.statement_index)
                        .map(|s| &s.kind),
                    Some(StatementKind::StorageLive(_))
                );
            let after = c
                .rows
                .get(&c.tcx.end_row_of(span).0)
                .is_some_and(|a| a.0 <= row);
            if !opening && !after {
                continue;
            }
            for &next in c.next.get(&p).into_iter().flatten() {
                if !c.real_edge(p, next) || c.mir[next.block].is_cleanup {
                    continue;
                }
                let other = c.mir.source_info(next).span.source_callsite();
                if other.is_dummy() || !after && !span.contains(other) {
                    continue;
                }
                let start = if other.contains(span) {
                    c.tcx.end_row_of(other)
                } else {
                    c.tcx.row_of(other)
                };
                if c.rows.get(&start.0).is_some_and(|a| a.0 > row) {
                    set.insert(next);
                }
            }
        }
        set
    }

    // Solved NLL use regions allow the hypothetical access without
    // extending the originating borrow. This includes a moved reference,
    // a reborrow with several definitions, or a reference from a pattern.
    // A new field write must still be disjoint from *each* outstanding
    // loan, including two-phase reservations.
    fn permits_field_assignment(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        place: &PlaceId,
        paths: &[MovePathIndex],
        at: Location,
    ) -> Option<()> {
        let l = place.local;
        self.reference_slot(c, Place::from(l), paths, at)?;
        let live = self.use_origins.as_ref()?.get(l.index())?;
        let mut origin = if (!live.is_empty() && self.use_regions_live(c, l, at))
            || Self::initial_parameter(c, l, at)
            || self.item_available(c, l, at).is_some()
        {
            None
        } else {
            let def = c.unique_reference(l, at)?;
            if def == at || !def.dominates(at, c.mir.basic_blocks.dominators()) {
                return None;
            }
            let (dest, value) = c.assignment(def)?;
            if dest.as_local() != Some(l) {
                return None;
            }
            match value {
                Rvalue::Ref(_, BorrowKind::Mut { .. }, _) => Some(def),
                Rvalue::Use(Operand::Move(src))
                    if Self::initial_parameter(c, src.as_local()?, def)
                        && matches!(src.ty(c.mir,c.tcx).ty.kind(), ty::Ref(_,_,m) if m.is_mut()) =>
                {
                    None
                }
                _ => return None,
            }
        };
        self.loans.seek_before_primary_effect(at);
        for loan in self.loans.get().iter() {
            let (&issue, data) = c.bwf.borrow_set.location_map().get_index(loan.index())?;
            if origin == Some(issue) {
                if data.activation_location() != TwoPhaseActivation::NotTwoPhase
                    || !c.continuous(loan.index(), at)
                {
                    return None;
                }
                origin = None;
            }
            let q = data.borrowed_place();
            if q.local == l {
                use crate::facts::EndProjection::Field;
                let other = PlaceId::new(c.tcx, q);
                let (a, b) = other
                    .projection
                    .iter()
                    .zip(&place.projection)
                    .find(|(a, b)| a != b)?;
                if !matches!((a, b), (Field(_), Field(_))) {
                    return None;
                }
            }
        }
        origin
            .is_none_or(|def| {
                Self::untouched_origin(c, def, at) || Self::replaced_origin(c, def, at)
            })
            .then_some(())
    }

    // A line can go on below the mark where a `return` or a `break`
    // ends its place. From here on every way runs into that end: the
    // point belongs to the path that left, not to the line.
    fn only_leaves(
        c: &Compiler<'_, 'tcx>,
        left: &BTreeSet<Location>,
        def: Option<Location>,
        at: Location,
    ) -> bool {
        let mut work = vec![at];
        let mut seen = BTreeSet::new();
        let mut leaves = false;
        while let Some(p) = work.pop() {
            if left.contains(&p) {
                leaves = true;
                continue;
            }
            if !seen.insert(p) {
                continue;
            }
            let next = c
                .next
                .get(&p)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&q| c.real_edge(p, q) && !c.mir[q.block].is_cleanup)
                .collect::<Vec<_>>();
            if next.is_empty() || next.iter().any(|&q| Some(q) == def) {
                return false;
            }
            work.extend(next);
        }
        leaves
    }

    // The points of one arm. The path that skips a body without an `else`
    // is written at its closing brace too: begin at the points before it.
    fn inside(c: &Compiler<'_, 'tcx>, arm: rustc_span::Span) -> BTreeSet<Location> {
        let span = |at: Location| c.mir.source_info(at).span.source_callsite();
        let on = |at: Location| !span(at).is_dummy() && arm.contains(span(at)) && !c.mir[at.block].is_cleanup;
        let mut work = (c.reachable.iter().copied())
            .filter(|&at| on(at) && (span(at).lo() == arm.lo() || span(at).lo() + rustc_span::BytePos(1) < arm.hi()))
            .collect::<Vec<_>>();
        let mut own = BTreeSet::new();
        while let Some(p) = work.pop() {
            if own.insert(p) {
                work.extend(c.next.get(&p).into_iter().flatten().copied().filter(|&q| on(q) && c.real_edge(p, q)));
            }
        }
        own
    }

    /// Where a lane of `arm` has to ask about the gap below `row`, which
    /// other arms can cross as well. `None` inside the arm, if none of its
    /// points is in the gap.
    pub(super) fn of_arm(
        c: &Compiler<'_, 'tcx>,
        rows: &marks::Rows,
        arm: rustc_span::Span,
        row: usize,
        fork: bool,
        points: &BTreeSet<Location>,
    ) -> Option<BTreeSet<Location>> {
        let own = Self::inside(c, arm);
        let here = points.intersection(&own).copied().collect::<BTreeSet<_>>();
        if !here.is_empty() {
            return Some(here);
        }
        let real = |p: Location, q: Location| c.real_edge(p, q) && !c.mir[q.block].is_cleanup;
        let from = |q: Location| c.prev.get(&q).into_iter().flatten().copied().filter(move |&p| real(p, q));
        let found = if rows.get(&c.tcx.end_row_of(arm).0).is_some_and(|&(last, _)| last <= row) {
            // Below its arm a lane is on the way out, to a join or behind a
            // `break`. The points here are of other arms: ask where the
            // arm's own exits arrive or, if other paths arrive there too,
            // where they leave.
            own.iter().flat_map(|&p| c.next.get(&p).into_iter().flatten().map(move |&q| (p, q)))
                .filter(|&(p, q)| !own.contains(&q) && real(p, q))
                .map(|(p, q)| if from(q).all(|p| own.contains(&p)) { q } else { p })
                .collect::<BTreeSet<_>>()
        } else if fork || rows.get(&c.tcx.row_of(arm).0).is_some_and(|&(first, _)| first > row) {
            // The way from the test into the arm: ask where the test sends
            // it, before the pattern makes its bindings.
            own.iter().copied().filter(|&q| from(q).any(|p| !own.contains(&p))).map(|mut q| {
                let mut seen = BTreeSet::from([q]);
                while let (Some(p), 1) = (from(q).next(), from(q).count()) {
                    if matches!(c.term(p), Some(TerminatorKind::SwitchInt { .. })) || !seen.insert(p) {
                        break;
                    }
                    q = p;
                }
                q
            }).collect()
        } else {
            return None;
        };
        (!found.is_empty()).then_some(found)
    }

    #[allow(clippy::too_many_arguments)]
    fn writable_field(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        place: &Named,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
        gaps: &Boundaries,
        rows: &marks::Rows,
        range: Range<usize>,
        left: &BTreeSet<Location>,
        arm: Option<rustc_span::Span>,
    ) -> Option<(Vec<(usize, usize, usize)>, Option<usize>)> {
        let l = place.id.local;
        if c.named(Place::from(l))?.ty != Category::MutRef
            || c.shadowed.contains(&l)
            || c.exposed.contains(&l)
            || range.start > range.end
        {
            return None;
        }
        let q = Self::typed_fields(c, Place::from(l), &place.id.projection, true)?;
        Self::assignable(c, q)?;
        let paths = self.paths(l)?;
        let mut samples = Vec::new();
        let fork = range.is_empty();
        let start = if fork {
            range.start.checked_sub(1)?
        } else {
            range.start
        };
        for row in start..range.end {
            let (from, to, entry) = gaps.get(&row).copied().unwrap_or((row, row + 1, false));
            let mut points = BTreeSet::new();
            if entry {
                points.insert(Location::START);
            }
            for gap in from..to {
                if let Some(batch) = cuts.get(&gap) {
                    points.extend(batch.iter().copied());
                }
            }
            points.extend(Self::closing_cuts(c, rows, &c.reachable, from));
            if points.is_empty() {
                points.extend(Self::spanning(c, row));
            }
            // Both ways out of a test can lie in one gap between rows.
            // A line in one arm asks at that arm's points.
            if let Some(arm) = arm {
                let span = |at: Location| c.mir.source_info(at).span.source_callsite();
                // The path that skips a body without an `else` is written
                // at its closing brace too.
                let on = |at: &Location| {
                    arm.contains(span(*at))
                        && (span(*at).lo() + rustc_span::BytePos(1) < arm.hi()
                            || (c.prev.get(at).into_iter().flatten())
                                .any(|&q| arm.contains(span(q))))
                };
                if points.iter().any(on) {
                    points.retain(on);
                }
            }
            let item = Self::some_item(c, l);
            if points.iter().any(|&at| Self::only_leaves(c, left, item, at)) {
                points.retain(|&at| !Self::only_leaves(c, left, item, at));
                if points.is_empty() {
                    points.extend(Self::spanning(c, row));
                    points.retain(|&at| !Self::only_leaves(c, left, item, at));
                }
            }
            if let Some(def) = item {
                // The None edge and the exit from the item's storage
                // do not pass through this pattern's field column.
                points
                    .retain(|&at| def != at && def.dominates(at, c.mir.basic_blocks.dominators()));
            }
            if points.is_empty() {
                return None;
            }
            for &at in &points {
                if self.permits_field_assignment(c, &place.id, &paths, at).is_none() {
                    return (row > start).then_some((samples, Some(row)));
                }
            }
            samples.extend(points.iter().map(|at| (row, at.block.index(), at.statement_index)));
        }
        Some((samples, None))
    }

    // A declaration can have no hover (for example, an interval
    // immediately before a for loop). Start with the registered MIR
    // column, and keep this evidence out of the sentence census.
    pub(super) fn writable_fields(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        nodes: &[Node<'_, '_>],
        extra: &mut marks::Extra<'_>,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
    ) {
        let def = c.mir.source.def_id().index.as_u32();
        if !extra.columns.values().any(|(owner, ids)| {
            def == *owner
                && ids.iter().any(|id| {
                    matches!(
                        id.projection.first(),
                        Some(crate::facts::EndProjection::Deref)
                    )
                })
        }) {
            return;
        }
        let Some(gaps) = Self::body_gaps(c, extra.rows) else {
            return;
        };
        // Where a written exit ends a column's place, by column and line.
        let mut exits = BTreeMap::<u64, Vec<(usize, Vec<Location>)>>::new();
        for n in nodes {
            if n.attribute("data-rv-event")
                .is_some_and(|e| e.split_whitespace().any(|e| e.starts_with("exit_path_")))
            {
                if let Some(MarkHandle::Dot { body, hash, row, at, .. }) =
                    n.attribute("data-rv-mark").and_then(MarkHandle::parse)
                {
                    if let Some(&(line, _)) = extra.rows.get(&row).filter(|_| body == def) {
                        exits.entry(hash).or_default().push((line, at));
                    }
                }
            }
        }
        let mut by_id = None;
        for (index, &n) in nodes.iter().enumerate() {
            let branch = n.attribute("data-rv-kind") == Some("branch_line");
            if !matches!(n.attribute("data-rv-kind"), Some("line" | "branch_line"))
                || n.attribute("data-rv-state") != Some("full_privilege")
                || n.has_attribute("data-rv-part")
                || !(if branch {
                    n.has_tag_name("polygon")
                } else {
                    n.has_tag_name("g")
                })
            {
                continue;
            }
            let Some(MarkHandle::Stroke {
                hash,
                body,
                row,
                end,
                leg,
                ..
            }) = n.attribute("data-rv-mark").and_then(MarkHandle::parse)
            else {
                continue;
            };
            if body != def {
                continue;
            }
            let Some((owner, ids)) = extra.columns.get(&hash) else {
                continue;
            };
            let [id] = ids.as_slice() else { continue };
            if *owner != def
                || !matches!(
                    id.projection.first(),
                    Some(crate::facts::EndProjection::Deref)
                )
            {
                continue;
            }
            let Some(q) = Self::typed_fields(c, Place::from(id.local), &id.projection, true) else {
                continue;
            };
            let Some(place) = c.named(q).filter(|v| v.id == *id) else {
                continue;
            };
            let (Some(&(lo, _)), Some(&(hi, _)), Some(mark)) = (
                extra.rows.get(&row),
                extra.rows.get(&end),
                n.attribute("data-rv-id"),
            ) else {
                continue;
            };
            let left = exits
                .get(&hash)
                .into_iter()
                .flatten()
                .filter(|(line, _)| *line <= lo)
                .flat_map(|(_, at)| at.iter().copied())
                .collect();
            let arm = (leg.0.last())
                .and_then(|(branch, i)| super::rails::selection(c, branch.0, *i))
                .map(|(span, _)| span);
            let Some((samples, until)) =
                self.writable_field(c, &place, cuts, &gaps, extra.rows, lo..hi, &left, arm)
            else {
                continue;
            };
            let p = FieldWrite {
                body,
                place,
                mark: mark.to_owned(),
                cuts: samples,
                until,
            };
            let map = by_id.get_or_insert_with(|| {
                nodes
                    .iter()
                    .enumerate()
                    .filter_map(|(i, n)| n.attribute("data-rv-id").map(|s| (s, i)))
                    .collect()
            });
            if marks::field_stroke(index, &p, nodes, map, extra) {
                extra.alternatives.fields.insert(index, p);
            }
        }
    }
}
