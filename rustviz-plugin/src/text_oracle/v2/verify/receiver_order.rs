//! One pointer can cover both a dot and a call. Keep the reservation,
//! evaluation of any inputs, activation and release in execution order.
//! A plain loan folded onto its own release needs the same care. The
//! placement pass only moves existing proofs between overlaid marks.
use super::*;

fn centre<'a>(point: roxmltree::Node<'a, '_>) -> Option<(&'a str, &'a str, &'a str)> {
    if point.has_attribute("transform") {
        return None;
    }
    let (x, y) = match point.attribute("data-rv-kind")? {
        "dot" if point.has_tag_name("circle") => ("cx", "cy"),
        "call" if point.has_tag_name("use") => ("x", "y"),
        _ => return None,
    };
    Some((
        point.attribute("data-hash")?,
        point.attribute(x)?,
        point.attribute(y)?,
    ))
}

impl Compiler<'_, '_> {
    /// Certify only points on one uninterrupted visit. Rustc gives
    /// both ends of the interval, including the activation of a saved
    /// receiver after the original binding has changed.
    pub(super) fn receiver_steps(&self, out: &mut [Proven]) {
        self.input_visits(out);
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
        if p.execution.before_local_end && nodes[p.node].has_tag_name("use")
            || (p.execution.after_issue.is_some() || !p.execution.write_steps.is_empty())
                && nodes[p.node].has_tag_name("circle")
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
        let (calls, dots): (Vec<_>, Vec<_>) = group
            .iter()
            .copied()
            .partition(|&i| nodes[out[i].node].has_tag_name("use"));
        if let Some(at) = before_dot(nodes, out, &calls, &dots) {
            out[calls[0]].execution.before_dot = Some(at);
        }
    }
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
        // A direct last use at this issue is part of reading the
        // receiver. Keep the whole introduction together. Earlier
        // parameter/store receipts and other arms stay where they are.
        if position > 0 {
            let previous = &out[dots[position - 1]];
            if matches!(previous.fact, Fact::LastUse { .. })
                && same_path(previous, call)
                && issues.iter().any(|&(_, at, _)| {
                    previous.domain.witness == MarkWitness::Point(Cut::At(at))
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
    let mut plan = order.iter().map(usize::to_string).collect::<Vec<_>>().join(" ");
    // A physical dot can have an additional end in its approved words
    // even when layout kept only its issuing effect, or carry just one
    // of two ends. Bind the exact set to this plan. Losing an effect
    // after serialization must invalidate it in the viewer.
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
    Some(plan)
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

// At a write a point precedes its outgoing edge, even if the edge
// is the release of a loan that began on a different row. Do not
// move anything across a branch. A union can include the very same
// release on this visit and another on a mutually exclusive path.
fn write_interval(out: &[Proven], ids: &[usize]) -> Option<Vec<usize>> {
    let mut stores = ids.iter().copied().filter(|&i| !out[i].execution.write_steps.is_empty());
    let store = stores.next()?;
    if stores.next().is_some() || !ids.iter().any(|&i| matches!(out[i].fact, Fact::End { .. })) {
        return None;
    }
    let steps = &out[store].execution.write_steps;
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
    // A single sentence may consist of several consecutive proofs.
    // Never separate those fragments.
    for pair in ids.windows(2) {
        if pair.iter().all(|&j| out[j].execution.phrase.is_some())
            && !order.windows(2).any(|q| q == pair)
        {
            return None;
        }
    }
    Some(order)
}

/// A receiver immediately followed by its activation cannot be
/// cancelled in between, even if a later question mark or switch
/// splits its releases. Lift that prefix only. In particular, never
/// move an activation ahead of an earlier exit in an argument.
fn local_intervals(out: &mut [Proven]) {
    let mut nodes = BTreeMap::new();
    for p in out.iter() {
        if p.execution.before_local_end
            || p.execution.operand.is_some()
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
    let &[r, a, e, c, h, z, q] = ids else { return None };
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
        let &[c, h, a, z, q] = ids.as_slice() else {
            continue;
        };
        let Fact::Activate { loan, .. } = &out[a].fact else {
            continue;
        };
        let Some(num) = loan.index else { continue };
        let Some(&Some((r, e))) = starts.get(&(out[a].domain.body.def_index(), num)) else {
            continue;
        };
        if through_question(out, &[r, a, e, c, h, z, q]).is_some() {
            reorder(out, ids, &[a, q, c, h, z]);
        }
    }
}

/// A call icon can show an activation copied from its own underlying
/// dot. Both physical triggers need the same complete sentence. Sharing
/// just the dot's initial arm cue would make the viewer append the
/// qualified activation once more, after the borrow already ended.
/// The whole mark must use the fully qualified form in this case.
pub(in super::super) fn copied_activations(
    nodes: &[roxmltree::Node<'_, '_>],
    out: &[Proven],
    first: usize,
) -> BTreeSet<usize> {
    let mut full = BTreeSet::new();
    for p in &out[first..] {
        let Fact::Caption {
            label: captions::Label::Related { original, .. },
        } = p.fact()
        else {
            continue;
        };
        let a = &out[*original];
        if matches!(a.fact(), Fact::Activate { .. })
            && a.arm().is_some()
            && nodes[p.node].has_tag_name("use")
            && nodes[a.node].has_tag_name("circle")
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
