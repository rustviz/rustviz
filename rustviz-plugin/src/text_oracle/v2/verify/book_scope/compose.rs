//! At the physical mark, bind only complete groups. Keep each proof,
//! including the earlier partial move and the two option edges.
use super::*;
use templates::Phrase;

fn candidate(p: &Proven) -> Option<&Candidate> {
    p.execution.book_scope.as_deref()
}

fn simple(p: &Proven) -> bool {
    p.execution.phrase.is_none()
        && p.arm.is_none()
        && p.cue.is_none()
        && p.contrast.is_none()
        && p.both.is_none()
        && p.approach.is_none()
        && p.execution.early_exits.is_empty()
        && p.capture.is_none()
        && p.expansion.is_none()
        && templates::prefix(p).is_none()
}

fn set(p: &mut Proven, words: Detail, evidence: &str) {
    p.evidence.push_str(" | ");
    p.evidence.push_str(evidence);
    p.execution.phrase = Some(Phrase::Scope(Box::new(words)));
}

fn partial(proofs: &mut [Proven], i: usize, j: usize) -> Option<()> {
    let (drop, end) = (&proofs[i], &proofs[j]);
    let w = candidate(drop)?;
    let Fact::Drop {
        place,
        decision: DropDecision::Partial { parts },
        ..
    } = drop.fact()
    else {
        return None;
    };
    let Fact::StorageEnd {
        place: other,
        parameter: false,
        initialized: Some(true),
    } = end.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::At(stop)) = end.domain.witness else {
        return None;
    };
    if !matches!(w.detail, Detail::Remaining)
        || !parts.moved
        || place != other
        || !simple(drop)
        || !simple(end)
        || w.partner != Some(stop)
        || drop.execution.scope_end != Some(stop)
    {
        return None;
    }
    let evidence = w.evidence.clone();
    set(&mut proofs[i], Detail::Remaining, &evidence);
    set(&mut proofs[j], Detail::End, &evidence);
    // State the scope boundary before describing the final contents
    // only on this two-proof mark. The MIR order is unchanged.
    proofs.swap(i, j);
    Some(())
}

fn tuple(proofs: &mut [Proven], i: usize, j: usize) -> Option<()> {
    let (all, part) = (&proofs[i], &proofs[j]);
    let w = candidate(all)?;
    let Detail::Pair {
        first,
        left,
        last,
        right,
    } = &w.detail
    else {
        return None;
    };
    let Fact::FieldsMoved { place, .. } = all.fact() else {
        return None;
    };
    let Fact::PartTaken {
        place: other,
        part: x,
        temporary: false,
        some_pair: None,
    } = part.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::AfterNormal(a)) = part.domain.witness else {
        return None;
    };
    if !simple(all) || !simple(part) || place != other || x != first || Some(a) != w.partner {
        return None;
    }
    let lead = Detail::First {
        part: first.clone(),
        destination: left.clone(),
    };
    let tail = Detail::Last {
        part: last.clone(),
        destination: right.clone(),
    };
    let evidence = w.evidence.clone();
    set(&mut proofs[i], tail, &evidence);
    set(&mut proofs[j], lead, &evidence);
    // Only the cut after the last move justifies loss of both fields.
    proofs.swap(i, j);
    Some(())
}

fn option(proofs: &mut [Proven], i: usize, j: usize, k: usize) -> Option<()> {
    let (end, present, absent) = (&proofs[i], &proofs[j], &proofs[k]);
    let Fact::StorageEnd {
        place,
        parameter: true,
        initialized: Some(true),
    } = end.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::At(stop)) = end.domain.witness else {
        return None;
    };
    let (a, b) = (candidate(present)?, candidate(absent)?);
    let (first, success) = present.arm()?;
    let (other, early) = absent.arm()?;
    if !simple(end)
        || !matches!(a.detail, Detail::Present { .. })
        || !matches!(b.detail, Detail::Absent { .. })
        || !matches!(present.execution.phrase, Some(Phrase::EmptyArgument))
        || absent.execution.phrase.is_some()
        || first != other
        || success == early
        || ![present, absent]
            .iter()
            .all(|p| matches!(p.fact(),Fact::NoPayload{place:x,..} if x==place))
        || a.partner != Some(stop)
        || b.partner != Some(stop)
    {
        return None;
    }
    let (yes, no) = (a.detail.clone(), b.detail.clone());
    let evidence = format!("both paths to {stop:?}: {} | {}", a.evidence, b.evidence);
    set(&mut proofs[j], yes, &evidence);
    set(&mut proofs[k], no, &evidence);
    Some(())
}

// A partial drop still certifies the exit of a separate scalar
// component, even though the retained field uses grouped wording.
pub(in super::super::super) fn component_parent(p: &Proven) -> bool {
    matches!(&p.execution.phrase, Some(Phrase::Scope(role)) if **role == Detail::Remaining)
}

pub(in super::super::super) fn arrange(nodes: &[roxmltree::Node<'_, '_>], proofs: &mut [Proven]) {
    let mut groups: BTreeMap<usize, Vec<usize>> = proofs
        .iter()
        .filter(|p| {
            candidate(p).is_some() && nodes[p.node()].attribute("data-rv-kind") == Some("dot")
        })
        .map(|p| (p.node(), Vec::new()))
        .collect();
    if groups.is_empty() {
        return;
    }
    for (i, p) in proofs.iter().enumerate() {
        if let Some(g) = groups.get_mut(&p.node()) {
            g.push(i)
        }
    }
    for g in groups.values() {
        let owner = proofs[g[0]].domain.body.def_index();
        if !g
            .iter()
            .all(|&i| proofs[i].domain.body.def_index() == owner)
        {
            continue;
        }
        match g.as_slice() {
            &[i] if simple(&proofs[i]) => {
                let Some(w) = candidate(&proofs[i]) else {
                    continue;
                };
                if matches!(
                    w.detail,
                    Detail::Receiver { .. } | Detail::Handle(_) | Detail::Sibling { .. }
                ) {
                    let (detail, evidence) = (w.detail.clone(), w.evidence.clone());
                    set(&mut proofs[i], detail, &evidence)
                }
            }
            &[i, j] => {
                partial(proofs, i, j).or_else(|| tuple(proofs, i, j));
            }
            &[i, j, k] => {
                option(proofs, i, j, k);
            }
            _ => {}
        }
    }
}
