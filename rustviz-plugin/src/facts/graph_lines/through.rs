//! Where a value that leaves one column arrives in another, when it goes
//! through temporaries that have no name and no column: the value of a branch,
//! a block or a loop, a part of a tuple that is matched on, what `?` takes out,
//! a reference that a new value holds.
//! From MIR alone: back from each store into a column to the places its value
//! was taken from.
use super::collect::Gathered;
use super::states::Guards;
use crate::facts::left::{is_part, type_of};
use crate::facts::marks::Goes;
use crate::facts::schema::{EndProjection, PlaceId};
use rustc_middle::mir::{AggregateKind, BasicBlock, Body, BorrowKind, CallSource, Location, Operand, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::{TyCtxt, TypeVisitableExt};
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
/// `copied`: whether its own type is copied, where it is an element of what it
/// comes from. `again`: a `&` that is borrowed anew. `took`: where such an
/// element itself is taken, if it was only pointed to until then (`v[i]`).
struct Taken { place: PlaceId, how: How, here: bool, within: Vec<EndProjection>, listed: bool, copied: Option<bool>, again: bool, took: Option<Location> }

fn taken<'tcx>(tcx: TyCtxt<'tcx>, o: &Operand<'tcx>) -> Option<Taken> {
    match o {
        Operand::Move(p) => Some(Taken { place: PlaceId::new(tcx, *p), how: How::Move, here: false, within: Vec::new(), listed: false, copied: None, again: false, took: None }),
        Operand::Copy(p) => Some(Taken { place: PlaceId::new(tcx, *p), how: How::Copy, here: false, within: Vec::new(), listed: false, copied: None, again: false, took: None }),
        _ => None,
    }
}

/// The trait of a call that rustc adds or an operator stands for.
fn operator<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location) -> Option<rustc_hir::def_id::DefId> {
    let TerminatorKind::Call { func, call_source, .. } = &body[at.block].terminator().kind else { return None };
    (!matches!(call_source, CallSource::Normal)).then(|| func.const_fn_def().and_then(|(d, _)| tcx.trait_of_assoc(d))).flatten()
}

/// Whether a call is one rustc makes for a `for`.
fn desugared(body: &Body<'_>, at: Location) -> bool {
    matches!(&body[at.block].terminator().kind, TerminatorKind::Call { fn_span, .. } if fn_span.desugaring_kind() == Some(rustc_span::DesugaringKind::ForLoop))
}

/// The `vec![a, b]` an instruction is a part of.
fn list_macro<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location) -> Option<rustc_span::Span> {
    let span = body.source_info(at).span;
    span.macro_backtrace().any(|m| m.macro_def_id.is_some_and(|d| tcx.is_diagnostic_item(rustc_span::Symbol::intern("vec_macro"), d))).then(|| span.source_callsite())
}

