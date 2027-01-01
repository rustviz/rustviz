//! A keeper can name an ancestor of the address it holds. Derive
//! that relation once from the actual suppliers. Then read the
//! releases and the intervals between them as separate obligations.
mod record;
use super::*;
use crate::steps::words::{BorrowedPlace, Line, Readers, SurvivingPlace};

struct Loans<'a> {
    h: &'a Facts<'a>,
    f: &'a Function,
    file: &'a File,
    // Receipts whose last shared issue names a strict ancestor.
    projected: BTreeSet<Id>,
}

impl Contract {
    pub(super) fn loans(
        &mut self,
        file: &File,
        f: &Function,
        h: &Facts<'_>,
    ) -> Result<BTreeMap<Slot, Sentence>> {
        let mut projected = BTreeSet::new();
        for &id in h.shared.references.keys() {
            if let Action::Write {
                input: Input::From(k),
                ..
            } = h.events[id].action
            {
                if let Action::Read {
                    receipt, ref field, ..
                } = h.events[k].action
                {
                    if field.is_some() || projected.contains(&receipt) {
                        projected.insert(id);
                    }
                }
            }
        }
        let loans = Loans {
            h,
            f,
            file,
            projected,
        };
        loans.releases(self)?;
        loans.gaps(self)?;
        loans.reservations(self)?;
        loans.storage(self)
    }
}

