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
    #[serde(skip_serializing_if = "Parts::empty")]
    pub parts: Parts,
}

/// One field of a particular installation. Two members backed by
/// the same Enter or Write are still distinct.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Portion {
    pub index: usize,
    pub receipt: Id,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct Parts {
    /// Just after each field move or installation, even within one row.
    pub remaining: std::collections::BTreeMap<Id, Vec<Portion>>,
    /// One ordered list per actual destruction of a named record.
    pub drops: std::collections::BTreeMap<Id, Vec<Portion>>,
    /// Children by binding number just before leaving its scope.
    pub exit: std::collections::BTreeMap<Slot, Vec<State>>,
}

impl Parts {
    fn empty(&self) -> bool {
        self.exit.is_empty() && self.remaining.is_empty() && self.drops.is_empty()
    }
}

impl History {
    /// A whole temporary originates at a named use or at the return
    /// of a call or a finished construction. Never look up the current occupant.
    pub fn supplied<'a>(&'a self, f: &'a super::written::Function, id: Id) -> Option<&'a Kind> {
        match &self.events.get(id)?.action {
            Action::Read { source, field, .. } => Some(match field {
                Some(member) => &member.ty,
                None => &f.bindings.get(source.slot)?.ty,
            }),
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

/// A subject indexes one binding's inventory. Indices are local
/// to that inventory. Even two visits to the same field definition
/// may have different indices, as in p.left.x and p.right.x.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) struct Subject {
    pub slot: Slot,
    pub field: Option<usize>,
}

impl Subject {
    pub fn root(slot: Slot) -> Self {
        Self { slot, field: None }
    }

    pub fn member(slot: Slot, index: usize) -> Self {
        Self {
            slot,
            field: Some(index),
        }
    }

    pub fn overlaps(self, other: Self, members: &[Member]) -> bool {
        self.slot == other.slot && members.meet(self.field, other.field)
    }
}

/// All exposed descendants in preorder, including ones with no written
/// occurrence or MIR move path. Path components are declaration indices.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Member {
    pub path: Vec<usize>,
    /// Tuple positions have an index but no declaration.
    pub definition: Option<u32>,
    pub name: String,
    pub visible: bool,
    pub transfer: super::words::Transfer,
}

impl Member {
    /// Charge the repeated owner, the separator and the field,
    /// allowing for two raw identifiers and the subscript.
    pub const BYTES: usize = 4096;
    pub const OVERHEAD: usize = 16;

    pub fn moves(&self) -> bool {
        self.transfer != super::words::Transfer::Copy
    }

    pub fn drops(&self) -> bool {
        self.transfer == super::words::Transfer::MoveWithDrop
    }
}

/// The root (None) is implicit. Each subtree occupies a single
/// interval. These operations express only the shape, never availability,
/// history or which portions have to be destroyed.
pub(super) trait Family {
    fn index_of(&self, path: &[usize]) -> Option<usize>;
    fn parent_of(&self, i: usize) -> Option<usize>;
    fn subtree(&self, at: Option<usize>) -> std::ops::Range<usize>;
    fn leaf(&self, i: usize) -> bool;
    fn contains_path(&self, outer: Option<usize>, inner: usize) -> bool;
    fn meet(&self, a: Option<usize>, b: Option<usize>) -> bool;
}

impl Family for [Member] {
    fn index_of(&self, path: &[usize]) -> Option<usize> {
        self.binary_search_by(|m| m.path.as_slice().cmp(path)).ok()
    }
    fn parent_of(&self, i: usize) -> Option<usize> {
        let (_, prefix) = self[i].path.split_last()?;
        self.index_of(prefix)
    }
    fn subtree(&self, at: Option<usize>) -> std::ops::Range<usize> {
        let Some(i) = at else { return 0..self.len() };
        let n = self[i..].partition_point(|m| m.path.starts_with(&self[i].path));
        i..i + n
    }
    fn leaf(&self, i: usize) -> bool {
        self.get(i + 1)
            .is_none_or(|m| m.path.len() <= self[i].path.len())
    }
    fn contains_path(&self, outer: Option<usize>, inner: usize) -> bool {
        outer.is_none_or(|a| self[inner].path.starts_with(&self[a].path))
    }
    fn meet(&self, a: Option<usize>, b: Option<usize>) -> bool {
        match (a, b) {
            // A final format address of a packed field has no family.
            (Some(i), Some(j)) if self.is_empty() => i == j,
            (Some(i), Some(j)) => self.contains_path(Some(i.min(j)), i.max(j)),
            _ => true,
        }
    }
}

/// A projection out of one particular struct. The two occurrences
/// in `p.x, p.x` share a field definition but have distinct tokens.
/// Keep the spelling from this use, including a possible `r#`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Selection {
    /// The actual field projections. The index below selects this
    /// path in the inventory of the base, never another binding.
    pub path: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prefix: Vec<Site>,
    /// Tuple positions have an index but no declaration.
    pub definition: Option<u32>,
    pub index: usize,
    pub token: Site,
    pub spelling: String,
    pub ty: Kind,
}

