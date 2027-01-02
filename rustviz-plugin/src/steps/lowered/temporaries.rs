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
    pub(super) storage: Storage,
}

#[derive(Default)]
pub(super) struct Occurrences(pub(super) BTreeMap<Local, Vec<Location>>);
impl<'tcx> Visitor<'tcx> for Occurrences {
    fn visit_local(&mut self, l: Local, _: mir::visit::PlaceContext, at: Location) {
        self.0.entry(l).or_default().push(at);
    }
}

// A private pointer or its owner can die on either edge of a test.
// Keep the complete ledger until the normal paths are known.
#[derive(Default)]
pub(super) struct Storage {
    slots: BTreeMap<Local, (bool, Vec<Location>)>,
}

impl Storage {
    pub(super) fn address(
        &mut self,
        b: &Body<'_>,
        uses: &BTreeMap<Local, Vec<Location>>,
        local: Local,
        at: Span,
    ) -> Check<(Location, Location, Location)> {
        self.interval(b, uses, local, at, false)
    }

    fn interval(
        &mut self,
        b: &Body<'_>,
        uses: &BTreeMap<Local, Vec<Location>>,
        local: Local,
        at: Span,
        drops: bool,
    ) -> Check<(Location, Location, Location)> {
        let bad = (UnsupportedValue, at);
        let steps = uses.get(&local).ok_or(bad)?;
        let &[live, set, send, ref ends @ ..] = steps.as_slice() else {
            return Err(bad);
        };
        let instruction = |loc: Location| {
            b[loc.block]
                .statements
                .get(loc.statement_index)
                .map(|s| &s.kind)
        };
        if local.index() <= b.arg_count
            || b.local_decls[local].is_user_variable()
            || !matches!(instruction(live),Some(S::StorageLive(l)) if *l==local)
            || ends.is_empty()
            || !ends.iter().all(|&d| {
                matches!(instruction(d), Some(S::StorageDead(l)) if *l==local)
                    || drops && b.terminator_loc(d.block) == d
                        && matches!(b[d.block].terminator().kind,T::Drop{place,replace:false,..} if place.as_local()==Some(local))
            })
        {
            return Err(bad);
        }
        if self
            .slots
            .entry(local)
            .or_insert_with(|| (drops, steps.clone()))
            .0
            != drops
        {
            return Err(bad);
        }
        Ok((live, set, send))
    }

    fn markers(&self) -> impl Iterator<Item = Location> + '_ {
        self.slots
            .values()
            .flat_map(|(_, v)| std::iter::once(v[0]).chain(v[3..].iter().copied()))
    }

    pub(super) fn verify(&self, b: &Body<'_>, paths: &Paths<Vec<usize>>) -> Check<()> {
        if self.slots.is_empty() {
            return Ok(());
        }
        let masks = visits(b, paths);
        let mask = |at: Location| masks[at.block.index()];
        for (drops, steps) in self.slots.values() {
            let live = mask(steps[0]);
            let bad = (UnsupportedValue, b.source_info(steps[0]).span);
            if live == 0
                || mask(steps[1]) != live
                || mask(steps[2]) != live
                || steps[3..]
                    .iter()
                    .any(|&loc| mask(loc) == 0 || mask(loc) & !live != 0)
            {
                return Err(bad);
            }
            // Restrict the checked topological sequence to each
            // arrival. The death can be common to several drops.
            let mut ways = live;
            while ways != 0 {
                let bit = 1u64 << ways.trailing_zeros();
                ways &= !bit;
                let mut suffix = steps[3..]
                    .iter()
                    .copied()
                    .filter(|&loc| mask(loc) & bit != 0);
                match (*drops, suffix.next(), suffix.next(), suffix.next()) {
                    (false, Some(_), None, None) => {}
                    (true, Some(drop), Some(dead), None)
                        if b.terminator_loc(drop.block) == drop
                            && b.terminator_loc(dead.block) != dead
                            && b.source_info(drop).span == b.source_info(dead).span => {}
                    _ => return Err(bad),
                }
            }
        }
        Ok(())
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
        checks: &super::assertions::Boolean,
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
        out.views = super::views::Program::read(tcx, b, path, &uses.0, &mut out.storage)?;
        if nested {
            out.addresses = super::pointers::Program::read(
                tcx,
                file,
                facts,
                path,
                forms,
                &uses.0,
                &mut out.views.arguments,
                &mut out.storage,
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
            let (_, producer, loan) =
                out.storage
                    .interval(b, &uses.0, owner, at, ty.needs_drop())?;
            if loan != address {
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
                let (start, set, send) = out.storage.address(b, &uses.0, local, at)?;
                if set != defined
                    || b.source_info(start).span != at
                    || b.local_decls[local].source_info.span != at
                {
                    return Err(bad);
                }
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
            for &close in &uses.0[&owner][3..] {
                if ty.needs_drop() && b.terminator_loc(close.block) != close {
                    continue;
                }
                let span = b.source_info(close).span;
                let end = if span.from_expansion() {
                    let extent = match checks.by_context.get(&span.ctxt()) {
                        Some(&at) => at,
                        None => file.written(invocation::Invocation::read(tcx, span)?.span)?,
                    };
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
                    if role != Role::Private || forms.calls[i].site != end || !ty.needs_drop() {
                        return Err(bad);
                    }
                }
                if out.ends.insert(close, (owner, end)).is_some() {
                    return Err(bad);
                }
            }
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
        out.support.extend(out.storage.markers());
        Ok(out)
    }
}
