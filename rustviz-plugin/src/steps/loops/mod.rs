//! Written control sites and the path of a failed recurring edit.
//! All values, transfers and visits use the ordinary History.
use super::{file::Site, File, TyCtxt};
use serde::Serialize;
use std::collections::BTreeSet;

pub(super) mod compiler;
pub(super) mod suppliers;
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Syntax {
    pub outer: Site,
    pub statement: Site,
    pub expression: Site,
    pub keyword: Site,
    /// The header of a plain loop has no conditional dispatch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<Site>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Items>,
    pub body: Site,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<Site>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub continues: Vec<Site>,
}

/// A successful next opens the item binding in the body.
/// The head expression is evaluated once, before the first next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Items {
    pub head: Site,
    pub binding: Site,
    pub source: Iterable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Iterable {
    Range { inclusive: bool },
}

impl Syntax {
    pub fn has_jumps(&self) -> bool {
        !self.breaks.is_empty() || !self.continues.is_empty()
    }

    pub fn diverges(&self) -> bool {
        self.test.is_none() && self.breaks.is_empty()
    }

    pub fn in_body(&self, start: usize) -> bool {
        (self.body.start..self.body.end).contains(&start)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) enum Arrival {
    Entry,
    Again,
}

/// The edit is scoped to the question. Reusing its calculation for
/// two newline bytes never licenses inserting at both at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) enum Demand {
    Edit,
    Written(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) enum Leg {
    Entry,
    Enter,
    Back,
    Leave,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) struct Failure {
    pub lost: Demand,
    pub on: Arrival,
    pub route: Vec<Leg>,
    pub needed: Demand,
    pub when: Arrival,
}

// The same two endpoints can be related by infinitely many walks.
// State one shortest witness for each pair of operations and ages.
// Every leg is supplied by the search which found that witness.
pub(super) fn witnesses(all: BTreeSet<Failure>) -> BTreeSet<Failure> {
    let mut first = std::collections::BTreeMap::new();
    for v in all {
        let key = (v.lost, v.on, v.needed, v.when);
        let entry = first.entry(key).or_insert_with(|| v.clone());
        if v.route.len() < entry.route.len() {
            *entry = v
        }
    }
    first.into_values().collect()
}
