//! A borrow live at the join can have come from an unrelated arm.
//! A caption that identifies an issue must be able to reach *this*
//! lane, including its side of an incoming edge.
use super::*;

#[derive(PartialEq, Eq)]
pub(super) enum Origin {
    Inside,
    Incoming,
    Folded,
}

impl<'tcx> State<'_, 'tcx> {
    fn starts(w: &MarkWitness, out: &mut Vec<Cut>) {
        match w {
            MarkWitness::Union(ws) => {
                for child in ws {
                    Self::starts(child, out);
                }
            }
            MarkWitness::Point(c)
            | MarkWitness::DrawnSpan { from: c, .. }
            | MarkWitness::LaneSpan { from: c, .. } => out.push(*c),
            MarkWitness::Span { from, .. } => out.extend(from),
            MarkWitness::Edge(a, b) => out.push(Cut::OnEdge(*a, *b)),
            MarkWitness::Route { at, .. } => out.push(*at),
        }
    }

    // Locate an issuance in the visit or on its approach. Do not
    // compare distances along different branches of a join.
    pub(super) fn lane_origin(c: &Compiler<'_, 'tcx>, w: &MarkWitness, k: usize) -> Option<Origin> {
        let (&issue, loan) = c.bwf.borrow_set.location_map().get_index(k)?;
        // An or-pattern alternative may have no executable incoming
        // edge, yet its MIR loan reaches this exact arm entrance.
        let checked_edge = |a, b| {
            c.real_edge(a, b)
                || !c.reachable.contains(&issue)
                    && !c.reachable.contains(&a)
                    && c.next.get(&a).is_some_and(|next| next.contains(&b))
        };
        let previous = |a, b| {
            checked_edge(a, b)
                || matches!(c.term(a), Some(TerminatorKind::FalseEdge{imaginary_target,..})
                if imaginary_target.start_location()==b)
        };
        let mut starts = vec![];
        Self::starts(w, &mut starts);
        if starts.is_empty() {
            // A folded bevel may retain only the exit. The loan can
            // end between the sampled point and that exit (e.g. a
            // reservation followed by an early return through '?').
            if let MarkWitness::Span { to, .. } = w {
                let mut todo = to
                    .iter()
                    .filter_map(|q| match *q {
                        Cut::OnEdge(a, b) => checked_edge(a, b).then_some(a),
                        _ => Some(q.at()),
                    })
                    .collect::<Vec<_>>();
                let mut seen = BTreeSet::new();
                while let Some(p) = todo.pop() {
                    if p == issue {
                        return Some(Origin::Folded);
                    }
                    if !seen.insert(p) || c.mir[p.block].is_cleanup {
                        continue;
                    }
                    todo.extend(
                        c.prev
                            .get(&p)
                            .into_iter()
                            .flatten()
                            .copied()
                            .filter(|&q| previous(q, p)),
                    );
                }
                return None;
            }
            // No surviving endpoint. The replay checks the actual
            // visible source transition instead.
            return matches!(w, MarkWitness::Union(ws) if ws.is_empty()).then_some(Origin::Folded);
        }
        if Self::sampling_points(c, w).is_some_and(|(run, _)| run.contains(&issue)) {
            return Some(Origin::Inside);
        }
        let mut queue = Vec::new();
        // Source order and evaluation order can be opposite within a
        // single block. Use the earlier cut on the same straight run.
        if let MarkWitness::Span { from, to } = w {
            if let ([Cut::AfterNormal(end)], [Cut::Before(begin)]) = (&from[..], &to[..]) {
                if begin.block == end.block && begin.statement_index < end.statement_index {
                    queue.push(*begin);
                }
            }
        }
        for start in starts {
            let at = match start {
                Cut::OnEdge(a, b) if checked_edge(a, b) => a,
                Cut::OnEdge(..) => continue,
                other => other.at(),
            };
            // A short incoming edge may be followed by bookkeeping
            // and the issuance, all within the same basic block.
            let p = start.at();
            if p.block == issue.block
                && p.statement_index <= issue.statement_index
                && c.mir[p.block].statements[p.statement_index..issue.statement_index]
                    .iter()
                    .all(|s| {
                        matches!(
                            s.kind,
                            StatementKind::StorageLive(..)
                                | StatementKind::StorageDead(..)
                                | StatementKind::FakeRead(..)
                                | StatementKind::PlaceMention(..)
                                | StatementKind::Nop
                        )
                    })
            {
                return Some(Origin::Inside);
            }
            queue.push(at);
        }
        let live = c.raw.regions.get(&loan.region().as_u32())?;
        let mut seen = BTreeSet::new();
        while let Some(at) = queue.pop() {
            if at == issue {
                return Some(Origin::Incoming);
            }
            if !seen.insert(at) || !live.contains(&loc(at)) || c.mir[at.block].is_cleanup {
                continue;
            }
            for &p in c.prev.get(&at).into_iter().flatten() {
                if (p == issue || !c.raw.killed.contains(&(k as u32, loc(p)))) && previous(p, at) {
                    queue.push(p);
                }
            }
        }
        None
    }

    // Replay against the forward closure of the rustc issuance and
    // kill facts. Recover the entrance from the original request,
    // before the point proof discarded the lane's other endpoints.
    pub(super) fn replay_origin(
        c: &Compiler<'_, 'tcx>,
        w: &MarkWitness,
        issue: Location,
        live: &BTreeSet<Location>,
        points: &BTreeSet<Location>,
    ) -> bool {
        let on_path = |p| p == issue || live.contains(&p);
        let entry = |cut: Cut| {
            let at = match cut {
                Cut::OnEdge(a, b) if c.real_edge(a, b) => a,
                Cut::OnEdge(a, b)
                    if !c.reachable.contains(&issue)
                        && !c.reachable.contains(&a)
                        && live.contains(&a)
                        && live.contains(&b)
                        && a == c.mir.terminator_loc(a.block)
                        && c.mir[a.block]
                            .terminator()
                            .successors()
                            .any(|bb| bb.start_location() == b) =>
                {
                    a
                }
                Cut::OnEdge(..) => return false,
                other => other.at(),
            };
            if on_path(at) {
                return true;
            }
            let mut p = cut.at();
            while p.block == issue.block && p.statement_index < issue.statement_index {
                match c.mir[p.block].statements[p.statement_index].kind {
                    StatementKind::StorageLive(_)
                    | StatementKind::StorageDead(_)
                    | StatementKind::FakeRead(_)
                    | StatementKind::PlaceMention(_)
                    | StatementKind::Nop => p = p.successor_within_block(),
                    _ => return false,
                }
            }
            p == issue
        };
        let inside = || Self::sampling_points(c, w).is_some_and(|(run, _)| run.contains(&issue));
        match w {
            MarkWitness::Union(ws) => ws
                .iter()
                .any(|x| Self::replay_origin(c, x, issue, live, points)),
            MarkWitness::Edge(a, b) => entry(Cut::OnEdge(*a, *b)),
            MarkWitness::Point(cut) => entry(*cut),
            MarkWitness::LaneSpan { from, .. } | MarkWitness::DrawnSpan { from, .. } => {
                entry(*from) || inside()
            }
            MarkWitness::Span { from, to } if from.is_empty() => {
                let mut todo = points
                    .iter()
                    .copied()
                    .filter(|&p| on_path(p))
                    .collect::<Vec<_>>();
                let mut seen = BTreeSet::new();
                while let Some(p) = todo.pop() {
                    if !seen.insert(p) || c.mir[p.block].is_cleanup {
                        continue;
                    }
                    if to.iter().any(|q| match *q {
                        Cut::OnEdge(a, b) => a == p && c.real_edge(a, b),
                        _ => q.at() == p,
                    }) {
                        return true;
                    }
                    for &q in c.next.get(&p).into_iter().flatten() {
                        if q != issue && c.real_edge(p, q) {
                            todo.push(q);
                        }
                    }
                }
                false
            }
            MarkWitness::Span { from, to } => {
                from.iter().copied().any(entry)
                    || inside()
                    || matches!((&from[..], &to[..]),([Cut::AfterNormal(a)],[Cut::Before(b)])
                    if points.contains(b) && on_path(*b) && b.block == a.block
                        && b.statement_index < a.statement_index)
            }
            MarkWitness::Route { at, .. } => entry(*at),
        }
    }
}
