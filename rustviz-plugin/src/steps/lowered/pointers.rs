//! The only outer pointer we can hide is a shared address
//! consumed by one call. Recover its entire history backwards
//! from that argument, including any builtin shared reborrow.
use super::*;
use crate::steps::history::{View, Views};
use mir::{visit::Visitor, Local, Location};
use rustc_borrowck::consumers::BodyWithBorrowckFacts;

#[derive(Default)]
pub(in crate::steps) struct Program {
    // The inner pointer local, or None for a checked promotion.
    pub locals: BTreeMap<Local, Option<Local>>,
    pub saved: BTreeMap<Location, Local>,
    pub definitions: BTreeSet<Location>,
    pub promotions: BTreeSet<Location>,
    pub constants: BTreeMap<Location, crate::steps::arithmetic::promoted::Promotion>,
}

pub(super) fn nested(t: Ty<'_>) -> bool {
    matches!(*t.kind(),ty::Ref(_,inner,m) if !m.is_mut() && inner.is_ref())
}

impl Program {
    pub(super) fn read<'tcx>(
        tcx: TyCtxt<'tcx>,
        file: &File,
        facts: &BodyWithBorrowckFacts<'tcx>,
        path: &[Location],
        formats: &Formats,
        uses: &BTreeMap<Local, Vec<Location>>,
        arguments: &mut BTreeMap<Location, Views>,
        storage: &mut temporaries::Storage,
    ) -> Check<Self> {
        let b = &facts.body;
        let mut result = Self::default();
        let mut ends = vec![];
        for &loc in path {
            let bb = &b[loc.block];
            if b.terminator_loc(loc.block) != loc || formats.steps.contains_key(&loc) {
                continue;
            }
            if let T::Call { args, .. } = &bb.terminator().kind {
                for (index, arg) in args.iter().enumerate() {
                    if !nested(arg.node.ty(&b.local_decls, tcx)) {
                        continue;
                    }
                    let Operand::Move(p) = arg.node else {
                        return Err((UnsupportedOperand, arg.span));
                    };
                    let local = p.as_local().ok_or((Projection, arg.span))?;
                    if !formats.private.contains_key(&local) {
                        ends.push((loc, index, local))
                    }
                }
            }
        }
        let stmt = |l: Location| {
            b[l.block]
                .statements
                .get(l.statement_index)
                .map(|s| &s.kind)
        };
        let private = |l: Local| l.index() > b.arg_count && !b.local_decls[l].is_user_variable();
        for (call, index, operand) in ends {
            let bad = (UnsupportedValue, b.source_info(call).span);
            let mut chain = vec![];
            let mut local = operand;
            let mut send = call;
            let (owner, view) = loop {
                if !private(local) || !nested(b.local_decls[local].ty) {
                    return Err(bad);
                }
                let steps = uses.get(&local).ok_or(bad)?.as_slice();
                let set = match steps {
                    &[_, _, take, _, ..] if take == send => {
                        storage.address(b, uses, local, b.source_info(call).span)?.1
                    }
                    &[set, take] if take == send => set,
                    _ => return Err(bad),
                };
                let Some(S::Assign(a)) = stmt(set) else {
                    return Err(bad);
                };
                if a.0.as_local() != Some(local) {
                    return Err(bad);
                }
                chain.push(local);
                match &a.1 {
                    Rvalue::Ref(_, mir::BorrowKind::Shared, p) if steps.len() >= 4 => {
                        if !result.definitions.insert(set) {
                            return Err(bad);
                        }
                        if matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref]) {
                            if !same(tcx, b.local_decls[local].ty, b.local_decls[p.local].ty) {
                                return Err(bad);
                            }
                            local = p.local;
                            send = set;
                            continue;
                        }
                        let owner = p.as_local().ok_or(bad)?;
                        if !b.local_decls[owner].ty.is_ref() {
                            return Err(bad);
                        }
                        if !private(owner) {
                            break (Some(owner), View::Pointer);
                        }
                        let (_, fill, take) =
                            storage.address(b, uses, owner, b.source_info(call).span)?;
                        let supplied = match stmt(fill) {
                            Some(S::Assign(inner)) => {
                                inner.0.as_local() == Some(owner)
                                    && matches!(
                                        inner.1,
                                        Rvalue::Ref(..) | Rvalue::Use(Operand::Copy(_))
                                    )
                            }
                            None => matches!(b[fill.block].terminator().kind,
                                T::Call { destination, target:Some(_), .. } if destination.as_local()==Some(owner)),
                            _ => false,
                        };
                        if take != set || !supplied || result.saved.insert(set, owner).is_some() {
                            return Err(bad);
                        }
                        break (Some(owner), View::SavedPointer);
                    }
                    Rvalue::Use(Operand::Constant(c)) if steps.len() == 2 && chain.len() >= 2 => {
                        let view = if let Some(p) =
                            crate::steps::arithmetic::promoted::Promotion::read(
                                tcx,
                                file,
                                facts,
                                set,
                                send,
                                local,
                                crate::steps::arithmetic::promoted::Address::Pointer,
                            ) {
                            let (site, reborrow) = p.pointer.ok_or(bad)?;
                            if result.constants.insert(set, p).is_some() {
                                return Err(bad);
                            }
                            View::PromotedAddress { site, reborrow }
                        } else {
                            promoted(tcx, file, facts, c, b.source_info(set).span)?
                        };
                        if !result.promotions.insert(set) {
                            return Err(bad);
                        }
                        break (None, view);
                    }
                    _ => return Err(bad),
                }
            };
            for l in chain {
                if result.locals.insert(l, owner).is_some() {
                    return Err(bad);
                }
            }
            if arguments
                .entry(call)
                .or_default()
                .insert(index, view)
                .is_some()
            {
                return Err(bad);
            }
        }
        for (bb, data) in b
            .basic_blocks
            .iter_enumerated()
            .filter(|(_, data)| data.is_cleanup)
        {
            let mut cleanup = temporaries::Occurrences::default();
            cleanup.visit_basic_block_data(bb, data);
            if cleanup.0.keys().any(|l| {
                result.locals.contains_key(l) || result.saved.values().any(|other| l == other)
            }) {
                return Err((Cleanup, b.span));
            }
        }
        Ok(result)
    }
}

