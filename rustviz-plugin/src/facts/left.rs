//! What is left of each value: for every part rustc moves on its own, whether
//! it can be there, can be gone, or can belong to a variant the value isn't.
//! Followed along the edges that run. (rustc's own two analyses go along its
//! imaginary edges as well, and count a variant's part as gone wherever the
//! value is another variant.) What a drop finds is asked here too, by the
//! drawing for all ways together and by the texts for each way.
use super::schema::{EndProjection, PlaceId};
use super::SegmentPoint;
use super::type_parts::field_ty;
use rustc_abi::{FieldIdx, VariantIdx, FIRST_VARIANT};
use rustc_index::IndexVec;
use rustc_middle::mir::{AggregateKind, BasicBlock, Body, BorrowKind, Local, Location, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind, START_BLOCK};
use rustc_middle::ty::{Ty, TyCtxt, TyKind};
use rustc_mir_dataflow::move_paths::{LookupResult, MoveData, MovePathIndex};
use rustc_mir_dataflow::{drop_flag_effects_for_function_entry, drop_flag_effects_for_location, on_all_children_bits, on_lookup_result_bits, DropFlagState};
use std::collections::{BTreeMap, BTreeSet};

/// Which of the three some path brings here.
pub(crate) const THERE: u8 = 1;
pub(crate) const GONE: u8 = 2;
pub(crate) const OTHER: u8 = 4;
/// There, and a variant that has nothing to drop (`None`).
const EMPTY: u8 = 8;

pub(crate) type Parts = IndexVec<MovePathIndex, u8>;

/// What a drop of a value finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ToDrop {
    Nothing,
    /// Only on some of the ways that bring the value here.
    Perhaps,
    /// Something moved out, something is left.
    Rest,
    Whole,
}

/// One answer for several ways, each with whether something moved out on it. (If
/// nothing ever did, a `None` on one way is dropped like the others' `Some`.)
pub(crate) fn together(ways: &BTreeSet<(ToDrop, bool)>) -> ToDrop {
    if ways.iter().all(|w| !w.1) { return ways.last().map_or(ToDrop::Nothing, |w| w.0); }
    let all: BTreeSet<ToDrop> = ways.iter().map(|w| w.0).collect();
    match (all.first(), all.last()) {
        (None | Some(ToDrop::Nothing), None | Some(ToDrop::Nothing)) => ToDrop::Nothing,
        (Some(ToDrop::Nothing | ToDrop::Perhaps), _) => ToDrop::Perhaps,
        (Some(least), _) => *least,
        (None, _) => ToDrop::Nothing,
    }
}

/// How many ways of one variable are told apart.
const MANY: usize = 64;

/// What each way brings of one variable, by block (`Left::each`).
pub(crate) struct Each { only: Vec<bool>, entry: BTreeMap<BasicBlock, BTreeSet<Vec<u8>>> }

pub(crate) struct Left<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    moves: &'a MoveData<'tcx>,
    paths: BTreeMap<PlaceId, MovePathIndex>,
    entry: BTreeMap<BasicBlock, Parts>,
}

impl<'a, 'tcx> Left<'a, 'tcx> {
    pub(crate) fn new(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, moves: &'a MoveData<'tcx>, next: &dyn Fn(BasicBlock) -> Vec<BasicBlock>) -> Self {
        let paths = moves.move_paths.iter_enumerated().map(|(i, p)| (PlaceId::new(tcx, p.place), i)).collect();
        let mut left = Left { tcx, body, moves, paths, entry: BTreeMap::new() };
        left.entry.insert(START_BLOCK, left.start());
        let mut work = vec![START_BLOCK];
        while let Some(b) = work.pop() {
            for to in next(b) {
                let out = left.along(body.terminator_loc(b), to);
                let into = left.entry.entry(to).or_insert_with(|| IndexVec::from_elem(0, &moves.move_paths));
                let mut more = false;
                for (have, new) in into.iter_mut().zip(&out) { more |= *have | new != *have; *have |= new; }
                if more { work.push(to); }
            }
        }
        left
    }

    /// The parts of a variable that rustc moves on their own, itself too.
    pub(crate) fn paths_of(&self, local: rustc_middle::mir::Local) -> Vec<MovePathIndex> {
        self.paths.range(PlaceId::local(local)..).take_while(|(p, _)| p.local == local).map(|(_, i)| *i).collect()
    }

