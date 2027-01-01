//! A keeper can name an ancestor of the address it holds. Derive
//! that relation once from the actual suppliers. Then read the
//! releases and the intervals between them as separate obligations.
mod conflicts;
use super::*;
use crate::steps::words::{BorrowedPlace, Readers};
use permissions::Questions;

struct Loans<'a> {
    h: &'a History,
    f: &'a Function,
    file: &'a File,
    grid: &'a Grid,
    reads_through: &'a [usize],
    // Root first, strictly increasing in issue order.
    paths: BTreeMap<Id, Vec<Id>>,
    // If a reborrow descends from a mutable result, the root
    // of the path gives an obligation but not an address.
    returned_by: BTreeMap<Id, Id>,
}

impl Contract {
    pub(super) fn loans(
        &mut self,
        file: &File,
        member: &Member<'_>,
        h: &History,
        grid: &Grid,
    ) -> Result<BTreeMap<Slot, Sentence>> {
        let f = member.f;
        let mut paths = BTreeMap::<Id, Vec<Id>>::new();
        let mut returned_by = BTreeMap::new();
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
                    Origin::Issue(id) => {
                        if let Some(&call) = returned_by.get(&id) {
                            returned_by.insert(k, call);
                        }
                        Some(id)
                    }
                    Origin::Parameter(_) => None,
                    Origin::Result(call) => {
                        returned_by.insert(k, call);
                        let [k] = h
                            .shared
                            .results
                            .get(&call)
                            .context("missing mutable result")?[..]
                        else {
                            bail!("expected a single mutable supplier");
                        };
                        Some(k)
                    }
                    Origin::Literal => bail!("not a mutable supplier"),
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
            file,
            paths,
            returned_by,
            grid,
            reads_through: &member.reads_through,
        };
        loans.arguments(self)?;
        loans.releases(self)?;
        let mut questions = Questions::new(f, h);
        loans.gaps(self, &mut questions)?;
        loans.reservations(self, &questions)?;
        loans.storage(self, &questions)
    }
}

