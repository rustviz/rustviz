//! Check the sentence on each end after grouping, including ends
//! folded into an argument. Simultaneous ends all leave together.
use super::*;
use crate::steps::words::{Alternative, BorrowedPlace, Coverage, NextValue, Remaining};

impl Application<'_> {
    fn remaining(&self, end: &history::LoanEnd, slot: Slot) -> Result<Option<BorrowedPlace>> {
        let at = completion(self.h, end);
        let mut remaining = None;
        // Membership in an interval is independent of display order.
        // A loan passed back to the caller has no local end.
        for (&issue, loan) in &self.h.shared.loans {
            if loan.owner != slot
                || (issue, usize::MAX) > at
                || self.finish.get(&issue).is_some_and(|t| *t <= at)
            {
                continue;
            }
            let Action::Borrow { access, .. } = self.h.events[issue].action else {
                bail!("no borrow behind continuing restriction")
            };
            let place = if access.through {
                BorrowedPlace::Referent
            } else {
                BorrowedPlace::Binding
            };
            ensure!(
                *remaining.get_or_insert(place) == place,
                "different remaining places"
            );
        }
        Ok(remaining)
    }

    // A last use on this walk can precede a different assignment on
    // another continuation. Check the printed promise against writes
    // themselves, including a continuation with no later assignment.
    fn successor(
        &self,
        end: &history::LoanEnd,
        slots: impl Iterator<Item = Slot> + Clone,
        word: &Sentence,
        next: NextValue,
    ) -> Result<()> {
        let point = completion(self.h, end);
        let cut = point.0 + usize::from(matches!(end.point, history::End::Use(_)));
        let mut answer = None;
        let mut varies = false;
        for peer in self.peers {
            let same = self
                .h
                .turns
                .iter()
                .take_while(|turn| (turn.start, turn.fork.test.end) <= point)
                .enumerate()
                .all(|(n, turn)| {
                    peer.turns
                        .get(n)
                        .is_some_and(|t| t.fork.test == turn.fork.test && t.arm == turn.arm)
                });
            if !same {
                continue;
            }
            let later = peer.events.get(cut..).context("no shared prefix")?;
            for s in slots.clone() {
                let site = later.iter().find_map(|e| match e.action {
                    Action::Write { target, rhs, .. } if target.slot == s => {
                        Some((target.token, rhs.last))
                    }
                    _ => None,
                });
                varies |= *answer.get_or_insert(site) != site;
            }
        }
        let expected = match answer.context("no continuation at last use")? {
            _ if varies => NextValue::Varies,
            None => NextValue::None,
            Some((site, date)) => {
                ensure!(word.sites.contains(&site), "missing link to assignment");
                NextValue::On(date)
            }
        };
        ensure!(next == expected, "wrong next assignment");
        Ok(())
    }

    pub(super) fn ending(&self, i: usize, word: &Sentence) -> Result<()> {
        let h = self.h;
        let end = h.shared.ends.get(i).context("no such end")?;
        let Action::Borrow {
            source,
            access: kind,
            ..
        } = h.events[end.issue].action
        else {
            bail!("no borrow behind end")
        };
        let label = &self.columns[source.slot].label;
        let qualifier = |t: &history::Turn| {
            if matches!(t.fork.arms[t.arm].label, history::Label::Case { .. }) {
                Alternative::Arm
            } else {
                Alternative::Branch
            }
        };
        // A qualifier needs a competing arm with a later read
        // of one of the same names on an actual visit.
        let elsewhere = |turn: &history::Turn, slot: Slot, line: usize| {
            self.peers
                .iter()
                .zip(self.reads_through)
                .any(|(peer, reads)| {
                    reads[slot] > line
                        && peer
                            .turns
                            .iter()
                            .any(|t| t.fork.extent == turn.fork.extent && t.arm != turn.arm)
                })
        };
        let mut detached = false;
        if let history::End::Entry { departed, .. } = &end.point {
            for name in departed {
                let Some(id) = name.receipt else {
                    detached = true;
                    continue;
                };
                detached |= !h.carries(id, end.issue)?;
            }
        }
        if let Claim::Release { arguments, .. } = &word.claim {
            ensure!(
                *arguments == Contract::call_inputs(self.f, h, end),
                "wrong carrying arguments"
            );
        }
        let (owner, still) = match (&end.point, &word.claim) {
            (
                history::End::Use(history::LastUse {
                    by: Holder::Parameter { slot },
                    after,
                }),
                Claim::Release {
                    why: EndCause::Lifetime,
                    access,
                    owner,
                    still,
                    ..
                },
            ) => {
                ensure!(
                    *access == kind
                        && kind.through
                        && *slot == source.slot
                        && *slot < self.f.parameters
                        && matches!(h.events[*after].action, Action::Retire {slot: s} if s==*slot),
                    "wrong lifetime restriction"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Replaced { slot, .. },
                    after,
                }),
                Claim::Release {
                    why: EndCause::Reassigned(by),
                    access,
                    owner,
                    still,
                    issued,
                    ..
                },
            ) => {
                // Only a direct recipient before this assignment
                // can be named in the historical explanation.
                let recipient = h.events[..*after].iter().find_map(|e| match e.action {
                    Action::Write {
                        target,
                        input: Input::From(k),
                        ..
                    } if k == end.issue && target.slot != source.slot => Some(target),
                    _ => None,
                });
                match recipient {
                    Some(t) => ensure!(
                        by.as_ref() == Some(&self.f.bindings[t.slot].label)
                            && word.sites.contains(&t.token)
                            && issued.is_empty(),
                        "wrong former recipient"
                    ),
                    None => ensure!(
                        by.is_none() && issued == &[source.token.first],
                        "wrong replaced issue"
                    ),
                }
                ensure!(
                    *access == kind
                        && kind.through
                        && *slot == source.slot
                        && matches!(h.events[*after].action,Action::Write{target,..} if target.slot==*slot),
                    "wrong pointer at reassignment"
                );
                (owner, still)
            }
            (
                history::End::Entry { departed, turn },
                Claim::Release {
                    why:
                        EndCause::Last {
                            next,
                            names,
                            here,
                            line: None,
                        },
                    access,
                    owner,
                    still,
                    ..
                },
            ) => {
                self.successor(end, departed.iter().map(|r| r.slot), word, *next)?;
                ensure!(
                    detached == !self.transfers.contains_key(&(h.events.len() + i))
                        && *access == kind
                        && *here == {
                            // A read in a sibling of an enclosing arm can
                            // also be later than this inner entrance.
                            let entering = &h.turns[*turn];
                            let line = entering.fork.arms[entering.arm]
                                .body
                                .map_or(entering.fork.test.last, |b| b.first);
                            h.turns[..=*turn]
                                .iter()
                                .rev()
                                .find(|t| {
                                    (t.fork.extent == entering.fork.extent
                                        || t.fork.arms[t.arm].body.is_some_and(|b| {
                                            b.start <= entering.fork.extent.start
                                                && entering.fork.extent.end <= b.end
                                        }))
                                        && departed.iter().any(|d| elsewhere(t, d.slot, line))
                                })
                                .map(qualifier)
                        }
                        && names
                            .iter()
                            .eq(departed.iter().map(|r| &self.f.bindings[r.slot].label)),
                    "wrong departing references"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by:
                        Holder::Lifetime {
                            argument: Some((arg, call)),
                            ..
                        },
                    after,
                }),
                Claim::Release {
                    why: EndCause::Call(name),
                    access,
                    owner,
                    still,
                    ..
                },
            ) => {
                ensure!(
                    *access == kind
                        && matches!(h.events[*after].action, Action::Complete { call: k } if k == *call)
                        && *name == self.name(*call)?
                        && matches!(&h.events[*call].action, Action::Call { args, .. }
                            if args.iter().any(|a| *a.address(h.events) == Input::From(*arg)))
                        && !h
                            .held
                            .get(&(*call, end.issue))
                            .is_some_and(|saved| saved.iter().any(|(k, _)| k == arg))
                        && !self.transfers.contains_key(&(h.events.len() + i)),
                    "wrong lifetime at call"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by:
                        Holder::Named { slot, .. }
                        | Holder::Lifetime {
                            slot,
                            argument: None,
                            ..
                        },
                    after,
                }),
                Claim::Release {
                    why:
                        EndCause::Last {
                            next,
                            names,
                            line: Some(line),
                            here,
                        },
                    access,
                    owner,
                    still,
                    ..
                },
            ) => {
                self.successor(end, std::iter::once(*slot), word, *next)?;
                ensure!(*line == h.events[*after].row, "wrong last use line");
                ensure!(
                    names.as_slice() == std::slice::from_ref(&self.f.bindings[*slot].label)
                        && self.transfers.contains_key(&(h.events.len() + i))
                            == matches!(
                                end.point,
                                history::End::Use(history::LastUse {
                                    by: Holder::Named { .. },
                                    ..
                                })
                            )
                        && *access == kind
                        && *here
                            == h.turns
                                .iter()
                                .rev()
                                .find(|t| t.start <= *after
                                    && *after < t.end
                                    && elsewhere(t, *slot, *line))
                                .map(qualifier),
                    "wrong reference at last use"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Contribution { build, .. },
                    after,
                }),
                Claim::Release {
                    why: EndCause::Assembly(number),
                    access,
                    owner,
                    still,
                    ..
                },
            ) => {
                ensure!(
                    build == after
                        && *access == kind
                        && self.builds.get(build).is_some_and(|d| d.number == *number),
                    "wrong assembly at release"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Tested { call },
                    after,
                }),
                Claim::Release {
                    why: EndCause::Lifetime,
                    owner,
                    access,
                    still,
                    ..
                },
            ) => {
                ensure!(
                    *access == kind
                        && matches!(h.events[*after].action,Action::InspectResult{call:k} if k==*call),
                    "wrong loan at tag read"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Element { call },
                    after,
                }),
                Claim::Release {
                    why,
                    owner,
                    access,
                    still,
                    ..
                },
            ) => {
                let reading = matches!(
                    h.events[*after].action,
                    Action::Compute {
                        result: Kind::Shared(_),
                        ..
                    }
                );
                ensure!(
                    *access == kind
                        && *after == *call + 1
                        && matches!(
                            (reading, why),
                            (true, EndCause::AfterReading) | (false, EndCause::AfterCopy)
                        ),
                    "wrong loan at element copy"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Argument { .. },
                    ..
                }),
                Claim::Release { owner, still, .. },
            ) => {
                self.release(i, &word.claim)?;
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Argument { call, operand },
                    after,
                }),
                Claim::CallBorrow {
                    owner,
                    still,
                    joined: true,
                    ..
                },
            ) => {
                ensure!(
                    matches!(word.fact,Fact::Direct(k,_) if k==end.issue && k==*operand)
                        && h.shared.arguments[operand].call == *call
                        && matches!(h.events[*after].action, Action::Complete {call:k} if k==*call),
                    "wrong end joined with argument"
                );
                (owner, still)
            }
            _ => bail!("wrong reason for end"),
        };
        ensure!(owner == label, "wrong owner at end");
        ensure!(
            *still
                == self.remaining(end, source.slot)?.map(|place| Remaining {
                    place,
                    coverage: Coverage::LOCAL,
                }),
            "wrong continuing borrow at end"
        );
        Ok(())
    }
}