    /// What each way brings to every block, for one variable alone: not all of
    /// them together. (On one way `a.0` moved out, on the other `a.1`: something
    /// is left on both.) If there are too many to tell apart, they are one.
    pub(crate) fn each(&self, local: Local, next: &dyn Fn(BasicBlock) -> Vec<BasicBlock>) -> Each {
        let mine: Vec<bool> = self.moves.move_paths.iter().map(|m| m.place.local == local).collect();
        let only = |mut p: Parts| { for (x, mine) in p.iter_mut().zip(&mine) { if !mine { *x = 0; } } p };
        let mut entry: BTreeMap<BasicBlock, BTreeSet<Vec<u8>>> = BTreeMap::new();
        let first = only(self.start());
        let mut work = vec![(START_BLOCK, first)];
        while let Some((b, parts)) = work.pop() {
            let have = entry.entry(b).or_default();
            if !have.insert(parts.raw.clone()) { continue; }
            if have.len() > MANY { let entry = self.entry.iter().map(|(b, p)| (*b, BTreeSet::from([only(p.clone()).raw]))).collect(); return Each { only: mine, entry }; }
            let end = self.body.terminator_loc(b);
            let mut out = parts;
            for statement_index in 0..=end.statement_index { self.pass(Location { block: b, statement_index }, &mut out); }
            for to in next(b) { let mut there = out.clone(); self.edge(end, to, &mut there); work.push((to, only(there))); }
        }
        Each { only: mine, entry }
    }

    /// What a drop of the place finds at a point, on all the ways that come there.
    pub(crate) fn finds(&self, place: &PlaceId, each: &Each, point: SegmentPoint) -> BTreeSet<(ToDrop, bool)> {
        let (block, to) = match point { SegmentPoint::Before(l) | SegmentPoint::After(l) => (l, None), SegmentPoint::Edge { from, to } => (from, Some(to)) };
        let of: Vec<MovePathIndex> = self.paths.iter().filter(|(p, _)| is_part(p, place) || is_part(place, p)).map(|(_, &i)| i).collect();
        each.entry.get(&block.block).into_iter().flatten().map(|way| {
            let mut parts = Parts::from_raw(way.clone());
            for statement_index in 0..block.statement_index { self.pass(Location { statement_index, ..block }, &mut parts); }
            if let Some(to) = to { self.pass(block, &mut parts); if to != block.successor_within_block() { self.edge(block, to.block, &mut parts); } }
            for (x, mine) in parts.iter_mut().zip(&each.only) { if !mine { *x = 0; } }
            (self.to_drop(place, &parts), of.iter().any(|&i| parts[i] & GONE != 0))
        }).collect()
    }

    /// Where the function begins: its arguments are there.
    pub(crate) fn start(&self) -> Parts {
        let mut first: Parts = IndexVec::from_elem(GONE, &self.moves.move_paths);
        drop_flag_effects_for_function_entry(self.body, self.moves, |p, _| first[p] = THERE);
        first
    }

    /// Before an instruction does anything.
    pub(crate) fn before(&self, at: Location) -> Parts {
        let mut parts = self.entry.get(&at.block).cloned().unwrap_or_else(|| IndexVec::from_elem(0, &self.moves.move_paths));
        for statement_index in 0..at.statement_index { self.pass(Location { statement_index, ..at }, &mut parts); }
        parts
    }

    /// After a statement.
    pub(crate) fn after(&self, at: Location) -> Parts {
        let mut parts = self.before(at);
        self.pass(at, &mut parts);
        parts
    }

    /// On the way from a block's end into another block.
    pub(crate) fn along(&self, end: Location, to: BasicBlock) -> Parts {
        let mut parts = self.after(end);
        self.edge(end, to, &mut parts);
        parts
    }

