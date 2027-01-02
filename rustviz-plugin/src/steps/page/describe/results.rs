//! One return supplies one value, even when several argument
//! lifetimes reach it. Link each of the selected positions.
use super::*;
use crate::steps::words::{BorrowDate, Continuation, Receipt, ResultForm, ResultUse};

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
        if self.copies_element(call) {
            return self.element_receipt(call);
        }
        self.destination_receipt(call)
    }

    pub(super) fn destination_receipt(&self, call: Id) -> (Receipt, Option<Site>) {
        match self.to[call] {
            Destination::Store(_, p) => (
                Receipt::Binding(self.body.columns[p.slot].label.clone()),
                Some(p.token),
            ),
            Destination::Argument(i) | Destination::ChosenArgument(i) => {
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
        let (owners, alternatives) = result_inputs(&self.view.names().inputs[&path.bounds()]);
        let claim = Claim::ReferenceResult {
            call: self.body.calls[&call].0.clone(),
            brackets: self.file.snippet(*path).starts_with('['),
            form: if self.h.shared.weakens(call) {
                ResultForm::SharedReborrow
            } else if result.is_mutable_reference() {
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
                let until = if self.h.shared.returned.contains(&issue) {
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
                    delivery: if self.h.shared.slices.contains(&call) {
                        ResultUse::Slice
                    } else if self.h.shared.weakens(call) {
                        ResultUse::SharedReborrow
                    } else {
                        ResultUse::Direct
                    },
                    to,
                    until,
                }
            });
        let Borrow { access, .. } = self.h.events[issue].action else {
            unreachable!()
        };
        self.reader_links(issue, call, &mut links);
        let claim = Claim::CallBorrow {
            argument: self.view.borrow_input(issue),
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
