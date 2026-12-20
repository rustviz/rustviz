//! Inputs made by an expression can lack a source binding. Backtrack
//! from the proven loop setup through the implicit call. A nearby
//! constructor, even in the same loop head, need not supply the input.
use super::*;

impl Compiler<'_, '_> {
    fn vector_input(&self, p: &Proven) -> Option<(Location, Location, Location)> {
        let Fact::Store {
            dest,
            iterator: true,
            origin: None,
            stored: None,
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(bind)) = p.domain.witness else {
            return None;
        };
        if !p.route().is_empty() || !self.reachable.contains(&bind) {
            return None;
        }
        let (slot, Rvalue::Use(Operand::Move(result))) = self.assignment(bind)? else {
            return None;
        };
        let [call] = self.definitions.get(&result.as_local()?)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Call { args, .. } = self.term(*call)? else {
            return None;
        };
        let input = args.first()?.node.place()?;
        let local = input.as_local()?;
        let (write, iter) = self.for_binding(*call, local)?;
        if write != bind || slot.as_local()? != iter || dest.id != PlaceId::local(iter) {
            return None;
        }

        // store_origin requires the actual standard macro and a Vec
        // builder. consumer checks the intact, single-definition value.
        let [make] = self.definitions.get(&local)?.as_slice() else {
            return None;
        };
        let StoreOrigin::Vector { normal, .. } = self.store_origin(*make)? else {
            return None;
        };
        // Do not name an expansion the student only saw as a
        // differently named wrapper, even if it builds the same Vec.
        let spelled = self
            .tcx
            .sess
            .source_map()
            .span_to_snippet(self.mir.source_info(*make).span.source_callsite())
            .ok()?;
        let (path, _) = spelled.split_once('!')?;
        if path.rsplit("::").next()?.trim() != "vec"
            || self.prev.get(&normal)?.as_slice() != [*make]
            || self.consumer(*make, input)? != *call
        {
            return None;
        }
        Some((*make, *call, bind))
    }

    // On either normal return, the only intervening instructions can
    // end the storage of *other* temporaries or jump to the join. Do
    // not follow a write from the other arm backwards through the join.
    fn after_alternative(&self, make: Location, local: Local) -> Option<Location> {
        let TerminatorKind::Call {
            destination,
            target: Some(bb),
            ..
        } = self.term(make)?
        else {
            return None;
        };
        if destination.as_local()? != local || !self.real_edge(make, bb.start_location()) {
            return None;
        }
        let mut cursor = bb.start_location();
        let mut seen = BTreeSet::new();
        while seen.insert(cursor) {
            match self.term(cursor) {
                Some(TerminatorKind::Call { .. }) => return Some(cursor),
                Some(TerminatorKind::Goto { .. }) => {}
                None if matches!(self.mir[cursor.block].statements.get(cursor.statement_index)?.kind,
                    StatementKind::StorageDead(l) if l != local) => {}
                _ => return None,
            }
            let &[next] = self.next.get(&cursor)?.as_slice() else {
                return None;
            };
            if !self.real_edge(cursor, next) {
                return None;
            }
            cursor = next;
        }
        None
    }

    fn branch_input(&self, p: &Proven) -> Option<(Location, Location)> {
        let Fact::Relay {
            mode:
                RelayMode::Reborrow {
                    kind: LoanKind::Shared,
                    ..
                },
            receiver,
            argument: 1,
            passed,
            ..
        } = p.fact()
        else {
            return None;
        };
        let make = p.delivery()?;
        let (test, entry) = p.arm()?;
        if !matches!(p.cue(), Some(Cue::Boolean { .. }))
            || !self.real_edge(test, entry)
            || self.branch(make)? != (test, entry)
        {
            return None;
        }
        let TerminatorKind::Call {
            func,
            args,
            destination,
            call_source: CallSource::Normal,
            ..
        } = self.term(make)?
        else {
            return None;
        };
        let [arg] = args.as_ref() else {
            return None;
        };
        let local = destination.as_local()?;
        if self.mir.source_info(make).span.from_expansion()
            || receiver != &self.callee(make, func)?
            || *passed != PlaceId::new(self.tcx, arg.node.place()?)
            || self.mir.local_decls[local].is_user_variable()
            || self.names.contains_key(&local)
            || self.exposed.contains(&local)
            || local.index() <= self.mir.arg_count
        {
            return None;
        }
        let &[left, right] = self.definitions.get(&local)?.as_slice() else {
            return None;
        };
        let other = if make == left {
            right
        } else if make == right {
            left
        } else {
            return None;
        };
        let (alt_test, alternate) = self.branch(other)?;
        if alt_test != test || alternate == entry || !self.real_edge(test, alternate) {
            return None;
        }
        let call = self.after_alternative(make, local)?;
        if self.after_alternative(other, local)? != call {
            return None;
        }
        self.for_binding(call, local)?;
        Some((make, call))
    }

    // A long heading must never displace the original acquisition or
    // the receiver borrow. Include it when checking both styles.
    fn input_fits(p: &Proven) -> bool {
        let (full, brief) = templates::render(p);
        full.split_whitespace().count() <= 25 && brief.split_whitespace().count() <= 25
    }

    pub(super) fn expression_inputs(&self, proofs: &mut [Proven]) {
        if self.iterators.is_empty() {
            return;
        }
        for p in proofs {
            if let Some((make, call, bind)) = self.vector_input(p) {
                p.execution.iterator_vector = true;
                if !Self::input_fits(p) {
                    p.execution.iterator_vector = false;
                    continue;
                }
                p.evidence.push_str(&format!(
                    "; vec! result at {make:?} moved to for-loop IntoIterator at {call:?}, receiver at {bind:?}"
                ));
            } else if let Some((make, call)) = self.branch_input(p) {
                p.execution.iterator_branch = true;
                if !Self::input_fits(p) {
                    p.execution.iterator_branch = false;
                    continue;
                }
                p.evidence.push_str(&format!(
                    "; selected result at {make:?} moved into for-loop IntoIterator at {call:?}"
                ));
            }
        }
    }
}