    /// What the way itself adds: a call's result, the variant a test found.
    pub(crate) fn edge(&self, end: Location, to: BasicBlock, parts: &mut Parts) {
        match &self.body[end.block].terminator().kind {
            // (A call's result arrives on its way back.)
            TerminatorKind::Call { destination, target: Some(back), .. } if *back == to => self.set(*destination, THERE, parts),
            TerminatorKind::SwitchInt { discr, targets } => if let Some((of, variant)) = self.tested(end, discr) {
                let named: Vec<_> = targets.iter().map(|(value, b)| (variant(value), b)).collect();
                let here: Vec<_> = named.iter().filter(|(_, b)| *b == to).map(|(v, _)| *v).collect();
                let otherwise = targets.otherwise() == to;
                let mut child = self.moves.move_paths[of].first_child;
                while let Some(c) = child {
                    child = self.moves.move_paths[c].next_sibling;
                    let Some(ProjectionElem::Downcast(_, v)) = self.moves.move_paths[c].place.projection.last() else { continue };
                    let can = here.contains(&Some(*v)) || otherwise && !named.iter().any(|(n, _)| *n == Some(*v));
                    let only = here.len() == 1 && !otherwise;
                    on_all_children_bits(self.moves, c, |p| {
                        if !can { if parts[p] & (THERE | EMPTY) != 0 { parts[p] = parts[p] & !(THERE | EMPTY) | OTHER; } }
                        else if only && parts[p] != OTHER { parts[p] &= !OTHER; }
                    });
                }
            },
            _ => {}
        }
    }

    /// The value whose variant a branch tests, and the variant of each number.
    #[allow(clippy::type_complexity)]
    fn tested(&self, end: Location, discr: &Operand<'tcx>) -> Option<(MovePathIndex, Box<dyn Fn(u128) -> Option<rustc_abi::VariantIdx> + '_>)> {
        let local = discr.place()?.as_local()?;
        let of = self.body[end.block].statements.iter().rev().find_map(|s| match &s.kind {
            StatementKind::Assign(a) if a.0.as_local() == Some(local) => Some(if let Rvalue::Discriminant(of) = &a.1 { Some(*of) } else { None }),
            _ => None,
        })??;
        let LookupResult::Exact(path) = self.moves.rev_lookup.find(of.as_ref()) else { return None };
        let adt = of.ty(self.body, self.tcx).ty.ty_adt_def().filter(|d| d.is_enum())?;
        let numbers: Vec<_> = adt.discriminants(self.tcx).map(|(v, d)| (d.val, v)).collect();
        Some((path, Box::new(move |n| numbers.iter().find(|x| x.0 == n).map(|x| x.1))))
    }

    /// The smallest parts of a place that rustc moves apart, each with what is
    /// left of it (0: it is a part of another variant and says nothing) and
    /// whether its type needs a drop. One, if nothing was ever taken out of it.
    pub(crate) fn parts(&self, place: &PlaceId, bits: &Parts) -> Vec<(u8, bool)> {
        let mut out = Vec::new();
        self.parts_of(place, type_of(self.tcx, self.body, place), bits, &mut out);
        out
    }

