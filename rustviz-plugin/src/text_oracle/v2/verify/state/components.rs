//! Component evidence at the actual gap, across merges and before drop.
use super::*;

impl<'tcx> State<'_, 'tcx> {
    // Compare reaching MoveOuts on the same history. Two independent
    // may analyses do not establish that two fields moved together.
    fn together(
        &self,
        c: &Compiler<'_, 'tcx>,
        a: MovePathIndex,
        b: MovePathIndex,
        at: Location,
    ) -> bool {
        let moved = [a, b];
        let mut seen = BTreeSet::new();
        let mut work = vec![(at, [None; 2])];
        let mut found = false;
        while let Some((q, status)) = work.pop() {
            if !seen.insert((q, status)) {
                continue;
            }
            if q == START_BLOCK.start_location() {
                if status.contains(&Some(true)) {
                    return false;
                }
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
                    [Some(true), Some(true)] => found = true,
                    [Some(false), Some(false)] => {}
                    [Some(_), Some(_)] => return false,
                    _ => work.push((x, next)),
                }
            }
        }
        found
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
                return false;
            }
            frontier.extend(sites.iter().copied());
        }
        if frontier.is_empty() {
            return false;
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
            if !self.moved_in_execution(c, k, q) {
                return false;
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
        true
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
            (!s.is_dummy()).then(|| rows.get(&c.tcx.end_row_of(s).0).map(|x| x.0)).flatten()
        };
        let Some(start) = cuts.get(&lo) else { return false };
        if hi <= lo+1 || start.is_empty() || !start.is_subset(run) ||
            !run.iter().any(|&q| end(q) == Some(lo) &&
                self.md.loc_map[q].iter().any(|&m| self.md.moves[m].path == path))
        {
            return false;
        }
        let mut reached = BTreeSet::new();
        let mut todo: Vec<_> = start.iter().copied().collect();
        while let Some(q) = todo.pop() {
            if reached.insert(q) {
                todo.extend(c.next.get(&q).into_iter().flatten().copied()
                    .filter(|&t| !c.mir[t.block].is_cleanup && c.real_edge(q, t)));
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
                let Some(preds) = c.prev.get(&q) else { return false };
                if row + 1 != hi || target.is_dummy() ||
                    rows.get(&c.tcx.row_of(target).0).map(|x| x.0) != Some(hi) ||
                    !preds.iter().any(|&x| c.real_edge(x, q)) ||
                    !preds.iter().filter(|&&x| c.real_edge(x, q)).all(|&x|
                        !reached.contains(&x) && end(x).is_some_and(|r| r < lo))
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
        for &k in paths.iter().skip(1) {
            if k == primary {
                continue;
            }
            let raw = self.md.move_paths[k].place;
            if !raw
                .projection
                .iter()
                .all(|p| matches!(p, ProjectionElem::Field(..) | ProjectionElem::Downcast(..)))
            {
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
                if other.id.projection.split_last().map(|(_, prefix)| prefix)
                    != first.id.projection.split_last().map(|(_, prefix)| prefix)
                {
                    continue;
                }
                if !run.iter().all(|&at| self.together(c, primary, k, at)) {
                    continue;
                }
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
                if !entire && !self.moved_on_stroke(c, k, &run, lo, hi, rows, cuts) {
                    if !self.second_move(c, k, &run, lo, hi, rows, cuts) {
                        continue;
                    }
                    p.evidence.push_str(&format!("; {k:?} moved at L{lo}, every visited gap to L{hi}"));
                }
            }
            names.push(other);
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
