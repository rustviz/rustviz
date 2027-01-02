//! A keeper can name an ancestor of the address it holds. Derive
//! that relation once from the actual suppliers. Then read the
//! releases and the intervals between them as separate obligations.
mod conflicts;
pub(in crate::steps::audit) use conflicts::extension;
mod order;
pub(super) use order::Point;
mod storage;
use super::*;
use crate::steps::words::{
    Alternative, BorrowedPlace, CallInputs, Coverage, EndCause, Keeper, KeptBy, Line, Need,
    NextValue, Readers, Remaining, Survival,
};
pub(in crate::steps::audit) use order::corresponding;
pub(in crate::steps::audit) use storage::After;

struct Loans<'a> {
    h: &'a Facts<'a>,
    f: &'a Function,
    file: &'a File,
    grid: &'a Grid,
    reads_through: &'a [Vec<usize>],
    peers: &'a [Facts<'a>],
    occurrences: &'a Occurrences,
}

impl Contract {
    // Work backwards from the two loans ending at this call.
    // The list contains exactly the saved operands. A lifetime
    // constraint alone does not identify an argument.
    pub(super) fn call_inputs(
        f: &Function,
        h: &Facts<'_>,
        end: &history::LoanEnd,
    ) -> Option<CallInputs> {
        let Holder::Argument { call, operand } = end.last()?.by else {
            return None;
        };
        let Action::Call {
            ref format,
            ref args,
            ..
        } = h.events[call].action
        else {
            return None;
        };
        let Action::Borrow { source, access, .. } = h.events[end.issue].action else {
            return None;
        };
        if access.kind != BorrowKind::Shared
            || args.len() < 2
            || (format.is_some() && end.issue == operand)
        {
            return None;
        }
        let repeated = h.shared.ends.iter().any(|other| {
            other.issue != end.issue && matches!(other.last().map(|u|u.by),
                Some(Holder::Argument { call: c, operand: k }) if c == call && (format.is_none() || k!=other.issue))
                && matches!(h.events[other.issue].action,
                    Action::Borrow { source: p, access: a, .. } if a == access && p.slot == source.slot)
        });
        if !repeated {
            return None;
        }
        let saved = &h.held[&(call, end.issue)];
        if format.is_some() {
            let mut seen = BTreeSet::new();
            let mut names = vec![];
            for &(id, _) in saved {
                let Action::Borrow { source, .. } = h.events[id].action else {
                    return None;
                };
                if seen.insert(source.slot) {
                    names.push(f.bindings[source.slot].label.clone());
                }
            }
            Some(CallInputs::Formatted(names))
        } else {
            Some(CallInputs::Positions(
                saved
                    .iter()
                    .map(|(id, _)| {
                        let position = args
                            .iter()
                            .position(|a| *a.address(h.events) == Input::From(*id))
                            .unwrap()
                            + 1;
                        Self::written_input(h, call, position)
                    })
                    .collect(),
            ))
        }
    }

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
            occurrences: &member.occurrences,
        };
        loans.releases(self)?;
        loans.gaps(self)?;
        loans.stretches(self)?;
        loans.reservations(self)?;
        loans.storage(self)
    }
}

