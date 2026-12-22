//! What the checker must account for at a source boundary. This
//! differs from a definite loan on all paths. Each row needs a real
//! crossing within the painted visit and a live path from the same
//! issue to that crossing. No inference from the color of the stroke.
use super::*;
use crate::row_space::RowOf;

impl<'tcx> State<'_, 'tcx> {
    // A lane can be folded across a join even when the two ends
    // name different arms. Only state a conditional restriction there.
    // Find an actual path in the live region visiting an anchor of
    // this stroke AND a crossing for each gap in source order.
    fn live_route(
        c: &Compiler<'_, 'tcx>,
        r: &Request,
        issue: Location,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
        eligible: impl Fn(Location) -> bool,
        span: impl Fn(Location) -> Option<(usize, usize)>,
    ) -> Option<Vec<Location>> {
        let mut anchors = BTreeSet::new();
        let mut forbidden = BTreeSet::new();
        let mut avoid = BTreeSet::new();
        let mut anchor = |cut: Cut| match cut {
            Cut::Before(x) | Cut::At(x) => {
                anchors.insert(x);
            }
            Cut::OnEdge(a, b) => {
                if c.real_edge(a, b) {
                    anchors.insert(b);
                }
            }
            Cut::AfterNormal(x) => {
                for &b in c.next.get(&x).into_iter().flatten() {
                    if c.normal_step(x, b) {
                        anchors.insert(b);
                    }
                }
            }
        };
        match &r.domain.witness {
            MarkWitness::Span { from, to } => {
                for &x in from.iter().chain(to) {
                    anchor(x)
                }
            }
            MarkWitness::DrawnSpan {
                from,
                to,
                avoid: others,
                arms,
            } => {
                anchor(*from);
                for &x in to {
                    anchor(x)
                }
                for &(x, y, yes) in arms.iter().flatten() {
                    if !yes {
                        forbidden.insert((x, y));
                    }
                }
                for &x in others {
                    match x {
                        Cut::OnEdge(a, b) => {
                            forbidden.insert((a, b));
                        }
                        _ => {
                            avoid.insert(x.at());
                        }
                    }
                }
            }
            _ => return None,
        }
        if anchors.is_empty() {
            return None;
        }
        let dom = c.mir.basic_blocks.dominators();
        let mut seen = BTreeSet::new();
        let mut pending = vec![(
            issue,
            issue.successor_within_block(),
            false,
            Vec::<Location>::new(),
        )];
        let rows = cuts.iter().collect::<Vec<_>>();
        while let Some((prev, p, mut bound, mut route)) = pending.pop() {
            if seen.len() > 8192 || p == issue {
                continue;
            }
            if !eligible(p) || avoid.contains(&p) {
                continue;
            }
            bound |= anchors.contains(&p);
            if !seen.insert((prev, p, bound, route.len())) {
                continue;
            }
            while let Some((row, points)) = rows.get(route.len()) {
                if !points.contains(&p) {
                    break;
                }
                // A jump skipping the arm does not visit the written
                // expression. Require the source site itself or its
                // immediate predecessor to touch this row.
                let here = |x| span(x).is_some_and(|(a, b)| a <= **row + 1 && b >= **row);
                if !here(p) && !(here(prev) && c.real_edge(prev, p)) {
                    break;
                }
                route.push(p);
            }
            if bound && route.len() == rows.len() {
                return Some(route);
            }
            for &to in c.next.get(&p)? {
                if forbidden.contains(&(p, to))
                    || c.mir[to.block].is_cleanup
                    || to.statement_index == 0 && dom.dominates(to.block, p.block)
                {
                    continue;
                }
                if c.real_edge(p, to)
                    || matches!(c.term(p),Some(TerminatorKind::FalseEdge{imaginary_target,..})
                        if imaginary_target.start_location()==to)
                {
                    pending.push((p, to, bound, route.clone()));
                }
            }
        }
        None
    }

    pub(super) fn crossing(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        r: &Request,
        place: Named,
        range: std::ops::Range<usize>,
        rows: &marks::Rows,
        visible: &BTreeMap<usize, BTreeSet<Location>>,
    ) -> Option<Proven> {
        let exact = Self::product_place(c, &place.id)?;
        let marks = Self::sampling_points(c, &r.domain.witness).map(|t| t.0);
        let a = range.start;
        let z = range.end;
        let span_rows = |p| {
            let src = c.mir.source_info(p).span.source_callsite();
            if src.is_dummy() {
                return None;
            }
            Some((
                rows.get(&c.tcx.row_of(src).0)?.0,
                rows.get(&c.tcx.end_row_of(src).0)?.0,
            ))
        };
        // Index row crossings independently of lane segmentation.
        // The last line of an encompassing call is a real MIR visit:
        // argument evaluation has finished before its terminator.
        let mut cuts = BTreeMap::<usize, BTreeSet<Location>>::new();
        for &at in &c.reachable {
            if c.mir[at.block].is_cleanup {
                continue;
            }
            let Some((start, stop)) = span_rows(at) else {
                continue;
            };
            if matches!(c.term(at), Some(TerminatorKind::Call { .. }))
                && start < stop
                && a < z
                && start <= a
                && z <= stop
                && marks.as_ref().is_some_and(|m| m.contains(&at))
            {
                for row in range.clone() {
                    cuts.entry(row).or_default().insert(at);
                }
            }
            for &to in c.next.get(&at).into_iter().flatten() {
                if !c.real_edge(at, to) || c.mir[to.block].is_cleanup {
                    continue;
                }
                let Some((right, _)) = span_rows(to) else {
                    continue;
                };
                if a == z {
                    if start == a || right == a {
                        cuts.entry(a).or_default().insert(to);
                    }
                    continue;
                }
                // Use the start of control flow at an opening brace
                // only on transfers into its own multi-line expression.
                let left = if start < right
                    && right <= stop
                    && matches!(
                        c.term(at),
                        Some(
                            TerminatorKind::SwitchInt { .. }
                                | TerminatorKind::FalseUnwind { .. }
                                | TerminatorKind::Goto { .. }
                        )
                    ) {
                    start
                } else {
                    stop
                };
                for row in left.max(a)..right.min(z) {
                    cuts.entry(row).or_default().insert(to);
                }
            }
        }
        for i in range.clone() {
            if let Some(points) = visible.get(&i) {
                cuts.entry(i).or_default().extend(points);
            }
        }
        if cuts.len() != (z - a).max(1) {
            return None;
        }
        for (k, (&issue, bd)) in c.bwf.borrow_set.location_map().iter().enumerate() {
            let q = bd.borrowed_place();
            if q.local != exact.local
                || c.mir[issue.block].is_cleanup
                || !c.reachable.contains(&issue)
            {
                continue;
            }
            let through = place.ty == Category::MutRef
                && exact.as_local().is_some()
                && q.projection.as_slice() == [ProjectionElem::Deref];
            if !through
                && !q.iter_projections().all(|(base, p)| {
                    matches!(
                        p,
                        ProjectionElem::Field(..)
                            | ProjectionElem::Downcast(..)
                            | ProjectionElem::ConstantIndex { .. }
                            | ProjectionElem::Index(..)
                    ) || p == ProjectionElem::Deref && base.ty(c.mir, c.tcx).ty.is_box()
                })
            {
                continue;
            }
            let mutable = match bd.kind() {
                BorrowKind::Shared => false,
                BorrowKind::Mut { .. } => true,
                _ => continue,
            };
            // Use a point proof for two-phase calls through another
            // reference. The crossing words for such a reborrow
            // describe continuous exclusion through the receiver.
            if through && matches!(bd.activation_location(), TwoPhaseActivation::ActivatedAt(_))
                || bd.activation_location() == TwoPhaseActivation::NotActivated
            {
                continue;
            }
            let Some((line, _)) = span_rows(issue) else {
                continue;
            };
            let carried = line > a;
            let Some(region) = c.raw.regions.get(&bd.region().as_u32()) else {
                continue;
            };
            let id = PlaceId::new(c.tcx, q);
            if !place.id.contains(&id) && !id.contains(&place.id) {
                continue;
            }
            let Some(target) = (q == exact).then(|| place.clone()).or_else(|| c.named(q)) else {
                continue;
            };
            let mut points = BTreeSet::new();
            let mut checked = BTreeSet::new();
            let mut stack = vec![(issue.successor_within_block(), false, false)];
            let mut visited = BTreeSet::new();
            let dom = c.mir.basic_blocks.dominators();
            while let Some((at, latch, imaginary)) = stack.pop() {
                if at == issue
                    || c.mir[at.block].is_cleanup
                    || !region.contains(&loc(at))
                    || !visited.insert((at, latch, imaginary))
                {
                    continue;
                }
                // The call itself is not a gap before the call. Its
                // activation already has its own proof on the dot.
                if carried == latch && self.in_scope(k, at, false)
                    && bd.activation_location()!=TwoPhaseActivation::ActivatedAt(at)
                {
                    if imaginary {
                        checked.insert(at);
                    } else {
                        points.insert(at);
                    }
                }
                if c.raw.killed.contains(&(k as u32, loc(at))) {
                    continue;
                }
                for &next in c.next.get(&at).into_iter().flatten() {
                    if c.real_edge(at, next) {
                        let back = next.statement_index == 0 && dom.dominates(next.block, at.block);
                        stack.push((next, latch || back, imaginary));
                    } else if matches!(c.term(at),Some(TerminatorKind::FalseEdge{imaginary_target,..}) if imaginary_target.start_location()==next)
                    {
                        // rustc checks even a guard that can only
                        // reach another arm through a false edge.
                        stack.push((next, latch, true));
                    }
                }
            }
            let usable = |&p: &Location| {
                (points.contains(&p) || checked.contains(&p))
                    && (!through
                        || !c.exposed.contains(&exact.local)
                            && (c
                                .unique_reference(exact.local, issue)
                                .is_some_and(|d| c.unique_reference(exact.local, p) == Some(d))
                                || c.mir.args_iter().any(|l| l == exact.local)
                                    && !c.definitions.contains_key(&exact.local)))
            };
            let mut witnesses = BTreeSet::new();
            let ok = cuts.values().all(|sites| {
                let mut found = false;
                for &p in sites {
                    if marks.as_ref().is_some_and(|m| !m.contains(&p)) {
                        continue;
                    }
                    if usable(&p) {
                        witnesses.insert(p);
                        found = true;
                    } else if marks.is_none() {
                        return false;
                    }
                }
                found
            });
            let conditional = if !ok || witnesses.is_empty() {
                if marks.is_some() || carried {
                    continue;
                }
                let Some(route) = Self::live_route(
                    c,
                    r,
                    issue,
                    &cuts,
                    |p| usable(&p) && !c.raw.killed.contains(&(k as u32, loc(p))),
                    span_rows,
                ) else {
                    continue;
                };
                witnesses = route.into_iter().collect();
                true
            } else {
                false
            };
            let mut domain = r.domain.clone();
            domain.window = Window::At;
            domain.witness = MarkWitness::Union(
                witnesses
                    .iter()
                    .map(|&q| MarkWitness::Point(Cut::Before(q)))
                    .collect(),
            );
            let ty = q.ty(c.mir, c.tcx).ty;
            let copy = c.tcx.type_is_copy_modulo_regions(
                c.mir.typing_env(c.tcx),
                c.tcx.erase_and_anonymize_regions(ty),
            );
            let imaginary = !witnesses.is_subset(&points);
            if Self::lane_origin(c, &r.domain.witness, k).is_none() {
                continue;
            }
            // Do not turn a span covering *both* sides of activation
            // into either a continuous reservation or a continuous
            // exclusion. Let the point proof describe that visit.
            let Some(phase) = witnesses.first().and_then(|&p| c.phase_at(k, p)) else {
                continue;
            };
            let reserved = phase.reserved();
            if through && reserved
                || !witnesses.iter().all(|&p| c.phase_at(k, p).is_some_and(|x| x.reserved() == reserved))
            {
                continue;
            }
            let access = Access::Crossing {
                target,
                mutable,
                line,
                loan: k,
                through,
                reserved,
                carried,
                imaginary,
                conditional,
                // A back edge can reach this visit from several distinct
                // issues. Preserve the iteration cue without choosing one.
                specific: !carried || !mutable || reserved || imaginary
                    || Self::unambiguous_issuer(c, k, &witnesses),
            };
            let span = SpanProof {
                samples: witnesses.len(),
                filtered: true,
                cyclic: carried,
            };
            let fact = Fact::Access {
                place,
                access,
                span,
                copy,
                owned_type: None,
                holder: None,
                readable_fields: vec![],
                gap: None,
                iterator: false,
                cleanup_holder: None,
            };
            return Some(Proven {
                execution: Default::default(),
                last_read: None,
                contrast: None,
                both: None,
                approach: None,
                node: r.node,
                domain,
                departure: None,
                route: vec![],
                arm: None,
                cue: None,
                expansion: None,
                capture: None,
                fact,
                evidence: format!(
                    "bw{k} at {issue:?}, live row crossings {witnesses:?} in {cuts:?}"
                ),
                order: (0, 0, 0),
                context: r.folded.clone(),
            });
        }
        None
    }
}