impl Loans<'_> {
    fn supplier(&self, origin: Origin) -> Origin {
        match origin {
            Origin::Issue(id) if self.returned_by.contains_key(&id) => {
                Origin::Result(self.returned_by[&id])
            }
            _ => origin,
        }
    }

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
                let (token, issues) = match h.events[id].action {
                    Action::Borrow {
                        source, receipt, ..
                    } => {
                        let mut heads = vec![id];
                        // Formatting the pointer requires both its storage
                        // and its value. A reborrow already has a parent.
                        if let (Some(_), Some(r)) = (format, h.shared.references.get(&receipt)) {
                            ensure!(r.slot == source.slot, "argument receipt");
                            heads.extend(witnesses::issues(h, &r.origin)?);
                        }
                        (source.token, heads)
                    }
                    Action::Read {
                        source,
                        receipt,
                        mode: Mode::Copy | Mode::Share | Mode::Move,
                    } => {
                        let Some(r) = h.shared.references.get(&receipt) else {
                            continue;
                        };
                        ensure!(r.slot == source.slot, "argument receipt");
                        (source.token, witnesses::issues(h, &r.origin)?.to_vec())
                    }
                    Action::Call {
                        path, ref result, ..
                    } if reference(result) => {
                        (path, witnesses::issues(h, &Origin::Result(id))?.to_vec())
                    }
                    _ => continue,
                };
                if issues.is_empty() {
                    continue;
                }
                let saved = history::Waiting { issues, call };
                for &head in &saved.issues {
                    for &loan in self.paths.get(&head).context("missing argument ancestry")? {
                        c.held.entry((call, loan)).or_default().push((id, token));
                    }
                }
                ensure!(expected.insert(id, saved).is_none(), "repeated argument");
            }
        }
        ensure!(expected == h.shared.arguments, "held operands");
        Ok(())
    }

    fn last_token(&self, k: Id) -> Result<Site> {
        Contract::last_token(self.file, self.f, self.h, k)
    }

    fn reference(
        &self,
        c: &Contract,
        slot: Slot,
        receipt: Id,
        links: &mut Vec<Site>,
    ) -> Result<Claim> {
        let (h, f) = (self.h, self.f);
        let b = &f.bindings[slot];
        let r = h.shared.references.get(&receipt).context("no supplier")?;
        ensure!(r.slot == slot, "wrong reference receipt");
        let origin = self.supplier(r.origin);
        let target = match origin {
            Origin::Parameter(s) => {
                let (Kind::Shared(base) | Kind::Mutable(base)) = &f.bindings[s].ty else {
                    bail!("not a reference input")
                };
                links.push(f.bindings[s].token);
                if b.ty == Kind::STR && *base == Ground::String {
                    Referent::External(Ground::Str)
                } else {
                    ensure!(b.ty == f.bindings[s].ty, "reference changed type");
                    Referent::External(base.clone())
                }
            }
            Origin::Result(k) => {
                let call = c.via(origin, links)?.context("no result call")?;
                let Action::Call { result, .. } = &h.events[k].action else {
                    bail!("missing result")
                };
                if matches!(r.origin, Origin::Issue(_)) {
                    ensure!(
                        result.is_mutable_reference(),
                        "reborrow without mutable result"
                    );
                    Referent::Reborrow(call)
                } else if *result == b.ty {
                    Referent::Result(call)
                } else {
                    ensure!(
                        *result == Kind::Shared(Ground::String) && b.ty == Kind::STR,
                        "wrong slice type"
                    );
                    Referent::ResultSlice(call)
                }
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
                    Kind::Mutable(Ground::String) if b.ty == Kind::STR => {
                        Referent::External(Ground::Str)
                    }
                    Kind::Mutable(base) => Referent::External(base.clone()),
                    _ if b.ty == Kind::STR => {
                        ensure!(v.ty == Kind::STRING, "slice of non-String");
                        Referent::LocalSlice(v.label.clone())
                    }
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

    // Start with the actual carriers at this cut. Walk the writes
    // backwards, replacing each required receipt by its parent until
    // the borrow or the supplying call is reached. Keep the operand of
    // each write, including copies, in the selection.
    fn suppliers(&self, demands: &[history::Demand], links: &mut Vec<Site>) -> Result<()> {
        let (f, h) = (self.f, self.h);
        let mut needed = BTreeMap::new();
        for d in demands {
            // Only a shared issue can travel by copying.
            // Mutable ancestors of the same demand already have
            // their independently checked path of reborrows.
            if !matches!(h.events[d.issue].action, Action::Borrow { access, .. } if access.kind == BorrowKind::Shared)
            {
                continue;
            }
            let id = match d.by {
                Holder::Element { .. } => bail!("gap at an element copy"),
                Holder::Storage { .. } => bail!("no carrier at storage end"),
                Holder::Named { receipt, .. } => receipt,
                Holder::Argument { operand, .. } => match h.events[operand].action {
                    Action::Borrow { .. } if operand == d.issue => continue,
                    Action::Read { receipt, .. } | Action::Borrow { receipt, .. } => receipt,
                    Action::Call { .. }
                        if witnesses::issues(h, &Origin::Result(operand))?.contains(&d.issue) =>
                    {
                        continue
                    }
                    _ => bail!("missing saved reference"),
                },
            };
            let origin = h
                .shared
                .references
                .get(&id)
                .context("missing keeper")?
                .origin;
            ensure!(
                witnesses::issues(h, &origin)?.contains(&d.issue)
                    && needed.insert(id, origin).is_none_or(|x| x == origin),
                "wrong requirements of a keeper"
            );
        }
        let mut trail = vec![];
        while let Some((id, origin)) = needed.pop_last() {
            let Action::Write {
                target,
                input: Input::From(i),
            } = h.events[id].action
            else {
                bail!("no supplying write")
            };
            ensure!(
                i < id
                    && h.shared
                        .references
                        .get(&id)
                        .is_some_and(|r| r.slot == target.slot && r.origin == origin),
                "wrong supplying write"
            );
            let token = match h.events[i].action {
                Action::Borrow { source, .. } if origin == Origin::Issue(i) => source.token,
                Action::Call { path, .. } if origin == Origin::Result(i) => path,
                Action::Read {
                    source,
                    receipt,
                    mode: Mode::Copy | Mode::Share,
                } if receipt < i => {
                    ensure!(
                        needed.insert(receipt, origin).is_none_or(|k| k == origin),
                        "inconsistent copy"
                    );
                    source.token
                }
                _ => bail!("wrong supplier"),
            };
            trail.push([token, f.bindings[target.slot].token]);
        }
        links.extend(trail.into_iter().rev().flatten());
        Ok(())
    }
    // Two backwards questions. Which *loans* still have an end
    // after the reservation? Which earlier *receipts* still have
    // a use? A copied address can change only the second answer.
    fn reservations(&self, c: &mut Contract, questions: &Questions<'_>) -> Result<()> {
        let (f, h) = (self.f, self.h);
        let mut expected = BTreeMap::new();
        for (&id, loan) in &h.shared.loans {
            let Action::Borrow { access, .. } = h.events[id].action else {
                bail!("missing loan")
            };
            if access.kind != BorrowKind::Reserved {
                continue;
            }
            let saved = h
                .shared
                .arguments
                .get(&id)
                .context("reservation without call")?;
            ensure!(saved.issues == [id], "wrong reservation operand");
            let call = saved.call;
            let use_at = call.checked_sub(1).context("missing activation boundary")?;
            ensure!(
                matches!(h.events[use_at].action,Action::Complete{call:k} if k==call),
                "missing call completion"
            );
            let mut earlier = BTreeMap::new();
            for end in &h.shared.ends {
                if end.issue >= id || completion(h, end) < (id, usize::MAX) {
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
                let after = end.last().context("choice inside a reservation")?.after;
                ensure!(
                    id < after && after < use_at,
                    "reservation must outlast the immutable borrow"
                );
                earlier.insert(end.issue, after);
            }
            let mut seen = BTreeSet::new();
            let mut by_slot = BTreeMap::new();
            for (&receipt, r) in h.shared.references.range(..id) {
                let Some(at) = questions.last_use(receipt).filter(|&at| at > id) else {
                    continue;
                };
                let mut issues = vec![];
                for &issue in witnesses::issues(h, &r.origin)? {
                    if h.shared.loans[&issue].owner != loan.owner {
                        continue;
                    }
                    ensure!(
                        earlier.get(&issue).is_some_and(|&end| at <= end)
                            && matches!(f.bindings[r.slot].ty, Kind::Shared(_)),
                        "wrong reader at reservation"
                    );
                    seen.insert(issue);
                    issues.push(issue);
                }
                if !issues.is_empty() {
                    ensure!(
                        by_slot.insert(r.slot, (receipt, issues, at)).is_none(),
                        "repeated reader"
                    );
                }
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
            let mut links = vec![];
            let mut demands = vec![];
            for (&slot, &(receipt, ref issues, at)) in &by_slot {
                let (Action::Read { source, .. }
                | Action::Load { source, .. }
                | Action::Borrow { source, .. }) = h.events[at].action
                else {
                    bail!("missing read at reservation")
                };
                ensure!(source.slot == slot, "wrong reader");
                links.push(source.token);
                for &issue in issues {
                    links.push(self.last_token(earlier[&issue])?);
                    demands.push(history::Demand {
                        issue,
                        by: Holder::Named { slot, receipt },
                    });
                }
            }
            self.suppliers(&demands, &mut links)?;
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
                for &token in &links {
                    if !word.sites.contains(&token) {
                        word.sites.push(token);
                    }
                }
            }
            expected.insert(
                id,
                by_slot
                    .into_values()
                    .map(|(receipt, ..)| receipt)
                    .collect::<Vec<_>>(),
            );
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
    fn storage(&self, c: &Contract, questions: &Questions<'_>) -> Result<BTreeMap<Slot, Sentence>> {
        let (h, f) = (self.h, self.f);
        let mut runs = BTreeMap::<Slot, Vec<Id>>::new();
        for (id, end) in h.shared.ends.iter().enumerate() {
            if let Some(Holder::Storage { slot }) = end.last().map(|u| u.by) {
                runs.entry(slot).or_default().push(id)
            }
        }
        let mut out = BTreeMap::new();
        if runs.is_empty() {
            return Ok(out);
        }
        for (s, ids) in runs {
            let first = ids[0];
            let at = h.shared.ends[first]
                .last()
                .context("missing storage end")?
                .after;
            let mut roots = BTreeSet::new();
            let mut links = vec![];
            let mut names = BTreeSet::new();
            let mut calls = BTreeSet::new();
            for (offset, &id) in ids.iter().enumerate() {
                let end = &h.shared.ends[id];
                ensure!(
                    id == first + offset && completion(h, end) == (at, usize::MAX),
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
                        if questions.named_after(receipt, at) && self.keeps(head, end.issue) {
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

    fn gaps(&self, c: &mut Contract, questions: &mut Questions<'_>) -> Result<()> {
        let (h, f, file) = (self.h, self.f, self.file);
        let conflicts = self.conflicts(c)?;
        let mut until = BTreeMap::new();
        for (id, e) in h.shared.ends.iter().enumerate() {
            ensure!(until.insert(e.issue, id).is_none(), "two ends on a chain");
        }
        ensure!(
            until.keys().eq(h
                .shared
                .loans
                .keys()
                .filter(|&&k| Some(k) != h.shared.returned)),
            "wrong set of releases"
        );
        for (i, gap) in h.gaps.iter().enumerate() {
            questions.advance(gap)?;
            // Derive the number of loans from the transitions. Two
            // holders can carry one and one call can hold several.
            let mut open = BTreeMap::<Slot, BTreeSet<Id>>::new();
            for (&issue, loan) in h.shared.loans.range(..gap.cut) {
                let end = &h.shared.ends[*until.get(&issue).context("gap after return")?];
                let active = match end.point {
                    history::End::Use(u) => gap.cut <= u.after,
                    history::End::Entry { turn, .. } => {
                        let t = &h.turns[turn];
                        gap.cut < t.start || (gap.cut == t.start && gap.first <= t.fork.test.last)
                    }
                };
                if active {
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
                let loss = match answer.state {
                    State::Full(receipt) => conflicts.get(&receipt).filter(|x| x.precedes(gap)),
                    _ => None,
                };
                let permission = questions.check(slot, answer, &due, loss.map(|o| o.lost))?;
                let mut blocked = false;
                let other = answer.hidden_by.map(|s| &f.bindings[s]);
                let hidden = other.map(|v| (b.spelling.clone(), v.label.clone()));
                let mut links = vec![];
                let claim = if let Some(o) = loss {
                    ensure!(o.slot == slot, "wrong unusable reference");
                    let State::Full(receipt) = answer.state else {
                        bail!("empty reference")
                    };
                    let origin = h.shared.references[&receipt].origin;
                    let origin = if o.through {
                        origin
                    } else {
                        self.supplier(origin)
                    };
                    let via = if let Origin::Result(id) = origin {
                        let call = c
                            .via(origin, &mut links)?
                            .context("missing result origin")?;
                        let Claim::ReferenceResult { owners, .. } = &c.results[&id].claim else {
                            bail!("invalid call")
                        };
                        ensure!(
                            owners.contains(&f.bindings[o.owner].label),
                            "missing invalidated owner"
                        );
                        // A conflict on an ancestor of a reborrow
                        // still has just one path. Only a result
                        // can need another independent input here.
                        for &input in witnesses::issues(h, &origin)? {
                            if input != o.issue {
                                let Action::Borrow { source, .. } = h.events[input].action else {
                                    bail!("not a required loan")
                                };
                                links.push(source.token);
                            }
                        }
                        Some((call, owners.clone()))
                    } else {
                        None
                    };
                    links.extend(o.links);
                    Claim::Invalid {
                        via,
                        through: o.through,
                        mutable: b.mutable,
                        name,
                        owner: f.bindings[o.owner].label.clone(),
                        cause: o.cause.clone(),
                        line: o.line,
                        hidden,
                    }
                } else if !answer.demands.is_empty() {
                    let mut holders = vec![];
                    let mut restriction = Restriction::default();
                    let mut waiting = BTreeSet::new();
                    let mut named = BTreeSet::new();
                    let mut latest = None;
                    let mut exclusive = None;
                    for d in &answer.demands {
                        let l = &h.shared.loans[&d.issue];
                        let after = until[&d.issue];
                        ensure!(
                            l.owner == slot && d.issue < gap.cut && due.contains(&d.issue),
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
                            Holder::Element { .. } => bail!("gap at an element copy"),
                            Holder::Storage { .. } => bail!("storage cannot keep a loan alive"),
                            Holder::Named { slot: s, receipt } => {
                                let index = gap
                                    .active
                                    .binary_search(&s)
                                    .map_err(|_| anyhow::anyhow!("missing holder"))?;
                                let r = &h.shared.references[&receipt];
                                ensure!(
                                    gap.slots[index].state == State::Full(receipt)
                                        && r.slot == s
                                        && witnesses::issues(h, &r.origin)?
                                            .iter()
                                            .any(|&head| self.keeps(head, d.issue)),
                                    "wrong holder at gap"
                                );
                                let v = &f.bindings[s];
                                if access.kind == BorrowKind::Mutable
                                    && (r.origin != Origin::Issue(d.issue)
                                        || !matches!(v.ty, Kind::Mutable(_)))
                                {
                                    restriction.indirect = true;
                                }
                                if !named.insert(s) {
                                    latest = latest.max(Some(after));
                                    continue;
                                }
                                links.push(v.token);
                                let supplier = if access.through {
                                    r.origin
                                } else {
                                    self.supplier(r.origin)
                                };
                                match c.via(supplier, &mut links)? {
                                    Some(call) if blocked && answer.demands.len() == 1 => {
                                        ensure!(!access.through, "indirect result obligation");
                                        restriction.signature = Some(call);
                                        v.label.clone()
                                    }
                                    Some(call) => format!("{} (from {call})", v.label),
                                    None => v.label.clone(),
                                }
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
                    let last = &h.shared.ends[latest.context("missing last demand")?];
                    let (site, date) = match last.point {
                        history::End::Use(u) => (self.last_token(u.after)?, h.events[u.after].row),
                        history::End::Entry { turn, .. } => {
                            let t = &h.turns[turn];
                            let site = arm_label(file, self.grid, &t.fork, t.arm)?.1;
                            let date = t.fork.arms[t.arm]
                                .body
                                .map_or(t.fork.test.last, |body| body.first);
                            (site, date)
                        }
                    };
                    links.push(site);
                    self.suppliers(&answer.demands, &mut links)?;
                    ensure!(!blocked || holders.is_empty(), "incompatible loans");
                    Claim::Borrowed {
                        restriction,
                        owner: name,
                        holders,
                        several: due.len() > 1,
                        until: vec![date],
                        hidden,
                    }
                } else if let Some(current) = other {
                    let value = match answer.state {
                        State::Moved(i) => Hidden::Moved(h.events[i].row),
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
                            line: h.events[id].row,
                            mutable: b.mutable,
                        },
                        State::Full(receipt) if reference(&b.ty) => {
                            self.reference(c, slot, receipt, &mut links)?
                        }
                        State::Full(_) => Claim::Full(name, b.ty.clone()),
                    }
                };
                let mut word =
                    Sentence::at(Fact::Gap(i, slot), claim, b.token).to(other.map(|v| v.token));
                for site in links {
                    word = word.to(Some(site));
                }
                c.columns[slot].intervals.push(Interval {
                    first: gap.first,
                    last: gap.last,
                    permission,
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
        let (h, f) = (self.h, self.f);
        if h.shared.ends.is_empty() {
            return Ok(());
        }
        let mut joined = BTreeSet::new();
        let mut due = BTreeSet::new();
        let mut ends = h.shared.ends.iter().peekable();
        let mut prev = None;
        for (id, end) in h.shared.ends.iter().enumerate() {
            let k = end.issue;
            let point = completion(h, end);
            ensure!(
                (k, usize::MAX) < point && prev.is_none_or(|p| p < (point, k)),
                "wrong order of loan ends"
            );
            prev = Some((point, k));
            // Charge every end at this position, including simultaneous
            // ones, before asking which of the issues so far remain.
            while let Some(e) = ends.next_if(|e| completion(h, e) <= point) {
                ensure!(due.insert(e.issue), "duplicate end");
            }
            let owner = h.shared.loans[&k].owner;
            // Several issues may survive. The name on the column
            // alone does not say which place remains borrowed.
            let mut still = None;
            for (&other, loan) in h.shared.loans.range(..=point.0) {
                if loan.owner != owner || (other, usize::MAX) > point || due.contains(&other) {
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
            let label = c.columns[owner].label.clone();
            let mut sign = vec![];
            let (row, word, from) = match &end.point {
                history::End::Entry { turn, departed } => {
                    let t = &h.turns[*turn];
                    let site = arm_label(self.file, self.grid, &t.fork, t.arm)?.1;
                    let row = t.fork.arms[t.arm]
                        .body
                        .map_or(t.fork.test.last, |s| s.first);
                    let from = departed.first().context("no departing name")?.slot;
                    let mut names = Vec::new();
                    let mut related = Vec::new();
                    ensure!(
                        departed.windows(2).all(|p| p[0].slot < p[1].slot),
                        "order of departing names"
                    );
                    for r in departed {
                        let reference = h
                            .shared
                            .references
                            .get(&r.receipt)
                            .context("no departing reference")?;
                        ensure!(
                            access.kind == BorrowKind::Shared
                                && reference.slot == r.slot
                                && reference.origin == Origin::Issue(k)
                                && r.receipt < t.start
                                && !r.uses.is_empty()
                                && r.uses.windows(2).all(|pair| pair[0].start < pair[1].start),
                            "wrong entrance end"
                        );
                        let var = &f.bindings[r.slot];
                        names.push(var.label.clone());
                        related.push(var.token);
                        related.extend_from_slice(&r.uses);
                    }
                    let claim = Claim::Away {
                        owner: label,
                        names,
                        still,
                    };
                    let mut word =
                        Sentence::at(Fact::Release(id), claim, site).to(Some(source.token));
                    for link in related {
                        word = word.to(Some(link));
                    }
                    let sender = &mut c.columns[from];
                    sender.add(t.start, row, word.clone(), sender.full);
                    (row, word, Some(Subject::Slot(from)))
                }
                history::End::Use(l) => {
                    let last = self.last_token(l.after)?;
                    let row = h.events[l.after].row;
                    let (word, from) = match l.by {
                        Holder::Element { call } => {
                            ensure!(
                                call + 1 == l.after
                                    && h.shared.results.get(&call).is_some_and(|v| v.contains(&k))
                                    && access.direct_shared()
                                    && matches!(h.events[l.after].action,
                                        Action::Write { input: Input::From(j), .. } if call == j),
                                "wrong end after element copy"
                            );
                            let claim = Claim::AfterCopy {
                                owner: label,
                                still,
                            };
                            (
                                Sentence::at(Fact::Release(id), claim, last).to(Some(source.token)),
                                None,
                            )
                        }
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
                            ensure!(
                                r.slot == s
                                    && witnesses::issues(h, &r.origin)?
                                        .iter()
                                        .any(|&head| self.keeps(head, k)),
                                "bad release endpoints"
                            );
                            let claim = Claim::Release {
                                on_way: self.reads_through[s] > row,
                                access,
                                still,
                                last: f.bindings[s].label.clone(),
                                line: row,
                                owner: label,
                            };
                            let word =
                                Sentence::at(Fact::Release(id), claim, last).to(Some(source.token));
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
                                unused: c.unused.contains(&call)
                                    && h.shared.results[&call].contains(&k),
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
                            && !h.shared.ends.iter().any(|e| ((k, usize::MAX)..point).contains(&completion(h, e)))
                            && !h.closes.iter().any(|c| between.contains(&c.cut))
                            && !h.gaps.iter().any(|g| between.contains(&g.cut))
                                {
                                    let both = Fact::Direct(k, id);
                                    let tr =
                                        c.transfers.get_mut(&k).context("no direct argument")?;
                                    ensure!(tr.to == Subject::Call(call), "wrong direct argument");
                                    let dot = c.columns[owner]
                                        .changes
                                        .iter_mut()
                                        .find(|d| d.order == k)
                                        .context("no borrow dot")?;
                                    for word in [&mut tr.word, &mut dot.words[0]] {
                                        if let Claim::CallBorrow {
                                            still: r,
                                            joined,
                                            result,
                                            ..
                                        } = &mut word.claim
                                        {
                                            *r = still;
                                            *joined = true;
                                            ensure!(
                                                result.is_none() || c.unused.contains(&call),
                                                "kept result ends on return"
                                            );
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
                    (row, word, from)
                }
            };
            let x = &mut c.columns[owner];
            x.add(point.0, row, word.clone(), x.full);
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
                let (point, rank) = position(h, mark);
                if (k, usize::MAX) <= point && (point, rank) < (completion(h, l), Some(id)) {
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