    fn parts_of(&self, place: &PlaceId, ty: Option<Ty<'tcx>>, bits: &Parts, out: &mut Vec<(u8, bool)>) {
        let whole = (0..=place.projection.len()).rev().find_map(|n| self.paths.get(&PlaceId { local: place.local, projection: place.projection[..n].to_vec() }));
        let needs = ty.is_none_or(|t| self.tcx.erase_and_anonymize_regions(t).needs_drop(self.tcx, self.body.typing_env(self.tcx)));
        // (Empty on some ways only: its drop runs as for any value.)
        let own = whole.map_or((THERE, needs), |&i| if bits[i] & EMPTY != 0 { (bits[i] & !EMPTY | THERE, needs && bits[i] & THERE != 0) } else { (bits[i], needs) });
        let steps: BTreeSet<&EndProjection> = self.paths.range(place..).map(|x| x.0).take_while(|p| is_part(p, place)).filter(|p| **p != *place).map(|p| &p.projection[place.projection.len()]).collect();
        let Some(ty) = ty.filter(|t| !steps.is_empty() && !t.is_ref() && !t.is_raw_ptr()) else { out.push(own); return };
        let with = |step: EndProjection| { let mut p = place.clone(); p.projection.push(step); p };
        let n = out.len();
        match ty.kind() {
            TyKind::Adt(adt, _) if adt.is_enum() => {
                let known: BTreeSet<usize> = steps.iter().filter_map(|s| if let EndProjection::Downcast(v) = s { Some(*v) } else { None }).collect();
                for step in steps {
                let EndProjection::Downcast(v) = step else { continue };
                let inside = with(step.clone());
                for f in 0..adt.variant(VariantIdx::from_usize(*v)).fields.len() {
                    let mut p = inside.clone();
                    p.projection.push(EndProjection::Field(f));
                    self.parts_of(&p, field(self.tcx, self.body, ty, VariantIdx::from_usize(*v), f), bits, out);
                }
                }
                // Only what the variant it is has says something. If it is
                // none of those something was taken out of, it is whole.
                if out.len() > n && out[n..].iter().all(|p| p.0 == OTHER) {
                    let rest = (0..adt.variants().len()).filter(|v| !known.contains(v)).any(|v| (0..adt.variant(VariantIdx::from_usize(v)).fields.len())
                        .any(|f| field(self.tcx, self.body, ty, VariantIdx::from_usize(v), f).is_none_or(|t| self.tcx.erase_and_anonymize_regions(t).needs_drop(self.tcx, self.body.typing_env(self.tcx)))));
                    out[n..].fill((0, false));
                    out[n] = (THERE, rest);
                } else {
                    for p in &mut out[n..] { if p.0 == OTHER { *p = (0, false); } }
                }
            }
            _ if ty.is_box() => {
                self.parts_of(&with(EndProjection::Deref), ty.boxed_ty(), bits, out);
                // (Whatever it holds, the Box itself is dropped, unless something
                // moved out of it: an emptied one is only freed.)
                if out[n..].iter().all(|p| p.0 & GONE == 0) { out.push((own.0, true)); }
            }
            TyKind::Adt(adt, _) if adt.is_struct() => for f in 0..adt.non_enum_variant().fields.len() { self.parts_of(&with(EndProjection::Field(f)), field(self.tcx, self.body, ty, FIRST_VARIANT, f), bits, out); },
            TyKind::Tuple(fields) => for (f, t) in fields.iter().enumerate() { self.parts_of(&with(EndProjection::Field(f)), Some(t), bits, out); },
            TyKind::Closure(_, args) => for (f, t) in args.as_closure().upvar_tys().iter().enumerate() { self.parts_of(&with(EndProjection::Field(f)), Some(t), bits, out); },
            _ => {
                // (Elements: those taken out by name, and the rest.)
                let taken = steps.len();
                for step in steps { self.parts_of(&with(step.clone()), ty.builtin_index(), bits, out); }
                let all = matches!(ty.kind(), TyKind::Array(_, len) if len.try_to_target_usize(self.tcx).is_some_and(|len| len == taken as u64));
                if !all { out.push(own); }
            }
        }
        if out.len() == n { out.push(own); }
    }

    /// What a drop of the place finds: by its type, what moved out, and its
    /// variant.
    pub(crate) fn to_drop(&self, place: &PlaceId, bits: &Parts) -> ToDrop {
        let parts = self.parts(place, bits);
        let mut can = parts.iter().filter(|p| p.1 && p.0 & THERE != 0).peekable();
        if can.peek().is_none() { return ToDrop::Nothing; }
        if can.all(|p| p.0 & GONE != 0) { return ToDrop::Perhaps; }
        if parts.iter().any(|p| p.0 & GONE != 0) { ToDrop::Rest } else { ToDrop::Whole }
    }