// A folded branch can start or stop within an expression. There is
// then no single permission valid on both sides. State the constraint
// *during the specific borrow*, only if it intersects this visit.
// This is a point certificate. It grants no rights over the interval.
impl<'tcx> State<'_, 'tcx> {
    pub(super) fn contact(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        r: &Request,
        place: Named,
        rows_drawn: std::ops::Range<usize>,
        rows: &marks::Rows,
        crossings: &BTreeMap<usize, BTreeSet<Location>>,
    ) -> Option<Proven> {
        let a = rows_drawn.start;
        let z = rows_drawn.end;
        let location = |at| {
            let s = c.mir.source_info(at).span.source_callsite();
            if s.is_dummy() {
                return None;
            }
            Some((
                rows.get(&c.tcx.row_of(s).0)?.0,
                rows.get(&c.tcx.end_row_of(s).0)?.0,
            ))
        };
        let mut stops = vec![];
        let mut collect = vec![&r.domain.witness];
        while let Some(w) = collect.pop() {
            match w {
                MarkWitness::Union(group) => collect.extend(group),
                MarkWitness::Point(cut) => stops.push(*cut),
                MarkWitness::Span { from, to } => stops.extend(from.iter().chain(to).copied()),
                MarkWitness::DrawnSpan { from, to, .. } => {
                    stops.push(*from);
                    stops.extend(to.iter().copied())
                }
                MarkWitness::Edge(x, y) => stops.push(Cut::OnEdge(*x, *y)),
                _ => (),
            }
        }
        let mut points = BTreeSet::new();
        let mut guards = BTreeSet::new();
        for &stop in &stops {
            if let Cut::OnEdge(p, q) = stop {
                if c.real_edge(p, q) && a == z {
                    points.insert(p);
                }
            }
            guards.insert(stop.at());
        }
        if let MarkWitness::DrawnSpan { avoid, .. } = &r.domain.witness {
            guards.extend(avoid.iter().map(|p| p.at()));
        }
        for stop in stops {
            match stop {
                Cut::Before(p) | Cut::At(p) => {
                    points.insert(p);
                }
                Cut::OnEdge(p, q) if c.real_edge(p, q) => {
                    points.insert(q);
                }
                Cut::AfterNormal(p) => {
                    points.extend(
                        c.next
                            .get(&p)?
                            .iter()
                            .copied()
                            .filter(|&q| c.normal_step(p, q)),
                    );
                }
                _ => {}
            }
        }
        if let Some((sample, _)) = Self::sampling_points(c, &r.domain.witness) {
            points.extend(sample)
        }
        // A folded entry can name the *end* of a sequence of
        // StorageDead and move statements on this line. Walk back
        // over the actual incoming edge, stopping at a fork, a join,
        // another mark or the first different expression.
        if let MarkWitness::Span { from, to } = &r.domain.witness {
            if from.is_empty() && a == z {
                for cut in to {
                    let mut p = cut.at();
                    while let Some(prev) = c.prev.get(&p) {
                        let actual = prev
                            .iter()
                            .copied()
                            .filter(|&x| c.real_edge(x, p))
                            .collect::<Vec<_>>();
                        let [x] = actual.as_slice() else { break };
                        if !location(*x).is_some_and(|(l, _)| l == a) || !points.insert(*x) {
                            break;
                        }
                        if x.block != p.block {
                            break;
                        }
                        p = *x;
                    }
                }
            }
        }
        if let MarkWitness::DrawnSpan { from, to, .. } = &r.domain.witness {
            // The tail up to the stop is unambiguous inside its
            // own basic block, even when the start is in another.
            for stop in to {
                let p = stop.at();
                for i in (0..p.statement_index).rev() {
                    let q = Location {
                        block: p.block,
                        statement_index: i,
                    };
                    if guards.contains(&q) {
                        break;
                    }
                    points.insert(q);
                }
            }
            if let Cut::AfterNormal(p) = from {
                for i in p.statement_index + 1..=c.mir[p.block].statements.len() {
                    let q = Location {
                        block: p.block,
                        statement_index: i,
                    };
                    if guards.contains(&q) {
                        break;
                    }
                    points.insert(q);
                }
            }
        }
        // No surviving lane sites on a folded bevel. Recover its
        // source transition from actual CFG crossings. This can only
        // prove a conditional restriction, never a general permission.
        if matches!(&r.domain.witness,MarkWitness::Union(v) if v.is_empty()) && a + 1 == z {
            points.extend(crossings.get(&a)?.iter().copied());
        }
        points.retain(|p| c.reachable.contains(p) && !c.mir[p.block].is_cleanup);
        if points.is_empty() {
            return None;
        }
        let mut loans = c
            .bwf
            .borrow_set
            .location_map()
            .iter()
            .enumerate()
            .collect::<Vec<_>>();
        // A field with exclusive access is the more restrictive
        // conflict when different fields are borrowed simultaneously.
        loans.retain(|(_, (_, b))| b.borrowed_place().local == place.id.local);
        // Within one kind, prefer an issue inside the visit. Distances
        // on unrelated incoming paths are not comparable.
        loans.sort_by_cached_key(|(k, (&issue, b))| (
            matches!(b.kind(), BorrowKind::Shared),
            location(issue).is_none_or(|(line,_)|line>a)
                || Self::lane_origin(c, &r.domain.witness, *k)!=Some(origin::Origin::Inside),
        ));
        for (k, (&issue, bd)) in loans {
            let q = bd.borrowed_place();
            if c.mir[issue.block].is_cleanup || Self::lane_origin(c, &r.domain.witness, k).is_none() {
                continue;
            }
            let id = PlaceId::new(c.tcx, q);
            if !place.id.contains(&id) && !id.contains(&place.id) {
                continue;
            }
            let mutable = match bd.kind() {
                BorrowKind::Shared => false,
                BorrowKind::Mut { .. } => true,
                _ => continue,
            };
            let Some((line, end)) = location(issue) else {
                continue;
            };
            let Some(region) = c.raw.regions.get(&bd.region().as_u32()) else {
                continue;
            };
            let mut via = None;
            let mut exact = true;
            for (base, proj) in q.iter_projections() {
                if proj != ProjectionElem::Deref {
                    continue;
                }
                let ty = base.ty(c.mir, c.tcx).ty;
                if ty.is_box() {
                    continue;
                }
                if !matches!(ty.kind(),ty::Ref(_,_,m) if m.is_mut() || !mutable) {
                    exact = false;
                    break;
                }
                via = c.named(Place {
                    local: base.local,
                    projection: c.tcx.mk_place_elems(base.projection),
                });
                if via.is_none() {
                    exact = false;
                    break;
                }
            }
            if !exact {
                continue;
            }
            let Some(target) = c.named(q).or_else(|| c.at_issue(issue).map(|l| l.source)) else {
                continue;
            };
            if target.id != id {
                continue;
            }
            let intersect = |&p: &Location| location(p).is_some_and(|(l, h)| l <= z && a <= h);
            let mut candidates = BTreeSet::new();
            for &p in &points {
                if intersect(&p) && region.contains(&loc(p)) && self.in_scope(k, p, false) {
                    candidates.insert(p);
                }
                // The incoming edge can precede the expression by
                // compiler bookkeeping in this very same basic block.
                if a <= line
                    && line <= z
                    && issue.block == p.block
                    && issue.statement_index >= p.statement_index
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
                    candidates.insert(issue);
                }
            }
            let Some(&at) = candidates.iter().find(|&&p| {
                p != issue
                    || c.reachable.contains(&issue)
                        && self.in_scope(k, issue, true)
                        && line <= z
                        && end >= a
            }) else {
                continue;
            };
            let Some(phase) = c.phase_at(k, at) else { continue };
            let reserved = phase.reserved();
            let mut domain = r.domain.clone();
            domain.window = Window::At;
            domain.witness = MarkWitness::Point(if at == issue {
                Cut::At(at)
            } else {
                Cut::Before(at)
            });
            let ty = q.ty(c.mir, c.tcx).ty;
            let copy = c.tcx.type_is_copy_modulo_regions(
                c.mir.typing_env(c.tcx),
                c.tcx.erase_and_anonymize_regions(ty),
            );
            // A field behind a reference, lent to a call that runs a closure
            // over these rows: inside the closure the call has started.
            let callback = match bd.activation_location() {
                TwoPhaseActivation::ActivatedAt(call) if mutable && reserved && target.id == place.id => c
                    .activation_method(issue, call)
                    .zip(c.active_callback(call, q, rows, (a, z))),
                _ => None,
            };
            let access = if let Some((method, callback)) = callback {
                Access::Pending { method: method.method, line, loan: k, callback: Some(callback) }
            } else { Access::Contact {
                target,
                mutable,
                line,
                loan: k,
                window: via.as_ref().and_then(|_| {
                    self.reference_window(c, k, &points, &r.domain.witness, a..z, rows, crossings, reserved)
                }),
                via,
                reserved,
                pattern: !c.reachable.contains(&issue),
            } };
            let span = SpanProof {
                samples: 1,
                filtered: true,
                cyclic: false,
            };
            let fact = Fact::Access {
                place,
                access,
                span,
                copy,
                owned_type: None,
                holder: None,
                readable_fields: vec![],
                gap: None,
                iterator: false,
                cleanup_holder: None,
            };
            return Some(Proven {
                execution: Default::default(),
                last_read: None,
                contrast: None,
                both: None,
                approach: None,
                node: r.node,
                domain,
                departure: None,
                route: vec![issue, at],
                arm: None,
                cue: None,
                expansion: None,
                capture: None,
                fact,
                evidence: format!("bw{k} at {issue:?}, intersects this visit at {at:?}"),
                order: (0, 0, 0),
                context: r.folded.clone(),
            });
        }
        None
    }
}

