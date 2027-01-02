//! Check the sentence on each end after grouping, including ends
//! folded into an argument. Simultaneous ends all leave together.
use super::*;
use crate::steps::words::{BorrowedPlace, Coverage, NextValue, Remaining};

impl Application<'_> {
    fn remaining(&self, end: &history::LoanEnd, slot: Slot) -> Result<Option<Remaining>> {
        let at = completion(self.h, end);
        let mut remaining = BTreeMap::new();
        // Membership in an interval is independent of display order.
        // A loan passed back to the caller has no local end.
        for (&issue, loan) in &self.h.shared.loans {
            if loan.owner != slot
                || (issue, usize::MAX) > at
                || self.finish.get(&issue).is_some_and(|t| *t <= at)
            {
                continue;
            }
            // Activation excludes every overlapping loan. A sibling
            // can still be owed when the method has returned.
            if matches!(self.h.events[end.issue].action, Action::Borrow { access, .. } if access.kind == history::BorrowKind::Reserved)
            {
                let fields = &self.f.bindings[slot].members;
                let a = self.h.shared.loans[&end.issue].field;
                ensure!(
                    matches!((a,loan.field),(Some(i),Some(j))
                    if !fields[i].path.starts_with(&fields[j].path) && !fields[j].path.starts_with(&fields[i].path)),
                    "overlapping loan through activation"
                );
            }
            let Action::Borrow { access, .. } = self.h.events[issue].action else {
                bail!("no borrow behind continuing restriction")
            };
            remaining
                .entry((loan.place(), access.through))
                .or_insert(issue);
        }
        let mut claims = Vec::new();
        for ((subject, through), id) in remaining {
            let place = match (
                self.h.shared.loans[&end.issue].field,
                subject.field,
                through,
            ) {
                (None, None, true) => BorrowedPlace::Referent,
                (None, None, false) => BorrowedPlace::Binding,
                _ => BorrowedPlace::Named(self.h.borrowed_label(self.f, id)?),
            };
            claims.push((place, Coverage::LOCAL));
        }
        Ok((!claims.is_empty()).then_some(Remaining(claims)))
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

    // Which alternative makes this claim local? A last use is an
    // event. At entry the arm may contain no event, and another
    // choice may even share the same event index. Use the enclosing
    // source bodies in that case, including the selected arm itself.
    fn alternative(
        &self,
        point: &history::End,
        line: usize,
        slots: impl Iterator<Item = Slot> + Clone,
    ) -> Option<Alternative> {
        let turns = &self.h.turns;
        for (i, t) in turns.iter().enumerate().rev() {
            let arm = &t.fork.arms[t.arm];
            let inside = match point {
                history::End::Use(u) => (t.start..t.end).contains(&u.after),
                history::End::Entry { turn, .. } => {
                    let inner = turns[*turn].fork.extent;
                    i == *turn
                        || arm
                            .body
                            .is_some_and(|b| b.start <= inner.start && inner.end <= b.end)
                }
            };
            if !inside {
                continue;
            }
            let competes = self
                .peers
                .iter()
                .zip(self.reads_through)
                .any(|(peer, reads)| {
                    slots.clone().any(|s| reads[s] > line)
                        && peer
                            .turns
                            .iter()
                            .any(|p| p.fork.extent == t.fork.extent && p.arm != t.arm)
                });
            if competes {
                return Some(match arm.label {
                    history::Label::Case { .. } => Alternative::Arm,
                    _ => Alternative::Branch,
                });
            }
        }
        None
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
        let field = h.events[end.issue].action.selection().map(|(_, s)| s);
        let kind = kind.named(field.is_some());
        let label = &crate::steps::audit::selected_name(&self.columns[source.slot].label, field);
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
        if let Claim::Release { arguments, .. } = &word.claim {
            ensure!(
                *arguments == Contract::call_inputs(self.f, h, end),
                "wrong carrying arguments"
            );
        }
        let address = |s: Slot| self.f.test_address(s);
        let (owner, still) = match (&end.point, &word.claim) {
            (
                point,
                Claim::Release {
                    why: EndCause::Test,
                    owner,
                    still,
                    access,
                    ..
                },
            ) => {
                let correct = match point {
                    history::End::Entry { departed, .. } => {
                        !departed.is_empty() && departed.iter().all(|r| address(r.slot))
                    }
                    history::End::Use(l) => {
                        matches!(l.by,Holder::Named{slot,..}|Holder::Lifetime{slot,argument:None,..} if address(slot))
                    }
                };
                ensure!(
                    correct
                        && *access == kind
                        && !self.transfers.contains_key(&(h.events.len() + i)),
                    "wrong end of test borrow"
                );
                (owner, still)
            }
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
                if let Some(p) = recipient {
                    ensure!(word.sites.contains(&p.token), "missing former receipt")
                }
                match recipient.filter(|t| !self.f.test_address(t.slot)) {
                    Some(t) => ensure!(
                        by.as_ref() == Some(&self.f.bindings[t.slot].label)
                            && word.sites.contains(&t.token)
                            && issued.is_empty(),
                        "wrong former recipient"
                    ),
                    None => ensure!(
                        by.is_none() && issued == &[source.date().first],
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
                let visible = departed.iter().map(|r| r.slot).filter(|&s| !address(s));
                self.successor(end, visible.clone(), word, *next)?;
                detached |= address(departed[0].slot);
                let t = &h.turns[*turn];
                let line = t.fork.arms[t.arm]
                    .body
                    .map_or(t.fork.test.last, |b| b.first);
                ensure!(
                    detached == !self.transfers.contains_key(&(h.events.len() + i))
                        && *access == kind
                        && *here == self.alternative(&end.point, line, visible.clone())
                        && names.iter().eq(visible.map(|s| &self.f.bindings[s].label)),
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
                        && *here == self.alternative(&end.point, *line, std::iter::once(*slot)),
                    "wrong reference at last use"
                );
                (owner, still)
            }
            (
                history::End::Use(history::LastUse {
                    by: Holder::Element { .. },
                    ..
                }),
                Claim::Release {
                    why: EndCause::AfterCopy,
                    owner,
                    access,
                    still,
                    ..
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
                    field,
                    result,
                    ..
                },
            ) => {
                ensure!(
                    matches!(word.fact,Fact::Direct(k,_) if k==end.issue && k==*operand)
                        && h.shared.arguments[operand].call == *call
                        && matches!(h.events[*after].action, Action::Complete {call:k} if k==*call),
                    "wrong end joined with argument"
                );
                let unused = self.discarded(*call, end.issue)?;
                ensure!(
                    match result {
                        Some(c) => unused && matches!(c.to, Receipt::Unused),
                        None => !unused,
                    },
                    "wrong result at joined end"
                );
                ensure!(
                    owner == &self.columns[source.slot].label,
                    "wrong owner of argument"
                );
                (field.as_ref().unwrap_or(owner), still)
            }
            _ => bail!("wrong reason for end"),
        };
        ensure!(owner == label, "wrong owner at end");
        // A call that actually received this address must account
        // for the reverse transfer on a separate end. The combined
        // case has just one outward arrow. A lifetime alone provides
        // no address to send back.
        if let Some(history::LastUse {
            by: Holder::Argument { call, .. } | Holder::Element { call },
            ..
        }) = end.last()
        {
            let arrow = self.transfers.get(&(h.events.len() + i));
            if matches!(word.fact, Fact::Direct(..)) {
                ensure!(arrow.is_none(), "duplicate end on a direct borrow");
            } else {
                ensure!(
                    arrow.is_some_and(|a| a.from == Subject::Call(call)
                        && a.to == Subject::Slot(self.places.column(source.subject(field)))
                        && !a.moves
                        && a.word.fact == Fact::Release(i)),
                    "missing return from call"
                );
            }
        }
        ensure!(
            *still == self.remaining(end, source.slot)?,
            "wrong continuing borrow at end"
        );
        Ok(())
    }
}
