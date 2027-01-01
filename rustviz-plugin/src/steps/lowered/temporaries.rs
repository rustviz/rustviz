//! A fresh address of a produced whole must have its own storage.
//! Index all touches, including cleanup, before assigning a role to
//! any generated storage instruction or Ref.
use super::*;
use mir::{visit::Visitor, Local, Location};

#[derive(Default)]
pub(in crate::steps) struct Program {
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
        b: &Body<'tcx>,
        paths: &Paths<Vec<usize>>,
        normal: &[usize],
        forms: &Formats,
        vectors: &Vectors,
    ) -> Check<Self> {
        let mut out = Self::default();
        let stmt = |l: Location| {
            b[l.block]
                .statements
                .get(l.statement_index)
                .map(|s| &s.kind)
        };
        let private = |l: Local| l.index() > b.arg_count && !b.local_decls[l].is_user_variable();
        let mut loans = vec![];
        let mut owners = BTreeSet::new();
        for &n in normal {
            let block = mir::BasicBlock::from_usize(n);
            for statement_index in 0..b[block].statements.len() {
                let loc = Location {
                    block,
                    statement_index,
                };
                let Some(S::Assign(pair)) = stmt(loc) else {
                    continue;
                };
                let Rvalue::Ref(_, _, p) = pair.1 else {
                    continue;
                };
                if p.as_local().is_some_and(private)
                    && !forms.steps.contains_key(&loc)
                    && !b.local_decls[p.local].ty.is_ref()
                    // A tracked clone passed as a slice has a public
                    // installation, issue and discard in the 42 rule.
                    && !super::borrowing::pushed_clone(tcx, b, block, p.local)
                {
                    let at = b.source_info(loc).span;
                    let pointer = pair.0.as_local().ok_or((Projection, at))?;
                    if !private(pointer) || !out.pointers.insert(pointer) || !owners.insert(p.local)
                    {
                        return Err((UnsupportedValue, at));
                    }
                    loans.push((loc, p.local, pointer));
                }
            }
        }
        if loans.is_empty() {
            return Ok(out);
        }

        // The production can be common to several outgoing edges
        // with different drops. Check an exact use sequence on each
        // walk, including walks where this occurrence is absent.
        for path in paths.iter() {
            let mut uses = Occurrences::default();
            for &n in &path.value {
                let block = mir::BasicBlock::from_usize(n);
                uses.visit_basic_block_data(block, &b[block]);
            }
            for &(address, owner, pointer) in &loans {
                if !uses.0.contains_key(&owner) && !uses.0.contains_key(&pointer) {
                    continue;
                }
                let at = b.source_info(address).span;
                let bad = (UnsupportedValue, at);
                let ty = classify(tcx, file, b.local_decls[owner].ty, at)?;
                if !matches!(ty, Kind::Value(Ground::String | Ground::Whole(_))) {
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
                } else {
                    file.written(span)?
                };
                if out
                    .borrows
                    .insert(address, (producer, site))
                    .is_some_and(|v| v != (producer, site))
                {
                    return Err(bad);
                }
                // A written address can be reborrowed exactly once before
                // the receiving call. Require the whole use interval of
                // both pointers. A Deref conversion checks its own suffix.
                let argument = |local: Local, send: Location| {
                    b.terminator_loc(send.block) == send
                        && matches!(&b[send.block].terminator().kind,T::Call{args,..}
                    if args.iter().any(|a|matches!(a.node,Operand::Move(p) if p.as_local()==Some(local))))
                };
                let mut pass = |local: Local, defined: Location| -> Check<Location> {
                    let &[start, set, send, stop] = uses.0.get(&local).ok_or(bad)?.as_slice()
                    else {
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
                        || !argument(local, pass(local, send)?)
                    {
                        return Err(bad);
                    }
                    out.pointers.insert(local);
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
                let end = file.written(span)?;
                if out
                    .ends
                    .insert(close, (owner, end))
                    .is_some_and(|x| x != (owner, end))
                {
                    return Err(bad);
                }
                out.support.extend([close, dead]);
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
                if out.pointers.contains(l) {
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
