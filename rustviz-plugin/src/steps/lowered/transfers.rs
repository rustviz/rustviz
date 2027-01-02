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
    Element(Local),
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
        let install = |written: &mut BTreeSet<Local>, target, span| {
            // Only an editable binding can get another value. In
            // particular a replayed private arm or return is an error.
            if !written.insert(target)
                && (target == mir::RETURN_PLACE
                    || target.index() > b.arg_count && !b.local_decls[target].is_user_variable())
            {
                return Err((ChangedOperand, span));
            }
            Ok(())
        };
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
                let value = if let Some(read) = indexing::read(b, &a.1) {
                    Source::Element(read.local)
                } else {
                    match &a.1 {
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
                    }
                };
                // Even a private result local must be supplied
                // before it is read, on this very walk.
                match value {
                    Source::Copy(src)
                    | Source::Element(src)
                    | Source::Move(src)
                    | Source::Through(src)
                    | Source::Field(src, _)
                        if !written.contains(&src) =>
                    {
                        return Err((MissingSource, span));
                    }
                    _ => {}
                }
                install(&mut written, target, span)?;
                word.push(Definition { at, target, value });
            }
            let term = b[block].terminator();
            if let T::Call { destination, .. } = term.kind {
                if let Some(target) = destination
                    .as_local()
                    .filter(|&t| b.local_decls[t].ty.is_ref() && !forms.private.contains_key(&t))
                {
                    install(&mut written, target, term.source_info.span)?;
                    word.push(Definition {
                        at: b.terminator_loc(block),
                        target,
                        value: Source::Call,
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
