//! Recover the six answers from installations, uses and open loans.
//! A receipt is local to a visit. A proposed edit belongs to all
//! visits to one written break. Neither its ink nor an answer bit
//! enters the calculation.
use super::*;
use history::{Answer, Gap, Through};

pub(super) struct Questions<'a> {
    h: &'a History,
    f: &'a Function,
    cut: Id,
    slots: Vec<Option<State>>,
    visible: BTreeMap<&'a str, Slot>,
    installed: BTreeSet<Slot>,
    uses: BTreeMap<Id, Uses>,
}

#[derive(Default)]
struct Uses {
    live: Id,
    value: Option<Id>,
}

impl<'a> Questions<'a> {
    pub fn new(f: &'a Function, h: &'a History) -> Self {
        let mut installed = BTreeSet::new();
        let mut uses = BTreeMap::<Id, Uses>::new();
        for (at, event) in h.events.iter().enumerate() {
            match event.action {
                Action::Enter { slot }
                | Action::Write {
                    target: written::Place { slot, .. },
                    ..
                } => {
                    installed.insert(slot);
                }
                // A wildcard can require a valid reference without
                // needing the value still installed in this slot.
                Action::Mention {
                    receipt: Some(id), ..
                } => uses.entry(id).or_default().live = at,
                Action::Read { receipt, .. }
                | Action::Borrow { receipt, .. }
                | Action::Load { receipt, .. }
                | Action::Store { receipt, .. }
                | Action::DropThrough { receipt, .. }
                | Action::Inspect { receipt, .. } => {
                    uses.insert(
                        receipt,
                        Uses {
                            live: at,
                            value: Some(at),
                        },
                    );
                }
                _ => {}
            }
        }
        Self {
            h,
            f,
            cut: 0,
            slots: vec![None; f.bindings.len()],
            visible: BTreeMap::new(),
            installed,
            uses,
        }
    }

    // A later use of a copy already saved for a call belongs to
    // that operand, not to the original installation.
    pub fn last_use(&self, receipt: Id) -> Option<Id> {
        self.uses.get(&receipt).map(|u| u.live)
    }

    // An initializer inspection precedes every written use.
    pub fn named_after(&self, receipt: Id, at: Id) -> bool {
        self.last_use(receipt)
            .is_some_and(|k| k > at && !matches!(self.h.events[k].action, Action::Inspect { .. }))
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
            self.visible
                .insert(&self.f.bindings.get(s).context("unknown binding")?.name, s);
        }
        Ok(())
    }

    pub fn check(
        &self,
        slot: Slot,
        answer: &Answer,
        due: &BTreeSet<Id>,
        loss: Option<Loss>,
    ) -> Result<Permission> {
        let b = &self.f.bindings[slot];
        let current = self.visible[b.name.as_str()];
        let visible = slot == current;
        let state = self.slots[slot].context("missing declaration at break")?;
        ensure!(
            answer.state == state && answer.hidden_by == (!visible).then_some(current),
            "wrong value or visibility at break"
        );
        ensure!(answer.invalid == loss, "wrong cause or date of expiry");
        // One expired visit suffices to refute a positive read
        // answer, even before comparing all other visits.
        ensure!(
            loss.is_none() || !answer.read,
            "wrong permissions at break for expired reference"
        );
        let full = match state {
            State::Full(id) => Some(id),
            _ => None,
        };

        // A deep access can conflict with either place. Only a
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
        let available = full.is_some() && loss.is_none() && !blocked;
        let read = visible && available;
        let write = read && due.is_empty();
        // A drop on exit or replacement does not need the current
        // receipt. A move does not undo an earlier installation.
        let next = full.and_then(|id| self.uses.get(&id)?.value);
        Ok(Permission {
            hidden: !visible && available,
            read,
            write,
            exclusive: write && b.mutable,
            take: write && next.is_none_or(|at| at < self.cut),
            replace: visible && !direct && (b.mutable || !self.installed.contains(&slot)),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Permission {
    hidden: bool,
    read: bool,
    write: bool,
    exclusive: bool,
    take: bool,
    replace: bool,
}

impl Permission {
    fn intersect(&mut self, p: Self) -> Result<()> {
        ensure!(
            self.hidden == p.hidden,
            "different hidden states at one break"
        );
        self.read &= p.read;
        self.write &= p.write;
        self.exclusive &= p.exclusive;
        self.take &= p.take;
        self.replace &= p.replace;
        Ok(())
    }

    fn check(self, b: &written::Binding, answer: &Answer) -> Result<()> {
        let through = matches!(b.ty, Kind::Mutable(_)).then_some(Through {
            read: self.read,
            write: self.write,
        });
        ensure!(
            answer.read == self.read
                && answer.exclusive == self.exclusive
                && answer.assign == self.replace
                && answer.through == through
                && answer.take == takes(&b.ty).then_some(self.take),
            "wrong permissions at break"
        );
        Ok(())
    }
}

impl Interval {
    pub fn state(&self) -> Access {
        let p = self.permission;
        if p.hidden {
            Access::Hidden
        } else if p.exclusive {
            Access::ReadWrite
        } else if p.read {
            Access::Read
        } else {
            Access::None
        }
    }
}

impl Member<'_> {
    // Do this before considering the requested excerpt. Even a
    // column which will be omitted owes an independent answer.
    pub(in crate::steps::audit) fn permissions(&mut self) -> Result<()> {
        let mut common = BTreeMap::new();
        for c in &self.contracts {
            for (s, col) in c.columns.iter().enumerate() {
                for g in &col.intervals {
                    let p = common.entry((s, g.first, g.last)).or_insert(g.permission);
                    p.intersect(g.permission)?;
                }
            }
        }
        for (h, c) in self.visits.iter().zip(&mut self.contracts) {
            for (s, col) in c.columns.iter_mut().enumerate() {
                for g in &mut col.intervals {
                    let Fact::Gap(i, slot) = g.word.fact else {
                        bail!("missing interval")
                    };
                    let gap = &h.gaps[i];
                    ensure!(
                        slot == s && (g.first, g.last) == (gap.first, gap.last),
                        "wrong interval"
                    );
                    let at = gap.active.binary_search(&s).ok().context("inactive gap")?;
                    let p = common[&(s, g.first, g.last)];
                    p.check(&self.f.bindings[s], &gap.slots[at])?;
                    g.permission = p;
                    if let Claim::Borrowed { restriction, .. } = &mut g.word.claim {
                        restriction.replace = p.replace;
                    }
                }
            }
        }
        Ok(())
    }
}
