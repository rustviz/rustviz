//! What a reference points to, read from the MIR alone. A loan in a
//! reference's lifetime only says what stays borrowed: `longest(&s, &t)`
//! keeps both. "x is a reference to a" needs more: `ways` walks each path
//! with this map of what the references on it point to.
use super::*;
use crate::facts::{type_parts::field_ty, EndProjection as P};
use rustc_middle::mir::{AggregateKind, BasicBlock, BorrowKind, Local, Operand, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::{GenericArgKind, Ty, TyKind};
use std::collections::BTreeSet;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum To {
    /// This very place.
    At(PlaceId),
    /// Somewhere inside: what a library call hands out (`v.first()`, `&v[0]`).
    In(PlaceId),
    /// Perhaps here: a function's result, whose signature ties it to this
    /// argument. What the function gives back, only its body knows.
    Via(PlaceId),
    /// Something its lifetime allows: nothing more is known, or a
    /// collection may have given this reference away.
    Tied,
    Unknown,
    /// A literal or a static: nothing here is borrowed.
    Literal,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum K { Field(usize), Variant(usize), Element(u64), Any, Own }
pub(crate) type Key = (Local, Vec<K>);
pub(crate) type Map = BTreeMap<Key, BTreeSet<To>>;

/// How far a place is followed into a value.
const DEEP: usize = 9;

fn key(p: &PlaceId) -> Key {
    (p.local, p.projection.iter().filter_map(|s| Some(match s {
        P::Deref => K::Own,
        P::Field(f) => K::Field(*f),
        P::Downcast(v) => K::Variant(*v),
        P::ConstantIndex { offset, from_end: false, .. } => K::Element(*offset),
        P::Index(_) | P::ConstantIndex { .. } | P::Subslice { .. } => K::Any,
        P::OpaqueCast(_) | P::UnwrapUnsafeBinder(_) => return None,
    })).collect())
}
fn meets(a: &K, b: &K) -> bool { a == b || matches!((a, b), (K::Any, K::Any | K::Element(_)) | (K::Element(_), K::Any)) }
/// `a` holds `b`, or is it.
fn covers(a: &[K], b: &[K]) -> bool { a.len() <= b.len() && a.iter().zip(b).all(|(x, y)| meets(x, y)) }

/// The type can hold a reference.
fn refers(ty: Ty<'_>) -> bool {
    ty.walk().any(|a| match a.kind() {
        GenericArgKind::Lifetime(_) => true,
        GenericArgKind::Type(t) => matches!(t.kind(), TyKind::Ref(..) | TyKind::RawPtr(..) | TyKind::Dynamic(..)),
        _ => false,
    })
}

impl<'tcx> Account<'_, 'tcx> {
    /// A place, with an index that is a constant written as one.
    fn fixed(&self, p: rustc_middle::mir::Place<'tcx>) -> PlaceId { self.exact(PlaceId::new(self.tcx, p)) }
    pub(super) fn exact(&self, mut q: PlaceId) -> PlaceId {
        for s in &mut q.projection {
            let P::Index(i) = *s else { continue };
            let mut given = self.body.basic_blocks.iter().flat_map(|d| &d.statements).filter_map(|st| match &st.kind {
                StatementKind::Assign(a) if a.0.local.as_usize() == i => Some(&a.1),
                _ => None,
            });
            let (Some(Rvalue::Use(Operand::Constant(c), ..)), None) = (given.next(), given.next()) else { continue };
            let Some(n) = c.const_.try_to_scalar_int().map(|n| n.to_target_usize(self.tcx)) else { continue };
            *s = P::ConstantIndex { offset: n, min_length: 0, from_end: false };
        }
        q
    }
    fn at_ref(&self, p: &PlaceId, i: usize) -> bool {
        self.ty(&PlaceId { local: p.local, projection: p.projection[..i].to_vec() }).is_some_and(|t| t.is_ref() || t.is_raw_ptr())
    }
    /// The places a path means, once the references in it are followed.
    pub(super) fn resolve(&self, m: &Map, p: &PlaceId) -> BTreeSet<To> {
        let mut now = BTreeSet::from([To::At(PlaceId::local(p.local))]);
        for (i, s) in p.projection.iter().enumerate() {
            let behind = *s == P::Deref && self.at_ref(p, i);
            now = now.into_iter().flat_map(|t| match t {
                To::At(q) if behind => self.read(m, &q),
                // (`cur = next` in a list goes ever deeper: somewhere in it.)
                To::At(q) if q.projection.len() >= DEEP => { let own = matches!(q.projection.first(), Some(P::Deref)); BTreeSet::from([To::In(PlaceId { local: q.local, projection: if own { vec![P::Deref] } else { vec![] } })]) }
                To::At(mut q) => { q.projection.push(s.clone()); BTreeSet::from([To::At(q)]) }
                To::In(q) if !behind => BTreeSet::from([To::In(q)]),
                _ => BTreeSet::from([To::Unknown]),
            }).collect();
        }
        now
    }
    /// What the reference in this place points to.
    fn read(&self, m: &Map, q: &PlaceId) -> BTreeSet<To> {
        let (l, k) = key(q);
        let out: BTreeSet<To> = m.iter().filter(|((o, e), _)| *o == l && covers(e, &k)).flat_map(|(_, s)| s.iter().cloned()).collect();
        if !out.is_empty() { return out; }
        // What a parameter points to has no other name than `*x`.
        let fixed = q.projection.is_empty() && (1..=self.body.arg_count).contains(&l.as_usize()) && self.body.local_decls[l].mutability.is_not();
        BTreeSet::from([if fixed { To::At(PlaceId { local: l, projection: vec![P::Deref] }) } else { To::Unknown }])
    }
    /// Everything the references in a value point to, by their place in it.
    fn value(&self, m: &Map, op: &Operand<'tcx>) -> Vec<(Vec<K>, BTreeSet<To>)> {
        let ty = op.ty(&self.body.local_decls, self.tcx);
        // (A function's name has lifetimes in its type, and no reference.)
        if !refers(ty) || op.place().is_none() && matches!(ty.kind(), TyKind::FnDef(..) | TyKind::FnPtr(..) | TyKind::Closure(..)) { return vec![]; }
        let Some(p) = op.place() else { return vec![(vec![], BTreeSet::from([To::Literal]))] };
        let p = self.fixed(p);
        let mut out = vec![];
        for t in self.resolve(m, &p) {
            let To::At(q) = t else { out.push((vec![], BTreeSet::from([To::Unknown]))); continue };
            let (l, k) = key(&q);
            let mut any = false;
            for ((_, e), s) in m.iter().filter(|((o, _), _)| *o == l) {
                if covers(e, &k) { out.push((vec![], s.clone())); any = true; }
                else if covers(&k, e) { out.push((e[k.len()..].to_vec(), s.clone())); any = true; }
            }
            if !any && self.ty(&q).is_some_and(|t| t.is_ref()) { out.push((vec![], self.read(m, &q))); }
            else if !any && (1..=self.body.arg_count).contains(&l.as_usize()) { out.push((vec![], BTreeSet::from([To::Unknown]))); }
        }
        out
    }
    fn put(&self, m: &mut Map, to: &PlaceId, value: Vec<(Vec<K>, BTreeSet<To>)>) {
        let places = self.resolve(m, to);
        let sure = places.len() == 1;
        for t in places {
            // (Somewhere inside a collection: one more thing it can hold.)
            if let To::In(q) = &t {
                let (l, mut k) = key(q);
                k.push(K::Any);
                for (_, s) in &value { m.entry((l, k.clone())).or_default().extend(s.iter().cloned()); }
                continue;
            }
            // (Through what a function gave back: perhaps here.)
            if let To::Via(q) = &t { if !value.is_empty() { m.entry(key(q)).or_default().insert(To::Unknown); } continue; }
            let To::At(q) = t else { continue };
            let (l, k) = key(&q);
            // (Only what lies in this very place: of `[r; 3]` one element is written.)
            if sure && !k.contains(&K::Any) { m.retain(|(o, e), _| !(*o == l && e.starts_with(&k))); }
            for (more, s) in &value {
                let mut e = k.clone();
                e.extend(more);
                m.entry((l, e)).or_default().extend(s.iter().cloned());
            }
        }
    }
    fn step(&self, m: &mut Map, st: &StatementKind<'tcx>) {
        let unknown = || vec![(vec![], BTreeSet::from([To::Unknown]))];
        let a = match st {
            StatementKind::StorageDead(l) | StatementKind::StorageLive(l) => { m.retain(|(o, _), _| o != l); return; }
            StatementKind::Assign(a) => a,
            _ => return,
        };
        let dest = self.fixed(a.0);
        let whole = refers(a.0.ty(&self.body.local_decls, self.tcx).ty);
        let value = match &a.1 {
            _ if !whole => vec![],
            Rvalue::Use(op, ..) | Rvalue::Cast(_, op, _) => self.value(m, op),
            Rvalue::CopyForDeref(p) => self.value(m, &Operand::Copy(*p)),
            Rvalue::Repeat(op, _) => self.value(m, op).into_iter().map(|(mut k, s)| { k.insert(0, K::Any); (k, s) }).collect(),
            Rvalue::Ref(_, kind, p) => {
                let q = self.fixed(*p);
                let to = self.resolve(m, &q);
                // Through a raw pointer others can give what lies there a new
                // value unseen. (Every other write comes by here.)
                if matches!(kind, BorrowKind::Mut { .. }) && refers(p.ty(&self.body.local_decls, self.tcx).ty) && self.becomes_raw(a.0.local) {
                    for t in &to { if let To::At(t) | To::In(t) = t { m.entry(key(t)).or_default().insert(To::Unknown); } }
                }
                vec![(vec![], to)]
            }
            Rvalue::Aggregate(kind, ops) => {
                let front = match &**kind {
                    AggregateKind::Adt(d, v, _, _, None) if self.tcx.adt_def(*d).is_enum() => vec![K::Variant(v.as_usize())],
                    AggregateKind::Adt(_, _, _, _, Some(_)) => { let v = unknown(); self.put(m, &dest, v); return; }
                    _ => vec![],
                };
                let array = matches!(&**kind, AggregateKind::Array(_));
                ops.iter().enumerate().flat_map(|(i, op)| {
                    let i = if array { K::Element(i as u64) } else { K::Field(i) };
                    let front = front.clone();
                    self.value(m, op).into_iter().map(move |(k, s)| (front.iter().copied().chain([i]).chain(k).collect(), s))
                }).collect()
            }
            _ => unknown(),
        };
        self.put(m, &dest, value);
    }
    /// The reference, or one made from it, becomes a raw pointer.
    fn becomes_raw(&self, l: Local) -> bool {
        // (In a loop two references can be made from each other.)
        let (mut met, mut open) = (BTreeSet::from([l]), vec![l]);
        while let Some(l) = open.pop() {
            for s in self.body.basic_blocks.iter().filter(|b| !b.is_cleanup).flat_map(|b| &b.statements) {
                let StatementKind::Assign(a) = &s.kind else { continue };
                let goes_on = match &a.1 {
                    Rvalue::RawPtr(_, p) if p.local == l => return true,
                    Rvalue::Cast(_, op, t) if op.place().is_some_and(|p| p.local == l) && t.is_raw_ptr() => return true,
                    Rvalue::Ref(_, _, p) => p.local == l,
                    Rvalue::Use(op, ..) => op.place().is_some_and(|p| p.local == l) && a.0.projection.is_empty(),
                    _ => false,
                };
                if goes_on && met.insert(a.0.local) { open.push(a.0.local); }
            }
        }
        false
    }
    fn library(&self, func: &Operand<'tcx>, args: &[rustc_span::Spanned<Operand<'tcx>>]) -> Option<rustc_hir::def_id::DefId> {
        let (def, _) = func.const_fn_def()?;
        if def.is_local() || !matches!(self.tcx.crate_name(def.krate).as_str(), "core" | "alloc" | "std") { return None; }
        // (A trait's method can be the program's own.)
        let own = args.first().map(|a| a.node.ty(&self.body.local_decls, self.tcx).peel_refs());
        if self.tcx.trait_of_assoc(def).is_some() && own.is_some_and(|t| t.ty_adt_def().is_some_and(|d| d.did().is_local())) { return None; }
        Some(def)
    }
    fn collection(&self, q: &PlaceId) -> bool {
        self.ty(q).and_then(|t| t.ty_adt_def()).is_some_and(|d| ["Vec", "VecDeque", "HashMap", "BTreeMap", "HashSet", "BTreeSet", "BinaryHeap", "LinkedList"].contains(&self.tcx.item_name(d.did()).as_str()))
    }
    /// What a call can put into the places it gets mutably.
    fn called_with(&self, m: &mut Map, b: BasicBlock) {
        let TerminatorKind::Call { func, args, .. } = &self.body[b].terminator().kind else { return };
        let library = self.library(func, args);
        for (i, a) in args.iter().enumerate() {
            let t = a.node.ty(&self.body.local_decls, self.tcx);
            // (A closure or a struct with mutable references in it: what they
            // reach can change.)
            if !t.is_ref() || matches!(t.peel_refs().kind(), TyKind::Closure(..)) {
                let writes = matches!(t.peel_refs().kind(), TyKind::Closure(..)) || library.is_none() && t.walk().any(|g| matches!(g.kind(), GenericArgKind::Type(x) if x.ref_mutability().is_some_and(|m| m.is_mut())));
                if writes {
                    let mut to: Vec<To> = self.value(m, &a.node).into_iter().flat_map(|v| v.1).collect();
                    // (`&mut closure`: what it captured.)
                    for x in to.clone() { if let To::At(q) = x { to.extend(self.contents(m, &q).into_iter().flatten()); } }
                    for x in to { if let To::At(q) | To::In(q) | To::Via(q) = x { if self.ty(&q).is_some_and(refers) && !matches!(self.ty(&q).map(|t| *t.kind()), Some(TyKind::Closure(..))) { m.entry(key(&q)).or_default().insert(To::Unknown); } } }
                }
                continue;
            }
            if t.ref_mutability().is_none_or(|x| x.is_not()) || !t.builtin_deref(true).is_some_and(refers) { continue; }
            let to: Vec<To> = self.value(m, &a.node).into_iter().flat_map(|v| v.1).collect();
            let brings: BTreeSet<To> = match library {
                Some(_) => args.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, o)| self.value(m, &o.node)).flat_map(|v| v.1).collect(),
                None => BTreeSet::from([To::Unknown]),
            };
            let gives = library.is_some_and(|d| ["pop", "clear", "truncate", "remove", "retain", "drain", "take", "split", "replace", "swap", "dedup"].iter().any(|n| self.tcx.item_name(d).as_str().contains(n)));
            for t in to {
                let (To::At(q) | To::In(q)) = t else { continue };
                let (l, k) = key(&q);
                // (Only a collection has room for one thing more.)
                let room = self.collection(&q);
                if library.is_none() || !room { m.entry((l, k)).or_default().insert(To::Unknown); continue; }
                if gives { for ((o, e), s) in m.iter_mut() { if *o == l && covers(&k, e) && !s.is_empty() { s.insert(To::Tied); } } }
                // Each thing it brings is one more thing to hold.
                for x in &brings {
                    let n = (0..).map(K::Element).find(|n| { let mut e = k.clone(); e.push(*n); m.get(&(l, e)).is_none_or(|s| s.contains(x)) });
                    let mut e = k.clone();
                    e.extend(n);
                    m.entry((l, e)).or_default().insert(x.clone());
                }
            }
        }
    }
    /// A library function hands out only what its arguments reach. (Which
    /// one, its signature says: `aims` asks the loans.)
    fn returned_from(&self, m: &Map, b: BasicBlock) -> Option<(PlaceId, Vec<(Vec<K>, BTreeSet<To>)>)> {
        let TerminatorKind::Call { func, args, destination, .. } = &self.body[b].terminator().kind else { return None };
        let dest = self.fixed(*destination);
        let ty = destination.ty(&self.body.local_decls, self.tcx).ty;
        if !refers(ty) { return Some((dest, vec![])); }
        let unknown = Some((dest.clone(), vec![(vec![], BTreeSet::from([To::Tied]))]));
        if self.library(func, args).is_none() {
            let from: BTreeSet<To> = args.iter().flat_map(|a| self.value(m, &a.node)).flat_map(|v| v.1).map(|t| match t { To::At(q) | To::In(q) | To::Via(q) => To::Via(q), t => t }).collect();
            if from.is_empty() || from.contains(&To::Unknown) || from.contains(&To::Tied) || func.const_fn_def().is_none() { return unknown; }
            return Some((dest, vec![(vec![], from)]));
        }
        let mut out = BTreeSet::new();
        let mut parts: Vec<(Vec<K>, BTreeSet<To>)> = vec![];
        let inside: Vec<Ty<'tcx>> = ty.walk().filter_map(|g| match g.kind() { GenericArgKind::Type(t) if t != ty => Some(self.tcx.erase_and_anonymize_regions(t)), _ => None }).collect();
        for a in args {
            let t = a.node.ty(&self.body.local_decls, self.tcx);
            // (`iter.map(closure)`: the result is made of both.)
            if ty.ty_adt_def().is_some() && !t.is_ref() && inside.contains(&self.tcx.erase_and_anonymize_regions(t)) {
                for (_, s) in self.value(m, &a.node) { parts.push((vec![K::Element(parts.len() as u64)], s)); }
                continue;
            }
            if matches!(t.peel_refs().kind(), TyKind::Closure(..) | TyKind::FnDef(..) | TyKind::FnPtr(..)) { return unknown; }
            for (_, s) in self.value(m, &a.node) {
                // (`iter.next()`: not into the iterator, into what that one goes over.)
                let s: BTreeSet<To> = s.into_iter().flat_map(|x| match &x {
                    To::At(q) if t.is_ref() && !self.collection(q) && self.ty(q).is_some_and(refers) => {
                        let inner: BTreeSet<To> = self.contents(m, q).into_iter().flatten().filter(|t| *t != To::Literal).collect();
                        if inner.is_empty() { BTreeSet::from([x]) } else { inner }
                    }
                    _ => BTreeSet::from([x]),
                }).collect();
                out.extend(s.into_iter().map(|x| match x {
                    To::At(q) if !t.is_ref() && self.ty(&q).is_some_and(|q| ty.walk().any(|g| matches!(g.kind(), GenericArgKind::Type(r)
                        if r.builtin_deref(true).is_some_and(|r| self.tcx.erase_and_anonymize_regions(r) == q)))) => To::At(q),
                    To::At(q) => To::In(q),
                    x => x,
                }));
            }
        }
        // (`Vec::new()`: nothing came in, so nothing is in it.)
        if !out.is_empty() { parts.push((if parts.is_empty() { vec![] } else { vec![K::Element(parts.len() as u64)] }, out)); }
        Some((dest, parts))
    }

    /// The locals whose references can come into these.
    pub(super) fn slice_of(&self, of: impl IntoIterator<Item = Local>) -> BTreeSet<Local> {
        let mut s: BTreeSet<Local> = of.into_iter().collect();
        loop {
            let n = s.len();
            for b in self.body.basic_blocks.iter().filter(|b| !b.is_cleanup) {
                for st in &b.statements {
                    let StatementKind::Assign(a) = &st.kind else { continue };
                    // (What goes in through a mutable reference comes this way.)
                    if matches!(&a.1, Rvalue::Ref(_, BorrowKind::Mut { .. }, p) if s.contains(&p.local) && refers(p.ty(&self.body.local_decls, self.tcx).ty)) { s.insert(a.0.local); }
                    // (What a closure captured to change it, its call changes.)
                    if let Rvalue::Aggregate(k, ops) = &a.1 { if matches!(**k, AggregateKind::Closure(..)) && ops.iter().any(|o| o.place().is_some_and(|p| s.contains(&p.local)) && o.ty(&self.body.local_decls, self.tcx).ref_mutability().is_some_and(|m| m.is_mut())) { s.insert(a.0.local); } }
                    if !s.contains(&a.0.local) { continue; }
                    let mut take = |op: &Operand<'tcx>| if let Some(p) = op.place() { if refers(op.ty(&self.body.local_decls, self.tcx)) { s.insert(p.local); } };
                    match &a.1 {
                        Rvalue::Use(op, ..) | Rvalue::Cast(_, op, _) | Rvalue::Repeat(op, _) => take(op),
                        Rvalue::Aggregate(_, ops) => ops.iter().for_each(take),
                        Rvalue::CopyForDeref(p) => { s.insert(p.local); }
                        // (A reborrow asks what the other reference points to, a call
                        // what lies in the place it gets.)
                        Rvalue::Ref(_, _, p) if p.projection.iter().any(|x| matches!(x, rustc_middle::mir::ProjectionElem::Deref)) || refers(p.ty(&self.body.local_decls, self.tcx).ty) => { s.insert(p.local); }
                        _ => {}
                    }
                }
                if let TerminatorKind::Call { args, destination, .. } = &b.terminator().kind {
                    // (What `index_mut` gives back writes into what it got.)
                    let written = |l: Local, t: Ty<'tcx>| s.contains(&l) && t.ref_mutability().is_some_and(|m| m.is_mut());
                    if args.iter().any(|a| a.node.place().is_some_and(|p| written(p.local, a.node.ty(&self.body.local_decls, self.tcx)))) && destination.ty(&self.body.local_decls, self.tcx).ty.ref_mutability().is_some_and(|m| m.is_mut()) { s.insert(destination.local); }
                    if s.contains(&destination.local) || args.iter().any(|a| a.node.place().is_some_and(|p| a.node.ty(&self.body.local_decls, self.tcx).ref_mutability().is_some_and(|m| m.is_mut()) && s.contains(&p.local))) { for a in args { if let Some(p) = a.node.place() { if refers(a.node.ty(&self.body.local_decls, self.tcx)) { s.insert(p.local); } } } }
                }
            }
            if s.len() == n { return s; }
        }
    }
    /// One point of the graph.
    pub(super) fn trace(&self, at: super::paths::Point, m: &mut Map, slice: &BTreeSet<Local>) {
        let (l, None) = at else { return };
        let d = &self.body[l.block];
        match d.statements.get(l.statement_index) {
            Some(st) => {
                let mine = match &st.kind {
                    StatementKind::StorageDead(x) | StatementKind::StorageLive(x) => slice.contains(x),
                    StatementKind::Assign(a) => slice.contains(&a.0.local) || matches!(&a.1, Rvalue::Ref(_, BorrowKind::Mut { .. }, p) if slice.contains(&p.local)),
                    _ => false,
                };
                if mine { self.step(m, &st.kind); m.retain(|(o, _), _| slice.contains(o)); }
            }
            None => {
                let back = self.returned_from(m, l.block).filter(|(d, _)| slice.contains(&d.local));
                self.called_with(m, l.block);
                m.retain(|(o, _), _| slice.contains(o));
                if let Some((d, v)) = back { self.put(m, &d, v); }
            }
        }
    }
    /// Every reference inside `p`, each with its own set.
    pub(super) fn contents(&self, m: &Map, p: &PlaceId) -> BTreeSet<BTreeSet<To>> {
        let unknown = || vec![BTreeSet::from([To::Unknown])];
        self.resolve(m, p).into_iter().flat_map(|t| {
            let To::At(q) = t else { return unknown() };
            // (A reference points to one place; what lies there isn't its own.)
            if self.ty(&q).is_some_and(|t| t.is_ref()) { return vec![self.read(m, &q)]; }
            let (l, k) = key(&q);
            let out: Vec<_> = m.iter().filter(|((o, e), _)| *o == l && (covers(e, &k) || covers(&k, e))).map(|(_, s)| s.clone()).collect();
            if !out.is_empty() { return out; }
            // (A parameter, or a value without a reference in it.)
            if (1..=self.body.arg_count).contains(&l.as_usize()) { unknown() } else { vec![] }
        }).collect()
    }
    /// The type has room for one reference at most.
    pub(super) fn single(&self, ty: Ty<'tcx>) -> bool {
        fn room<'t>(tcx: TyCtxt<'t>, within: rustc_middle::ty::TypingEnv<'t>, ty: Ty<'t>, deep: usize) -> usize {
            if deep > 5 { return 9; }
            match ty.kind() {
                TyKind::Ref(..) => 1,
                TyKind::Tuple(f) => f.iter().map(|t| room(tcx, within, t, deep + 1)).sum(),
                TyKind::Array(t, _) => 9 * room(tcx, within, *t, deep + 1),
                TyKind::Adt(d, args) if d.did().is_local() || d.is_struct() && !args.types().any(refers) => {
                    if !refers(ty) { return 0; }
                    if !d.did().is_local() { return 1; }
                    d.variants().iter().map(|v| v.fields.iter().map(|f| room(tcx, within, tcx.erase_and_anonymize_regions(field_ty(tcx, within, f, args)), deep + 1)).sum::<usize>()).max().unwrap_or(0)
                }
                TyKind::Adt(d, args) if d.is_enum() || d.is_box() => args.types().map(|t| room(tcx, within, t, deep + 1)).max().unwrap_or(0),
                _ => if refers(ty) { 9 } else { 0 },
            }
        }
        room(self.tcx, self.body.typing_env(self.tcx), ty, 0) <= 1
    }
}
