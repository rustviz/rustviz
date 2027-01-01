//! A fresh address of a produced whole must have its own storage.
//! Index all touches, including cleanup, before assigning a role to
//! any generated storage instruction or Ref.
use super::*;
use crate::steps::formatting::instructions::Role;
use mir::{visit::Visitor, Local, Location};

#[derive(Default)]
pub(in crate::steps) struct Program {
    pub views: super::views::Program,
    pub addresses: super::pointers::Program,
    pub borrows: BTreeMap<Location, (Location, Site)>,
    pub ends: BTreeMap<Location, (Local, Site)>,
    pub pointers: BTreeSet<Local>,
    pub support: BTreeSet<Location>,
}

#[derive(Default)]
pub(super) struct Occurrences(pub(super) BTreeMap<Local, Vec<Location>>);
impl<'tcx> Visitor<'tcx> for Occurrences {
    fn visit_local(&mut self, l: Local, _: mir::visit::PlaceContext, at: Location) {
        self.0.entry(l).or_default().push(at);
    }
}

impl Program {
    pub(in crate::steps) fn read<'tcx>(
        tcx: TyCtxt<'tcx>,
        file: &File,
        facts: &rustc_borrowck::consumers::BodyWithBorrowckFacts<'tcx>,
        path: &[Location],
        forms: &mut Formats,
        vectors: &Vectors,
    ) -> Check<Self> {
        let b = &facts.body;
        let mut out = Self::default();
        let stmt = |l: Location| {
            b[l.block]
                .statements
                .get(l.statement_index)
                .map(|s| &s.kind)
        };
        let private = |l: Local| l.index() > b.arg_count && !b.local_decls[l].is_user_variable();
        let mut loans = vec![];
        for &loc in path {
            let Some(S::Assign(pair)) = stmt(loc) else {
                continue;
            };
            let Rvalue::Ref(_, _, p) = pair.1 else {
                continue;
            };
            if p.as_local().is_some_and(private)
                && !forms.steps.contains_key(&loc)
                && !b.local_decls[p.local].ty.is_ref()
            {
                let at = b.source_info(loc).span;
                let pointer = pair.0.as_local().ok_or((Projection, at))?;
                if !private(pointer) || !out.pointers.insert(pointer) {
                    return Err((UnsupportedValue, at));
                }
                loans.push((loc, p.local, pointer));
            }
        }
        let nested = b
            .local_decls
            .iter_enumerated()
            .any(|(l, d)| super::pointers::nested(d.ty) && !forms.private.contains_key(&l));
        if !nested
            && loans.is_empty()
            && !path.iter().any(|&l| {
                b.terminator_loc(l.block) == l
                    && matches!(
                        b[l.block].terminator().kind,
                        T::Call {
                            call_source: mir::CallSource::OverloadedOperator,
                            ..
                        }
                    )
            })
        {
            return Ok(out);
        }

        let mut uses = Occurrences::default();
        for &loc in path {
            let bb = &b[loc.block];
            if let Some(s) = bb.statements.get(loc.statement_index) {
                uses.visit_statement(s, loc);
            } else {
                uses.visit_terminator(bb.terminator(), loc);
            }
        }
        out.views = super::views::Program::read(tcx, b, path, &uses.0)?;
        out.support.extend(&out.views.storage);
        if nested {
            out.addresses = super::pointers::Program::read(
                tcx,
                file,
                facts,
                path,
                forms,
                &uses.0,
                &mut out.views.arguments,
            )?;
        }
        let mut owners = BTreeSet::new();
        for (address, owner, pointer) in loans {
            let at = b.source_info(address).span;
            let bad = (UnsupportedValue, at);
            let ty = classify(tcx, file, b.local_decls[owner].ty, at)?;
            if !matches!(ty, Kind::Value(Ground::String | Ground::Whole(_)))
                || !owners.insert(owner)
            {
                return Err(bad);
            }
            let &[live, producer, loan, ref suffix @ ..] =
                uses.0.get(&owner).ok_or(bad)?.as_slice()
            else {
                return Err(bad);
            };
            if loan != address || !matches!(stmt(live),Some(S::StorageLive(l)) if *l==owner) {
                return Err(bad);
            }
            let assigned = match stmt(producer) {
                Some(S::Assign(p)) if matches!(p.1, Rvalue::Aggregate(..)) => p.0.as_local(),
                None => match b[producer.block].terminator().kind {
                    T::Call {
                        destination,
                        target: Some(_),
                        ..
                    } => destination.as_local(),
                    _ => None,
                },
                _ => None,
            };
            let span = b.source_info(producer).span;
            if assigned != Some(owner) {
                return Err(bad);
            }
            let site = if let Some(v) = vectors.calls.get(&producer) {
                v.site
            } else if let Some(&(i, Role::Deliver)) = forms.steps.get(&producer) {
                forms.calls[i].site
            } else {
                file.written(span)?
            };
            out.borrows.insert(address, (producer, site));

            // A written address can be reborrowed exactly once before
            // the receiving call. Require the whole use interval of
            // both pointers. A Deref conversion checks its own suffix.
            let argument = |local: Local, send: Location| {
                out.addresses.saved.get(&send) == Some(&local)
                    || b.terminator_loc(send.block) == send
                        && matches!(&b[send.block].terminator().kind,T::Call{args,..}
                    if args.iter().any(|a|matches!(a.node,Operand::Move(p) if p.as_local()==Some(local))))
            };
            let mut pass = |local: Local, defined: Location| -> Check<Location> {
                let &[start, set, send, stop] = uses.0.get(&local).ok_or(bad)?.as_slice() else {
                    return Err(bad);
                };
                if set != defined
                    || !private(local)
                    || !matches!(stmt(start),Some(S::StorageLive(l)) if *l==local)
                    || !matches!(stmt(stop),Some(S::StorageDead(l)) if *l==local)
                    || b.source_info(start).span != at
                    || b.local_decls[local].source_info.span != at
                {
                    return Err(bad);
                }
                out.support.extend([start, stop]);
                Ok(send)
            };
            let send = pass(pointer, address)?;
            if argument(pointer, send) {
                if !at.contains(span.source_callsite()) && span != at {
                    return Err(bad);
                }
            } else if let Some(S::Assign(next)) = stmt(send) {
                let Rvalue::Ref(_, _, p) = next.1 else {
                    return Err(bad);
                };
                let local = next.0.as_local().ok_or(bad)?;
                if p.local != pointer
                    || !matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref])
                    || !at.contains(span.source_callsite())
                    || b.source_info(send).span != at
                    || !out.pointers.insert(local)
                    || !argument(local, pass(local, send)?)
                {
                    return Err(bad);
                }
            } else {
                return Err(bad);
            }
            out.support.insert(live);
            let (close, dead) = match suffix {
                &[drop, dead]
                    if ty.needs_drop()
                        && b.terminator_loc(drop.block) == drop
                        && matches!(b[drop.block].terminator().kind,T::Drop{place,replace:false,..} if place.as_local()==Some(owner)) =>
                {
                    (drop, dead)
                }
                &[dead] if !ty.needs_drop() => (dead, dead),
                _ => return Err(bad),
            };
            if !matches!(stmt(dead),Some(S::StorageDead(l)) if *l==owner) {
                return Err(bad);
            }
            let span = b.source_info(close).span;
            if b.source_info(dead).span != span {
                return Err(bad);
            }
            let end = if span.from_expansion() {
                let inv = invocation::Invocation::read(tcx, span)?;
                let extent = file.written(inv.span)?;
                if site.start < extent.start || site.end > extent.end {
                    return Err(bad);
                }
                extent
            } else {
                file.written(span)?
            };
            // The formatting scan reserved all drops between sink and
            // delivery. Release exactly those which belong to receivers.
            if let Some((i, role)) = forms.steps.remove(&close) {
                if role != Role::Private || forms.calls[i].site != end || close == dead {
                    return Err(bad);
                }
            }
            out.ends.insert(close, (owner, end));
            out.support.extend([close, dead]);
        }
        for (block, bb) in b
            .basic_blocks
            .iter_enumerated()
            .filter(|(_, bb)| bb.is_cleanup)
        {
            let loc = b.terminator_loc(block);
            let mut seen = Occurrences::default();
            seen.visit_basic_block_data(block, bb);
            for l in seen.0.keys() {
                if out.pointers.contains(l)
                    || out.views.private.contains_key(l)
                    || out.views.private.values().any(|s| s == l)
                {
                    return Err((Cleanup, b.span));
                }
                if owners.contains(l) {
                    if seen.0[l] != [loc]
                        || !matches!(bb.terminator().kind,T::Drop{place,replace:false,..}
                      if place.as_local()==Some(*l))
                    {
                        return Err((Cleanup, b.span));
                    }
                    out.support.insert(loc);
                }
            }
        }
        Ok(out)
    }
}
