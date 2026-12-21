//! One pointer can cover both a dot and a call. Keep the reservation,
//! evaluation of any inputs, activation and release in execution order.
//! A plain loan folded onto its own release needs the same care. The
//! placement pass only moves existing proofs between overlaid marks.
use super::*;
pub(in super::super) mod joint;

// A verified resource drop decorates the receiver with a notch.
// The listener belongs to the group, centred on its one circle.
fn receiver<'a,'s>(n:roxmltree::Node<'a,'s>)->Option<roxmltree::Node<'a,'s>>{
    if n.has_tag_name("circle"){return Some(n)}
    // A shared exit retains its original receiver as the first
    // circle. Only that point can coincide with the loan's icon.
    if let Some(coords)=n.attribute("data-rv-v2-exit-junction") {
        let (x,y)=coords.split_once(':')?;
        if !n.has_tag_name("g") || n.attribute("data-rv-kind")?!="dot"
            || n.attribute("data-rv-v2-exit-spur")?!="1" {return None}
        let mut parts=n.children().filter(|c|c.is_element());
        let (axis,end)=(parts.next()?,parts.next()?);
        if ![axis,end].iter().all(|c|c.has_tag_name("circle")&&c.attribute("r")==Some("5")
            && !c.has_attribute("transform") && !c.has_attribute("data-rv-id"))
            || end.attribute("cx")?!=x || end.attribute("cy")?!=y {return None}
        if let Some(notch)=parts.next(){
            if parts.next().is_some() || !notch.has_tag_name("polygon") || notch.has_attribute("transform")
                || notch.attribute("style")?!="fill: var(--rv-drop-notch); stroke: none; pointer-events: none;"{return None}
        }
        return Some(axis)
    }

    if !n.has_tag_name("g") || n.attribute("data-rv-kind")?!="dot" ||
        !n.attribute("data-rv-event")?.split_whitespace().any(|role|role=="write_through_ref"){return None}
    let mut shapes=n.children().filter(|e|e.is_element());
    let circle=shapes.next()?;
    let notch=shapes.next()?;
    if shapes.next().is_some() || !circle.has_tag_name("circle") || circle.attribute("r")?!="5" ||
        circle.has_attribute("transform") || notch.has_attribute("transform") || !notch.has_tag_name("polygon") ||
        notch.attribute("style")?!="fill: var(--rv-drop-notch); stroke: none; pointer-events: none;"{return None}
    Some(circle)
}

fn centre<'a>(point: roxmltree::Node<'a, '_>) -> Option<(&'a str, &'a str, &'a str)> {
    if point.has_attribute("transform") {
        return None;
    }
    let (anchor,x, y) = match point.attribute("data-rv-kind")? {
        "dot" => (receiver(point)?,"cx", "cy"),
        "call" if point.has_tag_name("use") => (point,"x", "y"),
        _ => return None,
    };
    Some((
        point.attribute("data-hash")?,
        anchor.attribute(x)?,
        anchor.attribute(y)?,
    ))
}

impl Compiler<'_, '_> {
    // Two evaluations of an or-pattern guard can share an operand
    // span. That alone establishes no order. If either direction is
    // unknown or both are possible, leave the visits separate.
    fn can_visit_after(&self, start: Location, end: Location) -> Option<bool> {
        let mut seen = BTreeSet::new();
        let mut todo = vec![start];
        while let Some(p) = todo.pop() {
            if p == end {
                return Some(true);
            }
            if seen.len() > 4096 {
                return None;
            }
            if seen.insert(p) {
                todo.extend(
                    self.next
                        .get(&p)?
                        .iter()
                        .copied()
                        .filter(|&q| self.real_edge(p, q)),
                );
            }
        }
        Some(false)
    }

    fn assignment_step(&self, p: &Proven) -> Option<Location> {
        // The result is available on the call's normal edge. Saying
        // it goes *into the binding* describes the later assignment
        // proven by receipts, after any drop of the old destination.
        if let Fact::Result { via: ResultPath::Prepared { store, .. }, .. } = &p.fact {
            return Some(*store);
        }
        let Fact::Handoff { delivery: d } = &p.fact else { return None };
        if !p.execution.destructuring || !d.source_side || !d.extracted
            || d.mode != Pass::Move || !matches!(d.origin, ItemOrigin::Projection { .. })
        {
            return None;
        }
        let Recipient::Binding { root, .. } = &d.destination else { return None };
        let last = *p.route().last()?;
        let (dst, Rvalue::Use(Operand::Move(_))) = self.assignment(last)? else { return None };
        (PlaceId::new(self.tcx, *dst) == *root && self.run(d.read, last).is_some()).then_some(last)
    }

    /// Index the locations once while this MIR body is available.
    /// Joined pointers are assembled later, sometimes from several
    /// requests. A run ends at the first split, join or cycle.
    pub(super) fn visit_positions(&self, out: &mut [Proven]) {
        let mut runs = BTreeMap::new();
        let mut repeated = BTreeMap::new();
        let mut movements = BTreeSet::new();
        for p in out.iter() {
            if let (Fact::Consumed { source, .. }, MarkWitness::Point(Cut::At(at))) =
                (&p.fact, &p.domain.witness)
            {
                movements.insert(*at);
                if p.arm.is_some() && self.reachable.contains(at) {
                    repeated
                        .entry((source.id.clone(), self.mir.source_info(*at).span))
                        .or_insert_with(BTreeSet::new)
                        .insert(*at);
                }
            }
        }
        let mut prior = BTreeMap::new();
        for pair in repeated.values() {
            if pair.len() != 2 {
                continue;
            }
            let (Some(&a), Some(&b)) = (pair.first(), pair.last()) else { continue };
            match (self.can_visit_after(a, b), self.can_visit_after(b, a)) {
                (Some(true), Some(false)) => {
                    prior.insert(b, a);
                }
                (Some(false), Some(true)) => {
                    prior.insert(a, b);
                }
                _ => {}
            }
        }
        for p in out.iter_mut() {
            if p.capture.is_some() || p.execution.poll.is_some() {
                continue;
            }
            let (at, next) = match (&p.domain.witness, p.last_read) {
                // The combined boundary states that the reborrow
                // was the last read. Its other witness is the later
                // release. Keep this statement with the actual read.
                (MarkWitness::Edge(_, _), Some(read)) if matches!(
                    p.fact,
                    Fact::CallerBoundary { boundary: Boundary::Reborrow { .. }, .. }
                ) => (read, None),
                // A change of holder concerns the assignment itself.
                // It is not a second release of the original referent.
                (MarkWitness::Edge(at, _), _) if matches!(
                    p.fact, Fact::End { link: Some(EndLink::Repointed { .. }), .. }
                ) => (*at, None),
                (MarkWitness::Point(Cut::At(at)), _) => (*at, None),
                (MarkWitness::Edge(at, to), _) => (*at, Some(*to)),
                _ => continue,
            };
            // The extraction of an unnamed field can precede the
            // drop of the old destination. A complete assignment to
            // that destination describes the write, not the extraction.
            let (at, next) = self.assignment_step(p).map_or((at, next), |dst| (dst, None));
            if !self.reachable.contains(&at) {
                continue;
            }
            if !movements.is_empty()
                && matches!(p.fact, Fact::Consumed { .. } | Fact::Handoff { .. })
                && next.is_none()
            {
                // For an outcome such as the success of ?, retain the
                // consumption that must precede it even when failure
                // is possible. Prove the whole prefix, not the row.
                for q in &p.context {
                    let Cut::At(call) = *q else { continue };
                    if call != at && self.prefix(call, at) && !self.prefix(at, call) {
                        for (step, d) in self.run_through(call) {
                            if d <= 0 && movements.contains(&step) {
                                p.execution
                                    .earlier_moves
                                    .get_or_insert_with(Default::default)
                                    .insert(step);
                            }
                        }
                    }
                }
            }
            if !runs.contains_key(&at) {
                for (loc, d) in self.run_through(at) {
                    runs.insert(loc, (at, d));
                }
            }
            let Some(&(run, offset)) = runs.get(&at) else {
                continue;
            };
            if next.is_none_or(|q| runs.get(&q) == Some(&(run, offset + 1))) {
                p.execution.visit = Some((run, offset, next.is_some()));
                let take = match (&p.fact, p.route.as_slice()) {
                    (Fact::Relay { mode: RelayMode::Direct(Pass::Move), .. }, [_, take])
                    | (Fact::Relay { mode: RelayMode::Method { how: Pass::Move, .. }, .. },
                       [_, _, take]) => Some(*take),
                    _ => None,
                };
                if let Some(at) = take {
                    p.execution.relay_use = runs.get(&at).copied();
                }
            }
        }
        if prior.is_empty() {
            return;
        }
        for p in out {
            let Some((run, _, _)) = p.execution.visit else {
                continue;
            };
            for (&later, &early) in &prior {
                let (Some(&(a, _)), Some(&(b, _))) = (runs.get(&early), runs.get(&later)) else {
                    continue;
                };
                if run != b || run == a {
                    continue;
                }
                p.execution
                    .earlier_moves
                    .get_or_insert_with(Default::default)
                    .insert(early);
                let (Some((u, v)), Some(at)) = (p.arm, instruction(p)) else {
                    continue;
                };
                let unnamed = match &p.cue {
                    None => true,
                    Some(Cue::Frontier {
                        edges, label: None, ..
                    }) => matches!(edges.as_slice(),[(a,z)] if a==&format!("{u:?}") && z==&format!("{v:?}")),
                    _ => false,
                };
                if unnamed
                    && p.execution.pattern_choice.is_none()
                    && matches!(
                        p.fact,
                        Fact::Consumed { .. }
                            | Fact::Store { .. }
                            | Fact::Handoff { .. }
                            | Fact::Result { .. }
                            | Fact::Move { .. }
                    )
                {
                    p.execution.pattern_choice = self.guard_alternative((u, v), at).map(|n| (at, n));
                }
            }
        }
    }

