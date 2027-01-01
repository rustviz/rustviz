//! The common vocabulary of the lesson. No compiler objects or layout
//! decisions. Slots index the function's accepted bindings. Event IDs
//! index only this path's list. Both indices start at zero.
use super::{
    written::{Place, Slot},
    Kind, Site,
};
use serde::Serialize;

pub(super) use super::answer::{Answer, Demand, Holder, Id, Loss, State, Through};

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct History {
    pub events: Vec<Event>,
    #[serde(skip_serializing_if = "Shared::empty")]
    pub shared: Shared,
    pub gaps: Vec<Gap>,
    #[serde(skip_serializing_if = "outer_only")]
    pub closes: Vec<Close>,
    /// Each slot just before destruction in its own frame.
    pub exit: Vec<State>,
}

impl Action {
    // An immutable address of a freshly reborrowed mutable pointer
    // keeps the exclusive loan, but does not grant a write.
    pub fn saved_pointer(&self, operand: Id) -> bool {
        matches!(self, Self::Call{args,views,..} if views.iter().any(|(index,v)|
            *v==View::SavedPointer && args.get(*index)==Some(&Input::From(operand))))
    }
}

impl History {
    pub fn shared_input(&self, call: Id, operand: Id) -> bool {
        self.shared.weakens(operand) || self.events[call].action.saved_pointer(operand)
    }

