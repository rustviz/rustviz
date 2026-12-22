//! A whole enum can need drop even though one of its variants has no
//! fields needing drop. The Drop terminator still applies to the value.
//! Look backwards from the terminator, stopping at the nearest test of
//! this very local on each path, before considering its constructor.
use super::*;
use rustc_abi::VariantIdx;
use rustc_middle::mir::visit::{NonMutatingUseContext, PlaceContext, Visitor};
use rustc_middle::ty::TypeVisitableExt;

#[derive(Debug, PartialEq, Eq)]
pub(in super::super::super) enum Contents {
    Unit(String),
    Plain(String),
    Custom,
    Unknown,
}

// Even a mutable borrow before a write can leave an alias live afterwards.
// The escape analysis alone need not track containers of owned data.
fn aliased(c: &Compiler<'_, '_>, local: Local) -> bool {
    c.exposed.contains(&local)
        || c.uses.touches.get(&local).is_some_and(|sites| {
            sites.iter().any(|&at| {
                matches!(c.assignment(at),
                    Some((_, Rvalue::RawPtr(_, p) | Rvalue::Ref(_, BorrowKind::Mut { .. }, p)))
                        if p.local == local)
            })
        })
}

// The walk from the use back to the evidence passes no new borrow. An older
// one changes the variant later only if its loan is live at the evidence.
// The `ref mut` of one arm says nothing about another. A pointer can outlive
// its loan, so a body with raw pointers keeps the coarser answer.
fn alias_at(c: &Compiler<'_, '_>, local: Local, at: Location) -> bool {
    if !aliased(c, local) {
        return false;
    }
    if c.exposed.contains(&local)
        || c.mir.local_decls.iter().any(|d| {
            d.ty.walk()
                .any(|a| a.as_type().is_some_and(|t| t.is_raw_ptr()))
        })
    {
        return true;
    }
    let loans = c.bwf.borrow_set.location_map();
    c.uses.touches[&local].iter().any(|&site| {
        matches!(c.assignment(site), Some((_, Rvalue::Ref(_, BorrowKind::Mut { .. }, p))) if p.local == local)
            && loans.get(&site)
                .and_then(|loan| c.raw.regions.get(&loan.region().as_u32()))
                .is_none_or(|live| live.contains(&loc(at)))
    })
}

// Distinct returns can share one drop. Walk back from the proved return
// instead only when the complete suffix cannot change this owner.
fn anchor(c: &Compiler<'_, '_>, p: &Proven, l: Local, at: Location) -> Option<Location> {
    let Fact::Drop { exit, leg, .. } = p.fact() else {
        return None;
    };
    let point = |(bb, i)| Location {
        block: BasicBlock::from_u32(bb),
        statement_index: i as usize,
    };
    let route = c.destruction_route(exit.map(point), leg.map(point), at)?;
    if route.iter().any(|&site| {
        site != at
            && c.uses
                .touches
                .get(&l)
                .is_some_and(|uses| uses.contains(&site))
    }) {
        return None;
    }
    route.first().copied()
}

// A shared borrow of the whole owner can be the operand of a second
// tag test. Do not look through a borrowed test to an older constructor.
fn tested(c: &Compiler<'_, '_>, dst: Local) -> bool {
    c.uses.touches.get(&dst).is_some_and(|uses| {
        uses.iter().any(|&site| {
            matches!(c.assignment(site), Some((_, Rvalue::Discriminant(p))) if p.local == dst)
                || matches!(c.term(site), Some(TerminatorKind::Call { destination, args, .. })
                if destination.ty(c.mir,c.tcx).ty.is_bool() && args.iter().any(|a|
                    a.node.place().is_some_and(|p|p.local == dst)))
        })
    })
}

