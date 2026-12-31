//! One return supplies one value, even when several argument
//! lifetimes reach it. Link each of the selected positions.
use super::*;
use crate::steps::words::{Continuation, Receipt, ResultForm};

impl Book<'_> {
    fn receipt_of(&self, call: Id) -> (Receipt, Option<Site>) {
        match self.to[call] {
            Destination::Store(_, p) => (
                Receipt::Binding(self.body.columns[p.slot].label.clone()),
                Some(p.token),
            ),
            Destination::Argument(i) => {
                let (name, site) = &self.body.calls[&i];
                (Receipt::Argument(name.clone()), Some(*site))
            }
            Destination::Caller => (Receipt::Caller, None),
            Destination::Unused => (Receipt::Unused, None),
            _ => unreachable!("reference result destination"),
        }
    }

    pub(super) fn result_owners(&self, call: Id) -> Vec<String> {
        let mut owners = vec![];
        for k in &self.h.shared.results[&call] {
            let owner = self.h.shared.loans[k].owner;
            let label = &self.f.bindings[owner].label;
            if !owners.contains(label) {
                owners.push(label.clone());
            }
        }
        owners
    }

    pub(super) fn result_word(&self, call: Id) -> Word {
        let Call {
            requires,
            path,
            slice_of,
            ..
        } = &self.h.events[call].action
        else {
            unreachable!()
        };
        let (to, target) = self.receipt_of(call);
        let claim = Claim::ReferenceResult {
            call: self.body.calls[&call].0.clone(),
            form: if self.h.shared.slices.contains(&call) {
                ResultForm::Converted
            } else if let (Receipt::Binding(_), Some(slot)) = (&to, *slice_of) {
                ResultForm::Into(self.f.bindings[slot].label.clone())
            } else {
                ResultForm::Original
            },
            to,
            owners: self.result_owners(call),
        };
        let mut word = Word::new(Fact::Event(call), claim, *path);
        if let Some(token) = target {
            word = word.also(token);
        }
        for r in requires {
            word = word.also(r.site);
        }
        word
    }

    pub(super) fn sent(&self, lines: &Lines, issue: Id, source: Place, call: Id) -> Word {
        let (name, path) = &self.body.calls[&call];
        let mut links = vec![];
        let result = self
            .h
            .shared
            .results
            .get(&call)
            .filter(|ks| ks.contains(&issue))
            .map(|_| {
                let (to, target) = self.receipt_of(call);
                let end = self.until[&issue];
                links.extend(target);
                links.push(last_use(self.f, self.h, end));
                Continuation {
                    slice_result: self.h.shared.slices.contains(&call),
                    to,
                    until: lines.number(self.h.events[end].row),
                    joined: false,
                }
            });
        let claim = Claim::CallBorrow {
            as_slice: self.h.shared.slices.contains(&issue),
            result,
            still: false,
            call: name.clone(),
            owner: self.f.bindings[source.slot].label.clone(),
        };
        links.into_iter().fold(
            Word::new(Fact::Event(issue), claim, source.token).also(*path),
            Word::also,
        )
    }

    pub(super) fn unused_result(&self, call: Id, issue: Id) -> bool {
        matches!(self.to[call], Destination::Unused)
            && self
                .h
                .shared
                .results
                .get(&call)
                .is_some_and(|loans| loans.contains(&issue))
    }

    // A later slot can be a copy of the result, and only some of the
    // original arguments need have anything to do with this owner.
    pub(super) fn via(&self, origin: Origin, links: &mut Vec<Site>) -> Option<String> {
        let Origin::Result(call) = origin else {
            return None;
        };
        let (name, site) = &self.body.calls[&call];
        links.push(*site);
        Some(name.clone())
    }

    pub(super) fn conflict(&self, origin: Origin, loss: Loss) -> Id {
        let slot = match loss {
            Loss::Close(s) => s,
            Loss::Move(i) | Loss::Replace(i) => match self.h.events[i].action {
                Read { source, .. } => source.slot,
                Write { target, .. } => target.slot,
                Drop {
                    cause: Cause::Replace(s),
                    ..
                } => s,
                _ => unreachable!(),
            },
        };
        let s = &self.h.shared;
        *origin
            .issues(&s.results)
            .iter()
            .find(|k| s.loans[k].owner == slot)
            .expect("cause of a lost reference")
    }
}
