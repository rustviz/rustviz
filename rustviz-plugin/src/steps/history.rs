//! The common vocabulary of the lesson. No compiler objects or layout
//! decisions. The first slots name the function's bindings. A direct
//! borrow may also name a temporary column, numbered after all
//! bindings in order of destruction. Event IDs index only this
//! path's list. Both indices start at zero.
use super::{
    written::{Place, Slot},
    Kind, Site,
};
use serde::Serialize;

pub(super) type Id = usize;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct History {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub turns: Vec<Turn>,
    pub events: Vec<Event>,
    #[serde(skip_serializing_if = "Shared::empty")]
    pub shared: Shared,
    pub gaps: Vec<Gap>,
    #[serde(skip_serializing_if = "outer_only")]
    pub closes: Vec<Close>,
    /// Each departing slot just before destruction in its own frame.
    /// Slots without a close on this path are inactive, padded by Empty.
    pub exit: Vec<State>,
}

/// The subject is the actual tested operand. The extent includes the
/// whole expression. Each alternative is identified even when empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Fork {
    pub extent: Site,
    pub test: Site,
    pub arms: Vec<Arm>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Arm {
    pub label: Label,
    pub body: Option<Site>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Label {
    Then,
    Else,
    Skip,
    Case { pattern: Site, selector: Selector },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub(super) enum Selector {
    Bits(#[serde(serialize_with = "exact")] u128),
    Variant(usize),
    Rest,
}

// As with scalar construction inputs, keep even a u128 exact in JSON.
fn exact<S: serde::Serializer>(value: &u128, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{value:x}"))
}

/// The selected arm owns events [start, end). Two empty arms can
/// have identical cuts. It is the choice that identifies the visit.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Turn {
    pub fork: Fork,
    pub arm: usize,
    pub input: Input,
    pub start: usize,
    pub end: usize,
}

impl History {
    /// A whole temporary originates at a named use or at the return
    /// of a call or a finished construction. Never look up the current occupant.
    pub fn supplied<'a>(&'a self, f: &'a super::written::Function, id: Id) -> Option<&'a Kind> {
        match &self.events.get(id)?.action {
            Action::Read {
                mode: Mode::Field(_),
                ..
            } => Some(&f.result),
            Action::Read { source, .. } => Some(&f.bindings.get(source.slot)?.ty),
            Action::Call { result, .. } | Action::Build { result, .. } => Some(result),
            _ => None,
        }
    }

    /// Every written block has a close. Only a declaration leaving
    /// scope requires its own closing dot.
    pub fn departures(&self) -> impl Iterator<Item = &Close> {
        self.closes.iter().filter(|c| !c.slots.is_empty())
    }
}

fn outer_only(ends: &[Close]) -> bool {
    ends.iter().all(|c| c.outer)
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Close {
    pub block: Site,
    /// Complete lexical extents in this block, final expression included.
    /// Already in the source trace. Compare even on a single row.
    #[serde(skip)]
    pub statements: Vec<Site>,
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

/// The head links to the written name (possibly an alias) or to the
/// opening parenthesis. The result type identifies the definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Shape {
    pub head: Site,
    pub constructor: Constructor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) enum Constructor {
    EmptyVector,
    Tuple,
    Struct,
    Variant { index: usize, name: String },
}

/// A record can supply its positions in any order. A shorthand
/// still has two roles, even if both identify the same token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Field {
    pub index: usize,
    pub name: Option<String>,
    pub label: Option<Site>,
    pub expression: Site,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Constant {
    pub site: Site,
    pub value: Literal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) enum Literal {
    Scalar { ty: Kind, bits: String },
    Unit,
    ImplicitUnit,
}

/// Each producer supplies exactly one position. An immediate constant
/// might first occur in MIR *after* evaluating its siblings. Record
/// its own source cut as well as the checked operand at assembly.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) enum Element {
    Produced(Id),
    Constant {
        value: Constant,
        cut: usize,
        row: usize,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Contribution {
    pub field: Field,
    pub element: Element,
}

/// A numbered input required by the output lifetime. Two positions
/// can constrain one result even when both operands copy the same value.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Requirement {
    pub position: usize,
    pub site: Site,
}

impl Contribution {
    // The complete expression is the literal, even when grouped.
    // Keep its operand, cut and bits in the history. An assignment
    // producing () or a block ending in a literal is a delivery.
    pub fn written_constant(&self) -> bool {
        matches!(&self.element, Element::Constant {
            value: Constant { site, value: Literal::Unit | Literal::Scalar { .. } },
            ..
        } if *site == self.field.expression)
    }
}

pub(super) use super::words::{BorrowKind, Borrowing as Access};

/// Each read is its own occurrence, even in pair(x, x). A receipt
/// of a named owner is its Enter or Write event. For a borrowed
/// temporary it is the Call that produced the owner. That owner has a
/// column after the bindings and cannot occur in an editable gap.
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
    Borrow {
        source: Place,
        receipt: Id,
        #[serde(skip_serializing_if = "Access::direct_shared")]
        access: Access,
    },
    /// The inspection of a completed reference initializer follows
    /// any inner destructions, even without another written use.
    Inspect {
        slot: Slot,
        receipt: Id,
    },
    Compute {
        site: Site,
        operator: Operator,
        kind: Kind,
        args: Vec<Input>,
        result: Kind,
    },
    /// Completion of a call with reference inputs. A unit result
    /// can still be due to a receiver at a later closing brace.
    Complete {
        call: Id,
    },
    Call {
        path: Site,
        definition: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        format: Option<super::formatting::Format>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        requires: Vec<Requirement>,
        /// Independent evidence of origin, unavailable from the
        /// lifetime relation alone. The input binding of String::as_str
        /// can own a String or hold a shared reference to one.
        #[serde(skip_serializing_if = "Option::is_none")]
        slice_of: Option<Slot>,
        args: Vec<Input>,
        result: Kind,
    },
    Build {
        site: Site,
        shape: Shape,
        // In evaluation order. field.index is the destination position.
        fields: Vec<Contribution>,
        result: Kind,
    },
    Write {
        target: Place,
        input: Input,
    },
    /// A discarded whole whose temporary goes dead without drop glue.
    /// Its producer still has exactly one consumer.
    Unused {
        value: Id,
    },
    Drop {
        /// A named occupant has an Enter or Write receipt.
        /// An unkept expression has a Read, Call or Build operand.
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
    /// Testing a variant reads the tag even for a non-Copy enum.
    Discriminant,
    Copy,
    Move,
    /// Read the shared receiver to borrow this one field.
    Field(ProjectedField),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct ProjectedField {
    pub index: usize,
    pub token: Site,
    pub name: String,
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
pub(super) struct Through {
    pub read: bool,
    pub write: bool,
}

/// Receipts, loans and ends have independent identities. The current
/// language proves one receipt per reference binding and one end per
/// issue on its single path. Those are checks on the records.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct Shared {
    /// Supplier events whose &String operand is used as a slice.
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub slices: std::collections::BTreeSet<Id>,
    /// Keyed by the Enter or Write supplying the reference.
    pub references: std::collections::BTreeMap<Id, Reference>,
    /// Keyed by the Borrow event, separately for each occurrence of &x.
    pub loans: std::collections::BTreeMap<Id, Loan>,
    /// Deduplicate by issue only here. Each call keeps the immediate
    /// edges, so following one route never requires unfolding a tree.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub results: Results,
    /// Reborrows through private temporaries in derivation order.
    /// Keyed by the public operand they forward.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub forwarded: std::collections::BTreeMap<Id, Vec<Forward>>,
    /// In delivery order, with simultaneous ends in issue order.
    /// The index is the identity used on the page.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ends: Vec<LoanEnd>,
    /// Each pending operand can keep a local loan through to a call.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub arguments: std::collections::BTreeMap<Id, Waiting>,
}

impl Shared {
    fn empty(&self) -> bool {
        self.slices.is_empty()
            && self.references.is_empty()
            && self.loans.is_empty()
            && self.results.is_empty()
            && self.forwarded.is_empty()
            && self.ends.is_empty()
            && self.arguments.is_empty()
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) enum Origin {
    Parameter(Slot),
    Literal,
    Issue(Id),
    Result(Id),
}

pub(super) type Results = std::collections::BTreeMap<Id, Vec<Id>>;

impl Origin {
    pub fn issues<'a>(&'a self, results: &'a Results) -> &'a [Id] {
        match self {
            Self::Issue(k) => std::slice::from_ref(k),
            Self::Result(call) => &results[call],
            Self::Parameter(_) | Self::Literal => &[],
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) enum Loss {
    Move(Id),
    /// First conflicting operation. A retained replacing drop when
    /// present, otherwise the write itself. Both use the same dot.
    Replace(Id),
    Close(Slot),
    Borrow(Id),
    /// Activation of a reservation at this call.
    Activation(Id),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Reference {
    pub slot: Slot,
    pub origin: Origin,
    /// The first conflicting operation per issue before this slot
    /// closes, in issue order. A single later read may cross several.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<(Id, Loss)>,
    /// Earliest in execution order. This is where the stroke changes.
    pub lost: Option<Loss>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct Forward {
    pub kind: BorrowKind,
    pub cut: usize,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Loan {
    pub owner: Slot,
    pub receipt: Id,
}

/// The cause is the final demand at `after` (a read, installation,
/// inspection or call completion) together with its specific holder.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) struct LoanEnd {
    pub issue: Id,
    pub after: Id,
    pub by: Holder,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) enum Holder {
    Named { slot: Slot, receipt: Id },
    Argument { operand: Id, call: Id },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Waiting {
    pub call: Id,
    /// Includes both the borrow of r by a formatting record and
    /// any loans required by the value in r.
    pub issues: Vec<Id>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Demand {
    pub issue: Id,
    pub by: Holder,
}
