//! Check the sentence on each end after grouping, including ends
//! folded into an argument. Simultaneous ends all leave together.
use super::*;
use crate::steps::words::BorrowedPlace;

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
        let (owner, still) = match (&end.point, &word.claim) {
            (
                history::End::Entry { departed, .. },
                Claim::Away {
                    access,
                    names,
                    owner,
                    still,
                },
            ) => {
                ensure!(
                    *access == kind
                        && names
                            .iter()
                            .eq(departed.iter().map(|r| &self.f.bindings[r.slot].label)),
                    "wrong departing references"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Named { slot, receipt },
                    after,
                }),
                Claim::Release {
                    last,
                    date,
                    on_way,
                    access,
                    owner,
                    still,
                },
            ) => {
                ensure!(
                    *date == h.release_date(*receipt, *after)?,
                    "wrong last use line"
                );
                ensure!(
                    *last == self.f.bindings[*slot].label
                        && *access == kind
                        && *on_way == (self.reads_through[*slot] > h.events[*after].row),
                    "wrong reference at last use"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Contribution { build, .. },
                    after,
                }),
                Claim::AssemblyEnd {
                    number,
                    access,
                    owner,
                    still,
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
                    by: Holder::Element { .. },
                    ..
                }),
                Claim::AfterCopy { owner, still },
            ) => (owner, still),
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
            *still == self.remaining(end, source.slot)?,
            "wrong continuing borrow at end"
        );
        Ok(())
    }
}
