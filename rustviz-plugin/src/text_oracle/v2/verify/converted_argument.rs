//! Follow a reference through a typed unsizing conversion into an
//! ordinary function argument. A borrow by itself cannot establish
//! either the conversion or the identity of the receiving argument.
use super::*;
use rustc_hir::def::DefKind;
use ty::adjustment::PointerCoercion;

mod source;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum View {
    Slice,
    TraitObject,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Delivery {
    Direct,
    Reborrow,
    // The reborrow already has the same erased object type. Rustc
    // checks the lifetimes when preparing a second temporary.
    Lifetime,
}

pub(in super::super) struct Conversion {
    pub source: String,
    pub view: View,
    pub mutable: bool,
    pub written_type: Option<String>,
    pub callee: String,
    pub parameter: String,
    pub before_result: bool,
}

struct Input<'tcx> {
    issue: Location,
    source: Place<'tcx>,
    adjustment: Location,
    cast: Location,
    after_cast: [Option<Location>; 2],
    delivery: Delivery,
    view: View,
    mutable: bool,
    call: Location,
    position: usize,
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Only compiler temporaries on the same straight-line run qualify.
    // Check the MoveData entry as well as the actual operand.
    fn converted_move(
        &self,
        md: &MoveData<'tcx>,
        slot: Place<'tcx>,
        at: Location,
    ) -> Option<Location> {
        let def = self.prior_value(slot, at, true)?;
        (slot.as_local().is_some()
            && def.block == at.block
            && self.consumer(def, slot) == Some(at)
            && md.loc_map[at]
                .iter()
                .filter(|&&m| md.move_paths[md.moves[m].path].place == slot)
                .count()
                == 1)
            .then_some(def)
    }

