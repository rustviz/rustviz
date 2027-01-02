//! Recover the subject slots which have no debug name. Reading the
//! header does not discharge its assignment, either use in the test,
//! or a single later access. They go through the instruction checks.
use super::*;
use mir::Local;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};

pub(in crate::steps) struct Subject {
    pub at: Site,
    pub end: Site,
    pub operator: Site,
    pub order: usize,
    decision: mir::BasicBlock,
}

pub(in crate::steps) type Subjects = BTreeMap<Local, Subject>;

fn operator(file: &File, at: Site) -> Option<Site> {
    let mut p = at.start;
    for t in tokenize(file.snippet(at), FrontmatterAllowed::No) {
        match t.kind {
            K::OpenParen | K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => {
                p += t.len as usize
            }
            K::And => return file.range(p, p + 1),
            _ => return None,
        }
    }
    None
}

pub(super) fn read(file: &File, b: &Body<'_>) -> Check<Subjects> {
    let mut result = Subjects::new();
    // An owned expression whose only use is dispatch still
    // belongs to the compact whole-result rule. A projection,
    // move, copy or borrow furnishing any binding opens it.
    let mut opened = BTreeSet::new();
    for s in b
        .basic_blocks
        .iter()
        .filter(|bb| !bb.is_cleanup)
        .flat_map(|bb| &bb.statements)
    {
        let S::Assign(pair) = &s.kind else { continue };
        if pair
            .0
            .as_local()
            .is_none_or(|l| !b.local_decls[l].is_user_variable())
        {
            continue;
        }
        if let Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Ref(_, _, p) = pair.1 {
            opened.insert(p.local);
        }
    }
    for (decision, bb) in b
        .basic_blocks
        .iter_enumerated()
        .filter(|(_, bb)| !bb.is_cleanup)
    {
        let t = bb.terminator();
        let T::SwitchInt { discr, .. } = &t.kind else {
            continue;
        };
        let end = bb
            .statements
            .len()
            .checked_sub(usize::from(matches!(discr, Operand::Move(_))))
            .unwrap_or(0);
        let [prefix @ .., mention] = &bb.statements[..end] else {
            continue;
        };
        let S::PlaceMention(p) = &mention.kind else {
            continue;
        };
        let Some(local) = p.as_local() else { continue };
        let d = &b.local_decls[local];
        if local.index() <= b.arg_count
            || d.is_user_variable()
            || (!d.ty.is_ref() && !opened.contains(&local))
        {
            continue;
        }
        let at = mention.source_info.span;
        let bad = (Branch, at);
        if d.source_info.span != at || !at.at_least_rust_2024() || at.from_expansion() {
            return Err(bad);
        }
        let site = file.written(at)?;
        let operator = if d.ty.is_ref() {
            let [.., start, definition] = prefix else {
                return Err(bad);
            };
            let S::Assign(pair) = &definition.kind else {
                return Err(bad);
            };
            let Rvalue::Ref(_, kind, place) = pair.1 else {
                return Err(bad);
            };
            if !matches!(start.kind,S::StorageLive(l) if l==local)
                || definition.source_info.span != at
                || start.source_info.span != at
                || pair.0.as_local() != Some(local)
                || !matches!(
                    access(kind, place, at)?.kind,
                    crate::steps::history::BorrowKind::Shared
                        | crate::steps::history::BorrowKind::Mutable
                )
            {
                return Err(bad);
            }
            operator(file, site).ok_or(bad)?
        } else {
            let end = file.final_token(site);
            if !d.mutability.is_mut() {
                return Err(bad);
            }
            end
        };
        let subject = Subject {
            at: site,
            end: site,
            operator,
            decision,
            order: file.written(t.source_info.span)?.start,
        };
        if result.insert(local, subject).is_some() {
            return Err(bad);
        }
    }
    if result.is_empty() {
        return Ok(result);
    }
    let mut live = BTreeSet::new();
    let mut dead = BTreeSet::new();
    for s in b
        .basic_blocks
        .iter()
        .filter(|bb| !bb.is_cleanup)
        .flat_map(|bb| &bb.statements)
    {
        match s.kind {
            S::StorageLive(l) if result.contains_key(&l) => {
                if !live.insert(l) || file.written(s.source_info.span)? != result[&l].at {
                    return Err((Branch, s.source_info.span));
                }
            }
            S::StorageDead(l) => {
                let Some(entry) = result.get_mut(&l) else {
                    continue;
                };
                let end = file.written(s.source_info.span)?;
                if end.end <= entry.at.end || !dead.insert(l) && end != entry.end {
                    return Err((Branch, s.source_info.span));
                }
                entry.end = end;
            }
            _ => (),
        }
    }
    if dead != live || live.len() != result.len() {
        return Err((Branch, b.span));
    }
    Ok(result)
}

