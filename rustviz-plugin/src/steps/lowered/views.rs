//! The private part of a borrowed argument is a linear chain. There
//! is one standard dereference followed by a reborrow, and that result
//! has exactly one user in an ordinary call.
use super::*;
use crate::steps::history::{BorrowKind, View, Views};
use mir::{Local, Location};
use rustc_span::sym;

#[derive(Default)]
pub(in crate::steps) struct Program {
    pub calls: BTreeMap<Location, (Local, Local)>,
    pub arguments: BTreeMap<Location, Views>,
    pub reborrows: BTreeSet<Location>,
    pub inputs: BTreeSet<Location>,
    pub private: BTreeMap<Local, Local>,
    pub storage: BTreeSet<Location>,
}

impl Program {
    pub(super) fn read<'tcx>(
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        path: &[Location],
        uses: &BTreeMap<Local, Vec<Location>>,
    ) -> Check<Self> {
        let mut out = Self::default();
        for &loc in path {
            if b.terminator_loc(loc.block) != loc {
                continue;
            }
            let T::Call {
                func: Operand::Constant(f),
                args,
                destination,
                target: Some(_),
                call_source: mir::CallSource::OverloadedOperator,
                ..
            } = &b[loc.block].terminator().kind
            else {
                continue;
            };
            let ty::FnDef(id, params) = *f.const_.ty().kind() else {
                continue;
            };
            let mutable = match tcx.trait_of_assoc(id) {
                Some(t) if Some(t) == tcx.lang_items().deref_trait() => false,
                Some(t) if Some(t) == tcx.lang_items().deref_mut_trait() => true,
                _ => continue,
            };
            let at = b.source_info(loc).span;
            let bad = (Call, at);
            let [arg] = &args[..] else { return Err(bad) };
            let Operand::Move(pointer) = arg.node else {
                return Err(bad);
            };
            let input = pointer.as_local().ok_or(bad)?;
            let output = destination.as_local().ok_or(bad)?;
            let ty::Ref(_, owner, m) = *b.local_decls[input].ty.kind() else {
                return Err(bad);
            };
            let ty::Ref(_, target, n) = *b.local_decls[output].ty.kind() else {
                return Err(bad);
            };
            let ty::Adt(adt, arguments) = *owner.kind() else {
                return Err(bad);
            };
            if at.from_expansion()
                || id.is_local()
                || m.is_mut() != mutable
                || n != m
                || params.len() != 1
                || !params[0].as_type().is_some_and(|t| same(tcx, t, owner))
            {
                return Err(bad);
            }
            let view = match *target.kind() {
                ty::Str if !mutable && Some(adt.did()) == tcx.lang_items().string() => View::Text,
                ty::Slice(item)
                    if tcx.is_diagnostic_item(sym::Vec, adt.did())
                        && same(tcx, arguments.type_at(0), item) =>
                {
                    if mutable {
                        View::MutableSlice
                    } else {
                        View::Slice
                    }
                }
                _ => return Err(bad),
            };

            let stmt = |l: Location| {
                b[l.block]
                    .statements
                    .get(l.statement_index)
                    .map(|s| &s.kind)
            };
            let mut lifetime = |local: Local| -> Check<(Location, Location)> {
                let &[live, set, use_at, dead] = uses.get(&local).ok_or(bad)?.as_slice() else {
                    return Err(bad);
                };
                if local.index() <= b.arg_count
                    || b.local_decls[local].is_user_variable()
                    || !matches!(stmt(live),Some(S::StorageLive(l)) if *l==local)
                    || !matches!(stmt(dead),Some(S::StorageDead(l)) if *l==local)
                {
                    return Err(bad);
                }
                out.storage.extend([live, dead]);
                Ok((set, use_at))
            };

            // Even the input is a fresh pointer to a checked public or
            // temporary place. Preserve its loan as a separate obligation.
            let (given, first) = lifetime(input)?;
            let Some(S::Assign(address)) = stmt(given) else {
                return Err(bad);
            };
            let Rvalue::Ref(_, kind, p) = address.1 else {
                return Err(bad);
            };
            let borrowed = access(kind, p, at)?;
            if first != loc
                || address.0.as_local() != Some(input)
                || borrowed.kind
                    != if mutable {
                        BorrowKind::Mutable
                    } else {
                        BorrowKind::Shared
                    }
                || !out.inputs.insert(given)
            {
                return Err(bad);
            }

            let (set, reborrow) = lifetime(output)?;
            let Some(S::Assign(pair)) = stmt(reborrow) else {
                return Err(bad);
            };
            let Rvalue::Ref(_, kind, p) = pair.1 else {
                return Err(bad);
            };
            let mode = access(kind, p, at)?;
            if set != loc
                || p.local != output
                || !mode.through
                || mode.kind
                    != if mutable {
                        BorrowKind::Reserved
                    } else {
                        BorrowKind::Shared
                    }
                || !out.reborrows.insert(reborrow)
            {
                return Err(bad);
            }
            let final_pointer = pair.0.as_local().ok_or(bad)?;
            let (set, send) = lifetime(final_pointer)?;
            if set != reborrow
                || b.terminator_loc(send.block) != send
                || !same(
                    tcx,
                    b.local_decls[output].ty,
                    b.local_decls[final_pointer].ty,
                )
            {
                return Err(bad);
            }
            let T::Call { args, .. } = &b[send.block].terminator().kind else {
                return Err(bad);
            };
            let i = args
                .iter()
                .position(|a| {
                    matches!(a.node,Operand::Move(p)
                if p.as_local()==Some(final_pointer))
                })
                .ok_or(bad)?;
            if out.calls.insert(loc, (input, output)).is_some()
                || out
                    .arguments
                    .entry(send)
                    .or_default()
                    .insert(i, view)
                    .is_some()
                || out.private.insert(output, input).is_some()
                || out.private.insert(final_pointer, input).is_some()
            {
                return Err(bad);
            }
        }
        if out.calls.keys().any(|loc| out.arguments.contains_key(loc)) {
            return Err((Call, b.span));
        }
        Ok(out)
    }
}
