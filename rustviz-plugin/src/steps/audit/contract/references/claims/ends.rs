//! Check the sentence on each end after grouping, including ends
//! folded into an argument. Simultaneous ends all leave together.
use super::*;
use crate::steps::words::{Alternative, BorrowedPlace, NextValue, Remaining};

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
                    Action::Write { target, .. } if target.slot == s => Some(target.token),
                    _ => None,
                });
                varies |= *answer.get_or_insert(site) != site;
            }
        }
        let expected = match answer.context("no continuation at last use")? {
            _ if varies => NextValue::Varies,
            None => NextValue::None,
            Some(site) => {
                ensure!(word.sites.contains(&site), "missing link to assignment");
                NextValue::On(site.first)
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
        let mut detached = false;
        if let history::End::Entry { departed, .. } = &end.point {
            for name in departed {
                let Some(id) = name.receipt else {
                    detached = true;
                    continue;
                };
                detached |= !h
                    .issues(&h.shared.references[&id].origin)?
                    .iter()
                    .any(|head| h.paths[head].contains(&end.issue));
            }
        }
        let (owner, still) = match (&end.point, &word.claim) {
            (
                history::End::Entry { .. },
                Claim::Ends {
                    reset: false,
                    access,
                    owner,
                    still,
                },
            ) if detached => {
                ensure!(*access == kind, "wrong restriction on arrival");
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Lifetime { .. } | Holder::Parameter { .. },
                    ..
                }),
                Claim::Ends {
                    reset: false,
                    access,
                    owner,
                    still,
                },
            ) => {
                ensure!(*access == kind, "wrong lifetime restriction");
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Replaced { slot, .. },
                    after,
                }),
                Claim::Ends {
                    access,
                    owner,
                    still,
                    reset: true,
                },
            ) => {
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
                Claim::Away {
                    next,
                    access,
                    names,
                    here,
                    owner,
                    still,
                },
            ) => {
                self.successor(end, departed.iter().map(|r| r.slot), word, *next)?;
                ensure!(
                    !detached
                        && *access == kind
                        && *here
                            == departed
                                .iter()
                                .any(|d| self.reads_through[d.slot]
                                    > h.turns[*turn].fork.arms[h.turns[*turn].arm]
                                        .body
                                        .map_or(h.turns[*turn].fork.test.last, |b| b.first))
                                .then(|| qualifier(&h.turns[*turn]))
                        && names
                            .iter()
                            .eq(departed.iter().map(|r| &self.f.bindings[r.slot].label)),
                    "wrong departing references"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Named { slot, .. },
                    after,
                }),
                Claim::Release {
                    next,
                    last,
                    line,
                    here,
                    access,
                    owner,
                    still,
                },
            ) => {
                self.successor(end, std::iter::once(*slot), word, *next)?;
                ensure!(*line == h.events[*after].row, "wrong last use line");
                ensure!(
                    *last == self.f.bindings[*slot].label
                        && *access == kind
                        && *here
                            == h.turns
                                .iter()
                                .rev()
                                .find(|t| t.start <= *after
                                    && *after < t.end
                                    && self.reads_through[*slot] > *line)
                                .map(qualifier),
                    "wrong reference at last use"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Element { .. },
                    ..
                }),
                Claim::AfterCopy {
                    owner,
                    access,
                    still,
                },
            ) => {
                ensure!(*access == kind, "wrong loan at element copy");
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Argument { .. },
                    ..
                }),
                Claim::Returned { owner, still, .. },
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
                    possible: false
                }),
            "wrong continuing borrow at end"
        );
        Ok(())
    }
}