// Check each itinerary separately. A successful and a failed if let
// have two different exits at the very same closing brace.
pub(super) fn verify(b: &Body<'_>, subjects: &Subjects, routes: &flow::Routes) -> Check<()> {
    let mut starts = BTreeMap::new();
    for (&local, slot) in subjects {
        let Some(switch) = routes.switches.get(&slot.decision) else {
            return Err((Branch, b.span));
        };
        let test = switch.matching.as_ref().ok_or((Branch, b.span))?;
        if slot.at != switch.test
            || starts.insert(slot.decision, local).is_some()
            || match &test.through {
                Some(p) => p.pointer != local || p.explicit || !b.local_decls[local].ty.is_ref(),
                None => b.local_decls[local].ty.is_ref(),
            }
        {
            return Err((Branch, test.span));
        }
    }
    for (&bb, switch) in &routes.switches {
        let Some(test) = &switch.matching else {
            continue;
        };
        let Some(access) = &test.through else {
            continue;
        };
        let local = access.pointer;
        if !b.local_decls[local].is_user_variable()
            && local.index() > b.arg_count
            && starts.get(&bb) != Some(&local)
        {
            return Err((Branch, test.span));
        }
    }
    if subjects.is_empty() {
        return Ok(());
    }
    // Storage and initialization can be in earlier blocks.
    // On each visit require the entire sequence, including
    // when the subject has no drop and is never projected.
    #[derive(Copy, Clone, Eq, PartialEq)]
    enum Phase {
        Empty,
        Ready,
        Tested,
    }
    for path in routes.paths.iter() {
        let mut live = BTreeMap::new();
        for &n in &path.value {
            let bb = mir::BasicBlock::from_usize(n);
            for s in &b[bb].statements {
                let bad = (Branch, s.source_info.span);
                match &s.kind {
                    S::StorageLive(l) if subjects.contains_key(l) => {
                        if live.insert(*l, Phase::Empty).is_some() {
                            return Err(bad);
                        }
                    }
                    S::Assign(a)
                        if a.0.projection.is_empty() && subjects.contains_key(&a.0.local) =>
                    {
                        if live.insert(a.0.local, Phase::Ready) != Some(Phase::Empty) {
                            return Err(bad);
                        }
                    }
                    S::StorageDead(l) if subjects.contains_key(l) => {
                        if live.remove(l) != Some(Phase::Tested) {
                            return Err(bad);
                        }
                    }
                    _ => {}
                }
            }
            let term = b[bb].terminator();
            let bad = (Branch, term.source_info.span);
            if let T::Call { destination, .. } = term.kind {
                if destination.projection.is_empty()
                    && subjects.contains_key(&destination.local)
                    && live.insert(destination.local, Phase::Ready) != Some(Phase::Empty)
                {
                    return Err(bad);
                }
            }
            if let Some(&l) = starts.get(&bb) {
                if live.insert(l, Phase::Tested) != Some(Phase::Ready) {
                    return Err(bad);
                }
            }
        }
        if !live.is_empty() {
            return Err((Branch, b.span));
        }
    }
    Ok(())
}
