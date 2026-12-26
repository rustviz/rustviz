//! Execution steps of a body, independent of their presentation.
use super::*;

/// Payload indices refer to the immutable table being consumed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum StepId {
    Entry(Slot),
    /// Includes both StorageLive and StorageDead.
    Access(Input),
    /// A write of an owner also initializes its routed fields.
    Field(Point, Slot),
    /// A lifetime boundary without a separate MIR storage operand.
    Scope(Point, Slot),
    OffGraph(usize, usize),
    Issue(usize),
    End(usize),
    Drop(Point),
    Cleanup(usize),
    /// A separately accounted part of the cleanup at this index.
    Member(usize),
    FieldEnd(usize),
    Saved(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mismatch {
    Missing(StepId),
    Doubled(StepId),
    Unexpected(StepId),
}

/// Keep the expected identities immutable. Pass every receipt to
/// `check` before deduplicating or grouping them for display.
pub(crate) struct Steps<'t> {
    ids: BTreeSet<StepId>,
    scopes: BTreeMap<(Point, Slot), StepId>,
    cleanup: &'t [Cleanup],
}

impl<'t> Steps<'t> {
    pub(crate) fn iter(&self) -> impl ExactSizeIterator<Item = StepId> + '_ {
        self.ids.iter().copied()
    }

    pub(crate) fn check(&self, actual: impl IntoIterator<Item = StepId>) -> Result<(), Mismatch> {
        let mut seen = BTreeSet::new();
        for id in actual {
            if !self.ids.contains(&id) {
                return Err(Mismatch::Unexpected(id));
            }
            if !seen.insert(id) {
                return Err(Mismatch::Doubled(id));
            }
        }
        if let Some(&id) = self.ids.difference(&seen).next() {
            return Err(Mismatch::Missing(id));
        }
        Ok(())
    }

    /// All visits of the same drop, preserving their entrance edges,
    /// jumps, tested variants and the outcome (including a failed proof).
    pub(crate) fn drop_sites(&self, at: Point) -> impl Iterator<Item = (usize, &'t Cleanup)> + '_ {
        let start = self.cleanup.partition_point(|c| c.at < at);
        self.cleanup.iter().enumerate().skip(start).take_while(move |(_, c)| c.at == at)
    }

    pub(crate) fn scope_owner(&self, at: Point, slot: Slot) -> Option<StepId> {
        self.scopes.get(&(at, slot)).copied()
    }

    fn add(&mut self, id: StepId) {
        assert!(self.ids.insert(id), "{id:?}");
    }

    fn fields_leaving(&mut self, t: &Table, at: Point, root: Slot, owner: StepId) {
        for &field in t.routes.fields(root) {
            self.add(StepId::Scope(at, field));
            self.scopes.insert((at, field), owner);
        }
    }
}

/// Read the incoming projections independently of naming. A parameter can
/// be forwarded to a new binding, leaving no displayed capture. The MIR
/// debug projection still designates an input of the coroutine.
pub(super) fn incoming<'tcx>(b: &Body<'tcx>, p: &Places<'tcx>, routes: &Routes) -> Vec<Slot> {
    let mut slots = Vec::new();
    for arg in b.args_iter() {
        slots.push(arg.index());
        slots.extend_from_slice(routes.fields(arg.index()));
    }
    // Multiple debug records can describe the same projection.
    let mut captures = BTreeSet::new();
    for info in &b.var_debug_info {
        if let mir::VarDebugInfoContents::Place(q) = info.value {
            if !q.projection.is_empty() && p.vars[q.local.index()].storage == Storage::Capture {
                captures.insert(p.slots[&q]);
            }
        }
    }
    slots.extend(captures);
    for (s, v) in p.vars.iter().enumerate() {
        if v.incoming_static() && v.static_item() && v.written.is_none() {
            slots.push(s);
        }
    }
    slots
}

impl Table {
    pub(crate) fn inventory(&self) -> Steps<'_> {
        use StepId::*;
        let mut steps = Steps { ids: BTreeSet::new(), scopes: BTreeMap::new(), cleanup: &self.cleanup };

        for &s in &self.incoming {
            steps.add(Entry(s));
        }
        // Storage already live at function entry has no explicit
        // StorageDead. The output (local zero) belongs to the caller.
        let fixed: Vec<_> = self
            .vars
            .iter()
            .enumerate()
            .skip(1)
            .filter_map(|(s, v)| {
                (v.parent.is_none() && self.flow.certainty(&self.graph, s, At::Before(0)).stored).then_some(s)
            })
            .collect();

        for (at, statement) in self.steps.iter().enumerate() {
            for (index, operand) in statement.uses.iter().enumerate() {
                let id = Access(Input { at, index });
                steps.add(id);
                match operand.op {
                    Operation::Close => steps.fields_leaving(self, at, operand.slot, id),
                    Operation::Store if !statement.check() && statement.form != Form::Diverge => {
                        for &part in self.routes.fields(operand.slot) {
                            steps.add(Field(at, part));
                        }
                    }
                    _ => {}
                }
            }
            if statement.form == Form::Return {
                for &s in &fixed {
                    let id = Scope(at, s);
                    steps.add(id);
                    steps.fields_leaving(self, at, s, id);
                }
            }
        }
        for (i, off) in self.detached.iter().enumerate() {
            for index in 0..off.step.uses.len() {
                steps.add(OffGraph(i, index));
            }
        }
        for (i, loan) in self.borrows.iter().enumerate() {
            assert_eq!(i, loan.id);
            steps.add(Issue(i));
        }
        for i in 0..self.relations.ends.len() {
            steps.add(End(i));
        }

        for &at in self.destruction.keys() {
            steps.add(Drop(at));
        }
        assert!(self.cleanup.is_sorted_by_key(|c| c.at));
        for (i, site) in self.cleanup.iter().enumerate() {
            assert!(self.destruction.contains_key(&site.at));
            steps.add(Cleanup(i));
            if site.member {
                steps.add(Member(i));
            }
        }
        for i in 0..self.field_ends.len() {
            steps.add(FieldEnd(i));
        }
        for i in 0..self.saved.len() {
            steps.add(Saved(i));
        }
        steps
    }
}

#[cfg(test)]
#[path = "tests/inventory.rs"]
mod tests;
