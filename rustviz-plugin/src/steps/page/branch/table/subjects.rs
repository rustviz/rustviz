//! Account for a private subject across all the arms that read
//! it. Only an actual destruction calls for an extra column here.
//! An address belongs to its written place. An undropped result
//! has its sign above the fork and a receipt on each binding.
use super::*;
use crate::steps::written::Place;
use history::{Holder, Input, Mode};

pub(super) fn omissions(f: &Function, paths: &[Arrival<'_>]) -> BTreeSet<Slot> {
    let mut hidden: BTreeSet<_> = f
        .bindings
        .iter()
        .enumerate()
        .filter_map(|(s, b)| b.subject.map(|_| s))
        .collect();
    if !hidden.is_empty() {
        for a in paths {
            for e in &a.history.events {
                if let Action::Drop {
                    cause: history::Cause::Exit(s),
                    ..
                } = e.action
                {
                    hidden.remove(&s);
                }
            }
        }
    }
    hidden
}

#[derive(Clone, Copy)]
pub(in crate::steps::page) struct Address {
    pub issue: Id,
    pub place: Place,
    pub column: Slot,
    pub operator: Site,
}

#[derive(Clone, Copy)]
pub(in crate::steps::page) enum SubjectMark {
    Test(Address),
    Inspection,
    Bind(Address, Id, Place),
    Produced(Place),
    Receive(Slot, Id, Place),
}

impl Table<'_> {
    pub(super) fn subject_mark(&self, r: Row, k: Id) -> Option<SubjectMark> {
        self.subjects[r.0].get(&k).copied()
    }
}

impl View<'_> {
    pub fn subject_mark(self, k: Id) -> Option<SubjectMark> {
        self.table.subject_mark(self.row, k)
    }
}

pub(super) fn charges(
    f: &Function,
    t: &Table<'_>,
    r: Row,
    to: &[delivery::Use],
) -> Result<BTreeMap<Id, SubjectMark>> {
    use delivery::Use;
    use Action::*;
    let h = t.history(r);
    let mut charges = BTreeMap::new();
    if t.omitted.is_empty() {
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
                    !t.omitted.contains(&slot),
                    "test value required between statements"
                );
            }
        }
    }
    let mut tests = BTreeSet::new();
    for (k, e) in h.events.iter().enumerate() {
        let (source, receipt) = match e.action {
            Call { .. } | Build { .. } => {
                if let Use::Write(w, p) = to[k] {
                    if t.omitted.contains(&p.slot) {
                        ensure!(
                            k + 1 == w
                                && p.token == f.bindings[p.slot].token
                                && f.bindings[p.slot].result_subject(),
                            "wrong result of a test"
                        );
                        charges.insert(k, SubjectMark::Produced(p));
                    }
                }
                continue;
            }
            Borrow {
                source, receipt, ..
            }
            | Read {
                source, receipt, ..
            }
            | Load {
                source, receipt, ..
            } if t.omitted.contains(&source.slot) => (source, receipt),
            Borrow { source, .. }
            | Read {
                source,
                mode: Mode::Share,
                ..
            } => {
                if let Use::Write(w, p) = to[k] {
                    if f.test_address(p.slot) {
                        let operator = f.bindings[p.slot].token;
                        ensure!(
                            k + 1 == w && p.token == operator && e.row == h.events[w].row,
                            "wrong test installation"
                        );
                        let field = e.action.selection().map(|(_, s)| s);
                        let column = t.groups.column(source.subject(field));
                        charges.insert(
                            k,
                            SubjectMark::Test(Address {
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
        if let Some(&SubjectMark::Produced(p)) = charges.get(&i) {
            ensure!(
                p == target && target.slot == source.slot && target.token == source.token,
                "different result"
            );
            let stage = match to[k] {
                Use::Test(_) if matches!(e.action, Read { field: None, .. }) => {
                    ensure!(tests.insert(i), "repeated result test");
                    SubjectMark::Inspection
                }
                Use::Write(w, d) if tests.contains(&i) && source.receiver == Some(d.token) => {
                    ensure!(
                        w == k + 1 && h.events[w].row == e.row && !t.omitted.contains(&d.slot),
                        "missing result receiver"
                    );
                    SubjectMark::Receive(source.slot, w, d)
                }
                _ => bail!("unexpected use of test result"),
            };
            charges.insert(k, stage);
            continue;
        }
        let Some(&SubjectMark::Test(a)) = charges.get(&i) else {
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
                SubjectMark::Inspection
            }
            Use::Write(w, p) if source.receiver == Some(p.token) && tests.contains(&i) => {
                ensure!(
                    k + 1 == w && !t.omitted.contains(&p.slot) && e.row == h.events[w].row,
                    "split pattern binding"
                );
                SubjectMark::Bind(a, w, p)
            }
            _ => bail!("unexpected use of the test reference"),
        };
        charges.insert(k, stage);
    }
    ensure!(
        charges
            .values()
            .filter(|x| matches!(x, SubjectMark::Test(_) | SubjectMark::Produced(_)))
            .count()
            == tests.len(),
        "subject without inspection"
    );
    Ok(charges)
}