// A match on &o or &mut o can read the tag through a fresh borrow.
// Only a read-only suffix permits the exclusive case. A reference
// obtained by a call or chosen between owners cannot identify the tag.
fn borrowed_tag<'tcx>(
    c: &Compiler<'_, 'tcx>,
    owner: Local,
    place: Place<'tcx>,
    read: Location,
    exclusive: bool,
) -> Option<Location> {
    if !matches!(place.projection[..], [ProjectionElem::Deref])
        || c.mir.local_decls[place.local].is_user_variable()
    {
        return None;
    }
    let &[borrow] = c.definitions.get(&place.local)?.as_slice() else {
        return None;
    };
    if borrow.block != read.block || borrow.statement_index >= read.statement_index {
        return None;
    }
    let (dst, Rvalue::Ref(_, kind, root)) = c.assignment(borrow)? else {
        return None;
    };
    if !matches!(kind, BorrowKind::Shared) && !(exclusive && matches!(kind, BorrowKind::Mut { .. })) {
        return None;
    }
    if dst.as_local() != Some(place.local) || root.as_local() != Some(owner) {
        return None;
    }
    let between = &c.mir[read.block].statements[borrow.statement_index + 1..read.statement_index];
    between
        .iter()
        .all(|s| match &s.kind {
            StatementKind::PlaceMention(q) => q.as_local() == Some(place.local),
            StatementKind::FakeRead(_) | StatementKind::Nop => true,
            _ => false,
        })
        .then_some(borrow)
}

// A test after the last possible mutation supplies fresh evidence even
// for a previously borrowed owner. Verify the read-only suffix on every
// real predecessor of the destructor, including a join of early returns.
fn exit_test<'tcx>(
    c: &Compiler<'_, 'tcx>,
    adt: ty::AdtDef<'tcx>,
    owner: Local,
    at: Location,
) -> Option<(VariantIdx, BTreeSet<Location>)> {
    let mut pending = vec![at];
    let mut seen = BTreeSet::new();
    let mut variant = None;
    let mut evidence = BTreeSet::new();
    while let Some(end) = pending.pop() {
        let block = end.block;
        if !seen.insert(end) {
            continue;
        }
        if block.index() == 0 || c.mir[block].is_cleanup {
            return None;
        }
        for s in c.mir[block].statements.get(..end.statement_index)? {
            match &s.kind {
                StatementKind::StorageDead(l) | StatementKind::StorageLive(l) if *l != owner => {}
                StatementKind::Nop | StatementKind::FakeRead(_) | StatementKind::PlaceMention(_) => {}
                StatementKind::Assign(a)
                    if a.0.as_local().is_some_and(|l| l != owner)
                        && matches!(a.1, Rvalue::Use(Operand::Constant(_))) => {}
                _ => return None,
            }
        }
        let start = block.start_location();
        let mut preds = c.prev.get(&start)?.iter().copied()
            .filter(|&p| c.real_edge(p, start)).peekable();
        preds.peek()?;
        for prev in preds {
            if c.mir[prev.block].is_cleanup {
                return None;
            }
            match c.term(prev)? {
                TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. } => pending.push(prev),
                TerminatorKind::SwitchInt { discr, targets } => {
                    let read = Location {
                        block: prev.block,
                        statement_index: prev.statement_index.checked_sub(1)?,
                    };
                    let Some((dst, Rvalue::Discriminant(place))) = c.assignment(read) else {
                        // A nested switch on a distinct scalar can choose which
                        // return is taken, but cannot change this enum.
                        if !discr.place()?.as_local().is_some_and(|l| l != owner) {
                            return None;
                        }
                        pending.push(prev);
                        continue;
                    };
                    if discr.place() != Some(*dst) {
                        return None;
                    }
                    if place.as_local() != Some(owner) {
                        evidence.insert(borrowed_tag(c, owner, *place, read, true)?);
                    }
                    let mut choices = adt.discriminants(c.tcx)
                        .filter(|(_, d)| targets.target_for_value(d.val) == block);
                    let (idx, _) = choices.next()?;
                    if choices.next().is_some() || !adt.variant(idx).fields.is_empty()
                        || variant.replace(idx).is_some_and(|old| old != idx) {
                        return None;
                    }
                    evidence.insert(prev);
                }
                _ => return None,
            }
        }
    }
    Some((variant?, evidence))
}

