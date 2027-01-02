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
}

pub(super) type Subjects = BTreeMap<Local, Subject>;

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
    for bb in b.basic_blocks.iter().filter(|bb| !bb.is_cleanup) {
        let t = bb.terminator();
        let T::SwitchInt { discr, .. } = &t.kind else {
            continue;
        };
        let end = bb
            .statements
            .len()
            .checked_sub(usize::from(matches!(discr, Operand::Move(_))))
            .unwrap_or(0);
        let [.., start, definition, mention] = &bb.statements[..end] else {
            continue;
        };
        let S::PlaceMention(p) = &mention.kind else {
            continue;
        };
        let Some(local) = p.as_local() else { continue };
        let d = &b.local_decls[local];
        if local.index() <= b.arg_count || d.is_user_variable() || !d.ty.is_ref() {
            continue;
        }
        let at = mention.source_info.span;
        let bad = (Branch, at);
        let S::Assign(pair) = &definition.kind else {
            return Err(bad);
        };
        let Rvalue::Ref(_, kind, place) = pair.1 else {
            return Err(bad);
        };
        if !matches!(start.kind,S::StorageLive(l) if l==local)
            || definition.source_info.span != at
            || start.source_info.span != at
            || d.source_info.span != at
            || !at.at_least_rust_2024()
            || at.from_expansion()
            || pair.0.as_local() != Some(local)
            || !matches!(
                access(kind, place, at)?.kind,
                crate::steps::history::BorrowKind::Shared
                    | crate::steps::history::BorrowKind::Mutable
            )
        {
            return Err(bad);
        }
        let site = file.written(at)?;
        let subject = Subject {
            at: site,
            end: site,
            operator: operator(file, site).ok_or(bad)?,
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
            S::StorageLive(l) if result.contains_key(&l) && !live.insert(l) => {
                return Err((Branch, s.source_info.span))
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
    if dead != live {
        return Err((Branch, b.span));
    }
    Ok(result)
}

// Check each itinerary separately. A successful and a failed if let
// have two different exits at the very same closing brace.
pub(super) fn verify(b: &Body<'_>, subjects: &Subjects, routes: &flow::Routes) -> Check<()> {
    let mut starts = BTreeMap::new();
    let mut remaining: BTreeSet<_> = subjects.keys().copied().collect();
    for (&bb, switch) in &routes.switches {
        let Some(test) = &switch.matching else {
            continue;
        };
        let Some(access) = &test.through else {
            continue;
        };
        let local = access.pointer;
        if b.local_decls[local].is_user_variable() || local.index() <= b.arg_count {
            continue;
        }
        let Some(slot) = subjects.get(&local) else {
            return Err((Branch, test.span));
        };
        if slot.at != switch.test
            || access.explicit
            || !remaining.remove(&local)
            || starts.insert(bb, local).is_some()
        {
            return Err((Branch, test.span));
        }
    }
    if !remaining.is_empty() {
        return Err((Branch, b.span));
    }
    if subjects.is_empty() {
        return Ok(());
    }
    for path in routes.paths.iter() {
        let mut pending = BTreeSet::new();
        for &n in &path.value {
            let bb = mir::BasicBlock::from_usize(n);
            for s in &b[bb].statements {
                if let S::StorageDead(l) = s.kind {
                    if subjects.contains_key(&l) && !pending.remove(&l) {
                        return Err((Branch, s.source_info.span));
                    }
                }
            }
            if let Some(&l) = starts.get(&bb) {
                if !pending.insert(l) {
                    return Err((Branch, b.span));
                }
            }
        }
        if !pending.is_empty() {
            return Err((Branch, b.span));
        }
    }
    Ok(())
}
