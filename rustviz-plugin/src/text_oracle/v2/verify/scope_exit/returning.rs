//! An argument has a StorageEnd at Return. A drop of its empty
//! Option can be earlier, possibly on just one route to that Return.
//! Keep every drop witness and only share the boundary if they agree.
use super::*;

pub(in super::super) fn endings(c: &Compiler<'_, '_>, proofs: &mut [Proven]) {
    for p in proofs {
        if p.execution.moved_string && p.execution.early_exits.is_empty() {
            p.execution.argument_end = returning(c, p).map(Box::new);
        }
    }
}

fn returning(c: &Compiler<'_, '_>, p: &Proven) -> Option<(Location, Vec<Location>)> {
    let Fact::NoPayload {
        place,
        subject,
        checked: true,
        known: None,
        variant: None,
        boxed: false,
        moves,
        ..
    } = p.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::At(site)) = p.domain.witness else {
        return None;
    };
    let local = subject.local;
    if &place.id != subject
        || !subject.projection.is_empty()
        || moves.is_empty()
        || !c.mir.args_iter().any(|x| x == local)
        || c.definitions.contains_key(&local)
        || c.exposed.contains(&local)
        || !p.execution.drop_regions.is_empty()
        || c.retiring_sites(site, Some).is_some()
    {
        return None;
    }
    let mut returns = c.mir.basic_blocks.indices().filter_map(|bb| {
        let at = c.mir.terminator_loc(bb);
        (matches!(c.term(at), Some(TerminatorKind::Return)) && c.reachable.contains(&at))
            .then_some(at)
    });
    let end = returns.next()?;
    if returns.next().is_some() {
        return None;
    }
    // Walk the actual normal predecessors backwards, stopping at
    // the last drop of the parameter on each path. No writes or
    // decisions may intervene. Every other arrival must come from
    // an independently verified return expression or residual.
    let mut work = vec![end];
    let mut seen = BTreeSet::new();
    let mut arrivals = BTreeSet::new();
    while let Some(q) = work.pop() {
        if !seen.insert(q) {
            continue;
        }
        let mut any = false;
        for &at in c.prev.get(&q)? {
            if !c.real_edge(at, q) || c.mir[at.block].is_cleanup {
                continue;
            }
            any = true;
            match c.term(at) {
                Some(TerminatorKind::Drop {
                    place: root,
                    target,
                    replace: false,
                    ..
                }) if root.as_local() == Some(local) && target.start_location() == q => {
                    arrivals.insert(at);
                }
                Some(TerminatorKind::Drop {
                    place: other,
                    replace: false,
                    ..
                }) if other.local != local && other.local != RETURN_PLACE => work.push(at),
                Some(
                    TerminatorKind::Goto { .. }
                    | TerminatorKind::FalseEdge { .. }
                    | TerminatorKind::FalseUnwind { .. },
                ) => work.push(at),
                None if matches!(c.mir[at.block].statements[at.statement_index].kind,
                    StatementKind::StorageDead(x) if x != local && x != RETURN_PLACE) =>
                {
                    work.push(at)
                }
                None if matches!(
                    c.mir[at.block].statements[at.statement_index].kind,
                    StatementKind::Nop
                ) =>
                {
                    work.push(at)
                }
                _ => return None,
            }
        }
        if !any {
            return None;
        }
    }
    if arrivals != direct_drops(c.mir, local) || !arrivals.remove(&site) {
        return None;
    }
    let mut early = BTreeSet::new();
    for other in arrivals {
        let writes = c.retiring_sites(other, Some)?;
        if writes.is_empty() || !recheck::must_visit(c.mir, other.block, end.block) {
            return None;
        }
        for (_, _, write) in writes {
            if !recheck::must_visit(c.mir, write.block, other.block) {
                return None;
            }
            early.insert(write);
        }
    }
    if !recheck::must_visit(c.mir, site.block, end.block) {
        return None;
    }
    Some((end, early.into_iter().collect()))
}

// The second record is at Drop, the first at Return. An identical
// display name or a neighboring row is not sufficient evidence.
pub(super) fn share_argument_boundary(end: &Proven, empty: &Proven) -> Option<templates::Phrase> {
    let (stop, earlier) = empty.execution.argument_end.as_deref()?;
    let Fact::StorageEnd {
        place,
        parameter: true,
        initialized: Some(true),
    } = end.fact()
    else {
        return None;
    };
    let Fact::NoPayload {
        place: held,
        subject,
        checked: true,
        known: None,
        variant: None,
        boxed: false,
        ..
    } = empty.fact()
    else {
        return None;
    };
    if end.domain().body != empty.domain().body
        || end.node() != empty.node()
        || end.domain().witness != MarkWitness::Point(Cut::At(*stop))
        || empty.domain().witness == end.domain().witness
        || held != place
        || subject != &place.id
        || !subject.projection.is_empty()
        || !empty.execution.moved_string
        || [end, empty].iter().any(|p| {
            p.capture().is_some()
                || p.expansion.is_some()
                || p.arm().is_some()
                || p.cue().is_some()
                || p.contrast.is_some()
                || p.both.is_some()
                || p.approach.is_some()
                || p.departure.is_some()
                || templates::prefix(p).is_some()
                || p.execution.poll.is_some()
                || p.execution.phrase.is_some()
                || !p.execution.drop_regions.is_empty()
                || !p.execution.early_exits.is_empty()
        })
    {
        return None;
    }
    Some(templates::Phrase::ArgumentPayload {
        end: *stop,
        earlier: earlier.clone(),
    })
}
