//! A second definition in another arm need not be a replacement.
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
    Copy(Local),
    Move(Local),
    Literal,
}

pub(super) fn read(
    b: &Body<'_>,
    paths: &Paths<Vec<usize>>,
    forms: &Formats,
) -> Check<Paths<Vec<Definition>>> {
    paths.try_map(|p| {
        let mut written = b.args_iter().collect::<BTreeSet<_>>();
        let mut word = Vec::new();
        for &n in &p.value {
            let block = mir::BasicBlock::from_usize(n);
            for (statement_index, stmt) in b[block].statements.iter().enumerate() {
                let S::Assign(a) = &stmt.kind else { continue };
                let Some(target) = a.0.as_local() else {
                    continue;
                };
                if !b.local_decls[target].ty.is_ref() || forms.private.contains_key(&target) {
                    continue;
                }
                let span = stmt.source_info.span;
                if !written.insert(target) {
                    return Err((SecondReference, span));
                }
                let at = Location {
                    block,
                    statement_index,
                };
                let value = match &a.1 {
                    Rvalue::Ref(_, _, place) => match place.projection.as_ref() {
                        [] => Source::Address(place.local),
                        [mir::ProjectionElem::Deref] => Source::Through(place.local),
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
                word.push(Definition { at, target, value });
            }
        }
        Ok(word)
    })
}
