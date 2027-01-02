//! One return supplies one value, even when several argument
//! lifetimes reach it. Link each of the selected positions.
use super::*;
use crate::steps::words::{BorrowDate, Continuation, Receipt, ResultForm};

// Use the owners on the visits reaching this particular question.
// Keep one set per way until the common names have been removed.
pub(in crate::steps::page) fn result_inputs(
    ways: &[Vec<String>],
) -> (Vec<String>, Vec<Vec<String>>) {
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
            Destination::Argument(i) | Destination::ChosenArgument(i) => {
                let (name, site) = &self.body.calls[&i];
                (Receipt::Argument(name.clone()), Some(*site))
            }
            Destination::Caller => (Receipt::Caller, None),
            Destination::Unused => (Receipt::Unused, None),
            _ => unreachable!("reference result destination"),
        }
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
        let (owners, alternatives) = result_inputs(&self.view.names().inputs[&path.start]);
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
        self.reader_links(issue, call, &mut links);
        let readers = self.view.readers(issue);
        let release = self
            .view
            .until()
            .get(&issue)
            .map(|&i| &self.h.shared.ends[i]);
        let end = release.and_then(|e| e.last());
        let result = self
            .h
            .shared
            .results
            .get(&call)
            .filter(|ks| ks.contains(&issue))
            .map(|_| {
                let (to, target) = self.receipt_of(call);
                links.extend(target);
                let until = if self.h.shared.returned == Some(issue) {
                    BorrowDate::Return
                } else if let Some(turn) = self.h.turns.iter().find(|t| {
                    call < t.start
                        && (t.start, t.fork.test.end)
                            <= release.expect("local loan").at(&self.h.turns)
                }) {
                    links.push(turn.fork.test);
                    BorrowDate::AtChoice {
                        line: turn.fork.test.first,
                    }
                } else {
                    let use_at = end.expect("no intervening dispatch");
                    let after = use_at.after;
                    let last = demand(self.f, self.h, after);
                    links.push(last.site);
                    // An indexed copy already links the entire subscript,
                    // including its closing bracket, at the issuing call.
                    links.extend(last.finish(self.file).filter(|s| s.end != path.end));
                    let date = last.end;
                    if matches!(use_at.by, Holder::Replaced { .. }) {
                        BorrowDate::Reassigned { assignment: date }
                    } else {
                        BorrowDate::End(date)
                    }
                };
                Continuation {
                    slice_result: self.h.shared.slices.contains(&call),
                    to,
                    until,
                }
            });
        let field = self.h.events[issue]
            .action
            .selection()
            .map(|_| self.operand_name(issue, source.slot));
        let access = match self.h.events[issue].action {
            Borrow { access, .. } => access.named(field.is_some()),
            Read {
                mode: Mode::Share,
                field: Some(_),
                ..
            } => history::Access::SHARED,
            _ => unreachable!(),
        };
        let claim = Claim::CallBorrow {
            field,
            argument: self.view.number(issue),
            access,
            joined: false,
            as_slice: self.h.shared.slices.contains(&issue),
            result,
            readers,
            closes: end.is_some_and(|u| matches!(u.by, Holder::Storage { .. })),
            weakened: self.h.shared.weakens(issue),
            still: None,
            call: name.clone(),
            owner: self.body.columns[source.slot].label.clone(),
        };
        links.into_iter().fold(
            self.link_field(issue, Word::new(Fact::Event(issue), claim, source.token))
                .also(*path),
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
