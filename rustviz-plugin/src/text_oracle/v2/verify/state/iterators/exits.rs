//! A break dot and the closing dot can denote *one* MIR Drop.
//! Keep both placements, but make the common exit explicit.
use super::*;

impl Compiler<'_, '_> {
    fn iterator_drop(&self, p: &Proven) -> Option<(Local, Location, u32)> {
        let Fact::Drop {
            place,
            temporary: true,
            flag: false,
            decision: DropDecision::Direct,
            block,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        let TerminatorKind::Drop {
            place: slot,
            replace: false,
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let local = slot.as_local()?;
        (self.iterators.contains(&local)
            && !self.mir[at.block].is_cleanup
            && place.id == PlaceId::local(local))
        .then_some((local, at, *block))
    }

    pub(super) fn shared_iterator_exits(&self, proofs: &mut [Proven]) {
        if self.iterators.is_empty() {
            return;
        }
        let mut exits = BTreeMap::<_, Vec<_>>::new();
        for p in proofs.iter() {
            let Fact::Drop {
                exit: Some((b, i)),
                leg,
                ..
            } = p.fact()
            else {
                continue;
            };
            let Some(key) = self.iterator_drop(p) else {
                continue;
            };
            let from = Location {
                block: BasicBlock::from_u32(*b),
                statement_index: *i as usize,
            };
            let via = leg.map(|(b, i)| Location {
                block: BasicBlock::from_u32(b),
                statement_index: i as usize,
            });
            if from != key.1 && self.destruction_route(Some(from), via, key.1).is_some() {
                exits.entry(key).or_default().push(from);
            }
        }
        if exits.is_empty() {
            return;
        }
        let mut matched = BTreeMap::new();
        for p in proofs.iter_mut() {
            let Some((iter, drop, block)) = self.iterator_drop(p) else {
                continue;
            };
            if p.cue().is_some() || !matches!(p.fact(), Fact::Drop { exit: None, .. }) {
                continue;
            }
            let Some(early) = exits.get(&(iter, drop, block)) else {
                continue;
            };
            let Some((call, test, end, exit)) = self.iterator_alternatives(iter, drop, early)
            else {
                continue;
            };
            matched.insert((iter, drop, block), (exit, call));
            p.execution.shared_iterator_drop = true;
            p.evidence.push_str(&format!("; Iterator::next on {iter:?} at {call:?}: None {test:?} -> {end:?} and exit {exit:?} under Some both reach {drop:?}, elaborated bb{block}"));
        }
        // The destructor is also reached on None. To guard the dot
        // on the break itself, find the cut entering the departure,
        // then independently replay the pass up to the common drop.
        for p in proofs {
            if p.cue.is_some()
                || p.arm.is_some()
                || p.capture.is_some()
                || p.expansion.is_some()
                || p.contrast.is_some()
                || p.both.is_some()
            {
                continue;
            }
            let Fact::Drop {
                exit: Some((b, i)),
                leg: None,
                ..
            } = p.fact()
            else {
                continue;
            };
            let Some(key) = self.iterator_drop(p) else {
                continue;
            };
            let Some(&(from, call)) = matched.get(&key) else {
                continue;
            };
            if p.departure != Some(from)
                || from.block.as_u32() != *b
                || from.statement_index != *i as usize
            {
                continue;
            }
            if let Some(cue) = self.iterator_break_cue(p, from, call) {
                p.evidence.push_str(&format!(
                    "; checked pass of Iterator::next at {call:?} through exit {from:?} to {:?}",
                    key.1
                ));
                p.cue = Some(cue);
            }
        }
    }

    fn iterator_break_cue(&self, p: &Proven, from: Location, call: Location) -> Option<Cue> {
        let cuts = self.entering_cuts(from.block)?;
        let &[edge @ (split, leg)] = cuts.as_slice() else {
            return None;
        };
        let head @ (test, arrival) = self.branch(split)?;
        if self.checked_next(head, true)? != call || !self.setup_dominates(leg, from) {
            return None;
        }
        let label = self.single_cue(split, leg)?;
        templates::alternative(&label)?;
        self.check_pass(edge, from, head, true, Some(&label))?;
        let cue = Cue::PassExits {
            test,
            arrival,
            arms: vec![(format!("{split:?}"), format!("{leg:?}"), label)],
        };
        self.check_alternatives(p, &cue, edge, None)?;
        Some(cue)
    }

    fn iterator_alternatives(
        &self,
        iter: Local,
        drop: Location,
        early: &[Location],
    ) -> Option<(Location, Location, Location, Location)> {
        let [_] = self.definitions.get(&iter)?.as_slice() else {
            return None;
        };
        for (&test, legs) in &self.next {
            if !matches!(self.term(test), Some(TerminatorKind::SwitchInt { .. })) {
                continue;
            }
            let Some((end, call)) = legs.iter().find_map(|&leg| {
                self.checked_next((test, leg), false)
                    .map(|call| (leg, call))
            }) else {
                continue;
            };
            let TerminatorKind::Call { args, .. } = self.term(call)? else {
                continue;
            };
            let tmp = args.first()?.node.place()?.as_local()?;
            if transfer::iterator(self.mir, call, tmp) != Some(iter)
                || !self.forces_test(end.block, drop.block)
            {
                continue;
            }
            // The other exit must be in the item arm of this same
            // switch. An imaginary edge from None never selects Some.
            let &item = legs
                .iter()
                .find(|&&leg| self.checked_next((test, leg), true) == Some(call))?;
            if let Some(&from) = early
                .iter()
                .find(|&&from| item.dominates(from, self.mir.basic_blocks.dominators()))
            {
                return Some((call, test, end, from));
            }
        }
        None
    }
}
