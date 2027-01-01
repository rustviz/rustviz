//! Recover the answers at a break from installations, uses and open
//! loans. Neither a word on the page nor an answer bit is a premise.
use super::*;
use history::{Answer, Gap, Through};

pub(super) struct Questions<'a> {
    h: &'a History,
    f: &'a Function,
    cut: Id,
    slots: Vec<Option<State>>,
    visible: BTreeMap<&'a str, Slot>,
    last: BTreeMap<Id, Id>,
}

pub(super) struct Permission {
    pub line: Access,
    pub replace: bool,
}

impl<'a> Questions<'a> {
    pub fn new(f: &'a Function, h: &'a History) -> Self {
        // A later use matters to a move only if it names this very
        // installation. Destruction on exit or replacement is optional.
        let mut last = BTreeMap::new();
        for (at, event) in h.events.iter().enumerate() {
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
        Self {
            f,
            h,
            cut: 0,
            slots: vec![None; f.bindings.len()],
            visible: BTreeMap::new(),
            last,
        }
    }

    // A use of a copy already saved as an argument belongs to
    // that operand, not to the original installation.
    pub fn last_use(&self, receipt: Id) -> Option<Id> {
        self.last.get(&receipt).copied()
    }

    // The initializer inspection precedes every use by name.
    // If it is the last use, no written occurrence can be owed.
    pub fn named_after(&self, receipt: Id, at: Id) -> bool {
        self.last
            .get(&receipt)
            .is_some_and(|&k| k > at && !matches!(self.h.events[k].action, Action::Inspect { .. }))
    }

    pub fn advance(&mut self, gap: &Gap) -> Result<()> {
        ensure!(
            self.cut <= gap.cut && gap.cut <= self.h.events.len(),
            "unordered break"
        );
        for i in self.cut..gap.cut {
            let (slot, state) = match self.h.events[i].action {
                Action::Empty { slot } => (slot, State::Empty),
                Action::Enter { slot } => (slot, State::Full(i)),
                Action::Write { target, .. } => (target.slot, State::Full(i)),
                Action::Read {
                    source,
                    mode: Mode::Move,
                    ..
                } => (source.slot, State::Moved(i)),
                _ => continue,
            };
            self.slots[slot] = Some(state);
        }
        self.cut = gap.cut;
        self.visible.clear();
        ensure!(
            gap.active.len() == gap.slots.len() && gap.active.windows(2).all(|p| p[0] < p[1]),
            "wrong break columns"
        );
        for &s in &gap.active {
            self.visible.insert(&self.f.bindings[s].name, s);
        }
        Ok(())
    }

    pub fn check(
        &self,
        gap: &Gap,
        slot: Slot,
        answer: &Answer,
        due: &BTreeSet<Id>,
    ) -> Result<Permission> {
        let b = &self.f.bindings[slot];
        let current = self.visible[b.name.as_str()];
        let visible = slot == current;
        let state = self.slots[slot].context("missing declaration at break")?;
        let full = match state {
            State::Full(id) => Some(id),
            _ => None,
        };
        let loss = full
            .and_then(|id| self.h.shared.references.get(&id)?.lost)
            .filter(|loss| match *loss {
                Loss::Move(i)
                | Loss::Borrow(i)
                | Loss::Replace(i)
                | Loss::Activation(i)
                | Loss::Read(i)
                | Loss::SharedBorrow(i)
                | Loss::Reservation(i)
                | Loss::Update(i) => i < gap.cut,
                Loss::Close(owner) => gap.active.binary_search(&owner).is_err(),
            });
        ensure!(
            answer.state == state
                && answer.invalid == loss
                && answer.hidden_by == (!visible).then_some(current),
            "wrong value or visibility at break"
        );

        // A deep access conflicts with either kind of place. Only a
        // loan on the binding itself blocks the shallow assignment.
        let mut blocked = false;
        let mut direct = false;
        for &k in due {
            let Action::Borrow {
                access, receipt, ..
            } = self.h.events[k].action
            else {
                bail!("missing issue at break");
            };
            ensure!(
                Some(receipt) == full && loss.is_none(),
                "loan on an unavailable value"
            );
            blocked |= access.kind == BorrowKind::Mutable;
            direct |= !access.through;
        }
        let usable = full.is_some() && loss.is_none() && !blocked;
        let read = visible && usable;
        let write = read && due.is_empty();
        let exclusive = write && b.mutable;
        let through = matches!(b.ty, Kind::Mutable(_)).then_some(Through { read, write });
        let take = takes(&b.ty).then(|| {
            write && full.is_some_and(|id| self.last_use(id).is_none_or(|at| at < gap.cut))
        });
        // An immutable binding can be given its first value only if it
        // never gets one in this program. A move leaves a moved slot.
        let replace = visible && !direct && (b.mutable || self.h.exit[slot] == State::Empty);
        ensure!(
            answer.read == read
                && answer.exclusive == exclusive
                && answer.assign == replace
                && answer.through == through
                && answer.take == take,
            "wrong permissions at break"
        );

        let line = if !usable {
            Access::None
        } else if !visible {
            Access::Hidden
        } else if exclusive {
            Access::ReadWrite
        } else {
            Access::Read
        };
        Ok(Permission { line, replace })
    }
}