impl Loans<'_> {
    fn supplier(&self, origin: Origin) -> Origin {
        match origin {
            Origin::Issue(id) if self.h.returned_by.contains_key(&id) => {
                Origin::Result(self.h.returned_by[&id])
            }
            _ => origin,
        }
    }

    // Check a promise about the next assignment on every
    // continuation of this prefix. On entry include that decision
    // and start the search before the first event in its arm.
    fn next_write(
        &self,
        point: (Id, usize),
        slots: impl Iterator<Item = Slot> + Clone,
    ) -> Result<(NextValue, Vec<Site>)> {
        let cut = point.0 + usize::from(point.1 == usize::MAX);
        let prefix = self
            .h
            .turns
            .partition_point(|t| (t.start, t.fork.test.end) <= point);
        let mut possible = BTreeSet::new();
        let mut site = None;
        for peer in self.peers {
            if peer.entry != self.h.entry
                || peer.turns.len() < prefix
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
                let found = peer
                    .shared
                    .references
                    .range(cut..)
                    .find(|(_, r)| r.slot == s);
                if let Some((&k, _)) = found {
                    let Action::Write { target, rhs, .. } = peer.events[k].action else {
                        bail!("not an assignment after the last use")
                    };
                    ensure!(
                        target.token != self.f.bindings[s].token,
                        "the next assignment cannot be the declaration"
                    );
                    let end = peer.end(k)?;
                    possible.insert(Some((
                        s,
                        target.token.start,
                        target.token.end,
                        rhs.end,
                        end,
                    )));
                    site = Some((target.token, rhs));
                } else {
                    possible.insert(None);
                }
            }
        }
        ensure!(!possible.is_empty(), "no visit for an end");
        Ok(match site {
            None => (NextValue::None, vec![]),
            Some((t, rhs)) if possible.len() == 1 => {
                let sites = if t.last == rhs.last {
                    vec![t]
                } else {
                    vec![self.grid.ending(rhs)?, t]
                };
                (NextValue::On(rhs.last), sites)
            }
            Some(_) => (NextValue::Varies, vec![]),
        })
    }

    // Read the containing turns directly from their half-open
    // intervals. Even a turn with no events has an entrance.
    fn here(
        &self,
        point: (Id, usize),
        line: usize,
        names: impl Iterator<Item = Slot> + Clone,
    ) -> Option<Alternative> {
        let t = self.h.turns.iter().rev().find(|t| {
            (t.start, t.fork.test.end) <= point
                && point < (t.end, t.fork.extent.end)
                && self.peers.iter().zip(self.reads_through).any(|(h, reads)| {
                    names.clone().any(|s| reads[s] > line)
                        && h.turns
                            .iter()
                            .any(|p| p.fork.extent == t.fork.extent && p.arm != t.arm)
                })
        })?;
        Some(
            if matches!(t.fork.arms[0].label, history::Label::Case { .. }) {
                Alternative::Arm
            } else {
                Alternative::Branch
            },
        )
    }

    fn keeps(&self, head: Id, issue: Id) -> bool {
        self.h
            .paths
            .get(&head)
            .is_some_and(|p| p.binary_search(&issue).is_ok())
    }

    fn last_tokens(&self, k: Id) -> Result<(Site, Option<Site>)> {
        Contract::last_tokens(self.file, self.grid, self.f, self.h, k)
    }

    fn temporary(&self, operand: Id, call: Id) -> Result<Site> {
        let events = self.h.events;
        ensure!(
            operand < call
                && matches!(&events[call].action,
            Action::Call {args,..} if args.contains(&Input::From(operand))),
            "unrelated argument place"
        );
        match &events[operand].action {
            Action::Save { choice, result, .. } if result.is_reference() => Ok(*choice),
            Action::Call { path, result, .. } if result.is_reference() => Ok(*path),
            _ => bail!("missing argument place"),
        }
    }

    // A saved operand can keep an issue through the lifetime
    // of a contributing name even when the address now comes
    // from the caller. In that case the operand has no sender.
    fn lifetime_input(&self, slot: Slot, receipt: Option<Id>, arg: Id, call: Id) -> Result<Site> {
        let h = self.h;
        ensure!(
            matches!(&h.events[call].action, Action::Call {args, ..} if args.iter().any(|a| a.address(h.events)==&Input::From(arg))),
            "unrelated argument"
        );
        let names = |k: Id| {
            matches!(h.events[k].action,
            Action::Read{source, receipt:r, ..} | Action::Borrow{source, receipt:r, ..}
            if source.slot == slot && Some(r)==receipt)
        };
        match h.events[arg].action {
            Action::Read { source, .. } | Action::Borrow { source, .. } if names(arg) => {
                Ok(source.token)
            }
            Action::Call { path, .. }
                if h.shared
                    .contributing
                    .get(&arg)
                    .is_some_and(|inputs| inputs.iter().copied().any(names)) =>
            {
                Ok(path)
            }
            _ => bail!("no contributing name for lifetime argument"),
        }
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
            let id = match d.by {
                Holder::Element { .. } => bail!("gap at an element copy"),
                Holder::Lifetime { .. } | Holder::Temporary { .. } | Holder::Parameter { .. } => {
                    continue
                }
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
                ..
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
            let mut holders = BTreeSet::new();
            let mut links = vec![];
            let mut demands = vec![];
            let mut lifetime = false;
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
                let r = &h.shared.references[&receipt];
                issues.insert(issue);
                holders.insert(r.slot);
                let slot = r.slot;
                // The final read on this visit may precede the
                // reservation. Only the reachable use in a sibling
                // then accounts for this holder at the call site.
                if let Some(&at) = h.last.get(&receipt).filter(|&&at| at > id) {
                    let (Action::Read { source, .. }
                    | Action::Load { source, .. }
                    | Action::Borrow { source, .. }
                    | Action::Mention { source, .. }) = h.events[at].action
                    else {
                        bail!("missing read at reservation")
                    };
                    ensure!(source.slot == slot, "wrong reader");
                    links.push(source.token);
                }
                let end = h
                    .shared
                    .ends
                    .iter()
                    .find(|e| e.issue == issue)
                    .context("missing reader end")?;
                ensure!(
                    h.shared.loans[&issue].owner == loan.owner,
                    "shared reader of another receiver"
                );
                match &end.point {
                    history::End::Entry { turn, .. } => {
                        let t = &h.turns[*turn];
                        links.push(arm_label(self.file, self.grid, &t.fork, t.arm)?.1);
                    }
                    history::End::Use(u) => {
                        let (at, finish) = self.last_tokens(u.after)?;
                        links.push(at);
                        links.extend(finish);
                    }
                }
                demands.push(d);
            }
            let names = Readers::Present {
                holders: holders
                    .into_iter()
                    .map(|s| f.bindings[s].label.clone())
                    .collect(),
                lifetime,
                loans: issues.len(),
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
    // The last demand can be later than the close of the pointer
    // through which the object was borrowed. Read its actual token.
    fn stretches(&self, c: &mut Contract) -> Result<()> {
        use crate::steps::words::Stretch;
        let h = self.h;
        for &i in h.shared.suspended.keys() {
            let Action::Borrow { source, access, .. } = h.events[i].action else {
                bail!("suspended issue without a borrow")
            };
            let slot = h.shared.loans[&i].owner;
            ensure!(
                slot == source.slot && access.kind != BorrowKind::Reserved,
                "wrong continuing loan"
            );
            let head = self.f.iteration.as_ref().context("missing loop")?.keyword;
            let word = Sentence::at(
                Fact::Between(slot, i),
                Claim::Between(
                    c.columns[slot].label.clone(),
                    Stretch::Borrow {
                        access,
                        until: vec![],
                    },
                ),
                source.token,
            )
            .to(Some(head));
            ensure!(
                c.loans_inside.insert(i, word).is_none(),
                "two restrictions on one issue"
            );
        }
        for end in &h.shared.ends {
            let i = end.issue;
            let Action::Borrow { source, access, .. } = h.events[i].action else {
                bail!("issue without a borrow")
            };
            let slot = h.shared.loans[&i].owner;
            ensure!(slot == source.slot, "wrong owner of a loan");
            let ((token, finish), row) = match end.requirement() {
                history::Requirement::Across { .. } => {
                    let head = self.f.iteration.as_ref().context("no header")?.keyword;
                    ((head, None), head.first)
                }
                history::Requirement::Use(last) => (self.last_tokens(last)?, h.end(last)?),
                history::Requirement::Entrance { turn } => {
                    let step = &h.turns[turn];
                    let (_, site) = arm_label(self.file, self.grid, &step.fork, step.arm)?;
                    ((site, None), site.first)
                }
            };
            let detail = match access.kind {
                BorrowKind::Shared | BorrowKind::Mutable => Stretch::Borrow {
                    access,
                    until: if matches!(end.requirement(), history::Requirement::Across { .. }) {
                        vec![]
                    } else {
                        vec![row]
                    },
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
                Claim::Between(
                    c.columns
                        .get(slot)
                        .context("unknown borrowed column")?
                        .label
                        .clone(),
                    detail,
                ),
                source.token,
            )
            .to(Some(token))
            .to(finish);
            ensure!(
                c.loans_inside.insert(i, word).is_none(),
                "duplicate loan date"
            );
        }
        Ok(())
    }

    fn gaps(&self, c: &mut Contract) -> Result<()> {
        let (h, f, file) = (self.h, self.f, self.file);
        let conflicts = self.conflicts(c)?;
        for (&receipt, loss) in &conflicts {
            let slot = loss.slot;
            let name = &f.bindings[slot];
            let act = self.occurrences.cite(
                &f.bindings[loss.owner],
                loss.action_through,
                loss.cause.clone(),
                loss.links[2],
                loss.line,
                None,
                h.prior_loss(loss.issue, loss.lost),
            )?;
            let word = Sentence::at(
                Fact::Between(slot, receipt),
                Claim::Between(
                    name.label.clone(),
                    crate::steps::words::Stretch::Conflict(crate::steps::words::Conflicts {
                        arrivals: act.visits,
                        acts: vec![act],
                    }),
                ),
                name.token,
            )
            .with_sites(&loss.links);
            c.conflicts.insert(receipt, word);
        }
        c.obstacles = conflicts
            .iter()
            .map(|(&receipt, conflict)| (receipt, conflict.links))
            .collect();
        let mut until = BTreeMap::new();
        for e in &h.shared.ends {
            ensure!(until.insert(e.issue, e).is_none(), "two ends on a chain");
        }
        ensure!(
            h.shared.loans.keys().all(|i| {
                let paid = until.contains_key(i);
                let crosses = h.shared.suspended.contains_key(i);
                if Some(*i) == h.shared.returned {
                    !paid && !crosses
                } else {
                    !(paid && crosses) && (paid || crosses || *i < h.first)
                }
            }),
            "wrong set of releases"
        );
        for (i, gap) in h.gaps.iter().enumerate() {
            // Derive the number of loans from the transitions. Two
            // holders can carry one and one call can hold several.
            let mut open = BTreeMap::<Slot, BTreeSet<Id>>::new();
            for (&issue, loan) in h.shared.loans.range(..gap.cut) {
                let Some(end) = until.get(&issue) else {
                    if h.shared.suspended.contains_key(&issue) {
                        open.entry(loan.owner).or_default().insert(issue);
                    }
                    continue;
                };
                let active = match end.point {
                    history::End::Use(u) => gap.cut <= u.after,
                    history::End::Entry { turn, .. } => {
                        let t = &h.turns[turn];
                        (gap.cut, gap.byte(&file.lines)) <= (t.start, t.fork.test.end)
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
                    State::Full(receipt) => conflicts
                        .get(&receipt)
                        .filter(|x| h.prior_loss(x.issue, x.lost) || x.precedes(gap, file)),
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
                    let origin = self.supplier(h.shared.references[&receipt].origin);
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
                                owners.contains(&crate::steps::audit::borrowed_name(
                                    &f.bindings[o.owner].label,
                                    o.borrowed_through
                                )),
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
                                alternatives: vec![],
                            })
                        }
                        _ => None,
                    };
                    links.extend(o.links);
                    Line::Invalid {
                        borrowed: if o.borrowed_through {
                            BorrowedPlace::Referent
                        } else {
                            BorrowedPlace::Binding
                        },
                        via,
                        through: o.action_through,
                        name,
                        owner: f.bindings[o.owner].label.clone(),
                        cause: o.cause.clone(),
                        line: o.line,
                        hidden,
                    }
                } else if !answer.demands.is_empty() {
                    let mut claims = Vec::new();
                    let mut named = BTreeSet::new();
                    let mut through = None;
                    let mut dates = BTreeMap::new();
                    let mut exclusive = None;
                    for d in &answer.demands {
                        let l = &h.shared.loans[&d.issue];
                        let date = *h
                            .through_use
                            .get(&(d.issue, d.by))
                            .context("undated keeper")?;
                        let end = dates.entry(d.issue).or_insert(date);
                        *end = (*end).max(date);
                        ensure!(
                            l.owner == slot && d.issue < gap.cut && due.contains(&d.issue),
                            "wrong outstanding obligation"
                        );
                        let Action::Borrow { access, .. } = h.events[d.issue].action else {
                            bail!("not a loan")
                        };
                        ensure!(
                            *through.get_or_insert(access.through) == access.through,
                            "mixed targets"
                        );
                        if access.kind != BorrowKind::Shared {
                            ensure!(
                                *exclusive.get_or_insert(d.issue) == d.issue,
                                "two mutable loans"
                            );
                            blocked = access.kind == BorrowKind::Mutable;
                        }
                        let (by, need, name) = match d.by {
                            Holder::Element { .. }
                            | Holder::Storage { .. }
                            | Holder::Replaced { .. } => {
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
                                links.extend([source.token, f.bindings[s].token]);
                                (KeptBy::Name(s), Need::Input, f.bindings[s].label.clone())
                            }
                            Holder::Temporary { operand, call } => {
                                let Action::Borrow { source, .. } = h.events[d.issue].action else {
                                    bail!("missing issue")
                                };
                                ensure!(
                                    operand < gap.cut && gap.cut < call,
                                    "unavailable argument place"
                                );
                                let path = c.calls[&call].1;
                                links.extend([source.token, self.temporary(operand, call)?, path]);
                                (
                                    KeptBy::Call(path.start),
                                    Need::Lifetime,
                                    c.calls[&call].0.clone(),
                                )
                            }
                            Holder::Lifetime {
                                slot: s,
                                receipt,
                                argument,
                            } => {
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
                                    let input = self.lifetime_input(s, receipt, arg, call)?;
                                    ensure!(
                                        arg < gap.cut && gap.cut < call,
                                        "unavailable argument"
                                    );
                                    let path = c.calls[&call].1;
                                    links.extend([input, path]);
                                    (
                                        KeptBy::Call(path.start),
                                        Need::Lifetime,
                                        c.calls[&call].0.clone(),
                                    )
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
                                    (KeptBy::Name(s), Need::Lifetime, f.bindings[s].label.clone())
                                }
                            }
                            Holder::Named { slot: s, receipt } => {
                                let index = gap
                                    .active
                                    .binary_search(&s)
                                    .map_err(|_| anyhow::anyhow!("missing holder"))?;
                                let r = &h.shared.references[&receipt];
                                let moved = matches!(gap.slots[index].state, State::Moved(_));
                                let supplied = match gap.slots[index].state {
                                    State::Full(k) => k == receipt,
                                    State::Empty => false,
                                    State::Moved(k) => matches!(h.events[k].action,
                                        Action::Read { source, receipt: x, mode: Mode::Move }
                                        if source.slot == s && x == receipt),
                                };
                                ensure!(
                                    supplied
                                        && r.slot == s
                                        && h.issues(&r.origin)?
                                            .iter()
                                            .any(|&head| self.keeps(head, d.issue)),
                                    "wrong holder at gap"
                                );
                                let v = &f.bindings[s];
                                let need = if moved {
                                    Need::Lifetime
                                } else if access.kind == BorrowKind::Mutable
                                    && (r.origin != Origin::Issue(d.issue)
                                        || !matches!(v.ty, Kind::Mutable(_)))
                                {
                                    Need::Derived
                                } else {
                                    Need::Address
                                };
                                links.push(v.token);
                                ensure!(named.insert((s, d.issue)), "duplicate actual holder");
                                (KeptBy::Name(s), need, v.label.clone())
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
                                let through = operand != d.issue
                                    || h.shared.forwarded.get(&operand).is_some_and(|steps| {
                                        steps.iter().any(|t| t.kind == BorrowKind::Shared)
                                    });
                                let need = if access.kind == BorrowKind::Mutable && through {
                                    Need::Derived
                                } else {
                                    Need::Address
                                };
                                let site = c.calls[&call].1;
                                links.push(site);
                                (KeptBy::Call(site.start), need, c.calls[&call].0.clone())
                            }
                        };
                        let from = match d.by {
                            Holder::Named { receipt, .. } => {
                                let direct = h.shared.references[&receipt].origin;
                                let source = if access.through {
                                    direct
                                } else {
                                    self.supplier(direct)
                                };
                                let via =
                                    c.via(source, &mut links)?.filter(|_| need < Need::Lifetime);
                                if via.is_some()
                                    && access.through
                                    && access.kind == BorrowKind::Mutable
                                {
                                    // An input to a shared result may derive from
                                    // this exclusive issue. A mutable result in
                                    // this class takes only a direct borrow.
                                    ensure!(
                                        matches!(source, Origin::Result(_))
                                            && h.issues(&source)?.iter().any(|&head| {
                                                head != d.issue && self.keeps(head, d.issue)
                                            }),
                                        "missing ancestor of result input"
                                    );
                                }
                                via
                            }
                            _ => None,
                        };
                        claims.push((
                            access,
                            Keeper {
                                by,
                                name,
                                need,
                                from,
                            },
                        ));
                    }
                    claims.sort_by_key(|(access, k)| (*access, k.by));
                    let mut restrictions = vec![];
                    for group in claims.chunk_by(|a, b| a.0 == b.0) {
                        let access = group[0].0;
                        ensure!(
                            !blocked || access.kind == BorrowKind::Mutable,
                            "incompatible loans"
                        );
                        let mut holders = vec![];
                        for uses in group.chunk_by(|a, b| a.1.by == b.1.by) {
                            let mut k = uses[0].1.clone();
                            k.need = uses.iter().map(|u| u.1.need).max().unwrap();
                            if uses.iter().any(|u| u.1.from != k.from) {
                                k.from = None;
                            }
                            holders.push(k);
                        }
                        restrictions.push(Restriction {
                            access,
                            holders,
                            coverage: Coverage::LOCAL,
                        });
                    }
                    // Each issue has to agree on its own, even where
                    // the sentence gives only the last of several ends.
                    for (issue, &date) in &dates {
                        if h.shared.suspended.contains_key(issue) {
                            ensure!(
                                date == (h.events.len(), usize::MAX),
                                "suspended issue with a local end"
                            );
                            continue;
                        }
                        let end = until[issue];
                        let usage = match end.last().map(|u| u.by) {
                            Some(Holder::Storage { last, .. } | Holder::Replaced { last, .. }) => {
                                match last {
                                    history::Requirement::Use(op)
                                    | history::Requirement::Across { cut: op } => (op, usize::MAX),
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
                    let until = if last == (h.events.len(), usize::MAX) {
                        links.push(f.iteration.as_ref().context("no test")?.keyword);
                        for issue in dates.keys() {
                            if let Some(debts) = h.shared.suspended.get(issue) {
                                for d in debts {
                                    links.extend(d.uses.iter().copied());
                                }
                            }
                        }
                        vec![]
                    } else {
                        let (date, turn) = h.date(last)?;
                        if let Some(t) = turn {
                            links.push(arm_label(file, self.grid, &t.fork, t.arm)?.1);
                        } else {
                            let (at, finish) = self.last_tokens(last.0)?;
                            links.push(at);
                            links.extend(finish);
                        }
                        vec![date]
                    };
                    self.suppliers(&answer.demands, &mut links)?;
                    Line::Borrowed {
                        restrictions,
                        owner: name,
                        several: due.len() > 1,
                        until,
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
                if let Some(end) = gap.inline {
                    let token = file
                        .range(end.checked_sub(1).context("no terminator")?, end)
                        .context("bad inline edit")?;
                    ensure!(
                        matches!(fragment(file, token), Some(";" | "}")),
                        "incomplete item"
                    );
                }
                c.columns[slot].intervals.push(Interval {
                    inline: gap.inline,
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
        if h.shared.ends.is_empty() && h.shared.suspended.is_empty() {
            return Ok(());
        }
        let mut joined = BTreeSet::new();
        let mut due = h
            .shared
            .loans
            .keys()
            .copied()
            .take_while(|&k| k < h.first)
            .filter(|k| {
                !h.shared.ends.iter().any(|e| e.issue == *k) && !h.shared.suspended.contains_key(k)
            })
            .collect::<BTreeSet<_>>();
        let mut ends = h.shared.ends.iter().peekable();
        let mut display: Vec<_> = h.shared.ends.iter().enumerate().collect();
        display.sort_by_key(|(i, _)| c.release_rank[*i]);
        for (id, end) in display {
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
                coverage: Coverage::LOCAL,
            });
            let Action::Borrow { source, access, .. } = h.events[k].action else {
                bail!("issue")
            };
            ensure!(source.slot == owner, "wrong release owner");
            let label = c.columns[owner].label.clone();
            let payment = |why: EndCause| {
                let mut issued = vec![];
                if matches!(why, EndCause::Reassigned(None)) {
                    issued.push(source.token.first);
                }
                Claim::Release {
                    together: None,
                    arguments: Contract::call_inputs(f, h, end),
                    owner: label,
                    access,
                    why,
                    still,
                    issued,
                }
            };
            let (row, word, from) = match &end.point {
                history::End::Entry { turn, departed } => {
                    let t = &h.turns[*turn];
                    let site = arm_label(self.file, self.grid, &t.fork, t.arm)?.1;
                    let row = if let Some(s) = f
                        .iteration
                        .as_ref()
                        .filter(|s| s.test == Some(t.fork.test) && t.arm == 1)
                    {
                        s.body.last
                    } else {
                        t.fork.entrance_row(t.arm)
                    };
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
                            let reference = h
                                .shared
                                .references
                                .get(&receipt)
                                .context("no departing reference")?;
                            ensure!(
                                reference.slot == r.slot && receipt < t.start,
                                "wrong departing reference"
                            );
                            ensure!(
                                h.last.get(&receipt).is_none_or(|&op| op < t.start),
                                "use after departing at this entrance"
                            );
                            detached |= !h
                                .issues(&reference.origin)?
                                .iter()
                                .any(|&head| self.keeps(head, k));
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
                    let why = EndCause::Last {
                        next,
                        here: self.here(
                            point,
                            t.fork.entrance_row(t.arm),
                            departed.iter().map(|r| r.slot),
                        ),
                        names,
                        line: None,
                    };
                    let claim = payment(why);
                    let mut word =
                        Sentence::at(Fact::Release(id), claim, site).to(Some(source.token));
                    for link in related {
                        word = word.to(Some(link));
                    }
                    word = word.with_sites(&write);
                    if detached {
                        (row, word, None)
                    } else {
                        let sender = &mut c.columns[from];
                        let after = if h.events[..t.start].iter().any(|e| {
                        matches!(e.action, Action::Read {receipt,mode:Mode::Move,..} if Some(receipt)==departed[0].receipt)
                    }) { Access::None } else { sender.full };
                        sender.add(t.start, row, word.clone(), after);
                        (row, word, Some(Subject::Slot(from)))
                    }
                }
                history::End::Use(l) => {
                    let (last, finish) = self.last_tokens(l.after)?;
                    let release = |claim| {
                        Sentence::at(Fact::Release(id), claim, last)
                            .to(Some(source.token))
                            .to(finish)
                    };
                    let row = h.events[l.after].row;
                    // The last need of the name is checked even if
                    // the address came from a different actual place.
                    let last_name = |s: Slot, r: Option<Id>| -> Result<(EndCause, Vec<Site>)> {
                        let value = match r {
                            Some(r) => {
                                ensure!(
                                    h.shared.references[&r].slot == s,
                                    "last use of another slot"
                                );
                                r
                            }
                            None => h.events[..l.after]
                                .iter()
                                .rposition(|e| matches!(e.action,Action::Empty{slot} if slot==s))
                                .context("no declaration for a lifetime")?,
                        };
                        ensure!(
                            !h.named_after(value, l.after),
                            "holder used again after release"
                        );
                        let date = h.end(l.after)?;
                        let here = self.here(point, date, std::iter::once(s));
                        let (next, write) = self.next_write(point, std::iter::once(s))?;
                        Ok((
                            EndCause::Last {
                                next,
                                here,
                                names: vec![f.bindings[s].label.clone()],
                                line: Some(date),
                            },
                            write,
                        ))
                    };
                    let (word, from) = match l.by {
                        Holder::Element { call } => {
                            ensure!(
                                call + 1 == l.after
                                    && h.shared.results.get(&call).is_some_and(|heads| heads
                                        .iter()
                                        .any(|&head| self.keeps(head, k)))
                                    && matches!(h.events[l.after].action,
                                        Action::Write { input: Input::From(j), .. } if call == j),
                                "wrong end after element copy"
                            );
                            let claim = payment(EndCause::AfterCopy);
                            (release(claim), Some(Subject::Call(call)))
                        }
                        Holder::Replaced { slot, .. } | Holder::Parameter { slot } => {
                            let reset = matches!(l.by, Holder::Replaced { .. });
                            if let Holder::Replaced { last: needed, .. } = l.by {
                                let valid = match needed {
                                    history::Requirement::Use(k) => {
                                        k >= l.after && k < h.events.len()
                                    }
                                    history::Requirement::Across { cut } => {
                                        h.to.is_some() && cut == h.events.len()
                                    }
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
                            let recipient =
                                h.shared
                                    .references
                                    .range(..l.after)
                                    .find_map(|(&r, address)| {
                                        if !reset
                                            || address.origin != Origin::Issue(k)
                                            || address.slot == owner
                                        {
                                            return None;
                                        }
                                        match h.events[r].action {
                                            Action::Write {
                                                target,
                                                input: Input::From(i),
                                                ..
                                            } if i == k => Some(target),
                                            _ => None,
                                        }
                                    });
                            let why = if reset {
                                EndCause::Reassigned(
                                    recipient.map(|target| f.bindings[target.slot].label.clone()),
                                )
                            } else {
                                EndCause::Lifetime
                            };
                            (
                                release(payment(why))
                                    .to(Some(f.bindings[slot].token))
                                    .to(recipient.map(|target| target.token)),
                                None,
                            )
                        }
                        Holder::Temporary { operand, call } => {
                            ensure!(
                                matches!(h.events[l.after].action, Action::Complete {call:k} if k==call),
                                "wrong end of argument place"
                            );
                            let why = EndCause::Call(
                                c.calls.get(&call).context("unidentified return")?.0.clone(),
                            );
                            (
                                release(payment(why)).to(Some(self.temporary(operand, call)?)),
                                None,
                            )
                        }
                        Holder::Lifetime {
                            slot,
                            argument,
                            receipt,
                        } => {
                            let (why, input) = if let Some((arg, call)) = argument {
                                ensure!(
                                    matches!(h.events[l.after].action,Action::Complete{call:k} if call==k),
                                    "wrong end of argument"
                                );
                                let site = self.lifetime_input(slot, receipt, arg, call)?;
                                (
                                    EndCause::Call(
                                        c.calls
                                            .get(&call)
                                            .context("unidentified return")?
                                            .0
                                            .clone(),
                                    ),
                                    vec![site],
                                )
                            } else {
                                last_name(slot, receipt)?
                            };
                            let word = release(payment(why))
                                .to(Some(f.bindings[slot].token))
                                .with_sites(&input);
                            (word, None)
                        }
                        Holder::Storage { slot, last } => {
                            ensure!(
                                slot == owner
                                    && match last {
                                        history::Requirement::Use(op) =>
                                            op > l.after && op < h.events.len(),
                                        history::Requirement::Across { cut } =>
                                            h.to.is_some() && cut == h.events.len(),
                                        history::Requirement::Entrance { turn } =>
                                            h.turns[turn].start > l.after,
                                    }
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
                                    && h.issues(&r.origin)?.iter().any(|&head| self.keeps(head, k)),
                                "bad release endpoints"
                            );
                            let (why, write) = last_name(s, Some(receipt))?;
                            let claim = payment(why);
                            let word = release(claim).with_sites(&write);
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
                            let (name, _) = &c.calls[&call];
                            let claim = payment(
                                if c.unused.contains(&call) && h.shared.results[&call].contains(&k)
                                {
                                    EndCause::Unused(name.clone())
                                } else {
                                    EndCause::Call(name.clone())
                                },
                            );
                            let mut word = release(claim);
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
                            (word, Some(Subject::Call(call)))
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
                        sign: None,
                        row,
                        from,
                        to: Subject::Slot(owner),
                        moves: false,
                        word,
                    },
                );
            }
        }
        // A suspension is still open on every later change.
        for &issue in h.shared.suspended.keys() {
            let owner = h.shared.loans[&issue].owner;
            let Action::Borrow { access, .. } = h.events[issue].action else {
                bail!("no issue")
            };
            for mark in &mut c.columns[owner].changes {
                if (issue, usize::MAX) <= position(h, &c.release_rank, mark).0 {
                    ensure!(
                        matches!(mark.after, Some(Access::Read | Access::ReadWrite)),
                        "move during an outstanding loan"
                    );
                    mark.after = Some(if access.kind == BorrowKind::Mutable {
                        Access::None
                    } else {
                        Access::Read
                    });
                }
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
