//! Read a projected arrow in the opposite direction, starting from
//! the receiving binding. Follow its supplied receipt back through
//! the test. A call, an earlier use of the same name and another
//! test on the same place cannot supply this arrow.
use super::*;

impl Contract {
    pub(in crate::steps::audit) fn borrowed_place<'a>(
        &self,
        h: &'a Facts<'_>,
        receipt: Id,
    ) -> Result<(Id, written::Place, Option<&'a history::Selection>, bool)> {
        let Action::Write {
            target,
            input: Input::From(k),
            ..
        } = h.events[receipt].action
        else {
            bail!("missing test receipt")
        };
        ensure!(
            h.f.test_address(target.slot)
                && k + 1 == receipt
                && h.events[k].row == h.events[receipt].row,
            "test address at a different operation"
        );
        let (root, through) = match h.events[k].action {
            Action::Borrow { source, access, .. } => (source, access.through),
            Action::Read {
                source,
                mode: Mode::Share,
                ..
            } => (source, true),
            _ => bail!("wrong source of a test reference"),
        };
        let selection = h.events[k].action.selection().map(|(_, s)| s);
        Ok((k, root, selection, through && selection.is_none()))
    }

    pub(super) fn read_borrowed(
        &mut self,
        h: &Facts<'_>,
        test: Id,
        receipt: Id,
        operator: Site,
    ) -> Result<()> {
        let (k, root, field, through) = self.borrowed_place(h, receipt)?;
        ensure!(
            test > receipt
                && matches!(h.events[receipt].action,Action::Write{target,..} if target.token==operator),
            "different address at the inspection"
        );
        let (s, name, _) = self.operand(root, field);
        let owner = if through {
            format!("What {name} points to")
        } else {
            name
        };
        let word = Sentence::event(k, Claim::Test(owner), root.token)
            .to(field.map(|x| x.token))
            .to(Some(operator));
        let col = &mut self.columns[s];
        col.add(k, h.events[k].row, word, col.full);
        Ok(())
    }

    pub(super) fn borrowed_input(
        &self,
        h: &Facts<'_>,
        k: Id,
        to: &Destination<'_>,
    ) -> Result<(Subject, Sentence, bool)> {
        let Destination::Binding(w, dest, None) = *to else {
            bail!("test address used outside pattern")
        };
        let (src, receipt) = match h.events[k].action {
            Action::Read {
                source, receipt, ..
            }
            | Action::Borrow {
                source, receipt, ..
            }
            | Action::Load {
                source, receipt, ..
            } => (source, receipt),
            _ => bail!("not a binding from a test address"),
        };
        let (_, root, field, through) = self.borrowed_place(h, receipt)?;
        ensure!(
            src.receiver == Some(dest.token)
                && w == k + 1
                && h.events[k].row == h.events[w].row
                && matches!(h.events[receipt].action,Action::Write{target,..} if target.slot==src.slot && target.token==src.token),
            "not the receiving name"
        );
        let (s, name, _) = self.operand(root, field);
        let part = h.events[k].action.selection().map(|(_, s)| s);
        let owner = crate::steps::audit::selected_name(&name, part);
        let receiving = &self.columns[dest.slot];
        let name = receiving.label.clone();
        let claim = match &h.events[k].action {
            Action::Load {
                implicit: false,
                result,
                ..
            } => {
                ensure!(
                    !takes(result) && !reference(result) && *result == receiving.kind,
                    "wrong copied field"
                );
                Claim::Copy(owner, To::Named(name))
            }
            action => {
                let mut access = match *action {
                    Action::Borrow { access, .. } => access,
                    Action::Read {
                        mode: Mode::Share, ..
                    } => history::Access::SHARED,
                    Action::Read {
                        mode: Mode::Copy, ..
                    } if part.is_none()
                        && matches!(self.columns[src.slot].kind, Kind::Shared(_)) =>
                    {
                        history::Access::SHARED
                    }
                    Action::Read {
                        mode: Mode::Move, ..
                    } if part.is_none() => history::Access {
                        kind: BorrowKind::Mutable,
                        through: false,
                    },
                    _ => bail!("no borrowing pattern"),
                };
                ensure!(
                    reference(&receiving.kind)
                        && matches!(receiving.kind, Kind::Mutable(_))
                            == (access.kind == BorrowKind::Mutable)
                        && !h.shared.weakens(k)
                        && !h.shared.slices.contains(&k),
                    "changed reference in pattern"
                );
                access.through = through && part.is_none();
                Claim::Borrow {
                    owner,
                    name,
                    access,
                    slice: false,
                    weakened: false,
                }
            }
        };
        let word = Sentence::event(k, claim, root.token)
            .to(Some(dest.token))
            .to(field.map(|f| f.token))
            .to(Some(src.token));
        Ok((Subject::Slot(s), word, false))
    }
}

// A field of a fresh &mut is a reborrow in the history.
// The first name for that field can be the immediate keeper.
pub(super) fn by_address(f: &Function, h: &Facts<'_>, from: Origin, issue: Id) -> bool {
    let Origin::Issue(head) = from else {
        return false;
    };
    if head == issue {
        return true;
    }
    let child = &h.shared.loans[&head];
    f.test_address(child.owner)
        && matches!(h.events[child.receipt].action,Action::Write{input:Input::From(k),target,..} if k==issue && target.slot==child.owner)
}
