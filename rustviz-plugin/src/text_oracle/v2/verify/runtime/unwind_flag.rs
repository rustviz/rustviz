//! The panic helper and a later consuming call may share one cleanup.
//! Check the compiler-generated flag *at the diverging call*. Other
//! arrivals at the same cleanup can have the opposite flag value.
use super::*;

impl<'tcx> Replay<'tcx> {
    pub(in super::super) fn helper_drop(
        &self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
        call: Location,
        id: &PlaceId,
    ) -> Option<BasicBlock> {
        if let Some(bb) = self.unwind_owner(c, at, call, id) {
            return Some(bb);
        }
        let TerminatorKind::Drop {
            place,
            replace: false,
            ..
        } = *c.term(at)?
        else {
            return None;
        };
        if place.as_local() != Some(id.local)
            || !id.projection.is_empty()
            || !scope_exit::concrete_field(c, id)
        {
            return None;
        }
        let &(source, mut check) = self.calls.get(&call)?;
        let mut seen = BTreeSet::new();
        // No flag changes between the call and this cleanup test.
        let (flag, targets) = loop {
            let data = &self.body[check];
            if !seen.insert(check) || !data.is_cleanup || !data.statements.is_empty() {
                return None;
            }
            match &data.terminator().kind {
                TerminatorKind::Goto { target } => check = *target,
                TerminatorKind::SwitchInt { discr, targets } => {
                    break (discr.place()?.as_local()?, targets)
                }
                _ => return None,
            }
        };
        if flag.index() < c.mir.local_decls.len() || !self.body.local_decls[flag].ty.is_bool() {
            return None;
        }
        let bit = self.flag_at_call(source, flag)?;
        let successor = targets.target_for_value(bit);
        only(self.groups.get(&at)?.iter().copied().filter(|&bb|{
            self.body[bb].is_cleanup &&
            matches!(self.body[bb].terminator().kind,TerminatorKind::Drop{place:p,replace:false,..}if p==place)
            && self.all_cleanup(successor,bb)
        }))
    }

    // Find the last write on every path to the call. The flag is a
    // fresh Boolean in the lowered MIR, absent from the original body.
    fn flag_at_call(&self, call: BasicBlock, flag: Local) -> Option<u128> {
        let mut seen = BTreeSet::new();
        let mut pending = vec![call];
        let mut value = None;
        while let Some(bb) = pending.pop() {
            if !seen.insert(bb) {
                continue;
            }
            let data = &self.body[bb];
            if data.is_cleanup
                || matches!(data.terminator().kind,TerminatorKind::Call{destination,..}if destination.local==flag)
            {
                return None;
            }
            let mut found = false;
            for statement in data.statements.iter().rev() {
                match &statement.kind {
                    StatementKind::Assign(a) if a.0.local == flag => {
                        let Rvalue::Use(Operand::Constant(k)) = &a.1 else {
                            return None;
                        };
                        let bit = k.const_.try_to_scalar_int()?.to_bits_unchecked();
                        if value.replace(bit).is_some_and(|v| v != bit) {
                            return None;
                        }
                        found = true;
                        break;
                    }
                    StatementKind::StorageDead(l) | StatementKind::StorageLive(l) if *l == flag => {
                        return None
                    }
                    _ => (),
                }
            }
            if !found {
                let incoming = &self.body.basic_blocks.predecessors()[bb];
                if bb == START_BLOCK || incoming.is_empty() {
                    return None;
                }
                pending.extend(incoming.iter().copied());
            }
        }
        value
    }
}
