//! The place against which rustc checks a mutable reservation
//! can have a new receipt by the time the call begins.
use super::*;

pub(super) fn reservations<'a>(
    h: &'a Facts<'_>,
    call: Id,
) -> impl Iterator<Item = (Id, written::Place, history::Access)> + 'a {
    let Action::Call { args, .. } = &h.events[call].action else {
        unreachable!("checked consumer")
    };
    args.iter().filter_map(|arg| {
        let Input::From(k) = *arg else { return None };
        let Action::Borrow { source, access, .. } = h.events[k].action else {
            return None;
        };
        (access.kind == BorrowKind::Reserved).then_some((k, source, access))
    })
}

impl Facts<'_> {
    // Reconstruct where a reservation ceases to permit reads,
    // independently of the decision to place a sign.
    pub(in crate::steps::audit) fn activations(&self) -> impl Iterator<Item = (Id, Slot, Id)> + '_ {
        self.events.iter().enumerate().filter_map(|(k, e)| {
            let Action::Borrow { source, access, .. } = e.action else {
                return None;
            };
            if access.kind != BorrowKind::Reserved {
                return None;
            }
            let call = self.shared.arguments[&k].call;
            if self
                .shared
                .ends
                .iter()
                .find(|end| end.issue == k)
                .is_some_and(|end| end.at(&self.turns).0 <= call)
            {
                return None;
            }
            Some((k, source.slot, call - 1))
        })
    }
}

impl Contract {
    pub(in crate::steps::audit) fn starts(
        visits: &[Facts<'_>],
    ) -> Result<BTreeSet<(usize, usize)>> {
        let mut required = BTreeSet::new();
        for h in visits {
            for (_, _, at) in h.activations() {
                let Action::Call { path, .. } = h.events[at + 1].action else {
                    bail!("missing activated call")
                };
                required.insert(path.bounds());
            }
            for r in h.shared.references.values() {
                let Some(Loss::Activation(call)) = r.lost else {
                    continue;
                };
                let issue = r.obstacle().context("activation without a cause")?;
                let owner = h.shared.loans[&issue].owner;
                // Look for an unchanged receipt between reservation
                // and call. An intervening write through the address
                // is not an installation on this slot.
                let mut found = false;
                let paid = reservations(h, call).any(|(arg, source, _)| {
                    if source.slot != owner {
                        return false;
                    }
                    found = true;
                    !h.events[arg + 1..call].iter().any(|e| {
                        matches!(e.action,
                        Action::Write{target,..} if target.slot==owner)
                    })
                });
                ensure!(found, "activation on unrelated slot");
                if !paid {
                    let Action::Call { path, .. } = h.events[call].action else {
                        bail!("missing call")
                    };
                    required.insert(path.bounds());
                }
            }
        }
        Ok(required)
    }

    pub(super) fn start_sign(&mut self, h: &Facts<'_>, call: Id) -> Result<()> {
        let (name, site) = &self.calls[&call];
        let id = call.checked_sub(1).context("missing activation")?;
        ensure!(
            matches!(h.events[id].action, Action::Complete { call:k } if k==call),
            "missing call after activation"
        );
        let mut word = Sentence::event(id, Claim::CallStarts(name.clone()), *site);
        for (_, input, _) in reservations(h, call) {
            word = word.to(Some(input.token));
        }
        ensure!(word.sites.len() > 1, "no reservation at sign");
        let sign = FreeSign {
            call,
            row: h.events[id].row,
            word,
        };
        ensure!(self.free.insert(id, sign).is_none(), "two activation dates");
        Ok(())
    }
}