    /// On every way here the place got a variant without fields last (`None`):
    /// written, or left by `take` or `replace`.
    pub(crate) fn empty_before(&self, p: &PlaceId, at: Location, preds: &dyn Fn(BasicBlock) -> Vec<BasicBlock>) -> bool {
        let bare = |v: &Rvalue<'tcx>| matches!(v, Rvalue::Aggregate(k, ops) if ops.is_empty() && matches!(**k, AggregateKind::Adt(d, ..) if self.tcx.adt_def(d).is_enum()));
        let mut seen = BTreeSet::new();
        let mut work = vec![(at.block, at.statement_index)];
        let mut found = false;
        while let Some((b, before)) = work.pop() {
            let mut told = None;
            for (i, s) in self.body[b].statements.iter().enumerate().take(before).rev() {
                let StatementKind::Assign(a) = &s.kind else { continue };
                let to = PlaceId::new(self.tcx, a.0);
                if to == *p { told = Some(bare(&a.1)); break; }
                if is_part(p, &to) || is_part(&to, p) { told = Some(false); break; }
                if let Rvalue::Ref(_, BorrowKind::Mut { .. }, of) = &a.1 {
                    let of = PlaceId::new(self.tcx, *of);
                    if of != *p { if is_part(p, &of) || is_part(&of, p) { told = Some(false); break; } continue; }
                    // (The call it goes to, at the end of this block.)
                    let mut carried = vec![a.0.local];
                    for s in &self.body[b].statements[i + 1..] {
                        if let StatementKind::Assign(a) = &s.kind { if matches!(&a.1, Rvalue::Ref(_, _, q) | Rvalue::Use(Operand::Move(q) | Operand::Copy(q)) if carried.contains(&q.local)) { carried.push(a.0.local); } }
                    }
                    let TerminatorKind::Call { func, args, .. } = &self.body[b].terminator().kind else { told = Some(false); break };
                    let mine = args.first().and_then(|a| a.node.place()).is_some_and(|q| carried.contains(&q.local));
                    let name = func.const_fn_def().map(|(d, _)| (self.tcx.item_name(d), d.is_local()));
                    told = Some(mine && match name {
                        Some((n, false)) if n.as_str() == "take" => type_of(self.tcx, self.body, p).and_then(|t| t.ty_adt_def()).is_some_and(|d| self.tcx.is_diagnostic_item(rustc_span::sym::Option, d.did())),
                        Some((n, false)) if n.as_str() == "replace" => args.get(1).and_then(|a| a.node.place()).is_some_and(|q| self.body[b].statements.iter().any(|s| matches!(&s.kind, StatementKind::Assign(a) if a.0 == q && bare(&a.1)))),
                        _ => false,
                    });
                    break;
                }
            }
            match told {
                Some(true) => { found = true; continue; }
                Some(false) => return false,
                None => {}
            }
            let before = preds(b);
            if before.is_empty() { return false; }
            for q in before {
                // (`None => slot = …`: the test has just found the variant without fields.)
                if self.found_empty(p, q, b) { found = true; continue; }
                if seen.insert(q) { work.push((q, self.body[q].statements.len())); }
            }
        }
        found
    }
    /// On this edge a test has found that the place holds a variant without fields.
    fn found_empty(&self, p: &PlaceId, from: BasicBlock, to: BasicBlock) -> bool {
        let TerminatorKind::SwitchInt { discr, targets } = &self.body[from].terminator().kind else { return false };
        let Some(d) = discr.place().and_then(|d| d.as_local()) else { return false };
        let assigned = |v: Local| self.body.basic_blocks.iter().filter(|d| !d.is_cleanup).flat_map(|d| &d.statements).filter_map(|s| match &s.kind { StatementKind::Assign(a) if a.0.as_local() == Some(v) => Some(&a.1), _ => None }).collect::<Vec<_>>();
        let [Rvalue::Discriminant(of)] = assigned(d)[..] else { return false };
        let mut q = PlaceId::new(self.tcx, *of);
        // (`match &mut self.weapon`: through the match's own reference.)
        if q.projection == [EndProjection::Deref] && !self.body.local_decls[q.local].is_user_variable() {
            let [Rvalue::Ref(_, _, r)] = assigned(q.local)[..] else { return false };
            q = PlaceId::new(self.tcx, *r);
        }
        if q != *p { return false; }
        let Some(def) = type_of(self.tcx, self.body, p).and_then(|t| t.ty_adt_def()).filter(|d| d.is_enum()) else { return false };
        let named: Vec<u128> = targets.iter().filter(|(_, b)| *b == to).map(|(v, _)| v).collect();
        let mut here = def.discriminants(self.tcx).filter(|(_, x)| named.contains(&x.val) || targets.otherwise() == to && !targets.iter().any(|(v, _)| v == x.val)).peekable();
        here.peek().is_some() && here.all(|(v, _)| def.variant(v).fields.is_empty())
    }

    fn set(&self, place: Place<'tcx>, to: u8, parts: &mut Parts) {
        on_lookup_result_bits(self.moves, self.moves.rev_lookup.find(place.as_ref()), |p| parts[p] = to);
    }

