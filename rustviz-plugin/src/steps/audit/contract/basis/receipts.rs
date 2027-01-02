//! Which names still denote the inputs of an earlier operation?
//! The replay identifies the write read by each dereference. Index
//! the first later installation in that slot, even on arrivals where
//! there is no conflict. No loan caption or painter date is an input.
use super::*;
use crate::steps::words::{BorrowedPlace, Supplier};

#[derive(PartialOrd, Ord, PartialEq, Eq)]
enum Reader {
    Break(history::Position),
    Call(usize),
    Star(usize),
}

#[derive(Default)]
pub(super) struct Receipts {
    readers: BTreeMap<Reader, BTreeMap<usize, Id>>,
    brackets: BTreeMap<usize, (usize, bool)>,
    selected: BTreeMap<(usize, Reader), (usize, bool)>,
    // (declaration, operand token) -> (listing row, first new write per visit)
    changes: BTreeMap<(Slot, usize), (usize, Vec<(usize, Id)>)>,
}

impl Receipts {
    pub fn read(file: &Listing, f: &Function, visits: &[Facts<'_>]) -> Result<Self> {
        let mut records = Self::default();
        for (v, h) in visits.iter().enumerate() {
            records.indices(file, f, h)?;
            let mut next = BTreeMap::new();
            for (k, e) in h.events.iter().enumerate().rev() {
                match e.action {
                    Action::Write { target, .. } => {
                        next.insert(target.slot, k);
                    }
                    Action::Borrow {
                        source, receipt, ..
                    }
                    | Action::Read {
                        source, receipt, ..
                    }
                    | Action::Load {
                        source, receipt, ..
                    } => {
                        let Some(&write) = next.get(&source.slot) else {
                            continue;
                        };
                        ensure!(
                            receipt < k && k < write && f.bindings[source.slot].mutable,
                            "impossible replacement of a read"
                        );
                        let row = file.lines.partition_point(|&p| p <= source.token.start);
                        ensure!(row == source.token.first, "wrong operand line");
                        records
                            .changes
                            .entry((source.slot, source.token.start))
                            .or_insert_with(|| (row, vec![]))
                            .1
                            .push((v, write));
                    }
                    _ => {}
                }
            }
        }
        if !records.changes.is_empty() {
            for (v, h) in visits.iter().enumerate() {
                for g in &h.gaps {
                    records
                        .readers
                        .entry(Reader::Break(g.key()))
                        .or_default()
                        .insert(v, g.cut);
                }
                for (k, e) in h.events.iter().enumerate() {
                    if let Action::Call { path, .. } = e.action {
                        records
                            .readers
                            .entry(Reader::Call(path.start))
                            .or_default()
                            .insert(v, k);
                    }
                }
            }
        }
        Ok(records)
    }

    // Reconstruct the dependencies of each subscript on this visit.
    // The completed version is still a valid description at a break
    // iff the same names are in scope with their original values.
    // At a star there need not be a break. Resolve the words at its
    // actual byte in the listing instead.
    fn indices(&mut self, file: &Listing, f: &Function, h: &Facts<'_>) -> Result<()> {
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
            let Input::From(base) = args[0] else {
                bail!("missing index operand")
            };
            let mut inputs = BTreeMap::new();
            let mut contents = BTreeSet::new();
            let affects = |id: Id, watched: &BTreeSet<Slot>| match h.events[id].action {
                Action::Write { target, .. } => watched.contains(&target.slot),
                Action::Store { .. } => watched.contains(&h.shared.contents[&id].root),
                Action::Call { .. } => h
                    .shared
                    .writable
                    .get(&id)
                    .is_some_and(|grants| grants.iter().any(|g| watched.contains(&g.root))),
                _ => false,
            };
            let mut changed = false;
            for (id, op) in h.events.iter().enumerate().take(k).skip(base) {
                // Start at the read, even for changes made while
                // evaluating the key. An opaque call in the brackets
                // identifies one evaluation, never a repeatable key.
                changed |= affects(id, &contents);
                if let Action::Call { definition, .. } = &op.action {
                    changed |= !matches!(
                        definition.as_str(),
                        "core::str::<impl str>::len"
                            | "std::string::String::len"
                            | "std::vec::Vec::<T, A>::len"
                    );
                }
                let (Action::Read {
                    source, receipt, ..
                }
                | Action::Load {
                    source, receipt, ..
                }
                | Action::Borrow {
                    source, receipt, ..
                }) = op.action
                else {
                    continue;
                };
                let key = id != base;
                ensure!(
                    !key || (path.start..path.end).contains(&source.token.start),
                    "operand outside brackets"
                );
                let named = key && f.bindings[source.slot].token.start < path.start;
                inputs
                    .entry(source.slot)
                    .and_modify(|(_, raw)| *raw |= named)
                    .or_insert((receipt, named));
                contents.insert(source.slot);
                if !key {
                    continue;
                }
                if let Some(s) = h.targets.get(&receipt) {
                    contents.insert(*s);
                    let mut pending = h.shared.references[&receipt]
                        .origin
                        .issues(&h.shared.results)
                        .to_vec();
                    while let Some(loan) = pending.pop() {
                        let l = &h.shared.loans[&loan];
                        if !h.shared.references.contains_key(&l.receipt) {
                            contents.insert(l.owner);
                        }
                        pending.extend(&l.parents);
                    }
                }
            }
            ensure!(!inputs.is_empty(), "no index base");
            let source = (
                file.lines.partition_point(|&p| p <= path.start),
                range.is_some(),
            );
            self.brackets.insert(path.start, source);
            let mut gaps = h.gaps.iter().filter(|g| g.cut > k).peekable();
            for id in k + 1..=h.events.len() {
                while let Some(g) = gaps.next_if(|g| g.cut == id) {
                    if changed || inputs.iter().any(|(&s,&(old,raw))| {
                        let Ok(j)=g.active.binary_search(&s) else {return raw};
                        let a=&g.slots[j];
                        raw && a.hidden_by.is_some() || match a.state {
                            State::Full(now)=>now!=old,
                            State::Moved(k)=>!matches!(h.events[k].action,Action::Read{receipt,..} if old==receipt),
                            State::Empty=>true,
                        }
                    }){
                        self.selected.insert((path.start,Reader::Break(g.key())),source);
                    }
                }
                let Some(e) = h.events.get(id) else { break };
                if let Action::Load { source: p, .. }
                | Action::Store { target: p, .. }
                | Action::DropThrough { target: p, .. } = e.action
                {
                    let at = p.token.start;
                    if changed
                        || inputs.iter().any(|(&s, &(_, raw))| {
                            raw && f.bindings.iter().rposition(|b| {
                                b.name == f.bindings[s].name
                                    && b.declared.end <= at
                                    && at < b.scope.end
                            }) != Some(s)
                        })
                    {
                        self.selected.insert((path.start, Reader::Star(at)), source);
                    }
                }
                changed |= affects(id, &contents);
            }
            ensure!(gaps.next().is_none(), "unordered index questions");
        }
        Ok(())
    }

