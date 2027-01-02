//! Check each cause once on its own visit. A question must cite
//! precisely the obstacle already passed by its current receipt.
use super::*;

pub(super) struct Conflict {
    after: (Id, usize),
    pub lost: Loss,
    pub issue: Id,
    pub slot: Slot,
    pub owner: Slot,
    pub through: bool,
    pub links: [Site; 3],
    pub cause: Why,
    pub line: usize,
}

impl Conflict {
    pub fn precedes(&self, gap: &history::Gap, file: &File) -> bool {
        self.after < (gap.cut, gap.byte(&file.lines))
    }
}

impl Loans<'_> {
    pub(super) fn conflicts(&self, c: &Contract) -> Result<BTreeMap<Id, Conflict>> {
        let (h, f, file) = (self.h, self.f, self.file);
        let mut results = BTreeMap::new();
        let mut obstacles = Vec::new();
        for (&receipt, r) in &h.shared.references {
            let Some(lost) = r.lost else { continue };
            let issue = match r.origin {
                Origin::Issue(head) => {
                    let issue = r.ancestor.unwrap_or(head);
                    ensure!(self.keeps(head, issue), "wrong cause of expiry");
                    issue
                }
                Origin::Result(_) => {
                    ensure!(r.ancestor.is_none(), "result with mutable ancestor");
                    // Basis derived these losses from the ordered accesses
                    // on this path, including the parents of the immediate
                    // inputs. On a tie use the first issue in event order.
                    let issue = r
                        .conflicts
                        .iter()
                        .filter_map(|&(k, cause)| (cause == lost).then_some(k))
                        .min()
                        .context("no requirement on invalidated value")?;
                    ensure!(
                        h.issues(&r.origin)?.iter().any(|&k| self.keeps(k, issue)),
                        "lost loan outside the result's inputs"
                    );
                    issue
                }
                Origin::Parameter(_) | Origin::Literal | Origin::Element(_) => {
                    bail!("expired external reference")
                }
            };
            ensure!(
                issue < receipt && r.conflicts.contains(&(issue, lost)),
                "missing cause of expiry"
            );
            if !h.shared.blocked.contains_key(&receipt) {
                obstacles.push((receipt, r.slot, issue, lost, None));
            }
        }
        for (&receipt, b) in &h.shared.blocked {
            let held = h
                .shared
                .enclosed
                .get(&receipt)
                .context("missing lifetime holder")?;
            let Holder::Named { slot, receipt: id } = held.by else {
                bail!("obstacle outside a column")
            };
            ensure!(
                id == receipt && held.issues.contains(&b.issue),
                "wrong lifetime obstacle"
            );
            obstacles.push((receipt, slot, b.issue, b.cause, b.bridge));
        }
        for (receipt, slot, issue, lost, bridge) in obstacles {
            let mut found = obstacle(file, f, h, c, slot, issue, lost)?;
            if let Some(id) = bridge {
                found.after = (id, usize::MAX);
            }
            results.insert(receipt, found);
        }
        Ok(results)
    }
}

