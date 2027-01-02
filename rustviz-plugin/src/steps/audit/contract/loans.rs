//! A keeper can name an ancestor of the address it holds. Derive
//! that relation once from the actual suppliers. Then read the
//! releases and the intervals between them as separate obligations.
mod conflicts;
pub(in crate::steps::audit) use conflicts::extension;
mod lifetime;
mod order;
use super::*;
use crate::steps::words::{Alternative, BorrowedPlace, Line, NextValue, Readers, Remaining};

struct Loans<'a> {
    h: &'a Facts<'a>,
    f: &'a Function,
    file: &'a File,
    grid: &'a Grid,
    reads_through: &'a [usize],
    peers: &'a [Facts<'a>],
    end_order: &'a BTreeMap<usize, usize>,
}

impl Contract {
    pub(super) fn loans(
        &mut self,
        file: &File,
        member: &Member<'_>,
        h: &Facts<'_>,
        grid: &Grid,
    ) -> Result<BTreeMap<Slot, Sentence>> {
        let loans = Loans {
            h,
            f: member.f,
            file,
            grid,
            reads_through: &member.reads_through,
            peers: &member.visits,
            end_order: &member.end_order,
        };
        loans.releases(self)?;
        loans.gaps(self)?;
        loans.reservations(self)?;
        loans.storage(self)
    }
}

