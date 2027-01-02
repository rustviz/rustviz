//! A test can take a reference before reading a tag. It has no
//! name of its own, no destructor, and is never itself a keeper at
//! an insertion point. Charge the read and the pattern's transfers
//! to the written place. Keep their distinct dates and receipts.
use super::*;
use crate::steps::written::Place;
use history::{Holder, Input, Mode};

#[derive(Clone, Copy)]
pub(in crate::steps::page) struct Address {
    pub issue: Id,
    pub place: Place,
    pub column: Slot,
    pub operator: Site,
}

#[derive(Clone, Copy)]
pub(in crate::steps::page) enum Addressed {
    Test(Address),
    Inspection,
    Bind(Address, Id, Place),
}

impl Table<'_> {
    pub(super) fn addressed(&self, r: Row, k: Id) -> Option<Addressed> {
        self.addresses[r.0].get(&k).copied()
    }
}

impl View<'_> {
    pub fn addressed(self, k: Id) -> Option<Addressed> {
        self.table.addressed(self.row, k)
    }
}

pub(super) fn charges(
    f: &Function,
    t: &Table<'_>,
    r: Row,
    to: &[delivery::Use],
) -> Result<BTreeMap<Id, Addressed>> {
    use delivery::Use;
    use Action::*;
    let h = t.history(r);
    let mut charges = BTreeMap::new();
    if t.pointers.is_empty() {
        return Ok(charges);
    }
    for gap in &h.gaps {
        for d in gap
            .slots
            .iter()
            .flat_map(|a| &a.demands)
            .chain(gap.subjects.values().flatten())
        {
            if let Holder::Named { slot, .. }
            | Holder::Lifetime {
                slot,
                argument: None,
                ..
            } = d.by
            {
                ensure!(
                    !t.pointers.contains(&slot),
                    "test reference required between statements"
                );
            }
        }
    }
    let mut tests = BTreeSet::new();
    for (k, e) in h.events.iter().enumerate() {
        let (source, receipt) = match e.action {
            Borrow {
                source, receipt, ..
            }
            | Read {
                source, receipt, ..
            }
            | Load {
                source, receipt, ..
            } if t.pointers.contains(&source.slot) => (source, receipt),
            Borrow { source, .. }
            | Read {
                source,
                mode: Mode::Share,
                ..
            } => {
                if let Use::Write(w, p) = to[k] {
                    if t.pointers.contains(&p.slot) {
                        let operator = f.bindings[p.slot].token;
                        ensure!(
                            k + 1 == w && p.token == operator && e.row == h.events[w].row,
                            "wrong test installation"
                        );
                        let field = e.action.selection().map(|(_, s)| s);
                        let column = t.groups.column(source.subject(field));
                        charges.insert(
                            k,
                            Addressed::Test(Address {
                                issue: k,
                                place: source,
                                column,
                                operator,
                            }),
                        );
                    }
                }
                continue;
            }
            _ => continue,
        };
        let Write {
            target,
            input: Input::From(i),
            ..
        } = h.events[receipt].action
        else {
            bail!("missing test reference")
        };
        let Some(&Addressed::Test(a)) = charges.get(&i) else {
            bail!("unpaid test reference")
        };
        ensure!(
            target.slot == source.slot && source.token == a.operator,
            "different test reference"
        );
        let stage = match to[k] {
            Use::Test(_)
                if matches!(
                    e.action,
                    Load {
                        field: None,
                        implicit: false,
                        ..
                    }
                ) =>
            {
                ensure!(tests.insert(i), "two reads of the same test");
                Addressed::Inspection
            }
            Use::Write(w, p) if source.receiver == Some(p.token) && tests.contains(&i) => {
                ensure!(
                    k + 1 == w && !t.pointers.contains(&p.slot) && e.row == h.events[w].row,
                    "split pattern binding"
                );
                Addressed::Bind(a, w, p)
            }
            _ => bail!("unexpected use of the test reference"),
        };
        charges.insert(k, stage);
    }
    ensure!(
        charges
            .values()
            .filter(|x| matches!(x, Addressed::Test(_)))
            .count()
            == tests.len(),
        "address without inspection"
    );
    Ok(charges)
}