impl Action {
    /// A field change always leaves the owner in place. The result
    /// lists in Parts are indexed by precisely these events.
    pub fn field_change(&self) -> Option<(Place, &Selection)> {
        match self {
            Self::Read {
                source,
                field: Some(f),
                mode: Mode::Move,
                ..
            }
            | Self::WriteField {
                target: source,
                field: f,
                ..
            } => Some((*source, f)),
            _ => None,
        }
    }

    pub fn destination_field(&self) -> Option<&Selection> {
        match self {
            Self::WriteField { field, .. }
            | Self::Store {
                field: Some(field), ..
            } => Some(field),
            _ => None,
        }
    }

    /// For a heading or a source link, either side can supply the
    /// first occurrence. An implicit read shares the write's tokens.
    pub fn occurrence(&self) -> Option<(Place, &Selection)> {
        match self {
            Self::WriteField { target, field, .. }
            | Self::Store {
                target,
                field: Some(field),
                ..
            } => Some((*target, field)),
            _ => self.selection(),
        }
    }

    /// A field used as an operand, including the read of an update.
    pub fn selection(&self) -> Option<(Place, &Selection)> {
        match self {
            Self::Read {
                source,
                field: Some(f),
                ..
            }
            | Self::Load {
                source,
                field: Some(f),
                ..
            }
            | Self::Borrow {
                source,
                field: Some(f),
                ..
            } => Some((*source, f)),
            _ => None,
        }
    }
}

impl Place {
    pub fn subject(self, field: Option<&Selection>) -> Subject {
        Subject {
            slot: self.slot,
            field: field.map(|s| s.index),
        }
    }
}

impl Selection {
    pub fn tokens(&self) -> impl Iterator<Item = Site> + '_ {
        self.prefix.iter().copied().chain([self.token])
    }

    /// Combined source bytes of the identifiers and dots.
    /// As with a type name, never expand an unbounded name at
    /// every break where it can explain a loss.
    pub const MAX_BYTES: usize = 512;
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
        #[serde(skip_serializing_if = "Option::is_none")]
        field: Option<Selection>,
        receipt: Id,
        mode: Mode,
    },
    /// Copy a value reached through this pointer. An implicit
    /// read belongs to one built-in compound update.
    Load {
        source: Place,
        #[serde(skip_serializing_if = "Option::is_none")]
        field: Option<Selection>,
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
        #[serde(skip_serializing_if = "Option::is_none")]
        field: Option<Selection>,
        receipt: Id,
    },
    /// Install new contents without installing a pointer.
    Store {
        target: Place,
        #[serde(skip_serializing_if = "Option::is_none")]
        field: Option<Selection>,
        receipt: Id,
        input: Input,
    },
    Borrow {
        source: Place,
        #[serde(skip_serializing_if = "Option::is_none")]
        field: Option<Selection>,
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
    /// Fill just this position in a still installed record. The
    /// receipt has no authority over the owner or any sibling.
    WriteField {
        target: Place,
        field: Selection,
        input: Input,
    },
    /// A discarded whole whose temporary goes dead without drop glue.
    /// Its producer still has exactly one consumer.
    Unused {
        value: Id,
    },
    Drop {
        /// A named occupant has an Enter, Write or WriteField receipt.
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

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) enum Cause {
    Replace(Slot),
    Field { slot: Slot, index: usize },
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

/// Receipts, loans and ends have independent identities. The current
/// language proves one receipt per reference binding and one end per
/// issue on its single path. Those are checks on the records.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct Shared {
    /// Keyed by the Enter or Write supplying the reference.
    pub references: std::collections::BTreeMap<Id, Reference>,
    /// The loan of a shared pointer can stay the same even as a
    /// selection changes what a copy of its address points at.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub targets: std::collections::BTreeMap<Id, Object>,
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

/// Absolute identity for contents. Each component is a declaration
/// index in the type reached by its prefix. The indices can come
/// from different expressions and survive a change of pointer name.
/// A root is local storage or the referent of an incoming pointer.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) struct Object {
    pub root: Slot,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<usize>,
}
impl Object {
    pub fn root(root: Slot) -> Self {
        Self { root, path: vec![] }
    }

    pub fn select(mut self, field: Option<&Selection>) -> Self {
        if let Some(f) = field {
            self.path.extend_from_slice(&f.path);
        }
        self
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        self.root == other.root
            && (self.path.starts_with(&other.path) || other.path.starts_with(&self.path))
    }
}

/// Latest description of that object, at an Enter, Write,
/// WriteField, Store or opaque Call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Contents {
    #[serde(flatten)]
    pub object: Object,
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
            && self.targets.is_empty()
            && self.loans.is_empty()
            && self.forwarded.is_empty()
            && self.ends.is_empty()
            && self.arguments.is_empty()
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<usize>,
    pub receipt: Id,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
}

impl Loan {
    pub fn place(&self) -> Subject {
        Subject {
            slot: self.owner,
            field: self.field,
        }
    }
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
    /// Taking the address of r for formatting can also require
    /// the existing loan behind the reference in r.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub through: Option<Id>,
}
