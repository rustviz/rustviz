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
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Called only for the direct through route in receipts::portion.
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
            || self.run(drop, store) != Some(1)
        {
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
        let (ItemOrigin::Call { callee, .. }, ptr) = self.from_call(producer)? else {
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
        })
    }
}
