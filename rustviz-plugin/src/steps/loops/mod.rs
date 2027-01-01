//! A cyclic body has no list of complete words. Keep a transition
//! relation on prefixes and a separate relation for each written edit.
//! Only the wire types below are common to the two constructions.
use super::{file::Site, history::Answer, File, TyCtxt};
use serde::Serialize;
use std::collections::BTreeSet;

pub(super) mod compiler;
mod source;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) enum Age {
    Argument,
    Here,
    Earlier,
}

/// A site is the byte at the start of its token. On a particular
/// prefix this selects the last still unrepaired occurrence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) struct Origin {
    pub site: usize,
    pub age: Age,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) enum Holding {
    Own(Origin),
    Lost(Origin),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) struct Visit {
    pub at: Point,
    pub arrival: Arrival,
    pub value: Holding,
    pub installed: BTreeSet<usize>,
}

/// One payment describes one transition on this visit. Both
/// alternatives of a test read its operand, including the last one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Step {
    Entry,
    Enter {
        read: usize,
    },
    Leave {
        read: usize,
    },
    Store {
        target: usize,
        result: usize,
        drop: Option<Origin>,
    },
    Take {
        source: usize,
        argument: Origin,
        call: usize,
    },
    Back,
    Close {
        drop: Option<Origin>,
        order: [usize; 2],
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Edge {
    pub step: Step,
    pub next: Option<Visit>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Port {
    pub here: Visit,
    pub rank: usize,
    pub outgoing: Vec<Edge>,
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

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Case {
    pub visit: Visit,
    /// Keep the receipt for this prefix, but give the common edit
    /// verdict at every arrival. The copy question uses read.
    pub slots: [Answer; 2],
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Question {
    pub at: Point,
    pub cases: Vec<Case>,
    pub failures: BTreeSet<Failure>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct History {
    pub ports: Vec<Port>,
    pub questions: Vec<Question>,
    pub newlines: Vec<Newline>,
}

#[derive(Serialize)]
pub(super) struct Evidence {
    pub values: Result<History, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof: Option<Result<compiler::Proof, String>>,
}

pub(super) fn evaluate(
    tcx: TyCtxt<'_>,
    file: &File,
    r: &super::Record,
    f: &super::written::Function,
    syntax: &Syntax,
    program: &compiler::Program,
    checked: bool,
) -> Evidence {
    let values = source::evaluate(file, f, syntax).map_err(|e| format!("{e:#}"));
    let proof = if checked {
        values.as_ref().ok().map(|proposed| {
            compiler::check(tcx, file, r.def, f, syntax, proposed, program)
                .map_err(|e| format!("{e:#}"))
        })
    } else {
        None
    };
    Evidence { values, proof }
}

#[cfg(test)]
mod tests;
