//! One return supplies one value, even when several argument
//! lifetimes reach it. Link each of the selected positions.
use super::*;
use crate::steps::words::{BorrowDate, Continuation, Receipt, ResultForm};

// A call owns the signs on arrows into it. Prefer the last of
// those arrows. If the only named operand was passed through a
// nested call, the first separate end can still belong to this
// call. The inner sign always describes the inner result.
pub(super) fn unused(h: &History, to: &[Destination]) -> BTreeMap<Id, Fact> {
    let discarded = |i| h.shared.results.contains_key(&i) && matches!(to[i], Destination::Unused);
    let mut marks = BTreeMap::new();
    for (id, dest) in to.iter().enumerate() {
        if let Destination::Argument(call) = *dest {
            if discarded(call)
                && matches!(
                    h.events[id].action,
                    Read { .. } | Borrow { .. } | Build { .. }
                )
            {
                marks.insert(call, Fact::Event(id));
            }
        }
    }
    for (id, end) in h.shared.ends.iter().enumerate() {
        if let Some(Holder::Argument { operand, call }) = end.last().map(|u| u.by) {
            if discarded(call) && end.issue != operand {
                marks.entry(call).or_insert(Fact::Release(id));
            }
        }
    }
    marks
}

impl Book<'_> {
    fn receipt_of(&self, call: Id) -> (Receipt, Option<Site>) {
        match self.to[call] {
            Destination::Store(_, p) if !self.f.bindings[p.slot].ty.is_reference() => (
                Receipt::Element(self.body.columns[p.slot].label.clone()),
                Some(p.token),
            ),
            Destination::Store(_, p) => (
                Receipt::Binding(self.body.columns[p.slot].label.clone()),
                Some(p.token),
            ),
            Destination::Argument(i) => {
                let (name, site) = &self.body.calls[&i];
                (Receipt::Argument(name.clone()), Some(*site))
            }
            Destination::Field(build, _) => {
                let Build { ref shape, .. } = self.h.events[build].action else {
                    unreachable!()
                };
                (Receipt::Part, Some(shape.head))
            }
            Destination::Caller => (Receipt::Caller, None),
            Destination::Unused => (Receipt::Unused, None),
            _ => unreachable!("reference result destination"),
        }
    }

    fn result_inputs(&self, path: Site) -> (Vec<String>, Vec<Vec<String>>) {
        let ways = &self.plan.inputs[&path.start];
        let mut common = ways[0].clone();
        common.retain(|name| ways.iter().all(|owners| owners.contains(name)));
        let mut choices = Vec::new();
        for set in ways {
            let mut others = set.clone();
            others.retain(|name| !common.contains(name));
            others.sort();
            choices.push(others);
        }
        choices.sort();
        choices.dedup();
        if choices.len() == 1 {
            choices.clear();
        }
        (common, choices)
    }

    pub(super) fn result_word(&self, call: Id) -> Word {
        let Call {
            result,
            requires,
            path,
            slice_of,
            ..
        } = &self.h.events[call].action
        else {
            unreachable!()
        };
        let (to, target) = self.receipt_of(call);
        let (owners, alternatives) = self.result_inputs(*path);
        let claim = Claim::ReferenceResult {
            call: self.body.calls[&call].0.clone(),
            brackets: self.file.snippet(*path).starts_with('['),
            form: if result.is_mutable_reference() {
                ResultForm::Mutable
            } else if self.h.shared.slices.contains(&call) {
                ResultForm::Converted
            } else if let (Receipt::Binding(_), Some(slot)) = (&to, *slice_of) {
                let binding = &self.f.bindings[slot];
                if binding.ty.is_reference() {
                    ResultForm::Through(binding.label.clone())
                } else {
                    ResultForm::Into(binding.label.clone())
                }
            } else {
                ResultForm::Original
            },
            to,
            owners,
            alternatives,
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

    pub(super) fn sent(&self, issue: Id, source: Place, call: Id) -> Word {
        let (name, path) = &self.body.calls[&call];
        let mut links = vec![];
        let readers = self.readers(issue, call, &mut links);
        let release = &self.h.shared.ends[self.until[&issue]];
        let end = release.last();
        let result = self
            .h
            .shared
            .results
            .get(&call)
            .filter(|ks| ks.contains(&issue))
            .map(|_| {
                let (to, target) = self.receipt_of(call);
                links.extend(target);
                let until = if let Some(turn) = self.h.turns.iter().find(|t| {
                    call < t.start && (t.start, t.fork.test.end) <= release.at(&self.h.turns)
                }) {
                    links.push(turn.fork.test);
                    BorrowDate::AtChoice {
                        line: turn.fork.test.first,
                    }
                } else {
                    let after = end.expect("no intervening dispatch").after;
                    links.push(last_use(self.f, self.h, after));
                    BorrowDate::End(self.h.events[after].row)
                };
                Continuation {
                    slice_result: self.h.shared.slices.contains(&call),
                    to,
                    until,
                }
            });
        let Borrow { access, .. } = self.h.events[issue].action else {
            unreachable!()
        };
        let claim = Claim::CallBorrow {
            access,
            joined: false,
            as_slice: self.h.shared.slices.contains(&issue),
            separate_end: result.is_none()
                && !matches!(end,
                Some(history::LastUse{by:Holder::Argument{call:consumer,..},..}) if consumer==call)
                && !matches!(end, Some(history::LastUse{by:Holder::Replaced {last:history::Requirement::Use(k),..},..}) if matches!(self.h.events[k].action,history::Action::Complete{call:consumer} if consumer==call)),
            result,
            readers,
            weakened: access.kind == BorrowKind::Mutable && self.h.shared_input(call, issue),
            still: None,
            call: name.clone(),
            owner: self.body.columns[source.slot].label.clone(),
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
}
