//! Preserve every installation, including into an anonymous local.
//! Their order and multiplicities are checked again at replay, using
//! the actual operand chains and reserve locations on each walk.
use super::*;
use mir::{Local, Location};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::steps) struct Definition {
    pub at: Location,
    pub target: Local,
    pub value: Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::steps) enum Source {
    Address(Local),
    Through(Local),
    Field(Local, usize),
    Call,
    Copy(Local),
    Move(Local),
    Literal,
}

pub(super) fn read(
    b: &Body<'_>,
    paths: &Paths<Vec<usize>>,
    forms: &Formats,
) -> Check<Paths<Vec<Definition>>> {
    // An entry starts with just the definitions supplied on
    // every way into it. A cycle cannot supply its own first
    // use. After discovery each incoming set only shrinks.
    // Replay will still require the *actual* supplying receipt.
    let pieces: Vec<_> = paths.entries().collect();
    let mut incoming = vec![None; pieces.len()];
    incoming[0] = Some(b.args_iter().collect::<BTreeSet<_>>());
    let mut pending = BTreeSet::from([0]);
    let mut words = BTreeMap::new();
    while let Some(entry) = pending.pop_first() {
        let (tree, exits) = pieces[entry];
        for (i, (path, &exit)) in tree.iter().zip(exits).enumerate() {
            let mut written = incoming[entry].clone().ok_or((MissingSource, b.span))?;
            let word = follow(b, &path.value, forms, &mut written)?;
            words.insert((entry, i), word);
            if let Some(target) = exit {
                match &mut incoming[target] {
                    None => {
                        incoming[target] = Some(written);
                        pending.insert(target);
                    }
                    Some(old) => {
                        let n = old.len();
                        old.retain(|l| written.contains(l));
                        if old.len() != n {
                            pending.insert(target);
                        }
                    }
                }
            } else if b.return_ty().is_ref() && !written.contains(&mir::RETURN_PLACE) {
                return Err((MissingSource, b.span));
            }
        }
    }
    let mut words = words.into_values();
    paths.try_map(|_| words.next().ok_or((MissingSource, b.span)))
}

fn follow(
    b: &Body<'_>,
    path: &[usize],
    forms: &Formats,
    written: &mut BTreeSet<Local>,
) -> Check<Vec<Definition>> {
    let mut visited = BTreeSet::new();
    let mut word = Vec::new();
    for &n in path {
        if !visited.insert(n) {
            return Err((Cycle, b.span));
        }
        let block = mir::BasicBlock::from_usize(n);
        for (statement_index, stmt) in b[block].statements.iter().enumerate() {
            if let S::StorageLive(l) | S::StorageDead(l) = stmt.kind {
                written.remove(&l);
            }
            let S::Assign(a) = &stmt.kind else { continue };
            let Some(target) = a.0.as_local() else {
                continue;
            };
            if !b.local_decls[target].ty.is_ref() || forms.private.contains_key(&target) {
                continue;
            }
            let span = stmt.source_info.span;
            let at = Location {
                block,
                statement_index,
            };
            let value = match &a.1 {
                Rvalue::Ref(_, _, place) => match place.projection.as_ref() {
                    [] => Source::Address(place.local),
                    [mir::ProjectionElem::Deref] => Source::Through(place.local),
                    [mir::ProjectionElem::Deref, mir::ProjectionElem::Field(index, _)] => {
                        Source::Field(place.local, index.index())
                    }
                    _ => return Err((Projection, span)),
                },
                Rvalue::Use(Operand::Move(p)) => {
                    Source::Move(p.as_local().ok_or((Projection, span))?)
                }
                Rvalue::Use(Operand::Copy(p)) => {
                    Source::Copy(p.as_local().ok_or((Projection, span))?)
                }
                Rvalue::Use(Operand::Constant(_)) => Source::Literal,
                _ => return Err((Expression, span)),
            };
            // Even a private result local must be supplied
            // before it is read, on this very walk.
            match value {
                Source::Copy(src)
                | Source::Move(src)
                | Source::Through(src)
                | Source::Field(src, _)
                    if !written.contains(&src) =>
                {
                    return Err((MissingSource, span));
                }
                _ => {}
            }
            // Reassignment is legal for a binding. The return place
            // still has exactly one supplier on the chosen walk.
            if !written.insert(target) && target == mir::RETURN_PLACE {
                return Err((ChangedOperand, span));
            }
            word.push(Definition { at, target, value });
        }
        let term = b[block].terminator();
        if let T::Call { destination, .. } = term.kind {
            if let Some(target) = destination
                .as_local()
                .filter(|&t| b.local_decls[t].ty.is_ref() && !forms.private.contains_key(&t))
            {
                if !written.insert(target) && target == mir::RETURN_PLACE {
                    return Err((ChangedOperand, term.source_info.span));
                }
                word.push(Definition {
                    at: b.terminator_loc(block),
                    target,
                    value: Source::Call,
                });
            }
        }
    }
    Ok(word)
}
