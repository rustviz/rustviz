//! The assertions of an editable line. The grammar checks the visible
//! words against this closed vocabulary. Check what they *say* against
//! this answer, even if both sides have chosen the same wrong words.
use super::*;
use crate::steps::{
    history::{Answer, Through},
    words::{Coverage, KeptBy, Line, Need},
};

mod suppliers;
use suppliers::Wording;

impl Contract {
    pub(in crate::steps::audit) fn statements(
        &self,
        file: &File,
        f: &Function,
        h: &Facts<'_>,
    ) -> Result<()> {
        let mut columns: Vec<_> = self.columns.iter().map(|c| c.intervals.iter()).collect();
        for (i, gap) in h.gaps.iter().enumerate() {
            for (&s, a) in gap.active.iter().zip(&gap.slots) {
                let interval = columns[s].next().context("missing statement answer")?;
                ensure!(
                    interval.word.fact == Fact::Gap(i, s)
                        && interval.inline == gap.inline
                        && (interval.first, interval.last) == (gap.first, gap.last),
                    "wrong statement or column"
                );
                let b = &f.bindings[s];
                interval
                    .assertions(
                        &Wording {
                            file,
                            f,
                            h,
                            builds: &self.builds,
                        },
                        s,
                        gap,
                        a,
                        &self.calls,
                    )
                    .with_context(|| format!("words for {} on L{}", b.label, gap.first))?;
                // Additional demands, even on a single visit, owe
                // the joint conclusion in marks::branch::family::gaps.
                if f.ways == 1 && a.interference.is_none() {
                    let claim = &interval.word.claim;
                    conclusion(b, claim, &[claim])?;
                }
            }
        }
        ensure!(
            columns.iter_mut().all(|c| c.next().is_none()),
            "extra statement answer"
        );
        Ok(())
    }
}