impl Loans<'_> {
    // Check a promise about the next assignment on every
    // continuation of this prefix. On entry include that decision
    // and start the search before the first event in its arm.
    fn next_write(
        &self,
        point: (Id, usize),
        slots: impl Iterator<Item = Slot> + Clone,
    ) -> Result<(NextValue, Option<Site>)> {
        let cut = point.0 + usize::from(point.1 == usize::MAX);
        let prefix = self
            .h
            .turns
            .partition_point(|t| (t.start, t.fork.test.end) <= point);
        let mut possible = BTreeSet::new();
        let mut site = None;
        for peer in self.peers {
            if peer.turns.len() < prefix
                || self.h.turns[..prefix]
                    .iter()
                    .zip(&peer.turns)
                    .any(|(a, b)| a.arm != b.arm)
            {
                continue;
            }
            ensure!(
                peer.events.get(..cut) == Some(&self.h.events[..cut]),
                "different prefix at a last use"
            );
            for s in slots.clone() {
                let found = peer.events[cut..].iter().find_map(|e| match e.action {
                    Action::Write { target, .. } if target.slot == s => Some(target),
                    _ => None,
                });
                if let Some(target) = found {
                    possible.insert(Some((s, target.token.start, target.token.end)));
                    site = Some(target.token);
                } else {
                    possible.insert(None);
                }
            }
        }
        ensure!(!possible.is_empty(), "no visit for an end");
        Ok(match site {
            None => (NextValue::None, None),
            Some(t) if possible.len() == 1 => (NextValue::On(t.first), Some(t)),
            Some(_) => (NextValue::Varies, None),
        })
    }

    fn supplier(&self, origin: Origin) -> Origin {
        match origin {
            Origin::Issue(id) if self.h.returned_by.contains_key(&id) => {
                Origin::Result(self.h.returned_by[&id])
            }
            _ => origin,
        }
    }

    fn alternative(t: &history::Turn) -> Alternative {
        if matches!(t.fork.arms[0].label, history::Label::Case { .. }) {
            Alternative::Arm
        } else {
            Alternative::Branch
        }
    }

    fn keeps(&self, head: Id, issue: Id) -> bool {
        self.h
            .paths
            .get(&head)
            .is_some_and(|p| p.binary_search(&issue).is_ok())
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
    ) -> Result<Line> {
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
                    Referent::External(Ground::Str, f.bindings[s].label.clone())
                } else {
                    ensure!(b.ty == f.bindings[s].ty, "reference changed type");
                    Referent::External(base.clone(), f.bindings[s].label.clone())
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
            Origin::Element(k) => {
                let Action::Call { path, .. } = h.events[k].action else {
                    bail!("missing brackets")
                };
                let (_, dest) =
                    elements::copy(f, &h.events, k + 1)?.context("missing reference copy")?;
                let (crate::steps::words::Receipt::Element(item), _) =
                    elements::receipt(self.file, f, &h.events, k, dest)?
                else {
                    bail!("missing element")
                };
                ensure!(
                    item.reference && dest.is_some_and(|p| f.bindings[p.slot].ty == b.ty),
                    "wrong selected reference"
                );
                links.push(path);
                Referent::Element(item.owner)
            }
            Origin::Issue(_) => {
                let slot = *h
                    .targets
                    .get(&receipt)
                    .context("missing place for a reference")?;
                let v = &f.bindings[slot];
                links.push(v.token);
                match &v.ty {
                    Kind::Mutable(Ground::String) if b.ty == Kind::STR => {
                        Referent::External(Ground::Str, v.label.clone())
                    }
                    Kind::Mutable(base) => Referent::External(base.clone(), v.label.clone()),
                    _ if b.ty == Kind::STR => {
                        ensure!(v.ty == Kind::STRING, "slice of non-String");
                        Referent::LocalSlice(v.label.clone())
                    }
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
            if h.shared
                .enclosed
                .values()
                .any(|held| held.by == d.by && held.issues.contains(&d.issue))
            {
                continue;
            }
            let id = match d.by {
                Holder::Contribution { .. } => bail!("missing saved input"),
                Holder::Element { .. } | Holder::Tested { .. } => bail!("gap before a private use"),
                Holder::Lifetime { .. } | Holder::Parameter { .. } => continue,
                Holder::Storage { .. } | Holder::Replaced { .. } => {
                    bail!("no carrier at primary kill")
                }
                Holder::Named { receipt, .. } => receipt,
                Holder::Argument { operand, .. } => match h.events[operand].action {
                    Action::Borrow { .. } if operand == d.issue => continue,
                    Action::Read { receipt, .. } | Action::Borrow { receipt, .. } => receipt,
                    Action::Call { .. }
                        if h.issues(&Origin::Result(operand))?.contains(&d.issue) =>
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
                h.issues(&origin)?.contains(&d.issue)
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
    fn reservations(&self, c: &mut Contract) -> Result<()> {
        let (f, h) = (self.f, self.h);
        for (&id, receipts) in &h.shared.at_reservation {
            let loan = &h.shared.loans[&id];
            let mut issues = BTreeSet::new();
            let mut holders = Vec::new();
            let mut links = vec![];
            let mut demands = vec![];
            let mut seen = BTreeSet::new();
            let mut lifetime = false;
            let mut carried = false;
            for &d in receipts {
                let issue = d.issue;
                let receipt = match d.by {
                    Holder::Named { receipt, .. } => receipt,
                    Holder::Lifetime {
                        receipt: Some(r),
                        argument: None,
                        ..
                    } => {
                        lifetime = true;
                        let Action::Borrow { source, .. } = h.events[issue].action else {
                            bail!("missing prior loan")
                        };
                        links.push(source.token);
                        r
                    }
                    _ => bail!("wrong reader"),
                };
                let caller = match d.by {
                    Holder::Named { slot, .. } | Holder::Lifetime { slot, .. } => slot,
                    _ => bail!("missing reader"),
                };
                if h.shared
                    .enclosed
                    .get(&receipt)
                    .is_some_and(|p| p.issues.contains(&issue))
                {
                    carried = true;
                    links.push(f.bindings[caller].token);
                }
                issues.insert(issue);
                if seen.insert(caller) {
                    holders.push(f.bindings[caller].label.clone());
                }
                let call = h.shared.arguments[&id].call;
                if let Some(source) =
                    h.events[id + 1..call]
                        .iter()
                        .rev()
                        .find_map(|e| match e.action {
                            Action::Read {
                                source, receipt: k, ..
                            }
                            | Action::Load {
                                source, receipt: k, ..
                            }
                            | Action::Borrow {
                                source, receipt: k, ..
                            } if k == receipt => Some(source),
                            _ => None,
                        })
                {
                    ensure!(source.slot == caller, "wrong reader");
                    links.push(source.token);
                }
                let end = h
                    .shared
                    .ends
                    .iter()
                    .find(|e| e.issue == issue)
                    .context("missing reader end")?;
                links.push(match &end.point {
                    history::End::Use(u) => self.last_token(u.after)?,
                    history::End::Entry { turn, .. } => {
                        let t = &h.turns[*turn];
                        arm_label(self.file, self.grid, &t.fork, t.arm)?.1
                    }
                });
                ensure!(
                    h.shared.loans[&issue].owner == loan.owner,
                    "shared reader of another receiver"
                );
                demands.push(d);
            }
            let names = Readers::Present {
                holders,
                lifetime,
                loans: issues.len(),
                carried,
            };
            self.suppliers(&demands, &mut links)?;
            let tr = c.transfers.get_mut(&id).context("missing reservation")?;
            let dot = c.columns[loan.owner]
                .changes
                .iter_mut()
                .find(|d| d.marks(id))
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
            if let Some(Holder::Storage { slot, .. }) = end.last().map(|u| u.by) {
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
            let mut lifetime = false;
            // A lifetime can outlast every value access, including
            // at an ignored match subject.
            let only_mentioned = |receipt: Id| {
                !h.value_last.get(&receipt).is_some_and(|&k| {
                    k > at && !matches!(h.events[k].action, Action::Inspect { .. })
                })
            };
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
                        Holder::Contribution { build, .. } => {
                            calls.insert(build);
                        }
                        Holder::Named { slot, .. } if h.named_after(source, at) => {
                            lifetime |= only_mentioned(source);
                            names.insert(slot);
                        }
                        _ => {}
                    }
                }
                let root = h.paths[&end.issue][0];
                roots.insert(h.shared.loans[&root].owner);
                for (&receipt, r) in h.shared.references.range(..at) {
                    if h.named_after(receipt, at) && h.carries(receipt, end.issue)? {
                        lifetime |= only_mentioned(receipt);
                        names.insert(r.slot);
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
                    possible: false,
                    owners: vec![owner],
                    lifetime,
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
        let conflicts = self.conflicts(c)?;
        let mut until = BTreeMap::new();
        for e in &h.shared.ends {
            ensure!(until.insert(e.issue, e).is_none(), "two ends on a chain");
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
            // Derive the number of loans from the transitions. Two
            // holders can carry one and one call can hold several.
            let mut open = BTreeMap::<Slot, BTreeSet<Id>>::new();
            for (&issue, loan) in h.shared.loans.range(..gap.cut) {
                let end = *until.get(&issue).context("gap after return")?;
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
                ensure!(
                    loss.map(|o| o.lost) == answer.invalid,
                    "wrong loss at break"
                );
                let mut blocked = false;
                let other = answer.hidden_by.map(|s| &f.bindings[s]);
                let hidden = other.map(|v| (b.spelling.clone(), v.label.clone()));
                let mut links = vec![];
                let line = if let Some(o) = loss {
                    ensure!(o.slot == slot, "wrong unusable reference");
                    let State::Full(receipt) = answer.state else {
                        bail!("empty reference")
                    };
                    // An obstacle to a reborrow can be on the
                    // pointer itself, below the original call.
                    let barrier = h.shared.blocked.get(&receipt);
                    let origin = if barrier.is_some() {
                        Origin::Literal
                    } else {
                        self.supplier(h.shared.references[&receipt].origin)
                    };
                    let via = match origin {
                        Origin::Result(id) if h.issues(&origin)?.contains(&o.issue) => {
                            let call = c
                                .via(origin, &mut links)?
                                .context("missing result origin")?;
                            let Claim::ReferenceResult {
                                owners, brackets, ..
                            } = &c.results[&id].claim
                            else {
                                bail!("invalid call")
                            };
                            ensure!(
                                owners.contains(&f.bindings[o.owner].label),
                                "missing invalidated owner"
                            );
                            // A conflict on an ancestor of a reborrow
                            // still has just one path. Only a result
                            // can need another independent input here.
                            for &input in h.issues(&origin)? {
                                if input != o.issue {
                                    let Action::Borrow { source, .. } = h.events[input].action
                                    else {
                                        bail!("not a required loan")
                                    };
                                    links.push(source.token);
                                }
                            }
                            Some(crate::steps::words::WouldKeep {
                                signature: (!brackets).then_some(call),
                                owners: owners.clone(),
                            })
                        }
                        _ => None,
                    };
                    links.extend(o.links);
                    Line::Invalid {
                        carried: barrier.is_some(),
                        via,
                        through: o.through,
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
                    let mut dates = BTreeMap::new();
                    let mut exclusive = None;
                    for d in &answer.demands {
                        let l = &h.shared.loans[&d.issue];
                        dates.insert(d.issue, h.loan_end(d.issue)?.demand(&h.turns));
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
                        restriction.carried |= h
                            .shared
                            .enclosed
                            .values()
                            .any(|p| p.by == d.by && p.issues.contains(&d.issue));
                        let waiting_for = |index| {
                            let (name, path) = &c.calls[&index];
                            if c.subscripts.contains(&index) {
                                format!("the brackets on L{}", path.first)
                            } else {
                                name.clone()
                            }
                        };
                        let mut label = match d.by {
                            Holder::Storage { .. } | Holder::Replaced { .. } => {
                                bail!("end cannot keep a loan alive")
                            }
                            Holder::Parameter { slot: s } => {
                                ensure!(
                                    s < f.parameters
                                        && f.bindings[s].mutable
                                        && matches!(f.bindings[s].ty, Kind::Mutable(_)),
                                    "missing input lifetime"
                                );
                                let Action::Borrow { source, .. } = h.events[d.issue].action else {
                                    bail!("missing universal issue")
                                };
                                restriction.lifetime = true;
                                links.extend([source.token, f.bindings[s].token]);
                                if !named.insert(s) {
                                    continue;
                                }
                                f.bindings[s].label.clone()
                            }
                            Holder::Element { .. } | Holder::Tested { .. } => {
                                bail!("gap before a private use")
                            }
                            Holder::Lifetime {
                                slot: s,
                                receipt,
                                argument,
                            } => {
                                restriction.lifetime = true;
                                let Action::Borrow { source, .. } = h.events[d.issue].action else {
                                    bail!("missing issue")
                                };
                                links.push(source.token);
                                if let Some(r) = receipt {
                                    let selected = &h.shared.references[&r];
                                    ensure!(
                                        selected.slot == s
                                            && !h
                                                .issues(&selected.origin)?
                                                .iter()
                                                .any(|&head| self.keeps(head, d.issue)),
                                        "actual address passed off as lifetime only"
                                    );
                                }
                                if let Some((arg, call)) = argument {
                                    let (Action::Read { source, .. }
                                    | Action::Borrow { source, .. }) = h.events[arg].action
                                    else {
                                        bail!("no lifetime argument")
                                    };
                                    ensure!(
                                        source.slot == s && arg < gap.cut && gap.cut < call,
                                        "unavailable argument"
                                    );
                                    let (_, path) = &c.calls[&call];
                                    links.extend([source.token, *path]);
                                    if !waiting.insert(call) {
                                        continue;
                                    }
                                    waiting_for(call)
                                } else {
                                    let j = gap
                                        .active
                                        .binary_search(&s)
                                        .map_err(|_| anyhow::anyhow!("lifetime out of scope"))?;
                                    let actual = match gap.slots[j].state {
                                        State::Full(i) => Some(i),
                                        State::Empty => None,
                                        State::Moved(i) => match h.events[i].action {
                                            Action::Read { receipt, .. } => Some(receipt),
                                            _ => bail!("not a move"),
                                        },
                                    };
                                    ensure!(receipt == actual, "wrong lifetime receipt");
                                    links.push(f.bindings[s].token);
                                    if !named.insert(s) {
                                        continue;
                                    }
                                    f.bindings[s].label.clone()
                                }
                            }
                            Holder::Contribution { operand, build } => {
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
                                let r = h.shared.references.get(&receipt);
                                restriction.lifetime |=
                                    matches!(gap.slots[index].state, State::Moved(_));
                                let supplied = match gap.slots[index].state {
                                    State::Full(k) => k == receipt,
                                    State::Empty => false,
                                    State::Moved(k) => matches!(h.events[k].action,
                                        Action::Read { source, receipt: x, mode: Mode::Move }
                                        if source.slot == s && x == receipt),
                                };
                                ensure!(
                                    supplied
                                        && (match r {
                                            Some(r) if r.slot == s => h
                                                .issues(&r.origin)?
                                                .iter()
                                                .any(|&head| self.keeps(head, d.issue)),
                                            _ => false,
                                        } || h.shared.enclosed.get(&receipt).is_some_and(
                                            |p| p.by == d.by && p.issues.contains(&d.issue)
                                        )),
                                    "wrong holder at gap"
                                );
                                if !waiting.insert(receipt) {
                                    continue;
                                }
                                let v = &f.bindings[s];
                                if access.kind == BorrowKind::Mutable
                                    && (r.is_none_or(|r| r.origin != Origin::Issue(d.issue))
                                        || !matches!(v.ty, Kind::Mutable(_)))
                                {
                                    restriction.indirect = true;
                                }
                                if !named.insert(s) {
                                    continue;
                                }
                                links.push(v.token);
                                let supplier = if r.is_none() {
                                    Origin::Literal
                                } else if access.through {
                                    r.unwrap().origin
                                } else {
                                    self.supplier(r.unwrap().origin)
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
                                    h.held
                                        .get(&(call, d.issue))
                                        .and_then(|v| {
                                            v.iter().find_map(|&(i, s)| (i == operand).then_some(s))
                                        })
                                        .context("unrelated argument")?,
                                );
                                if access.kind == BorrowKind::Mutable
                                    && (operand != d.issue || h.weakened.contains(&operand))
                                {
                                    restriction.indirect = true;
                                }
                                let (_, path) = &c.calls[&call];
                                links.push(*path);
                                if !waiting.insert(call) {
                                    continue;
                                }
                                waiting_for(call)
                            }
                        };
                        let current = match d.by {
                            Holder::Named { slot, .. }
                            | Holder::Lifetime {
                                slot,
                                argument: None,
                                ..
                            }
                            | Holder::Parameter { slot } => Some(slot),
                            _ => None,
                        };
                        if let Some(s) = current {
                            if answer.demands.iter().any(|x| {
                                x.issue == d.issue
                                    && matches!(x.by,Holder::Parameter{slot} if slot==s)
                            }) {
                                label = format!("the lifetime of {}", f.bindings[s].label);
                            }
                        }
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
                        let usage = match end.last().map(|u| u.by) {
                            Some(Holder::Storage { last, .. } | Holder::Replaced { last, .. }) => {
                                match last {
                                    history::Requirement::Use(op) => (op, usize::MAX),
                                    history::Requirement::Entrance { turn } => {
                                        let t = &h.turns[turn];
                                        (t.start, t.fork.test.end)
                                    }
                                }
                            }
                            _ => completion(h, end),
                        };
                        ensure!(date == usage, "keepers disagree on the end of a borrow");
                    }
                    let last = *dates.values().max().context("missing last demand")?;
                    restriction.elements =
                        lifetime::elements(f, h, gap, slot, &answer.demands, &mut links)?;
                    if let Some(slot) = lifetime::via(h, &answer.demands) {
                        links.push(f.bindings[slot].token);
                        restriction.element_lifetime = Some(f.bindings[slot].label.clone());
                    }
                    let (date, turn) = h.date(last)?;
                    links.push(match turn {
                        Some(t) => arm_label(file, self.grid, &t.fork, t.arm)?.1,
                        None => self.last_token(last.0)?,
                    });
                    self.suppliers(&answer.demands, &mut links)?;
                    ensure!(!blocked || holders.is_empty(), "incompatible loans");
                    Line::Borrowed {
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
                            self.reference(c, slot, receipt, &mut links)?
                        }
                        State::Full(_) => Line::Full(name, b.ty.clone()),
                    }
                };
                let claim = Claim::AtBreak(
                    line,
                    answer.permissions(h.shared.caller_bound.contains(&slot)),
                );
                let mut word =
                    Sentence::at(Fact::Gap(i, slot), claim, b.token).to(other.map(|v| v.token));
                for site in links {
                    word = word.to(Some(site));
                }
                c.columns[slot].intervals.push(Interval {
                    first: gap.first,
                    last: gap.last,
                    state: if answer.hidden_by.is_some()
                        && matches!(answer.state, State::Full(_))
                        && answer.invalid.is_none()
                        && !blocked
                    {
                        Access::Hidden
                    } else if answer.exclusive {
                        Access::ReadWrite
                    } else if answer.read {
                        Access::Read
                    } else {
                        Access::None
                    },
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
        let rank = h
            .shared
            .loans
            .keys()
            .map(|&k| {
                let at = order::occurrence(h, k)?;
                Ok((
                    k,
                    *self
                        .end_order
                        .get(&at)
                        .context("missing simultaneous rank")?,
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let mut display: Vec<_> = h.shared.ends.iter().enumerate().collect();
        ensure!(
            display.windows(2).all(|pair| {
                let key = |i: usize| (completion(h, pair[i].1), pair[i].1.issue);
                key(0) < key(1)
            }),
            "wrong order of loan ends"
        );
        display.sort_by_key(|(_, e)| (completion(h, e), rank[&e.issue]));
        c.release_rank.resize(display.len(), 0);
        for (position, (id, end)) in display.into_iter().enumerate() {
            c.release_rank[id] = position;
            let k = end.issue;
            let point = completion(h, end);
            ensure!((k, usize::MAX) < point, "release before issue");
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
            let still = still.map(|place| Remaining {
                place,
                possible: false,
            });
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
                    let mut detached = false;
                    for r in departed {
                        if let Some(receipt) = r.receipt {
                            let direct = h.shared.references.get(&receipt);
                            let inside = h.shared.enclosed.get(&receipt);
                            ensure!(receipt<t.start && (direct.is_some_and(|v| v.slot==r.slot) ||
                                inside.is_some_and(|p|matches!(p.by,Holder::Named{slot,..} if slot==r.slot))),"wrong departing receipt");
                            ensure!(
                                h.last.get(&receipt).is_none_or(|&op| op < t.start),
                                "use after departing at this entrance"
                            );
                            detached |= !h.carries(receipt, k)?;
                        } else {
                            ensure!(
                                h.events[..t.start].iter().any(
                                    |e| matches!(e.action,Action::Empty{slot} if slot==r.slot)
                                ) && !h
                                    .shared
                                    .references
                                    .range(..t.start)
                                    .any(|(_, x)| x.slot == r.slot),
                                "wrong empty departure"
                            );
                            detached = true;
                        }
                        ensure!(
                            access.kind != BorrowKind::Reserved
                                && !r.uses.is_empty()
                                && r.uses.windows(2).all(|pair| pair[0].start < pair[1].start),
                            "wrong entrance end"
                        );
                        let var = &f.bindings[r.slot];
                        names.push(var.label.clone());
                        related.push(var.token);
                        related.extend_from_slice(&r.uses);
                    }
                    let (next, write) = self.next_write(point, departed.iter().map(|r| r.slot))?;
                    let claim = if detached {
                        Claim::Ends {
                            reset: false,
                            access,
                            owner: label,
                            still,
                        }
                    } else {
                        Claim::Away {
                            next,
                            here: departed
                                .iter()
                                .any(|r| self.reads_through[r.slot] > row)
                                .then(|| Self::alternative(t)),
                            access,
                            owner: label,
                            names,
                            still,
                        }
                    };
                    let mut word =
                        Sentence::at(Fact::Release(id), claim, site).to(Some(source.token));
                    for link in related {
                        word = word.to(Some(link));
                    }
                    if detached {
                        (row, word, None)
                    } else {
                        word = word.to(write);
                        let sender = &mut c.columns[from];
                        let after = if h.events[..t.start].iter().any(|e| {
                        matches!(e.action, Action::Read {receipt,mode:Mode::Move,..} if Some(receipt)==departed[0].receipt)
                    }) { Access::None } else { sender.full };
                        sender.add(t.start, row, word.clone(), after);
                        (row, word, Some(Subject::Slot(from)))
                    }
                }
                history::End::Use(l) => {
                    let last = self.last_token(l.after)?;
                    let row = h.events[l.after].row;
                    let (word, from) = match l.by {
                        Holder::Replaced { slot, .. } | Holder::Parameter { slot } => {
                            let reset = matches!(l.by, Holder::Replaced { .. });
                            if let Holder::Replaced { last: needed, .. } = l.by {
                                let valid = match needed {
                                    history::Requirement::Use(k) => k >= l.after,
                                    history::Requirement::Entrance { turn } => {
                                        h.turns[turn].start > l.after
                                    }
                                };
                                ensure!(
                                    slot == owner
                                        && valid
                                        && access.through
                                        && still.is_none()
                                        && matches!(h.events[l.after].action,Action::Write{target,..} if target.slot==slot)
                                        && h.shared.references.contains_key(&l.after),
                                    "wrong primary end"
                                );
                            } else {
                                ensure!(
                                    slot < f.parameters
                                        && access.through
                                        && matches!(h.events[l.after].action,Action::Retire{slot:s} if s==slot),
                                    "wrong input end"
                                );
                            }
                            (
                                Sentence::at(
                                    Fact::Release(id),
                                    Claim::Ends {
                                        reset,
                                        access,
                                        owner: label,
                                        still,
                                    },
                                    last,
                                )
                                .to(Some(source.token))
                                .to(Some(f.bindings[slot].token)),
                                None,
                            )
                        }
                        Holder::Tested { call } => {
                            ensure!(matches!(h.events[l.after].action, Action::InspectResult{call:k} if k==call)
                                && h.shared.enclosed.get(&call).is_some_and(|p| p.last==l.after && p.issues.contains(&k)),
                                "wrong end on reading the tag");
                            (
                                Sentence::at(
                                    Fact::Release(id),
                                    Claim::Ends {
                                        reset: false,
                                        access,
                                        owner: label,
                                        still,
                                    },
                                    last,
                                )
                                .to(Some(source.token)),
                                None,
                            )
                        }
                        Holder::Element { call } => {
                            ensure!(
                                call + 1 == l.after
                                    && h.shared.results.get(&call).is_some_and(|v| v.contains(&k))
                                    && access.direct_shared()
                                    && elements::copy(f, h.events, l.after)?
                                        .is_some_and(|(k, _)| k == call),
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
                        Holder::Lifetime { slot, argument, .. } => {
                            let mut word = Sentence::at(
                                Fact::Release(id),
                                Claim::Ends {
                                    reset: false,
                                    access,
                                    owner: label,
                                    still,
                                },
                                last,
                            )
                            .to(Some(source.token))
                            .to(Some(f.bindings[slot].token));
                            if let Some((arg, call)) = argument {
                                ensure!(
                                    matches!(h.events[l.after].action,Action::Complete{call:k} if call==k),
                                    "wrong end of argument"
                                );
                                let (Action::Read { source, .. } | Action::Borrow { source, .. }) =
                                    h.events[arg].action
                                else {
                                    bail!("unrelated argument")
                                };
                                word = word.to(Some(source.token));
                            }
                            (word, None)
                        }
                        Holder::Storage { slot, last } => {
                            ensure!(
                                slot == owner
                                    && match last {
                                        history::Requirement::Use(op) => op > l.after,
                                        history::Requirement::Entrance { turn } =>
                                            h.turns[turn].start > l.after,
                                    }
                                    && access.through
                                    && matches!(h.events[l.after].action,Action::Retire {slot:s} if s==owner),
                                "false storage end"
                            );
                            continue;
                        }
                        Holder::Contribution { operand, build } => {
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
                            let word =
                                Sentence::at(Fact::Release(id), claim, last).to(Some(source.token));
                            (word, Some(Subject::Build(build, number)))
                        }
                        Holder::Named { slot: s, receipt } => {
                            let direct = if let Some(r) = h.shared.references.get(&receipt) {
                                r.slot == s
                                    && h.issues(&r.origin)?.iter().any(|&head| self.keeps(head, k))
                            } else {
                                false
                            };
                            let whole = h
                                .shared
                                .enclosed
                                .get(&receipt)
                                .is_some_and(|v| v.by == l.by && v.issues.contains(&k));
                            ensure!(direct || whole, "bad release endpoints");
                            ensure!(
                                !h.named_after(receipt, l.after),
                                "holder used again after release"
                            );
                            let here = h
                                .turns
                                .iter()
                                .filter(|t| {
                                    t.start <= l.after
                                        && l.after < t.end
                                        && self.reads_through[s] > row
                                })
                                .map(Self::alternative)
                                .next_back();
                            let (next, write) = self.next_write(point, std::iter::once(s))?;
                            let claim = Claim::Release {
                                next,
                                here,
                                access,
                                still,
                                last: f.bindings[s].label.clone(),
                                line: row,
                                owner: label,
                            };
                            let word = Sentence::at(Fact::Release(id), claim, last)
                                .to(Some(source.token))
                                .to(write);
                            let sender = &mut c.columns[s];
                            let after = if matches!(h.events[l.after].action,Action::Read{source,mode:Mode::Move,..} | Action::Mention{source,receipt:None,..} if source.slot==s)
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
                            && !h.shared.ends.iter().any(|e| ((k, usize::MAX)..point).contains(&completion(h, e)))
                            && h.barriers.range(run).next().is_none()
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
                                        .find(|d| d.marks(k))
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
                let (point, rank) = position(h, &c.release_rank, mark);
                if (k, usize::MAX) <= point
                    && (point, rank) < (completion(h, l), Some(c.release_rank[id]))
                {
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
