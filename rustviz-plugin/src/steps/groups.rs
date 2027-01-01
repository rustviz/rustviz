//! One display policy, evaluated on the walk by the artist and
//! again on the independently derived answers by the page reader.
//! A column number identifies a place on this particular drawing.
//! It never introduces a binding or a new value in the history.
use super::{
    history::{Action, Event, Gap, Parts, Subject},
    written::{Function, Slot},
};
use std::collections::{BTreeMap, BTreeSet};

/// Decide once, for an entire scope. Test *every* child including
/// the ones nobody names. Test presence between operations too,
/// even if the function has no insertion point on any line.
fn open(events: &[Event], gaps: &[Gap], parts: &Parts) -> BTreeSet<Slot> {
    let mut split = BTreeSet::new();
    for gap in gaps {
        for (&slot, whole) in gap.active.iter().zip(&gap.slots) {
            if whole
                .fields
                .iter()
                .any(|a| (a.read, a.exclusive) != (whole.read, whole.exclusive))
            {
                split.insert(slot);
            }
        }
    }
    for (&id, kept) in &parts.remaining {
        if !kept.is_empty() {
            if let Action::Read { source, .. } = events[id].action {
                split.insert(source.slot);
            }
        }
    }
    split
}

#[derive(Default)]
pub(super) struct Groups {
    roots: usize,
    // A selected but unsplit field shares the root's column.
    by_place: BTreeMap<Subject, Slot>,
    fields: Vec<(Subject, usize)>,
    // Keep even the one-column families. A move can remove the
    // last child. A late read must never restore the whole.
    pub families: BTreeMap<Slot, Vec<Slot>>,
}

impl Groups {
    pub fn new(f: &Function, events: &[Event], gaps: &[Gap], parts: &Parts) -> Self {
        let split = open(events, gaps, parts);
        let mut first = BTreeMap::new();
        for (id, e) in events.iter().enumerate() {
            if let Action::Read {
                source,
                field: Some(field),
                ..
            }
            | Action::Borrow {
                source,
                field: Some(field),
                ..
            } = &e.action
            {
                if !f.bindings[source.slot].members.is_empty() {
                    first
                        .entry(Subject::member(source.slot, field.index))
                        .or_insert(id);
                }
            }
        }
        let roots = f.bindings.len();
        let mut groups = Self {
            roots,
            ..Self::default()
        };
        for (place, id) in first {
            let members = groups
                .families
                .entry(place.slot)
                .or_insert_with(|| vec![place.slot]);
            if split.contains(&place.slot) {
                let column = roots + groups.fields.len();
                groups.by_place.insert(place, column);
                groups.fields.push((place, id));
                members.push(column);
            }
        }
        groups
    }

    pub fn column(&self, p: Subject) -> Slot {
        self.by_place.get(&p).copied().unwrap_or(p.slot)
    }

    pub fn place(&self, column: Slot) -> Subject {
        column
            .checked_sub(self.roots)
            .and_then(|i| self.fields.get(i))
            .map_or(Subject::root(column), |&(p, _)| p)
    }

    pub fn first(&self, column: Slot) -> Option<usize> {
        self.fields
            .get(column.checked_sub(self.roots)?)
            .map(|p| p.1)
    }

    pub fn named(&self) -> usize {
        self.roots + self.fields.len()
    }

    // Keep binding numbers stable, but put a field beside its own
    // binding in space, keyboard order and the accessible reading order.
    pub fn order(&self, total: usize) -> Vec<Slot> {
        let mut slots = Vec::with_capacity(total);
        for s in 0..self.roots {
            slots.push(s);
            if let Some(family) = self.families.get(&s) {
                slots.extend_from_slice(&family[1..]);
            }
        }
        slots.extend(self.named()..total);
        slots
    }
}