fn active<'tcx>(
    c: &Compiler<'_, 'tcx>,
    adt: ty::AdtDef<'tcx>,
    local: Local,
    at: Location,
) -> Option<(VariantIdx, BTreeSet<Location>)> {
    let mut pending = vec![(local, at)];
    let mut seen = BTreeSet::new();
    let mut owners = BTreeSet::new();
    let mut variant = None;
    let mut borrowed = BTreeSet::new();
    let mut evidence = BTreeSet::new();
    let mut record = |idx, at| {
        if variant.replace(idx).is_some_and(|old| old != idx) {
            return None;
        }
        evidence.insert(at);
        Some(())
    };
    while let Some((l, point)) = pending.pop() {
        if !seen.insert((l, point)) {
            continue;
        }
        owners.insert(l);
        let mut incoming = c
            .prev
            .get(&point)?
            .iter()
            .copied()
            .filter(|&p| c.real_edge(p, point))
            .peekable();
        incoming.peek()?;
        for prev in incoming {
            // A discriminant comparison selects a variant only if that
            // successor has exactly one value among all the enum tags.
            // A wildcard covering multiple tags cannot identify one.
            if let Some(TerminatorKind::SwitchInt { discr, targets }) = c.term(prev) {
                if let Some(i) = prev.statement_index.checked_sub(1) {
                    let read = Location {
                        block: prev.block,
                        statement_index: i,
                    };
                    if let Some((dst, Rvalue::Discriminant(p))) = c.assignment(read) {
                        let reference = borrowed_tag(c, l, *p, read, false);
                        if (p.as_local() == Some(l) || reference.is_some())
                            && discr.place() == Some(*dst)
                        {
                            let mut choices = adt
                                .discriminants(c.tcx)
                                .filter(|(_, d)| targets.target_for_value(d.val) == point.block);
                            let (idx, _) = choices.next()?;
                            if choices.next().is_some() {
                                return None;
                            }
                            record(idx, prev)?;
                            borrowed.extend(reference);
                            continue;
                        }
                    }
                }
            }
            let stmt = c.mir[prev.block]
                .statements
                .get(prev.statement_index)
                .map(|s| &s.kind);
            if matches!(stmt, Some(StatementKind::StorageLive(x)) if *x == l) {
                return None;
            }
            if c.uses.touches.get(&l).is_some_and(|s| s.contains(&prev)) {
                match c.assignment(prev) {
                    Some((dst, rhs)) if dst.as_local() == Some(l) => {
                        match rhs {
                            Rvalue::Aggregate(kind, _) => {
                                let AggregateKind::Adt(did, idx, ..) = **kind else {
                                    return None;
                                };
                                if did != adt.did() {
                                    return None;
                                }
                                record(idx, prev)?;
                            }
                            Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) => {
                                let src = p.as_local()?;
                                if c.mir.local_decls[src].ty != c.mir.local_decls[l].ty {
                                    return None;
                                }
                                pending.push((src, prev));
                            }
                            _ => return None,
                        }
                        continue;
                    }
                    Some((dst, Rvalue::Ref(_, BorrowKind::Shared, p)))
                        if p.as_local() == Some(l) && tested(c, dst.local) =>
                    {
                        return None;
                    }
                    Some((
                        dst,
                        Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Fake(_), _)
                        | Rvalue::Use(Operand::Copy(_)),
                    )) if dst.local != l => {}
                    _ if matches!(
                        stmt,
                        Some(
                            StatementKind::FakeRead(_)
                                | StatementKind::PlaceMention(_)
                                | StatementKind::AscribeUserType(..)
                        )
                    ) => {}
                    // In particular, no moves, writes to a component,
                    // lifetime boundaries or calls writing this local.
                    _ => return None,
                }
            }
            pending.push((l, prev));
        }
    }
    if owners.iter().any(|&l| evidence.iter().any(|&at| alias_at(c, l, at))) {
        return None;
    }
    evidence.extend(borrowed);
    Some((variant?, evidence))
}