// Replay the certificate against the compiler's primitive issue and
// kill relations, separately from the Borrows cursor and the graph
// used to choose the explanation. A loan can be live only on a path
// within its inferred region starting immediately after issuance.
impl<'tcx> State<'_, 'tcx> {
    fn checked_reach(c: &Compiler<'_, 'tcx>, index: usize) -> Option<BTreeSet<Location>> {
        let facts = c.bwf.input_facts.as_ref()?;
        let table = c.bwf.location_table.as_ref()?;
        let (&at, data) = c.bwf.borrow_set.location_map().get_index(index)?;
        let &(region, k, point) = facts
            .loan_issued_at
            .iter()
            .find(|(_, k, _)| k.index() == index)?;
        if table.to_location(point) != at || region.as_u32() != data.region().as_u32() {
            return None;
        }
        let live = c.raw.regions.get(&region.as_u32())?;
        let mut todo = vec![at.successor_within_block()];
        let mut seen = BTreeSet::new();
        while let Some(p) = todo.pop() {
            if p == at || c.mir[p.block].is_cleanup || !live.contains(&loc(p)) || !seen.insert(p) {
                continue;
            }
            if facts.loan_killed_at.contains(&(k, table.mid_index(p))) {
                continue;
            }
            let block = &c.mir[p.block];
            if p.statement_index < block.statements.len() {
                todo.push(p.successor_within_block());
            } else {
                todo.extend(
                    block
                        .terminator()
                        .successors()
                        .map(BasicBlock::start_location),
                );
            }
        }
        Some(seen)
    }

    pub(super) fn loan_entries(witness:&MarkWitness,out:&mut Vec<Location>){
        let mut add=|c:&Cut|if let Cut::OnEdge(a,_)=c{out.push(*a)};
        match witness{
            MarkWitness::Union(ws)=>for w in ws{Self::loan_entries(w,out)},
            MarkWitness::Edge(a,_)=>out.push(*a),
            MarkWitness::DrawnSpan{from,..}|MarkWitness::LaneSpan{from,..}|MarkWitness::Point(from)=>add(from),
            MarkWitness::Span{from,..}=>from.iter().for_each(add),
            _=>()
        }
    }

    // Dominance proves that this issuance ran. At a loop header the
    // incoming reference may already have been reassigned on the back
    // edge. Only a continuous loan licenses naming *which* mutable
    // borrow explains the restriction. A lane tests its own predecessor.
    pub(super) fn specific_restriction(
        c: &Compiler<'_, 'tcx>,
        loan: usize,
        entries: &[Location],
        samples: &BTreeSet<Location>,
        rows: std::ops::Range<usize>,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
    ) -> bool {
        let Some((&issue, data)) = c.bwf.borrow_set.location_map().get_index(loan) else {
            return false;
        };
        let dom = c.mir.basic_blocks.dominators();
        let dominated = if entries.is_empty() {
            !samples.is_empty() && samples.iter().all(|&p| issue.dominates(p, dom))
        } else {
            entries.iter().all(|&p| issue.dominates(p, dom))
        };
        if !dominated {
            return false;
        }
        if !matches!(data.kind(), BorrowKind::Mut { .. }) {
            return true;
        }
        // A conditional "while" clause need not promise that the loan
        // is live throughout. Its issuer must nevertheless identify the
        // restriction here. At a merge, distinguish another live issue
        // of this same borrowed place from an unrelated visit or row.
        let mut points = BTreeSet::new();
        if !entries.is_empty() {
            points.extend(entries.iter().copied());
        } else if !rows.is_empty() && rows.clone().all(|r| cuts.get(&r).is_some_and(|s| !s.is_empty())) {
            points.extend(rows.flat_map(|r| cuts[&r].iter().copied()));
        } else {
            points.extend(samples.iter().copied());
        }
        Self::unambiguous_issuer(c, loan, &points)
    }

    fn unambiguous_issuer(
        c: &Compiler<'_, 'tcx>,
        loan: usize,
        points: &BTreeSet<Location>,
    ) -> bool {
        let Some((_, data)) = c.bwf.borrow_set.location_map().get_index(loan) else {
            return false;
        };
        let competitors = c.bwf.borrow_set.location_map().iter().enumerate().filter_map(
            |(k, (_, other))| {
                (k != loan && other.borrowed_place() == data.borrowed_place()
                    && matches!(other.kind(), BorrowKind::Mut { .. })).then_some(k)
            },
        );
        for k in competitors {
            let Some(live) = Self::checked_reach(c, k) else {return false};
            if points.intersection(&live).any(|&p| !c.continuous(loan, p)) {
                return false;
            }
        }
        true
    }

    pub(in super::super) fn check_restrictions(
        &self,
        c: &Compiler<'_, 'tcx>,
        out: &mut Vec<Proven>,
        gaps: &mut Vec<Value>,
        rows: &marks::Rows,
        nodes: &[roxmltree::Node<'_, '_>],
        requests: &[Request],
    ) {
        let mut cache = BTreeMap::new();
        let mut cuts = None;
        out.retain(|p|{
            let Fact::Access{place,access,..}=&p.fact else{return true};
            let (k,source,exclusive,reserve,line)=match access{
                Access::Pending{loan,line,..}=>(*loan,&place.id,true,true,*line),
                Access::Constraint{loan,target,line,mutable,..}|
                Access::AtBranch{loan,target,line,mutable,..}=>(*loan,&target.id,*mutable,false,*line),
                Access::Crossing{loan,target,line,mutable,reserved,..}|
                Access::Contact{loan,target,line,mutable,reserved,..}|
                Access::CheckedLoan{loan,target,line,mutable,reserved,..}=>(*loan,&target.id,*mutable,*reserved,*line),
                _=>return true
            };
            let mut validate=||->Option<()>{
                let (&issue,data)=c.bwf.borrow_set.location_map().get_index(k)?;
                let StatementKind::Assign(pair)=&c.mir[issue.block].statements.get(issue.statement_index)?.kind else{return None};
                let Rvalue::Ref(_,kind,q)=pair.1 else{return None};
                if q!=data.borrowed_place() || &PlaceId::new(c.tcx,q)!=source ||
                    !(place.id.contains(source)||source.contains(&place.id)) ||
                    !matches!((kind,exclusive),(BorrowKind::Shared,false)|(BorrowKind::Mut{..},true)){
                    return None
                }
                let src=c.mir.source_info(issue).span.source_callsite();
                if rows.get(&c.tcx.row_of(src).0)?.0!=line{return None}
                let live=cache.entry(k).or_insert_with(||Self::checked_reach(c,k)).as_ref()?;
                if let Access::Constraint{specific,..}=access{
                    let mut entries=Vec::new();
                    Self::loan_entries(&p.domain.witness,&mut entries);
                    if !entries.is_empty() && !entries.iter().any(|x|*x==issue || live.contains(x)){return None}
                    if *specific {
                        let (run,_)=Self::sampling_points(c,&p.domain.witness)?;
                        let n=nodes.get(p.node)?;
                        let first=n.attribute("data-rv-line")?.parse::<usize>().ok()?;
                        let last=n.attribute("data-rv-line-end").map(|x|x.parse()).transpose().ok()?.unwrap_or(first);
                        let all=cuts.get_or_insert_with(||Self::visible_cuts(c,rows));
                        if !Self::specific_restriction(c,k,&entries,&run,first..last,all){return None}
                    }
                }
                let check=|point:Location,before:bool|{
                    if before && !live.contains(&point){return false}
                    if !before && point!=issue{return false}
                    Self::replay_active(c,k,point)==Some(!reserve)
                };
                if let Access::Contact { window: Some(window), via, .. } = access {
                    // Replay each asserted gap from raw issuance, kills and
                    // activation, independently of the producer's cursor.
                    if via.is_none() || window.loan != k || window.issue != issue {
                        return None;
                    }
                    let n = nodes.get(p.node)?;
                    let first = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
                    let last = n.attribute("data-rv-line-end").map(|x|x.parse()).transpose().ok()?.unwrap_or(first);
                    if first > last || window.samples.len() != (last - first).max(1) { return None; }
                    for (i, sample) in window.samples.iter().enumerate() {
                        if sample.row != first + i || sample.sites.is_empty()
                            || !sample.sites.iter().all(|&site| check(site, true)) {
                            return None;
                        }
                    }
                    if window.until_call {
                        let TwoPhaseActivation::ActivatedAt(at) = data.activation_location() else { return None };
                        if !reserve || !live.contains(&at) || Self::replay_active(c,k,at) != Some(true)
                            || !c.continuous(k,at) { return None; }
                    }
                }
                let (points,before)=match (&p.domain.witness,access){
                    (MarkWitness::Point(Cut::At(x)),_)=>(BTreeSet::from([*x]),false),
                    (MarkWitness::Edge(x,y),Access::AtBranch{ending,..})=>
                        (BTreeSet::from([if *ending{*x}else{*y}]),true),
                    _=>(Self::sampling_points(c,&p.domain.witness)?.0,true),
                };
                if points.is_empty() || !points.iter().all(|&x|check(x,before)){return None}
                let mut lanes=requests.iter().filter(|r|r.node==p.node).peekable();
                if lanes.peek().is_none(){
                    return Self::replay_origin(c,&p.domain.witness,issue,live,&points).then_some(())
                }
                for r in lanes {
                    if matches!(&r.domain.witness,MarkWitness::Union(ws) if ws.is_empty()){
                        // For a folded segment without saved endpoints
                        // require its actual transition across this row.
                        let n=nodes.get(p.node)?;
                        let first=n.attribute("data-rv-line")?.parse::<usize>().ok()?;
                        let last=n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
                        let all=cuts.get_or_insert_with(||Self::visible_cuts(c,rows));
                        if first+1==last && all.get(&first).is_some_and(|s|!points.is_disjoint(s)){
                            return Some(())
                        }
                    }else if Self::replay_origin(c,&r.domain.witness,issue,live,&points){
                        return Some(())
                    }
                }
                None
            };
            if validate().is_some(){return true}
            gaps.push(json!({"reason":"recheck: restriction without matching loan","node":p.node,
                "body":p.domain.body.def_index(),"fact":p.fact,"at":format!("{:?}",p.domain.witness)}));
            false
        });
    }
}
