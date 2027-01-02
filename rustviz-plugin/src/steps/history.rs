//! The common vocabulary of the lesson. No compiler objects or layout
//! decisions. The first slots name the function's bindings, including
//! the private slots of borrowed subjects. A direct borrow may also
//! name a temporary column numbered after all bindings in order of
//! destruction. Event IDs index only this
//! path's list. Both indices start at zero.
use super::{
    written::{Place, Slot},
    Kind, Site,
};
use serde::Serialize;
use std::collections::BTreeSet;

pub(super) use super::answer::{
    Answer, Demand, Holder, Id, Interference, Loss, Requirement, State, Through,
};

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
    /// A retained private test at destruction, indexed by the
    /// departing installation. It need not pay anything at all.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub ladders: std::collections::BTreeMap<Id, Ladder>,
    /// Children by binding number just before leaving its scope.
    pub exit: std::collections::BTreeMap<Slot, Vec<State>>,
}

impl Parts {
    fn empty(&self) -> bool {
        self.exit.is_empty()
            && self.remaining.is_empty()
            && self.drops.is_empty()
            && self.ladders.is_empty()
    }
}

/// The tag of a still installed value can have several possible
/// answers even on one written way. A whole Drop on the shared
/// fallback is significant even for an empty variant.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct Ladder(pub std::collections::BTreeMap<usize, Payment>);

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) enum Payment {
    Whole,
    /// Glue leaves in declaration order in this installation.
    Fields(Vec<usize>),
}

impl Payment {
    pub fn retained(&self) -> bool {
        !matches!(self, Self::Fields(fields) if fields.is_empty())
    }
}

/// The subject is the actual tested operand. The extent includes the
/// whole expression. Each alternative is identified even when empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Fork {
    pub extent: Site,
    /// Last row of the choice itself. An assignment from its
    /// result can wait for enclosing parentheses after this row.
    pub join: usize,
    pub test: Site,
    pub arms: Vec<Arm>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Arm {
    pub label: Label,
    /// Only disjunctions. Within an arm the selector is a
    /// unique key, even for two overlapping useful ranges.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Selector>,
    pub body: Option<Site>,
}

