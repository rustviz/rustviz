//! A keeper can name an ancestor of the address it holds. Derive
//! that relation once from the actual suppliers. Then read the
//! releases and the intervals between them as separate obligations.
use super::*;
use crate::steps::words::{BorrowedPlace, Line, Readers};

struct Loans<'a> {
    h: &'a Facts<'a>,
    f: &'a Function,
    file: &'a File,
}

impl Contract {
    pub(super) fn loans(
        &mut self,
        file: &File,
        f: &Function,
        h: &Facts<'_>,
    ) -> Result<BTreeMap<Slot, Sentence>> {
        let loans = Loans { h, f, file };
        loans.releases(self)?;
        loans.gaps(self)?;
        loans.stretches(self)?;
        loans.reservations(self)?;
        loans.storage(self)
    }
}

impl Loans<'_> {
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
        let target = if r.origin == Origin::Literal {
            Referent::Literal
        } else {
            let s = *h.targets.get(&receipt).context("missing address")?;
            let v = &f.bindings[s];
            links.push(v.token);
            match &v.ty {
                Kind::Shared(base) | Kind::Mutable(base) if s < f.parameters => {
                    Referent::External(base.clone())
                }
                Kind::Value(_) => Referent::Local(v.label.clone()),
                _ => bail!("reference lacks an incoming or local object"),
            }
        };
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
            let mut holders = Vec::new();
            let mut links = Vec::new();
            for receipt in receipts {
                let r = &h.shared.references[receipt];
                let Origin::Issue(issue) = r.origin else {
                    bail!("wrong reader")
                };
                issues.insert(issue);
                holders.push(f.bindings[r.slot].label.clone());
                links.push(f.bindings[r.slot].token);
            }
            let names = Readers {
                holders,
                loans: issues.len(),
            };
            let tr = c.transfers.get_mut(&id).context("missing reservation")?;
            let dot = c.columns[loan.owner]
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
            let mut roots = BTreeSet::new();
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
                for (&(call, issue), inputs) in &h.held {
                    if issue == end.issue && at < call && inputs.iter().any(|&(k, _)| k < at) {
                        calls.insert(call);
                    }
                }
                let root = h.paths[&end.issue][0];
                roots.insert(h.shared.loans[&root].owner);
                for (&receipt, r) in h.shared.references.range(..at) {
                    if let Origin::Issue(head) = r.origin {
                        if h.named_after(receipt, at) && self.keeps(head, end.issue) {
                            names.insert(r.slot);
                        }
                    }
                }
            }
            ensure!(roots.len() == 1, "different roots behind one pointer");
            let base = &f.bindings[roots.pop_first().unwrap()];
            let owner = match base.ty {
                Kind::Mutable(_) => None,
                _ => Some(base.label.clone()),
            };
            let held = names.iter().map(|&s| f.bindings[s].label.clone()).collect();
            let mut word = Sentence::at(
                Fact::Storage(first, ids.len()),
                Claim::Survives {
                    owner,
                    held,
                    waiting: calls.iter().map(|i| c.calls[i].0.clone()).collect(),
                },
                base.token,
            );
            links.extend(names.iter().map(|&s| f.bindings[s].token));
            links.extend(calls.iter().map(|i| c.calls[i].1));
            for link in links {
                word = word.to(Some(link))
            }
            out.insert(s, word);
        }
        Ok(out)
    }

    fn conflict(
        &self,
        c: &Contract,
        receipt: Id,
        lost: Loss,
        cut: Id,
        links: &mut Vec<Site>,
    ) -> Result<(String, Why, usize, bool)> {
        let (h, f, file) = (self.h, self.f, self.file);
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
        let (cause, site, through, row) = match lost {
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
                (Why::Move, source.token, false, h.events[k].row)
            }
            Loss::Replace(k) => {
                let (row, target) = c.assignment(h, k)?;
                ensure!(target.slot == x, "wrong replacement");
                let source = h.shared.loans[&issue].receipt;
                let same = match h.events[k].action {
                    Action::DropThrough { target, receipt } => {
                        initial.through && target.slot == x && receipt == source
                    }
                    Action::Store { receipt, .. } => initial.through && receipt == source,
                    Action::Drop {
                        value,
                        cause: Cause::Replace(s),
                    } => !initial.through && drops(&owner.ty) && s == x && value == source,
                    Action::Write { .. } => !initial.through && !drops(&owner.ty),
                    _ => false,
                };
                ensure!(same, "wrong replaced value");
                let through = matches!(
                    h.events[k].action,
                    Action::Store { .. } | Action::DropThrough { .. }
                );
                (Why::Assignment, target.token, through, row)
            }
            Loss::Borrow(k) | Loss::SharedBorrow(k) | Loss::Reservation(k) => {
                let Action::Borrow { source, access, .. } = h.events[k].action else {
                    bail!("missing borrow");
                };
                ensure!(
                    source.slot == x && issue < k && k < cut,
                    "wrong conflicting issue"
                );
                let why = match (lost, access.kind) {
                    (Loss::Borrow(_), BorrowKind::Mutable) => Why::Borrow,
                    (Loss::SharedBorrow(_), BorrowKind::Shared)
                        if initial.kind == BorrowKind::Mutable =>
                    {
                        if source.token.first == h.events[k].row {
                            Why::SharedBorrow
                        } else {
                            let call = h.shared.arguments.get(&k).context("missing call")?.call;
                            ensure!(
                                matches!(
                                    h.events[call].action,
                                    Action::Call {
                                        format: Some(_),
                                        ..
                                    }
                                ) && matches!(h.events[call-1].action, Action::Complete {call: id} if id == call)
                                    && h.events[call - 1].row == h.events[k].row,
                                "missing grouped return"
                            );
                            Why::Formatting
                        }
                    }
                    (Loss::Reservation(_), BorrowKind::Reserved)
                        if initial.kind == BorrowKind::Mutable =>
                    {
                        Why::Reservation
                    }
                    _ => bail!("compatible loans"),
                };
                (why, source.token, access.through, h.events[k].row)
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
                    initial.kind == BorrowKind::Mutable && source.slot == x && issue < k && k < cut,
                    "compatible read"
                );
                (
                    Why::Read,
                    source.token,
                    matches!(h.events[k].action, Action::Load { .. }),
                    h.events[k].row,
                )
            }
            Loss::Update(k) => {
                let (Action::Write {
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
                        && k < cut
                        && matches!(h.events[id-1].action,Action::Read{source,mode:Mode::Update,..} | Action::Load{source,implicit:true,..} if source==target),
                    "different compound store"
                );
                (
                    Why::Update,
                    target.token,
                    matches!(h.events[k].action, Action::Store { .. }),
                    c.assignment(h, k)?.0,
                )
            }
            Loss::Activation(call) => {
                let mut ends=h.shared.ends.iter().filter(|e|matches!(e.by,Holder::Argument {call:c,..} if c==call) &&
                                matches!(h.events[e.issue].action,Action::Borrow {source,access,..} if source.slot==x && access.kind==BorrowKind::Reserved));
                let reserved = ends.next().context("missing activation")?;
                let after = reserved.after;
                ensure!(
                    ends.next().is_none()
                        && after < cut
                        && matches!(h.events[after].action,Action::Complete { call:c } if c==call),
                    "wrong activation"
                );
                let path = self.last_token(after)?;
                let Action::Borrow { source, access, .. } = h.events[reserved.issue].action else {
                    bail!("missing receiver");
                };
                let date = h.end(after)?;
                let call = (path.first < date || source.token.first < date)
                    .then(|| c.calls[&call].0.clone());
                (Why::Activation(call), path, access.through, date)
            }
            Loss::Close(s) => {
                ensure!(s == x, "wrong end of storage");
                (
                    Why::End,
                    end_token(file, owner.scope, "}")?,
                    false,
                    owner.scope.last,
                )
            }
        };
        let line = file.lines.partition_point(|&p| p <= site.start);
        ensure!(line == site.first, "wrong conflict link");
        links.push(site);
        Ok((owner.label.clone(), cause, row, through))
    }

    // The last demand can be later than the close of the pointer
    // through which the object was borrowed. Read its actual token.
    fn stretches(&self, c: &mut Contract) -> Result<()> {
        use crate::steps::words::Stretch;
        let (h, f) = (self.h, self.f);
        for end in &h.shared.ends {
            let i = end.issue;
            let Action::Borrow { source, access, .. } = h.events[i].action else {
                bail!("issue without a borrow")
            };
            let slot = h.shared.loans[&i].owner;
            ensure!(slot == source.slot, "wrong owner of a loan");
            let last = match end.by {
                Holder::Storage { slot: s, last } => {
                    ensure!(slot == s && last > end.after, "no surviving demand");
                    last
                }
                _ => end.after,
            };
            let detail = match access.kind {
                BorrowKind::Shared | BorrowKind::Mutable => Stretch::Borrow {
                    access,
                    until: h.end(last)?,
                },
                BorrowKind::Reserved => {
                    let saved = h
                        .shared
                        .arguments
                        .get(&i)
                        .context("reservation without a call")?;
                    let (call, _) = c.calls.get(&saved.call).context("unknown reservation")?;
                    Stretch::Reserved {
                        through: access.through,
                        call: call.clone(),
                    }
                }
            };
            let word = Sentence::at(
                Fact::Between(slot, i),
                Claim::Between(f.bindings[slot].label.clone(), detail),
                source.token,
            )
            .to(Some(self.last_token(last)?));
            ensure!(
                c.loans_inside.insert(i, word).is_none(),
                "duplicate loan date"
            );
        }
        for (&id, r) in &h.shared.references {
            let Some(lost) = r.lost else { continue };
            let mut links = vec![];
            let (_, cause, line, _) = self.conflict(c, id, lost, h.events.len(), &mut links)?;
            let b = &f.bindings[r.slot];
            let mut word = Sentence::at(
                Fact::Between(r.slot, id),
                Claim::Between(b.label.clone(), Stretch::Conflict(cause, line)),
                b.token,
            );
            for site in links {
                word = word.to(Some(site));
            }
            ensure!(
                c.conflicts.insert(r.slot, word).is_none(),
                "two reference versions"
            );
        }
        Ok(())
    }

    fn gaps(&self, c: &mut Contract) -> Result<()> {
        let (h, f, file) = (self.h, self.f, self.file);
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
                let mut blocked = false;
                let other = answer.hidden_by.map(|s| &f.bindings[s]);
                let hidden = other.map(|v| (b.spelling.clone(), v.label.clone()));
                let mut links = vec![];
                let line = if let Some(lost) = answer.invalid {
                    let State::Full(receipt) = answer.state else {
                        bail!("empty reference")
                    };
                    let (owner, cause, date, through) =
                        self.conflict(c, receipt, lost, gap.cut, &mut links)?;
                    Line::Invalid {
                        through,
                        name,
                        owner,
                        cause,
                        line: date,
                        hidden,
                    }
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
                        until: h.end(last)?,
                        hidden,
                    }
                } else if let Some(current) = other {
                    let value = match answer.state {
                        State::Moved(i) => Hidden::Moved(h.moved(i)?),
                        State::Full(_) => Hidden::Full,
                        State::Empty => Hidden::Empty,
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
                        State::Moved(id) => Line::Lost {
                            name,
                            line: h.moved(id)?,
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
                if let Some(end) = gap.inline {
                    let token = file
                        .range(end.checked_sub(1).context("no terminator")?, end)
                        .context("bad inline edit")?;
                    ensure!(
                        matches!(fragment(file, token), Some(";" | "}")),
                        "incomplete item"
                    );
                    word = word.to(Some(token));
                }
                c.columns[slot].intervals.push(Interval {
                    inline: gap.inline,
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
            let owner = h.shared.loans[&k].owner;
            // Several issues may survive. The name on the column
            // alone does not say which place remains borrowed.
            let mut still = None;
            for (&other, loan) in h.shared.loans.range(..=l.after) {
                if loan.owner != owner || ended.contains(&other) {
                    continue;
                }
                let Action::Borrow { access, .. } = h.events[other].action else {
                    bail!("missing surviving issue")
                };
                let place = if access.through {
                    BorrowedPlace::Referent
                } else {
                    BorrowedPlace::Binding
                };
                ensure!(
                    *still.get_or_insert(place) == place,
                    "two different places still borrowed"
                );
            }
            let Action::Borrow { source, access, .. } = h.events[k].action else {
                bail!("issue")
            };
            ensure!(source.slot == owner, "wrong release owner");
            let last = self.last_token(l.after)?;
            let label = f.bindings[owner].label.clone();
            let (word, from) = match l.by {
                Holder::Storage { slot, last } => {
                    ensure!(
                        slot == owner
                            && last > l.after
                            && access.through
                            && matches!(h.events[l.after].action,Action::Retire {slot:s} if s==owner),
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
                        access,
                        still,
                        last: f.bindings[s].label.clone(),
                        line: h.end(l.after)?,
                        owner: label,
                    };
                    let word = Sentence::at(Fact::Release(id), claim, last).to(Some(source.token));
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
                    let (name, _) = &c.calls[&call];
                    let claim = Claim::Returned {
                        access,
                        still,
                        call: name.clone(),
                        owner: label,
                    };
                    let mut word =
                        Sentence::at(Fact::Release(id), claim, last).to(Some(source.token));
                    let Action::Call { args, .. } = &h.events[call].action else {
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
                                    *r = still;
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
                    if k == operand && access.kind == BorrowKind::Shared {
                        (word, None)
                    } else {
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