// A nested enum such as Some(None::<String>) need not have an
// active field to drop. Bound the walk that justifies additional
// field detail. Exhaustion leaves that detail unknown. The scope
// noun always follows the drop requirement of the whole type.
const FIELD_DEPTH: u8 = 8;

fn guaranteed<'tcx>(c: &Compiler<'_, 'tcx>, t: Ty<'tcx>, fuel: u8) -> bool {
    if fuel == 0 || t.has_param() || !t.needs_drop(c.tcx, c.mir.typing_env(c.tcx)) {
        return false;
    }
    match *t.kind() {
        ty::Adt(adt, args) if !adt.has_dtor(c.tcx) && !adt.is_box() => {
            adt.variants().iter().all(|v| {
                v.fields
                    .iter()
                    .any(|f| guaranteed(c, f.ty(c.tcx, args), fuel - 1))
            })
        }
        ty::Tuple(fields) => fields.iter().any(|f| guaranteed(c, f, fuel - 1)),
        ty::Array(f, _) => guaranteed(c, f, fuel - 1),
        _ => true,
    }
}

pub(in super::super) fn owned_variant(c: &Compiler<'_, '_>, local: Local, at: Location) -> Option<String> {
    let ty::Adt(adt, args) = *c.mir.local_decls[local].ty.kind() else { return None };
    if !adt.is_enum() || adt.has_dtor(c.tcx) {
        return None;
    }
    let (tag, sites) = active(c, adt, local, at)?;
    let variant = adt.variant(tag);
    variant.fields.iter().any(|f| guaranteed(c, f.ty(c.tcx, args), FIELD_DEPTH))
        .then(|| format!("{} from {sites:?}", variant.name))
}

pub(in super::super) fn selected_field(c:&Compiler<'_, '_>,field:&PlaceId,entry:Location)->Option<()> {
    use crate::facts::EndProjection::{Downcast,Field};
    let [Downcast(v),Field(i)]=field.projection.as_slice() else{return None};
    let ty::Adt(adt,args)=*c.mir.local_decls[field.local].ty.kind() else{return None};
    if !adt.is_enum() || adt.has_dtor(c.tcx){return None}
    let (idx,_)=active(c,adt,field.local,entry)?;
    let def=adt.variant(idx);
    if idx.index()!=*v || *i>=def.fields.len(){return None}
    guaranteed(c,def.fields.iter().nth(*i)?.ty(c.tcx,args),FIELD_DEPTH).then_some(())
}

pub(in super::super) fn concrete_part(c:&Compiler<'_, '_>,p:&Proven)->Option<()>{
    let Fact::Drop{decision,flag:false,place,..}=p.fact() else{return None};
    let key=match decision{
        DropDecision::Partial{parts}=>&parts.retained.id,
        DropDecision::Fields{retained}|DropDecision::Runtime{how:Lowering::Parts,retained,..}=>retained,
        DropDecision::Direct|DropDecision::Replacement{..}|DropDecision::Runtime{how:Lowering::Whole,..}=>&place.id,
        _=>return None,
    };
    concrete_field(c,key).then_some(())
}

pub(in super::super) fn concrete_field(c:&Compiler<'_, '_>,key:&PlaceId)->bool{
    state::State::product_place(c,key).is_some_and(|field|guaranteed(c,field.ty(c.mir,c.tcx).ty,FIELD_DEPTH))
}

// What one step of a path does to a whole local, read backwards.
struct Handled {
    local: Local,
    moved: bool,
    set: bool,
}

impl<'tcx> Visitor<'tcx> for Handled {
    fn visit_place(&mut self, p: &Place<'tcx>, context: PlaceContext, at: Location) {
        if p.local == self.local {
            self.moved |= p.projection.is_empty()
                && context == PlaceContext::NonMutatingUse(NonMutatingUseContext::Move);
            self.set |= context.is_place_assignment();
        }
        self.super_place(p, context, at);
    }
}

fn handled(c: &Compiler<'_, '_>, local: Local, at: Location) -> Handled {
    let mut seen = Handled { local, moved: false, set: false };
    match c.mir[at.block].statements.get(at.statement_index) {
        Some(s) => seen.visit_statement(s, at),
        None => seen.visit_terminator(c.mir[at.block].terminator(), at),
    }
    seen
}

