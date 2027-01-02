//! Compare two strings of written occurrences. On one side erase
//! operands, loans, destruction and other facts about values. On the
//! other walk the typed syntax once, omitting the unselected arms.
//! Even a name without a value and a calculation with no dot count.
use super::*;
use written::Place;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum At {
    Enter(Slot),
    Empty(Slot),
    Inspect(Slot),
    Mention(Place, Site),
    Read(Place),
    Load(Place, usize),
    Address(Place),
    Compute(Site),
    Complete,
    Call(Site),
    Build(Site),
    Save(Site),
    Write(Place, Site),
    WriteField(Place),
    Store(Place, Site),
    Discard { value: Id, destroy: bool },
    Return,
}

impl At {
    pub(super) fn of(action: &Action) -> Option<Self> {
        use Action::*;
        Some(match *action {
            Enter { slot } => Self::Enter(slot),
            Empty { slot } => Self::Empty(slot),
            Inspect { slot, .. } => Self::Inspect(slot),
            Mention {
                source, pattern, ..
            } => Self::Mention(source, pattern),
            Read { source, .. } => Self::Read(source),
            Load {
                source, base_end, ..
            } => Self::Load(source, base_end),
            Borrow { source, .. } => Self::Address(source),
            Compute { site, .. } => Self::Compute(site),
            Complete { .. } => Self::Complete,
            Call { path, .. } => Self::Call(path),
            Build { site, .. } => Self::Build(site),
            Save { choice, .. } => Self::Save(choice),
            Write { target, rhs, .. } => Self::Write(target, rhs),
            WriteField { target, .. } => Self::WriteField(target),
            Store { target, rhs, .. } => Self::Store(target, rhs),
            Return { .. } => Self::Return,
            Drop {
                value,
                cause: Cause::Discard,
            } => Self::Discard {
                value,
                destroy: true,
            },
            Unused { value } => Self::Discard {
                value,
                destroy: false,
            },
            // These depend on occupancy and scope. The contract
            // accounts for them separately.
            Retire { .. } | Drop { .. } | DropThrough { .. } => return None,
        })
    }
}

impl Scan<'_> {
    pub(super) fn next(&mut self) -> Option<(Id, At)> {
        self.operations
            .find_map(|(i, e)| At::of(&e.action).map(|a| (i, a)))
    }

    pub(super) fn need(&mut self, occurrence: At) -> Result<Id> {
        let (id, found) = self.next().context("missing operation on selected way")?;
        if let At::Write(_, rhs) | At::Store(_, rhs) = found {
            ensure!(
                self.file.lines.partition_point(|&n| n < rhs.end) == rhs.last,
                "wrong end of right operand"
            );
        }
        ensure!(
            occurrence == found,
            "wrong occurrence on selected way at {id}"
        );
        self.front = id + 1;
        Ok(id)
    }

    // Project to the same alphabet on the two sides of a cut.
    // A non-unit arm fills its destination before leaving. The
    // syntax for that destination surrounds the choice, so this
    // one occurrence still awaits its check. A unit tail may pass
    // a value to the caller without naming an arm value.
    pub(super) fn boundary(&self, cut: Id, result: Option<&Kind>) -> Result<()> {
        let mut due = result.is_some_and(|t| *t != Kind::UNIT);
        let mut unit = result == Some(&Kind::UNIT);
        let pending = self
            .basis
            .events
            .get(self.front..cut)
            .context("operation across a cut")?;
        for e in pending {
            match At::of(&e.action) {
                None => (),
                Some(At::Write(..) | At::Save(_) | At::Return) if due && e.arm_value.is_some() => {
                    // The outer build supplies the value, even if a nested
                    // constructor has the same type and the same row.
                    if let Action::Write { input, .. }
                    | Action::Save { input, .. }
                    | Action::Return { input } = &e.action
                    {
                        if let Input::From(k) | Input::Computed(k) = input {
                            let supplier =
                                self.basis.events.get(*k).context("absent arm supplier")?;
                            if let Action::Build { site, .. } = supplier.action {
                                ensure!(
                                    e.arm_value == Some(site),
                                    "nested product in place of arm result"
                                );
                            }
                        }
                    }
                    due = false
                }
                Some(At::Return) if unit && e.arm_value.is_none() => unit = false,
                _ => bail!("extra operation before control boundary"),
            }
        }
        ensure!(!due, "delivery outside chosen arm");
        Ok(())
    }

    // A declaration puts a receipt into its own slot. An
    // assignment can also change the object behind a pointer.
    pub(super) fn store(&mut self, target: &written::Target, rhs: Site) -> Result<Id> {
        use written::TargetPath::*;
        let id = self.need(match target.path {
            Binding => At::Write(target.place, rhs),
            Field(_) => At::WriteField(target.place),
            Through(_) => At::Store(target.place, rhs),
        })?;
        ensure!(
            match (&target.path, &self.basis.events[id].action) {
                (Field(field), Action::WriteField { field: actual, .. }) => field == actual,
                (Through(field), Action::Store { field: actual, .. }) => field == actual,
                (Binding, Action::Write { .. }) => true,
                _ => false,
            },
            "wrong projected destination"
        );
        // A new binding may receive a tail directly. This is an
        // assignment, so even a saved operand must wait for the end.
        ensure!(
            self.basis.events[id].row == rhs.last,
            "wrong assignment date"
        );
        Ok(id)
    }
}