    fn earlier(&self, source: written::Place, at: Reader) -> Option<usize> {
        let (row, writes) = self.changes.get(&(source.slot, source.token.start))?;
        let cuts = &self.readers[&at];
        writes
            .iter()
            .any(|(v, new)| cuts.get(v).is_some_and(|cut| new < cut))
            .then_some(*row)
    }
}

impl Facts<'_> {
    pub fn kept_from(&self, call: Id, gap: history::Position, label: String) -> Result<Supplier> {
        let Action::Call { path, .. } = self.events[call].action else {
            bail!("missing call giving the reference")
        };
        Ok(if self.receipts.brackets.contains_key(&path.start) {
            let row = self
                .receipts
                .selected
                .get(&(path.start, Reader::Break(gap)))
                .map(|&(row, _)| row);
            Supplier::Index(label, row)
        } else {
            Supplier::Call(label)
        })
    }

    pub fn selection(
        &self,
        call: Id,
        gap: history::Position,
        label: String,
        as_slice: bool,
    ) -> Result<Referent> {
        let Action::Call { path, .. } = self.events[call].action else {
            bail!("no source for selection")
        };
        Ok(self.selected(path, Reader::Break(gap), label, as_slice))
    }

    pub fn alternative(&self, path: Site, at: usize, label: String) -> Referent {
        self.selected(path, Reader::Star(at), label, false)
    }

    // A repeated quotation must distinguish a live spelling from
    // an earlier one in the same list. Each date is the listing row
    // of that bracket, regardless of the order of the alternatives.
    pub fn listed(
        &self,
        value: &mut Referent,
        site: Option<Site>,
        dated: &BTreeSet<String>,
    ) -> Result<()> {
        let (Referent::Result(label) | Referent::ResultSlice(label)) = value else {
            return Ok(());
        };
        if dated.contains(label) {
            let at = site.context("missing selection in list")?;
            let &(line, range) = self
                .receipts
                .brackets
                .get(&at.start)
                .context("missing brackets in list")?;
            *value = Referent::Selection {
                label: label.clone(),
                start: at.start,
                line,
                range,
                as_slice: matches!(value, Referent::ResultSlice(_)),
            };
        }
        Ok(())
    }

    fn selected(&self, path: Site, reader: Reader, label: String, as_slice: bool) -> Referent {
        match self.receipts.selected.get(&(path.start, reader)) {
            Some(&(line, range)) => Referent::Selection {
                label,
                start: path.start,
                line,
                range,
                as_slice,
            },
            None if as_slice => Referent::ResultSlice(label),
            None => Referent::Result(label),
        }
    }

    // At a faded line the reader's position is a measured interval.
    // Test the geometry of every contributing visit, including visits
    // without this particular conflict.
    pub fn connector_place(
        &self,
        issue: Id,
        visible: impl Fn(usize, Id) -> Result<bool>,
    ) -> Result<BorrowedPlace> {
        let Action::Borrow { source, access, .. } = self.events[issue].action else {
            bail!("no loan at connector")
        };
        ensure!(access.through, "changed name for a direct borrow");
        if let Some((row, writes)) = self
            .receipts
            .changes
            .get(&(source.slot, source.token.start))
        {
            for &(v, k) in writes {
                if visible(v, k)? {
                    return Ok(BorrowedPlace::Earlier(*row));
                }
            }
        }
        Ok(BorrowedPlace::Referent)
    }

    pub fn place_at(&self, issue: Id, gap: history::Position) -> Result<BorrowedPlace> {
        self.borrowed_place(issue, Reader::Break(gap))
    }

    pub fn call_place(&self, issue: Id, call: Id) -> Result<BorrowedPlace> {
        let Action::Call { path, .. } = self.events[call].action else {
            bail!("missing result call")
        };
        self.borrowed_place(issue, Reader::Call(path.start))
    }

    fn borrowed_place(&self, issue: Id, at: Reader) -> Result<BorrowedPlace> {
        let Action::Borrow { source, access, .. } = self.events[issue].action else {
            bail!("missing borrowed operand")
        };
        Ok(if !access.through {
            BorrowedPlace::Binding
        } else if let Some(row) = self.receipts.earlier(source, at) {
            BorrowedPlace::Earlier(row)
        } else {
            BorrowedPlace::Referent
        })
    }
}
