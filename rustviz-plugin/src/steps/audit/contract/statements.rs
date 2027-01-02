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
            for (&root, parent) in gap.active.iter().zip(&gap.slots) {
                let family = self
                    .places
                    .families
                    .get(&root)
                    .map_or(std::slice::from_ref(&root), Vec::as_slice);
                for &s in family {
                    let p = self.places.place(s);
                    let a = match p.field {
                        Some(k) => &parent.fields[k],
                        None => parent,
                    };
                    let col = &self.columns[s];
                    let interval = columns[s].next().context("missing statement answer")?;
                    ensure!(
                        interval.word.fact == Fact::Gap(i, s)
                            && interval.inline == gap.inline
                            && (interval.first, interval.last) == (gap.first, gap.last),
                        "wrong statement or column"
                    );
                    interval
                        .assertions(&Wording { file, f, h }, gap.cut, p, self, parent, a)
                        .with_context(|| format!("words for {} on L{}", col.label, gap.first))?;
                    if f.ways == 1 && a.interference.is_none() {
                        let claim = &interval.word.claim;
                        conclusion((col, &f.bindings[root]), claim, &[claim])?;
                    }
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
        cut: usize,
        p: history::Subject,
        contract: &Contract,
        parent: &Answer,
        a: &Answer,
    ) -> Result<()> {
        let col = &contract.columns[contract.places.column(p)];
        let s = p.slot;
        let (f, h, calls) = (words.f, words.h, &contract.calls);
        let Claim::AtBreak(line, rights) = &self.word.claim else {
            bail!("missing line explanation");
        };
        let b = &f.bindings[s];
        // Do not use Answer::permissions here. Even a genuine grant
        // could have been borrowed from a different slot or break.
        let offer = a.assign && (p.field.is_some() || !h.shared.caller_bound.contains(&s));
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
        let label = &col.label;
        let valid = match line {
            Line::Joined(..) => bail!("joined conclusion used as a premise"),
            Line::MissingRoot {
                field,
                owner,
                moved,
                hidden,
            } => {
                let absent_state = if owner == &b.label {
                    Some(parent.state)
                } else {
                    p.field.and_then(|j| b.members.iter().enumerate().find_map(|(i,m)|{
                        (i!=j && b.members[j].path.starts_with(&m.path)
                        && *owner==crate::steps::audit::part(&b.label,&m.name)
                        && matches!(parent.fields[i].state,State::Moved(k) if h.events[k].action.selection().is_some_and(|(_,s)|s.index==i)))
                            .then_some(parent.fields[i].state)
                    }))
                };
                let absent = match (absent_state, moved) {
                    (Some(State::Empty), None) => true,
                    (Some(State::Moved(k)), Some(line)) => *line == h.events[k].row,
                    _ => false,
                };
                p.field.is_some()
                    && field == label
                    && absent
                    && Some(a.state) == absent_state
                    && free
                    && no_use
                    && !a.assign
                    && selected(hidden)
            }
            Line::Record(r) => {
                let partial = matches!(a.state, State::Partial(_));
                let mut missing = r.missing.iter();
                let mut readable = r.readable.iter();
                let mut movable = r.movable.iter();
                let mut refill = r.refill.iter();
                if partial || (!a.read && a.hidden_by.is_none()) {
                    ensure!(
                        no_use && parent.fields.len() == b.members.len(),
                        "wrong partial value"
                    );
                    for (i, (m, child)) in b.members.iter().zip(&parent.fields).enumerate() {
                        if let Some(j) = p.field {
                            if i == j || !m.path.starts_with(&b.members[j].path) {
                                continue;
                            }
                        }
                        let enclosing = &m.path[..m.path.len() - 1];
                        let above = b
                            .members
                            .binary_search_by(|q| q.path.as_slice().cmp(enclosing))
                            .ok()
                            .map_or(parent, |j| &parent.fields[j]);
                        if matches!(above.state, State::Moved(_)) {
                            continue;
                        }
                        let place = crate::steps::audit::part(&b.label, &m.name);
                        if let State::Moved(k) = child.state {
                            ensure!(
                                missing.next() == Some(&(place.clone(), h.events[k].row)),
                                "wrong hole"
                            );
                            if child.assign {
                                ensure!(refill.next() == Some(&place), "wrong refill");
                            }
                        }
                        if child.read && !above.read {
                            ensure!(readable.next() == Some(&place), "wrong readable field");
                        }
                        if child.take == Some(true) && above.take != Some(true) {
                            ensure!(movable.next() == Some(&place), "wrong take");
                        }
                    }
                }
                let due: BTreeSet<_> = a.demands.iter().map(|d| d.issue).collect();
                let mut all_through = true;
                for (&issue, loan) in due.iter().zip(&r.loans) {
                    let p = h.shared.loans[&issue].place();
                    let history::Action::Borrow { access, .. } = h.events[issue].action else {
                        bail!("missing loan")
                    };
                    all_through &= access.through;
                    let subject = match p.field {
                        None => b.label.clone(),
                        Some(i) => crate::steps::audit::part(&b.label, &b.members[i].name),
                    };
                    let date = a
                        .demands
                        .iter()
                        .filter(|d| d.issue == issue)
                        .map(|d| h.through_use[&(issue, d.by)])
                        .max()
                        .context("no keeper")?;
                    ensure!(
                        p.slot == s
                            && loan.place == subject
                            && loan.access.kind == access.kind
                            && loan.access.through == (p.field.is_none() && access.through)
                            && !loan.holders.is_empty()
                            && h.date(date)?.0 == loan.until,
                        "loan on another place"
                    );
                }
                // Writes to the binding are shallow. A loan on *r
                // or r.x can coexist with that write. A loan on r
                // itself, e.g. a pending format argument, cannot.
                let shallow = p.field.is_none() && a.through.is_some() && all_through;
                r.name == *label
                    && selected(&r.hidden)
                    && a.invalid.is_none()
                    && !a.exclusive
                    && a.take != Some(true)
                    && partial == !r.missing.is_empty()
                    && (partial || full && !due.is_empty() && (!a.assign || shallow))
                    && due.len() == r.loans.len()
                    && missing.next().is_none()
                    && readable.next().is_none()
                    && movable.next().is_none()
                    && refill.next().is_none()
            }
            Line::Empty(x) => {
                x == label && free && hidden.is_none() && a.state == State::Empty && no_use
            }
            Line::Full(x, t) => x == label && free && present && t == &col.kind && !reference(t),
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
                let reference = h
                    .shared
                    .references
                    .get(&receipt)
                    .context("missing invalid reference")?;
                let issue = reference.obstacle().context("missing cause of loss")?;
                let slot = h.shared.loans[&issue].owner;
                let subject = &f.bindings[slot];
                let (reason, indirect, date) = words.loss(loss, slot)?;
                name == label
                    && owner == &subject.label
                    && selected(hidden)
                    && *cause == reason
                    && *through == indirect
                    && *line == date
                    && *via == words.owners(receipt, issue)?
                    && no_use
                    && a.demands.is_empty()
            }
            Line::Borrowed {
                owner,
                restrictions,
                until,
                several,
                hidden,
            } => {
                // Maximize over every connected continuation of
                // each contributing issue.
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
                let mut actual = BTreeSet::new();
                let mut needs = BTreeMap::new();
                let mut sources = BTreeMap::new();
                let mut through = None;
                let mut active = false;
                for d in &a.demands {
                    let Action::Borrow { access, .. } = h.events[d.issue].action else {
                        bail!("missing issue")
                    };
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
                        Holder::Named { slot, receipt } => {
                            ensure!(actual.insert((slot, d.issue)), "repeated actual name");
                            let lost=h.events[receipt+1..cut].iter().any(|e|
                                matches!(e.action,Action::Read{receipt:r,mode:Mode::Move,..} if r==receipt));
                            let direct = matches!(f.bindings[slot].ty, Kind::Mutable(_))
                                && super::addresses::by_address(
                                    f,
                                    h,
                                    h.shared.references[&receipt].origin,
                                    d.issue,
                                );
                            let need = if lost {
                                Need::Lifetime
                            } else if access.kind == BorrowKind::Mutable && !direct {
                                Need::Derived
                            } else {
                                Need::Address
                            };
                            if !lost {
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
                        Holder::Element { .. }
                        | Holder::Storage { .. }
                        | Holder::Replaced { .. } => bail!("end as holder"),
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
                        let name = match k.by {
                            KeptBy::Name(s) => &f.bindings.get(s).context("unknown keeper")?.label,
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
                } else if through == Some(true) || a.through.is_some() {
                    // This is one premise of the meet. Another
                    // arrival may rule out the read as well.
                    a.through
                        == Some(Through {
                            read: a.read,
                            write: false,
                        })
                        && (!active || !a.read)
                        && (through == Some(true) || !a.assign)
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
