//! What is left of each value: for every part rustc moves on its own, whether
//! it can be there, can be gone, or can belong to a variant the value isn't.
//! Followed along the edges that run. (rustc's own two analyses go along its
//! imaginary edges as well, and count a variant's part as gone wherever the
//! value is another variant.)
use rustc_index::IndexVec;
use rustc_middle::mir::{BasicBlock, Body, BorrowKind, Location, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind, START_BLOCK};
use rustc_middle::ty::TyCtxt;
use rustc_mir_dataflow::move_paths::{LookupResult, MoveData, MovePathIndex};
use rustc_mir_dataflow::{drop_flag_effects_for_function_entry, drop_flag_effects_for_location, on_all_children_bits, on_lookup_result_bits, DropFlagState};
use std::collections::BTreeMap;

/// Which of the three some path brings here.
pub(super) const THERE: u8 = 1;
pub(super) const GONE: u8 = 2;
pub(super) const OTHER: u8 = 4;

pub(super) type Parts = IndexVec<MovePathIndex, u8>;

pub(super) struct Left<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    moves: &'a MoveData<'tcx>,
    entry: BTreeMap<BasicBlock, Parts>,
}

impl<'a, 'tcx> Left<'a, 'tcx> {
    pub(super) fn new(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, moves: &'a MoveData<'tcx>, next: &dyn Fn(BasicBlock) -> Vec<BasicBlock>) -> Self {
        let mut first: Parts = IndexVec::from_elem(GONE, &moves.move_paths);
        drop_flag_effects_for_function_entry(body, moves, |p, _| first[p] = THERE);
        let mut left = Left { tcx, body, moves, entry: BTreeMap::from([(START_BLOCK, first)]) };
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

    /// Before an instruction does anything.
    pub(super) fn before(&self, at: Location) -> Parts {
        let mut parts = self.entry.get(&at.block).cloned().unwrap_or_else(|| IndexVec::from_elem(0, &self.moves.move_paths));
        for statement_index in 0..at.statement_index { self.pass(Location { statement_index, ..at }, &mut parts); }
        parts
    }

    /// After a statement.
    pub(super) fn after(&self, at: Location) -> Parts {
        let mut parts = self.before(at);
        self.pass(at, &mut parts);
        parts
    }

    /// On the way from a block's end into another block.
    pub(super) fn along(&self, end: Location, to: BasicBlock) -> Parts {
        let mut parts = self.after(end);
        match &self.body[end.block].terminator().kind {
            // (A call's result arrives on its way back.)
            TerminatorKind::Call { destination, target: Some(back), .. } if *back == to => self.set(*destination, THERE, &mut parts),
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
                        if !can { if parts[p] & THERE != 0 { parts[p] = parts[p] & !THERE | OTHER; } }
                        else if only && parts[p] != OTHER { parts[p] &= !OTHER; }
                    });
                }
            },
            _ => {}
        }
        parts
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

    fn set(&self, place: Place<'tcx>, to: u8, parts: &mut Parts) {
        on_lookup_result_bits(self.moves, self.moves.rev_lookup.find(place.as_ref()), |p| parts[p] = to);
    }

    fn pass(&self, at: Location, parts: &mut Parts) {
        let statement = self.body[at.block].statements.get(at.statement_index).map(|s| &s.kind);
        drop_flag_effects_for_location(self.body, self.moves, at, |p, state| parts[p] = match state { DropFlagState::Present => THERE, DropFlagState::Absent => GONE });
        // (What a `&mut` reaches can become another variant.)
        if let Some(StatementKind::Assign(a)) = statement {
            if let Rvalue::Ref(_, BorrowKind::Mut { .. }, place) | Rvalue::RawPtr(_, place) = &a.1 {
                if let LookupResult::Exact(p) = self.moves.rev_lookup.find(place.as_ref()) {
                    on_all_children_bits(self.moves, p, |p| if parts[p] & OTHER != 0 { parts[p] |= THERE; });
                }
            }
        }
    }
}