impl Loans<'_> {
    fn indirect_reader(&self, d: &history::Demand) -> Result<bool> {
        Ok(match d.by {
            Holder::Named { receipt, .. } => self.projected.contains(&receipt),
            Holder::Argument { operand, .. } if operand == d.issue => false,
            Holder::Argument { operand, .. } => match self.h.events[operand].action {
                Action::Read {
                    receipt, ref field, ..
                } => field.is_some() || self.projected.contains(&receipt),
                Action::Borrow { receipt, .. } => self.projected.contains(&receipt),
                _ => bail!("not a reference operand"),
            },
            Holder::Storage { .. } => bail!("not a keeper"),
        })
    }

    fn keeps(&self, head: Id, issue: Id) -> bool {
        self.h
            .paths
            .get(&head)
            .is_some_and(|p| p.binary_search(&issue).is_ok())
    }

    fn last_token(&self, k: Id) -> Result<Site> {
        let (file, f, h) = (self.file, self.f, self.h);
        Ok(match h.events[k].action {
            Action::Inspect { slot, .. } => f.bindings[slot].token,
            Action::Retire { slot } => end_token(file, f.bindings[slot].scope, "}")?,
            Action::Read { source, .. } | Action::Load { source, .. } => source.token,
            Action::Write { target, .. }
            | Action::Store { target, .. }
            | Action::DropThrough { target, .. } => target.token,
            Action::Complete { call } => match h.events[call].action {
                Action::Call { path, .. } if call > k => path,
                _ => bail!("missing call"),
            },
            _ => bail!("no visible witness for the loan end"),
        })
    }

    fn reference(&self, slot: Slot, receipt: Id, links: &mut Vec<Site>) -> Result<Line> {
        let (h, f) = (self.h, self.f);
        let b = &f.bindings[slot];
        let r = h.shared.references.get(&receipt).context("no supplier")?;
        ensure!(r.slot == slot, "wrong reference receipt");
        let (target, tokens) = h.referents.get(&receipt).context("missing address")?;
        links.extend_from_slice(tokens);
        let target = target.clone();
        Ok(if matches!(b.ty, Kind::Mutable(_)) {
            Line::MutableReference(b.label.clone(), target)
        } else {
            Line::Reference(b.label.clone(), target)
        })
    }

    fn reservations(&self, c: &mut Contract) -> Result<()> {
        let (f, h) = (self.f, self.h);
        for (&id, receipts) in &h.shared.at_reservation {
            let loan = &h.shared.loans[&id];
            let mut issues = BTreeSet::new();
            let mut targets = vec![];
            let mut holders = Vec::new();
            let mut links = Vec::new();
            for receipt in receipts {
                let r = &h.shared.references[receipt];
                let Origin::Issue(issue) = r.origin else {
                    bail!("wrong reader")
                };
                issues.insert(issue);
                let place = match h.events[issue].action.selection() {
                    Some((p, s)) => c.operand(p, Some(s)).1,
                    None if matches!(h.events[issue].action,Action::Borrow{access,..} if access.through) =>
                    {
                        format!("what {} points to", f.bindings[loan.owner].label)
                    }
                    None => f.bindings[loan.owner].label.clone(),
                };
                targets.push(crate::steps::words::ReaderTarget {
                    place,
                    indirect: self.projected.contains(receipt),
                });
                holders.push(f.bindings[r.slot].label.clone());
                links.push(f.bindings[r.slot].token);
            }
            let names = Readers {
                holders,
                loans: issues.len(),
                targets: (loan.field.is_some()
                    || targets.iter().any(|t| t.indirect)
                    || issues.iter().any(|k| h.shared.loans[k].field.is_some()))
                .then_some(targets),
            };
            let tr = c.transfers.get_mut(&id).context("missing reservation")?;
            let dot = c.columns[c.places.column(loan.place())]
                .changes
                .iter_mut()
                .find(|d| d.order == id)
                .context("missing reservation dot")?;
            for word in [&mut tr.word, &mut dot.words[0]] {
                let Claim::CallBorrow {
                    readers,
                    joined: false,
                    ..
                } = &mut word.claim
                else {
                    bail!("missing separate reservation")
                };
                *readers = Some(names.clone());
                word.sites.extend_from_slice(&links);
            }
        }
        Ok(())
    }

    // Storage kills do not restore a permission on a later line.
    // Charge a whole run to the one close at this brace. Derive
    // surviving names from actual uses of the installed receipts.
    fn storage(&self, c: &Contract) -> Result<BTreeMap<Slot, Sentence>> {
        let (h, f) = (self.h, self.f);
        let mut runs = BTreeMap::<Slot, Vec<Id>>::new();
        for (id, end) in h.shared.ends.iter().enumerate() {
            if let Holder::Storage { slot, .. } = end.by {
                runs.entry(slot).or_default().push(id)
            }
        }
        let mut out = BTreeMap::new();
        if runs.is_empty() {
            return Ok(out);
        }
        for (s, ids) in runs {
            let first = ids[0];
            let at = h.shared.ends[first].after;
            let mut roots = BTreeMap::new();
            let mut links = vec![];
            let mut names = BTreeSet::new();
            let mut calls = BTreeSet::new();
            for (offset, &id) in ids.iter().enumerate() {
                let end = &h.shared.ends[id];
                ensure!(
                    id == first + offset && end.after == at,
                    "split storage ends"
                );
                let Action::Borrow { source, .. } = h.events[end.issue].action else {
                    bail!("no issue")
                };
                links.push(source.token);
                links.extend(h.events[end.issue].action.selection().map(|(_, s)| s.token));
                for (&(call, issue), inputs) in &h.held {
                    if issue == end.issue && at < call && inputs.iter().any(|&(k, _)| k < at) {
                        calls.insert(call);
                    }
                }
                let root = h.paths[&end.issue][0];
                roots.entry(h.shared.loans[&root].place()).or_insert(root);
                for (&receipt, r) in h.shared.references.range(..at) {
                    if let Origin::Issue(head) = r.origin {
                        if h.named_after(receipt, at) && self.keeps(head, end.issue) {
                            names.insert(r.slot);
                        }
                    }
                }
            }
            let owner = roots
                .first_key_value()
                .context("no surviving address")?
                .0
                .slot;
            let base = &f.bindings[owner];
            let mut owners = vec![];
            let mut fields = vec![];
            for (p, k) in roots {
                ensure!(p.slot == owner, "different roots behind one pointer");
                let Action::Borrow {
                    source,
                    ref field,
                    access,
                    ..
                } = h.events[k].action
                else {
                    bail!("missing grant at retirement");
                };
                ensure!(
                    source.slot == owner && access.through == matches!(base.ty, Kind::Mutable(_)),
                    "wrong route at retirement"
                );
                owners.push(match field {
                    Some(selection) => {
                        fields.push(selection.token);
                        SurvivingPlace::Named(c.operand(source, Some(selection)).1)
                    }
                    None if access.through => SurvivingPlace::Pointee(base.label.clone()),
                    None => SurvivingPlace::Named(base.label.clone()),
                });
            }
            let held = names.iter().map(|&s| f.bindings[s].label.clone()).collect();
            let mut word = Sentence::at(
                Fact::Storage(first, ids.len()),
                Claim::Survives {
                    owners,
                    held,
                    waiting: calls.iter().map(|i| c.calls[i].0.clone()).collect(),
                },
                base.token,
            );
            for site in fields {
                word = word.to(Some(site));
            }
            links.extend(names.iter().map(|&s| f.bindings[s].token));
            links.extend(calls.iter().map(|i| c.calls[i].1));
            for link in links {
                word = word.to(Some(link))
            }
            out.insert(s, word);
        }
        Ok(out)
    }

    fn invalid(
        &self,
        c: &Contract,
        gap: &history::Gap,
        answer: &history::Answer,
        name: String,
        hidden: Option<(String, String)>,
        links: &mut Vec<Site>,
    ) -> Result<Line> {
        let (h, f, file) = (self.h, self.f, self.file);
        let lost = answer.invalid.context("missing loss")?;

        let State::Full(receipt) = answer.state else {
            bail!("empty reference")
        };
        let r = &h.shared.references[&receipt];
        let Origin::Issue(head) = r.origin else {
            bail!("expired external reference")
        };
        let issue = r.ancestor.unwrap_or(head);
        ensure!(
            r.lost == Some(lost) && self.keeps(head, issue),
            "wrong cause of expiry"
        );
        let x = h.shared.loans[&issue].owner;
        let owner = &f.bindings[x];
        let Action::Borrow {
            source,
            access: initial,
            ..
        } = h.events[issue].action
        else {
            bail!("invalid issue")
        };
        links.extend([owner.token, source.token]);
        links.extend(h.events[issue].action.selection().map(|(_, s)| s.token));
        let (cause, date, through) = match lost {
            Loss::Move(k) => {
                let Action::Read {
                    source,
                    mode: Mode::Move,
                    ..
                } = h.events[k].action
                else {
                    bail!("missing move")
                };
                ensure!(source.slot == x, "wrong move");
                links.push(source.token);
                let field = h.events[k].action.selection().map(|(_, s)| s);
                ensure!(
                    source.subject(field).overlaps(
                        h.shared.loans[&issue].place(),
                        &f.bindings[h.shared.loans[&issue].owner].members
                    ),
                    "move of sibling"
                );
                links.extend(field.map(|s| s.token));
                (
                    Why::Move(field.map(|s| s.spelling.clone())),
                    h.events[k].row,
                    false,
                )
            }
            Loss::Replace(k) => {
                let (row, target, write) = c.assignment(h, k)?;
                let written = h.events[write].action.destination_field();
                ensure!(target.slot == x, "wrong replacement");
                let source = h.shared.loans[&issue].receipt;
                let same = match h.events[k].action {
                    Action::DropThrough {
                        target, receipt, ..
                    } => initial.through && target.slot == x && receipt == source,
                    Action::Store { receipt, .. } => initial.through && receipt == source,
                    Action::Drop {
                        cause: Cause::Replace(_) | Cause::Field { .. },
                        ..
                    }
                    | Action::WriteField { .. }
                    | Action::Write { .. } => {
                        target.subject(written).overlaps(
                            h.shared.loans[&issue].place(),
                            &f.bindings[h.shared.loans[&issue].owner].members,
                        ) && !initial.through
                            && h.displaced.get(&(k, h.shared.loans[&issue].place()))
                                == Some(&source)
                    }
                    _ => false,
                };
                ensure!(
                    same && target.subject(written).overlaps(
                        h.shared.loans[&issue].place(),
                        &f.bindings[h.shared.loans[&issue].owner].members
                    ),
                    "wrong replaced value"
                );
                links.push(target.token);
                let through = matches!(
                    h.events[k].action,
                    Action::Store { .. } | Action::DropThrough { .. }
                );
                links.extend(written.map(|s| s.token));
                (
                    Why::Assignment(written.map(|s| s.spelling.clone())),
                    row,
                    through,
                )
            }
            Loss::Borrow(k) | Loss::SharedBorrow(k) | Loss::Reservation(k) => {
                let Action::Borrow {
                    source,
                    access,
                    ref field,
                    ..
                } = h.events[k].action
                else {
                    bail!("missing borrow");
                };
                ensure!(
                    source.subject(field.as_ref()).overlaps(
                        h.shared.loans[&issue].place(),
                        &f.bindings[h.shared.loans[&issue].owner].members
                    ) && issue < k
                        && k < gap.cut,
                    "wrong conflicting issue"
                );
                let why = match (lost, access.kind) {
                    (Loss::Borrow(_), BorrowKind::Mutable) => {
                        Why::Borrow(field.as_ref().map(|s| s.spelling.clone()))
                    }
                    (Loss::SharedBorrow(_), BorrowKind::Shared)
                        if initial.kind == BorrowKind::Mutable =>
                    {
                        Why::SharedBorrow(field.as_ref().map(|s| s.spelling.clone()))
                    }
                    (Loss::Reservation(_), BorrowKind::Reserved)
                        if initial.kind == BorrowKind::Mutable =>
                    {
                        Why::Reservation(field.as_ref().map(|s| s.spelling.clone()))
                    }
                    _ => bail!("compatible loans"),
                };
                // Read the date from the bytes of the
                // conflicting name, even inside a template.
                let line = file.lines.partition_point(|&p| p <= source.token.start);
                ensure!(line == source.token.first, "wrong borrow link");
                links.push(source.token);
                if let Some(s) = field {
                    links.push(s.token);
                }
                (why, line, access.through)
            }
            Loss::Read(k) => {
                let (Action::Read {
                    source,
                    mode: Mode::Copy | Mode::Share,
                    ..
                }
                | Action::Load {
                    source,
                    implicit: false,
                    ..
                }) = h.events[k].action
                else {
                    bail!("missing read")
                };
                ensure!(
                    initial.kind == BorrowKind::Mutable
                        && source.slot == x
                        && issue < k
                        && k < gap.cut,
                    "compatible read"
                );
                links.push(source.token);
                let field = h.events[k].action.selection().map(|(_, s)| s);
                ensure!(
                    source.subject(field).overlaps(
                        h.shared.loans[&issue].place(),
                        &f.bindings[h.shared.loans[&issue].owner].members
                    ),
                    "read of sibling"
                );
                links.extend(field.map(|s| s.token));
                (
                    Why::Read(field.map(|s| s.spelling.clone())),
                    h.events[k].row,
                    matches!(h.events[k].action, Action::Load { .. }),
                )
            }
            Loss::Update(k) => {
                let (Action::Write {
                    target,
                    input: Input::Computed(id),
                }
                | Action::WriteField {
                    target,
                    input: Input::Computed(id),
                    ..
                }
                | Action::Store {
                    target,
                    input: Input::Computed(id),
                    ..
                }) = h.events[k].action
                else {
                    bail!("missing update")
                };
                ensure!(
                    initial.kind == BorrowKind::Mutable
                        && target.slot == x
                        && id + 1 == k
                        && issue < id
                        && k < gap.cut
                        && matches!(h.events[id-1].action,Action::Read{source,mode:Mode::Update,..} | Action::Load{source,implicit:true,..} if source==target),
                    "different compound store"
                );
                links.push(target.token);
                let written = h.events[k].action.destination_field();
                ensure!(
                    target.subject(written).overlaps(
                        h.shared.loans[&issue].place(),
                        &f.bindings[h.shared.loans[&issue].owner].members
                    ),
                    "update of a sibling"
                );
                links.extend(written.map(|s| s.token));
                (
                    Why::Update(written.map(|s| s.spelling.clone())),
                    h.events[k].row,
                    matches!(h.events[k].action, Action::Store { .. }),
                )
            }
            Loss::Activation(call) => {
                let mut ends=h.shared.ends.iter().filter(|e|matches!(e.by,Holder::Argument {call:c,..} if c==call) &&
                                h.shared.loans[&e.issue].place().overlaps(h.shared.loans[&issue].place(),&f.bindings[h.shared.loans[&issue].owner].members) &&
                                matches!(h.events[e.issue].action,Action::Borrow {access,..} if access.kind==BorrowKind::Reserved));
                let reserved = ends.next().context("missing activation")?;
                let after = reserved.after;
                ensure!(
                    ends.next().is_none()
                        && after < gap.cut
                        && matches!(h.events[after].action,Action::Complete { call:c } if c==call),
                    "wrong activation"
                );
                let path = self.last_token(after)?;
                let Action::Borrow { source, access, .. } = h.events[reserved.issue].action else {
                    bail!("missing receiver");
                };
                let date = h.events[after].row;
                let call = (path.first < date || source.token.first < date)
                    .then(|| c.calls[&call].0.clone());
                let field = h.events[reserved.issue].action.selection().map(|(_, s)| s);
                if let Some(s) = field {
                    links.extend([source.token, s.token]);
                }
                links.push(path);
                (
                    Why::Activation {
                        call,
                        field: field.map(|s| s.spelling.clone()),
                    },
                    date,
                    access.through,
                )
            }
            Loss::Close(s) => {
                ensure!(s == x, "wrong end of storage");
                links.push(end_token(file, owner.scope, "}")?);
                (Why::End, owner.scope.last, false)
            }
        };
        Ok(Line::Invalid {
            through,
            name,
            owner: owner.label.clone(),
            cause,
            line: date,
            hidden,
        })
    }

    fn gaps(&self, c: &mut Contract) -> Result<()> {
        let (h, f) = (self.h, self.f);
        let mut until = BTreeMap::new();
        for e in &h.shared.ends {
            ensure!(until.insert(e.issue, e).is_none(), "two ends on a chain");
        }
        ensure!(
            until.keys().eq(h.shared.loans.keys()),
            "wrong set of releases"
        );
        for (i, gap) in h.gaps.iter().enumerate() {
            // Derive the number of loans from the transitions. Two
            // holders can carry one and one call can hold several.
            let mut open = BTreeMap::<Slot, BTreeSet<Id>>::new();
            for (&issue, loan) in h.shared.loans.range(..gap.cut) {
                if gap.cut <= until[&issue].after {
                    open.entry(loan.owner).or_default().insert(issue);
                }
            }
            for (&slot, answer) in gap.active.iter().zip(&gap.slots) {
                let b = &f.bindings[slot];
                let name = b.label.clone();
                let due = open.remove(&slot).unwrap_or_default();
                ensure!(
                    due == answer.demands.iter().map(|d| d.issue).collect(),
                    "incomplete loan set"
                );
                self.field_intervals(c, i, slot, answer, &due, &until)?;
                let mut blocked = false;
                let other = answer.hidden_by.map(|s| &f.bindings[s]);
                let hidden = other.map(|v| (b.spelling.clone(), v.label.clone()));
                let mut links = vec![];
                // Partition by the place at issue. The same binding
                // admits &r, &*r and &r.field at one cut.
                let mut direct = false;
                let mut indirect = false;
                let mut selected = false;
                for &k in &due {
                    let Action::Borrow {
                        access, ref field, ..
                    } = h.events[k].action
                    else {
                        bail!("missing issue at break");
                    };
                    selected |= field.is_some();
                    direct |= !access.through;
                    indirect |= access.through;
                }
                let line = if matches!(answer.state, State::Partial(_))
                    || selected
                    || (direct && indirect)
                {
                    blocked = due.iter().any(|&k| {
                        matches!(h.events[k].action, Action::Borrow { access, .. }
                        if access.kind == BorrowKind::Mutable)
                    });
                    self.record(
                        c,
                        history::Subject::root(slot),
                        name,
                        answer,
                        &due,
                        &until,
                        &mut links,
                    )?
                } else if answer.invalid.is_some() {
                    self.invalid(c, gap, answer, name, hidden, &mut links)?
                } else if !answer.demands.is_empty() {
                    let mut holders = vec![];
                    let mut restriction = Restriction::default();
                    let mut waiting = BTreeSet::new();
                    let mut dates = BTreeMap::<Id, Id>::new();
                    let mut exclusive = None;
                    for d in &answer.demands {
                        let l = &h.shared.loans[&d.issue];
                        let after = until[&d.issue].after;
                        let date = *h.through_use.get(&d.by).context("undated keeper")?;
                        let end = dates.entry(d.issue).or_insert(date);
                        *end = (*end).max(date);
                        ensure!(
                            l.owner == slot && d.issue < gap.cut && gap.cut <= after,
                            "wrong outstanding obligation"
                        );
                        let Action::Borrow { access, .. } = h.events[d.issue].action else {
                            bail!("not a loan")
                        };
                        if !holders.is_empty() || restriction.mutable.is_some() {
                            ensure!(access.through == restriction.through, "mixed targets");
                        }
                        restriction.through = access.through;
                        if access.kind == BorrowKind::Shared && self.indirect_reader(d)? {
                            restriction.indirect = true;
                        }
                        if access.kind != BorrowKind::Shared {
                            ensure!(
                                *exclusive.get_or_insert(d.issue) == d.issue,
                                "two mutable loans"
                            );
                            blocked = access.kind == BorrowKind::Mutable;
                        }
                        let label = match d.by {
                            Holder::Storage { .. } => bail!("storage cannot keep a loan alive"),
                            Holder::Named { slot: s, receipt } => {
                                let index = gap
                                    .active
                                    .binary_search(&s)
                                    .map_err(|_| anyhow::anyhow!("missing holder"))?;
                                let r = &h.shared.references[&receipt];
                                let Origin::Issue(head) = r.origin else {
                                    bail!("missing loan on holder")
                                };
                                ensure!(
                                    gap.slots[index].state == State::Full(receipt)
                                        && r.slot == s
                                        && self.keeps(head, d.issue),
                                    "wrong holder at gap"
                                );
                                let v = &f.bindings[s];
                                if access.kind == BorrowKind::Mutable
                                    && (head != d.issue || !matches!(v.ty, Kind::Mutable(_)))
                                {
                                    restriction.indirect = true;
                                }
                                links.push(v.token);
                                v.label.clone()
                            }
                            Holder::Argument { operand, call } => {
                                ensure!(
                                    operand < gap.cut && gap.cut < call,
                                    "argument outside call"
                                );
                                links.push(
                                    h.held
                                        .get(&(call, d.issue))
                                        .and_then(|v| {
                                            v.iter().find_map(|&(i, s)| (i == operand).then_some(s))
                                        })
                                        .context("unrelated argument")?,
                                );
                                if access.kind == BorrowKind::Mutable
                                    && (operand != d.issue
                                        || h.shared.forwarded.get(&operand).is_some_and(|steps| {
                                            steps.iter().any(|t| t.kind == BorrowKind::Shared)
                                        }))
                                {
                                    restriction.indirect = true;
                                }
                                let (name, path) = &c.calls[&call];
                                links.push(*path);
                                if !waiting.insert(call) {
                                    continue;
                                }
                                name.clone()
                            }
                        };
                        if access.kind == BorrowKind::Shared {
                            holders.push(label);
                        } else {
                            let (names, kind) =
                                restriction.mutable.get_or_insert((vec![], access.kind));
                            ensure!(*kind == access.kind, "inconsistent mutable access");
                            names.push(label);
                        }
                    }
                    // Each issue has to agree on its own, even where
                    // the sentence gives only the last of several ends.
                    for (issue, &date) in &dates {
                        let end = until[issue];
                        let usage = match end.by {
                            Holder::Storage { last, .. } => last,
                            Holder::Named { .. } | Holder::Argument { .. } => end.after,
                        };
                        ensure!(date == usage, "keepers disagree on the end of a borrow");
                    }
                    let last = *dates.values().max().context("missing last demand")?;
                    links.push(self.last_token(last)?);
                    ensure!(!blocked || holders.is_empty(), "incompatible loans");
                    Line::Borrowed {
                        restriction,
                        owner: name,
                        holders,
                        several: due.len() > 1,
                        until: h.events[last].row,
                        hidden,
                    }
                } else if let Some(current) = other {
                    let value = match answer.state {
                        State::Moved(i) => Hidden::Moved(h.events[i].row),
                        State::Full(_) => Hidden::Full,
                        State::Empty => Hidden::Empty,
                        State::Partial(_) => bail!("missing holes"),
                    };
                    Line::Shadow {
                        name,
                        value,
                        spelling: b.spelling.clone(),
                        by: current.label.clone(),
                    }
                } else {
                    match answer.state {
                        State::Empty => Line::Empty(name),
                        State::Partial(_) => bail!("missing holes"),
                        State::Moved(id) => Line::Lost {
                            name,
                            line: h.events[id].row,
                        },
                        State::Full(receipt) if reference(&b.ty) => {
                            self.reference(slot, receipt, &mut links)?
                        }
                        State::Full(_) => Line::Full(name, b.ty.clone()),
                    }
                };
                let claim = Claim::AtBreak(line, answer.permissions(slot, f.parameters));
                let mut word =
                    Sentence::at(Fact::Gap(i, slot), claim, b.token).to(other.map(|v| v.token));
                for site in links {
                    word = word.to(Some(site));
                }
                c.columns[slot].intervals.push(Interval {
                    first: gap.first,
                    last: gap.last,
                    state: if !matches!(answer.state, State::Full(_))
                        || answer.invalid.is_some()
                        || blocked
                    {
                        Access::None
                    } else if answer.hidden_by.is_some() {
                        Access::Hidden
                    } else if answer.exclusive {
                        Access::ReadWrite
                    } else {
                        Access::Read
                    },
                    word,
                });
            }
            ensure!(open.is_empty(), "loan without a live owner");
        }
        Ok(())
    }

    // Walk every family from the last sibling to the first, parents
    // before children. Reversing gives children before parents and
    // siblings in issue order. Traverse even a parent whose storage
    // ends early. Its children still belong to the same family.
    fn postorder(&self) -> Result<BTreeMap<Id, usize>> {
        let h = self.h;
        let mut children = BTreeMap::<_, Vec<Id>>::new();
        for (&issue, loan) in &h.shared.loans {
            let held = h.shared.arguments.get(&issue).and_then(|a| a.through);
            ensure!(
                held.is_none() || loan.parent.is_none(),
                "two parents for a release"
            );
            children
                .entry(loan.parent.or(held))
                .or_default()
                .push(issue);
        }
        let mut stack = children.remove(&None).unwrap_or_default();
        let mut visited = Vec::new();
        while let Some(k) = stack.pop() {
            visited.push(k);
            if let Some(branch) = children.remove(&Some(k)) {
                stack.extend(branch);
            }
        }
        ensure!(
            visited.len() == h.shared.loans.len(),
            "incomplete release order"
        );
        Ok(visited
            .into_iter()
            .rev()
            .enumerate()
            .map(|(i, k)| (k, i))
            .collect())
    }

    // Separate trace identity for each release, even when the final
    // obligation and several other events share a line.
    fn releases(&self, c: &mut Contract) -> Result<()> {
        let (h, f) = (self.h, self.f);
        if h.shared.ends.is_empty() {
            return Ok(());
        }
        let mut joined = BTreeSet::new();
        let mut ended = BTreeSet::new();
        let mut due = h.shared.ends.iter().peekable();
        let rank = self.postorder()?;
        let mut display: Vec<_> = h.shared.ends.iter().enumerate().collect();
        display.sort_by_key(|(_, e)| (e.after, rank[&e.issue]));
        c.release_rank.resize(display.len(), 0);
        for (position, (id, l)) in display.into_iter().enumerate() {
            c.release_rank[id] = position;
            // Charge every end on this operation, including simultaneous
            // ones, before asking which of the issues so far remain.
            while let Some(e) = due.next_if(|e| e.after <= l.after) {
                ensure!(ended.insert(e.issue), "duplicate end");
            }
            let k = l.issue;
            let row = h.events[l.after].row;
            let released = h.shared.loans[&k].place();
            let owner = c.places.column(released);
            let mut survivors = BTreeMap::new();
            // Several issues may survive. The name on the column
            // alone does not say which place remains borrowed.
            for (&other, loan) in h.shared.loans.range(..=l.after) {
                if loan.owner != released.slot || ended.contains(&other) {
                    continue;
                }
                let Action::Borrow { access, .. } = h.events[other].action else {
                    bail!("missing surviving issue")
                };
                survivors
                    .entry((loan.place(), access.through))
                    .or_insert(other);
            }
            let Action::Borrow { source, access, .. } = h.events[k].action else {
                bail!("issue")
            };
            ensure!(source.slot == released.slot, "wrong release owner");
            let selection = h.events[k].action.selection().map(|(_, s)| s);
            let (_, label, _) = c.operand(source, selection);
            let source_link =
                |word: Sentence| word.to(Some(source.token)).to(selection.map(|s| s.token));
            let still = if survivors.is_empty() {
                None
            } else if survivors.len() == 1
                && released.field.is_none()
                && survivors.keys().all(|(p, _)| p.field.is_none())
            {
                Some(if survivors.keys().next().unwrap().1 {
                    BorrowedPlace::Referent
                } else {
                    BorrowedPlace::Binding
                })
            } else {
                let mut objects = Vec::new();
                for ((place, through), other) in survivors {
                    let root = &f.bindings[place.slot].label;
                    let name = match h.events[other].action.selection() {
                        Some((_, s)) => format!("{root}.{}", s.spelling),
                        None if through => format!("what {root} points to"),
                        None => root.clone(),
                    };
                    objects.push(name);
                }
                Some(BorrowedPlace::Named(objects))
            };
            let last = self.last_token(l.after)?;
            let mut sign = vec![];
            let (word, from) = match l.by {
                Holder::Storage { slot, last } => {
                    ensure!(
                        slot == released.slot
                            && last > l.after
                            && access.through
                            && matches!(h.events[l.after].action,Action::Retire {slot:s} if s==slot),
                        "false storage end"
                    );
                    continue;
                }
                Holder::Named { slot: s, receipt } => {
                    let r = &h.shared.references[&receipt];
                    let Origin::Issue(head) = r.origin else {
                        bail!("missing final holder")
                    };
                    ensure!(r.slot == s && self.keeps(head, k), "bad release endpoints");
                    let claim = Claim::Release {
                        access: access.named(selection.is_some()),
                        still,
                        last: f.bindings[s].label.clone(),
                        line: row,
                        owner: label,
                    };
                    let word = source_link(Sentence::at(Fact::Release(id), claim, last));
                    let sender = &mut c.columns[s];
                    let after = if matches!(h.events[l.after].action,Action::Read{source,mode:Mode::Move,..} if source.slot==s)
                    {
                        Access::None
                    } else {
                        sender.full
                    };
                    sender.add(l.after, row, word.clone(), after);
                    (word, Some(Subject::Slot(s)))
                }
                Holder::Argument { operand, call } => {
                    ensure!(
                        matches!(h.events[l.after].action,Action::Complete{call:c} if c==call),
                        "wrong call end"
                    );
                    let (name, path) = &c.calls[&call];
                    let claim = Claim::Returned {
                        access: access.named(selection.is_some()),
                        still: still.clone(),
                        call: name.clone(),
                        owner: label,
                    };
                    let mut word = source_link(Sentence::at(Fact::Release(id), claim, last));
                    let Action::Call { args, format, .. } = &h.events[call].action else {
                        bail!("caller")
                    };
                    let saved = h.held.get(&(call, k)).context("no holding argument")?;
                    for &(_, site) in saved {
                        word = word.to(Some(site));
                    }
                    ensure!(
                        saved.last().is_some_and(|a| a.0 == operand),
                        "last saved operand"
                    );
                    if k == operand {
                        ensure!(k < l.after, "return before argument");
                        let between = k + 1..=l.after;
                        // Read the operand numbers in order. Their checked
                        // transfers must account for the whole run, even
                        // if an input was copied through a pointer.
                        let inputs = args.iter().filter_map(|arg| match *arg {
                            Input::From(i) if i >= k => Some(i),
                            _ => None,
                        });
                        let run = k..l.after;
                        if (access.kind == BorrowKind::Shared || k + 1 == l.after)
                            && inputs.eq(run.clone())
                            && run.clone().all(|i| c.column_input(i, call, row).is_some_and(|t| !t.moves))
                            // A last read of q can end another loan on
                            // that very input. Ends at this return are
                            // simultaneous, all earlier ones are separate.
                            && !h.shared.ends.iter().any(|e| run.contains(&e.after))
                            && !h.closes.iter().any(|c| between.contains(&c.cut))
                            && !h.gaps.iter().any(|g| between.contains(&g.cut))
                        {
                            let both = Fact::Direct(k, id);
                            let tr = c.transfers.get_mut(&k).context("no direct argument")?;
                            ensure!(tr.to == Subject::Call(call), "wrong direct argument");
                            let dot = c.columns[owner]
                                .changes
                                .iter_mut()
                                .find(|d| d.order == k)
                                .context("no borrow dot")?;
                            for word in [&mut tr.word, &mut dot.words[0]] {
                                if let Claim::CallBorrow {
                                    still: r, joined, ..
                                } = &mut word.claim
                                {
                                    *r = still.clone();
                                    *joined = true;
                                } else {
                                    bail!("missing direct borrow");
                                }
                                word.fact = both;
                            }
                            joined.insert(id);
                            continue;
                        }
                    }
                    if selection.is_some() && format.is_some() {
                        // Trace all three ways a formatter can retain
                        // an earlier field loan. A new projected address
                        // carries its parent. A shared projection carries
                        // its existing issue. Formatting the pointer
                        // itself needs an address and its contents.
                        let waiting = h
                            .shared
                            .arguments
                            .get(&operand)
                            .context("missing format address")?;
                        ensure!(waiting.call == call, "wrong format operand");
                        if k == operand {
                            ensure!(waiting.issue==k && waiting.through.is_none()
                                && args.iter().any(|input|matches!(input,Input::From(i) if *i>k && matches!(h.events[*i].action,Action::Call{..}))),
                                "unaccounted interval after field operand");
                        } else {
                            let (receipt, head) = match h.events[operand].action {
                                Action::Borrow {
                                    field: None,
                                    receipt,
                                    access,
                                    ..
                                } if access.direct_shared() && waiting.issue == operand => {
                                    (receipt, waiting.through)
                                }
                                Action::Borrow {
                                    field: Some(_),
                                    receipt,
                                    access,
                                    ..
                                } if access.through
                                    && access.kind == BorrowKind::Shared
                                    && waiting.issue == operand
                                    && waiting.through.is_none() =>
                                {
                                    (receipt, h.shared.loans[&operand].parent)
                                }
                                Action::Read {
                                    receipt,
                                    mode: Mode::Share,
                                    field: Some(_),
                                    ..
                                } if waiting.through.is_none() => (receipt, Some(waiting.issue)),
                                _ => bail!("different formatting route"),
                            };
                            let head = head.context("missing field loan through pointer")?;
                            ensure!(
                                h.shared
                                    .references
                                    .get(&receipt)
                                    .is_some_and(|r| r.origin == Origin::Issue(head))
                                    && self.keeps(head, k),
                                "pointer does not keep the field loan"
                            );
                        }
                    }
                    if k == operand && access.kind == BorrowKind::Shared {
                        (word, None)
                    } else {
                        sign.push(Sentence::at(
                            Fact::Function(call),
                            Claim::Function(name.clone()),
                            *path,
                        ));
                        (word, Some(Subject::Call(call)))
                    }
                }
            };
            let x = &mut c.columns[owner];
            x.add(l.after, row, word.clone(), x.full);
            if let Some(from) = from {
                c.transfers.insert(
                    h.events.len() + id,
                    Transfer {
                        row,
                        from,
                        to: Subject::Slot(owner),
                        moves: false,
                        word,
                        sign,
                    },
                );
            }
        }
        // Geometry checks joined loans through the height of the
        // last argument. Other loans restrict the whole stroke.
        for (id, l) in h.shared.ends.iter().enumerate() {
            if joined.contains(&id) {
                continue;
            }
            let k = l.issue;
            let owner = h.shared.loans[&k].owner;
            // The full prefix check at measured heights handles
            // these separately, including the other family axes.
            if c.places.families.contains_key(&owner) {
                continue;
            }
            for mark in &mut c.columns[owner].changes {
                // When multiple loans end at one return, only the
                // final end dot can restore write access.
                let still_waiting = mark.order == l.after
                    && matches!(mark.words[0].fact,Fact::Release(other) if c.release_rank[other] < c.release_rank[id]);
                if (k..l.after).contains(&mark.order) || still_waiting {
                    ensure!(
                        matches!(mark.after, Some(Access::Read | Access::ReadWrite)),
                        "move during a borrow"
                    );
                    mark.after = Some(
                        if matches!(h.events[k].action,Action::Borrow {access,..} if access.kind==BorrowKind::Mutable)
                        {
                            Access::None
                        } else {
                            Access::Read
                        },
                    );
                }
            }
        }
        Ok(())
    }
}