fn storage(c: &Compiler<'_, '_>, local: Local, at: Location) -> Option<bool> {
    match c.mir[at.block].statements.get(at.statement_index)?.kind {
        StatementKind::StorageLive(l) if l == local => Some(true),
        StatementKind::StorageDead(l) if l == local => Some(false),
        _ => None,
    }
}

// Borrow checking still sees a drop of an owner that was moved out. It does
// nothing if the owner is gone on every path into it. A drop that is needed
// on some of them depends on its flag and is not empty.
fn empty_drop(c: &Compiler<'_, '_>, local: Local, drop: Location) -> bool {
    let mut pending = vec![drop];
    let mut seen = BTreeSet::new();
    while let Some(point) = pending.pop() {
        if !seen.insert(point) {
            continue;
        }
        let before = c.prev.get(&point).map_or(&[][..], |p| &p[..]);
        if before.is_empty() {
            return false;
        }
        for &prev in before {
            if !c.real_edge(prev, point) || storage(c, local, prev) == Some(true) {
                continue;
            }
            let step = handled(c, local, prev);
            if step.set {
                return false;
            }
            if !step.moved {
                pending.push(prev);
            }
        }
    }
    true
}

// Follow the real paths back from the end of the storage to its start. One
// that meets no working destructor of this local, or of a part of it, has
// nothing left to drop when it arrives.
fn undropped(c: &Compiler<'_, '_>, local: Local, end: Location) -> bool {
    if !c.mir.local_decls[local].ty.needs_drop(c.tcx, c.mir.typing_env(c.tcx)) {
        return false;
    }
    let mut pending = vec![end];
    let mut seen = BTreeSet::new();
    while let Some(point) = pending.pop() {
        if !seen.insert(point) {
            continue;
        }
        if point == START_BLOCK.start_location() {
            return true;
        }
        for &prev in c.prev.get(&point).into_iter().flatten() {
            if !c.real_edge(prev, point) || c.mir[prev.block].is_cleanup {
                continue;
            }
            if matches!(c.term(prev), Some(TerminatorKind::Drop { place, .. }) if place.local == local)
                && !empty_drop(c, local, prev)
            {
                continue;
            }
            match storage(c, local, prev) {
                Some(true) => return true,
                // The owner of another pass of a loop.
                Some(false) => {}
                None => pending.push(prev),
            }
        }
    }
    false
}

