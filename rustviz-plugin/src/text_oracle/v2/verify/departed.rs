//! A loop's returning arm need not traverse the back edge. A column
//! may also represent other, independent pattern bindings. Prove that
//! none can be live anywhere between this retirement and return.
use super::*;
use rustc_mir_dataflow::impls::{always_storage_live_locals, MaybeStorageLive};

impl Compiler<'_, '_> {
    pub(super) fn departing_columns(&self, out: &mut [Proven], columns: &marks::Columns) {
        let mut storage = None;
        for i in 0..out.len() {
            let p = &out[i];
            let Some(local) = p.execution.arm_local_exit else {
                continue;
            };
            let Some(origin) = p.execution.jump_origin else {
                continue;
            };
            let MarkWitness::Point(Cut::At(end)) = p.domain.witness else {
                continue;
            };
            let Fact::StorageEnd {
                place,
                parameter: false,
                ..
            } = p.fact()
            else {
                continue;
            };
            if !self.uses.storage.contains(&(local, end))
                || place.id != PlaceId::local(local)
                || self.run(origin, end).is_none()
            {
                continue;
            }
            // Scope-end requests are placed after proof. Require an
            // unambiguous body + local registration and check the actual
            // position again when the request has been placed.
            let mut registrations = columns.iter().filter(|(_, (body, places))| {
                *body == p.domain.body.def_index() && places.contains(&place.id)
            });
            let Some((&hash, (_, places))) = registrations.next() else {
                continue;
            };
            if registrations.next().is_some()
                || places.iter().any(|q| {
                    !q.projection.is_empty() || !self.mir.local_decls[q.local].is_user_variable()
                })
            {
                continue;
            }
            let live = storage.get_or_insert_with(|| {
                MaybeStorageLive::new(std::borrow::Cow::Owned(always_storage_live_locals(
                    self.mir,
                )))
                .iterate_to_fixpoint(self.tcx, self.mir, None)
                .into_results_cursor(self.mir)
            });
            let mut at = end;
            let mut path = Vec::new();
            while path.len() <= self.next.len() {
                let Some(next) = self
                    .next
                    .get(&at)
                    .and_then(|xs| xs.iter().copied().find(|&t| self.real_edge(at, t)))
                else {
                    break;
                };
                if !self.normal_step(at, next) || self.mir[next.block].is_cleanup {
                    break;
                }
                live.seek_before_primary_effect(next);
                if places.iter().any(|q| live.get().contains(q.local)) {
                    break;
                }
                at = next;
                path.push(at);
                if matches!(self.term(at), Some(TerminatorKind::Return)) {
                    out[i].execution.retired_column = Some(hash);
                    out[i].evidence.push_str(&format!(
                        "; no registered binding has live storage on the return path {path:?}"
                    ));
                    break;
                }
            }
        }
    }
}
