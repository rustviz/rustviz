//! The common vocabulary of the lesson. No compiler objects or layout
//! decisions. Slots index the accepted bindings, events index this
//! function's list. Both indices start at zero.
use super::{
    written::{Place, Slot},
    Kind, Site,
};
use serde::Serialize;

pub(super) type Id = usize;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct History {
    pub events: Vec<Event>,
    pub gaps: Vec<Gap>,
    /// All named slots just before ordinary scope destruction.
    pub exit: Vec<State>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Event {
    pub row: usize,
    #[serde(flatten)]
    pub action: Action,
}

/// Each read is its own occurrence, even in pair(x, x). A receipt
/// names an Enter or Write event. An operand names a Read or Call.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "op")]
pub(super) enum Action {
    Enter {
        slot: Slot,
    },
    Empty {
        slot: Slot,
    },
    Read {
        source: Place,
        receipt: Id,
        mode: Mode,
    },
    Call {
        path: Site,
        definition: String,
        args: Vec<Input>,
        result: Kind,
    },
    Write {
        target: Place,
        input: Input,
    },
    Drop {
        /// A named occupant has an Enter or Write receipt.
        /// An unkept expression has a Read or Call operand instead.
        value: Id,
        cause: Cause,
    },
    /// A transfer to the caller. Neither an implicit unit, a plain
    /// unit literal nor the unit left by assignment needs a transfer.
    Return {
        input: Input,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) enum Mode {
    Copy,
    Move,
}

/// Only the provenance of a scalar matters. A constant has no
/// contributing event. This includes the unit after an assignment.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) enum Input {
    Constant,
    From(Id),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) enum Cause {
    Replace(Slot),
    Exit(Slot),
    Discard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) enum State {
    Empty,
    Full(Id),
    Moved(Id),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Gap {
    pub first: usize,
    pub last: usize,
    /// Number of events already performed at this insertion point.
    pub cut: usize,
    /// One answer per slot in scope, in binding order.
    pub slots: Vec<Answer>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Answer {
    pub state: State,
    pub read: bool,
    pub exclusive: bool,
    /// Copy types use the read question instead.
    pub take: Option<bool>,
    pub assign: bool,
}
