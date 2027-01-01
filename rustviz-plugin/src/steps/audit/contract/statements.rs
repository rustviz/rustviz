//! The assertions of an editable line. The grammar checks the visible
//! words against this closed vocabulary. Check what they *say* against
//! this answer, even if both sides have chosen the same wrong words.
use super::*;
use crate::steps::{
    history::{Answer, Through},
    words::Line,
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
                        gap.cut,
                        a,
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
    fn assertions(&self, words: &Wording<'_>, s: Slot, cut: usize, a: &Answer) -> Result<()> {
        let (f, h) = (words.f, words.h);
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
                    && matches!(a.state, State::Moved(k) if h.events[k].row == *line)
            }
            Line::Shadow {
                name,
                value,
                spelling,
                by,
            } => {
                let occupied = match (value, a.state) {
                    (Hidden::Full, State::Full(_)) | (Hidden::Empty, State::Empty) => true,
                    (Hidden::Moved(line), State::Moved(k)) => *line == h.events[k].row,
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
                restriction,
                until,
                several,
                hidden,
                holders,
            } => {
                // Maximize over every connected continuation of
                // each contributing issue.
                let last = a
                    .demands
                    .iter()
                    .map(|d| Ok(h.loan_end(d.issue)?.demand(&h.turns)))
                    .collect::<Result<Vec<_>>>()?
                    .into_iter()
                    .max()
                    .context("no holder for borrow date")?;
                let many = a.demands.iter().any(|d| d.issue != a.demands[0].issue);
                words.holders(a, restriction, holders)?;
                let lifetime = a.demands.iter().any(|d| {
                    if matches!(d.by, Holder::Lifetime { .. } | Holder::Parameter { .. }) { return true; }
                    let Holder::Named { receipt, .. } = d.by else { return false };
                    h.events[receipt+1..cut].iter().any(|e|
                        matches!(e.action, Action::Read {receipt:r,mode:Mode::Move,..} if r==receipt))
                });
                ensure!(
                    lifetime == restriction.lifetime,
                    "claim about a moved holder"
                );
                let active = matches!(restriction.mutable, Some((_, BorrowKind::Mutable)));
                let permission = if hidden.is_some() {
                    no_use
                } else if restriction.through {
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
                    && *until == [h.date(last)?.0]
            }
        };
        ensure!(valid, "sentence contradicts the answer");
        Ok(())
    }
}