    /// Certify only points on one uninterrupted visit. Rustc gives
    /// both ends of the interval, including the activation of a saved
    /// receiver after the original binding has changed.
    pub(super) fn receiver_steps(&self, out: &mut [Proven]) {
        self.input_visits(out);
        self.receipt_steps(out);
        self.or_receipts(out);
        for p in out.iter_mut() {
            if let (Fact::IndirectWrite { .. }, MarkWitness::Point(Cut::At(at))) =
                (&p.fact, &p.domain.witness)
            {
                p.execution.write_steps = self.run_through(*at);
            }
        }
        let mut steps = BTreeMap::new();
        let mut end_points = BTreeMap::new();
        let mut releases = BTreeMap::new();
        for (i, p) in out.iter().enumerate() {
            let Fact::End { loan, .. } = &p.fact else { continue };
            releases
                .entry((loan.index, loan.region, loan.issue.as_str()))
                .or_insert_with(Vec::new)
                .push(i);
            let end = match p.domain.witness {
                MarkWitness::Point(Cut::At(at)) => Some(at),
                MarkWitness::Edge(at, to) if self.normal_step(at, to) => Some(at),
                _ => None,
            };
            end_points
                .entry((loan.index, loan.region, loan.issue.as_str()))
                .and_modify(|e| {
                    if *e != end {
                        *e = None
                    }
                })
                .or_insert(end);
        }
        let mut linear = Vec::new();
        let mut paired = Vec::new();
        let mut starts = BTreeMap::new();
        for (i, p) in out.iter().enumerate() {
            let Fact::Borrow { loan, .. } = &p.fact else {
                continue;
            };
            let MarkWitness::Point(Cut::At(issue)) = p.domain.witness else {
                continue;
            };
            let key = (loan.index, loan.region, loan.issue.as_str());
            if let Some(duration) = end_points.get(&key).copied().flatten()
                .and_then(|end| self.run(issue, end)).filter(|&d| d > 0) {
                // Request order is not execution order. In x.set(x.get())
                // the get arrow can be visited before the set arrow.
                let earlier = starts.entry(p.node).or_insert((issue, i));
                if issue != earlier.0 && self.run(issue, earlier.0).is_some() {
                    *earlier = (issue, i);
                }
                linear.push((i, issue, duration));
                continue;
            }
            for &j in releases.get(&key).into_iter().flatten() {
                // For a single issue the release need not be on an
                // uninterrupted run. Require that every way to this
                // loan's release passes its issuance. This does not
                // license moving a proof between the two marks.
                let end = &out[j];
                if !matches!(&end.fact, Fact::End { loan: other, .. } if loan == other) {
                    continue;
                }
                let at = match &end.domain.witness {
                    MarkWitness::Edge(a, z) if self.real_edge(*a, *z) => *a,
                    MarkWitness::Union(exits) if self.assertion_end(&end.domain.witness).is_some() => {
                        // The other edge is the assertion reporter's unwind.
                        let MarkWitness::Edge(test, _) = exits[0] else { continue };
                        test
                    }
                    _ => continue,
                };
                if issue != at && self.reachable.contains(&at) && self.setup_dominates(issue, at) {
                    paired.push((j, issue));
                }
            }
        }
        let mut seen = BTreeSet::new();
        for p in out.iter() {
            let Fact::Reserve { loan, .. } = &p.fact else {
                continue;
            };
            let Some(index) = loan.index else { continue };
            let Some((&start, data)) = self.bwf.borrow_set.location_map().get_index(index) else {
                continue;
            };
            let TwoPhaseActivation::ActivatedAt(call) = data.activation_location() else {
                continue;
            };
            if p.domain.witness != MarkWitness::Point(Cut::At(start))
                || loan.source.id != PlaceId::new(self.tcx, data.borrowed_place())
                || !seen.insert(index)
            {
                continue;
            }
            let Some(count) = self.run(start, call) else {
                continue;
            };
            // Only extend a unique straight-line prefix to a single
            // release. A cancellation on an earlier branch is not a
            // release of the active receiver on this visit.
            let (stop, count) = end_points
                .get(&(Some(index), loan.region, loan.issue.as_str()))
                .copied()
                .flatten()
                .and_then(|end| self.run(call, end).map(|n| (end, count + n)))
                .unwrap_or((call, count));
            let mut at = start;
            for step in 0..=count {
                steps
                    .entry(at)
                    .or_insert_with(Vec::new)
                    .push((index, step, p.node));
                if at == stop {
                    break;
                }
                at = self.next[&at]
                    .iter()
                    .copied()
                    .find(|&b| self.real_edge(at, b))
                    .unwrap();
            }
        }
        for (j, issue) in paired {
            out[j].execution.after_issue = Some(issue);
        }
        for (i, issue, duration) in linear {
            let (base, first) = starts[&out[i].node];
            out[i].execution.before_local_end = true;
            out[i].execution.call_steps = self.run(base, issue).map(|k| (first, k, k + duration));
        }
        if steps.is_empty() {
            return;
        }
        for p in out {
            let at = match p.domain.witness {
                MarkWitness::Point(Cut::At(at)) => at,
                MarkWitness::Edge(at, to) if self.normal_step(at, to) => at,
                _ => continue,
            };
            let Some(options) = steps.get(&at) else { continue };
            // A receiver borrowed through another reference can
            // overlap the receiver that produced it. An indexed
            // reservation or activation carries its own identity.
            // For other effects admit only an unambiguous interval
            // at that point and on this exact requested mark.
            let interval = match options.as_slice() {
                &[(index, step, _)] => Some((index, step)),
                many => {
                    let own = match &p.fact {
                        Fact::Activate { loan, .. } | Fact::Reserve { loan, .. } => loan.index,
                        Fact::End { loan, .. } if loan.kind == LoanKind::Mutable => loan.index,
                        _ => None,
                    };
                    let mut candidates = many
                        .iter()
                        .filter(|&&(index, _, node)| own.map_or(node == p.node, |q| q == index));
                    let first = candidates.next();
                    if candidates.next().is_none() {
                        first.map(|&(i, s, _)| (i, s))
                    } else {
                        None
                    }
                }
            };
            p.execution.receiver_step = interval;
        }
    }
}

// The viewer joins a call with its dot, dot first. For a nested call
// the dot carries the reservation and arguments. With a result used
// by another method, it carries the reservation and activation. The
// icon at its centre carries the remaining effects.
pub(in super::super) fn arrange(nodes: &[roxmltree::Node<'_, '_>], out: &mut [Proven]) {
    local_intervals(out);
    let mut groups = BTreeMap::new();
    for p in out.iter() {
        if p.execution.receiver_step.is_some()
            && (matches!(p.fact, Fact::Reserve { .. }) || p.execution.before_local_end)
        {
            let Some(key) = centre(nodes[p.node]) else {
                continue;
            };
            groups.entry(key).or_insert_with(Vec::new);
        }
    }
    if groups.is_empty() {
        return;
    }
    for (i, p) in out.iter().enumerate() {
        if let Some(group) = centre(nodes[p.node]).and_then(|key| groups.get_mut(&key)) {
            group.push(i);
        }
    }
    for indices in groups.values() {
        let mut prefix = Vec::new();
        let mut selected = indices.clone();
        if let Some(&r) = indices
            .iter()
            .find(|&&i| matches!(out[i].fact, Fact::Reserve { .. }))
        {
            let dot = out[r].node;
            // Earlier reads can have ended on other arms of a
            // let-chain. They stay in their original places before
            // the later reservation on the successful path.
            selected.retain(|&i| {
                if i < r
                    && out[i].node == dot
                    && out[i].execution.receiver_step.is_none()
                    && matches!(out[i].fact, Fact::Borrow { .. } | Fact::End { .. })
                {
                    prefix.push(i);
                    return false;
                }
                true
            });
        }
        let Some((sequence, dot, call, split)) = sequence(nodes, out, &selected) else {
            continue;
        };
        let split = split + prefix.len();
        let mut order = prefix;
        order.extend(sequence);
        // Permute only this group's slots. IDs outside this
        // physical hover stay fixed.
        reorder(out, indices, &order);
        for (j, &target) in indices.iter().enumerate() {
            out[target].placed(if j < split { dot } else { call });
        }
    }
}

fn reorder(out: &mut [Proven], indices: &[usize], order: &[usize]) {
    let mut current = indices.to_vec();
    for (j, &target) in indices.iter().enumerate() {
        let old = current.iter().position(|&k| k == order[j]).unwrap();
        out.swap(target, indices[old]);
        current.swap(j, old);
    }
}

fn same_row(dot: roxmltree::Node<'_, '_>, call: roxmltree::Node<'_, '_>) -> bool {
    dot.parent() == call.parent()
        && ["data-rv-var", "data-rv-line"]
            .iter()
            .all(|&a| dot.attribute(a).is_some() && dot.attribute(a) == call.attribute(a))
}

// The call on an indexed write sits 12 units beside a drop notch.
// Keep its loan in execution order on both targets. A nearby glyph
// alone is insufficient: before_dot also proves the corresponding
// issue and release, with their own witnesses in the same MIR body.
fn offset_index_pair(dot: roxmltree::Node<'_, '_>, icon: roxmltree::Node<'_, '_>) -> Option<()> {
    if !dot.has_tag_name("g") || !icon.has_tag_name("use") || !same_row(dot, icon)
        || dot.attribute("data-rv-leg") != icon.attribute("data-rv-leg")
        || dot.attribute("data-rv-loan")? != icon.attribute("data-rv-loan")?
    {
        return None;
    }
    dot.attribute("data-rv-loan")?.parse::<usize>().ok()?;
    let (owner, x, y) = centre(dot)?;
    let (hash, left, top) = centre(icon)?;
    (owner == hash && top == y && x.parse::<i64>().ok()?.checked_add(12)? == left.parse::<i64>().ok()?)
        .then_some(())
}

/// The dot and the call retain their own proof ranges. For a shared
/// pointer, identify the dot proof *before* which the call should be
/// read. A preceding store must remain before the borrow, and a later
/// use or end must not move ahead of it.
pub(in super::super) fn shared_calls(
    nodes: &[roxmltree::Node<'_, '_>],
    out: &mut [Proven],
    first: usize,
) {
    let mut groups = BTreeMap::new();
    for p in &out[first..] {
        if joint::trigger(p) || p.execution.before_local_end && nodes[p.node].has_tag_name("use")
            || (p.execution.after_issue.is_some() || !p.execution.write_steps.is_empty()
                || indexed_return(p).is_some() || deref_receipt(p))
                && receiver(nodes[p.node]).is_some()
        {
            if let Some(key) = centre(nodes[p.node]) {
                groups.entry(key).or_insert_with(Vec::new);
            }
        }
    }
    if groups.is_empty() {
        return;
    }
    for (i, p) in out.iter().enumerate().skip(first) {
        if let Some(group) = centre(nodes[p.node]).and_then(|key| groups.get_mut(&key)) {
            group.push(i);
        }
    }
    for group in groups.values() {
        let (mut calls, dots): (Vec<_>, Vec<_>) = group
            .iter()
            .copied()
            .partition(|&i| nodes[out[i].node].has_tag_name("use"));
        if let Some(&first_dot) = dots.first().filter(|_| calls.is_empty()) {
            let dot = nodes[out[first_dot].node];
            if dot.has_tag_name("g") && receiver(dot).is_some() {
                calls.extend((first..out.len()).filter(|&i|
                    offset_index_pair(dot, nodes[out[i].node]).is_some()));
            }
        }
        if joint::combine(nodes, out, &calls, &dots).is_some() {
            continue;
        }
        if let Some(at) = before_dot(nodes, out, &calls, &dots) {
            out[calls[0]].execution.before_dot = Some(at);
        }
    }
}

fn indexed_return(p: &Proven) -> Option<Location> {
    let Fact::Handoff { delivery } = p.fact() else { return None };
    let Some(Parcel::ReturnBorrow { via, .. }) = &delivery.parcel else { return None };
    // The verifier followed these reborrows through only temporary
    // references, back to the specific overloaded operator.
    p.execution.operator_place.as_ref()?;
    via.last().copied()
}

// A reference going to the caller has no ordinary local release.
// Place its receiver before the direct-use boundary at that very
// Ref and the returned reference after its own producing operation.
fn return_plan(out: &[Proven], calls: &[usize], dots: &[usize]) -> Option<String> {
    let (&first, rest) = calls.split_first()?;
    let (&boundary, later) = dots.split_first()?;
    let (&receipt, results) = later.split_last()?;
    let producer = indexed_return(&out[receipt])?;
    let p = &out[first];
    if calls.iter().chain(dots).any(|&i|
        out[i].execution.phrase.is_some() || out[i].arm != p.arm || out[i].cue != p.cue)
    {
        return None;
    }
    let Fact::Borrow { loan, to: Some(Destination::Call { argument: 1, .. }), .. } = p.fact()
        else { return None };
    let Fact::CallerBoundary { holder, boundary: Boundary::Direct, .. } = out[boundary].fact()
        else { return None };
    let [start, call] = p.route() else { return None };
    if p.domain.witness != MarkWitness::Point(Cut::At(*start))
        || !matches!(out[boundary].domain.witness, MarkWitness::Edge(a, _) if a == *start)
        || holder.id.local != loan.source.id.local || loan.index.is_none()
    {
        return None;
    }
    match (rest, results) {
        ([], []) if *call == producer => Some(boundary.to_string()),
        ([relay], [result]) if matches!(out[*relay].fact(),
                Fact::Relay { mode: RelayMode::Reborrow { .. }, argument: 1, .. })
            && matches!(out[*relay].route(), [a, b, _, z]
                if a == start && b == call && *z == producer)
            && matches!(out[*result].fact(), Fact::Result { via: ResultPath::Scratch, .. })
            && matches!(out[*result].domain.witness, MarkWitness::Edge(a, _) if a == producer)
            => Some(format!("{boundary} {result}")),
        _ => None,
    }
}

fn deref_receipt(p: &Proven) -> bool {
    matches!(p.fact, Fact::Result {
        via: ResultPath::Deref { produced: Some(_), receiver: Some(_), .. }, ..
    })
}

// The receiver of Deref can itself be the result of indexing.
// When the call glyph and the result occupy the same centre, put
// each input before its own normal result. A direct-use boundary
// at the first receiver issue separates the two calls.
fn indexed_deref_plan(out: &[Proven], calls: &[usize], dots: &[usize]) -> Option<String> {
    let &[first, relay] = calls else { return None };
    let (&result, earlier) = dots.split_last()?;
    let p = &out[first];
    let q = &out[relay];
    let r = &out[result];
    let Fact::Borrow { loan, to: Some(Destination::Call { argument: 1, .. }), .. } = p.fact()
        else { return None };
    let Fact::Relay { mode: RelayMode::Reborrow { source, .. }, argument: 1, .. } = q.fact()
        else { return None };
    let Fact::Result { via: ResultPath::Deref { produced: Some(origin), receiver: Some(place), .. }, .. } = r.fact()
        else { return None };
    let Some(Written::Index(item)) = &q.execution.written else { return None };
    let [start, index] = p.route() else { return None };
    let [a, b, path @ ..] = q.route() else { return None };
    if start != a || index != b || source != &loan.source || path != r.route()
        || p.domain.witness != MarkWitness::Point(Cut::At(*start))
        || !matches!(q.domain.witness, MarkWitness::Edge(at, _) if at == *index)
        || !matches!(r.domain.witness, MarkWitness::Edge(at, _) if Some(&at) == path.last())
        || origin.producer != format!("{index:?}") || origin.through.as_ref() != Some(source)
        || place.name != *item || !matches!(&p.execution.written, Some(Written::Index(s)) if s == item)
        || calls.iter().chain(dots).any(|&i| out[i].arm != p.arm || out[i].cue != p.cue
            || out[i].execution.phrase.is_some())
    {
        return None;
    }
    let at = match earlier {
        [] => result,
        [i] if matches!(out[*i].fact(), Fact::CallerBoundary { holder, boundary: Boundary::Direct, .. }
                    if holder.id.local == loan.source.id.local)
            && matches!(out[*i].domain.witness, MarkWitness::Edge(at, _) if at == *start) => *i,
        _ => return None,
    };
    Some(format!("{at} {result}"))
}