    /// A value that is written as one variant of an enum.
    fn built(&self, p: MovePathIndex, def: rustc_hir::def_id::DefId, variant: VariantIdx, args: rustc_middle::ty::GenericArgsRef<'tcx>, parts: &mut Parts) {
        let adt = self.tcx.adt_def(def);
        if !adt.is_enum() { return; }
        let ty = Ty::new_adt(self.tcx, adt, args);
        // (With a `Drop` of its own there is always something to run.)
        let holds = adt.has_dtor(self.tcx) || (0..adt.variant(variant).fields.len()).any(|f| field(self.tcx, self.body, ty, variant, f)
            .is_none_or(|t| self.tcx.erase_and_anonymize_regions(t).needs_drop(self.tcx, self.body.typing_env(self.tcx))));
        if !holds { parts[p] = EMPTY; }
        let mut child = self.moves.move_paths[p].first_child;
        while let Some(c) = child {
            child = self.moves.move_paths[c].next_sibling;
            if matches!(self.moves.move_paths[c].place.projection.last(), Some(ProjectionElem::Downcast(_, v)) if *v != variant) { on_all_children_bits(self.moves, c, |c| parts[c] = OTHER); }
        }
    }

    /// One statement or terminator.
    pub(crate) fn pass(&self, at: Location, parts: &mut Parts) {
        let statement = self.body[at.block].statements.get(at.statement_index).map(|s| &s.kind);
        drop_flag_effects_for_location(self.body, self.moves, at, |p, state| parts[p] = match state { DropFlagState::Present => THERE, DropFlagState::Absent => GONE });
        // (What a `&mut` reaches can become another variant.)
        if let Some(StatementKind::Assign(a)) = statement {
            if let Rvalue::Aggregate(kind, _) = &a.1 {
                if let (AggregateKind::Adt(def, variant, args, ..), LookupResult::Exact(p)) = (&**kind, self.moves.rev_lookup.find(a.0.as_ref())) { self.built(p, *def, *variant, args, parts); }
            }
            if let Rvalue::Ref(_, BorrowKind::Mut { .. }, place) | Rvalue::RawPtr(_, place) = &a.1 {
                if let LookupResult::Exact(p) = self.moves.rev_lookup.find(place.as_ref()) {
                    on_all_children_bits(self.moves, p, |p| if parts[p] & (OTHER | EMPTY) != 0 { parts[p] = parts[p] & !EMPTY | THERE; });
                }
            }
        }
    }
}

pub(crate) fn is_part(part: &PlaceId, whole: &PlaceId) -> bool { part.local == whole.local && part.projection.starts_with(&whole.projection) }

/// The type of a place.
pub(crate) fn type_of<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: &PlaceId) -> Option<Ty<'tcx>> { walk(tcx, body, place, &mut |_, _| {}) }

pub(crate) fn walk<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: &PlaceId, at: &mut dyn FnMut(usize, Ty<'tcx>)) -> Option<Ty<'tcx>> {
    let mut ty = body.local_decls.get(place.local)?.ty;
    let mut variant = FIRST_VARIANT;
    for (i, step) in place.projection.iter().enumerate() {
        at(i, ty);
        match step {
            EndProjection::Deref => ty = ty.builtin_deref(true)?,
            EndProjection::Field(f) => ty = field(tcx, body, ty, variant, *f)?,
            EndProjection::Downcast(v) => { variant = VariantIdx::from_usize(*v); continue; }
            EndProjection::OpaqueCast(t) | EndProjection::UnwrapUnsafeBinder(t) => ty = crate::portable::opened(tcx, t)?,
            _ => ty = ty.builtin_index()?,
        }
        variant = FIRST_VARIANT;
    }
    Some(ty)
}

fn field<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, ty: Ty<'tcx>, variant: VariantIdx, i: usize) -> Option<Ty<'tcx>> {
    match ty.kind() {
        TyKind::Adt(adt, args) => Some(field_ty(tcx, body, adt.variants().get(variant)?.fields.get(FieldIdx::from_usize(i))?, args)),
        TyKind::Tuple(parts) => parts.get(i).copied(),
        TyKind::Closure(_, args) => args.as_closure().upvar_tys().get(i).copied(),
        _ => None,
    }
}
