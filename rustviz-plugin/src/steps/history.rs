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
    #[serde(skip_serializing_if = "outer_only")]
    pub closes: Vec<Close>,
    /// Each slot just before destruction in its own frame.
    pub exit: Vec<State>,
}

fn outer_only(ends: &[Close]) -> bool {
    ends.iter().all(|c| c.outer)
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Close {
    pub block: Site,
    pub slots: Vec<Slot>,
    /// Immediately after any drops, before the enclosing continuation.
    pub cut: usize,
    #[serde(skip)]
    pub outer: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Event {
    pub row: usize,
    #[serde(flatten)]
    pub action: Action,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Operator {
    Neg,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// Each read is its own occurrence, even in pair(x, x). A receipt
/// names an Enter or Write event. An operand names a Read, Call or Compute.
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
    Compute {
        site: Site,
        operator: Operator,
        kind: Kind,
        args: Vec<Input>,
        result: Kind,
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
    /// The implicit copy after the right operand of a compound store.
    Update,
    Copy,
    Move,
}

/// Only the provenance of a scalar matters. A constant has no
/// contributing event. This includes the unit after an assignment.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) enum Input {
    Constant,
    From(Id),
    Computed(Id),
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
    /// Parallel to slots. Omit the identity map in the trace.
    #[serde(skip_serializing_if = "prefix")]
    pub active: Vec<Slot>,
    /// One answer per slot in scope, in binding order.
    pub slots: Vec<Answer>,
}

fn prefix(slots: &[Slot]) -> bool {
    slots.iter().copied().eq(0..slots.len())
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Answer {
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_by: Option<Slot>,
    pub read: bool,
    pub exclusive: bool,
    /// Copy types use the read question instead.
    pub take: Option<bool>,
    pub assign: bool,
}
