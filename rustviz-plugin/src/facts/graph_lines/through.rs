//! Where a value that leaves one column arrives in another, when it goes
//! through temporaries that have no name and no column: the value of a branch,
//! a block or a loop, a part of a tuple that is matched on, what `?` takes out,
//! a reference that a new value holds.
//! From MIR alone: back from each store into a column to the places its value
//! was taken from.
use crate::facts::left::{is_part, type_of};
use crate::facts::schema::{EndProjection, PlaceId};
use rustc_middle::mir::{AggregateKind, BasicBlock, Body, BorrowKind, CallSource, CastKind, Location, Operand, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use std::collections::{BTreeMap, BTreeSet};

/// One value's way: out of a column at one instruction, into another at one.
/// (`lent`: it is stored through a reference to that column made there.)
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Way { pub from: Source, pub out: Location, pub to: PlaceId, pub into: Location, pub lent: Option<Location>, pub how: How }

/// A column, or the call that made the value. (`Listed`: a call that makes one
/// element of a list.)
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Source { Column(PlaceId), Call, Listed }

/// What goes on the way: the value, a copy, or a reference to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum How { Move, Copy, Shared, Mut }

impl How {
    pub(crate) fn lends(self) -> bool { matches!(self, How::Shared | How::Mut) }

    /// First this, then that: a reference that is copied is still one.
    fn then(self, on: How) -> How { if self.lends() { self } else if on == How::Move { self } else { on } }
}

/// Where a part of a new value comes from. (`here`: a reference to that very
/// place. What a place without a column is made of isn't lent with it.
/// `within`: the part of the new value it becomes. `listed`: one of many alike.)
struct Taken { place: PlaceId, how: How, here: bool, within: Vec<EndProjection>, listed: bool }

fn taken<'tcx>(tcx: TyCtxt<'tcx>, o: &Operand<'tcx>) -> Option<Taken> {
    match o {
        Operand::Move(p) => Some(Taken { place: PlaceId::new(tcx, *p), how: How::Move, here: false, within: Vec::new(), listed: false }),
        Operand::Copy(p) => Some(Taken { place: PlaceId::new(tcx, *p), how: How::Copy, here: false, within: Vec::new(), listed: false }),
        _ => None,
    }
}

/// The trait of a call that rustc adds or an operator stands for.
fn operator<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location) -> Option<rustc_hir::def_id::DefId> {
    let TerminatorKind::Call { func, call_source, .. } = &body[at.block].terminator().kind else { return None };
    (!matches!(call_source, CallSource::Normal)).then(|| func.const_fn_def().and_then(|(d, _)| tcx.trait_of_assoc(d))).flatten()
}