fn obstacle(
    file: &File,
    f: &Function,
    h: &Facts<'_>,
    c: &Contract,
    slot: Slot,
    issue: Id,
    lost: Loss,
) -> Result<Conflict> {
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
    // An event at k is beyond a gap of cut k. A block can
    // have closed at just this cut. Resolve this order by its brace.
    let mut at = usize::MAX;
    let (cut, cause, through, token, line) = match lost {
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
            (k, Why::Move, false, source.token, h.events[k].row)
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
            let indirect = matches!(
                h.events[k].action,
                Action::DropThrough { .. } | Action::Store { .. }
            );
            (k, Why::Assignment, indirect, target.token, row)
        }
        Loss::Borrow(k) | Loss::SharedBorrow(k) | Loss::Reservation(k) => {
            let Action::Borrow { source, access, .. } = h.events[k].action else {
                bail!("missing borrow");
            };
            ensure!(source.slot == x, "wrong conflicting issue");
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
            (k, why, access.through, source.token, h.events[k].row)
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
                initial.kind == BorrowKind::Mutable && source.slot == x,
                "compatible read"
            );
            let indirect = matches!(h.events[k].action, Action::Load { .. });
            (k, Why::Read, indirect, source.token, h.events[k].row)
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
                    && matches!(h.events[id-1].action,Action::Read{source,mode:Mode::Update,..} | Action::Load{source,implicit:true,..} if source==target),
                "different compound store"
            );
            let indirect = matches!(h.events[k].action, Action::Store { .. });
            (
                k,
                Why::Update,
                indirect,
                target.token,
                c.assignment(h, k)?.0,
            )
        }
        Loss::Activation(call) => {
            let (_, source, access) = activations::reservations(h, call)
                .find(|(_, place, _)| place.slot == x)
                .context("missing activation")?;
            let after = call.checked_sub(1).context("missing activation date")?;
            ensure!(
                issue < after
                    && matches!(h.events[after].action,Action::Complete {call:c} if c==call),
                "wrong activation"
            );
            let Action::Call { path, .. } = h.events[call].action else {
                bail!("activation without a call")
            };
            let date = h.end(after)?;
            let name = &c.calls[&call].0;
            let why = if owner.mutable && access.through {
                Why::Checked(name.clone())
            } else {
                Why::Activation(
                    (path.first < date
                        || (access.through || !h.turns.is_empty()) && source.token.first < date)
                        .then(|| name.clone()),
                )
            };
            (call, why, access.through, path, date)
        }
        Loss::Close(s) => {
            ensure!(s == x, "wrong end of storage");
            let close = h
                .closes
                .iter()
                .find(|c| c.slots.contains(&s))
                .context("unrecorded close")?;
            ensure!(
                close.block == owner.scope && !initial.through,
                "wrong closing block"
            );
            at = close.block.end - 1;
            (
                close.cut,
                Why::End,
                false,
                end_token(file, owner.scope, "}")?,
                owner.scope.last,
            )
        }
    };
    ensure!(issue < cut, "the conflict must follow the issue");

    // The date and the address need not be on the same line.
    let place = file.lines.partition_point(|&start| start <= token.start);
    ensure!(place == token.first, "wrong conflict link");

    Ok(Conflict {
        after: (cut, at),
        lost,
        issue,
        slot,
        owner: x,
        through,
        links: [owner.token, source.token, token],
        cause,
        line,
    })
}

// The witness can be on a different arm. Look up both operations
// on that visit. It would be wrong to subscript the arrival's trace.
pub(in crate::steps::audit) fn extension(
    file: &File,
    f: &Function,
    h: &Facts<'_>,
    c: &Contract,
    slot: Slot,
    x: &history::Interference,
    occurrences: &Occurrences,
    gap: history::Position,
    arrivals: u64,
) -> Result<(crate::steps::words::Extension, Vec<Site>)> {
    let Action::Borrow { source, access, .. } = h.events[x.issue].action else {
        bail!("missing possible issue")
    };
    ensure!(
        x.owner == source.slot && x.through == access.through && h.events[x.issue].row == x.from,
        "wrong proposed extension"
    );
    let issue = occurrences.cite(
        &f.bindings[x.owner],
        access.through,
        match access.kind {
            BorrowKind::Mutable => Why::Borrow,
            BorrowKind::Shared => Why::SharedBorrow,
            BorrowKind::Reserved => bail!("reserved receiver in an extension"),
        },
        source.token,
        x.from,
        Some(gap),
    )?;
    let (conflict, links) = if let Some((cause, line)) = x.conflict {
        let w = obstacle(file, f, h, c, slot, x.issue, cause)?;
        ensure!(w.line == line, "wrong date of proposed conflict");
        let act = occurrences.cite(
            &f.bindings[w.owner],
            w.through,
            w.cause,
            w.links[2],
            w.line,
            Some(gap),
        )?;
        (Some(act), Vec::from(w.links))
    } else {
        ensure!(
            x.owner == slot && access.through && access.kind == BorrowKind::Mutable,
            "wrong self-conflict"
        );
        (None, vec![f.bindings[slot].token, source.token])
    };
    Ok((
        crate::steps::words::Extension {
            arrivals,
            witnesses: x.witnesses,
            issue,
            conflict,
            other: None,
        },
        links,
    ))
}
