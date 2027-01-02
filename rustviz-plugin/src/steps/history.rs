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
}

impl Action {
    /// Read the reference through its private address. Its outer
    /// lifetime can end here, before evaluation of the next input.
    pub fn reference_element(&self) -> Option<Id> {
        match self {
            Self::Compute {
                operator: Operator::CopyElement,
                result: Kind::Shared(_),
                ..
            } => self.installation_or_copy(),
            _ => None,
        }
    }

    /// The two ways an assignment can consume a returned address.
    pub fn installation_or_copy(&self) -> Option<Id> {
        match self {
            Self::Write {
                input: Input::From(k),
                ..
            } => Some(*k),
            Self::Compute {
                operator: Operator::CopyElement,
                args,
                ..
            } => match args[..] {
                [Input::From(k)] => Some(k),
                _ => None,
            },
            _ => None,
        }
    }

    // An immutable address of a freshly reborrowed mutable pointer
    // keeps the exclusive loan, but does not grant a write.
    pub fn saved_pointer(&self, operand: Id) -> bool {
        matches!(self, Self::Call{args,views,..} if views.iter().any(|(index,v)|
            *v==View::SavedPointer && args.get(*index)==Some(&Input::From(operand))))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Arm {
    pub label: Label,
    pub body: Option<Site>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Label {
    Right(Logical),
    Then,
    Let { pattern: Site, selector: Selector },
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
    /// A previous edge already selected this arm. No new switch.
    #[serde(skip)]
    pub determined: bool,
    pub fork: Fork,
    pub arm: usize,
    pub input: Input,
    pub start: usize,
    pub end: usize,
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
    /// The arrow shows the value being passed on. A reborrow
    /// delivered as &T can be copied even when the call gave &mut T.
    pub fn moves(&self, id: Id, ty: &Kind) -> bool {
        ty.moves() && !self.shared.weakens(id)
    }

    /// The call starts while the argument still requires the same
    /// receipt. A loan ending at this call has its ordinary end mark.
    pub fn activation(&self, issue: Id) -> Option<Id> {
        let Action::Borrow { access, .. } = self.events[issue].action else {
            return None;
        };
        if access.kind != BorrowKind::Reserved {
            return None;
        }
        let call = self.shared.arguments[&issue].call;
        (self.shared.returned.contains(&issue)
            || self
                .shared
                .ends
                .iter()
                .any(|l| l.issue == issue && l.at(&self.turns).0 > call))
        .then_some(call - 1)
    }

    pub fn shared_input(&self, call: Id, operand: Id) -> bool {
        self.shared.weakens(operand) || self.events[call].action.saved_pointer(operand)
    }

    pub fn example(&self, x: &Interference) -> Option<Example> {
        use Action::*;
        let Borrow { source, .. } = self.events[x.issue].action else {
            return None;
        };
        let issue = source.token.start;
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
                        source.token.start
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
            Action::Read {
                mode: Mode::Field(_),
                ..
            } => Some(&f.result),
            Action::Read { source, .. } => Some(&f.bindings.get(source.slot)?.ty),
            Action::Call { result, .. }
            | Action::Build { result, .. }
            | Action::Load { result, .. }
            | Action::Save { result, .. } => Some(result),
            _ => None,
        }
    }

    /// Resolve a loan on this visit. A temporary's slot is a private
    /// key until the column of its producing expression is known.
    pub fn issue(&self, k: Id) -> Option<(Place, Access)> {
        self.shared
            .loans
            .get(&k)?
            .place(&self.events.get(k)?.action)
    }

    /// The loan of a freshly computed scalar is checked like any other
    /// temporary, but there is no named owner or destructor to draw.
    pub fn private_temporary(&self, value: Id) -> bool {
        matches!(&self.events[value].action, Action::Call { result, .. } | Action::Compute { result, .. }
              if matches!(result,Kind::Value(_)) && !result.marked_result())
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
    /// Innermost expression supplying a binding, temporary or the caller
    /// through a choice. Two literals on one row still have distinct sites.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arm_value: Option<Site>,
    #[serde(flatten)]
    pub action: Action,
}

pub(super) use super::words::Logical;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Operator {
    /// One constant at a checked static address, used by a print or comparison.
    Literal,
    /// Read the entire element through the private address returned by Index.
    CopyElement,
    Logical(Logical),
    /// Both sides of this occurrence are necessary for normal completion.
    Both(Logical, Site),
    /// Successful evaluation of the single written Boolean argument.
    Assert,
    Not,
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
    PromotedAddress {
        site: Site,
        reborrow: bool,
    },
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
    Address(Kind),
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
    /// One or more occurrences of the output parameter within
    /// this input. No outer address of the input is passed on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stored: bool,
}

impl RequiredInput {
    pub fn direct(inputs: &[Self]) -> impl DoubleEndedIterator<Item = &Self> {
        inputs.iter().filter(|r| !r.stored)
    }

    /// Each input has just one range to cite. Its type may have
    /// several matching lifetime positions. Keep those in the rows.
    pub fn all(
        direct: &[usize],
        parameters: &[Vec<usize>],
        site: impl Fn(usize) -> Option<Site>,
    ) -> Option<Vec<Self>> {
        let mut positions: BTreeSet<_> = direct.iter().copied().collect();
        if let Some((output, inputs)) = parameters.split_last() {
            if let Some(&p) = output.first().filter(|&&p| p != 0) {
                positions.extend(
                    inputs
                        .iter()
                        .enumerate()
                        .filter_map(|(n, row)| row.contains(&p).then_some(n)),
                );
            }
        }
        positions
            .into_iter()
            .map(|position| {
                Some(Self {
                    position,
                    site: site(position)?,
                    stored: !direct.contains(&position),
                })
            })
            .collect()
    }
}

impl Contribution {
    // The complete expression is the literal, even when grouped.
    // Keep its operand, cut and bits in the history. An assignment
    // producing () or a block ending in a literal is a delivery.
    pub fn written_constant(&self) -> bool {
        matches!(&self.element, Element::Constant {
            value: Constant { site, value: Literal::Unit | Literal::Scalar { .. } | Literal::Text(_) | Literal::Address(_) },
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
        receipt: Id,
        mode: Mode,
    },
    /// Copy the whole value behind this pointer. An implicit
    /// read belongs to one built-in compound update.
    Load {
        source: Place,
        #[serde(skip_serializing_if = "Option::is_none")]
        index: Option<Subscript<Input>>,
        // The grouped base in *(p) can close beyond the name.
        // For an implicit read retain the target token itself.
        #[serde(skip)]
        base_end: usize,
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
        // The right operand can finish several rows after its value
        // first appears in the drawing. Compare it in both readings.
        #[serde(skip)]
        rhs: Site,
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
        /// Production identifies the owner. An explicit address
        /// also includes its & and any intervening text.
        site: Site,
        address: Site,
        #[serde(skip_serializing_if = "Access::direct_shared")]
        access: Access,
    },
    /// Storage can end even when there is no destructor.
    EndTemporary {
        value: Id,
        end: usize,
        dropped: bool,
    },
    /// The discriminant reads the anonymous result before the switch.
    InspectResult {
        call: Id,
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
        format: Option<super::formatting::Consumer>,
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
    /// Preparation of list storage whose type already carries
    /// lifetimes. A private input to the build, never an element.
    PrepareList {
        head: Site,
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

/// The discriminant of a checked instruction. When visit-local
/// numbers cannot be printed, keep this part of the identity too.
/// The spelling agrees with the history's `op` field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
pub(super) enum Op {
    Enter,
    Lend,
    EndTemporary,
    InspectResult,
    PrepareList,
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
    Unused,
    Drop,
    Return,
}

impl Action {
    pub fn op(&self) -> Op {
        match self {
            Self::Enter { .. } => Op::Enter,
            Self::Lend { .. } => Op::Lend,
            Self::EndTemporary { .. } => Op::EndTemporary,
            Self::InspectResult { .. } => Op::InspectResult,
            Self::PrepareList { .. } => Op::PrepareList,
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
    /// Read the shared parameter to borrow this one field.
    Field(ProjectedField),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct ProjectedField {
    pub index: usize,
    pub token: Site,
    pub name: String,
}

/// The operand saved for the bounds check also selects the element.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Subscript<T> {
    pub brackets: Site,
    pub key: T,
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

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) enum Cause {
    Replace(Slot),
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
    /// One answer per slot in scope, in binding order.
    pub slots: Vec<Answer>,
}

// A line can have several inline edits as well as a line start.
// The cut in the event sequence is local to a single visit.
pub(super) type Position = (usize, Option<usize>);

impl Gap {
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

// Keep the wire spelling of the existing one-input cases.
fn returned<S: serde::Serializer>(issues: &BTreeSet<Id>, s: S) -> Result<S::Ok, S::Error> {
    if issues.len() == 1 {
        issues.first().unwrap().serialize(s)
    } else {
        issues.serialize(s)
    }
}

/// Each installation starts a new receipt.
/// An issued loan requires exactly one local end, unless the
/// caller still needs it and its base has survived to return.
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
    /// Keyed by the Borrow event, separately for each occurrence of &x.
    pub loans: std::collections::BTreeMap<Id, Loan>,
    /// Public issues on this visit required by the return lifetime.
    /// Only retirement or replacement can still end the restriction
    /// on an individual pointer inside the body.
    #[serde(
        skip_serializing_if = "BTreeSet::is_empty",
        serialize_with = "returned"
    )]
    pub returned: BTreeSet<Id>,
    /// Deduplicate by issue only here. Each call keeps the immediate
    /// edges, so following one route never requires unfolding a tree.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub results: Results,
    /// Loans reaching each result through an inner position.
    /// Intersect with the active loans at the call for its caption.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub opened: Results,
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
    /// A lifetime requirement distinct from a pointer's own origin.
    /// The key is the first event, a receipt or a saved operand.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub enclosed: std::collections::BTreeMap<Id, Held>,
    /// First obstruction to extending each occupied whole.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub blocked: std::collections::BTreeMap<Id, Barrier>,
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

/// Two results installed at the same name can still both be read.
/// Keep their histories separate even though they share a column.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Object {
    Binding(Slot),
    Result { call: Id, first: Slot },
}

impl Object {
    pub fn slot(self) -> Slot {
        match self {
            Self::Binding(s) | Self::Result { first: s, .. } => s,
        }
    }
}

/// A local object, an incoming pointer's referent, or an unknown
/// place reached through a result. Its first receiving slot names
/// this last history across copies and moves. Two such results can
/// point to the same value. Their slots do not imply disjointness.
/// The last known description is an Enter, Write, Store or opaque
/// Call. Stores through a returned pointer need not change the
/// caller's original argument.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Contents {
    pub root: Slot,
    pub since: Id,
}

impl Shared {
    /// A cut is just before event cut. A call activates its reservations.
    /// Keep the spelling and the issue, including when a returned address
    /// requires the same loan long after the end of the call.
    pub fn at_cut(&self, mut access: Access, issue: Id, cut: Id) -> Access {
        if access.kind == BorrowKind::Reserved
            && self
                .arguments
                .get(&issue)
                .is_some_and(|input| input.call < cut)
        {
            access.kind = BorrowKind::Mutable;
        }
        access
    }

    // A named address may also keep a product's contents alive.
    // Both demands belong to the same installed value.
    pub fn holder_slot(&self, receipt: Id) -> Slot {
        if let Some(r) = self.references.get(&receipt) {
            return r.slot;
        }
        let Holder::Named { slot, .. } = self.enclosed[&receipt].by else {
            unreachable!("expected a named receipt")
        };
        slot
    }

    pub fn carries(&self, receipt: Id, issue: Id) -> bool {
        self.references
            .get(&receipt)
            .is_some_and(|r| self.required(&r.origin).any(|k| k == issue))
            || self
                .enclosed
                .get(&receipt)
                .is_some_and(|p| p.issues.contains(&issue))
    }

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

    /// Follow moves even when the first public loan is through a
    /// local pointer. Its address can still be an incoming parameter.
    /// A string literal has no slot of its own.
    pub fn referent(&self, receipt: Id) -> Option<Slot> {
        self.object(receipt).map(Object::slot)
    }

    pub fn object(&self, mut receipt: Id) -> Option<Object> {
        loop {
            let r = self.references.get(&receipt)?;
            match r.origin {
                Origin::Parameter(s) => return Some(Object::Binding(s)),
                // The first name receiving this call's result
                // supplies its history of contents across copies.
                Origin::Result(call) | Origin::Element(call) => {
                    return self
                        .references
                        .range(..=receipt)
                        .find(|(_, p)| p.origin == r.origin)
                        .map(|(_, p)| Object::Result {
                            call,
                            first: p.slot,
                        });
                }
                Origin::Literal => return None,
                Origin::Issue(k) => {
                    let loan = self.loans.get(&k)?;
                    if !self.references.contains_key(&loan.receipt) {
                        return Some(Object::Binding(loan.owner));
                    }
                    if loan.receipt >= receipt {
                        return None;
                    }
                    receipt = loan.receipt;
                }
            }
        }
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
            && self.loans.is_empty()
            && self.returned.is_empty()
            && self.results.is_empty()
            && self.opened.is_empty()
            && self.contributing.is_empty()
            && self.forwarded.is_empty()
            && self.ends.is_empty()
            && self.carried.is_empty()
            && self.arguments.is_empty()
            && self.enclosed.is_empty()
            && self.blocked.is_empty()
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
    /// The reference *inside* the result of this selection. The
    /// list's own issue belongs only to Result.
    Element(Id),
}

pub(super) type Results = std::collections::BTreeMap<Id, Vec<Id>>;

impl Origin {
    pub fn issues<'a>(&'a self, results: &'a Results) -> &'a [Id] {
        match self {
            Self::Issue(k) => std::slice::from_ref(k),
            Self::Result(call) => &results[call],
            Self::Parameter(_) | Self::Literal | Self::Element(_) => &[],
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
            Origin::Literal | Origin::Parameter(_) | Origin::Element(_) => None,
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
    pub receipt: Id,
    /// Loans required by the pointer being reborrowed, in issue order.
    #[serde(flatten, serialize_with = "loan_parents")]
    pub parents: Vec<Id>,
}

impl Loan {
    // The borrowed place has a receipt, but no binding. These keys
    // follow the named slots and are local to this walk. As
    // with any receipt, only the source occurrence crosses visits.
    pub fn temporary(names: usize, receipt: Id) -> Self {
        Self {
            owner: names + receipt,
            receipt,
            parents: vec![],
        }
    }

    pub fn place(&self, action: &Action) -> Option<(Place, Access)> {
        match *action {
            Action::Borrow { source, access, .. } => Some((source, access)),
            Action::Lend {
                address: site,
                access,
                value,
                ..
            } if self.receipt == value => Some((
                Place {
                    slot: self.owner,
                    token: site,
                },
                access,
            )),
            _ => None,
        }
    }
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
            Requirement::Caller => (usize::MAX, usize::MAX),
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
