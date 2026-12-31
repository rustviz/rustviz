//! A keeper can name an ancestor of the address it holds. Derive
//! that relation once from the actual suppliers. Then read the
//! releases and the intervals between them as separate obligations.
use super::*;
use crate::steps::words::Readers;

struct Loans<'a> {
    h: &'a History,
    f: &'a Function,
    grid: &'a Grid,
    file: &'a File,
    // Root first, strictly increasing in issue order.
    paths: BTreeMap<Id, Vec<Id>>,
}

impl Contract {
    pub(super) fn loans(
        &mut self,
        file: &File,
        f: &Function,
        h: &History,
        grid: &Grid,
    ) -> Result<BTreeMap<Slot, Sentence>> {
        let mut paths = BTreeMap::<Id, Vec<Id>>::new();
        for (&k, loan) in &h.shared.loans {
            let Action::Borrow {
                source,
                access,
                receipt,
            } = h.events[k].action
            else {
                bail!("missing borrower")
            };
            ensure!(
                loan.owner == source.slot && loan.receipt == receipt,
                "wrong base"
            );
            let parent = if access.through {
                let r = h
                    .shared
                    .references
                    .get(&receipt)
                    .context("missing reborrow supplier")?;
                ensure!(
                    r.slot == source.slot && matches!(f.bindings[r.slot].ty, Kind::Mutable(_)),
                    "wrong pointer"
                );
                match r.origin {
                    Origin::Issue(id) => Some(id),
                    Origin::Parameter(_) => None,
                    Origin::Literal => bail!("reborrow from literal"),
                }
            } else {
                None
            };
            ensure!(loan.parent == parent, "wrong loan ancestry");
            let mut path = match parent {
                None => vec![],
                Some(id) => paths.get(&id).context("no prior parent")?.clone(),
            };
            path.push(k);
            paths.insert(k, path);
        }
        let loans = Loans {
            h,
            f,
            grid,
            file,
            paths,
        };
        loans.arguments(self)?;
        loans.releases(self)?;
        loans.gaps(self)?;
        let last = loans.last_reads();
        loans.reservations(self, &last)?;
        loans.storage(self, &last)
    }
}

