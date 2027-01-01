//! Written control sites and the path of a failed recurring edit.
//! All values, transfers and visits use the ordinary History.
use super::{file::Site, File, TyCtxt};
use serde::Serialize;
use std::collections::BTreeSet;

pub(super) mod compiler;
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Syntax {
    pub outer: Site,
    pub statement: Site,
    pub expression: Site,
    pub keyword: Site,
    pub test: Site,
    pub body: Site,
    pub actions: Vec<Action>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Operation {
    Replace,
    Take,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Action {
    pub kind: Operation,
    pub statement: Site,
    pub variable: Site,
    pub call: Site,
    pub helper: Site,
    pub definition: String,
}

// Body(0) is both ends of an empty body. Test is a port, never a
// written insertion. A closed scope has no successor at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) enum Point {
    Before,
    Test,
    Body(usize),
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Boundary {
    Comment,
    Unfinished,
    Gap(Point),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Newline {
    pub byte: usize,
    pub row: usize,
    pub at: Boundary,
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