    // Shared reborrows do not always have a BorrowIndex. Check the
    // inferred region on the Ref itself in either case.
    fn converted_ref(
        &self,
        at: Location,
        slot: Place<'tcx>,
        mutable: bool,
        call: Location,
    ) -> Option<Place<'tcx>> {
        let (dst, Rvalue::Ref(r, kind, src)) = self.assignment(at)? else {
            return None;
        };
        let ty::ReVar(region) = r.kind() else {
            return None;
        };
        let region = region.as_u32();
        let points = self.raw.regions.get(&region)?;
        if *dst != slot
            || !points.contains(&loc(at))
            || !points.contains(&loc(call))
            || !matches!(
                (kind, mutable),
                (BorrowKind::Shared, false)
                    | (
                        BorrowKind::Mut {
                            kind: MutBorrowKind::Default | MutBorrowKind::TwoPhaseBorrow
                        },
                        true
                    )
            )
        {
            return None;
        }
        if let Some(k) = self.second_site(at, region)?.index {
            let (_, loan) = self.bwf.borrow_set.location_map().get_index(k)?;
            if loan.borrowed_place() != *src
                || loan.assigned_place() != *dst
                || loan.kind() != *kind
            {
                return None;
            }
        } else if mutable {
            return None;
        }
        Some(*src)
    }

    fn converted_parent(
        &self,
        at: Location,
        slot: Place<'tcx>,
        mutable: bool,
        call: Location,
    ) -> Option<(Location, Place<'tcx>)> {
        let p = self.converted_ref(at, slot, mutable, call)?;
        if p.projection.as_slice() != [ProjectionElem::Deref] {
            return None;
        }
        let parent = Place::from(p.local);
        let def = self.prior_value(parent, at, true)?;
        (def.block == at.block
            && p.local.index() > self.mir.arg_count
            && !self.mir.local_decls[p.local].is_user_variable()
            && !self.raw.mir.names.contains_key(&p.local.as_u32())
            && self.definitions.get(&p.local)?.as_slice() == [def]
            && self
                .tcx
                .erase_and_anonymize_regions(self.mir.local_decls[p.local].ty)
                == self
                    .tcx
                    .erase_and_anonymize_regions(self.mir.local_decls[slot.local].ty))
        .then_some((def, parent))
    }

    fn converted_input(
        &self,
        md: &MoveData<'tcx>,
        call: Location,
        position: usize,
        passed: Place<'tcx>,
    ) -> Option<Input<'tcx>> {
        let ty = passed.ty(self.mir, self.tcx).ty;
        let ty::Ref(_, inner, mode) = *ty.kind() else {
            return None;
        };
        let view = match inner.kind() {
            ty::Slice(_) => View::Slice,
            ty::Dynamic(..) => View::TraitObject,
            _ => return None,
        };
        let mutable = mode.is_mut();
        let end = self.converted_move(md, passed, call)?;
        let erase = |ty| self.tcx.erase_and_anonymize_regions(ty);
        let (cast, result, delivery, after_cast) = match &self.assignment(end)?.1 {
            Rvalue::Ref(..) => {
                let (def, slot) = self.converted_parent(end, passed, mutable, call)?;
                (def, slot, Delivery::Reborrow, [Some(end), None])
            }
            Rvalue::Cast(
                CastKind::PointerCoercion(PointerCoercion::Unsize, CoercionSource::Implicit),
                Operand::Move(input),
                target,
            ) if view == View::TraitObject
                && *target != input.ty(self.mir, self.tcx).ty
                && erase(*target) == erase(input.ty(self.mir, self.tcx).ty) =>
            {
                let next = self.converted_move(md, *input, end)?;
                let (def, slot) = self.converted_parent(next, *input, mutable, call)?;
                (def, slot, Delivery::Lifetime, [Some(next), Some(end)])
            }
            _ => (end, passed, Delivery::Direct, [None, None]),
        };
        let (
            dst,
            Rvalue::Cast(
                CastKind::PointerCoercion(PointerCoercion::Unsize, how),
                Operand::Move(input),
                target,
            ),
        ) = self.assignment(cast)?
        else {
            return None;
        };
        let ty::Ref(_, from, m) = *input.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        // A second Unsize between identical object types is never
        // evidence for the first conversion from a concrete type.
        if *dst != result
            || m != mode
            || erase(*target) != erase(ty)
            || !matches!(
                (delivery, how),
                (Delivery::Direct, CoercionSource::Implicit)
                    | (
                        Delivery::Reborrow | Delivery::Lifetime,
                        CoercionSource::AsCast
                    )
            )
            || !match (from.kind(), inner.kind()) {
                (ty::Array(a, _), ty::Slice(b)) => erase(*a) == erase(*b),
                (ty::Dynamic(..), _) => false,
                (_, ty::Dynamic(..)) => true,
                _ => false,
            }
        {
            return None;
        }
        let adjustment = self.converted_move(md, *input, cast)?;
        let (issue, first) = self.converted_parent(adjustment, *input, mutable, call)?;
        let source = self.converted_ref(issue, first, mutable, call)?;
        self.run(issue, call)?;
        Some(Input {
            issue,
            source,
            adjustment,
            cast,
            after_cast,
            delivery,
            view,
            mutable,
            call,
            position,
        })
    }

    pub(super) fn converted_arguments(&self, proofs: &mut [Proven], md: &MoveData<'tcx>) {
        let mut matched = BTreeMap::<usize, Vec<_>>::new();
        for (bb, block) in self.mir.basic_blocks.iter_enumerated() {
            let TerminatorKind::Call {
                func,
                args,
                target: Some(target),
                call_source: CallSource::Normal,
                ..
            } = &block.terminator().kind
            else {
                continue;
            };
            let Some((def, _)) = func.const_fn_def() else {
                continue;
            };
            if block.is_cleanup || !def.is_local() || self.tcx.def_kind(def) != DefKind::Fn {
                continue;
            }
            let call = self.mir.terminator_loc(bb);
            if !self.real_edge(call, target.start_location()) {
                continue;
            }
            for (position, arg) in args.iter().enumerate() {
                let Operand::Move(passed) = arg.node else {
                    continue;
                };
                let Some(input) = self.converted_input(md, call, position, passed) else {
                    continue;
                };
                let Some((i, words, setup)) = self.converted_argument_anchor(&input, proofs) else {
                    continue;
                };
                matched.entry(i).or_default().push((input, words, setup));
            }
        }
        for (i, candidates) in matched {
            // A receipt for one slot must never silently cover the
            // next conversion, even when their spelling is identical.
            let Ok([(input, words, setup)]) = <[_; 1]>::try_from(candidates) else {
                continue;
            };
            let proof = &mut proofs[i];
            let locations = setup
                .into_iter()
                .flatten()
                .chain([input.issue, input.adjustment, input.cast])
                .chain(input.after_cast.into_iter().flatten())
                .chain([input.call]);
            proof.evidence.push_str(&format!(
                " | argument {} of {} ({})",
                input.position + 1,
                words.callee,
                words.parameter
            ));
            for at in locations {
                proof
                    .evidence
                    .push_str(&format!(" | {at:?} {}", self.raw.mir.steps[&loc(at)].stmt));
            }
            proof.execution.converted_argument = Some(Box::new(words));
        }
    }
}
