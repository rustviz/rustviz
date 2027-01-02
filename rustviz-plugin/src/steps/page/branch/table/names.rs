//! Which installation does a name denote here? Dates are in evaluation
//! order on every contributing visit. An assignment through p does not
//! install a different p. Neither a line number nor the identity of the
//! ultimate owner distinguishes two installations.
use super::*;
use crate::steps::words::{BorrowedPlace, Referent};

#[derive(Default)]
pub(super) struct Changes {
    writes: BTreeMap<Slot, Vec<(Date, Ways)>>,
    indices: BTreeMap<usize, Index>,
}

#[derive(Default)]
struct Index {
    range: bool,
    keys: BTreeSet<Slot>,
    changes: Vec<(Date, Ways)>,
}

impl Changes {
    pub fn collect(t: &Table<'_>, file: &File, f: &Function) -> Self {
        let mut result = Self::default();
        let mut indices = false;
        for (d, col) in t.columns.iter().enumerate() {
            let Some((r, &Local::Event(k))) = col.visits.iter().next() else {
                continue;
            };
            match t.history(r).events[k].action {
                Action::Write { target, .. } if f.bindings[target.slot].mutable => {
                    result
                        .writes
                        .entry(target.slot)
                        .or_default()
                        .push((d, col.visits.ways));
                }
                Action::Call { path, .. } if file.text.as_bytes()[path.start] == b'[' => {
                    indices = true
                }
                _ => {}
            }
        }
        if indices {
            for (r, a) in t.rows() {
                result.indices(t, file, f, r, a.history);
            }
        }
        result
    }

    // The brackets are a quotation from the source. Follow every
    // operand of the key, including *p when it reads i through p.
    // Taking &mut i needn't change i. A store or a call granted
    // mutable access can, even through another name.
    fn indices(&mut self, t: &Table<'_>, file: &File, f: &Function, r: Row, h: &History) {
        let mut edits = BTreeMap::<Slot, Vec<Id>>::new();
        for (id, e) in h.events.iter().enumerate() {
            match e.action {
                Action::Write { target, .. } => edits.entry(target.slot).or_default().push(id),
                Action::Store { .. } => edits
                    .entry(h.shared.contents[&id].root)
                    .or_default()
                    .push(id),
                _ => {}
            }
        }
        for (&id, grants) in &h.shared.writable {
            for input in grants {
                edits.entry(input.root).or_default().push(id);
            }
        }
        for (k, e) in h.events.iter().enumerate() {
            let Action::Call {
                path,
                ref args,
                range,
                ..
            } = e.action
            else {
                continue;
            };
            if file.text.as_bytes()[path.start] != b'[' {
                continue;
            }
            let history::Input::From(base) = args[0] else {
                unreachable!("index receiver")
            };
            let sub = self.indices.entry(path.start).or_default();
            sub.range = range.is_some();
            let mut first = None;
            for id in base..k {
                // A signature doesn't make the next evaluation of
                // pick() return the same number. The standard length
                // operations depend only on the receiver tracked below.
                if let Action::Call { definition, .. } = &h.events[id].action {
                    if !matches!(
                        definition.as_str(),
                        "std::string::String::len"
                            | "std::vec::Vec::<T, A>::len"
                            | "core::str::<impl str>::len"
                    ) {
                        first = Some(first.map_or(id, |d: Id| d.min(id)));
                    }
                }
                let (Action::Read {
                    source, receipt, ..
                }
                | Action::Load {
                    source, receipt, ..
                }
                | Action::Borrow {
                    source, receipt, ..
                }) = h.events[id].action
                else {
                    continue;
                };
                let mut watch = |slot: Slot| {
                    for &change in edits.get(&slot).into_iter().flatten() {
                        if id < change && first.is_none_or(|old| change < old) {
                            first = Some(change);
                        }
                    }
                };
                watch(source.slot);
                if id == base {
                    continue;
                }
                if f.bindings[source.slot].token.start < path.start {
                    sub.keys.insert(source.slot);
                }
                if let Some(binding) = h.shared.referent(receipt) {
                    watch(binding);
                    let pointer = &h.shared.references[&receipt];
                    for loan in h.shared.required(&pointer.origin) {
                        let cause = &h.shared.loans[&loan];
                        if !h.shared.references.contains_key(&cause.receipt) {
                            watch(cause.owner);
                        }
                    }
                }
            }
            if let Some(id) = first {
                sub.changes.push((t.dates[r.0][&Local::Event(id)], r.bit()));
            }
        }
    }
}