impl Loans<'_> {
    fn keeps(&self, head: Id, issue: Id) -> bool {
        self.paths
            .get(&head)
            .is_some_and(|p| p.binary_search(&issue).is_ok())
    }

    // Charge every call operand once, including each use of a copy.
    // Reconstruct the original saved value from the actual event and
    // expand its ancestry using the source of each reborrow above.
    fn arguments(&self, c: &mut Contract) -> Result<()> {
        let h = self.h;
        let mut expected = BTreeMap::new();
        for (call, e) in h.events.iter().enumerate() {
            let Action::Call { args, format, .. } = &e.action else {
                continue;
            };
            for input in args {
                let Input::From(id) = *input else { continue };
                ensure!(id < call, "argument position");
                let (source, receipt, address) = match h.events[id].action {
                    Action::Borrow {
                        source, receipt, ..
                    } => (source, receipt, true),
                    Action::Read {
                        source,
                        receipt,
                        mode: Mode::Copy | Mode::Share | Mode::Move,
                    } => (source, receipt, false),
                    _ => continue,
                };
                let underlying = match h.shared.references.get(&receipt) {
                    Some(r) => {
                        ensure!(r.slot == source.slot, "argument receipt");
                        match r.origin {
                            Origin::Issue(i) => Some(i),
                            _ => None,
                        }
                    }
                    None => None,
                };
                let (issue, through) = if address {
                    // A reborrow's base is already on its path. Only
                    // formatting holds the slot AND its pointer value.
                    (id, format.as_ref().and(underlying))
                } else if let Some(i) = underlying {
                    (i, None)
                } else {
                    continue;
                };
                let saved = history::Waiting {
                    issue,
                    through,
                    call,
                };
                ensure!(expected.insert(id, saved).is_none(), "repeated argument");
                for head in std::iter::once(issue).chain(through) {
                    for &loan in self.paths.get(&head).context("missing argument ancestry")? {
                        c.held
                            .entry((call, loan))
                            .or_default()
                            .push((id, source.token));
                    }
                }
            }
        }
        ensure!(expected == h.shared.arguments, "held operands");
        Ok(())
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

    fn reference(&self, slot: Slot, receipt: Id, links: &mut Vec<Site>) -> Result<Claim> {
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
            Claim::MutableReference(b.label.clone(), target)
        } else {
            Claim::Reference(b.label.clone(), target)
        })
    }

    // Last use of each installed pointer, before considering any
    // copies already saved as arguments. A delayed installation
    // cannot turn a future receipt into a current holder.
    fn last_reads(&self) -> BTreeMap<Id, Id> {
        let mut last = BTreeMap::new();
        for (at, event) in self.h.events.iter().enumerate() {
            if let Action::Read { receipt, .. }
            | Action::Borrow { receipt, .. }
            | Action::Load { receipt, .. }
            | Action::Store { receipt, .. }
            | Action::DropThrough { receipt, .. }
            | Action::Inspect { receipt, .. } = event.action
            {
                last.insert(receipt, at);
            }
        }
        last
    }

    // Two backwards questions. Which *loans* still have an end
    // after the reservation? Which earlier *receipts* still have
    // a use? A copied address can change only the second answer.
    fn reservations(&self, c: &mut Contract, last: &BTreeMap<Id, Id>) -> Result<()> {
        let (f, h) = (self.f, self.h);
        let mut expected = BTreeMap::new();
        for (&id, loan) in &h.shared.loans {
            let Action::Borrow { access, .. } = h.events[id].action else {
                bail!("missing loan")
            };
            if access.kind != BorrowKind::Reserved {
                continue;
            }
            let call = h
                .shared
                .arguments
                .get(&id)
                .context("reservation without call")?
                .call;
            let use_at = call.checked_sub(1).context("missing activation boundary")?;
            ensure!(
                matches!(h.events[use_at].action,Action::Complete{call:k} if k==call),
                "missing call completion"
            );
            let mut earlier = BTreeMap::new();
            for end in &h.shared.ends {
                if end.issue >= id || end.after < id {
                    continue;
                }
                let prior = &h.shared.loans[&end.issue];
                if prior.owner != loan.owner {
                    continue;
                }
                ensure!(
                    prior.receipt == loan.receipt
                        && matches!(h.events[end.issue].action,
                    Action::Borrow{access:a,..} if a.through == access.through && a.kind==BorrowKind::Shared),
                    "wrong loan at reservation"
                );
                ensure!(
                    id < end.after && end.after < use_at,
                    "reservation must outlast the shared borrow"
                );
                earlier.insert(end.issue, end.after);
            }
            let mut seen = BTreeSet::new();
            let mut by_slot = BTreeMap::new();
            for (&receipt, r) in h.shared.references.range(..id) {
                let Origin::Issue(issue) = r.origin else {
                    continue;
                };
                let Some(&at) = last.get(&receipt) else {
                    continue;
                };
                if at <= id || h.shared.loans[&issue].owner != loan.owner {
                    continue;
                }
                ensure!(
                    earlier.get(&issue).is_some_and(|&end| at <= end)
                        && matches!(f.bindings[r.slot].ty, Kind::Shared(_))
                        && by_slot.insert(r.slot, receipt).is_none(),
                    "wrong reader at reservation"
                );
                seen.insert(issue);
            }
            ensure!(
                seen.iter().eq(earlier.keys()),
                "loan without a reader at reservation"
            );
            if by_slot.is_empty() {
                continue;
            }
            let names = Readers {
                holders: by_slot
                    .keys()
                    .map(|&s| f.bindings[s].label.clone())
                    .collect(),
                loans: earlier.len(),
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
                word.sites
                    .extend(by_slot.keys().map(|&s| f.bindings[s].token));
            }
            expected.insert(id, by_slot.into_values().collect::<Vec<_>>());
        }
        ensure!(
            h.shared.at_reservation == expected,
            "incomplete group of readers at reservation"
        );
        Ok(())
    }

    // Storage kills do not restore a permission on a later line.
    // Charge a whole run to the one close at this brace. Derive
    // surviving names from actual uses of the installed receipts.
    fn storage(&self, c: &Contract, last: &BTreeMap<Id, Id>) -> Result<BTreeMap<Slot, Sentence>> {
        let (h, f) = (self.h, self.f);
        let mut runs = BTreeMap::<Slot, Vec<Id>>::new();
        for (id, end) in h.shared.ends.iter().enumerate() {
            if let Holder::Storage { slot } = end.by {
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
                for (&(call, issue), inputs) in &c.held {
                    if issue == end.issue && at < call && inputs.iter().any(|&(k, _)| k < at) {
                        calls.insert(call);
                    }
                }
                let root = self.paths[&end.issue][0];
                roots.insert(h.shared.loans[&root].owner);
                for (&receipt, r) in h.shared.references.range(..at) {
                    if let Origin::Issue(head) = r.origin {
                        if last.get(&receipt).is_some_and(|&k| k > at)
                            && self.keeps(head, end.issue)
                        {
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

    fn gaps(&self, c: &mut Contract) -> Result<()> {
        let (h, f, file, grid) = (self.h, self.f, self.file, self.grid);
        let mut until = BTreeMap::new();
        for e in &h.shared.ends {
            ensure!(
                until.insert(e.issue, e.after).is_none(),
                "two ends on a chain"
            );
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
                if gap.cut <= until[&issue] {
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
                let claim = if let Some(lost) = answer.invalid {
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
                    let (cause, date) = match lost {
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
                            (Why::Move, h.events[k].row)
                        }
                        Loss::Replace(k) => {
                            // A replacing drop conflicts before the actual
                            // store. They must pay for the same dot.
                            let store = if initial.through {
                                match h.events[k].action {
                                    Action::DropThrough { target, receipt }
                                        if target.slot == x
                                            && receipt == h.shared.loans[&issue].receipt =>
                                    {
                                        c.columns[x]
                                            .changes
                                            .iter()
                                            .find(|c| c.destruction == Some(k))
                                            .context("missing indirect drop")?
                                            .order
                                    }
                                    Action::Store { receipt, .. }
                                        if receipt == h.shared.loans[&issue].receipt =>
                                    {
                                        k
                                    }
                                    _ => bail!("wrong indirect store"),
                                }
                            } else if drops(&owner.ty) {
                                ensure!(
                                    matches!(h.events[k].action, Action::Drop {
                                    value, cause: Cause::Replace(s)
                                } if s == x && value == h.shared.loans[&issue].receipt),
                                    "wrong replaced value"
                                );
                                c.columns[x]
                                    .changes
                                    .iter()
                                    .find(|c| c.destruction == Some(k))
                                    .context("missing replacement dot")?
                                    .order
                            } else {
                                k
                            };
                            let (Action::Write { target, .. } | Action::Store { target, .. }) =
                                h.events[store].action
                            else {
                                bail!("missing write")
                            };
                            ensure!(h.events[k].row == h.events[store].row, "split replacement");
                            ensure!(target.slot == x, "wrong replacement");
                            links.push(target.token);
                            (Why::Assignment, h.events[k].row)
                        }
                        Loss::Borrow(k) | Loss::SharedBorrow(k) | Loss::Reservation(k) => {
                            let Action::Borrow { source, access, .. } = h.events[k].action else {
                                bail!("missing borrow");
                            };
                            ensure!(
                                source.slot == x && issue < k && k < gap.cut,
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
                            links.push(source.token);
                            (why, h.events[k].row)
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
                            (Why::Read, h.events[k].row)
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
                                    && k < gap.cut
                                    && matches!(h.events[id-1].action,Action::Read{source,mode:Mode::Update,..} | Action::Load{source,implicit:true,..} if source==target),
                                "different compound store"
                            );
                            links.push(target.token);
                            (Why::Update, h.events[k].row)
                        }
                        Loss::Activation(call) => {
                            let mut ends=h.shared.ends.iter().filter(|e|matches!(e.by,Holder::Argument {call:c,..} if c==call) &&
                                matches!(h.events[e.issue].action,Action::Borrow {source,access,..} if source.slot==x && access.kind==BorrowKind::Reserved));
                            let after = ends.next().context("missing activation")?.after;
                            ensure!(
                                ends.next().is_none()
                                    && after < gap.cut
                                    && matches!(h.events[after].action,Action::Complete { call:c } if c==call),
                                "wrong activation"
                            );
                            links.push(self.last_token(after)?);
                            (Why::Activation, h.events[after].row)
                        }
                        Loss::Close(s) => {
                            ensure!(s == x, "wrong end of storage");
                            links.push(end_token(file, owner.scope, "}")?);
                            (Why::End, owner.scope.last)
                        }
                    };
                    Claim::Invalid {
                        through: initial.through,
                        mutable: b.mutable,
                        name,
                        owner: owner.label.clone(),
                        cause,
                        line: grid.visible(date),
                        hidden,
                    }
                } else if !answer.demands.is_empty() {
                    let mut holders = vec![];
                    let mut restriction = Restriction {
                        replace: answer.assign,
                        ..Default::default()
                    };
                    let mut waiting = BTreeSet::new();
                    let mut latest = None;
                    let mut exclusive = None;
                    for d in &answer.demands {
                        let l = &h.shared.loans[&d.issue];
                        let after = until[&d.issue];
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
                                    c.held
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
                                    latest = latest.max(Some(after));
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
                        latest = latest.max(Some(after));
                    }
                    let last = latest.context("missing last demand")?;
                    links.push(self.last_token(last)?);
                    ensure!(!blocked || holders.is_empty(), "incompatible loans");
                    Claim::Borrowed {
                        restriction,
                        owner: name,
                        holders,
                        several: due.len() > 1,
                        until: grid.visible(h.events[last].row),
                        hidden,
                    }
                } else if let Some(current) = other {
                    let value = match answer.state {
                        State::Moved(i) => Hidden::Moved(grid.visible(h.events[i].row)),
                        State::Full(_) => Hidden::Full,
                        State::Empty => Hidden::Empty,
                    };
                    Claim::Shadow {
                        name,
                        value,
                        spelling: b.spelling.clone(),
                        by: current.label.clone(),
                    }
                } else {
                    match answer.state {
                        State::Empty => Claim::Empty(name),
                        State::Moved(id) => Claim::Lost {
                            name,
                            line: grid.visible(h.events[id].row),
                            mutable: b.mutable,
                        },
                        State::Full(receipt) if reference(&b.ty) => {
                            self.reference(slot, receipt, &mut links)?
                        }
                        State::Full(_) => Claim::Full(name, b.ty.clone()),
                    }
                };
                let state = match (answer.read, answer.exclusive) {
                    (false, false)
                        if other.is_some()
                            && matches!(answer.state, State::Full(_))
                            && answer.invalid.is_none()
                            && !blocked =>
                    {
                        Access::Hidden
                    }
                    (true, true) => Access::ReadWrite,
                    (true, false) => Access::Read,
                    _ => Access::None,
                };
                let mut word =
                    Sentence::at(Fact::Gap(i, slot), claim, b.token).to(other.map(|v| v.token));
                for site in links {
                    word = word.to(Some(site));
                }
                c.columns[slot].intervals.push(Interval {
                    first: gap.first,
                    last: gap.last,
                    state,
                    word,
                });
            }
            ensure!(open.is_empty(), "loan without a live owner");
        }
        Ok(())
    }

    // Separate trace identity for each release, even when the final
    // obligation and several other events share a line.
    fn releases(&self, c: &mut Contract) -> Result<()> {
        let (h, f, grid) = (self.h, self.f, self.grid);
        if h.shared.ends.is_empty() {
            return Ok(());
        }
        let mut joined = BTreeSet::new();
        let mut ended = BTreeSet::new();
        let mut due = h.shared.ends.iter().peekable();
        for (id, l) in h.shared.ends.iter().enumerate() {
            // Charge every end on this operation, including simultaneous
            // ones, before asking which of the issues so far remain.
            while let Some(e) = due.next_if(|e| e.after <= l.after) {
                ensure!(ended.insert(e.issue), "duplicate end");
            }
            let k = l.issue;
            let row = h.events[l.after].row;
            let owner = h.shared.loans[&k].owner;
            let still = h
                .shared
                .loans
                .range(..=l.after)
                .any(|(id, loan)| loan.owner == owner && !ended.contains(id));
            let Action::Borrow { source, access, .. } = h.events[k].action else {
                bail!("issue")
            };
            ensure!(source.slot == owner, "wrong release owner");
            let last = self.last_token(l.after)?;
            let label = f.bindings[owner].label.clone();
            let mut sign = vec![];
            let (word, from) = match l.by {
                Holder::Storage { slot } => {
                    ensure!(
                        slot == owner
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
                        line: grid.visible(row),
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
                    let saved = c.held.get(&(call, k)).context("no holding argument")?;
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
                        // The operands themselves must account for every
                        // event from this issue up to completion. Even a
                        // calculation without a mark breaks the sequence.
                        let inputs = args.iter().filter_map(|arg| match *arg {
                            Input::From(i) if i >= k => Some(i),
                            _ => None,
                        });
                        if (access.kind == BorrowKind::Shared || k == l.after - 1)
                            && inputs.eq(k..l.after)
                            && h.events[k..l.after].iter().all(|e| {
                                e.row == row
                                    && matches!(
                                        e.action,
                                        Action::Borrow { .. }
                                            | Action::Read {
                                                mode: Mode::Copy | Mode::Share,
                                                ..
                                            }
                                    )
                            })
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
                    && matches!(mark.words[0].fact,Fact::Release(other) if other<id);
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
