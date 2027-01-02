//! Interpret the private routes on the occupant actually at
//! the labelled Drop. Walk back through the observed instructions
//! and their operands. Never consult the source plan.
use super::*;
impl Machine<'_, '_> {
    fn applicable(&self, mut receipt: Id, mut end: Id, n: usize) -> Check<bool> {
        loop {
            if receipt >= end {
                return Err(Error::RuntimeDrop);
            }
            for k in (receipt + 1..end).rev() {
                match &self.events[k].action {
                    Read {
                        mode: Mode::Discriminant,
                        receipt: r,
                        ..
                    } if *r == receipt => {
                        let t = self
                            .turns
                            .iter()
                            .find(|t| t.input == Input::From(k))
                            .ok_or(Error::Choices)?;
                        let mut matched = None;
                        let mut fallback = None;
                        for (j, arm) in t.fork.arms.iter().enumerate() {
                            for (k, selector) in arm.selectors().enumerate() {
                                let pair = (j, k);
                                match selector {
                                    Selector::Variant(m) if m == n => {
                                        if matched.replace(pair).is_some() {
                                            return Err(Error::Choices);
                                        }
                                    }
                                    Selector::Rest => {
                                        if fallback.replace(pair).is_some() {
                                            return Err(Error::Choices);
                                        }
                                    }
                                    Selector::Variant(_) => (),
                                    _ => return Err(Error::Choices),
                                }
                            }
                        }
                        let chosen = t.trial.as_ref().and_then(|p| p.member).unwrap_or(0);
                        return Ok(matched.or(fallback).ok_or(Error::Choices)? == (t.arm, chosen));
                    }
                    Borrow {
                        receipt: r,
                        field: None,
                        access,
                        ..
                    } if *r == receipt && access.kind != BorrowKind::Shared => return Ok(true),
                    _ => (),
                }
            }
            let Write {
                input: Input::From(mut input),
                ..
            } = self.events[receipt].action
            else {
                return Ok(true);
            };
            loop {
                if input >= receipt {
                    return Err(Error::Order);
                }
                match &self.events[input].action {
                    Build {
                        shape:
                            Shape {
                                constructor: Constructor::Variant { index, .. },
                                ..
                            },
                        ..
                    } => return Ok(*index == n),
                    Read {
                        field: None,
                        receipt: k,
                        ..
                    } => {
                        end = input;
                        receipt = *k;
                        break;
                    }
                    Save {
                        input: Input::From(k),
                        ..
                    } if *k < input => input = *k,
                    _ => return Ok(true),
                }
            }
        }
    }

    pub(super) fn variants(&self, slot: Slot, receipt: Id, routes: &Table) -> Check<Ladder> {
        let tree = self.outline.vars[slot].owned();
        if self.outline.vars[slot].kind.destructor()
            || !tree.sum()
            || tree.iter().filter(|m| m.transfer.is_none()).count() != routes.len()
        {
            return Err(Error::Elaboration("private alternatives"));
        }
        let mut payments = Ladder::default();
        for (n, trail) in routes.iter().enumerate() {
            if !self.applicable(receipt, self.events.len(), n)? {
                continue;
            }
            let payment = if let Some(paths) = trail {
                let mut charged = vec![];
                for path in paths {
                    let i = tree.index_of(path).ok_or(Error::RuntimeDrop)?;
                    if path.first() != Some(&n) || !tree[i].drops() {
                        return Err(Error::Elaboration("wrong downcast"));
                    }
                    let first = charged.len();
                    for j in tree.subtree(Some(i)) {
                        if tree.unit(None, j) {
                            if self.children[slot][j] != Some(receipt)
                                || charged.last().is_some_and(|&k| k >= j)
                            {
                                return Err(Error::Elaboration("unavailable or unordered field"));
                            }
                            charged.push(j)
                        }
                    }
                    if first == charged.len() {
                        return Err(Error::RuntimeDrop);
                    }
                }
                Payment::Fields(charged)
            } else {
                if self.children[slot].iter().any(Option::is_none) {
                    return Err(Error::Elaboration("incomplete fallback"));
                }
                Payment::Whole
            };
            payments.0.insert(n, payment);
        }
        if payments.0.is_empty() {
            return Err(Error::Choices);
        }
        Ok(payments)
    }
}