fn before_dot(
    nodes: &[roxmltree::Node<'_, '_>],
    out: &[Proven],
    calls: &[usize],
    dots: &[usize],
) -> Option<String> {
    let call = &out[*calls.first()?];
    let dot = &out[*dots.first()?];
    // The last clauses can describe the body of an inline closure.
    // Leave that entire group in place. No comparison of execution
    // order or loan indices across MIR bodies is valid.
    let mut stop = dots.len();
    while stop > 0 && out[dots[stop - 1]].capture.as_ref().is_some_and(|c|
        c.outer == call.domain.body.def_index() && out[dots[stop - 1]].node == dot.node)
    {
        stop -= 1;
    }
    let dots = &dots[..stop];
    if !same_row(nodes[dot.node], nodes[call.node])
        || dots.iter().any(|&i| out[i].node != dot.node)
        || calls.iter().any(|&i| out[i].node != call.node)
        || calls.iter().chain(dots).any(|&i| {
            let p = &out[i];
            p.domain.body != call.domain.body || p.capture.is_some() || p.execution.poll.is_some()
        })
    {
        return None;
    }
    // A single glyph can hold several calls. Match every issue to
    // its own normal release, including repeated calls with the same
    // words. A later issue precedes the earlier release only when
    // their intervals actually overlap on the same MIR run.
    let same_path = |a: &Proven, b: &Proven| a.arm == b.arm && a.cue == b.cue;
    if let Some(mut plan) = return_plan(out, calls, dots)
        .or_else(|| indexed_deref_plan(out, calls, dots))
        .or_else(|| joint::movement(out, calls, dots))
        .or_else(|| joint::method_moves(nodes, out, calls, dots))
    {
        checked_call_plan(nodes, dot, call, &mut plan)?;
        return Some(plan);
    }
    let mut issues = Vec::new();
    let mut ends = Vec::new();
    for (j, &i) in calls.iter().enumerate() {
        let p = &out[i];
        if !same_path(call, p) {
            return None;
        }
        match &p.fact {
            Fact::Borrow { loan, .. } => {
                let MarkWitness::Point(Cut::At(at)) = p.domain.witness else { return None };
                let mut matches = dots.iter().enumerate().filter(|&(_, &n)| {
                    matches!(&out[n].fact, Fact::End { loan: q, .. } if loan == q)
                });
                let (k, &end) = matches.next()?;
                if !p.execution.before_local_end && out[end].execution.after_issue != Some(at) {
                    return None;
                }
                // The borrow and release retain their own paths. An
                // assertion or loop can end between them. For several
                // intervals the common linear visit is required below.
                if matches.next().is_some() {
                    return None;
                }
                issues.push((j, at, p.execution.call_steps));
                ends.push((k, p.execution.call_steps));
            }
            Fact::Relay { .. } | Fact::MacroInput { .. } => {}
            // The method receiver below this index has its own
            // reservation, activation and normal exit. Keep the three
            // parts on the icon with their supplying IndexMut input.
            Fact::Reserve { .. } | Fact::Activate { .. } | Fact::End { .. } => {
                let &(start, _, _) = issues.last()?;
                let pos = ends.last()?.0;
                if j > start + 3 || !method_interval(out, &calls[start..], &out[dots[pos]]) {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let mut order = Vec::new();
    // An Rc dereference can occupy the icon on the dot for a
    // RefCell write. Its result is reborrowed to obtain this guard.
    // The original borrow is already on the dot.
    if calls.len() == 1 && issues.is_empty() {
        let &[start, store, end, ..] = dots else { return None };
        let Fact::Borrow { loan, to: Some(Destination::Call { at, .. }), .. } = &out[start].fact
            else { return None };
        let Fact::IndirectWrite { via: WriteRoute::Guard(guard), .. } = &out[store].fact
            else { return None };
        if !input_of_relay(&out[start], call)
            || guard.issue != loan.issue || guard.deref.as_ref() != Some(at)
            || !matches!(&out[end].fact, Fact::End { loan: q, .. } if q == loan)
        {
            return None;
        }
        order.push(store);
    }
    let mut latest = None;
    for &(j, issue, steps) in &issues {
        let mut position = if issues.len() == 1 {
            ends[0].0
        } else {
            let (base, start, _) = steps?;
            if latest.is_some_and(|n| n >= start) {
                return None;
            }
            latest = Some(start);
            let mut cut = None;
            for &(k, span) in &ends {
                let (origin, _, release) = span?;
                if origin != base {
                    return None;
                }
                if release >= start {
                    cut = Some(cut.map_or(k, |pos: usize| pos.min(k)));
                }
            }
            cut?
        };
        // A write through this loan is part of the interval too.
        // Leave any preceding RHS preparation ahead of the call.
        if position > 0 {
            let previous = &out[dots[position - 1]];
            if previous.execution.write_steps.get(&issue).is_some_and(|&n| n < 0) {
                position -= 1;
            }
        }
        // The result of borrowing the receiver is already in use
        // before its release. Both the call's normal return and
        // a copy through the returned reference can be on the dot.
        if calls.len() == 1 {
            let release = &out[dots[ends[0].0]];
            while position > 0 && during_borrow(call, &out[dots[position - 1]], release) {
                position -= 1;
            }
        }
        // A direct last use at this issue is part of reading the
        // receiver. Keep the whole introduction together. Earlier
        // parameter/store receipts and other arms stay where they are.
        if position > 0 {
            let previous = &out[dots[position - 1]];
            if same_path(previous, call)
                && issues.iter().any(|&(_, at, _)| {
                    (matches!(previous.fact, Fact::LastUse { .. })
                        && previous.domain.witness == MarkWitness::Point(Cut::At(at)))
                        || (previous.last_read == Some(at) && matches!(previous.fact,
                            Fact::CallerBoundary { boundary: Boundary::Reborrow { .. }, .. }))
                })
            {
                position -= 1;
            }
        }
        let target = dots[position];
        if position > 0 && out[target].execution.phrase.is_some() {
            return None;
        }
        if let Some(last) = order.last().copied() {
            // Coerced starts a sentence. Its AsParameter fragment and
            // the rest of that call stay with it before the release.
            if last > target || last != target && !matches!(
                out[calls[j]].execution.phrase,
                None | Some(templates::Phrase::Coerced { .. })
            ) {
                return None;
            }
            order.resize(j, last);
        } else {
            order.resize(j, target);
        }
        order.push(target);
    }
    let last = *order.last()?;
    order.resize(calls.len(), last);
    // Indexing a vector of references can end the outer loan just
    // after the inner reborrow. Only the first receiver is a direct
    // use of the parameter. Keep the later reborrow between that
    // use and the end on the outgoing edge of the reborrow itself.
    if let ([first, relay], [(0, at, _)], [(k, _)]) = (calls, &issues[..], &ends[..]) {
        let p = &out[*first];
        let q = &out[*relay];
        let end = &out[dots[*k]];
        if *k > 0 && last == dots[*k - 1]
            && matches!(out[last].fact, Fact::LastUse { .. })
            && out[last].domain.witness == MarkWitness::Point(Cut::At(*at))
            && matches!(p.execution.written, Some(Written::Index(_)))
            && matches!(q.execution.written, Some(Written::Dereference(_)))
            && matches!(q.fact, Fact::Relay { argument: 1, mode: RelayMode::Reborrow { .. }, .. })
            && matches!((p.route(), q.route(), &end.domain.witness),
                ([start, call], [a, b, issue, _], MarkWitness::Edge(cut, _))
                if start == at && start == a && call == b && issue == cut)
            && q.execution.phrase.is_none() && end.execution.phrase.is_none()
            && same_path(p, end)
        {
            order[1] = dots[*k];
        }
    }
    let mut plan = order.iter().map(usize::to_string).collect::<Vec<_>>().join(" ");
    // A method's owned output is passed on *after* that method
    // returns. The two proofs on the call may therefore straddle
    // the end on the dot. Anchor the final action on its far side.
    if let Some(end) = result_after_return(out, calls, dots, &ends) {
        plan = format!("{} a{end}", order[0]);
    }
    // A physical dot can have an additional end in its approved words
    // even when layout kept only its issuing effect, or carry just one
    // of two ends. Bind the exact set to this plan. Losing an effect
    // after serialization must invalidate it in the viewer.
    checked_call_plan(nodes, dot, call, &mut plan)?;
    Some(plan)
}

// A bare reservation on the dot or an unrelated end is not part
// of the index input. Require this exact projected receiver, its
// method, and identical normal release edges for the two loans.
fn method_interval(out: &[Proven], ids: &[usize], outer_end: &Proven) -> bool {
    let &[i, r, a, e, ..] = ids else { return false };
    let (p, reserve, active, end) = (&out[i], &out[r], &out[a], &out[e]);
    let Fact::Borrow { loan: first, to: Some(Destination::Call { argument: 1, .. }), .. } = p.fact()
        else { return false };
    let Fact::Reserve { loan, aggregate: None, slice_coercion: false } = reserve.fact()
        else { return false };
    let Fact::Activate { loan: later, method: Some(m), site: ActivationSite::Call } = active.fact()
        else { return false };
    let Fact::End { loan: last, returning: Some(CallEnd::Named(method)), .. } = end.fact()
        else { return false };
    let &[issue, index, start, call] = active.route() else { return false };
    matches!(p.execution.written, Some(Written::Index(_)))
        && first.kind == LoanKind::Mutable && loan.kind == LoanKind::Mutable
        && first.index.is_some() && loan.index.is_some() && loan.index != first.index
        && loan == later && loan == last && &m.method == method
        && p.route() == [issue, index] && reserve.route() == [issue, index, start]
        && active.route() == end.route()
        && reserve.domain.witness == MarkWitness::Point(Cut::At(start))
        && matches!(active.domain.witness, MarkWitness::Edge(at, _) if at == call)
        && active.domain.witness == end.domain.witness
        && end.domain.witness == outer_end.domain.witness
}

fn checked_call_plan(
    nodes: &[roxmltree::Node<'_, '_>],
    dot: &Proven,
    call: &Proven,
    plan: &mut String,
) -> Option<()> {
    let effects = nodes[dot.node].attribute("data-rv-effect").unwrap_or_default();
    for index in nodes[call.node].attribute("data-rv-loan").unwrap_or_default().split_whitespace() {
        index.parse::<usize>().ok()?;
        let token = format!("/loan{index}");
        if !effects.split_whitespace().any(|e| e.starts_with("BorrowEnd@") && e.ends_with(&token)) {
            plan.push_str(" -");
            plan.push_str(index);
        }
    }
    // Accesses to distinct fields can share the icon on the parent
    // column. In this layout no single from-site identifies the icon.
    // Bind the absence to the already checked loan and its body.
    if !nodes[call.node].has_attribute("data-rv-from-site") {
        let body = call.domain.body.def_index();
        let prefix = format!("k=arrow;b={body};");
        let mut arrows = nodes[call.node].attribute("data-rv-mark")?.split_whitespace();
        if !arrows.next()?.starts_with(&prefix) || !arrows.all(|a| a.starts_with(&prefix)) {
            return None;
        }
        plan.push_str(&format!(" @{body}"));
    } else if let Some(sites) = nodes[call.node].attribute("data-rv-from-site") {
        let on_dot = nodes[dot.node].attribute("data-rv-site")?;
        let shares = |s: &str| on_dot.split_whitespace().any(|v| v == s);
        if !sites.split_whitespace().all(shares) {
            // A lowered index can point to both the input and its
            // projection. Bind the full set, including the other site.
            let owner = format!("{}:", call.domain.body.def_index());
            if !sites.split_whitespace().any(shares)
                || !sites.split_whitespace().all(|s| s.starts_with(&owner))
            {
                return None;
            }
            for s in sites.split_whitespace() {
                plan.push_str(" +");
                plan.push_str(s);
            }
        }
    }
    Some(())
}

// A multiline method call can have a separate dot and icon for
// evaluating an argument. Only reorder the input's own interval.
// Its release is on the normal edge of the inner call, strictly
// between the outer reservation and activation.
fn input_row(
    nodes: &[roxmltree::Node<'_, '_>],
    out: &[Proven],
    indices: &[usize],
) -> Option<(Vec<usize>, usize, usize, usize)> {
    let &start = indices
        .iter()
        .find(|&&i| out[i].execution.before_local_end)?;
    let issue = &out[start];
    let Fact::Borrow { loan, .. } = &issue.fact else {
        return None;
    };
    let (receiver, at) = issue.execution.receiver_step?;
    let &stop = indices
        .iter()
        .find(|&&i| matches!(&out[i].fact,Fact::End { loan:q,.. } if q == loan))?;
    let end = &out[stop];
    let (owner, released) = end.execution.receiver_step?;
    let (dot, call) = (end.node, issue.node);
    if loan.kind != LoanKind::Shared
        || loan.index.is_none()
        || owner != receiver
        || at == 0
        || at >= released
        || !matches!(end.domain.witness, MarkWitness::Edge(..))
        || !nodes[dot].has_tag_name("circle")
        || !nodes[call].has_tag_name("use")
        || !same_row(nodes[dot], nodes[call])
        || !out.iter().any(|p| {
            p.domain.body == issue.domain.body
                && matches!(&p.fact, Fact::Activate { loan:q,.. }
                if q.index == Some(receiver) && q.source.id == loan.source.id)
                && matches!(p.execution.receiver_step,Some((r,s)) if r == receiver && released < s)
        })
    {
        return None;
    }
    let mut order = vec![start];
    let mut relay = None;
    for &i in indices {
        let p = &out[i];
        if p.domain.body != issue.domain.body
            || p.arm != issue.arm
            || p.cue != issue.cue
            || p.capture.is_some()
            || p.execution.phrase.is_some()
            || p.execution.poll.is_some()
            || p.both.is_some()
        {
            return None;
        }
        if i == start || i == stop {
            continue;
        }
        match p.fact {
            Fact::LastUse { .. }
                if p.node == dot
                    && p.domain.witness == issue.domain.witness
                    && order.len() == 1 =>
            {
                order.push(i)
            }
            Fact::Relay { .. }
                if p.node == call && p.domain.witness == end.domain.witness && relay.is_none() =>
            {
                relay = Some(i)
            }
            _ => return None,
        }
    }
    let split = order.len();
    order.push(stop);
    order.extend(relay);
    Some((order, dot, call, split))
}

fn sequence(
    nodes: &[roxmltree::Node<'_, '_>],
    out: &[Proven],
    indices: &[usize],
) -> Option<(Vec<usize>, usize, usize, usize)> {
    let mut reserves = indices
        .iter()
        .map(|&i| &out[i])
        .filter(|p| matches!(p.fact, Fact::Reserve { .. }));
    let Some(reserve) = reserves.next() else {
        return input_row(nodes, out, indices);
    };
    let Fact::Reserve { loan, .. } = &reserve.fact else {
        return None;
    };
    let dot = reserve.node;
    if reserves.next().is_some() || !nodes[dot].has_tag_name("circle") || loan.index.is_none() {
        return None;
    }
    let call = indices
        .iter()
        .map(|&i| out[i].node)
        .find(|&n| nodes[n].has_tag_name("use"))
        .unwrap_or(dot);
    if !same_row(nodes[dot], nodes[call]) {
        return None;
    }
    let borrowed = indices
        .iter()
        .any(|&i| matches!(out[i].fact, Fact::Borrow { .. }));
    for &i in indices {
        let p = &out[i];
        if (p.node != dot && p.node != call)
            || p.domain.body != reserve.domain.body
            || p.arm != reserve.arm
            || p.cue != reserve.cue
            || p.capture.is_some()
            || p.execution.phrase.is_some()
            || p.execution.poll.is_some()
            || p.both.is_some()
            || Some(p.execution.receiver_step?.0) != loan.index
        {
            return None;
        }
    }
    if !borrowed {
        return direct(out, indices, dot, call, loan);
    }
    if dot == call {
        return None;
    }
    let mut steps = Vec::new();
    // The step orders distinct instructions. Break ties by the
    // effects of that instruction, such as a handoff on a store
    // and release of the replaced value on the outgoing edge.
    let mut inputs = BTreeMap::new();
    let mut releases = BTreeMap::new();
    let mut active = None;
    let mut released = None;
    let mut saved = false;
    let mut limit = None;
    let mut replacement = None;
    let mut transfer = None;
    for &i in indices {
        let p = &out[i];
        let (_, step) = p.execution.receiver_step?;
        let rank = match &p.fact {
            Fact::Reserve { .. } => 0,
            Fact::Borrow { loan: input, .. }
                if input.kind == LoanKind::Shared && input.source.id == loan.source.id && p.node == call =>
            {
                if inputs.insert(input.index?, (input, step)).is_some() {
                    return None;
                }
                1
            }
            Fact::DirectLimit { holder, .. }
                if step == 0
                    && p.domain.witness == reserve.domain.witness
                    && limit.replace(holder).is_none() =>
            {
                2
            }
            Fact::LastUse { .. } => 2,
            Fact::Activate {
                loan: owner, site, ..
            } if owner == loan => {
                saved = matches!(site, ActivationSite::Saved | ActivationSite::SavedArgument(_));
                if active.replace((step, i)).is_some() {
                    return None;
                }
                3
            }
            Fact::End { loan: q, link, .. } if q == loan => {
                if let Some(
                    EndLink::Tracked {
                        replacement: Some(dest),
                        conditional: false,
                        ..
                    }
                    | EndLink::Repointed { base: dest },
                ) = link
                {
                    replacement = Some((dest, step));
                }
                if released.replace((step, i)).is_some() {
                    return None;
                }
                4
            }
            Fact::End { loan: q, .. } if q.kind == LoanKind::Shared => {
                if releases.insert(q.index?, (q, step)).is_some() {
                    return None;
                }
                4
            }
            Fact::Store { dest, .. } => {
                if transfer.replace((dest, step)).is_some() {
                    return None;
                }
                1
            }
            Fact::Handoff { delivery } => {
                let Recipient::Binding { dest, .. } = &delivery.destination else {
                    return None;
                };
                if !indices.iter().any(|&k| {
                    matches!(&out[k].fact, Fact::Store{dest:other,..} if dest == other)
                        && out[k].domain.witness == p.domain.witness
                }) {
                    return None;
                }
                2
            }
            Fact::Relay { .. } | Fact::MacroInput { .. } => 5,
            _ => return None,
        };
        steps.push((step, rank, i));
    }
    let (when, activate) = active?;
    if inputs.is_empty() || inputs.len() != releases.len() {
        return None;
    }
    for (index, (input, start)) in inputs {
        let &(end, stop) = releases.get(&index)?;
        if input != end
            || start == 0
            || start > stop
            || stop >= when
            || replacement.is_some_and(|(_, n)| n >= start)
        {
            return None;
        }
    }
    steps.sort_unstable();
    let mut order: Vec<_> = steps.iter().map(|&(_, _, i)| i).collect();
    let pos = if saved {
        // Replacing the original holder kills tracking through it.
        // It does not release the reference saved for the outer call.
        let (dest, step) = transfer?;
        if replacement != Some((dest, step)) || released?.0 != step || order.last() != Some(&activate) {
            return None;
        }
        if let Some(holder) = limit {
            // Keep the active use alongside the original reference
            // limit. The call names the other operand of that use.
            let callee = match &out[activate].fact {
                Fact::Activate {
                    method: Some(m),
                    site: ActivationSite::Saved,
                    ..
                } => &m.method,
                Fact::Activate {
                    site: ActivationSite::SavedArgument(p),
                    ..
                } => &p.callee,
                _ => return None,
            };
            if dest != holder
                || !matches!(&out[order[order.len()-2]].fact,
                Fact::Relay{mode:RelayMode::Method{source,..},receiver,..}
                if receiver==callee && source.id==loan.source.id)
            {
                return None;
            }
            let last = order.len() - 1;
            order.swap(last - 1, last);
        }
        order.len() - 1
    } else {
        if limit.is_some()
            || transfer.is_some()
            || replacement.is_some()
            || order[order.len() - 2..] != [activate, released?.1]
        {
            return None;
        }
        order.len() - 2
    };
    Some((order, dot, call, pos))
}

/// A reservation, activation and final release on one dot. A
/// returned reference can also have a chain of users on the call
/// at its centre. Each use has its own return-edge proof. Match the
/// first callee and the receiver place to the very same activation.
fn direct(
    out: &[Proven],
    indices: &[usize],
    dot: usize,
    call: usize,
    loan: &Loan,
) -> Option<(Vec<usize>, usize, usize, usize)> {
    let mut steps = vec![];
    let mut method = None;
    let mut active = None;
    let mut released = None;
    for &i in indices {
        let p = &out[i];
        let (_, step) = p.execution.receiver_step?;
        let rank = match &p.fact {
            Fact::Reserve { .. } if step == 0 => 0,
            Fact::LastUse { .. } | Fact::Handoff { .. } if step == 0 => 1,
            Fact::Activate {
                loan: q,
                method: callee,
                site: ActivationSite::Call | ActivationSite::Direct | ActivationSite::Aggregate,
            } if q == loan && active.replace(step).is_none() => {
                method = callee.as_ref().map(|m| m.method.as_str());
                2
            }
            Fact::Relay { .. } if p.node == call && dot != call => 3,
            Fact::End {
                loan: q,
                possible: None,
                ..
            } if q == loan && released.replace(step).is_none() => 4,
            Fact::RegionEnd { .. } if dot == call => 5,
            _ => return None,
        };
        if rank != 3 && p.node != dot {
            return None;
        }
        steps.push((step, rank, i));
    }
    let when = active?;
    let end = released?;
    if when == 0 || when > end {
        return None;
    }
    steps.sort_unstable();
    let mut pos = indices.len();
    if call != dot {
        pos = steps.iter().position(|&(_, rank, _)| rank == 3)?;
        let mut next = method?;
        let mut last = when;
        for (offset, &(step, rank, i)) in steps[pos..steps.len() - 1].iter().enumerate() {
            let Fact::Relay {
                mode,
                callee,
                receiver,
                ..
            } = &out[i].fact
            else {
                return None;
            };
            if rank != 3
                || !matches!(out[i].domain.witness, MarkWitness::Edge(..))
                || callee != next
                || step >= end
            {
                return None;
            }
            match mode {
                RelayMode::Method { source, .. } | RelayMode::Reborrow { source, .. }
                    if offset == 0 && step == when && source.id == loan.source.id => {}
                RelayMode::Lent { .. } if offset > 0 && step > last => {}
                _ => return None,
            }
            next = receiver;
            last = step;
        }
        if when >= end || steps.last()?.1 != 4 || pos >= steps.len() - 1 {
            return None;
        }
    }
    Some((steps.into_iter().map(|(_, _, i)| i).collect(), dot, call, pos))
}

fn during_borrow(input: &Proven, effect: &Proven, release: &Proven) -> bool {
    let (Some((start, a, false)), Some((run, b, edge)), Some((end, c, true))) =
        (input.execution.visit, effect.execution.visit, release.execution.visit)
    else { return false };
    if input.domain.body != effect.domain.body || input.domain.body != release.domain.body
        || start != run || start != end || a >= b || b > c || effect.execution.phrase.is_some()
    {
        return false;
    }
    match &effect.fact {
        Fact::Result { via: ResultPath::Portion { mode: Extraction::Copy, .. }, .. } => !edge,
        Fact::Result { via: ResultPath::Scratch, .. } => {
            let MarkWitness::Edge(call, _) = effect.domain.witness else { return false };
            edge && input.route().last() == Some(&call)
                && matches!(&input.fact, Fact::Borrow { to: Some(Destination::Call { at, .. }), .. }
                    if *at == format!("{call:?}"))
        }
        _ => false,
    }
}

// This is the normal return of the producer itself. Contrast a
// reborrow or argument loan released by the *receiving* function.
fn result_after_return(out: &[Proven], calls: &[usize], dots: &[usize], ends: &[(usize, Option<(usize, usize, usize)>)]) -> Option<usize> {
    let (&[borrow, pass], &[(k, _)]) = (calls, ends) else { return None };
    let (input, relay, release) = (&out[borrow], &out[pass], &out[dots[k]]);
    let Fact::Relay { mode: RelayMode::Method { source, how: Pass::Move }, .. } = &relay.fact
        else { return None };
    let Fact::Borrow { loan, .. } = &input.fact else { return None };
    let MarkWitness::Edge(call, next) = release.domain.witness else { return None };
    let consumer = *relay.route().last()?;
    if !input_of_relay(input, relay)
        || source.id != loan.source.id
        || relay.domain.witness != release.domain.witness
        || relay.route().first().copied() != instruction(input)
        || !relay.route().contains(&call)
        || consumer == call
        || [input, relay, release].iter().any(|p| p.execution.phrase.is_some())
    {
        return None;
    }
    // Do not leap over an unrelated action or another invocation.
    // Besides the release, the same arrow can close the original
    // holder or take its value for a second argument.
    for &i in &dots[k + 1..] {
        let p = &out[i];
        if p.execution.phrase.is_some() {
            return None;
        }
        match (&p.fact, &p.domain.witness) {
            (Fact::CallerBoundary { .. }, edge) if edge == &release.domain.witness => {}
            (Fact::Consumed { source: value, .. } | Fact::CopyBehavior { subject: value, .. },
                MarkWitness::Point(Cut::At(stmt)))
                if value.id == source.id && stmt.block == next.block && next.block == consumer.block
                    && next.statement_index <= stmt.statement_index && stmt.statement_index < consumer.statement_index => {}
            _ => return None,
        }
    }
    dots.last().copied()
}

/// A nested call can lend the same place to several inputs on one
/// mark. Its result is forwarded only after the call returns. The
/// receipt for that transfer can have been requested with input one.
/// Move a later request ahead of it only for this exact terminator.
fn input_of_relay(input: &Proven, result: &Proven) -> bool {
    let Fact::Relay { callee, .. } = &result.fact else {
        return false;
    };
    let Fact::Borrow {
        to: Some(Destination::Call { at, callee: invoked, .. }),
        ..
    } = &input.fact
    else {
        return false;
    };
    let (MarkWitness::Point(Cut::At(issue)), MarkWitness::Edge(call, _)) =
        (&input.domain.witness, &result.domain.witness)
    else {
        return false;
    };
    issue.block == call.block
        && issue.statement_index < call.statement_index
        && *at == format!("{call:?}")
        && invoked == callee
        && input.arm == result.arm
        && input.cue == result.cue
}

/// Effects on the same mark can describe both the operand of a
/// branch and the possible outcomes. Keep the exact operand read
/// separate from this set of strictly later occurrences.
pub(super) struct OperandVisit {
    read: Option<Location>,
    earlier: BTreeSet<Location>,
    later: BTreeSet<Location>,
    string: bool,
    paired: bool,
}

impl Proven {
    pub(in super::super) fn string_coercion(&self) -> bool {
        self.execution
            .operand
            .as_ref()
            .is_some_and(|v| v.string && v.paired)
    }
}

fn instruction(p: &Proven) -> Option<Location> {
    match p.domain.witness {
        MarkWitness::Point(Cut::At(a)) | MarkWitness::Edge(a, _) => Some(a),
        _ => None,
    }
}

impl Compiler<'_, '_> {
    fn operand_visit(&self, p: &Proven, proofs: &[Proven]) -> Option<OperandVisit> {
        let (read, send) = match &p.fact {
            Fact::Handoff { delivery: d }
                if matches!(d.destination, Recipient::Argument { slot: 0, .. })
                    && matches!(d.origin, ItemOrigin::Binding { .. }) =>
            {
                let [at] = d.definitions[..] else { return None };
                let TerminatorKind::Call { func, args, .. } = self.term(d.read)? else {
                    return None;
                };
                let [arg] = &args[..] else { return None };
                if instruction(p) != Some(d.read)
                    || !self
                        .tcx
                        .is_lang_item(func.const_fn_def()?.0, rustc_hir::LangItem::TryTraitBranch)
                    || d.input.as_ref()? != &PlaceId::new(self.tcx, arg.node.place()?)
                    || self.run(at, d.read)? == 0
                {
                    return None;
                }
                (Some(at), d.read)
            }
            Fact::Relay {
                mode: RelayMode::Lent { deref: true, .. },
                ..
            } if p.execution.adjustment.is_some() => (None, p.delivery()?),
            _ => return None,
        };
        let start = instruction(p)?;
        let mut earlier = BTreeSet::new();
        let mut later = BTreeSet::new();
        for other in proofs {
            if read.is_none() && matches!(other.fact, Fact::Consumed { .. }) {
                let Some(at) = instruction(other) else {
                    continue;
                };
                if at != start
                    && at.dominates(start, self.mir.basic_blocks.dominators())
                    && self.prefix(at, start)
                {
                    earlier.insert(at);
                }
            }
            if read.is_none()
                && !matches!(
                    other.fact,
                    Fact::Drop {
                        temporary: true,
                        ..
                    }
                )
            {
                continue;
            }
            let Some(at) = instruction(other) else {
                continue;
            };
            if at != send
                && Some(at) != read
                && !later.contains(&at)
                && send.dominates(at, self.mir.basic_blocks.dominators())
                && self.prefix(send, at)
            {
                later.insert(at);
            }
        }
        // Only the standard String -> str case in adjustment() returns
        // &str. The Vec case returns a reference to a slice [T].
        let string = read.is_none()
            && p.execution.adjustment.as_ref().is_some_and(|a| a.standard)
            && matches!(self.term(start),
                Some(TerminatorKind::Call { destination, .. })
                    if matches!(destination.ty(self.mir, self.tcx).ty.kind(),
                        ty::Ref(_, target, m) if !m.is_mut() && matches!(target.kind(), ty::Str)));
        (!later.is_empty()).then_some(OperandVisit {
            read,
            earlier,
            later,
            string,
            paired: false,
        })
    }

    fn input_visits(&self, out: &mut [Proven]) {
        // Later passes can still combine marks. Only the MIR
        // body is fixed here. Compare visits once the final
        // operands, outcomes and drops share a pointer target.
        for i in 0..out.len() {
            out[i].execution.operand = self.operand_visit(&out[i], out).map(Box::new);
        }
    }
}

/// Keep unrelated occurrences in their existing relative order.
/// A success extraction and a residual return are mutually exclusive.
/// Neither is a premise of the other.
fn place_operands(out: &mut [Proven], ids: &[usize]) {
    let mut order = ids.to_vec();
    for &pivot in ids {
        let p = &out[pivot];
        let Some(visit) = &p.execution.operand else {
            continue;
        };
        if ids.iter().any(|&i| {
            out[i].domain.body != p.domain.body
                || out[i].execution.phrase.is_some()
                || out[i].capture.is_some()
                || out[i].execution.poll.is_some()
        }) {
            continue;
        }
        let later = |&i: &usize| {
            (visit.read.is_some()
                || matches!(
                    out[i].fact,
                    Fact::Drop {
                        temporary: true,
                        ..
                    }
                ))
                && instruction(&out[i]).is_some_and(|at| visit.later.contains(&at))
        };
        let Some(first) = order.iter().position(later) else {
            continue;
        };
        if let Some(read) = visit.read {
            let mut operand = order.iter().copied().filter(|&i| {
                matches!(
                    out[i].fact,
                    Fact::Copy { .. } | Fact::Move { .. } | Fact::Consumed { .. }
                ) && instruction(&out[i]) == Some(read)
                    && out[i].arm == p.arm
                    && out[i].cue == p.cue
            });
            let front = operand.next();
            if operand.next().is_some() {
                continue;
            }
            let start = front
                .and_then(|i| order.iter().position(|&x| i == x))
                .map_or(first, |j| j.min(first));
            let end = order
                .iter()
                .rposition(|&i| Some(i) == front || i == pivot)
                .unwrap();
            if start >= end {
                continue;
            }
            order[start..=end].sort_by_key(|&i| {
                if Some(i) == front {
                    0
                } else if i == pivot {
                    1
                } else {
                    2
                }
            });
        } else {
            // Extraction of a successful value may share this dot
            // with the coercion and the eventual temporary drop.
            let earlier = |i: usize| {
                matches!(out[i].fact, Fact::Consumed { .. })
                    && instruction(&out[i]).is_some_and(|at| visit.earlier.contains(&at))
            };
            let slots = order
                .iter()
                .enumerate()
                .filter_map(|(j, &i)| (i == pivot || earlier(i) || later(&i)).then_some(j))
                .collect::<Vec<_>>();
            let mut effects = slots.iter().map(|&j| order[j]).collect::<Vec<_>>();
            effects.sort_by_key(|&i| {
                if earlier(i) {
                    0
                } else if i == pivot {
                    1
                } else {
                    2
                }
            });
            for (j, effect) in slots.into_iter().zip(effects) {
                order[j] = effect;
            }
            out[pivot].execution.operand.as_mut().unwrap().paired = true;
        }
    }
    if order != ids {
        reorder(out, ids, &order);
    }
}

// Both the autoref of a receiver and a last use can share
// a mark with the introduction of that very reference.
fn holder_used(p: &Proven) -> Option<Local> {
    match &p.fact {
        Fact::Reserve { loan, .. } | Fact::Borrow { loan, .. }
            if loan.source.id.projection.first() == Some(&crate::facts::EndProjection::Deref) =>
        {
            Some(loan.source.id.local)
        }
        Fact::DirectLimit { holder, .. } | Fact::LastUse { holder, .. }
            if holder.id.projection.is_empty() =>
        {
            Some(holder.id.local)
        }
        _ => None,
    }
}

pub(super) struct LastBorrow {
    loan: Loan,
    // An aggregate can be named only after the unique consuming
    // store. Retain that checked loan for its actual End only.
    delivered: Option<(Location, Box<Loan>)>,
    possible_predecessors: BTreeSet<BasicBlock>,
    possible_successors: BTreeSet<BasicBlock>,
}

impl LastBorrow {
    fn closes(&self, end: &Loan, at: Option<Location>) -> bool {
        *end == self.loan
            || self
                .delivered
                .as_ref()
                .is_some_and(|(to, known)| Some(*to) == at && **known == *end)
    }

    // For a chosen edge, check its source when asking whether it
    // can follow the read and its destination when asking whether
    // it can precede the read. Either direction can block a swap.
    fn may_follow(&self, q: &Proven, at: Location) -> bool {
        let other = match q.domain.witness {
            MarkWitness::Point(Cut::At(loc) | Cut::Before(loc)) | MarkWitness::Edge(loc, _) => loc,
            _ => return true,
        };
        self.possible_successors.contains(&other.block)
            || (other.block == at.block && other.statement_index >= at.statement_index)
    }

    fn may_precede(&self, q: &Proven, at: Location) -> bool {
        let other = match q.domain.witness {
            MarkWitness::Point(Cut::At(loc) | Cut::Before(loc)) | MarkWitness::Edge(_, loc) => loc,
            _ => return true,
        };
        self.possible_predecessors.contains(&other.block)
            || (other.block == at.block && other.statement_index <= at.statement_index)
    }
}

pub(super) struct Receipts {
    steps: BTreeMap<Location, std::cmp::Ordering>,
    previous: BTreeSet<Location>,
    incoming: BTreeSet<(Location, Location)>,
}

impl Compiler<'_, '_> {
    // A use of the previous contents can be conditional. Following
    // its own unique normal route can certify a *later* common store
    // even though that store has other predecessors.
    // Return the first intervening definition, or the store itself.
    // Absence of a linear continuation is not evidence for either order.
    fn next_definition(&self, mut q: Location, at: Location, l: Local) -> Option<Location> {
        let mut first = None;
        let mut seen = BTreeSet::new();
        while seen.insert(q) {
            if q == at {
                return Some(first.unwrap_or(at));
            }
            if first.is_none() && self.definitions[&l].contains(&q) {
                first = Some(q);
            }
            q = self
                .next
                .get(&q)?
                .iter()
                .copied()
                .find(|&p| self.real_edge(q, p) && self.normal_step(q, p))?;
        }
        None
    }

    fn receipt_steps(&self, out: &mut [Proven]) {
        use std::cmp::Ordering::*;
        let mut uses = BTreeMap::new();
        let mut related = BTreeMap::new();
        let mut choices = BTreeMap::new();
        let mut releases = BTreeMap::new();
        for p in out.iter() {
            if let Fact::End { loan, .. } = &p.fact {
                releases
                    .entry((loan.index, loan.region, loan.issue.clone()))
                    .or_insert_with(Vec::new)
                    .push(instruction(p));
            }
            if let (Some(l), Some(at)) = (holder_used(p), instruction(p)) {
                uses.entry(l).or_insert_with(BTreeSet::new).insert(at);
                if let (Fact::DirectLimit { limit: ReferenceLimitKind::Branch, .. },
                        MarkWitness::Edge(split, leg)) = (&p.fact, &p.domain.witness) {
                    choices.entry(l).or_insert_with(BTreeSet::new).insert((*split, *leg));
                }
            }
            let place = match &p.fact {
                Fact::Reserve { loan, .. }
                | Fact::Borrow { loan, .. }
                | Fact::Activate { loan, .. }
                | Fact::End { loan, .. } => &loan.source,
                Fact::DirectLimit { holder, .. } | Fact::LastUse { holder, .. } => holder,
                _ => continue,
            };
            if let Some(at) = instruction(p) {
                related
                    .entry(place.id.local)
                    .or_insert_with(BTreeSet::new)
                    .insert(at);
            }
        }
        if uses.is_empty() {
            return;
        }
        for p in out {
            if matches!(
                p.fact,
                Fact::DirectLimit {
                    limit: ReferenceLimitKind::Current,
                    ..
                } | Fact::LastUse { .. }
            ) {
                if let (Some(l), Some(at)) = (holder_used(p), instruction(p)) {
                    p.execution.last_loan = self
                        .at_issue(at)
                        .filter(|loan| {
                            loan.source.id.local == l
                                && (loan.source.id.projection.first()
                                    == Some(&crate::facts::EndProjection::Deref)
                                    || loan.source.id.projection.is_empty())
                        })
                        .map(|loan| {
                            // An exit on the same uninterrupted block
                            // follows this issue on every pass. With a
                            // single dominating store, returning to that
                            // store begins a fresh value of the holder.
                            // A release on the way into the block might
                            // end the previous pass's loan instead.
                            let visit = releases
                                .get(&(loan.index, loan.region, loan.issue.clone()))
                                .filter(|ends| ends.iter().all(|end| end.is_some_and(|to|
                                    at.block == to.block && at.statement_index < to.statement_index)))
                                .and_then(|_| self.definitions.get(&l))
                                .and_then(|defs| match defs.as_slice() {
                                    &[store] if store.block != at.block
                                        && store.dominates(at, self.mir.basic_blocks.dominators()) =>
                                    {
                                        Some(store.block)
                                    }
                                    _ => None,
                                });
                            let prev = self.mir.basic_blocks.predecessors();
                            let mut pending = prev[at.block].clone();
                            let mut possible_predecessors = BTreeSet::new();
                            while let Some(q) = pending.pop() {
                                if possible_predecessors.insert(q) && Some(q) != visit {
                                    pending.extend(prev[q].iter().copied());
                                }
                            }
                            let blocks = &self.mir.basic_blocks;
                            let mut possible_successors = BTreeSet::new();
                            pending.extend(blocks[at.block].terminator().successors());
                            while let Some(q) = pending.pop() {
                                if Some(q) != visit && possible_successors.insert(q) {
                                    pending.extend(blocks[q].terminator().successors());
                                }
                            }
                            let delivered = (|| {
                                if loan.receiver.is_some() {
                                    return None;
                                }
                                let [Some(to)] = releases.get(&(loan.index, loan.region, loan.issue.clone()))?[..] else {
                                    return None;
                                };
                                if to.block != at.block || to.statement_index <= at.statement_index {
                                    return None;
                                }
                                let recipient = self.recipient(at, to, loan.kind)?;
                                let mut assigned = loan.clone();
                                assigned.receiver = Some(recipient);
                                Some((to, Box::new(assigned)))
                            })();
                            Box::new(LastBorrow { loan, delivered, possible_predecessors, possible_successors })
                        });
                }
                continue;
            }
            let (Some(dest), Some(at)) = (p.fact.receipt(), instruction(p)) else {
                continue;
            };
            let l = dest.id.local;
            let Some(reads) = uses.get(&l) else { continue };
            if !dest.id.projection.is_empty()
                || !self.mir.local_decls[l].ty.is_ref()
                || !self.definitions.get(&l).is_some_and(|ds| ds.contains(&at))
            {
                continue;
            }
            // At a merge the limit may be the choice *of an edge*.
            // Its source also has a continuation on which the slot is
            // still read. Only order the chosen edge and require the
            // next assignment on that leg to be this very receipt.
            // Several original request nodes can become the same
            // visible mark. Check membership there, after placement.
            let incoming: BTreeSet<_> = choices.get(&l).into_iter().flatten()
                .copied().filter(|&(split, leg)| self.real_edge(split, leg)
                    && !self.prefix(at, split)
                    && self.next_definition(leg, at, l) == Some(at)).collect();
            let route = self.run_through(at);
            if incoming.is_empty() && !reads
                .iter()
                .any(|q| route.get(q).is_some_and(|&step| step != 0))
            {
                continue;
            }
            let mut steps = route
                .into_iter()
                .map(|(loc, step)| (loc, step.cmp(&0)))
                .collect::<BTreeMap<_, _>>();
            let mut previous = BTreeSet::new();
            for &q in &related[&l] {
                if q == at || steps.get(&q) == Some(&Greater) {
                    continue;
                }
                let before = self.next_definition(q, at, l);
                if before == Some(at) && reads.contains(&q) {
                    previous.insert(q);
                }
                if steps.contains_key(&q) {
                    continue;
                }
                match (self.prefix(at, q), before.is_some()) {
                    (true, false) => {
                        steps.insert(q, Greater);
                    }
                    (false, true) => {
                        steps.insert(q, Less);
                    }
                    _ => {}
                }
            }
            p.execution.binding_steps = Some(Box::new(Receipts { steps, previous, incoming }));
        }
    }
}

impl Compiler<'_, '_> {
    fn or_receipts(&self, out: &mut [Proven]) {
        // A ref binding is an assignment of a loan. There is no
        // moved operand and therefore no by-value handoff to tag.
        let mut refs = BTreeMap::new();
        for p in out.iter() {
            let Fact::Store { dest, .. } = &p.fact else {
                continue;
            };
            let Some(at) = instruction(p) else { continue };
            let l = dest.id.local;
            if dest.id.projection.is_empty()
                && self.mir.local_decls[l].ty.is_ref()
                && self.definitions.get(&l).is_some_and(|ds| ds.len() > 1)
            {
                if let Some(n) = self.ref_alternative(at, l) {
                    refs.insert((l, at), n);
                }
            }
        }
        if !refs.is_empty() {
            for p in out.iter_mut() {
                let Some(at) = instruction(p) else { continue };
                let place = match &p.fact {
                    Fact::Store { dest, .. } => dest,
                    Fact::DirectLimit { holder, .. } => holder,
                    _ => continue,
                };
                if place.id.projection.is_empty() {
                    if let Some(&n) = refs.get(&(place.id.local, at)) {
                        p.execution.pattern_choice = Some((at, n));
                    }
                }
            }
        }
        let mut sites = BTreeMap::new();
        for p in out.iter() {
            let (Some((at, _)), Some(dest)) = (p.execution.pattern_choice, p.fact.receipt()) else {
                continue;
            };
            if instruction(p) != Some(at)
                || !dest.id.projection.is_empty()
                || !self
                    .assignment(at)
                    .is_some_and(|(l, _)| l.as_local() == Some(dest.id.local))
            {
                continue;
            }
            sites
                .entry(dest.id.local)
                .or_insert_with(BTreeSet::new)
                .insert(at);
        }
        sites.retain(|_, points| points.len() > 1);
        if sites.is_empty() {
            return;
        }
        for p in out {
            let place = match &p.fact {
                Fact::Reserve { loan, .. } | Fact::Borrow { loan, .. } | Fact::End { loan, .. } => {
                    &loan.source
                }
                Fact::DirectLimit { holder, .. } => holder,
                Fact::StorageEnd { place, .. } | Fact::Drop { place, .. } => place,
                _ => continue,
            };
            let local = match self.mir.local_decls[place.id.local].local_info() {
                LocalInfo::User(BindingForm::RefForGuard(actual)) => *actual,
                _ => place.id.local,
            };
            let Some(points) = sites.get(&local) else {
                continue;
            };
            let Some(at) = instruction(p) else { continue };
            if (!points.contains(&at) && self.prefix_from(at, |q| points.contains(&q)))
                || (points.contains(&at)
                    && p.execution.pattern_choice.is_some()
                    && matches!(p.fact, Fact::DirectLimit { .. }))
            {
                p.execution.joined_bindings = Some(Box::new(points.clone()));
            }
        }
    }
}

// The projected reads are mutually exclusive. Their common use,
// the end of its loan and the eventual drop come after the join.
fn place_alternatives(out: &mut [Proven], ids: &[usize]) {
    let Some((i, points)) = ids
        .iter()
        .enumerate()
        .find_map(|(i, &k)| out[k].execution.joined_bindings.as_deref().map(|s| (i, s)))
    else {
        return;
    };
    let mut order = ids.to_vec();
    let body = &out[ids[i]].domain.body;
    let mut first = None;
    let mut last = i;
    let rank = |&k: &usize| {
        let p = &out[k];
        let (at, n) = p.execution.pattern_choice?;
        (points.contains(&at) && instruction(p) == Some(at))
            .then_some((n, matches!(p.fact, Fact::DirectLimit { .. })))
    };
    for (j, &k) in ids.iter().enumerate() {
        if rank(&k).is_some() {
            first.get_or_insert(i.min(j));
            last = last.max(j);
        }
    }
    let Some(first) = first else { return };
    if ids[first..=last].iter().any(|&k| {
        let p = &out[k];
        &p.domain.body != body
            || p.execution.phrase.is_some()
            || p.capture.is_some()
            || p.execution.poll.is_some()
            || (rank(&k).is_none() && p.execution.joined_bindings.as_deref() != Some(points))
    }) {
        return;
    }
    order[first..=last].sort_by_key(|k| rank(k).unwrap_or((usize::MAX, false)));
    if order != ids {
        reorder(out, ids, &order);
    }
}

// Stable partition around a definition, preserving the whole
// reservation/activation/end sentence. A split can put two last
// uses after the definition without ordering the uses relative
// to each other. Do not cross an unproved intervening operation.
fn place_receipts(out: &mut [Proven], ids: &[usize]) {
    use std::cmp::Ordering::{Greater, Less};
    for (k, &i) in ids.iter().enumerate() {
        let p = &out[i];
        let Some(receipts) = &p.execution.binding_steps else {
            continue;
        };
        let Some(dest) = p.fact.receipt() else {
            continue;
        };
        if p.execution.phrase.is_some() || p.capture.is_some() || p.execution.poll.is_some() {
            continue;
        }
        let timing = |&u: &usize| {
            let q = &out[u];
            if p.domain.body != q.domain.body || q.capture.is_some() || q.execution.poll.is_some() {
                return None;
            }
            if let (Fact::DirectLimit { holder, limit: ReferenceLimitKind::Branch, .. },
                    MarkWitness::Edge(split, leg)) = (&q.fact, &q.domain.witness) {
                if holder == dest && receipts.incoming.contains(&(*split, *leg)) {
                    return Some(Less);
                }
            }
            receipts.steps.get(&instruction(q)?).copied()
        };
        let start = ids[..k]
            .iter()
            .rposition(|u| timing(u).is_none())
            .map_or(0, |u| u + 1);
        let stop = ids[k..]
            .iter()
            .position(|u| timing(u).is_none())
            .map_or(ids.len(), |u| k + u);
        let crossed = |items: &[usize], phase| {
            items
                .iter()
                .any(|&u| holder_used(&out[u]) == Some(dest.id.local) && timing(&u) == Some(phase))
        };
        if !crossed(&ids[start..k], Greater) && !crossed(&ids[k + 1..stop], Less) {
            continue;
        }
        let mut order = ids.to_vec();
        order[start..stop].sort_by_key(timing);
        if preserves_phrases(out, ids, &order) {
            reorder(out, ids, &order);
        }
    }
}

// The direct read and the reborrow through the reference are one
// instruction. The latter can be narrated with its activation and
// release in one sentence. Keep that sentence together and put the
// last direct use before it, never after the return of the call.
fn last_before_end(out: &mut [Proven], ids: &[usize]) {
    for (k, &i) in ids.iter().enumerate() {
        let p = &out[i];
        let (Some(last), Some(at)) = (p.execution.last_loan.as_deref(), instruction(p)) else {
            continue;
        };
        let loan = &last.loan;
        if p.execution.phrase.is_some() || p.capture.is_some() || p.execution.poll.is_some() {
            continue;
        }
        let mut start = k;
        let mut release = false;
        for j in (0..k).rev() {
            let q = &out[ids[j]];
            if q.domain.body != p.domain.body || q.capture.is_some() || q.execution.poll.is_some() {
                break;
            }
            match &q.fact {
                Fact::End { loan: h, .. } if last.closes(h, instruction(q)) => release = true,
                Fact::Borrow { loan: h, .. }
                | Fact::Reserve { loan: h, .. }
                | Fact::Activate { loan: h, .. }
                    if h == loan => {}
                Fact::CallerBoundary {
                    boundary: Boundary::Reborrow { issue, region },
                    holder,
                    ..
                } if loan.region == *region
                    && loan.issue == *issue
                    && loan.source.id.local == holder.id.local
                    && holder.id.projection.is_empty()
                    && j > 0
                    && q.domain.witness == out[ids[j - 1]].domain.witness
                    && matches!(&out[ids[j - 1]].fact, Fact::End {loan: ended, ..}
                        if last.closes(ended, instruction(q))) => continue,
                _ if !last.may_precede(q, at) => continue,
                _ => break,
            }
            start = j;
        }
        if release {
            let mut order = ids.to_vec();
            order[start..=k].rotate_right(1);
            if preserves_phrases(out, ids, &order) {
                reorder(out, ids, &order);
            }
            continue;
        }
        // A guard or receipt may already come before the direct use
        // but after the release. Leave those two in place and move
        // the whole loan phrase only past events which cannot follow
        // the use. For an edge this time consider its source.
        let mut stop = k;
        start = k;
        for j in (0..k).rev() {
            let q = &out[ids[j]];
            if q.domain.body != p.domain.body || q.capture.is_some() || q.execution.poll.is_some() {
                break;
            }
            match &q.fact {
                Fact::End { loan: h, .. } if last.closes(h, instruction(q)) => release = true,
                Fact::Borrow { loan: h, .. }
                | Fact::Reserve { loan: h, .. }
                | Fact::Activate { loan: h, .. }
                    if release && h == loan => {}
                _ if !release && !last.may_follow(q, at) => {
                    stop = j;
                    continue;
                }
                _ => break,
            }
            start = j;
        }
        if release && start < stop {
            let mut order = ids.to_vec();
            order[start..=k].rotate_left(stop - start);
            if preserves_phrases(out, ids, &order) {
                reorder(out, ids, &order);
            }
        }
    }
}

// A result passed on to a call must reach the callee before the
// loan can end on that call's return edge. Both proofs already
// contain the exact receiving terminator, not just a method name.
fn relay_before_return(out: &mut [Proven], ids: &[usize]) {
    for k in 1..ids.len() {
        let (end, relay) = (&out[ids[k-1]], &out[ids[k]]);
        let (MarkWitness::Edge(at, _), MarkWitness::Edge(input, _)) =
            (&end.domain.witness, &relay.domain.witness)
        else {
            continue;
        };
        if !matches!(end.fact, Fact::End { .. })
            || !matches!(relay.fact, Fact::Relay { .. })
            || input == at
            || relay.route().first() != Some(input)
            || relay.route().last() != Some(at)
            || end.domain.body != relay.domain.body
            || end.arm != relay.arm || end.cue != relay.cue
            || [end, relay].iter().any(|p| p.capture.is_some()
                || p.execution.poll.is_some() || p.execution.phrase.is_some())
        {
            continue;
        }
        let mut order = ids.to_vec();
        order.swap(k - 1, k);
        if preserves_phrases(out, ids, &order) {
            reorder(out, ids, &order);
        }
    }
}

// A current-value limit can precede another last use of the same
// reference slot. State which value it concerns only if all normal
// continuations of the read lead to this exact next assignment.
fn distinguish_limits(out: &mut [Proven], ids: &[usize]) {
    for (k, &i) in ids.iter().enumerate() {
        let p = &out[i];
        let Fact::DirectLimit {
            holder,
            limit: ReferenceLimitKind::Current,
            exposed: false,
        } = &p.fact
        else {
            continue;
        };
        let Some(read) = instruction(p) else { continue };
        if p.execution.receiver_limit.is_some() || !holder.id.projection.is_empty() {
            continue;
        }
        for (j, &u) in ids.iter().enumerate().skip(k + 1) {
            let q = &out[u];
            let Some(r) = &q.execution.binding_steps else {
                continue;
            };
            if p.domain.body != q.domain.body
                || q.fact.receipt() != Some(holder)
                || !r.previous.contains(&read)
                || r.steps.get(&read) != Some(&std::cmp::Ordering::Less)
            {
                continue;
            }
            if ids[j + 1..].iter().any(|&n| {
                let later = &out[n];
                later.domain.body == p.domain.body
                    && matches!(&later.fact, Fact::DirectLimit {holder: h, ..} | Fact::LastUse {holder: h, ..} if h == holder)
                    && instruction(later).is_some_and(|a| r.steps.get(&a) == Some(&std::cmp::Ordering::Greater))
            }) {
                out[i].execution.before_reassignment = instruction(q);
                break;
            }
        }
    }
}

// At a write a point precedes its outgoing edge, even if the edge
// is the release of a loan that began on a different row. Do not
// move anything across a branch. A union can include the very same
// release on this visit and another on a mutually exclusive path.
fn write_interval(out: &[Proven], ids: &[usize]) -> Option<Vec<usize>> {
    let mut stores = ids.iter().copied().filter(|&i| !out[i].execution.write_steps.is_empty());
    let store = stores.next()?;
    // Several projected writes may share one dot. Keep each
    // write's offsets for the corresponding call insertion, but
    // sort on one write's proven visit. Every store must be on that
    // very same uninterrupted MIR visit, in the same body.
    let first = &out[store];
    for i in stores {
        let other = &out[i];
        let MarkWitness::Point(Cut::At(at)) = other.domain.witness else { return None };
        if !matches!(first.fact, Fact::WriteThrough { .. })
            || !matches!(other.fact, Fact::WriteThrough { .. })
            || other.domain.body != first.domain.body
            || !first.execution.write_steps.contains_key(&at)
        {
            return None;
        }
    }
    if !ids.iter().any(|&i| matches!(out[i].fact, Fact::End { .. })) {
        return None;
    }
    interval_order(out, ids, store, &out[store].execution.write_steps)
}

fn interval_order(out: &[Proven], ids: &[usize], store: usize, steps: &BTreeMap<Location, isize>) -> Option<Vec<usize>> {
    let stamp = |point: &MarkWitness| match point {
        MarkWitness::Point(Cut::At(a)) => Some((*steps.get(a)?, false)),
        MarkWitness::Edge(a, b) if steps.get(b).copied() == Some(*steps.get(a)? + 1) =>
            Some((steps[a], true)),
        _ => None,
    };
    let timing = |&i: &usize| {
        let p = &out[i];
        if p.domain.body != out[store].domain.body || p.capture.is_some() || p.execution.poll.is_some() {
            return None;
        }
        // Reuse the instruction that the words describe. In
        // particular, a last direct read is the earlier reborrow,
        // even when its evidence includes the later release edge.
        if let Some((origin, offset, edge)) = p.execution.visit {
            return Some((steps.get(&origin)? + offset, edge));
        }
        match &p.domain.witness {
            MarkWitness::Union(exits) if matches!(p.fact, Fact::End { .. }) => {
                let mut on_run = exits.iter().filter_map(stamp);
                let first = on_run.next()?;
                on_run.next().is_none().then_some(first)
            }
            w => stamp(w),
        }
    };
    let k = ids.iter().position(|&i| i == store)?;
    let start = ids[..k].iter().rposition(|i| timing(i).is_none()).map_or(0, |i| i + 1);
    let stop = ids[k..].iter().position(|i| timing(i).is_none()).map_or(ids.len(), |i| k + i);
    let mut order = ids.to_vec();
    order[start..stop].sort_by_key(timing);
    preserves_phrases(out, ids, &order).then_some(order)
}

// Sort adjacent transfers only within one straight run. Across a
// split, a confirmed prefix of the result or repeated execution of
// the very same guard supplies a separate order proof.
fn place_transfers(out: &mut [Proven], ids: &[usize]) {
    let run = |i: usize| out[i].execution.visit.map(|(r, _, _)| (&out[i].domain.body, r));
    let mut order = ids.to_vec();
    for part in order.chunk_by_mut(|&a, &b| run(a).is_some() && run(a) == run(b)) {
        if part.len() > 1
            && part.iter().any(|&i| {
                out[i].execution.input_end.is_some() || out[i].last_read.is_some() || matches!(
                    out[i].fact,
                    Fact::Consumed { .. } | Fact::Store { .. } | Fact::Result { .. } | Fact::Handoff { .. }
                )
            })
        {
            // A successful write and the transfer describing that write
            // are two views of the same instruction. Keep their relative
            // order. The release and any consequences for the
            // original holder follow the use on that instruction.
            part.sort_by_key(|&i| {
                let p = &out[i];
                let release = matches!(
                    p.fact,
                    Fact::End { .. }
                        | Fact::CallerBoundary { boundary: Boundary::Reborrow { .. }, .. }
                );
                // On a shared message-call icon the input interval and
                // the receipt have the same successful return edge.
                // Keep its interval together before the receipt.
                let receipt = p.execution.message.is_some()
                    && matches!(p.fact, Fact::Result { via: ResultPath::Whole, .. });
                p.execution.visit.map(|(r, d, edge)| {
                    (r, d, receipt, (edge && release) || p.execution.input_end.is_some())
                })
            });
        }
    }
    for k in 1..order.len() {
        let p = &out[order[k]];
        if !matches!(p.fact, Fact::Consumed { .. }) || p.execution.visit.is_none() {
            continue;
        }
        let Some(at) = instruction(p) else { continue };
        let start = order[..k]
            .iter()
            .rposition(|&i| {
                let q = &out[i];
                q.domain.body != p.domain.body
                    || q.execution.visit.is_none()
                    || !q
                        .execution
                        .earlier_moves
                        .as_ref()
                        .is_some_and(|set| set.contains(&at))
            })
            .map_or(0, |i| i + 1);
        order[start..=k].rotate_right(1);
    }
    repeated_transfers(out, &mut order);
    if order != ids && preserves_phrases(out, ids, &order) {
        reorder(out, ids, &order);
    }
}

// The same guard can consume and restore one binding twice. Require
// both complete groups in the prefix before putting each successful
// restoration back with the move that preceded it.
fn repeated_transfers(out: &[Proven], order: &mut [usize]) {
    let mut moves = order.iter().filter_map(|&i| {
        let p = &out[i];
        if let Fact::Consumed { source, .. } = &p.fact {
            Some((p, &source.id))
        } else {
            None
        }
    });
    let (Some((p, l)), Some((q, r)), None) = (moves.next(), moves.next(), moves.next()) else {
        return;
    };
    if l != r || p.domain.body != q.domain.body || p.arm.is_none() || q.arm.is_none() || p.arm == q.arm {
        return;
    }
    let (Some((a, da, _)), Some((b, db, _)), Some(x), Some(y)) = (
        p.execution.visit,
        q.execution.visit,
        instruction(p),
        instruction(q),
    ) else {
        return;
    };
    let first = match (
        p.execution.earlier_moves.as_ref().is_some_and(|s| s.contains(&y)),
        q.execution.earlier_moves.as_ref().is_some_and(|s| s.contains(&x)),
    ) {
        (true, false) if a != b => b,
        (false, true) if a != b => a,
        _ => return,
    };
    let len = order
        .iter()
        .take_while(|&&i| {
            let t = &out[i];
            t.domain.body == p.domain.body
                && matches!(
                    t.fact,
                    Fact::Consumed { .. } | Fact::Handoff { .. } | Fact::Store { .. }
                )
                && t.execution
                    .visit
                    .is_some_and(|(run, _, _)| (run == a && t.arm == p.arm) || (run == b && t.arm == q.arm))
        })
        .count();
    let group = &mut order[..len];
    if [(a, da), (b, db)].iter().all(|&(run, read)| {
        group.iter().any(|&i| {
            matches!(&out[i].fact, Fact::Store{dest,..} if &dest.id==l)
                && out[i]
                    .execution
                    .visit
                    .is_some_and(|(r, d, _)| r == run && read < d)
        })
    }) {
        group.sort_by_key(|&i| out[i].execution.visit.map(|(r, d, e)| (r != first, d, e)));
    }
}

// A single sentence may consist of several consecutive proofs.
// Never separate those fragments.
fn preserves_phrases(out: &[Proven], ids: &[usize], order: &[usize]) -> bool {
    ids.windows(2).all(|pair| {
        !pair.iter().all(|&j| out[j].execution.phrase.is_some())
            || order.windows(2).any(|q| q == pair)
    })
}

/// A receiver immediately followed by its activation cannot be
/// cancelled in between, even if a later question mark or switch
/// splits its releases. Lift that prefix only. In particular, never
/// move an activation ahead of an earlier exit in an argument.
fn local_intervals(out: &mut [Proven]) {
    let mut nodes = BTreeMap::new();
    for p in out.iter() {
        if p.execution.before_local_end
            || p.execution.input_end.is_some()
            || p.last_read.is_some()
            || matches!(p.fact, Fact::Consumed { .. } | Fact::Store { .. } | Fact::Result { .. } | Fact::Handoff { .. })
            || p.execution.operand.is_some()
            || p.execution.binding_steps.is_some()
            || p.execution.last_loan.is_some()
            || p.execution.joined_bindings.is_some()
            // A write with certified offsets can share the
            // outgoing edge with a release on this very dot.
            || !p.execution.write_steps.is_empty()
            || matches!(p.fact, Fact::Relay { .. } | Fact::IndirectWrite { .. })
            || (matches!(p.fact, Fact::Reserve { .. } | Fact::Activate { .. })
                && p.execution.receiver_step.is_some())
        {
            nodes.entry(p.node).or_insert_with(Vec::new);
        }
    }
    for (i, p) in out.iter().enumerate() {
        if let Some(v) = nodes.get_mut(&p.node) {
            v.push(i);
        }
    }
    for ids in nodes.values() {
        for k in 1..ids.len() {
            let p = &out[ids[k]];
            if p.execution.phrase.is_some() || p.capture.is_some() || p.execution.poll.is_some() {
                continue;
            }
            let first = match &p.fact {
                Fact::Borrow { .. } if input_of_relay(p, &out[ids[k - 1]]) => k - 1,
                Fact::Borrow { loan, .. }
                    if p.execution.before_local_end
                        && matches!(&out[ids[k-1]].fact,
                    Fact::End{loan:q,..} if loan==q)
                        && p.arm == out[ids[k - 1]].arm
                        && p.cue == out[ids[k - 1]].cue
                        && out[ids[k - 1]].execution.phrase.is_none() =>
                {
                    k - 1
                }
                Fact::Activate { loan, .. } if matches!(p.execution.receiver_step,Some((i,1)) if Some(i)==loan.index) =>
                {
                    let Some(pos) = ids[..k].iter().rposition(|&i| {
                        matches!(&out[i].fact,Fact::Reserve{loan:q,..} if loan==q)
                            && out[i].arm == p.arm
                            && out[i].cue == p.cue
                            && out[i].execution.receiver_step == loan.index.map(|n| (n, 0))
                    }) else {
                        continue;
                    };
                    if !matches!(&out[ids[pos+1]].fact,Fact::End{loan:q,..} if loan==q) {
                        continue;
                    }
                    pos + 1
                }
                Fact::Reserve { loan, .. }
                    if k >= 2
                        && loan.index.is_some()
                        && p.execution.receiver_step == loan.index.map(|n| (n, 0))
                        && matches!(&out[ids[k-2]].fact,Fact::Activate{loan:q,..} if loan==q)
                        && out[ids[k - 2]].execution.receiver_step == loan.index.map(|n| (n, 1))
                        && out[ids[k - 2]].arm == p.arm
                        && out[ids[k - 2]].cue == p.cue
                        && matches!(&out[ids[k-1]].fact,Fact::End{loan:q,..} if loan==q) =>
                {
                    k - 2
                }
                _ => continue,
            };
            if ids[first..k].iter().any(|&i| {
                out[i].domain.body != p.domain.body
                    || out[i].capture.is_some()
                    || out[i].execution.phrase.is_some()
                    || out[i].execution.poll.is_some()
            }) {
                continue;
            }
            for j in (first + 1..=k).rev() {
                out.swap(ids[j - 1], ids[j]);
            }
        }
        place_transfers(out, ids);
        place_alternatives(out, ids);
        place_receipts(out, ids);
        last_before_end(out, ids);
        relay_before_return(out, ids);
        distinguish_limits(out, ids);
        place_operands(out, ids);
        if let Some(order) = write_interval(out, ids) {
            reorder(out, ids, &order);
        }
        if let Some(order) = through_question(out, ids) {
            reorder(out, ids, &order);
        }
    }
    split_question(out, &nodes);
}

/// A method result delivered to ? before it chooses a path.
/// On success the same payload is reborrowed for the downstream
/// call. Its return edge follows the move, not the other way round.
/// The residual has an independent, explicitly conditional outcome.
fn through_question(out: &[Proven], ids: &[usize]) -> Option<[usize; 7]> {
    // A local order pass may already have put the success move
    // before the release. Recover these roles from the operands;
    // neither input order nor the order of the blocks is evidence.
    let mut group: [usize; 7] = ids.try_into().ok()?;
    group.sort_by_key(|&i| match &out[i].fact {
        Fact::Reserve { .. } => 0,
        Fact::Activate { .. } => 1,
        Fact::End { .. } => 2,
        Fact::Consumed { .. } => 3,
        Fact::Handoff { delivery } if matches!(delivery.origin, ItemOrigin::Projection { .. }) => 4,
        Fact::Result { .. } => 5,
        Fact::Handoff { delivery } if matches!(delivery.origin, ItemOrigin::Call { .. }) => 6,
        _ => 7,
    });
    let [r, a, e, c, h, z, q] = group;
    let Fact::Reserve { loan, .. } = &out[r].fact else {
        return None;
    };
    let Fact::Activate {
        loan: active,
        method: Some(method),
        ..
    } = &out[a].fact
    else {
        return None;
    };
    let Fact::End {
        loan: released,
        returning: Some(CallEnd::Named(name)),
        ..
    } = &out[e].fact
    else {
        return None;
    };
    let Fact::Consumed { source, .. } = &out[c].fact else {
        return None;
    };
    let Fact::Handoff { delivery: use_value } = &out[h].fact else {
        return None;
    };
    let Fact::Result {
        via: ResultPath::EarlyReturn { branch, input, .. },
        ..
    } = &out[z].fact
    else {
        return None;
    };
    let Fact::Handoff { delivery: question } = &out[q].fact else {
        return None;
    };
    let ItemOrigin::Call {
        producer,
        callee,
        slot,
        ..
    } = &question.origin
    else {
        return None;
    };
    let ItemOrigin::Projection {
        producer: extract, ..
    } = &use_value.origin
    else {
        return None;
    };
    let Some(Parcel::Success { local, .. }) = &use_value.parcel else {
        return None;
    };
    let MarkWitness::Edge(exit, _) = out[e].domain.witness else {
        return None;
    };
    let (switch, success) = out[e].arm?;
    let (other, residual) = out[z].arm?;
    if loan != active
        || loan != released
        || callee != &method.method
        || out[r].execution.receiver_step != Some((loan.index?, 0))
        || out[a].execution.receiver_step != Some((loan.index?, 1))
        || out[a].domain.witness != MarkWitness::Point(Cut::At(*producer))
        || slot != input
        || question.input.as_ref() != Some(input)
        || question.read != *branch
        || branch != extract
        || !matches!(&use_value.destination,Recipient::Argument{callee,slot:0} if callee==name)
        || use_value.input.as_ref() != Some(local)
        || local != &source.id
        || switch != other
        || success == residual
        || success.block != exit.block
        || use_value.read.block != exit.block
        || use_value.read.statement_index >= exit.statement_index
        || [c, h].iter().any(|&i| {
            out[i].arm != out[e].arm
                || out[i].cue != out[e].cue
                || out[i].domain.witness != MarkWitness::Point(Cut::At(use_value.read))
        })
        || [a, q]
            .iter()
            .any(|&i| out[i].arm != out[r].arm || out[i].cue != out[r].cue)
        || ids.iter().any(|&i| {
            out[i].domain.body != out[r].domain.body
                || out[i].capture.is_some()
                || out[i].execution.phrase.is_some()
                || out[i].execution.poll.is_some()
                || out[i].both.is_some()
        })
    {
        return None;
    }
    Some([r, a, q, c, h, e, z])
}

fn split_question(out: &mut [Proven], nodes: &BTreeMap<usize, Vec<usize>>) {
    // Nested paths can have a separate dot for an access common
    // to the success and residual alternatives. Keep both marks.
    let mut starts = BTreeMap::new();
    for ids in nodes.values() {
        let &[r, e] = ids.as_slice() else { continue };
        let Fact::Reserve { loan, .. } = &out[r].fact else {
            continue;
        };
        let Some(num) = loan.index else { continue };
        if !matches!(&out[e].fact,Fact::End{loan:q,..} if loan==q) {
            continue;
        }
        starts
            .entry((out[r].domain.body.def_index(), num))
            .and_modify(|v| *v = None)
            .or_insert(Some((r, e)));
    }
    for ids in nodes.values() {
        let &[i, j, k, l, m] = ids.as_slice() else { continue };
        let Some(loan) = ids.iter().find_map(|&n| match &out[n].fact {
            Fact::Activate { loan, .. } => Some(loan),
            _ => None,
        }) else { continue };
        let Some(num) = loan.index else { continue };
        let Some(&Some((r, e))) = starts.get(&(out[i].domain.body.def_index(), num)) else {
            continue;
        };
        if let Some([_, a, q, c, h, _, z]) = through_question(out, &[r, e, i, j, k, l, m]) {
            reorder(out, ids, &[a, q, c, h, z]);
        }
    }
}

/// The viewer reads the dot and the overlaid call together. If one
/// echoes the other's loan, both need the very same heading. Sharing
/// just the first arm cue on one mark would append a second apparent
/// borrow after the only release. Compare the actual proof backlink,
/// not text or names. Other columns and other calls stay independent.
pub(in super::super) fn copied_loans(
    nodes: &[roxmltree::Node<'_, '_>],
    out: &[Proven],
    first: usize,
) -> BTreeSet<usize> {
    let mut full = BTreeSet::new();
    let mut heads = BTreeMap::new();
    for (i, p) in out.iter().enumerate().skip(first) {
        heads.entry(p.node).or_insert(i);
        // A copied call can also enter this dot without a local end.
        // Keep the return receipt's own path in both readings.
        if p.arm().is_some() && indexed_return(p).is_some() {
            full.insert(p.node);
        }
    }
    for p in &out[first..] {
        let Fact::Caption {
            label: captions::Label::Related { original, .. },
        } = p.fact()
        else {
            continue;
        };
        let a = &out[*original];
        let on_dot = nodes[p.node].has_tag_name("use") && nodes[a.node].has_tag_name("circle");
        let on_call = nodes[p.node].has_tag_name("circle") && nodes[a.node].has_tag_name("use");
        let copied = match a.fact() {
            Fact::Activate { .. } => on_dot,
            Fact::Borrow { .. } => {
                (on_dot || on_call) && a.execution.phrase.is_none() && heads[&a.node] != *original
            }
            _ => false,
        };
        if copied
            && a.arm().is_some()
            && centre(nodes[p.node]).is_some_and(|point| Some(point) == centre(nodes[a.node]))
        {
            full.insert(a.node);
        }
    }
    full
}

/// An existing call caption can refer to an activation on a separate
/// read dot. The viewer joins the call with the reservation dot instead.
/// Keep the original proof on the read dot. Move the release to the
/// overlapping call after that caption, without changing any backlink.
pub(in super::super) fn after_captions(nodes: &[roxmltree::Node<'_, '_>], out: &mut [Proven], first: usize) {
    let mut linked = BTreeSet::new();
    let mut calls = BTreeMap::new();
    for (i, p) in out.iter().enumerate().skip(first) {
        let Fact::Caption {
            label: captions::Label::Related { original, .. },
        } = &p.fact
        else {
            continue;
        };
        linked.insert(*original);
        if !matches!(out[*original].fact, Fact::Activate { .. }) || !nodes[p.node].has_tag_name("use") {
            continue;
        }
        let Some(key) = centre(nodes[p.node]) else {
            continue;
        };
        calls.entry(key).or_insert_with(Vec::new).push(i);
    }
    if calls.is_empty() {
        return;
    }
    for (i, p) in out.iter().enumerate().skip(first) {
        if let Some(hit) = centre(nodes[p.node]).and_then(|x| calls.get_mut(&x)) {
            if hit.first() != Some(&i) {
                hit.push(i);
            }
        }
    }
    for group in calls.values() {
        let &[caption, r, e] = group.as_slice() else {
            continue;
        };
        let Fact::Caption {
            label: captions::Label::Related { original, .. },
        } = out[caption].fact
        else {
            continue;
        };
        let trigger = out[caption].node;
        let action = &out[original];
        let start = &out[r];
        let end = &out[e];
        let Fact::Activate { ref loan, .. } = action.fact else {
            continue;
        };
        let Some(index) = loan.index else { continue };
        if e >= caption
            || linked.contains(&e)
            || linked.contains(&caption)
            || original == e
            || start.node != end.node
            || start.node == action.node
            || !nodes[start.node].has_tag_name("circle")
            || nodes[start.node].parent() != nodes[trigger].parent()
            || ["data-rv-var", "data-rv-line"].iter().any(|&attr| {
                nodes[start.node].attribute(attr).is_none()
                    || nodes[start.node].attribute(attr) != nodes[trigger].attribute(attr)
            })
            || !matches!(&start.fact,Fact::Reserve{loan:q,..} if q==loan)
            || !matches!(&end.fact,Fact::End{loan:q,..} if q==loan)
            || start.domain.body != end.domain.body
            || start.domain.body != action.domain.body
            || start.arm != action.arm
            || start.cue != action.cue
            || start.execution.receiver_step != Some((index, 0))
            || action.execution.receiver_step != Some((index, 1))
            || [start, end, action].iter().any(|p| {
                p.execution.phrase.is_some()
                    || p.capture.is_some()
                    || p.execution.poll.is_some()
                    || p.both.is_some()
            })
        {
            continue;
        }
        out[e].placed(trigger);
        out.swap(e, caption);
    }
}