pub(in super::super) fn explain(c: &Compiler<'_, '_>, proofs: &mut [Proven]) {
    for p in proofs {
        if let (Fact::StorageEnd { place, .. }, MarkWitness::Point(Cut::At(at))) =
            (p.fact(), &p.domain.witness)
        {
            if place.id.projection.is_empty() && undropped(c, place.id.local, *at) {
                p.execution.undropped = true;
            }
            continue;
        }
        if let (Fact::Drop { place, temporary: true, exit: None, flag: false,
                decision: DropDecision::Direct, .. }, MarkWitness::Point(Cut::At(at))) =
            (p.fact(), &p.domain.witness)
        {
            // A whole-aggregate Drop on the failure edge can still be
            // the empty member. Prove the exact incoming discriminant,
            // independently of the printed match condition.
            let local = place.id.local;
            if place.id.projection.is_empty() && !aliased(c, local)
                && matches!(c.term(*at), Some(TerminatorKind::Drop { place, replace: false, .. })
                    if place.as_local() == Some(local))
            {
                if let ty::Adt(adt, _) = *c.mir.local_decls[local].ty.kind() {
                    if adt.is_enum() && !adt.has_dtor(c.tcx) {
                        if let Some((idx, sites)) = exit_test(c, adt, local, *at) {
                            let variant = adt.variant(idx);
                            if variant.fields.is_empty() {
                                p.evidence.push_str(&format!(
                                    "; {local:?} has variant {} from {sites:?}, no fields or destructor",
                                    variant.name
                                ));
                                p.execution.empty_temporary = true;
                            }
                        }
                    }
                }
            }
            continue;
        }
        if let (Fact::Drop{decision:DropDecision::Replacement{..},flag:false,temporary:false,place,exit:None,..},
                MarkWitness::Point(Cut::At(at)))=(p.fact(),&p.domain.witness){
            if let Some((name,sites))=empty_before_write(c,&place.id,*at){
                p.evidence.push_str(&format!("; replaced {name} from {sites:?} has no resource"));
                p.execution.empty_replacement=true;
            }
            continue
        }
        let Fact::Drop {
            place,
            decision: DropDecision::Direct,
            scope_resource,
            temporary: false,
            flag,
            ..
        } = p.fact()
        else {
            continue;
        };
        if !*flag && *scope_resource != Some(true) {
            continue;
        }
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            continue;
        };
        let Some(TerminatorKind::Drop {
            place: root,
            replace: false,
            ..
        }) = c.term(at)
        else {
            continue;
        };
        let Some(local) = root.as_local() else {
            continue;
        };
        if place.id != PlaceId::local(local) || c.mir[at.block].is_cleanup {
            continue;
        }
        let t = c.mir.local_decls[local].ty;
        let (adt, args) = match *t.kind() {
            ty::Adt(adt, args) if adt.is_enum() => (adt, args),
            _ => {
                if !guaranteed(c, t, FIELD_DEPTH) {
                    p.execution.scope_contents = Some(Box::new(Contents::Unknown));
                }
                continue;
            }
        };
        let needs = |v: &ty::VariantDef| {
            v.fields
                .iter()
                .any(|f| f.ty(c.tcx, args).needs_drop(c.tcx, c.mir.typing_env(c.tcx)))
        };
        let what = if adt.has_dtor(c.tcx) {
            p.evidence.push_str(&format!(
                "; {local:?} has enum type {t:?} with its own destructor"
            ));
            Contents::Custom
        } else if guaranteed(c, t, FIELD_DEPTH) {
            continue;
        } else if let Some((idx, sites)) = anchor(c, p, local, at)
            .and_then(|start| active(c, adt, local, start).or_else(|| exit_test(c, adt, local, at)))
        {
            let v = adt.variant(idx);
            if needs(v) {
                if !v
                    .fields
                    .iter()
                    .any(|f| guaranteed(c, f.ty(c.tcx, args), FIELD_DEPTH))
                {
                    p.execution.scope_contents = Some(Box::new(Contents::Unknown));
                } else if sites.iter().any(|&at| {
                    matches!(
                        c.assignment(at),
                        Some((_, Rvalue::Ref(_, BorrowKind::Shared, _)))
                    )
                }) {
                    p.evidence.push_str(&format!(
                        "; {local:?} has variant {} through a shared borrow at {sites:?}, a field needs drop",v.name
                    ));
                }
                continue;
            }
            p.evidence.push_str(&format!(
                "; {local:?} has variant {} from {sites:?}, no fields need drop",
                v.name
            ));
            if v.fields.is_empty() {
                Contents::Unit(v.name.to_string())
            } else {
                Contents::Plain(v.name.to_string())
            }
        } else {
            Contents::Unknown
        };
        p.execution.scope_contents = Some(Box::new(what));
    }
}

fn empty_before_write(c:&Compiler<'_, '_>,place:&PlaceId,at:Location)->Option<(String,BTreeSet<Location>)>{
    let TerminatorKind::Drop{place:root,replace:true,..}=*c.term(at)? else{return None};
    let l=root.as_local()?;
    let ty::Adt(adt,args)=*c.mir.local_decls[l].ty.kind() else{return None};
    if place!=&PlaceId::local(l) || !adt.is_enum() || adt.has_dtor(c.tcx) || c.mir[at.block].is_cleanup{return None}
    let (idx,sites)=active(c,adt,l,at)?;
    let v=adt.variant(idx);
    if v.fields.iter().any(|f|f.ty(c.tcx,args).needs_drop(c.tcx,c.mir.typing_env(c.tcx))){return None}
    Some((v.name.to_string(),sites))
}
