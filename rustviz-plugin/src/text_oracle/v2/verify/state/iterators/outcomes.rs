//! A call to Iterator::next produces an Option even when only the
//! Some payload is bound. State the two alternatives at the receiver
//! on return. Do not infer the outcome of this call, or a later one.
use super::*;
use rustc_hir::LangItem;

impl Compiler<'_, '_> {
    fn explicit_outcome(&self, p: &Proven) -> Option<(Location, Location, Location, Location)> {
        let Fact::End {
            loan,
            returning: Some(CallEnd::Named(name)),
            operand: None,
            possible: None,
            purpose: None,
            secondary: None,
            link: None,
            guard_end: None,
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(call, normal) = p.domain.witness else {
            return None;
        };
        if name != "next"
            || loan.kind != LoanKind::Mutable
            || p.expansion.is_some()
            || self.mir.source_info(call).span.from_expansion()
            || !self.real_edge(call, normal)
        {
            return None;
        }
        let TerminatorKind::Call {
            func,
            args,
            destination,
            call_source: CallSource::Normal,
            target: Some(ret),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let [arg] = args.as_ref() else { return None };
        let tmp = arg.node.place()?.as_local()?;
        let receiver = transfer::iterator(self.mir, call, tmp)?;
        let local = destination.as_local()?;
        if !self
            .tcx
            .is_lang_item(func.const_fn_def()?.0, LangItem::IteratorNext)
            || ret.start_location() != normal
            || self.prev.get(&normal)?.as_slice() != [call]
            || self.definitions.get(&local)?.as_slice() != [call]
            || self.mir.local_decls[local].is_user_variable()
            || self.exposed.contains(&local)
            || loan.source.id != PlaceId::local(receiver)
            || !self.mir.local_decls[receiver].is_user_variable()
        {
            return None;
        }

        // Require a direct discriminant test in the normal successor,
        // with distinct real edges for the two Option variants.
        let test = Location {
            block: *ret,
            statement_index: self.mir[*ret].statements.len(),
        };
        let TerminatorKind::SwitchInt { discr, targets } = self.term(test)? else {
            return None;
        };
        let key = discr.place()?.as_local()?;
        let &[read] = self.definitions.get(&key)?.as_slice() else {
            return None;
        };
        let (slot, Rvalue::Discriminant(value)) = self.assignment(read)? else {
            return None;
        };
        if read.block != *ret
            || slot.as_local()? != key
            || value != destination
            || self.exposed.contains(&key)
        {
            return None;
        }
        self.straight(call, read)?;
        self.straight(read, test)?;
        let ty::Adt(adt, _) = value.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        if !self.tcx.is_lang_item(adt.did(), LangItem::Option) || adt.variants().len() != 2 {
            return None;
        }
        let edge = |variant| {
            let (id, discr) = adt
                .discriminants(self.tcx)
                .find(|(id, _)| self.tcx.is_lang_item(adt.variant(*id).def_id, variant))?;
            let entry = targets.target_for_value(discr.val).start_location();
            let fields = adt.variant(id).fields.len();
            (self.real_edge(test, entry) && !self.invalid_choice(entry)).then_some((entry, fields))
        };
        let (some, 1) = edge(LangItem::OptionSome)? else {
            return None;
        };
        let (none, 0) = edge(LangItem::OptionNone)? else {
            return None;
        };
        (some != none).then_some((call, test, some, none))
    }

    pub(super) fn explicit_outcomes(&self, proofs: &mut [Proven]) {
        for p in proofs {
            if let Some((call, test, some, none)) = self.explicit_outcome(p) {
                p.execution.iterator_outcome = true;
                p.evidence.push_str(&format!(
                    "; Iterator::next return at {call:?} tested at {test:?}, Some to {some:?} and None to {none:?}"
                ));
            }
        }
    }
}