fn promoted<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    facts: &BodyWithBorrowckFacts<'tcx>,
    operand: &mir::ConstOperand<'tcx>,
    at: Span,
) -> Check<View> {
    let bad = (UnsupportedOperand, at);
    let mir::Const::Unevaluated(u, ty) = operand.const_ else {
        return Err(bad);
    };
    let body = facts.promoted.get(u.promoted.ok_or(bad)?).ok_or(bad)?;
    if u.def != facts.body.source.def_id()
        || !u.args.is_empty()
        || operand.user_ty.is_some()
        || body.basic_blocks.len() != 1
        || body.arg_count != 0
        || !same(tcx, ty, body.return_ty())
        || body.span != at
    {
        return Err(bad);
    }
    let block = &body[mir::START_BLOCK];
    let [first, middle @ .., last] = &block.statements[..] else {
        return Err(bad);
    };
    if body.local_decls.len() != block.statements.len()
        || !matches!(block.terminator().kind, T::Return)
    {
        return Err(bad);
    }
    let (S::Assign(a), S::Assign(z)) = (&first.kind, &last.kind) else {
        return Err(bad);
    };
    let Rvalue::Use(Operand::Constant(c)) = &a.1 else {
        return Err(bad);
    };
    let Rvalue::Ref(_, mir::BorrowKind::Shared, p) = z.1 else {
        return Err(bad);
    };
    let mir::Const::Val(value @ mir::ConstValue::Slice { .. }, t) = c.const_ else {
        return Err(bad);
    };
    let at_text = first.source_info.span;
    let text_place = a.0.as_local().ok_or(bad)?;
    let borrowed = p.as_local().ok_or(bad)?;
    if !matches!(*t.kind(),ty::Ref(_,s,m) if !m.is_mut()&&s.is_str())
        || ![text_place, borrowed]
            .iter()
            .all(|&l| l != mir::RETURN_PLACE && same(tcx, t, body.local_decls[l].ty))
        || z.0.as_local() != Some(mir::RETURN_PLACE)
        || c.user_ty.is_some()
        || !at.contains(at_text)
        || !at_text.contains(c.span)
        || last.source_info.span != at
    {
        return Err(bad);
    }
    let reborrow = match middle {
        [] if text_place == borrowed => false,
        [s] if text_place != borrowed && s.source_info.span == at_text => {
            let S::Assign(mid) = &s.kind else {
                return Err(bad);
            };
            if mid.0.as_local() != Some(borrowed)
                || !matches!(mid.1,Rvalue::Ref(_,mir::BorrowKind::Shared,q)
                if q.local==text_place && matches!(q.projection.as_ref(), [mir::ProjectionElem::Deref]))
            {
                return Err(bad);
            }
            true
        }
        _ => return Err(bad),
    };
    let bytes = value.try_get_slice_bytes_for_diagnostics(tcx).ok_or(bad)?;
    let text = std::str::from_utf8(bytes).map_err(|_| bad)?.to_owned();
    Ok(View::PromotedText {
        site: file.written(at_text)?,
        text,
        reborrow,
    })
}