/// What an instruction puts into `part` of the place it writes.
fn puts<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location, part: &[EndProjection]) -> Vec<Taken> {
    let deeper = |mut t: Taken, rest: &[EndProjection]| { t.place.projection.extend_from_slice(rest); t };
    let items = tcx.lang_items();
    let Some(statement) = body[at.block].statements.get(at.statement_index) else {
        let TerminatorKind::Call { func, args, .. } = &body[at.block].terminator().kind else { return Vec::new() };
        let first = || args.first().and_then(|a| taken(tcx, &a.node)).into_iter().collect();
        // (`vec![a, b]`: what is written into the box it is made from.)
        let span = body[at.block].terminator().source_info.span;
        if span.macro_backtrace().any(|m| m.macro_def_id.is_some_and(|d| tcx.is_diagnostic_item(rustc_span::Symbol::intern("vec_macro"), d))) && part.is_empty() {
            let of = span.source_callsite();
            return body.basic_blocks.iter().flat_map(|b| &b.statements).filter(|s| s.source_info.span.source_callsite() == of).filter_map(|s| match &s.kind {
                StatementKind::Assign(a) => if let Rvalue::Aggregate(kind, operands) = &a.1 { matches!(**kind, AggregateKind::Array(_)).then_some(operands) } else { None },
                _ => None,
            }).flat_map(|operands| operands.iter().filter_map(|o| taken(tcx, o)).filter(|t| t.how == How::Move)).map(|t| Taken { listed: true, ..t }).collect();
        }
        // (`?` looks into the value it gets: its good part is a part of that.)
        let branch = func.const_fn_def().is_some_and(|(d, _)| items.branch_fn() == Some(d));
        if branch && matches!(part, [EndProjection::Downcast(0), EndProjection::Field(0), ..]) { return first(); }
        // (`&v[i]`, a `&String` that is used as a `&str`: still a reference into it.)
        let within = operator(tcx, body, at).is_some_and(|t| [items.deref_trait(), items.deref_mut_trait(), items.index_trait(), items.index_mut_trait()].contains(&Some(t)));
        return if within && part.is_empty() { first() } else { Vec::new() };
    };
    let StatementKind::Assign(a) = &statement.kind else { return Vec::new() };
    match &a.1 {
        Rvalue::Use(o, ..) | Rvalue::Cast(CastKind::PointerCoercion(..), o, _) => taken(tcx, o).map(|t| deeper(t, part)).into_iter().collect(),
        Rvalue::Ref(_, kind, of) if part.is_empty() => {
            let how = match kind { BorrowKind::Mut { .. } => How::Mut, BorrowKind::Shared => How::Shared, BorrowKind::Fake(_) => return Vec::new() };
            let place = PlaceId::new(tcx, *of);
            // (Of what a reference without a name points to: that goes on.)
            let reference = place.projection.iter().position(|e| *e == EndProjection::Deref).map(|i| PlaceId { local: place.local, projection: place.projection[..i].to_vec() })
                .filter(|r| !body.local_decls[r.local].is_user_variable() && r.local.index() > body.arg_count && type_of(tcx, body, r).is_some_and(|t| t.is_ref()));
            vec![if let Some(place) = reference { Taken { place, how, here: false, within: Vec::new(), listed: false } } else { Taken { place, how, here: true, within: Vec::new(), listed: false } }]
        }
        Rvalue::Aggregate(kind, operands) => {
            let (variant, part) = match part { [EndProjection::Downcast(v), rest @ ..] => (Some(*v), rest), all => (None, all) };
            if let (AggregateKind::Adt(_, built, ..), Some(v)) = (&**kind, variant) { if built.index() != v { return Vec::new(); } }
            match part {
                [] => operands.iter().enumerate().filter_map(|(i, o)| {
                    let within = match &**kind {
                        AggregateKind::Adt(def, v, ..) if tcx.adt_def(*def).is_enum() => vec![EndProjection::Downcast(v.index()), EndProjection::Field(i)],
                        AggregateKind::Adt(..) | AggregateKind::Tuple | AggregateKind::Closure(..) => vec![EndProjection::Field(i)],
                        _ => Vec::new(),
                    };
                    Some(Taken { within, listed: matches!(**kind, AggregateKind::Array(_)), ..taken(tcx, o)? })
                }).collect(),
                [EndProjection::Field(i), rest @ ..] => operands.iter().nth(*i).and_then(|o| taken(tcx, o)).map(|t| deeper(t, rest)).into_iter().collect(),
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

/// The place an instruction writes.
fn writes<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location) -> Option<PlaceId> {
    match body[at.block].statements.get(at.statement_index) {
        Some(s) => match &s.kind { StatementKind::Assign(a) => Some(PlaceId::new(tcx, a.0)), _ => None },
        None => match &body[at.block].terminator().kind { TerminatorKind::Call { destination, .. } => Some(PlaceId::new(tcx, *destination)), _ => None },
    }
}

/// The place a store through an unnamed reference changes: `v[i] = x` goes into
/// what `v[i]` was borrowed from.
fn behind<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: PlaceId) -> Option<(PlaceId, Option<Location>)> {
    let (mut place, mut lent) = (place, None);
    for _ in 0..8 {
        if place.projection.first() != Some(&EndProjection::Deref) || body.local_decls[place.local].is_user_variable() { return Some((place, lent)); }
        let mut made = body.basic_blocks.iter_enumerated().flat_map(|(block, data)| (0..=data.statements.len()).map(move |statement_index| Location { block, statement_index }))
            .filter(|&l| writes(tcx, body, l) == Some(PlaceId::local(place.local)));
        let (Some(at), None) = (made.next(), made.next()) else { return None };
        lent = Some(at);
        let rest = &place.projection[1..];
        place = match body[at.block].statements.get(at.statement_index).map(|s| &s.kind) {
            Some(StatementKind::Assign(a)) => match &a.1 {
                Rvalue::Ref(_, _, of) => { let mut p = PlaceId::new(tcx, *of); p.projection.extend_from_slice(rest); p }
                Rvalue::Use(o, ..) => { let mut p = taken(tcx, o)?.place; p.projection.extend_from_slice(&place.projection); p }
                _ => return None,
            },
            None => {
                let TerminatorKind::Call { args, .. } = &body[at.block].terminator().kind else { return None };
                if ![tcx.lang_items().index_mut_trait(), tcx.lang_items().deref_mut_trait()].contains(&Some(operator(tcx, body, at)?)) { return None; }
                let mut p = taken(tcx, &args.first()?.node)?.place;
                p.projection.push(EndProjection::Deref);
                p
            }
            _ => return None,
        };
    }
    None
}

pub(super) fn ways<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, blocks: &BTreeSet<BasicBlock>, next: &dyn Fn(BasicBlock) -> Vec<BasicBlock>, drawn: &dyn Fn(&PlaceId) -> bool) -> Vec<Way> {
    // The column a place is in: its own, or that of the smallest whole.
    let column = |p: &PlaceId| (0..=p.projection.len()).rev().map(|n| PlaceId { local: p.local, projection: p.projection[..n].to_vec() }).find(|w| drawn(w));
    // (What `?` binds its value to is a variable of its own, without a column.)
    let unnamed = |p: &PlaceId| p.local != rustc_middle::mir::RETURN_PLACE && p.local.index() > body.arg_count;
    let mut ends: BTreeMap<BasicBlock, Vec<Location>> = BTreeMap::new();
    for &b in blocks { for to in next(b) { ends.entry(to).or_default().push(body.terminator_loc(b)); } }
    let before = |l: Location| -> Vec<Location> {
        match l.statement_index.checked_sub(1) {
            Some(i) => vec![Location { statement_index: i, ..l }],
            None => ends.get(&l.block).cloned().unwrap_or_default(),
        }
    };
    let mut out = BTreeSet::new();
    for &block in blocks {
        for statement_index in 0..body[block].statements.len() {
            let into = Location { block, statement_index };
            let Some((whole, lent)) = writes(tcx, body, into).and_then(|p| column(&p).map(|_| (p.clone(), None)).or_else(|| behind(tcx, body, p).filter(|(p, _)| column(p).is_some()))) else { continue };
            // (It goes into the smallest column it becomes a part of.)
            let goes_to = |within: &[EndProjection]| column(&PlaceId { local: whole.local, projection: [&whole.projection, within].concat() }).unwrap_or_else(|| whole.clone());
            // (With each: whether it is one of the things a value is made of.)
            let made_of = |l: Location, part: &[EndProjection]| part.is_empty() && body[l.block].statements.get(l.statement_index).is_some_and(|s| matches!(&s.kind, StatementKind::Assign(a) if matches!(a.1, Rvalue::Aggregate(..))));
            let mut open: Vec<(Taken, bool, Location)> = puts(tcx, body, into, &[]).into_iter().map(|t| (t, made_of(into, &[]), into)).collect();
            let mut met = BTreeSet::new();
            while let Some((Taken { place, how, here, within, listed }, one_of, read)) = open.pop() {
                let to = goes_to(&within);
                if let Some(from) = column(&place) {
                    // (A copied number that a value is made of: its text says so.)
                    if how == How::Copy && one_of && !type_of(tcx, body, &place).is_some_and(|t| t.is_ref()) { continue; }
                    if from != to { out.insert(Way { from: Source::Column(from), out: read, to: to.clone(), into, lent, how }); }
                    continue;
                }
                if here || !unnamed(&place) { continue; }
                // Back to where it was given its value, on every way.
                let mut back = before(read);
                while let Some(l) = back.pop() {
                    if !met.insert((l, place.clone(), within.clone())) { continue; }
                    let more = |part: &[EndProjection], of: &[EndProjection], one_of: bool| puts(tcx, body, l, part).into_iter().map(|t| (Taken { how: t.how.then(how), within: [&within, of, &t.within].concat(), listed: listed || t.listed, ..t }, one_of, l)).collect::<Vec<_>>();
                    match writes(tcx, body, l).filter(|w| is_part(&place, w) || is_part(w, &place)) {
                        Some(w) if is_part(&place, &w) => {
                            if l.statement_index == body[l.block].statements.len() { out.insert(Way { from: if listed { Source::Listed } else { Source::Call }, out: l, to: to.clone(), into, lent, how: How::Move }); }
                            let part = &place.projection[w.projection.len()..];
                            open.extend(more(part, &[], one_of || made_of(l, part)));
                        }
                        // (Only a part of it: the rest came before.)
                        Some(w) => { open.extend(more(&[], &w.projection[place.projection.len()..], true)); back.extend(before(l)); }
                        None => back.extend(before(l)),
                    }
                }
            }
        }
    }
    out.into_iter().collect()
}
