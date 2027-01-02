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
    pub site: Site,
    pub links: Vec<Site>,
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
                Origin::Parameter(_) | Origin::Literal => bail!("expired external reference"),
            };
            ensure!(
                issue < receipt && r.conflicts.contains(&(issue, lost)),
                "missing cause of expiry"
            );
            results.insert(receipt, obstacle(file, f, h, c, r.slot, issue, lost)?);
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
    let mut receiver = None;
    let mut extra = Vec::new();
    let mut selected = |p: written::Place, k: Id, write: bool| -> Result<Option<String>> {
        let e = &h.events[k].action;
        let field = if write {
            e.destination_field()
        } else {
            e.selection().map(|(_, s)| s)
        };
        ensure!(
            p.subject(field)
                .overlaps(h.shared.loans[&issue].place(), &owner.members),
            "loss on another field"
        );
        extra.extend(field.map(|s| s.token).or(p.receiver));
        Ok(field.map(|s| s.spelling.clone()))
    };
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
            (
                k,
                Why::Move(selected(source, k, false)?),
                false,
                source.token,
                h.events[k].row,
            )
        }
        Loss::Replace(k) => {
            let (row, target, write) = c.assignment(h, k)?;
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
                    !initial.through
                        && h.displaced.get(&(k, h.shared.loans[&issue].place())) == Some(&source)
                }
                _ => false,
            };
            ensure!(same, "wrong replaced value");
            let indirect = matches!(
                h.events[k].action,
                Action::DropThrough { .. } | Action::Store { .. }
            );
            (
                k,
                Why::Assignment(selected(target, write, true)?),
                indirect,
                target.token,
                row,
            )
        }
        Loss::Borrow(k) | Loss::SharedBorrow(k) | Loss::Reservation(k) => {
            let Action::Borrow { source, access, .. } = h.events[k].action else {
                bail!("missing borrow");
            };
            ensure!(source.slot == x, "wrong conflicting issue");
            let field = selected(source, k, false)?;
            let why = match (lost, access.kind) {
                (Loss::Borrow(_), BorrowKind::Mutable) => Why::Borrow(field),
                (Loss::SharedBorrow(_), BorrowKind::Shared)
                    if initial.kind == BorrowKind::Mutable =>
                {
                    if source.date().first == h.events[k].row {
                        Why::SharedBorrow(field)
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
                        Why::Formatting(field)
                    }
                }
                (Loss::Reservation(_), BorrowKind::Reserved)
                    if initial.kind == BorrowKind::Mutable =>
                {
                    Why::Reservation(field)
                }
                _ => bail!("compatible loans"),
            };
            (k, why, access.through, source.token, h.events[k].row)
        }
        Loss::Read(k) => {
            let (source, receipt) =
                Occurrences::read(&h.events[k].action).context("missing read")?;
            let indirect = matches!(h.events[k].action, Action::Load { .. });
            let loan = &h.shared.loans[&issue];
            let field = h.events[k].action.selection().map(|(_, s)| s);
            // The two current suppliers were checked at their selections.
            // A child and a whole can have distinct receipts after a fill.
            // Through a pointer there is only one receipt of the pointer.
            ensure!(
                initial.kind == BorrowKind::Mutable
                    && source.slot == x
                    && (receipt == loan.receipt
                        || (!initial.through
                            && !indirect
                            && source.subject(field) != loan.place())),
                "compatible read"
            );
            (
                k,
                Why::Read(selected(source, k, false)?),
                indirect,
                source.token,
                h.events[k].row,
            )
        }
        Loss::Update(k) => {
            let (Action::Write {
                target,
                input: Input::Computed(id),
                ..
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
                    && matches!(h.events[id-1].action,Action::Read{source,mode:Mode::Update,..} | Action::Load{source,implicit:true,..} if source==target),
                "different compound store"
            );
            let indirect = matches!(h.events[k].action, Action::Store { .. });
            (
                k,
                Why::Update(selected(target, k, true)?),
                indirect,
                target.token,
                c.assignment(h, k)?.0,
            )
        }
        Loss::Activation(call) => {
            let mut ends = h.shared.ends.iter().filter(|e| {
                let Some(u) = e.last() else { return false };
                matches!(u.by, Holder::Argument { call:c, .. } if c == call)
                    && matches!(h.events[e.issue].action,Action::Borrow {source,access,..}
                                if source.slot == x && h.shared.loans[&issue].place().overlaps(h.shared.loans[&e.issue].place(),&owner.members) && access.kind == BorrowKind::Reserved)
            });
            let reserved = ends.next().context("missing activation")?;
            let after = reserved.last().context("reservation ends at entry")?.after;
            ensure!(
                ends.next().is_none()
                    && issue < after
                    && after + 1 == call
                    && matches!(h.events[after].action,Action::Complete { call:c } if c==call),
                "wrong activation"
            );
            let Action::Borrow { source, access, .. } = h.events[reserved.issue].action else {
                bail!("missing receiver");
            };
            let Action::Call { path, .. } = h.events[call].action else {
                bail!("activation without a call")
            };
            receiver = h.events[reserved.issue]
                .action
                .selection()
                .map(|_| source.token);
            let date = h.end(after)?;
            let name = (path.first < date
                || (access.through || !h.turns.is_empty()) && source.date().first < date)
                .then(|| c.calls[&call].0.clone());
            (
                call,
                Why::Activation {
                    call: name,
                    field: selected(source, reserved.issue, false)?,
                },
                access.through,
                path,
                date,
            )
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
            at = owner.last.start;
            (close.cut, Why::End, false, owner.last, owner.scope.last)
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
        site: match lost {
            Loss::Borrow(k)
            | Loss::SharedBorrow(k)
            | Loss::Reservation(k)
            | Loss::Read(k)
            | Loss::Move(k) => h.events[k].action.receiver().unwrap_or(token),
            _ => token,
        },
        links: [owner.token, source.token]
            .into_iter()
            .chain(
                h.events[issue]
                    .action
                    .selection()
                    .map(|(_, s)| s.token)
                    .or(source.receiver),
            )
            .chain([receiver.unwrap_or(token)])
            .chain(extra)
            .chain(receiver.map(|_| token))
            .collect(),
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
    let selected = h.events[x.issue].action.selection().map(|(_, s)| s);
    let field = selected.map(|s| s.spelling.clone());
    let issue = occurrences.cite(
        &f.bindings[x.owner],
        access.through,
        match access.kind {
            BorrowKind::Mutable => Why::Borrow(field),
            BorrowKind::Shared => Why::SharedBorrow(field),
            BorrowKind::Reserved => bail!("reserved receiver in an extension"),
        },
        source.occurrence(),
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
            w.site,
            w.line,
            Some(gap),
        )?;
        (Some(act), w.links)
    } else {
        ensure!(
            x.owner == slot && access.through && access.kind == BorrowKind::Mutable,
            "wrong self-conflict"
        );
        let mut links = vec![f.bindings[slot].token, source.token];
        links.extend(selected.map(|s| s.token).or(source.receiver));
        (None, links)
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
