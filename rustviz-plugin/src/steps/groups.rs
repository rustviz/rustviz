//! One display policy, evaluated on the walk by the artist and
//! again on the independently derived answers by the page reader.
//! A column number identifies a place on this particular drawing.
//! It never introduces a binding or a new value in the history.
use super::{
    history::{Action, Event, Family, Gap, Parts, Selection, Subject},
    written::{Function, Place, Slot},
};
use std::collections::{BTreeMap, BTreeSet};

/// Decide once, for an entire scope. Test *every* child including
/// the ones nobody names. Test presence between operations too,
/// even if the function has no insertion point on any line.
fn open(f: &Function, events: &[Event], gaps: &[Gap], parts: &Parts) -> BTreeSet<Slot> {
    let mut split = BTreeSet::new();
    for gap in gaps {
        for (&slot, whole) in gap.active.iter().zip(&gap.slots) {
            let base = if f.bindings[slot].ty.is_reference() {
                (whole.read, whole.through.as_ref().is_some_and(|t| t.write))
            } else {
                (whole.read, whole.exclusive)
            };
            if whole.fields.iter().any(|a| (a.read, a.exclusive) != base) {
                split.insert(slot);
            }
        }
    }
    for (&id, kept) in &parts.remaining {
        let (owner, _) = events[id].action.field_change().unwrap();
        if !kept.is_empty() && kept.len() < f.bindings[owner.slot].members.len() {
            split.insert(owner.slot);
        }
    }
    split
}

#[derive(Default, Clone)]
pub(super) struct Groups {
    roots: usize,
    // A selected but unsplit field shares the root's column.
    by_place: BTreeMap<Subject, Slot>,
    fields: Vec<(Subject, (Place, Selection))>,
    // Keep even the one-column families. A move can remove the
    // last child. A late read must never restore the whole.
    pub families: BTreeMap<Slot, Vec<Slot>>,
}

impl Groups {
    /// A declaration has the same columns on every visit. A witness
    /// in one arm can name the field beside the declaration even on
    /// rows that never enter that arm.
    pub fn across<'a>(
        f: &Function,
        walks: impl IntoIterator<Item = (&'a [Event], &'a [Gap], &'a Parts)>,
    ) -> Self {
        let mut split = BTreeSet::new();
        let mut first = BTreeMap::new();
        for (events, gaps, parts) in walks {
            split.extend(open(f, events, gaps, parts));
            for e in events {
                if let Some((source, field)) = e.action.occurrence() {
                    if !f.test_address(source.slot) && !f.bindings[source.slot].members.is_empty() {
                        first
                            .entry(Subject::member(source.slot, field.index))
                            .or_insert_with(|| (source, field.clone()));
                    }
                }
            }
        }
        let roots = f.bindings.len();
        let mut groups = Self {
            roots,
            ..Self::default()
        };
        for (place, occurrence) in first {
            let members = groups
                .families
                .entry(place.slot)
                .or_insert_with(|| vec![place.slot]);
            if split.contains(&place.slot) && !f.bindings[place.slot].members.sum() {
                let column = roots + groups.fields.len();
                groups.by_place.insert(place, column);
                groups.fields.push((place, occurrence));
                members.push(column);
            }
        }
        groups
    }

    /// A change to an exposed ordinary product pays for fields
    /// even on a single column. Replacing an owner with its own
    /// destructor pays for the whole. A write inside it still
    /// pays for just the old field, possibly in that same column.
    pub fn field_charges(&self, f: &Function, write: &Action) -> Option<bool> {
        match write {
            Action::WriteField { .. } => Some(true),
            Action::Write { target, .. } => {
                let b = &f.bindings[target.slot];
                Some(
                    self.families.contains_key(&target.slot)
                        && !b.ty.destructor()
                        && !b.members.sum(),
                )
            }
            _ => None,
        }
    }

    /// Include the owner even if this drawing needs no separate child.
    pub fn family(&self, root: Slot) -> impl Iterator<Item = Slot> + '_ {
        std::iter::once(root).chain(
            self.families
                .get(&root)
                .into_iter()
                .flat_map(|v| v[1..].iter().copied()),
        )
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

    pub fn first(&self, column: Slot) -> Option<(Place, &Selection)> {
        self.fields
            .get(column.checked_sub(self.roots)?)
            .map(|p| (p.1 .0, &p.1 .1))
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
