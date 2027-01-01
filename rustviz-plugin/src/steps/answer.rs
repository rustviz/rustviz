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
    /// The root installation remains, at least one child has moved.
    /// Even moving all children never moves the root.
    Partial(Id),
    Moved(Id),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Answer {
    pub state: State,
    /// All member answers in declaration preorder, indexed from this binding.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Answer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_by: Option<Slot>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub demands: Vec<Demand>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalid: Option<Loss>,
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
    /// Death of the base can end the *restriction* on it before
    /// a derived reference's last use. No receipt is read here.
    Storage {
        slot: Slot,
        /// Later demand through a surviving descendant or saved operand.
        last: Id,
    },
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub struct Demand {
    pub issue: Id,
    pub by: Holder,
}

/// Evidence carried by the words at a line. There is no constructor
/// from a declaration or a flag, and no default. The page reader
/// also checks the evidence against the answer *at this line*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Permissions {
    offer: bool,
    read: bool,
    through: Option<Through>,
}

impl Answer {
    pub fn permissions(&self, slot: Slot, parameters: usize) -> Permissions {
        Permissions {
            // A fresh short-lived borrow generally won't meet the
            // incoming lifetime. Don't invite this particular edit.
            offer: self.assign && !(slot < parameters && self.through.is_some()),
            read: self.read,
            through: self.through,
        }
    }
}

impl Permissions {
    pub fn offers_assignment(self) -> bool {
        self.offer
    }
    pub fn read(self) -> bool {
        self.read
    }
    pub fn through(self) -> Option<Through> {
        self.through
    }
}
