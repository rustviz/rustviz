//! Explicit Iterator::next returns an ordinary Option. Its discriminant
//! gets a Variant cue, not the Next cue of a desugared for loop. Preserve
//! that distinction and recover the two calls behind a checked conjunction.
use super::*;
use rustc_hir::LangItem;

pub(in crate::text_oracle::v2) struct NextPair {
    pub first: Named,
    pub second: Named,
    pub results: (Local, Local),
}

impl Compiler<'_, '_> {
    // The discriminant and leg were checked when forming the cue. Trace
    // its exact, single-definition slot to the lang item and the mutable
    // borrow passed as Self. A method merely called next is insufficient.
    fn next_receiver(&self, cue: &Cue) -> Option<(Named, Location, Local)> {
        let Cue::Enum {
            source,
            choice: Choice::Variant(_),
            selected,
            ..
        } = cue
        else {
            return None;
        };
        if !source.projection.is_empty()
            || !(self.tcx.is_lang_item(*selected, LangItem::OptionSome)
                || self.tcx.is_lang_item(*selected, LangItem::OptionNone))
        {
            return None;
        }
        let &[call] = self.definitions.get(&source.local)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Call {
            func,
            args,
            destination,
            call_source: CallSource::Normal,
            target: Some(_),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if destination.as_local() != Some(source.local)
            || self.mir.source_info(call).span.from_expansion()
            || !self
                .tcx
                .is_lang_item(func.const_fn_def()?.0, LangItem::IteratorNext)
        {
            return None;
        }
        let [receiver] = &args[..] else { return None };
        let tmp = receiver.node.place()?.as_local()?;
        let l = transfer::iterator(self.mir, call, tmp)?;
        if self.shadowed.contains(&l) || !self.mir.local_decls[l].is_user_variable() {
            return None;
        }
        Some((self.named(Place::from(l))?, call, source.local))
    }

    pub(super) fn identify_next_pairs(&self, proofs: &mut [Proven]) {
        for p in proofs {
            let Some(Cue::All(terms)) = p.cue() else {
                continue;
            };
            let mut visible = terms
                .iter()
                .filter(|(_, _, q)| !matches!(q, Cue::AssertSuccess { .. }));
            let (Some((_, _, a)), Some((_, _, b)), None) =
                (visible.next(), visible.next(), visible.next())
            else {
                continue;
            };
            let (Some((first, from, x)), Some((second, to, y))) =
                (self.next_receiver(a), self.next_receiver(b))
            else {
                continue;
            };
            if x == y
                || first.id == second.id
                || first.name == second.name
                || !from.dominates(to, self.mir.basic_blocks.dominators())
            {
                continue;
            }
            p.evidence.push_str(&format!(
                "; Iterator::next on {:?} at {from:?} -> {x:?}, then {:?} at {to:?} -> {y:?}",
                first.id.local, second.id.local
            ));
            p.execution.next_pair = Some(Box::new(NextPair {
                first,
                second,
                results: (x, y),
            }));
        }
    }
}