impl Interval {
    fn assertions(
        &self,
        words: &Wording<'_>,
        s: Slot,
        gap: &history::Gap,
        a: &Answer,
        calls: &BTreeMap<Id, (String, Site)>,
    ) -> Result<()> {
        let (f, h) = (words.f, words.h);
        let cut = gap.cut;
        let Claim::AtBreak(line, rights) = &self.word.claim else {
            bail!("missing line explanation");
        };
        let b = &f.bindings[s];
        // Do not use Answer::permissions here. Even a genuine grant
        // could have been borrowed from a different slot or break.
        let offer = a.assign && !h.shared.caller_bound.contains(&s);
        ensure!(
            rights.offers_assignment() == offer && rights.refuses_assignment() == !a.assign,
            "wrong offer of reassignment"
        );
        ensure!(
            rights.read() == a.read && rights.through() == a.through,
            "wrong permission to read or to use the pointer"
        );

        // Silence leaves assignment open. Even a thick line promises
        // only reading, assignment and an exclusive borrow.
        let full = matches!(a.state, State::Full(_));
        // An occupant on this visit need not be readable at the
        // written break. Another visit can lack a value or the
        // required loan. Conclusion checks read against ALL premises.
        let present = full && a.hidden_by.is_none() && a.invalid.is_none();
        let available = a.read && present;
        let valid = match self.state {
            Access::ReadWrite => available && a.read && a.exclusive && a.assign,
            Access::Read => available && a.read && !a.exclusive,
            Access::Hidden => full && a.hidden_by.is_some() && !a.read && !a.exclusive,
            Access::None => !a.read && !a.exclusive,
            Access::Control | Access::Waiting => false,
        };
        ensure!(valid, "line contradicts the answer");

        let hidden = a.hidden_by.map(|x| (&b.spelling, &f.bindings[x].label));
        let selected =
            |pair: &Option<(String, String)>| pair.as_ref().map(|(x, y)| (x, y)) == hidden;
        let free = a.invalid.is_none() && a.demands.is_empty();
        let no_use = !a.read
            && !a.exclusive
            && a.take != Some(true)
            && a.through.is_none_or(|t| !t.read && !t.write);
        let label = &b.label;
        let valid = match line {
            Line::Joined(..) => bail!("joined conclusion used as a premise"),
            Line::Empty(x) => {
                x == label && free && hidden.is_none() && a.state == State::Empty && no_use
            }
            Line::Full(x, t) => x == label && free && present && t == &b.ty && !reference(t),
            Line::Reference(x, target) => {
                x == label
                    && free
                    && present
                    && matches!(b.ty, Kind::Shared(_))
                    && words.points_to(a, target)?
            }
            Line::MutableReference(x, target) => {
                x == label
                    && words.points_to(a, target)?
                    && free
                    && present
                    && a.through
                        .is_some_and(|t| t.read == a.read && (!t.write || t.read))
            }
            Line::Lost { name, line } => {
                name == label
                    && free
                    && hidden.is_none()
                    && no_use
                    && matches!(a.state, State::Moved(k) if h.moved(k)? == *line)
            }
            Line::Shadow {
                name,
                value,
                spelling,
                by,
            } => {
                let occupied = match (value, a.state) {
                    (Hidden::Full, State::Full(_)) | (Hidden::Empty, State::Empty) => true,
                    (Hidden::Moved(line), State::Moved(k)) => *line == h.moved(k)?,
                    _ => false,
                };
                name == label && free && occupied && hidden == Some((spelling, by)) && no_use
            }
            Line::Invalid {
                carried,
                name,
                hidden,
                cause,
                owner,
                line,
                through,
                via,
            } => {
                let loss = a.invalid.context("no reason for invalidity")?;
                let State::Full(receipt) = a.state else {
                    bail!("missing pointer")
                };
                let issue = if *carried {
                    let stop = h
                        .shared
                        .blocked
                        .get(&receipt)
                        .context("missing lifetime conflict")?;
                    ensure!(Some(stop.cause) == a.invalid, "wrong lifetime conflict");
                    stop.issue
                } else {
                    h.shared
                        .references
                        .get(&receipt)
                        .and_then(history::Reference::obstacle)
                        .context("missing cause of loss")?
                };
                let slot = h.shared.loans[&issue].owner;
                let subject = &f.bindings[slot];
                let (reason, indirect, date) = words.loss(loss, slot)?;
                name == label
                    && owner == &subject.label
                    && selected(hidden)
                    && *cause == reason
                    && *through == indirect
                    && *line == date
                    && *via
                        == if *carried {
                            None
                        } else {
                            words.owners(receipt, issue)?
                        }
                    && no_use
                    && a.demands.is_empty()
            }
            Line::Borrowed {
                owner,
                restrictions,
                elements,
                via,
                until,
                several,
                hidden,
            } => {
                // Maximize over every connected continuation of
                // each contributing issue.
                use super::loans::lifetime;
                let owners = lifetime::elements(f, h, gap, s, &a.demands, &mut Vec::new())?;
                let list = lifetime::via(h, &a.demands).map(|slot| &f.bindings[slot].label);
                ensure!(
                    *elements == owners && via.as_ref() == list,
                    "wrong owners or list of an element"
                );
                let last = a
                    .demands
                    .iter()
                    .map(|d| h.through_use[&(d.issue, d.by)])
                    .max()
                    .context("no holder for borrow date")?;
                let many = a.demands.iter().any(|d| d.issue != a.demands[0].issue);
                // An indirect use, a move and a reservation can
                // coexist at a break. Check each asserted reason
                // against precisely its own demands.
                let mut labels = BTreeMap::new();
                let mut builds = BTreeMap::new();
                let mut actual = BTreeSet::new();
                let mut needs = BTreeMap::new();
                let mut sources = BTreeMap::new();
                let mut through = None;
                let mut active = false;
                for d in &a.demands {
                    let Action::Borrow { access, .. } = h.events[d.issue].action else {
                        bail!("missing issue")
                    };
                    let access = h.phase(access, d.issue, cut);
                    ensure!(
                        *through.get_or_insert(access.through) == access.through,
                        "mixed places"
                    );
                    active |= access.kind == BorrowKind::Mutable;
                    let mut call_site = |i: Id| -> Result<KeptBy> {
                        let Action::Call { path, .. } = h.events[i].action else {
                            bail!("unrelated call")
                        };
                        let (name, token) = calls.get(&i).context("missing call")?;
                        ensure!(path == *token, "wrong call occurrence");
                        labels.insert(path.start, name);
                        Ok(KeptBy::Call(path.start))
                    };
                    let (by, need) = match d.by {
                        Holder::Result => {
                            ensure!(
                                h.shared.returned.contains(&d.issue),
                                "unexpected return lifetime"
                            );
                            (KeptBy::Result, Need::Input)
                        }
                        Holder::Contribution { operand, build } => {
                            let Action::Build { ref shape, .. } = h.events[build].action else {
                                bail!("missing construction")
                            };
                            ensure!(operand < cut && cut <= build, "unavailable contribution");
                            let name = &words
                                .builds
                                .get(&build)
                                .context("missing construction")?
                                .label;
                            builds.insert(shape.head.start, name);
                            (KeptBy::Construction(shape.head.start), Need::Enclosed)
                        }
                        Holder::Named { slot, receipt } => {
                            ensure!(actual.insert((slot, d.issue)), "repeated actual name");
                            let lost=h.events[receipt+1..cut].iter().any(|e|
                                matches!(e.action,Action::Read{receipt:r,mode:Mode::Move,..} if r==receipt));
                            let direct = matches!(f.bindings[slot].ty, Kind::Mutable(_))
                                && h.shared
                                    .references
                                    .get(&receipt)
                                    .is_some_and(|r| r.origin == Origin::Issue(d.issue));
                            let need = if lost {
                                Need::Lifetime
                            } else if access.kind == BorrowKind::Mutable && !direct {
                                Need::Derived
                            } else {
                                Need::Address
                            };
                            if !lost && h.shared.references.contains_key(&receipt) {
                                if let Some(call) = words.supplied_by(receipt, access.through)? {
                                    sources.insert((access, KeptBy::Name(slot)), call);
                                }
                            }
                            (KeptBy::Name(slot), need)
                        }
                        Holder::Argument { operand, call } => {
                            let indirect = operand != d.issue
                                || h.shared
                                    .forwarded
                                    .get(&operand)
                                    .into_iter()
                                    .flatten()
                                    .any(|step| step.kind == BorrowKind::Shared);
                            let need = if access.kind == BorrowKind::Mutable && indirect {
                                Need::Derived
                            } else {
                                Need::Address
                            };
                            (call_site(call)?, need)
                        }
                        Holder::Lifetime { slot, argument, .. } => {
                            let by = if let Some((_, call)) = argument {
                                call_site(call)?
                            } else {
                                KeptBy::Name(slot)
                            };
                            (by, Need::Lifetime)
                        }
                        Holder::Parameter { slot } => {
                            ensure!(slot < f.parameters, "not an input lifetime");
                            (KeptBy::Name(slot), Need::Input)
                        }
                        Holder::Tested { .. }
                        | Holder::Element { .. }
                        | Holder::Storage { .. }
                        | Holder::Replaced { .. } => bail!("end as holder"),
                    };
                    let enclosing = match d.by {
                        Holder::Named { receipt, .. } => Some(receipt),
                        Holder::Contribution { operand, .. } | Holder::Argument { operand, .. } => {
                            Some(operand)
                        }
                        _ => None,
                    };
                    let need = if enclosing
                        .and_then(|r| h.shared.enclosed.get(&r))
                        .is_some_and(|p| p.by == d.by && p.issues.contains(&d.issue))
                    {
                        Need::Enclosed
                    } else {
                        need
                    };
                    let expected = needs.entry((access, by)).or_insert(need);
                    *expected = (*expected).max(need);
                }
                let mut modes = BTreeSet::new();
                for r in restrictions {
                    ensure!(
                        r.coverage == Coverage::LOCAL
                            && !r.holders.is_empty()
                            && modes.insert(r.access),
                        "unwitnessed restriction"
                    );
                    for k in &r.holders {
                        let name: &str = match k.by {
                            KeptBy::Result => "the result",
                            KeptBy::Name(s) => &f.bindings.get(s).context("unknown keeper")?.label,
                            KeptBy::Construction(at) => {
                                *builds.get(&at).context("missing construction")?
                            }
                            KeptBy::Call(at) => *labels.get(&at).context("missing keeper")?,
                        };
                        ensure!(
                            name == &k.name && needs.remove(&(r.access, k.by)) == Some(k.need),
                            "wrong keeper or route"
                        );
                        let from = sources
                            .remove(&(r.access, k.by))
                            .filter(|_| k.need < Need::Lifetime);
                        if r.access.kind == BorrowKind::Mutable {
                            ensure!(from == k.from, "wrong borrow explanation");
                        } else {
                            ensure!(from == k.from, "wrong or missing holder");
                        }
                    }
                }
                ensure!(needs.is_empty(), "missing keeper");
                let permission = if hidden.is_some() {
                    no_use
                } else if through == Some(true) {
                    // This is one premise of the meet. Another
                    // arrival may rule out the read as well.
                    a.through
                        == Some(Through {
                            read: a.read,
                            write: false,
                        })
                        && (!active || !a.read)
                        && a.take == Some(false)
                } else {
                    !a.assign && if active { no_use } else { present }
                };
                owner == label
                    && selected(hidden)
                    && full
                    && permission
                    && !a.exclusive
                    && a.take != Some(true)
                    && a.invalid.is_none()
                    && *several == many
                    && if last == (usize::MAX, usize::MAX) {
                        until.is_empty()
                    } else {
                        *until == [h.date(last)?.0]
                    }
            }
        };
        ensure!(valid, "sentence contradicts the answer");
        Ok(())
    }
}
