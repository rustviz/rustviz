//! A keeper can name an ancestor of the address it holds. Derive
//! that relation once from the actual suppliers. Then read the
//! releases and the intervals between them as separate obligations.
mod lifetime;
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
            Action::Borrow { source, .. } => source.token,
            Action::Build { ref shape, .. } => shape.head,
            Action::Lend { site, .. } => site,
            Action::Call { path, .. } => path,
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
        let target = match r.origin {
            Origin::Parameter(s) => {
                let (Kind::Shared(base) | Kind::Mutable(base)) = &f.bindings[s].ty else {
                    bail!("not a reference input")
                };
                links.push(f.bindings[s].token);
                Referent::External(base.clone())
            }
            Origin::Literal => Referent::Literal,
            Origin::Issue(k) => {
                let root = *self
                    .h
                    .paths
                    .get(&k)
                    .and_then(|path| path.first())
                    .context("no issue")?;
                let v = &f.bindings[h.shared.loans[&root].owner];
                links.push(v.token);
                match &v.ty {
                    Kind::Mutable(base) => Referent::External(base.clone()),
                    _ => Referent::Local(v.label.clone()),
                }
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
            let mut carried = false;
            for receipt in receipts {
                let s = h
                    .shared
                    .references
                    .get(receipt)
                    .map(|r| r.slot)
                    .or_else(|| match h.shared.enclosed.get(receipt)?.by {
                        Holder::Named { slot, .. } => Some(slot),
                        _ => None,
                    })
                    .context("unnamed earlier reader")?;
                if let Some(r) = h.shared.references.get(receipt) {
                    if let Origin::Issue(k) = r.origin {
                        if h.shared.loans[&k].owner == loan.owner {
                            issues.insert(k);
                        }
                    }
                }
                if let Some(held) = h.shared.enclosed.get(receipt) {
                    carried = true;
                    for &k in &held.issues {
                        if h.shared.loans[&k].owner == loan.owner
                            && k < id
                            && h.shared.ends.iter().any(|e| e.issue == k && e.after > id)
                        {
                            issues.insert(k);
                        }
                    }
                }
                holders.push(f.bindings[s].label.clone());
                links.push(f.bindings[s].token);
            }
            let names = Readers {
                holders,
                loans: issues.len(),
                carried,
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
                for (&source, held) in h.shared.enclosed.range(..at) {
                    if held.last <= at || !held.issues.contains(&end.issue) {
                        continue;
                    }
                    match held.by {
                        Holder::Element { build, .. } => {
                            calls.insert(build);
                        }
                        Holder::Named { slot, .. } if h.named_after(source, at) => {
                            names.insert(slot);
                        }
                        _ => {}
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
                    waiting: calls
                        .iter()
                        .map(|i| {
                            c.builds
                                .get(i)
                                .map(|s| s.label.clone())
                                .unwrap_or_else(|| c.calls[i].0.clone())
                        })
                        .collect(),
                },
                base.token,
            );
            links.extend(names.iter().map(|&s| f.bindings[s].token));
            for id in calls {
                links.push(self.last_token(id)?);
            }
            for link in links {
                word = word.to(Some(link))
            }
            out.insert(s, word);
        }
        Ok(out)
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
                    let barrier = h.shared.blocked.get(&receipt).filter(|b| b.cause == lost);
                    let issue = if let Some(b) = barrier {
                        ensure!(
                            h.shared.enclosed[&receipt].issues.contains(&b.issue),
                            "missing lifetime source"
                        );
                        b.issue
                    } else {
                        let r = h
                            .shared
                            .references
                            .get(&receipt)
                            .context("missing reference")?;
                        let Origin::Issue(head) = r.origin else {
                            bail!("expired external reference")
                        };
                        let issue = r.ancestor.unwrap_or(head);
                        ensure!(
                            r.lost == Some(lost) && self.keeps(head, issue),
                            "wrong cause of expiry"
                        );
                        issue
                    };
                    let barred = |at: Id| barrier.and_then(|b| b.bridge).unwrap_or(at) < gap.cut;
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
                            (Why::Move, h.events[k].row, false)
                        }
                        Loss::Replace(k) => {
                            let (row, target) = c.assignment(h, k)?;
                            ensure!(target.slot == x, "wrong replacement");
                            let source = h.shared.loans[&issue].receipt;
                            let same = match h.events[k].action {
                                Action::DropThrough { target, receipt } => {
                                    initial.through && target.slot == x && receipt == source
                                }
                                Action::Store { receipt, .. } => {
                                    initial.through && receipt == source
                                }
                                Action::Drop {
                                    value,
                                    cause: Cause::Replace(s),
                                } => {
                                    !initial.through
                                        && drops(&owner.ty)
                                        && s == x
                                        && value == source
                                }
                                Action::Write { .. } => !initial.through && !drops(&owner.ty),
                                _ => false,
                            };
                            ensure!(same, "wrong replaced value");
                            links.push(target.token);
                            let through = matches!(
                                h.events[k].action,
                                Action::Store { .. } | Action::DropThrough { .. }
                            );
                            (Why::Assignment, row, through)
                        }
                        Loss::Borrow(k) | Loss::SharedBorrow(k) | Loss::Reservation(k) => {
                            let Action::Borrow { source, access, .. } = h.events[k].action else {
                                bail!("missing borrow");
                            };
                            ensure!(
                                source.slot == x && issue < k && barred(k),
                                "wrong conflicting issue"
                            );
                            let why = match (lost, access.kind) {
                                (Loss::Borrow(_), BorrowKind::Mutable) => Why::Borrow,
                                (Loss::SharedBorrow(_), BorrowKind::Shared)
                                    if initial.kind == BorrowKind::Mutable =>
                                {
                                    Why::SharedBorrow
                                }
                                (Loss::Reservation(_), BorrowKind::Reserved)
                                    if initial.kind == BorrowKind::Mutable =>
                                {
                                    Why::Reservation
                                }
                                _ => bail!("compatible loans"),
                            };
                            // Read the date from the bytes of the
                            // conflicting name, even inside a template.
                            let line = file.lines.partition_point(|&p| p <= source.token.start);
                            ensure!(line == source.token.first, "wrong borrow link");
                            links.push(source.token);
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
                                    && barred(k),
                                "compatible read"
                            );
                            links.push(source.token);
                            (
                                Why::Read,
                                h.events[k].row,
                                matches!(h.events[k].action, Action::Load { .. }),
                            )
                        }
                        Loss::Update(k) => {
                            let (Action::Write {
                                target,
                                input: Input::Computed(id),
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
                                    && barred(k)
                                    && matches!(h.events[id-1].action,Action::Read{source,mode:Mode::Update,..} | Action::Load{source,implicit:true,..} if source==target),
                                "different compound store"
                            );
                            links.push(target.token);
                            (
                                Why::Update,
                                h.events[k].row,
                                matches!(h.events[k].action, Action::Store { .. }),
                            )
                        }
                        Loss::Activation(call) => {
                            let mut ends=h.shared.ends.iter().filter(|e|matches!(e.by,Holder::Argument {call:c,..} if c==call) &&
                                matches!(h.events[e.issue].action,Action::Borrow {source,access,..} if source.slot==x && access.kind==BorrowKind::Reserved));
                            let reserved = ends.next().context("missing activation")?;
                            let after = reserved.after;
                            ensure!(
                                ends.next().is_none()
                                    && barred(after)
                                    && matches!(h.events[after].action,Action::Complete { call:c } if c==call),
                                "wrong activation"
                            );
                            let path = self.last_token(after)?;
                            links.push(path);
                            let Action::Borrow { source, access, .. } =
                                h.events[reserved.issue].action
                            else {
                                bail!("missing receiver");
                            };
                            let date = h.events[after].row;
                            let call = (path.first < date || source.token.first < date)
                                .then(|| c.calls[&call].0.clone());
                            (Why::Activation(call), date, access.through)
                        }
                        Loss::Close(s) => {
                            ensure!(s == x, "wrong end of storage");
                            links.push(end_token(file, owner.scope, "}")?);
                            (Why::End, owner.scope.last, false)
                        }
                    };
                    Line::Invalid {
                        carried: barrier.is_some(),
                        through,
                        name,
                        owner: owner.label.clone(),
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
                        let date = h.date(d).context("undated keeper")?;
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
                        restriction.carried |= h
                            .shared
                            .enclosed
                            .values()
                            .any(|p| p.by == d.by && p.issues.contains(&d.issue));
                        let label = match d.by {
                            Holder::Storage { .. } => bail!("storage cannot keep a loan alive"),
                            Holder::Element { operand, build } => {
                                let saved = h
                                    .shared
                                    .enclosed
                                    .get(&operand)
                                    .context("unsaved position")?;
                                ensure!(
                                    saved.by == d.by
                                        && operand < gap.cut
                                        && gap.cut <= build
                                        && saved.issues.contains(&d.issue),
                                    "wrong position at gap"
                                );
                                if access.kind == BorrowKind::Mutable {
                                    restriction.indirect = true;
                                }
                                links.extend([self.last_token(operand)?, self.last_token(build)?]);
                                if !waiting.insert(build) {
                                    continue;
                                }
                                c.builds
                                    .get(&build)
                                    .context("no waiting assembly")?
                                    .label
                                    .clone()
                            }
                            Holder::Named { slot: s, receipt } => {
                                let index = gap
                                    .active
                                    .binary_search(&s)
                                    .map_err(|_| anyhow::anyhow!("missing holder"))?;
                                let direct =
                                    h.shared.references.get(&receipt).and_then(|r| {
                                        match r.origin {
                                            Origin::Issue(k) if r.slot == s => Some(k),
                                            _ => None,
                                        }
                                    });
                                ensure!(
                                    gap.slots[index].state == State::Full(receipt)
                                        && (direct.is_some_and(|head| self.keeps(head, d.issue))
                                            || h.shared
                                                .enclosed
                                                .get(&receipt)
                                                .is_some_and(
                                                    |p| p.by == d.by && p.issues.contains(&d.issue)
                                                )),
                                    "wrong holder at gap"
                                );
                                if !waiting.insert(receipt) {
                                    continue;
                                }
                                let v = &f.bindings[s];
                                if access.kind == BorrowKind::Mutable
                                    && (direct != Some(d.issue)
                                        || !matches!(v.ty, Kind::Mutable(_)))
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
                            Holder::Named { .. }
                            | Holder::Argument { .. }
                            | Holder::Element { .. } => end.after,
                        };
                        ensure!(date == usage, "keepers disagree on the end of a borrow");
                    }
                    let last = *dates.values().max().context("missing last demand")?;
                    if let Some(slot) = lifetime::via(h, &answer.demands) {
                        links.push(f.bindings[slot].token);
                        restriction.element_lifetime = Some(f.bindings[slot].label.clone());
                    }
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
            let mut sign = vec![];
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
                Holder::Element { operand, build } => {
                    let record = h
                        .shared
                        .enclosed
                        .get(&operand)
                        .context("missing saved input")?;
                    ensure!(
                        record.by == l.by && record.issues.contains(&k) && build == l.after,
                        "wrong assembly end"
                    );
                    let number = c
                        .builds
                        .get(&build)
                        .context("unnumbered assembly end")?
                        .number;
                    let claim = Claim::AssemblyEnd {
                        number,
                        owner: label,
                        access,
                        still,
                    };
                    let word = Sentence::at(Fact::Release(id), claim, last).to(Some(source.token));
                    (word, Some(Subject::Build(build, number)))
                }
                Holder::Named { slot: s, receipt } => {
                    let direct = h.shared.references.get(&receipt).is_some_and(|r| {
                        r.slot == s && matches!(r.origin,Origin::Issue(head) if self.keeps(head,k))
                    });
                    let whole = h
                        .shared
                        .enclosed
                        .get(&receipt)
                        .is_some_and(|v| v.by == l.by && v.issues.contains(&k));
                    ensure!(direct || whole, "bad release endpoints");
                    let claim = Claim::Release {
                        access,
                        still,
                        last: f.bindings[s].label.clone(),
                        date: h.release_date(receipt, l.after)?,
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
                    let (name, path) = &c.calls[&call];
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
