//! One proposed statement at one break, independent of the compiler
//! and layout. The histories and the page reader each compute these
//! answers. Only the corresponding answer can make an offer.
use serde::Serialize;

/// Indices of declarations and operations in this function.
pub type Slot = usize;
pub type Id = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum State {
    Empty,
    Full(Id),
    Moved(Id),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Answer {
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_by: Option<Slot>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub demands: Vec<Demand>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalid: Option<Loss>,
    /// This edit fails even though lookup, the actual suppliers
    /// and all the current restrictions would permit a read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interference: Option<Box<Interference>>,
    pub read: bool,
    pub exclusive: bool,
    /// Copy types use the read question instead.
    pub take: Option<bool>,
    pub assign: bool,
    /// Access to the pointee is independent of binding mutability
    /// and of the permission to replace the reference in the slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub through: Option<Through>,
}

/// One witness for the proposed use, common to all its arrivals.
/// Event numbers here belong to the witness visit. It need not
/// contain the proposed operation. No conflict means the extended
/// loan would conflict with the operation itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Interference {
    pub visit: usize,
    /// All visits on which this edit connects the same written
    /// issue to the same first conflict. A reason can run on more
    /// visits than the ones on which it prevents the edit.
    pub witnesses: u64,
    pub issue: Id,
    pub owner: Slot,
    pub through: bool,
    pub from: usize,
    pub conflict: Option<(Loss, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Through {
    pub read: bool,
    pub write: bool,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub enum Loss {
    Move(Id),
    /// First conflicting operation. A retained replacing drop when
    /// present, otherwise the write itself. Both use the same dot.
    Replace(Id),
    Close(Slot),
    Borrow(Id),
    /// Activation of a reservation at this call.
    Activation(Id),
    /// A mutable loan can no longer extend across even a shared
    /// access, unlike a shared loan which survives a reservation.
    Read(Id),
    SharedBorrow(Id),
    Reservation(Id),
    Update(Id),
}

impl Loss {
    /// A close is ordered separately by its brace.
    pub(super) fn before(self, cut: Id) -> bool {
        use Loss::*;
        match self {
            Move(k) | Replace(k) | Borrow(k) | Activation(k) | Read(k) | SharedBorrow(k)
            | Reservation(k) | Update(k) => k < cut,
            Close(_) => false,
        }
    }
}

/// The last requirement can be a use on this visit or a
/// continuation that ceases to be possible at dispatch.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(untagged)]
pub enum Requirement {
    Use(Id),
    Entrance {
        turn: usize,
    },
    /// A primary kill has already removed the restriction on a
    /// pointer, but demand for the object continues across the cut.
    Across {
        cut: Id,
    },
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Holder {
    Named {
        slot: Slot,
        receipt: Id,
    },
    Argument {
        operand: Id,
        call: Id,
    },
    /// Only the lifetime of the private place holding a choice or
    /// a call result for this argument. No address transfer is implied.
    Temporary {
        operand: Id,
        call: Id,
    },
    /// A subscript result used only by the following scalar copy.
    Element {
        call: Id,
    },
    /// The slot's lifetime requires this issue through an inclusion
    /// elsewhere in the function. There need not be a current value.
    /// A saved operand can outlast its source.
    Lifetime {
        slot: Slot,
        receipt: Option<Id>,
        argument: Option<(Id, Id)>,
    },
    /// The lifetime of an input parameter is required through
    /// return. Replacing its value cannot shorten that lifetime.
    Parameter {
        slot: Slot,
    },
    /// Overwriting a pointer ends the restriction on its previous
    /// dereference. A derived reference can still need the object.
    Replaced {
        slot: Slot,
        last: Requirement,
    },
    /// Death of the base can end the *restriction* on it before
    /// a derived reference's last use. No receipt is read here.
    Storage {
        slot: Slot,
        /// Later demand through a surviving descendant or saved operand.
        last: Requirement,
    },
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub struct Demand {
    pub issue: Id,
    pub by: Holder,
}

/// A caller can impose a lifetime we cannot meet with a fresh
/// local. Omitting an invitation then makes no negative claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
enum Assignment {
    Offered,
    Refused,
    Silent,
}

/// Evidence carried by the words at a line. There is no constructor
/// from a declaration or a flag, and no default. The page reader
/// also checks the evidence against the answer *at this line*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Permissions {
    assignment: Assignment,
    read: bool,
    through: Option<Through>,
}

impl Answer {
    pub fn permissions(&self, caller_bound: bool) -> Permissions {
        Permissions {
            assignment: if !self.assign {
                Assignment::Refused
            } else if caller_bound {
                Assignment::Silent
            } else {
                Assignment::Offered
            },
            read: self.read,
            through: self.through,
        }
    }
}

impl Permissions {
    pub fn offers_assignment(self) -> bool {
        self.assignment == Assignment::Offered
    }
    pub fn refuses_assignment(self) -> bool {
        self.assignment == Assignment::Refused
    }
    pub fn read(self) -> bool {
        self.read
    }
    pub fn through(self) -> Option<Through> {
        self.through
    }
}
