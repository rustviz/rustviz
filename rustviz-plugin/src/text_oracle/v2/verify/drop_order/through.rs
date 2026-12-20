//! Evidence for the old occupant of a store through a returned &mut.
//! The RHS call and the reference-producing call are separate operations.
use super::*;
use rustc_middle::ty::TypeVisitableExt;

pub(in super::super::super) struct Replacement {
    pub ty: String,
    pub via: String,
    pub fields: Vec<String>,
    pub block: u32,
    pub dependent: bool,
    pub staged: Option<String>,
    pub question: bool,
}

impl<'tcx> Compiler<'_, 'tcx> {
    // In pair(x).1 = create().0 rustc saves the field of create's
    // result in a fresh local before evaluating the destination. Both
    // moves must be part of this same straight normal continuation.
    pub(in super::super) fn staged_field(
        &self,
        [call, stage, producer, store]: [Location; 4],
        selected: Place<'tcx>,
    ) -> Option<(PlaceId, String)> {
        let (saved, Rvalue::Use(Operand::Move(field))) = self.assignment(stage)? else {
            return None;
        };
        let (_, Rvalue::Use(Operand::Move(consumed))) = self.assignment(store)? else {
            return None;
        };
        let [ProjectionElem::Field(index, _)] = field.projection[..] else {
            return None;
        };
        let name = match self.mir.local_decls[field.local].ty.kind() {
            ty::Tuple(_) => index.index().to_string(),
            ty::Adt(adt, _) if adt.is_struct() => {
                adt.non_enum_variant().fields[index].name.to_string()
            }
            _ => return None,
        };
        let (ItemOrigin::Call { callee, .. }, root) = self.from_call(call)? else {
            return None;
        };
        let text = format!("{callee}().{name}");
        let span = self.mir.source_info(stage).span;
        if *field != selected
            || root.as_local() != Some(field.local)
            || saved.as_local().is_none()
            || saved != consumed
            || self.prior(Place::from(field.local), stage)? != call
            || self.prior(*saved, store)? != stage
            || self.run(call, stage)? != 1
            || self.run(stage, producer)? == 0
            || self.mir[stage.block].is_cleanup
            || span.from_expansion()
            || self.mir.source_info(call).span.from_expansion()
            || self.tcx.sess.source_map().span_to_snippet(span).ok()? != text
        {
            return None;
        }
        Some((PlaceId::new(self.tcx, *saved), text))
    }

    // Called only for a proved through route in receipts::portion.
    // That route has already proved the two calls and the unique
    // reaching definition of the pointer on the normal continuation.
    pub(in super::super) fn returned_replacement(
        &self,
        [call, producer, drop, store]: [Location; 4],
        source: &PlaceId,
        slot: &PlaceId,
        earlier: &[Proven],
        replay: &mut Option<Option<runtime::Replay<'tcx>>>,
    ) -> Option<Replacement> {
        if [call, producer, drop, store]
            .iter()
            .any(|p| self.mir[p.block].is_cleanup)
        {
            return None;
        }
        let (ItemOrigin::Call { callee, .. }, ptr) = self.from_call(producer)? else {
            return None;
        };
        self.retained_replacement([drop, store], (ptr, callee), source, slot, earlier, replay)
    }

    pub(super) fn retained_replacement(
        &self,
        [drop, store]: [Location; 2],
        (ptr, callee): (Place<'tcx>, String),
        source: &PlaceId,
        slot: &PlaceId,
        earlier: &[Proven],
        replay: &mut Option<Option<runtime::Replay<'tcx>>>,
    ) -> Option<Replacement> {
        if self.run(drop, store) != Some(1) || self.mir[store.block].is_cleanup {
            return None;
        }
        let TerminatorKind::Drop {
            place: old,
            replace: true,
            target,
            ..
        } = *self.term(drop)?
        else {
            return None;
        };
        let (place, Rvalue::Use(Operand::Move(value))) = self.assignment(store)? else {
            return None;
        };
        let tcx = self.tcx;
        let ty = old.ty(self.mir, tcx).ty;
        if old != *place
            || target.start_location() != store
            || ptr.as_local() != Some(old.local)
            || PlaceId::new(tcx, old) != *slot
            || PlaceId::new(tcx, *value) != *source
            || !ty.needs_drop(tcx, self.mir.typing_env(tcx))
            || tcx.erase_and_anonymize_regions(ty)
                != tcx.erase_and_anonymize_regions(value.ty(self.mir, tcx).ty)
        {
            return None;
        }
        // Some method receivers already have that precise drop on
        // the referent's dot. Preserve their receipt without duplication.
        if earlier.iter().any(|p| {
            matches!(p.fact(), Fact::IndirectWrite { slot: dest, replaced: Some(q), .. }
                if dest == slot && q.drop == drop && p.route().ends_with(&[drop, store]))
        }) {
            return None;
        }
        let mut fields = Vec::new();
        for (base, elem) in old.iter_projections().skip(1) {
            let ProjectionElem::Field(f, _) = elem else {
                return None;
            };
            fields.push(match base.ty(self.mir, tcx).ty.kind() {
                ty::Tuple(_) => f.index().to_string(),
                ty::Adt(adt, _) if adt.is_struct() => {
                    adt.non_enum_variant().fields[f].name.to_string()
                }
                _ => return None,
            });
        }
        // A Drop site can disappear under elaboration. Require the
        // unique retained normal Drop for this exact projection.
        let block = replay
            .get_or_insert_with(|| runtime::Replay::new(self))
            .as_ref()?
            .replaced_referent(self, drop, old)?;
        Some(Replacement {
            ty: self.value_label(old)?,
            via: callee,
            fields,
            block,
            // A generic body can retain drop glue which becomes a
            // no-op after substitution. Do not promise work for it.
            dependent: ty.has_param() || ty.has_aliases(),
            staged: None,
            question: false,
        })
    }
}