impl Table<'_> {
    fn changed(&self, slot: Slot, from: Date, at: Date) -> bool {
        self.changes
            .writes
            .get(&slot)
            .is_some_and(|writes| self.intervenes(writes, from, at))
    }

    fn intervenes(&self, writes: &[(Date, Ways)], from: Date, at: Date) -> bool {
        let common = self.crossing(from) & self.crossing(at);
        writes[writes.partition_point(|&(d, _)| d <= from)..]
            .iter()
            .take_while(|&&(d, _)| d < at)
            .any(|&(_, on)| common & on != 0)
    }

    pub(super) fn borrowed(&self, r: Row, issue: Id, at: Date) -> BorrowedPlace {
        let h = self.history(r);
        let Action::Borrow { source, access, .. } = h.events[issue].action else {
            unreachable!("not an issue")
        };
        if access.through && self.changed(source.slot, self.dates[r.0][&Local::Event(issue)], at) {
            BorrowedPlace::Earlier(source.token.first)
        } else {
            access.place()
        }
    }

    fn referent(
        &self,
        path: Site,
        at: Date,
        label: String,
        as_slice: bool,
        hidden: impl Fn(Slot) -> bool,
    ) -> Referent {
        if let Some(index) = self.changes.indices.get(&path.start) {
            if index
                .changes
                .iter()
                .any(|&(d, on)| d < at && self.crossing(at) & on != 0)
                || index.keys.iter().copied().any(hidden)
            {
                return Referent::Selection {
                    label,
                    start: path.start,
                    line: path.first,
                    range: index.range,
                    as_slice,
                };
            }
        }
        if as_slice {
            Referent::ResultSlice(label)
        } else {
            Referent::Result(label)
        }
    }

    pub(super) fn selection(
        &self,
        r: Row,
        call: Id,
        at: Date,
        label: String,
        as_slice: bool,
    ) -> Referent {
        let h = self.history(r);
        let Action::Call { path, .. } = h.events[call].action else {
            unreachable!()
        };
        let Some(&Local::Question(q)) = self.columns[at].visits.get(r) else {
            unreachable!()
        };
        let g = &h.gaps[q];
        self.referent(path, at, label, as_slice, |s| {
            g.active
                .binary_search(&s)
                .map_or(true, |p| g.slots[p].hidden_by.is_some())
        })
    }

    // A call can receive a value borrowed before the call. The same
    // inputs can appear again at a later question about using its result.
    pub(super) fn owners(&self, f: &Function, r: Row, call: Id, at: Date) -> Vec<String> {
        let mut owners = vec![];
        let h = self.history(r);
        for &issue in &h.shared.results[&call] {
            let owner = h.shared.loans[&issue].owner;
            let label = self.borrowed(r, issue, at).label(&f.bindings[owner].label);
            if !owners.contains(&label) {
                owners.push(label);
            }
        }
        owners
    }
}

impl View<'_> {
    // A connector acquires its height only after layout. Save the
    // next write of each dereferenced slot as a local dot, not a row.
    pub fn refills(self) -> BTreeMap<usize, Id> {
        let mut result = BTreeMap::new();
        for (&k, loan) in &self.history().shared.loans {
            let Some(writes) = self.table.changes.writes.get(&loan.owner) else {
                continue;
            };
            let Action::Borrow { source, access, .. } = self.history().events[k].action else {
                unreachable!()
            };
            if !access.through {
                continue;
            }
            let d = self.table.dates[self.row.0][&Local::Event(k)];
            if let Some(&write) = writes.iter().find_map(|&(at, on)| {
                if at <= d || on & self.row.bit() == 0 {
                    return None;
                }
                let Local::Event(write) = self.table.columns[at].visits.get(self.row)? else {
                    unreachable!()
                };
                Some(write)
            }) {
                result.insert(source.token.start, write);
            }
        }
        result
    }

    pub fn alternative(self, f: &Function, id: Id, path: Site) -> Referent {
        let at = self.table.dates[self.row.0][&Local::Event(id)];
        let label = self.names().calls[&path.start].clone();
        self.table.referent(path, at, label, false, |s| {
            let (Action::Load { source, .. }
            | Action::Store { target: source, .. }
            | Action::DropThrough { target: source, .. }) = self.history().events[id].action
            else {
                unreachable!()
            };
            let slot = &f.bindings[s];
            let pos = source.token.start;
            pos >= slot.scope.end
                || f.bindings[s + 1..]
                    .iter()
                    .any(|b| b.name == slot.name && (b.declared.end..b.scope.end).contains(&pos))
        })
    }

    pub fn selection(self, gap: usize, call: Id, label: String, as_slice: bool) -> Referent {
        let at = self.table.dates[self.row.0][&Local::Question(gap)];
        self.table.selection(self.row, call, at, label, as_slice)
    }

    pub fn borrowed_at(self, gap: usize, issue: Id) -> BorrowedPlace {
        let at = self.table.dates[self.row.0][&Local::Question(gap)];
        self.table.borrowed(self.row, issue, at)
    }

    pub fn owners_at(self, f: &Function, gap: usize, call: Id) -> Vec<String> {
        let at = self.table.dates[self.row.0][&Local::Question(gap)];
        self.table.owners(f, self.row, call, at)
    }
}
