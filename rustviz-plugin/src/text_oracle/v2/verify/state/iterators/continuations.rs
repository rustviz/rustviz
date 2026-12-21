//! A completed loop can dominate later statements without choosing
//! between them. Retain the full route in the certificate. Only elide
//! the completed test after proving that no other normal exit competes.
use super::*;

type Edge = (Location, Location);

impl Compiler<'_, '_> {
    // A return, break or inner cycle can bypass the test. A real
    // backedge alone would not rule out any of those alternatives.
    fn only_loop_exit(&self, (test, exit): Edge) -> Option<()> {
        if !self.real_edge(test, exit) || self.invalid_choice(exit) || !self.beyond_loop(test, exit)
        {
            return None;
        }
        let mut repeats = false;
        for &leg in self.next.get(&test)? {
            if leg == exit || !self.real_edge(test, leg) || self.invalid_choice(leg) {
                continue;
            }
            if !self.forces_test(leg.block, test.block) {
                return None;
            }
            repeats = true;
        }
        repeats.then_some(())
    }

    // A later independent match has its own test and both possible
    // outcomes. Neither is an outcome of the iterator's final next().
    // Keep a second loop's own history, including repeated tests.
    fn match_after_iterator(&self, p: &Proven, last: Edge) -> Option<Edge> {
        let Cue::All(terms) = p.cue()? else {
            return None;
        };
        let (_, _, first) = terms.first()?;
        let (_, _, second) = terms.last()?;
        let Cue::Enum {
            choice: Choice::Next(_),
            source: item,
            ..
        } = first
        else {
            return None;
        };
        let Cue::Enum {
            choice: Choice::Variant(_),
            source: tested,
            ..
        } = second
        else {
            return None;
        };
        if item.local == tested.local || p.execution.pass_heading.is_some() {
            return None;
        }
        let prior = self.prerequisites(last.0)?;
        let (&head, rest) = prior.split_first()?;
        // A named Boolean guard can select whether the later match
        // is reached. Keep both selections in their original order.
        if !rest.is_empty() && !matches!(terms.as_slice(), [_, (_, _, Cue::Boolean { .. }), _]) {
            return None;
        }
        self.checked_next(head, false)?;
        let route = self.full_cue(&prior, last, self.cue(last.0, last.1)?)?;
        if &route != p.cue()? {
            return None;
        }
        self.only_loop_exit(head)?;
        let mut after = head.1;
        for &(split, arm) in rest.iter().chain([&last]) {
            if !self.forces_test(after.block, split.block)
                || !self
                    .next
                    .get(&split)?
                    .iter()
                    .all(|&leg| !self.real_edge(split, leg) || self.beyond_loop(split, leg))
            {
                return None;
            }
            after = arm;
        }
        self.selected_operation(p, last)?;
        Some(head)
    }

    // The while-let classification has already tied the discriminant
    // to the HIR loop. A new local initialized from a constant on its
    // sole exit cannot carry the scrutinee or the iteration's item.
    // Check its later copies against the very same definition.
    fn fresh_after_while(&self, p: &Proven, edge: Edge) -> Option<Location> {
        let place = match p.fact() {
            Fact::Store { dest, .. } => &dest.id,
            Fact::Copy { source, .. } => &source.id,
            _ => return None,
        };
        if !place.projection.is_empty() || !self.mir.local_decls[place.local].is_user_variable() {
            return None;
        }
        let at = self.selected_operation(p, edge)?;
        let definitions = self.definitions.get(&place.local)?;
        let dom = self.mir.basic_blocks.dominators();
        let init = match p.fact() {
            // In particular, a counter can be updated in a subsequent
            // loop. Those writes do not precede its initialization.
            Fact::Store { .. } if definitions.iter().all(|&d| d == at || at.dominates(d, dom)) => {
                at
            }
            Fact::Copy { .. } => {
                let &[only] = definitions.as_slice() else {
                    return None;
                };
                only
            }
            _ => return None,
        };
        let (dst, Rvalue::Use(Operand::Constant(_))) = self.assignment(init)? else {
            return None;
        };
        if dst.as_local()? != place.local
            || !self.setup_dominates(edge.1, init)
            || !(init == at || init.dominates(at, dom))
            || !self.forces_test(edge.1.block, at.block)
        {
            return None;
        }
        self.only_loop_exit(edge)?;
        Some(init)
    }

    pub(super) fn completed_loops(&self, proofs: &mut [Proven]) {
        for p in proofs {
            let Some(edge) = p.arm() else { continue };
            if p.execution.continuation
                || p.contrast.is_some()
                || p.both.is_some()
                || p.approach.is_some()
                || p.departure.is_some()
            {
                continue;
            }
            if p.execution.while_exit {
                if let Some(init) = self.fresh_after_while(p, edge) {
                    p.execution.continuation = true;
                    p.evidence.push_str(&format!(
                        "; sole while exit {edge:?} reaches fresh initialization {init:?}"
                    ));
                }
            } else if let Some(head) = self.match_after_iterator(p, edge) {
                p.execution.exhaustion_only = true;
                p.evidence.push_str(&format!(
                    "; sole iterator exit {head:?} leads to separate selection {edge:?}"
                ));
            }
        }
    }
}