/// What an instruction puts into `part` of the place it writes.
fn puts<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location, part: &[EndProjection], unnamed: &dyn Fn(&PlaceId) -> bool) -> Vec<Taken> {
    let deeper = |mut t: Taken, rest: &[EndProjection]| { t.place.projection.extend_from_slice(rest); t };
    let items = tcx.lang_items();
    let Some(statement) = body[at.block].statements.get(at.statement_index) else {
        let TerminatorKind::Call { func, args, .. } = &body[at.block].terminator().kind else { return Vec::new() };
        let first = || args.first().and_then(|a| taken(tcx, &a.node)).into_iter().collect();
        // (`vec![a, b]`: what is written into the box it is made from.)
        if let (true, Some(of)) = (part.is_empty(), list_macro(tcx, body, at)) {
            return body.basic_blocks.iter().flat_map(|b| &b.statements).filter(|s| s.source_info.span.source_callsite() == of).filter_map(|s| match &s.kind {
                StatementKind::Assign(a) => if let Rvalue::Aggregate(kind, operands) = &a.1 { matches!(**kind, AggregateKind::Array(_)).then_some(operands) } else { None },
                _ => None,
            }).flat_map(|operands| operands.iter().filter_map(|o| taken(tcx, o)).filter(|t| t.how == How::Move)).map(|t| Taken { listed: true, ..t }).collect();
        }
        // (`?` looks into the value it gets: its good part is a part of that.)
        let branch = func.const_fn_def().is_some_and(|(d, _)| items.branch_fn() == Some(d));
        if branch && matches!(part, [EndProjection::Downcast(0), EndProjection::Field(0), ..]) { return first(); }
        // (A `for` takes its list, and then one thing after the other out of it.)
        if desugared(body, at) {
            let of = func.const_fn_def().map(|(d, _)| d);
            if of == items.into_iter_fn() && part.is_empty() { return first(); }
            if of == items.next_fn() && matches!(part, [EndProjection::Downcast(1), EndProjection::Field(0), ..]) {
                return first().into_iter().map(|mut t: Taken| { t.place.projection.push(EndProjection::Deref); Taken { listed: true, ..t } }).collect();
            }
        }
        // (`&v[i]`, a `&String` that is used as a `&str`: still a reference into it.)
        let within = operator(tcx, body, at).is_some_and(|t| [items.deref_trait(), items.deref_mut_trait(), items.index_trait(), items.index_mut_trait()].contains(&Some(t)));
        if !within { return Vec::new(); }
        // (What a reference is to: an element, read.)
        let read = part.first() == Some(&EndProjection::Deref);
        if !read && !part.is_empty() { return Vec::new(); }
        return first().into_iter().map(|t: Taken| {
            let how = match type_of(tcx, body, &t.place).and_then(|t| t.ref_mutability()) { Some(m) if m.is_mut() => How::Mut, _ => How::Shared };
            if read { Taken { listed: true, ..deeper(t, &[EndProjection::Deref]) } } else { Taken { how, ..t } }
        }).collect();
    };
    let StatementKind::Assign(a) = &statement.kind else { return Vec::new() };
    match &a.1 {
        Rvalue::Use(o, ..) | Rvalue::Cast(_, o, _) => taken(tcx, o).map(|t| deeper(t, part)).into_iter().collect(),
        // (Read through a reference made here: what it points to.)
        Rvalue::Ref(_, _, of) if part.first() == Some(&EndProjection::Deref) => vec![deeper(Taken { place: PlaceId::new(tcx, *of), how: How::Move, here: false, within: Vec::new(), listed: false, copied: None, again: false, took: None }, &part[1..])],
        Rvalue::Ref(_, kind, of) if part.is_empty() => {
            let how = match kind { BorrowKind::Mut { .. } => How::Mut, BorrowKind::Shared => How::Shared, BorrowKind::Fake(_) => return Vec::new() };
            let place = PlaceId::new(tcx, *of);
            // (`&*r` of a `&` is `r`, copied.)
            if let Some((EndProjection::Deref, whole)) = place.projection.split_last() {
                let r = PlaceId { local: place.local, projection: whole.to_vec() };
                if how == How::Shared && type_of(tcx, body, &r).is_some_and(|t| t.ref_mutability() == Some(rustc_middle::ty::Mutability::Not)) {
                    return vec![Taken { place: r, how: How::Copy, here: false, within: Vec::new(), listed: false, copied: None, again: true, took: None }];
                }
            }
            // (Of what a reference without a name points to: that goes on.)
            let reference = place.projection.iter().position(|e| *e == EndProjection::Deref).map(|i| PlaceId { local: place.local, projection: place.projection[..i].to_vec() })
                .filter(|r| unnamed(r) && type_of(tcx, body, r).is_some_and(|t| t.is_ref()));
            vec![if let Some(place) = reference { Taken { place, how, here: false, within: Vec::new(), listed: false, copied: None, again: false, took: None } } else { Taken { place, how, here: true, within: Vec::new(), listed: false, copied: None, again: false, took: None } }]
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

/// Where a value ends up: in a column, as an argument of a call, or with the
/// caller.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Goal { Column(PlaceId), Call(Location), Caller }

/// One value's way: from a column or a call, to where it ends up. (`lent`: it is
/// stored through a reference made there. `taken_out`: something on the way took
/// it out of what left: a `for`, a `?`. `on`: where it is borrowed again on its
/// way, the last first. `goes`: what it is before it leaves.)
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Flow { pub goes: Goes, pub from: Source, pub out: Location, pub to: Goal, pub into: Location, pub lent: Option<Location>, pub how: How, pub taken_out: bool, pub on: Vec<Location> }

/// The values a statement stores in a column, from another one or from a call,
/// on their way through what has none.
pub(super) fn ways(body: &Body<'_>, flows: &[Flow]) -> Vec<Way> {
    flows.iter().filter(|f| f.into.statement_index < body[f.into.block].statements.len()).filter_map(|f| match &f.to {
        Goal::Column(to) => Some(Way { from: f.from.clone(), out: f.out, to: to.clone(), into: f.into, lent: f.lent, how: if f.from == Source::Call || f.from == Source::Listed { How::Move } else { f.how } }),
        _ => None,
    }).collect()
}

/// Every value's way, from each place where one ends up back to where it was.
pub(super) fn flows<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, blocks: &BTreeSet<BasicBlock>, next: &dyn Fn(BasicBlock) -> Vec<BasicBlock>, drawn: &dyn Fn(&PlaceId) -> bool, all: &BTreeSet<PlaceId>, guards: &Guards, gathered: &Gathered) -> Vec<Flow> {
    // The column a place is in: its own, or that of the smallest whole.
    let column = |p: &PlaceId| (0..=p.projection.len()).rev().map(|n| PlaceId { local: p.local, projection: p.projection[..n].to_vec() }).find(|w| drawn(w));
    // (What `?` binds its value to is a variable of its own, without a column.)
    let unnamed = |p: &PlaceId| p.local != rustc_middle::mir::RETURN_PLACE && p.local.index() > body.arg_count;
    let bare = |p: &PlaceId| unnamed(p) && column(p).is_none();
    let mut ends: BTreeMap<BasicBlock, Vec<Location>> = BTreeMap::new();
    for &b in blocks { for to in next(b) { ends.entry(to).or_default().push(body.terminator_loc(b)); } }
    let before = |l: Location| -> Vec<Location> {
        match l.statement_index.checked_sub(1) {
            Some(i) => vec![Location { statement_index: i, ..l }],
            None => ends.get(&l.block).cloned().unwrap_or_default(),
        }
    };
    let copies = |p: &PlaceId| type_of(tcx, body, p).is_some_and(|t| tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(t)));
    let empty = |p: &PlaceId| type_of(tcx, body, p).is_some_and(|t| t.is_unit());
    let mut out = BTreeSet::new();
    let mut trace = |start: Vec<Taken>, into: Location, lent: Option<Location>, whole: Option<&PlaceId>, goes_to: &dyn Fn(&[EndProjection]) -> Goal| {
        // (`inside`: in a value without a name that is itself only lent.)
        let mut open: Vec<(Taken, bool, Vec<Location>, Location, bool)> = start.into_iter().map(|t| { let on = if t.how.lends() && !t.here { vec![into] } else { Vec::new() }; (t, false, on, into, false) }).collect();
        let mut met = BTreeSet::new();
        while let Some((Taken { place, how, here, within, listed, copied, again, took }, out_of, on, read, inside)) = open.pop() {
            let goes = |place: &PlaceId, arrives: &PlaceId, to: &Goal| Goes { place: place.clone(), at: took.unwrap_or(read), into, becomes: (!matches!(to, Goal::Call(_))).then(|| arrives.clone()), part: match to { Goal::Column(c) => arrives.projection.len() > c.projection.len(), _ => !within.is_empty() } };
            let place = guards.stands_for(place);
            let to = goes_to(&within);
            // (What a call made is what arrives of it.)
            let arrives = whole.map_or_else(|| place.clone(), |w| PlaceId { local: w.local, projection: [&w.projection[..], &within].concat() });
            if let Some(from) = column(&place) {
                if inside { continue; }
                // (`r.len()` of a `&` borrows it anew for the call.)
                let how = if again && matches!(to, Goal::Call(_)) { How::Shared } else { how };
                // (What can be copied is, also by its last use.)
                let how = if how == How::Move && copied.unwrap_or_else(|| copies(&place)) { How::Copy } else { how };
                // (What a value without a name lends to a call needs no sign.)
                if how.lends() && matches!(to, Goal::Call(_)) && unnamed(&from) && !body.local_decls[from.local].is_user_variable() { continue; }
                if to != Goal::Column(from.clone()) { out.insert(Flow { goes: goes(&place, &arrives, &to), from: Source::Column(from), out: read, to: to.clone(), into, lent, how, taken_out: out_of, on }); }
                continue;
            }
            if !unnamed(&place) { continue; }
            // (A reference to a copy of a reference still leads to what that is
            // to. Of `&Some(&x)`, `&mut |y| x += y` only what is lent in it is
            // lent on: the value itself stays there.)
            let ty = type_of(tcx, body, &place);
            let inside = inside || here && !ty.is_some_and(|t| t.is_ref());
            if inside && !ty.is_some_and(|t| t.has_free_regions()) { continue; }
            // Back to where it was given its value, on every way.
            let mut back = before(read);
            while let Some(l) = back.pop() {
                if !met.insert((l, place.clone(), within.clone())) { continue; }
                // (What comes out of `0..n` one after the other is neither 0 nor n.)
                let struct_ = matches!(body[l.block].statements.get(l.statement_index).map(|s| &s.kind), Some(StatementKind::Assign(a)) if matches!(&a.1, Rvalue::Aggregate(k, _) if matches!(**k, AggregateKind::Adt(def, ..) if tcx.adt_def(def).is_struct())));
                let more = |part: &[EndProjection], of: &[EndProjection], out: bool| if listed && struct_ { Vec::new() } else { puts(tcx, body, l, part, &bare) }.into_iter().map(|t| (!t.how.lends() && inside, Taken { how: if inside && t.how.lends() { t.how } else { t.how.then(how) }, within: [&within, of, &t.within].concat(), listed: listed || t.listed, copied: copied.or_else(|| t.listed.then(|| copies(&place))), again: again || t.again, took: took.or(t.listed.then_some(read)), ..t }, out_of || out, l)).map(|(still, t, x, l)| { let mut on = on.clone(); if t.how.lends() && !t.here && !on.contains(&l) { on.push(l); } (t, x, on, l, still) }).collect::<Vec<_>>();
                match writes(tcx, body, l).filter(|w| is_part(&place, w) || is_part(w, &place)) {
                    Some(w) if is_part(&place, &w) => {
                        if l.statement_index == body[l.block].statements.len() && !empty(&arrives) && !inside { out.insert(Flow { goes: Goes { at: l, ..goes(&place, &arrives, &to) }, from: if listed { Source::Listed } else { Source::Call }, out: l, to: to.clone(), into, lent, how: if copies(&arrives) { How::Copy } else { How::Move }, taken_out: false, on: Vec::new() }); }
                        let part = &place.projection[w.projection.len()..];
                        open.extend(more(part, &[], !part.is_empty() && l.statement_index == body[l.block].statements.len()));
                    }
                    // (Only a part of it: the rest came before.)
                    Some(w) => { open.extend(more(&[], &w.projection[place.projection.len()..], false)); back.extend(before(l)); }
                    None => back.extend(before(l)),
                }
            }
        }
    };
    let mut direct = Vec::new();
    let result = |w: &PlaceId| w.local == rustc_middle::mir::RETURN_PLACE;
    for &block in blocks {
        for statement_index in 0..=body[block].statements.len() {
            let into = Location { block, statement_index };
            // (It goes into the smallest column it becomes a part of.)
            // (A branch's value for a `let`: from there, not from where rustc has gathered it.)
            if gathered.done.contains(&into) { continue; }
            if let Some(w) = gathered.at.get(&into).map(|g| g.0.clone()).or_else(|| writes(tcx, body, into)) {
                let found = if column(&w).is_some() { Some((w.clone(), None)) } else if result(&w) { None } else { behind(tcx, body, w.clone()).filter(|(p, _)| column(p).is_some()) };
                if let Some((whole, lent)) = found {
                    let goes_to = |within: &[EndProjection]| Goal::Column(column(&PlaceId { local: whole.local, projection: [&whole.projection, within].concat() }).unwrap_or_else(|| whole.clone()));
                    if statement_index == body[block].statements.len() { direct.push(Flow { goes: Goes { place: w.clone(), at: into, into, becomes: Some(w.clone()), part: false }, from: Source::Call, out: into, to: goes_to(&[]), into, lent, how: if copies(&whole) { How::Copy } else { How::Move }, taken_out: false, on: Vec::new() }); }
                    trace(puts(tcx, body, into, &[], &bare), into, lent, Some(&whole), &goes_to);
                    // (With a whole goes each part that has a column.)
                    for part in all.iter().filter(|p| **p != whole && is_part(p, &whole)) {
                        trace(puts(tcx, body, into, &part.projection[whole.projection.len()..], &bare), into, lent, Some(part), &|_| Goal::Column(part.clone()));
                    }
                } else if result(&w) && !empty(&w) {
                    if statement_index == body[block].statements.len() { direct.push(Flow { goes: Goes { place: w.clone(), at: into, into, becomes: Some(w.clone()), part: false }, from: Source::Call, out: into, to: Goal::Caller, into, lent: None, how: if copies(&w) { How::Copy } else { How::Move }, taken_out: false, on: Vec::new() }); }
                    trace(puts(tcx, body, into, &[], &bare), into, None, Some(&w), &|_| Goal::Caller);
                }
            }
            if let (true, TerminatorKind::Call { args, .. }) = (statement_index == body[block].statements.len(), &body[block].terminator().kind) {
                // (What `vec!` gets goes into the list.)
                if list_macro(tcx, body, into).is_some() { continue; }
                trace(args.iter().filter_map(|a| taken(tcx, &a.node)).collect(), into, None, None, &|_| Goal::Call(into));
            }
        }
    }
    out.extend(direct);
    out.into_iter().collect()
}