    /// A whole temporary originates at a named use or at the return
    /// of a call or a finished construction. Never look up the current occupant.
    pub fn supplied<'a>(&'a self, f: &'a super::written::Function, id: Id) -> Option<&'a Kind> {
        match &self.events.get(id)?.action {
            Action::Read { source, .. } => Some(&f.bindings.get(source.slot)?.ty),
            Action::Call { result, .. }
            | Action::Build { result, .. }
            | Action::Load { result, .. } => Some(result),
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

/// A view is consumed by one argument. Its address still names the
/// supplier before the standard Deref or DerefMut conversion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) enum View {
    /// The callee borrows the variable holding this pointer.
    Pointer,
    /// An address of the fresh pointer supplied by this argument.
    SavedPointer,
    PromotedText {
        site: Site,
        text: String,
        reborrow: bool,
    },
    Text,
    Slice,
    MutableSlice,
}

pub(super) type Views = std::collections::BTreeMap<usize, View>;

/// The head links to the written name (possibly an alias) or to the
/// opening parenthesis. The result type identifies the definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Shape {
    pub head: Site,
    pub constructor: Constructor,
}

/// Implementation selected by alloc for this repeat's element type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) enum Initialization {
    Clone,
    TestZero,
    Fill,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) enum Constructor {
    EmptyVector,
    List,
    /// Position zero supplies one value, position one a usize length.
    Repeat {
        element: Kind,
        initialization: Initialization,
    },
    Tuple,
    Struct,
    Variant {
        index: usize,
        name: String,
    },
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
    Text(String),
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

impl Contribution {
    // The complete expression is the literal, even when grouped.
    // Keep its operand, cut and bits in the history. An assignment
    // producing () or a block ending in a literal is a delivery.
    pub fn written_constant(&self) -> bool {
        matches!(&self.element, Element::Constant {
            value: Constant { site, value: Literal::Unit | Literal::Scalar { .. } | Literal::Text(_) },
            ..
        } if *site == self.field.expression)
    }
}

pub(super) use super::words::{BorrowKind, Borrowing as Access};

/// Each read is its own occurrence, even in pair(x, x). A receipt
/// names an Enter or Write event. An operand names a Read, Call, Build or Compute.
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
    /// Copy the whole value behind this pointer. An implicit
    /// read belongs to one built-in compound update.
    Load {
        source: Place,
        receipt: Id,
        result: Kind,
        implicit: bool,
        /// Copy and first receipt of this binding occur in one
        /// instruction. A loan required by the copy can expire
        /// only after the receipt, even when a gap can intercept
        /// a unit before the new name is visible.
        #[serde(skip_serializing_if = "Option::is_none")]
        direct: Option<Slot>,
    },
    /// Retained drop before a projected store. The receipt
    /// identifies the pointer, never the departing contents.
    DropThrough {
        target: Place,
        receipt: Id,
    },
    /// Install new contents without installing a pointer.
    Store {
        target: Place,
        receipt: Id,
        input: Input,
    },
    Borrow {
        source: Place,
        receipt: Id,
        #[serde(skip_serializing_if = "Access::direct_shared")]
        access: Access,
    },
    /// Private storage lent to a call. It is never a new named place.
    Lend {
        value: Id,
        site: Site,
        #[serde(skip_serializing_if = "Access::direct_shared")]
        access: Access,
    },
    /// Storage can end even when there is no destructor.
    EndTemporary {
        value: Id,
        end: usize,
        dropped: bool,
    },
    /// The inspection of a completed reference initializer follows
    /// any inner destructions, even without another written use.
    Inspect {
        slot: Slot,
        receipt: Id,
    },
    /// The ordinary end of storage of a mutable pointer local. A
    /// surviving descendant can still require the earlier owner.
    Retire {
        slot: Slot,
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
        /// One row per input then result, one cell per lifetime.
        /// Equal positive cells name the same instantiated parameter.
        /// Zero means an independent formal. Omit when no positions tie.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        parameters: Vec<Vec<usize>>,
        #[serde(skip_serializing_if = "Views::is_empty")]
        views: Views,
        #[serde(skip_serializing_if = "Option::is_none")]
        format: Option<super::formatting::Format>,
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
    Copy,
    /// A written &*q or a method's autoref through shared q.
    /// One address copy, with no new borrow in the BorrowSet.
    Share,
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

/// Receipts, loans and ends have independent identities. One
/// binding can receive several values with enclosed lifetimes.
/// Each issue has one end on the single path.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct Shared {
    /// Keyed by the Enter or Write supplying the reference.
    pub references: std::collections::BTreeMap<Id, Reference>,
    /// Keyed by the Borrow event, separately for each occurrence of &x.
    pub loans: std::collections::BTreeMap<Id, Loan>,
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
    /// A lifetime requirement distinct from a pointer's own origin.
    /// The key is the first event, a receipt or a saved operand.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub enclosed: std::collections::BTreeMap<Id, Held>,
    /// First obstruction to extending each occupied whole.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub blocked: std::collections::BTreeMap<Id, Barrier>,
    /// At a public reservation, earlier shared references still
    /// needed on that place. List their receipts in binding order.
    /// Two receipts can have the same origin.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub at_reservation: std::collections::BTreeMap<Id, Vec<Id>>,
    /// Dereferences, and ordinary uses whose contents no longer
    /// follow just from the slot receipt. A Store observes the old
    /// contents and starts a new version on normal completion.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub contents: std::collections::BTreeMap<Id, Contents>,
    /// Effective mutable arguments in operand order. Each grants
    /// permission to change an object, with unknown outcome.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub writable: std::collections::BTreeMap<Id, Vec<Contents>>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Held {
    pub by: Holder,
    pub last: Id,
    /// Reachable issues in issuance order, before clipping to time.
    pub issues: Vec<Id>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Barrier {
    pub issue: Id,
    pub cause: Loss,
    /// Extending to this earlier event already connects the current
    /// lifetime to a stretch which crosses the conflicting operation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridge: Option<Id>,
}

/// A local object or the referent of an incoming pointer. Its
/// latest description can be an Enter, Write, Store or opaque Call.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Contents {
    pub root: Slot,
    pub since: Id,
}

impl Shared {
    /// Ends are ordered by the last obligation, then by issue.
    pub fn ends_after(&self, event: Id) -> bool {
        self.ends.binary_search_by_key(&event, |e| e.after).is_ok()
    }

    pub fn weakens(&self, issue: Id) -> bool {
        self.forwarded
            .get(&issue)
            .and_then(|chain| chain.last())
            .is_some_and(|step| step.kind == BorrowKind::Shared)
    }

    // Public reborrows can branch but every issue has just one supplier.
    // Allocation order gives a decreasing index even after pointer moves.
    pub fn lineage(&self, head: Id) -> impl Iterator<Item = Id> + '_ {
        std::iter::successors(Some(head), |&k| self.loans[&k].parent)
    }

    pub fn kept(&self, operand: Waiting) -> impl Iterator<Item = Id> + '_ {
        std::iter::once(operand.issue)
            .chain(operand.through)
            .flat_map(|i| self.lineage(i))
    }

    fn empty(&self) -> bool {
        self.references.is_empty()
            && self.loans.is_empty()
            && self.forwarded.is_empty()
            && self.ends.is_empty()
            && self.arguments.is_empty()
            && self.enclosed.is_empty()
            && self.blocked.is_empty()
            && self.at_reservation.is_empty()
            && self.contents.is_empty()
            && self.writable.is_empty()
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) enum Origin {
    Parameter(Slot),
    Literal,
    Issue(Id),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Reference {
    pub slot: Slot,
    pub origin: Origin,
    pub lost: Option<Loss>,
    /// The obstructed issue if the conflict is on an ancestor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ancestor: Option<Id>,
}

impl Reference {
    pub fn new(slot: Slot, origin: Origin) -> Self {
        Self {
            slot,
            origin,
            lost: None,
            ancestor: None,
        }
    }

    pub fn obstruct(&mut self, issue: Id, cause: Loss) {
        self.lost = Some(cause);
        if self.origin != Origin::Issue(issue) {
            self.ancestor = Some(issue)
        }
    }

    pub fn obstacle(&self) -> Option<Id> {
        let Origin::Issue(k) = self.origin else {
            return None;
        };
        self.lost.map(|_| self.ancestor.unwrap_or(k))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct Forward {
    pub kind: BorrowKind,
    pub cut: usize,
    /// A reserved argument always outlives the call. For a local
    /// reborrow, compare the end of the private base's storage too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storage: Option<Site>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Loan {
    pub owner: Slot,
    pub receipt: Id,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
}

/// The restriction on the place ends at `after`. Normally this is
/// the last demand with its specific holder. Storage death can cut
/// the restriction short without changing when the value is last used.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) struct LoanEnd {
    pub issue: Id,
    pub after: Id,
    pub by: Holder,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Waiting {
    pub issue: Id,
    pub call: Id,
    /// Taking the address of r for an argument can also require
    /// the existing loan behind the reference in r.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub through: Option<Id>,
}