impl Arm {
    pub fn selectors(&self) -> impl Iterator<Item = Selector> + '_ {
        let single = match self.label {
            Label::Case { selector, .. } | Label::Let { selector, .. }
                if selector != Selector::Or =>
            {
                Some(selector)
            }
            Label::Skip | Label::Else => Some(Selector::Rest),
            _ => None,
        };
        single.into_iter().chain(self.options.iter().copied())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Label {
    Then,
    Let { pattern: Site, selector: Selector },
    Else,
    Skip,
    Case { pattern: Site, selector: Selector },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub(super) enum Selector {
    Bits(#[serde(serialize_with = "exact")] u128),
    Range {
        low: Option<Limit>,
        high: Option<Limit>,
        inclusive: bool,
    },
    Variant(usize),
    Rest,
    /// The selectors of this pattern are in `Arm::options`.
    Or,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub(super) struct Limit(#[serde(serialize_with = "exact")] pub u128);

// One read of the common subject. A key group dispatches on
// all the indicated literals together. A bound belongs to one
// written pattern. Numeric operands are in the arm selectors.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(super) enum Probe {
    /// One dispatch on a key or tag with shared targets.
    Table,
    Keys(Vec<usize>),
    Low(usize),
    High(usize),
}

#[derive(Debug, Eq, PartialEq, Serialize)]
pub(super) struct Trial {
    pub choice: super::paths::Choice,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member: Option<usize>,
    pub tests: Vec<Probe>,
}

impl Trial {
    pub fn comparisons(&self) -> bool {
        self.tests.as_slice() != [Probe::Table]
    }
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trial: Option<Trial>,
    pub arm: usize,
    pub input: Input,
    pub start: usize,
    pub end: usize,
}

impl Turn {
    /// For one particular arrival. The other keys leading to
    /// this body can have different private destruction ladders.
    pub fn selector(&self) -> Option<Selector> {
        let arm = self.fork.arms.get(self.arm)?;
        arm.selectors()
            .nth(self.trial.as_ref().and_then(|v| v.member).unwrap_or(0))
    }
}

/// A refusal names two written actions, or just the issue if
/// the edit itself conflicts. Event indices vary across visits.
/// Keep the kind too, since two operations can share a token.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Example {
    pub issue: usize,
    conflict: Option<(std::mem::Discriminant<Loss>, usize)>,
}

impl History {
    pub fn example(&self, x: &Interference) -> Option<Example> {
        use Action::*;
        let Borrow { source, .. } = self.events[x.issue].action else {
            return None;
        };
        let issue = source.occurrence().start;
        let conflict = if let Some((cause, _)) = x.conflict {
            let at = match cause {
                Loss::Close(s) => s,
                Loss::Replace(k) | Loss::Update(k) => {
                    // A replacing drop belongs to the next installation.
                    self.events[k..].iter().find_map(|e| match e.action {
                        Write { target, .. } | Store { target, .. } => Some(target.token.start),
                        _ => None,
                    })?
                }
                Loss::Activation(k) => {
                    let Call { path, .. } = self.events[k].action else {
                        return None;
                    };
                    path.start
                }
                Loss::Read(k)
                | Loss::Move(k)
                | Loss::SharedBorrow(k)
                | Loss::Borrow(k)
                | Loss::Reservation(k) => match self.events[k].action {
                    Read { source, .. } | Load { source, .. } | Borrow { source, .. } => {
                        source.occurrence().start
                    }
                    _ => return None,
                },
            };
            Some((std::mem::discriminant(&cause), at))
        } else {
            None
        };
        Some(Example { issue, conflict })
    }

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
            | Action::Load { result, .. }
            | Action::Save { result, .. } => Some(result),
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
    /// A pattern frame ends after the last operation of its body.
    #[serde(skip)]
    pub arm: bool,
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
    /// Innermost expression supplying a binding, temporary or the caller
    /// through a choice. Two literals on one row still have distinct sites.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arm_value: Option<Site>,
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
    /// A downcast is a proof of a case. It never transfers a value
    /// in its own right. Its children are the fields of that case.
    pub transfer: Option<super::words::Transfer>,
}

impl Member {
    /// Charge the repeated owner, the separator and the field,
    /// allowing for two raw identifiers and the subscript.
    pub const BYTES: usize = 4096;
    pub const OVERHEAD: usize = 16;

    pub fn moves(&self) -> bool {
        self.transfer
            .is_some_and(|t| t != super::words::Transfer::Copy)
    }

    pub fn drops(&self) -> bool {
        use super::words::Transfer;
        matches!(
            self.transfer,
            Some(Transfer::MoveWithDrop | Transfer::Destructor)
        )
    }

    pub fn destructor(&self) -> bool {
        self.transfer == Some(super::words::Transfer::Destructor)
    }
}

/// The root (None) is implicit. Each subtree occupies a single
/// interval. These are properties of the declared type, independent
/// of the operations and the availability of any particular field.
pub(super) trait Family {
    /// A variant field is accessible by pattern but has no
    /// corresponding dot expression for an edit outside it.
    fn sum(&self) -> bool;
    fn index_of(&self, path: &[usize]) -> Option<usize>;
    fn parent_of(&self, i: usize) -> Option<usize>;
    fn subtree(&self, at: Option<usize>) -> std::ops::Range<usize>;
    fn leaf(&self, i: usize) -> bool;
    /// Closest strict ancestor among the fields with its own Drop.
    /// The binding itself is outside this tree.
    fn enclosing_destructor(&self, i: usize) -> Option<usize>;
    /// A unit of destruction within a given subtree, before
    /// looking at availability. A destructor covers all children.
    fn unit(&self, root: Option<usize>, i: usize) -> bool;
    fn contains_path(&self, outer: Option<usize>, inner: usize) -> bool;
    fn meet(&self, a: Option<usize>, b: Option<usize>) -> bool;
}

impl Family for [Member] {
    fn sum(&self) -> bool {
        self.first().is_some_and(|m| m.transfer.is_none())
    }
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
    fn enclosing_destructor(&self, i: usize) -> Option<usize> {
        let mut parent = self.parent_of(i);
        while let Some(p) = parent {
            if self[p].destructor() {
                return Some(p);
            }
            parent = self.parent_of(p);
        }
        None
    }
    fn unit(&self, root: Option<usize>, i: usize) -> bool {
        self[i].drops()
            && (self.leaf(i) || self[i].destructor())
            && self.contains_path(root, i)
            && self
                .enclosing_destructor(i)
                .is_none_or(|p| !self.contains_path(root, p))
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

    /// Distinguish the implicit operations on one pattern subject.
    pub fn receiver(&self) -> Option<Site> {
        match self {
            Self::Read { source, .. } | Self::Borrow { source, .. } | Self::Load { source, .. } => {
                source.receiver
            }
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

/// Each range becomes one aggregate operand of Index::index. A lone
/// usize can be either endpoint, or a position in a vector instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum SliceRange {
    Full,
    To,
    From,
    Between,
}

/// A numbered input required by the output lifetime. Two positions
/// can constrain one result even when both operands copy the same value.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct RequiredInput {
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
/// Operands can also name a saved input, a build or a calculation.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "op")]
pub(super) enum Action {
    Enter {
        slot: Slot,
    },
    Empty {
        slot: Slot,
    },
    /// This place is named, even when it has no value. Its
    /// present receipt, if any, is not required for initialization.
    /// For a reference the occurrence still counts for liveness.
    Mention {
        source: Place,
        pattern: Site,
        receipt: Option<Id>,
        /// A moved pointer is absent, but mentioning its place
        /// still needs the lifetime of the old installation.
        #[serde(skip_serializing_if = "Option::is_none")]
        former: Option<Id>,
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
        // The grouped base in *(p) can close beyond the name.
        // For an implicit read retain the target token itself.
        #[serde(skip)]
        base_end: usize,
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
        // The right operand can finish several rows after its value
        // first appears in the drawing. Compare it in both readings.
        #[serde(skip)]
        rhs: Site,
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
        #[serde(skip_serializing_if = "Vec::is_empty")]
        requires: Vec<RequiredInput>,
        /// Independent evidence of origin, unavailable from the
        /// lifetime relation alone. The input binding of String::as_str
        /// can own a String or hold a shared reference to one.
        #[serde(skip_serializing_if = "Option::is_none")]
        slice_of: Option<Slot>,
        #[serde(skip_serializing_if = "Option::is_none")]
        range: Option<SliceRange>,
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
    /// The destination of a choice supplying an assignment or argument.
    /// Its value is ready before the arm closes. Its consumer must wait.
    Save {
        choice: Site,
        input: Input,
        result: Kind,
    },
    /// For an Index call followed by a scalar initialization, the
    /// input is the reference and the write copies its pointee.
    Write {
        target: Place,
        #[serde(skip)]
        rhs: Site,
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

/// The discriminant of a checked instruction. When visit-local
/// numbers cannot be printed, keep this part of the identity too.
/// The spelling agrees with the history's `op` field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
pub(super) enum Op {
    Enter,
    Empty,
    Mention,
    Read,
    Load,
    DropThrough,
    Store,
    Borrow,
    Inspect,
    Retire,
    Compute,
    Complete,
    Call,
    Build,
    Save,
    Write,
    WriteField,
    Unused,
    Drop,
    Return,
}

impl Action {
    pub fn op(&self) -> Op {
        match self {
            Self::Enter { .. } => Op::Enter,
            Self::Empty { .. } => Op::Empty,
            Self::Mention { .. } => Op::Mention,
            Self::Read { .. } => Op::Read,
            Self::Load { .. } => Op::Load,
            Self::DropThrough { .. } => Op::DropThrough,
            Self::Store { .. } => Op::Store,
            Self::Borrow { .. } => Op::Borrow,
            Self::Inspect { .. } => Op::Inspect,
            Self::Retire { .. } => Op::Retire,
            Self::Compute { .. } => Op::Compute,
            Self::Complete { .. } => Op::Complete,
            Self::Call { .. } => Op::Call,
            Self::Build { .. } => Op::Build,
            Self::Save { .. } => Op::Save,
            Self::Write { .. } => Op::Write,
            Self::WriteField { .. } => Op::WriteField,
            Self::Unused { .. } => Op::Unused,
            Self::Drop { .. } => Op::Drop,
            Self::Return { .. } => Op::Return,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) enum Mode {
    /// The implicit copy after the right operand of a compound store.
    Update,
    /// Testing a variant reads the tag even for a non-Copy enum.
    Discriminant,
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

impl Input {
    /// The selection records where the argument was supplied.
    /// A loan still belongs to the underlying access. Saving
    /// the argument gives nobody a new loan or a new binding.
    pub fn address<'a>(&'a self, events: &'a [Event]) -> &'a Self {
        if let Self::From(k) = *self {
            if let Some(Action::Save { result, input, .. }) = events.get(k).map(|e| &e.action) {
                if result.is_reference() {
                    return input;
                }
            }
        }
        self
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) enum Cause {
    Replace(Slot),
    Field {
        slot: Slot,
        index: usize,
    },
    Exit(Slot),
    Discard,
    /// Drop the enum held for this turn's discriminant test.
    Test {
        turn: usize,
        completed: Site,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Gap {
    pub first: usize,
    pub last: usize,
    /// Inline edits are at this byte after a complete item on row
    /// `first == last`. Otherwise insert at the start of any listed row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline: Option<usize>,
    /// Number of events already performed at this insertion point.
    pub cut: usize,
    /// Parallel to slots. Omit the identity map in the trace.
    #[serde(skip_serializing_if = "prefix")]
    pub active: Vec<Slot>,
    /// A reborrow may also restrict the dereference of a private
    /// subject. Account for every keeper even though an edit
    /// cannot name this slot and so has no answer for it.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub subjects: std::collections::BTreeMap<Slot, Vec<Demand>>,
    /// One answer per slot in scope, in binding order.
    pub slots: Vec<Answer>,
}

// A line can have several inline edits as well as a line start.
// The cut in the event sequence is local to a single visit.
pub(super) type Position = (usize, Option<usize>);

impl Gap {
    /// A question has a declaration and optionally a selected member.
    /// Columns and event numbers are not indices in this table.
    pub fn answer(&self, p: Subject) -> Option<&Answer> {
        let root = self.slots.get(self.active.binary_search(&p.slot).ok()?)?;
        match p.field {
            None => Some(root),
            Some(i) => root.fields.get(i),
        }
    }

    pub fn key(&self) -> Position {
        (self.first, self.inline)
    }

    pub fn byte(&self, lines: &[usize]) -> usize {
        self.inline.unwrap_or(lines[self.first - 1])
    }
}

fn prefix(slots: &[Slot]) -> bool {
    slots.iter().copied().eq(0..slots.len())
}

/// Public issues crossing a pointer's storage boundary. A value
/// pending installation has no name yet and can leave a list empty.
pub(super) type AcrossStorage = std::collections::BTreeMap<Id, Vec<Holder>>;

/// Each installation starts a new receipt.
/// Each loan either reaches the caller through the return value
/// or has exactly one local end on the walk that issues it.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct Shared {
    /// Mutable pointers whose lifetime must reach the caller.
    /// A fresh local is insufficient for a replacement here.
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub caller_bound: std::collections::BTreeSet<Slot>,
    /// Supplier events whose &String operand is used as a slice.
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub slices: std::collections::BTreeSet<Id>,
    /// Keyed by the Enter or Write supplying the reference.
    pub references: std::collections::BTreeMap<Id, Reference>,
    /// The loan of a shared pointer can stay the same even as a
    /// selection changes what a copy of its address points at.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub targets: std::collections::BTreeMap<Id, Object>,
    /// Keyed by the Borrow event, separately for each occurrence of &x.
    pub loans: std::collections::BTreeMap<Id, Loan>,
    /// The final reborrow of a mutable parameter. No local release
    /// is owed or permitted for a loan still live at Return.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub returned: Option<Id>,
    /// Deduplicate by issue only here. Each call keeps the immediate
    /// edges, so following one route never requires unfolding a tree.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub results: Results,
    /// For each result, the read and borrow occurrences obtained by
    /// following required argument positions through unnamed results.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub contributing: std::collections::BTreeMap<Id, BTreeSet<Id>>,
    /// Reborrows through private temporaries in derivation order.
    /// Keyed by the public operand they forward.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub forwarded: std::collections::BTreeMap<Id, Vec<Forward>>,
    /// In delivery order, with simultaneous ends in issue order.
    /// The index is the identity used on the page.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ends: Vec<LoanEnd>,
    /// For a named receipt holding a local loan, the last dispatch
    /// with a possible later use of that receipt. Used independently
    /// of the lifetime of any one base in its path.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub carried: std::collections::BTreeMap<Id, usize>,
    /// Each pending operand can keep a local loan through to a call.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub arguments: std::collections::BTreeMap<Id, Waiting>,
    /// Every earlier demand still needed at this reservation,
    /// including a requirement carried just by a lifetime.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub at_reservation: std::collections::BTreeMap<Id, Vec<Demand>>,
    /// At each local retirement, reborrows paid here and the original
    /// loan of the object if still required. One list per issue.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub at_retirement: std::collections::BTreeMap<Id, AcrossStorage>,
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

/// Local storage or the object reached through an incoming pointer
/// starts at its slot. For a returned pointer, distinguish two calls
/// even when their first receiving slot is the same. The signature
/// says which grants to keep. It never identifies the returned place.
/// Append a path of field indices relative to that starting type.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) struct Object {
    pub root: Slot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call: Option<Id>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<usize>,
}

impl Object {
    pub fn root(root: Slot) -> Self {
        Self {
            root,
            call: None,
            path: vec![],
        }
    }

    pub fn result(call: Id, first: Slot) -> Self {
        Self {
            call: Some(call),
            ..Self::root(first)
        }
    }

    pub fn base(&self) -> (Slot, Option<Id>) {
        (self.root, self.call)
    }

    pub fn select(mut self, field: Option<&Selection>) -> Self {
        if let Some(f) = field {
            self.path.extend_from_slice(&f.path);
        }
        self
    }

    /// Comparability of paths in one history of contents. Distinct
    /// results can of course denote the same external storage.
    pub fn overlaps(&self, other: &Self) -> bool {
        self.base() == other.base()
            && (self.path.starts_with(&other.path) || other.path.starts_with(&self.path))
    }
}

/// Most recent covering installation, change of a part or
/// possible change through a mutable argument.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Contents {
    #[serde(flatten)]
    pub object: Object,
    pub since: Id,
}

impl Shared {
    pub fn weakens(&self, issue: Id) -> bool {
        self.forwarded
            .get(&issue)
            .and_then(|chain| chain.last())
            .is_some_and(|step| step.kind == BorrowKind::Shared)
    }

    // The next receipt can be a call with several fresh inputs.
    // Follow later issues first, as in the reverse instruction walk.
    // Every step goes to an earlier event, even across pointer moves.
    pub fn lineage(&self, head: Id) -> impl Iterator<Item = Id> + '_ {
        let mut pending = vec![head];
        std::iter::from_fn(move || {
            let k = pending.pop()?;
            pending.extend(&self.loans[&k].parents);
            Some(k)
        })
    }

    pub fn roots(&self, head: Id) -> impl Iterator<Item = Id> + '_ {
        self.lineage(head)
            .filter(|k| self.loans[k].parents.is_empty())
    }

    /// A literal has no slot of its own. Several fields can still
    /// share this base, so use the full address for contents.
    pub fn referent(&self, receipt: Id) -> Option<Slot> {
        self.targets.get(&receipt).map(|p| p.root)
    }

    /// Issues needed by this particular incoming value. This is a
    /// set, independent of the number of operands which require it.
    pub fn obligations(&self, origin: Origin) -> BTreeSet<Id> {
        self.required(&origin).collect()
    }

    /// A read of a parameter contributes even with no local issue.
    /// A call with no contributing position has an explicit empty set.
    pub fn contributors(&self, operand: Id) -> BTreeSet<Id> {
        self.contributing
            .get(&operand)
            .cloned()
            .unwrap_or_else(|| BTreeSet::from([operand]))
    }

    // A call can require several heads. Each of them can in turn
    // depend on loans of earlier places. Neither link chooses a referent.
    pub fn kept<'a>(&'a self, operand: &'a Waiting) -> impl Iterator<Item = Id> + 'a {
        operand.issues.iter().flat_map(|&i| self.lineage(i))
    }

    pub fn required<'a>(&'a self, origin: &'a Origin) -> impl Iterator<Item = Id> + 'a {
        origin
            .issues(&self.results)
            .iter()
            .flat_map(|&i| self.lineage(i))
    }

    fn empty(&self) -> bool {
        self.caller_bound.is_empty()
            && self.slices.is_empty()
            && self.references.is_empty()
            && self.targets.is_empty()
            && self.loans.is_empty()
            && self.returned.is_none()
            && self.results.is_empty()
            && self.contributing.is_empty()
            && self.forwarded.is_empty()
            && self.ends.is_empty()
            && self.carried.is_empty()
            && self.arguments.is_empty()
            && self.at_reservation.is_empty()
            && self.at_retirement.is_empty()
            && self.contents.is_empty()
            && self.writable.is_empty()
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
    /// The obstructed issue if the conflict is on an ancestor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ancestor: Option<Id>,
}

impl Reference {
    pub fn new(slot: Slot, origin: Origin) -> Self {
        Self {
            slot,
            origin,
            conflicts: vec![],
            lost: None,
            ancestor: None,
        }
    }

    pub fn obstruct(&mut self, issue: Id, cause: Loss) {
        self.lost = Some(cause);
        if matches!(self.origin, Origin::Issue(head) if head != issue) {
            self.ancestor = Some(issue)
        }
    }

    pub fn obstacle(&self) -> Option<Id> {
        let loss = self.lost?;
        match self.origin {
            Origin::Issue(k) => Some(self.ancestor.unwrap_or(k)),
            Origin::Result(_) => self
                .conflicts
                .iter()
                .find(|(_, c)| *c == loss)
                .map(|&(k, _)| k),
            Origin::Literal | Origin::Parameter(_) => None,
        }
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
    /// Loans required by the pointer being reborrowed, in issue order.
    #[serde(flatten, serialize_with = "loan_parents")]
    pub parents: Vec<Id>,
}

// Keep the checked history of a single reborrow readable by
// earlier readers. Only a call can supply several parents.
fn loan_parents<S: serde::Serializer>(ids: &[Id], serializer: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeMap;
    let mut map = serializer.serialize_map(None)?;
    match ids {
        [] => {}
        [id] => map.serialize_entry("parent", id)?,
        _ => map.serialize_entry("parents", ids)?,
    }
    map.end()
}

impl Loan {
    pub fn place(&self) -> Subject {
        Subject {
            slot: self.owner,
            field: self.field,
        }
    }
}

/// Exactly one end per issue *on this word*. A use on an unchosen
/// continuation can keep a loan alive through dispatch. On that word
/// there need not be any operation at the end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct LoanEnd {
    pub issue: Id,
    #[serde(flatten)]
    pub point: End,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub(super) enum End {
    Use(LastUse),
    Entry {
        turn: usize,
        departed: Vec<Departed>,
    },
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) struct LastUse {
    pub after: Id,
    pub by: Holder,
}

/// Every still-needed incoming carrier and the written uses that
/// were reachable before selection but are absent on entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Departed {
    pub slot: Slot,
    pub receipt: Option<Id>,
    pub uses: Vec<Site>,
}

impl LoanEnd {
    pub fn used(issue: Id, after: Id, by: Holder) -> Self {
        Self {
            issue,
            point: End::Use(LastUse { after, by }),
        }
    }

    pub fn last(&self) -> Option<LastUse> {
        match self.point {
            End::Use(u) => Some(u),
            End::Entry { .. } => None,
        }
    }

    #[cfg(test)]
    pub fn last_mut(&mut self) -> &mut LastUse {
        let End::Use(u) = &mut self.point else {
            panic!("expected a final use")
        };
        u
    }

    /// An entrance with cut k precedes event k, even when the leg
    /// has no event and its join is at the same cut.
    pub fn at(&self, turns: &[Turn]) -> (Id, usize) {
        match self.point {
            End::Use(u) => (u.after, usize::MAX),
            End::Entry { turn, .. } => (turns[turn].start, turns[turn].fork.test.end),
        }
    }

    /// What the line links to. The object can be needed beyond
    /// the point where a restriction on a pointer to it ceases.
    pub fn demand(&self, turns: &[Turn]) -> (Id, usize) {
        match self.requirement() {
            Requirement::Use(id) => (id, usize::MAX),
            Requirement::Entrance { turn } => (turns[turn].start, turns[turn].fork.test.end),
        }
    }

    pub fn requirement(&self) -> Requirement {
        match self.point {
            End::Use(LastUse {
                by: Holder::Storage { last, .. } | Holder::Replaced { last, .. },
                ..
            }) => last,
            End::Use(LastUse { after, .. }) => Requirement::Use(after),
            End::Entry { turn, .. } => Requirement::Entrance { turn },
        }
    }

    pub fn row(&self, h: &History) -> usize {
        match self.point {
            End::Use(u) => h.events[u.after].row,
            End::Entry { turn, .. } => {
                let t = &h.turns[turn];
                t.fork.arms[t.arm]
                    .body
                    .map_or(t.fork.test.last, |b| b.first)
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Waiting {
    pub call: Id,
    /// Includes both the borrow of r by a formatting record and
    /// any loans required by the value in r.
    pub issues: Vec<Id>,
}
