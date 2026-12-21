//! Component evidence at the actual gap, across merges and before drop.
use super::*;

impl<'tcx> State<'_, 'tcx> {
    // MoveData treats a Box's pointee as owned and an element of a
    // destructured fixed array as its own path. Do not transfer this
    // reasoning to a borrowed dereference or a dynamic subscript.
    pub(super) fn component_path(c: &Compiler<'_, 'tcx>, q: Place<'tcx>, variants: bool) -> bool {
        q.iter_projections().all(|(p, step)| match step {
            ProjectionElem::Field(..) => true,
            ProjectionElem::Downcast(..) => variants,
            ProjectionElem::Deref => p.ty(c.mir, c.tcx).ty.is_box(),
            ProjectionElem::ConstantIndex {
                offset,
                min_length,
                from_end,
            } => {
                let ty::Array(_, len) = *p.ty(c.mir, c.tcx).ty.kind() else {
                    return false;
                };
                len.try_to_target_usize(c.tcx).is_some_and(|n| {
                    min_length <= n
                        && if from_end {
                            offset > 0 && offset <= n
                        } else {
                            offset < n
                        }
                })
            }
            _ => false,
        })
    }

    // Compare reaching MoveOuts on the same history. Two independent
    // may analyses do not establish that two fields moved together.
    pub(super) fn histories(
        &self,
        c: &Compiler<'_, 'tcx>,
        a: MovePathIndex,
        b: MovePathIndex,
        at: Location,
    ) -> BTreeSet<[bool; 2]> {
        let moved = [a, b];
        let mut seen = BTreeSet::new();
        let mut work = vec![(at, [None; 2])];
        let mut outcomes = BTreeSet::new();
        while let Some((q, status)) = work.pop() {
            if !seen.insert((q, status)) {
                continue;
            }
            if q == START_BLOCK.start_location() {
                outcomes.insert(status.map(|m| m.unwrap_or(false)));
                continue;
            }
            for &x in c.prev.get(&q).into_iter().flatten() {
                if !c.real_edge(x, q) {
                    continue;
                }
                let mut next = status;
                for (slot, &k) in moved.iter().enumerate() {
                    if next[slot].is_some() {
                        continue;
                    }
                    let field = self.md.move_paths[k].place;
                    if self.md.init_loc_map[x].iter().any(|&i|{
                        let dest=self.md.move_paths[self.md.inits[i].path].place;
                        dest.local==field.local && (dest.projection.starts_with(field.projection)
                            || field.projection.starts_with(dest.projection))
                    }) || c.mir[x.block].statements.get(x.statement_index).is_some_and(|s|
                        matches!(s.kind,StatementKind::StorageLive(l)|StatementKind::StorageDead(l) if l==field.local)){
                        next[slot]=Some(false);
                    }else if self.md.loc_map[x].iter().any(|&m|self.md.moves[m].path==k){
                        next[slot]=Some(true);
                    }
                }
                match next {
                    [Some(a), Some(b)] => {
                        outcomes.insert([a, b]);
                    }
                    _ => work.push((x, next)),
                }
            }
        }
        outcomes
    }

    // "a or b" requires histories witnessing each individual move
    // and excludes a history on which both moves still reach the cut.
    // A third path with neither move is compatible with "may".
    fn alternatives(
        &self,
        c: &Compiler<'_, 'tcx>,
        a: MovePathIndex,
        b: MovePathIndex,
        run: &BTreeSet<Location>,
    ) -> bool {
        !run.is_empty()
            && run.iter().all(|&at| {
                let histories = self.histories(c, a, b, at);
                histories.contains(&[true, false])
                    && histories.contains(&[false, true])
                    && !histories.contains(&[true, true])
            })
    }

    // A tuple/struct can itself be the field of a product. Stop at the
    // first readable ancestor. A claim for it covers the entire component.
    pub(super) fn readable_components(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        root: Place<'tcx>,
        sites: &BTreeSet<Location>,
        out: &mut Vec<Named>,
    ) {
        if sites.is_empty() {
            return;
        }
        let mut work = vec![root];
        while let Some(q) = work.pop() {
            if q.ty(c.mir, c.tcx).ty.is_box() {
                let inner = q.project_deeper(&[ProjectionElem::Deref], c.tcx);
                if let LookupResult::Exact(i) = self.md.rev_lookup.find(inner.as_ref()) {
                    if self.md.move_paths[i].first_child.is_some() {
                        work.push(inner);
                    }
                }
                continue;
            }
            let count = match q.ty(c.mir, c.tcx).ty.kind() {
                ty::Adt(adt, _)
                    if adt.is_struct() && adt.did().is_local() && !adt.repr().packed() =>
                {
                    adt.non_enum_variant().fields.len()
                }
                ty::Tuple(fs) => fs.len(),
                _ => continue,
            };
            for i in 0..count {
                let Some(field) =
                    Self::product_fields(c, q, &[crate::facts::EndProjection::Field(i)])
                else {
                    continue;
                };
                if sites.iter().all(|&at| {
                    self.seek(at, false);
                    self.field_readable(c, field).is_some()
                }) {
                    if let Some(name) = c.named(field) {
                        out.push(name)
                    }
                } else if let LookupResult::Exact(i) = self.md.rev_lookup.find(field.as_ref()) {
                    if self.md.move_paths[i].first_child.is_some() {
                        work.push(field);
                    }
                }
            }
        }
        out.sort_by(|x, y| x.id.cmp(&y.id));
        out.dedup_by(|x, y| x.id == y.id);
    }

    pub(super) fn moved_in_execution(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        k: MovePathIndex,
        q: Location,
    ) -> bool {
        self.seek(q, false);
        self.uninit.get().contains(k)
            && c.reachable.contains(&q)
            && self.last_move(c, k, q, true, false)
    }

    // A long MIR trace can supply several adjacent strokes. Require
    // all the source cuts and all intermediate points on this one,
    // including every visit around a cycle. No gap means no proof.
    pub(super) fn moved_on_stroke(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        k: MovePathIndex,
        run: &BTreeSet<Location>,
        lo: usize,
        hi: usize,
        rows: &marks::Rows,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
    ) -> bool {
        Self::gap_trace(c, run, lo, hi, rows, cuts).is_some_and(|points| {
            points
                .into_iter()
                .all(|at| self.moved_in_execution(c, k, at))
        })
    }

    pub(super) fn gap_trace(
        c: &Compiler<'_, 'tcx>,
        run: &BTreeSet<Location>,
        lo: usize,
        hi: usize,
        rows: &marks::Rows,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
    ) -> Option<BTreeSet<Location>> {
        let mut frontier = BTreeSet::new();
        let mut until_end = false;
        for l in lo..hi {
            let tail;
            let sites = if let Some(points) = cuts.get(&l) {
                points
            } else {
                tail = Self::closing_cuts(c, rows, run, l);
                &tail
            };
            if sites.is_empty() && l > lo {
                // On a final arm brace there may be no separate site.
                // In that case insist on the entire remaining trace.
                until_end = true;
                continue;
            }
            if sites.is_empty() || !sites.is_subset(run) {
                return None;
            }
            frontier.extend(sites.iter().copied());
        }
        if frontier.is_empty() {
            return None;
        }
        let mut back = BTreeSet::new();
        let mut work = frontier.iter().copied().collect::<Vec<_>>();
        while let Some(q) = work.pop() {
            if !back.insert(q) {
                continue;
            }
            work.extend(
                c.prev
                    .get(&q)
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|&x| run.contains(&x) && c.real_edge(x, q)),
            );
        }
        if until_end {
            back.extend(run.iter().copied());
        }
        let mut visited = BTreeSet::new();
        work.extend(frontier);
        while let Some(q) = work.pop() {
            if !visited.insert(q) {
                continue;
            }
            work.extend(
                c.next
                    .get(&q)
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|&x| back.contains(&x) && c.real_edge(q, x)),
            );
        }
        Some(visited)
    }

    // A wide stroke may start at a second move, after an earlier
    // branch already left. An edge from before the stroke directly
    // to the row below it (e.g. a failed ? going to the final brace)
    // contributes a synthetic entry-1 cut, even when it never visits
    // the stroke. Prove that separation in the normal CFG. Require an
    // actual cut on every written row, including the last statement
    // before an implicit unit expression, and retain all intermediate
    // and cyclic visits to each cut.
    fn second_move(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        path: MovePathIndex,
        run: &BTreeSet<Location>,
        lo: usize,
        hi: usize,
        rows: &marks::Rows,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
    ) -> bool {
        use crate::row_space::RowOf;
        let end = |q| {
            let s = c.mir.source_info(q).span.source_callsite();
            (!s.is_dummy())
                .then(|| rows.get(&c.tcx.end_row_of(s).0).map(|x| x.0))
                .flatten()
        };
        // On a single gap immediately before the brace, the only
        // visible cut can be the implicit else jumping to that brace.
        // Take the cut before the MIR block result, then apply the
        // same skip and reachability checks as for longer intervals.
        let mut closing;
        let start = if hi == lo + 1 {
            closing = Self::closing_cuts(c, rows, run, lo);
            if let Some(points) = cuts.get(&lo) {
                closing.extend(points.intersection(run).copied());
            }
            &closing
        } else if let Some(sites) = cuts.get(&lo) {
            sites
        } else {
            return false;
        };
        if hi <= lo
            || start.is_empty()
            || !start.is_subset(run)
            || !run.iter().any(|&q| {
                (end(q) == Some(lo) || hi == lo + 1 && end(q).is_some_and(|row| row < lo))
                    && self.md.loc_map[q]
                        .iter()
                        .any(|&m| self.md.moves[m].path == path)
            })
        {
            return false;
        }
        let mut reached = BTreeSet::new();
        let mut todo: Vec<_> = start.iter().copied().collect();
        while let Some(q) = todo.pop() {
            if reached.insert(q) {
                todo.extend(
                    c.next
                        .get(&q)
                        .into_iter()
                        .flatten()
                        .copied()
                        .filter(|&t| !c.mir[t.block].is_cleanup && c.real_edge(q, t)),
                );
            }
        }
        let mut actual = BTreeMap::new();
        for row in lo..hi {
            let mut selected = Self::closing_cuts(c, rows, run, row);
            for &q in cuts.get(&row).into_iter().flatten() {
                if reached.contains(&q) {
                    selected.insert(q);
                    continue;
                }
                // The edge skips the whole interval and cannot follow
                // a visit to its first gap, even on another iteration.
                let target = c.mir.source_info(q).span.source_callsite();
                let Some(preds) = c.prev.get(&q) else {
                    return false;
                };
                if row + 1 != hi
                    || target.is_dummy()
                    || rows.get(&c.tcx.row_of(target).0).map(|x| x.0) != Some(hi)
                    || !preds.iter().any(|&x| c.real_edge(x, q))
                    || !preds
                        .iter()
                        .filter(|&&x| c.real_edge(x, q))
                        .all(|&x| !reached.contains(&x) && end(x).is_some_and(|r| r < lo))
                {
                    return false;
                }
            }
            if selected.is_empty() || !selected.is_subset(&reached) {
                return false;
            }
            actual.insert(row, selected);
        }
        self.moved_on_stroke(c, path, run, lo, hi, rows, &actual)
    }

    // The trace of a statement can start before it evaluates its
    // result. A may-move at entry does not describe the field moved
    // unconditionally later on this line. Require a single normal
    // path from every selected arrival to the same aggregate drop.
    pub(super) fn closing_move(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &mut Proven,
        lo: usize,
        hi: usize,
        rows: &marks::Rows,
    ) -> Option<()> {
        use crate::row_space::RowOf;
        let Fact::Access {
            place,
            access: Access::PartMoved { missing: None, readable: None },
            readable_fields,
            ..
        } = &p.fact else { return None };
        if hi != lo + 1 || !place.id.projection.is_empty() || !readable_fields.is_empty()
            || p.execution.real_partial.is_some() || p.execution.field_gap.is_some()
            || !p.execution.moved_elements.is_empty() || !p.execution.conditional_fields.is_empty()
            || !p.execution.exclusive_moves.is_empty() || p.cue.is_some()
        {
            return None;
        }
        let root = Self::product_place(c, &place.id)?;
        if !matches!(root.ty(c.mir, c.tcx).ty.kind(), ty::Tuple(items) if items.len() == 2) {
            return None;
        }
        let MarkWitness::Union(parts) = &p.domain.witness else { return None };
        let mut common = None;
        for part in parts {
            let MarkWitness::DrawnSpan { from: Cut::OnEdge(a, b), to, .. } = part else {
                return None;
            };
            let &[Cut::Before(end)] = to.as_slice() else { return None };
            if !c.real_edge(*a, *b) || common.replace((*b, end)).is_some_and(|pair| pair != (*b, end)) {
                return None;
            }
        }
        let (mut at, stop) = common?;
        if !matches!(c.term(stop)?, TerminatorKind::Drop { place, .. } if *place == root) {
            return None;
        }
        let written = |q| {
            let span = c.mir.source_info(q).span;
            if span.is_dummy() || span.from_expansion() { return None }
            Some((rows.get(&c.tcx.row_of(span).0)?.0, rows.get(&c.tcx.end_row_of(span).0)?.0))
        };
        if written(stop)? != (hi, hi) { return None }
        let mut visited = BTreeSet::new();
        let mut moved = None;
        while at != stop {
            if !visited.insert(at) || c.mir[at.block].is_cleanup {
                return None;
            }
            for &idx in &self.md.loc_map[at] {
                let path = self.md.moves[idx].path;
                let field = self.md.move_paths[path].place;
                if field.local == root.local && (!matches!(field.projection[..], [ProjectionElem::Field(..)])
                    || written(at)? != (lo, lo) || moved.replace((at, path)).is_some())
                {
                    return None;
                }
            }
            let mut next = c.next.get(&at)?.iter().copied()
                .filter(|&q| c.real_edge(at, q) && !c.mir[q.block].is_cleanup);
            let one = next.next()?;
            if next.next().is_some() { return None }
            at = one;
        }
        let (issue, primary) = moved?;
        let paths = self.field_paths(root)?;
        let mut others = paths.iter().copied().filter(|&k| k != primary
            && matches!(self.md.move_paths[k].place.projection[..], [ProjectionElem::Field(..)]));
        let other = others.next()?;
        if others.next().is_some() { return None }
        self.seek(stop, false);
        if self.init.get().contains(primary) || !self.uninit.get().contains(primary)
            || !self.init.get().contains(other) || !self.uninit.get().contains(other)
            || !self.definitely_moved(c, primary, stop)
            || self.histories(c, primary, other, stop) != BTreeSet::from([[true, true], [true, false]])
        {
            return None;
        }
        let first = c.named(self.md.move_paths[primary].place)?;
        let second = c.named(self.md.move_paths[other].place)?;
        p.evidence.push_str(&format!(
            "; {:?} moves at {issue:?} before drop {stop:?}, {:?} moved on only some paths",
            first.id, second.id
        ));
        p.execution.closing_move = Some((lo, issue, stop));
        p.execution.real_partial = Some(first);
        p.execution.conditional_fields.push(second);
        Some(())
    }

    // When sampling picks a different first child after a later
    // move, recover a named *possible* move common to the entire
    // stroke. A partially empty ancestor alone cannot name a child.
    pub(super) fn possible_child(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &mut Proven,
        lo: usize,
        hi: usize,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
    ) -> Option<()> {
        let Fact::Access {
            place,
            access: Access::PartMoved { missing: None, .. },
            readable_fields,
            ..
        } = &p.fact
        else {
            return None;
        };
        if p.execution.real_partial.is_some() || !place.id.projection.is_empty() {
            return None;
        }
        let paths = self.field_paths(Self::product_place(c, &place.id)?)?;
        let (mut run, _) = Self::sampling_points(c, &p.domain.witness)?;
        if run.is_empty() {
            return None;
        }
        for (_, points) in cuts.range(lo..hi) {
            run.extend(points)
        }
        for &k in &paths[1..] {
            let raw = self.md.move_paths[k].place;
            if !Self::component_path(c, raw, true) {
                continue;
            }
            let Some(name) = c.named(raw) else { continue };
            if readable_fields
                .iter()
                .any(|x| x.id.contains(&name.id) || name.id.contains(&x.id))
            {
                continue;
            }
            if !run.iter().all(|&at| {
                self.seek(at, false);
                self.init.get().contains(k)
                    && self.uninit.get().contains(k)
                    && self.reaching_move(c, k, at, true)
                    && !self.last_move(c, k, at, true, false)
            }) {
                continue;
            }
            p.evidence
                .push_str(&format!("; {raw:?} may be moved at all {} cuts", run.len()));
            if let Fact::Access {
                access: Access::PartMoved { missing, .. },
                ..
            } = &mut p.fact
            {
                *missing = Some(name)
            }
            return Some(());
        }
        None
    }

    // Independent moves need separate clauses. In particular a field
    // always moved and a field sometimes moved cannot share a verb.
    // For each gap require both histories of the additional field,
    // including one history on which both fields are missing.
    pub(super) fn mixed_fields(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &mut Proven,
        points: &BTreeSet<Location>,
    ) -> Option<()> {
        let Fact::Access {
            place,
            access,
            readable_fields,
            ..
        } = &p.fact
        else {
            return None;
        };
        if points.is_empty()
            || !place.id.projection.is_empty()
            || !p.execution.exclusive_moves.is_empty()
            || p.execution.field_gap.is_some()
            || !p.execution.conditional_fields.is_empty()
        {
            return None;
        }
        let (first, always) = if let Some(name) = &p.execution.real_partial {
            (name, true)
        } else {
            match access {
                Access::Partial { missing: n, .. } => (n, true),
                Access::PartMoved {
                    missing: Some(n), ..
                } => (n, false),
                _ => return None,
            }
        };
        let paths = self.field_paths(Self::product_place(c, &place.id)?)?;
        let &primary = paths
            .iter()
            .find(|&&k| PlaceId::new(c.tcx, self.md.move_paths[k].place) == first.id)?;
        let mut options = Vec::new();
        for &k in &paths[1..] {
            if primary == k {
                continue;
            }
            let raw = self.md.move_paths[k].place;
            if !Self::component_path(c, raw, true) {
                continue;
            }
            let Some(other) = c.named(raw) else { continue };
            if std::iter::once(first)
                .chain(readable_fields)
                .chain(&p.execution.moved_elements)
                .any(|n| n.id.contains(&other.id) || other.id.contains(&n.id))
            {
                continue;
            }
            if !points.iter().all(|&at| {
                self.seek(at, false);
                if !self.init.get().contains(k)
                    || !self.uninit.get().contains(k)
                    || !self.uninit.get().contains(primary)
                    || !self.reaching_move(c, k, at, true)
                {
                    return false;
                }
                let histories = self.histories(c, primary, k, at);
                // Either move can be nested under the other. A
                // separate possibility requires seeing the second
                // field both present and absent, and a history on
                // which the two field states differ.
                histories.contains(&[true, true])
                    && histories.iter().any(|[_, b]| !*b)
                    && histories.iter().any(|[a, b]| a != b)
                    && histories.iter().all(|[a, _]| *a) == always
            }) {
                continue;
            }
            // A common move (for example the third field in two
            // different struct updates) does not preclude alternatives
            // among its siblings. Require distinct executions for each
            // option, excluding a history that loses both siblings.
            if options.iter().any(|&i| !self.alternatives(c, i, k, points)) {
                continue;
            }
            p.execution.conditional_fields.push(other);
            let (long, short) = templates::render(p);
            if long.split_whitespace().count() > 25 || short.split_whitespace().count() > 25 {
                p.execution.conditional_fields.pop();
                continue;
            }
            options.push(k);
            p.evidence.push_str(&format!(
                "; additional possible MoveOut {raw:?} with and without it at {points:?}"
            ));
        }
        // alternatives() already proved that each is witnessed and
        // that they never co-occur. Check the third possibility (no
        // outstanding move) separately before saying "either".
        if let [x, y] = options.as_slice() {
            if !points.is_empty() && points.iter().all(|&at| {
                !self.histories(c, *x, *y, at).contains(&[false, false])
            }) {
                p.execution.exhaustive_pair = true;
                let (long, short) = templates::render(p);
                if long.split_whitespace().count() > 25 || short.split_whitespace().count() > 25 {
                    p.execution.exhaustive_pair = false;
                } else {
                    p.evidence.push_str(&format!(
                        "; exactly one of {x:?} and {y:?} is moved on every history at {points:?}"
                    ));
                }
            }
        }
        (!options.is_empty()).then_some(())
    }

    pub(super) fn field_group(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &mut Proven,
        lo: usize,
        hi: usize,
        rows: &marks::Rows,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
    ) {
        let Fact::Access {
            place,
            access,
            readable_fields,
            ..
        } = &p.fact
        else {
            return;
        };
        let (first, possible) = if let Some(name) = &p.execution.real_partial {
            (name, false)
        } else {
            match access {
                Access::PartMoved {
                    missing: Some(n), ..
                } => (n, true),
                Access::Partial { missing: n, .. } => (n, false),
                _ => return,
            }
        };
        let Some((run, _)) = Self::sampling_points(c, &p.domain.witness) else {
            return;
        };
        if run.is_empty() {
            return;
        }
        let Some(root) = Self::product_place(c, &place.id) else {
            return;
        };
        let Some(paths) = self.field_paths(root) else {
            return;
        };
        let Some(&primary) = paths
            .iter()
            .find(|&&i| PlaceId::new(c.tcx, self.md.move_paths[i].place) == first.id)
        else {
            return;
        };
        let mut names = vec![first.clone()];
        let mut groups = vec![(primary, vec![first.clone()])];
        'candidate: for &k in paths.iter().skip(1) {
            if k == primary {
                continue;
            }
            let raw = self.md.move_paths[k].place;
            if !Self::component_path(c, raw, true) {
                continue;
            }
            let Some(other) = c.named(raw) else { continue };
            if other.id.contains(&first.id)
                || first.id.contains(&other.id)
                || readable_fields
                    .iter()
                    .any(|x| x.id.contains(&other.id) || other.id.contains(&x.id))
            {
                continue;
            }
            if possible {
                // Group fields with identical presence on every
                // history, including the path with no moves. Separate
                // groups must be mutually exclusive. E.g. a match can
                // move both fields of A, or the single field of B.
                let mut together = None;
                for (i, (idx, fields)) in groups.iter().enumerate() {
                    if fields
                        .iter()
                        .any(|n| other.id.contains(&n.id) || n.id.contains(&other.id))
                    {
                        continue 'candidate;
                    }
                    if self.alternatives(c, *idx, k, &run) {
                        continue;
                    }
                    if together.is_some()
                        || !run.iter().all(|&at| {
                            let histories = self.histories(c, *idx, k, at);
                            histories.contains(&[true, true])
                                && histories.iter().all(|[a, b]| a == b)
                        })
                    {
                        continue 'candidate;
                    }
                    together = Some(i);
                }
                match together {
                    Some(i) => groups[i].1.push(other),
                    None => groups.push((k, vec![other])),
                }
                continue;
            } else {
                // A cut outside the selected leg cannot add
                // a history with just one of these two moves.
                let entire = run.iter().all(|&q| self.moved_in_execution(c, k, q))
                    && cuts.range(lo..hi).all(|(_, pts)| {
                        pts.iter().all(|&q| {
                            self.moved_in_execution(c, k, q)
                                || (!run.contains(&q) && !self.moved_before(c, primary, q))
                        })
                    });
                let at_fork = match &p.domain.witness {
                    // The gap entering an arm can have one source cut
                    // per successor. Check them *all*, even the sibling
                    // outside this trace. The selected incoming edge
                    // must itself start this one-gap stroke.
                    MarkWitness::DrawnSpan { from: Cut::OnEdge(a, b), .. }
                        if hi == lo + 1 && c.real_edge(*a, *b)
                            && matches!(c.term(*a), Some(TerminatorKind::SwitchInt { .. })) =>
                    {
                        cuts.get(&lo).is_some_and(|starts| {
                            starts.contains(b) && run.contains(b)
                                && starts.iter().all(|&q| self.moved_in_execution(c, k, q))
                        })
                    }
                    _ => false,
                };
                if at_fork {
                    p.evidence.push_str(&format!("; {k:?} moved on every incoming arm cut at L{lo}"));
                }
                if !entire && !at_fork && !self.moved_on_stroke(c, k, &run, lo, hi, rows, cuts) {
                    if !self.second_move(c, k, &run, lo, hi, rows, cuts) {
                        continue;
                    }
                    p.evidence.push_str(&format!(
                        "; {k:?} moved at L{lo}, every visited gap to L{hi}"
                    ));
                }
            }
            names.push(other);
        }
        if groups.len() > 1
            && p.execution.moved_elements.is_empty()
            && p.execution.field_gap.is_none()
        {
            for (_, fields) in &mut groups {
                fields.sort_by(|a, b| a.id.cmp(&b.id))
            }
            let mut options = groups
                .iter()
                .map(|(_, fields)| fields.clone())
                .collect::<Vec<_>>();
            options.sort_by(|a, b| a[0].id.cmp(&b[0].id));
            p.execution.exclusive_moves = options;
            let (long, short) = templates::render(p);
            if long.split_whitespace().count() <= 25 && short.split_whitespace().count() <= 25 {
                p.evidence.push_str(&format!(
                    "; disjoint field moves on every sample: {:?}",
                    p.execution.exclusive_moves
                ));
                return;
            } else {
                p.execution.exclusive_moves.clear();
            }
        }
        if possible {
            names = groups.swap_remove(0).1
        }
        if names.len() > 1 {
            names.sort_by(|a, b| a.id.cmp(&b.id));
            p.evidence.push_str(&format!(
                "; co-occurring field moves, possible={possible}, {names:?}"
            ));
            p.execution.moved_elements = names;
        }
    }

    pub(in super::super) fn skipped_group(&mut self, c: &Compiler<'_, 'tcx>, p: &mut Proven) {
        let Fact::Drop {
            place,
            temporary: false,
            decision: DropDecision::Partial { parts },
            ..
        } = p.fact()
        else {
            return;
        };
        if !parts.moved {
            return;
        }
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return;
        };
        let Some(root) = Self::product_place(c, &place.id) else {
            return;
        };
        let Some(paths) = self.field_paths(root) else {
            return;
        };
        let mut names = vec![];
        self.seek(at, false);
        for &k in paths.iter().skip(1) {
            let raw = self.md.move_paths[k].place;
            if raw
                .projection
                .iter()
                .all(|p| matches!(p, ProjectionElem::Field(..)))
                && self.uninit.get().contains(k)
                && !self.init.get().contains(k)
                && self.definitely_moved(c, k, at)
            {
                if let Some(name) = c.named(raw) {
                    names.push(name);
                }
            }
        }
        if names.len() > 1 && names.contains(&parts.skipped) {
            names.sort_by(|a, b| a.id.cmp(&b.id));
            p.evidence
                .push_str(&format!("; moved on every entry before {at:?}: {names:?}"));
            p.execution.moved_elements = names;
        }
    }
}
