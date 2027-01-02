//! Preserve every installation, including into an anonymous local.
//! Their order and multiplicities are checked again at replay, using
//! the actual operand chains and reserve locations on each walk.
use super::*;
use mir::{Local, Location};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::steps) struct Definition {
    pub at: Location,
    pub target: Local,
    pub value: Source,
    pub fields: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::steps) enum Source {
    Address(Local),
    Through(Local),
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
    paths.try_map(|p| {
        let mut written = b.args_iter().collect::<BTreeSet<_>>();
        let mut visited = BTreeSet::new();
        let mut word = Vec::new();
        for &n in &p.value {
            if !visited.insert(n) {
                return Err((Cycle, b.span));
            }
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
                let at = Location {
                    block,
                    statement_index,
                };
                let mut fields = vec![];
                let value = match &a.1 {
                    Rvalue::Ref(_, _, place) => {
                        let mut base = Source::Address(place.local);
                        for (pos, p) in place.projection.iter().enumerate() {
                            match p {
                                mir::ProjectionElem::Deref if pos == 0 => {
                                    base = Source::Through(place.local)
                                }
                                mir::ProjectionElem::Field(index, _) => fields.push(index.index()),
                                mir::ProjectionElem::Downcast(_, index) => {
                                    fields.push(index.index())
                                }
                                _ => return Err((Projection, span)),
                            }
                        }
                        base
                    }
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
                    Source::Copy(src) | Source::Move(src) | Source::Through(src)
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
                word.push(Definition {
                    at,
                    target,
                    value,
                    fields,
                });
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
                        fields: vec![],
                    });
                }
            }
        }
        if b.return_ty().is_ref() && !written.contains(&mir::RETURN_PLACE) {
            return Err((MissingSource, b.span));
        }
        Ok(word)
    })
}
