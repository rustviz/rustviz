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
    pub fn precedes(&self, gap: &history::Gap) -> bool {
        self.after < (gap.cut, gap.first)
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
                    Contract::conflict(h, r.origin, lost)?
                }
                Origin::Parameter(_) | Origin::Literal => bail!("expired external reference"),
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
            let (cut, cause, through, date, token) = match lost {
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
                    (k, Why::Move, false, h.events[k].row, source.token)
                }
                Loss::Replace(k) => {
                    let target = c.assignment(h, k)?;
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
                    (
                        k,
                        Why::Assignment,
                        indirect,
                        target.token.first,
                        target.token,
                    )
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
                            Why::SharedBorrow
                        }
                        (Loss::Reservation(_), BorrowKind::Reserved)
                            if initial.kind == BorrowKind::Mutable =>
                        {
                            Why::Reservation
                        }
                        _ => bail!("compatible loans"),
                    };
                    (k, why, access.through, source.token.first, source.token)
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
                    (k, Why::Read, indirect, h.events[k].row, source.token)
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
                            && matches!(h.events[id-1].action,Action::Read{source,mode:Mode::Update,..} | Action::Load{source,implicit:true,..} if source==target),
                        "different compound store"
                    );
                    let indirect = matches!(h.events[k].action, Action::Store { .. });
                    (k, Why::Update, indirect, target.token.first, target.token)
                }
                Loss::Activation(call) => {
                    let mut ends = h.shared.ends.iter().filter(|e| {
                        let Some(u) = e.last() else { return false };
                        matches!(u.by, Holder::Argument { call:c, .. } if c == call)
                            && matches!(h.events[e.issue].action,Action::Borrow {source,access,..}
                                if source.slot == x && access.kind == BorrowKind::Reserved)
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
                    let Action::Borrow { source, access, .. } = h.events[reserved.issue].action
                    else {
                        bail!("missing receiver");
                    };
                    let path = self.last_token(after)?;
                    let date = h.events[after].row;
                    let prior_receiver =
                        (access.through || !h.turns.is_empty()) && source.token.first < date;
                    let name =
                        (path.first < date || prior_receiver).then(|| c.calls[&call].0.clone());
                    (call, Why::Activation(name), access.through, date, path)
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
                    at = close.block.last;
                    (
                        close.cut,
                        Why::End,
                        false,
                        owner.scope.last,
                        end_token(file, owner.scope, "}")?,
                    )
                }
            };
            ensure!(issue < cut, "the conflict must follow the issue");
            results.insert(
                receipt,
                Conflict {
                    after: bridge.map_or((cut, at), |i| (i, usize::MAX)),
                    lost,
                    issue,
                    slot,
                    owner: x,
                    through,
                    links: [owner.token, source.token, token],
                    cause,
                    line: date,
                },
            );
        }
        Ok(results)
    }
}
