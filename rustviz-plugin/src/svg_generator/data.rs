//! This file does the work of converting all the information we got from the backend:
//! a list of ExternalEvents to what we need for the frontend (timeline_panel.rs):  
//! a list of ExternalEvents updated with new line numbers if necessary (external_events)
//! and timeline information for each RAP. The timeline is populated with that RAP's personal 
//! history (Events) that help us annotate the dot events you see in the visualization as well as
//! compute the State of a RAP at any point in the program (which allows us to determine what line 
//! we should use when rendering it's respective timeline in the frontend).

use std::collections::{HashMap, HashSet, BTreeMap};
use std::vec::Vec;
use std::fmt::Result;
use std::hash::{Hash, Hasher};
/*
 * Basic Data Structure Needed by Lifetime Visualization
 */
pub static LINE_SPACE: i64 = 30;
/// Baseline y of the first code row. Both panels hang off this one value
/// (the code rows, the timeline's row grid, its column-label row and the
/// default struct box), so they stay aligned. The one-line caption sits
/// one caption-line (20px) above it.
pub const FIRST_ROW_Y: i64 = 70;
/// Where the first row used to sit, under the old two-line caption.
pub const OLD_FIRST_ROW_Y: i64 = 90;

// Top level Api that the Timeline object supports
pub trait Visualizable {
    // returns None if the hash does not exist
    fn get_name_from_hash(&self, hash: &u64) -> Option<String>;

    // if resource_access_point with hash is mutable
    fn is_mut(&self, hash: &u64) -> bool;
}

// Every object in Rust should belong in one of these catagories
// A ResourceAccessPoint is either an Owner, a reference, or a Function that
// have ownership to a memory object, during some stage of
// a the program execution.
// TODO: rework the Struct option: it really doesn't make sense that
// a struct should be different from an owner, maybe change an owner so that
// it can have possible children (members)
#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub enum ResourceAccessPoint {
    Owner(Owner),
    MutRef(MutRef),
    StaticRef(StaticRef),
    Function(Function),
    Struct(Struct),
}

// when something is not a reference
// A column has one identity even when a later declaration on it has a
// different type or different elements left at its scope exit.
impl PartialEq for Owner {
    fn eq(&self, other: &Self) -> bool { self.hash == other.hash && self.name == other.name }
}
impl Eq for Owner {}
impl Hash for Owner {
    fn hash<H: Hasher>(&self, state: &mut H) { self.hash.hash(state); self.name.hash(state); }
}

#[derive(Clone, Debug, Default)]
pub struct Owner {
    /// Field column tied to the reference through which
    /// it is accessed. It never inherits owner state or drop events.
    pub borrowed_via: Option<u64>,
    pub local: Option<rustc_middle::mir::Local>,
    pub name: String,
    pub hash: u64,
    pub is_mut: bool,                     // let a = 42; vs let mut a = 42;
    /// True iff this owner's type implements Copy — drives the
    /// "drop-at-OOS" rendering. Copy types have no destructor, so
    /// going out of scope reclaims storage but doesn't run any
    /// drop glue; we surface that distinction visually.
    pub is_copy: bool,
    /// True iff this owner's type is not Copy but has nothing to drop
    /// (`ExprVisitor::ty_is_plain`): tooltips say "value", not
    /// "resource" (#484).
    pub is_plain_value: bool,
    /// Drop glue can run even though a value like None owns no resource.
    /// This changes the noun only. Keep the actual drop and move semantics.
    pub conditional_payload: bool,
    /// True iff this column is a `static` item the function uses (#690):
    /// it exists before the function runs and is never dropped.
    pub is_static: bool,
    pub static_def: Option<rustc_hir::def_id::DefId>,
}

/// Which reference-counted pointer an `Owner` is (found by the std
/// diagnostic items, not by name).
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum RcKind { Rc, Arc, RcWeak, ArcWeak }

impl RcKind {
    pub fn is_weak(self) -> bool { matches!(self, RcKind::RcWeak | RcKind::ArcWeak) }
    /// The strong pointer's name: `Rc` or `Arc` (also for their Weaks'
    /// `upgrade` / `downgrade` counterparts).
    pub fn strong_name(self) -> &'static str {
        match self { RcKind::Rc | RcKind::RcWeak => "Rc", RcKind::Arc | RcKind::ArcWeak => "Arc" }
    }
}

/// What a drop claims about counts: the dropped place is itself an
/// `Rc` / `Arc` / `Weak`, or a struct all of whose droppable fields are.
#[derive(Clone, Copy, Hash, PartialEq, Eq, Debug)]
pub enum RcDrop {
    Own(RcKind),
    Fields(RcKind),
    /// The type wraps `Rc`s / `Arc`s / `Weak`s of one kind in std
    /// containers (`Option`, `Box`, tuples, `Vec`, ...) and owns nothing
    /// else that needs drop. `many`: more than one handle (or a
    /// collection of them); `buffer`: a `Vec` / `HashMap` / ... that also
    /// frees its own allocation.
    Inside { kind: RcKind, many: bool, buffer: bool },
}

/// A call that makes another owner of the same shared value, recognised
/// from the resolved callee (not its name): `<Rc<T> as Clone>::clone`
/// (also `Arc`), and `Rc::downgrade` / `Arc::downgrade` (#373).
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum RcCall { Clone(RcKind), Downgrade(RcKind) }

// when something is a struct member
impl PartialEq for Struct {
    fn eq(&self, other: &Self) -> bool { self.hash == other.hash && self.name == other.name }
}
impl Eq for Struct {}
impl Hash for Struct {
    fn hash<H: Hasher>(&self, state: &mut H) { self.hash.hash(state); self.name.hash(state); }
}

#[derive(Clone, Debug)]
pub struct Struct {
    pub local: Option<rustc_middle::mir::Local>,
    pub name: String,
    pub hash: u64,
    pub owner: u64,
    pub is_mut: bool,
    pub is_member: bool,
    /// Copy-ness of this struct (or member's type). Same role as
    /// Owner::is_copy.
    pub is_copy: bool,
    /// Same as Owner::is_plain_value.
    pub is_plain_value: bool,
    /// Drop glue can run even though a value like None owns no resource.
    /// This changes the noun only. Keep the actual drop and move semantics.
    pub conditional_payload: bool,
}

/// Several sibling declarations can share a drawn column. Keep the MIR
/// identity on the event without changing that column's equality or hash.
#[derive(Clone, Copy, Debug, Default)]
pub struct RefBinding {
    /// The enclosing MIR local of a pictured reference field. Its storage
    /// ends with that local; the loan it holds still uses its own identity.
    pub scope_owner: Option<rustc_middle::mir::Local>,
    pub local: Option<rustc_middle::mir::Local>,
}

impl PartialEq for RefBinding { fn eq(&self, _: &Self) -> bool { true } }
impl Eq for RefBinding {}
impl Hash for RefBinding { fn hash<H: Hasher>(&self, _: &mut H) {} }

// a reference of type &mut T
#[derive(Clone, Debug)]
pub struct MutRef {         // let (mut) r1 = &mut a;
    pub binding: RefBinding,
    pub name: String,
    pub hash: u64,
    pub is_mut: bool,
    /// True iff the referent type is Copy (`&mut i32`): the reference's
    /// own tooltips then say "value" rather than "resource", like the
    /// Copy column it borrows from (#312). Decided by the type, so it
    /// holds whichever lender the reference is (re)assigned from.
    pub pointee_copy: bool,
    /// Hash of the parent struct when this ref is a struct field
    /// (e.g. `Excerpt { p: &mut x }` makes p a MutRef whose
    /// member_of is Excerpt's hash). None for free-standing refs.
    pub member_of: Option<u64>,
}

// a reference of type & T
// Equality groups presentation columns; compiler places travel independently.
impl PartialEq for MutRef {
    fn eq(&self, other: &Self) -> bool { (&self.binding, &self.name, &self.hash, &self.is_mut, &self.pointee_copy, &self.member_of) == (&other.binding, &other.name, &other.hash, &other.is_mut, &other.pointee_copy, &other.member_of) }
}
impl Eq for MutRef {}
impl Hash for MutRef {
    fn hash<H: Hasher>(&self, state: &mut H) { (&self.binding, &self.name, &self.hash, &self.is_mut, &self.pointee_copy, &self.member_of).hash(state); }
}

#[derive(Clone, Debug)]
pub struct StaticRef {                // let (mut) r1 = & a;
    pub binding: RefBinding,
    pub name: String,
    pub hash: u64,
    pub is_mut: bool,
    /// Same as MutRef::pointee_copy (`&i32`; #312).
    pub pointee_copy: bool,
    /// Same as MutRef::member_of — set when this ref is a struct
    /// field. Lets the layout pass include it in the parent's
    /// bounding box.
    pub member_of: Option<u64>,
}

// Equality groups presentation columns; compiler places travel independently.
impl PartialEq for StaticRef {
    fn eq(&self, other: &Self) -> bool { (&self.binding, &self.name, &self.hash, &self.is_mut, &self.pointee_copy, &self.member_of) == (&other.binding, &other.name, &other.hash, &other.is_mut, &other.pointee_copy, &other.member_of) }
}
impl Eq for StaticRef {}
impl Hash for StaticRef {
    fn hash<H: Hasher>(&self, state: &mut H) { (&self.binding, &self.name, &self.hash, &self.is_mut, &self.pointee_copy, &self.member_of).hash(state); }
}

#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub struct Function {
    pub(crate) call_kind: Option<crate::facts::semantics::CallKind>,
    /// This endpoint comes from an actual call terminator.
    pub mir_result: bool,
    pub mir_constructor: bool,
    pub(crate) operator: bool,
    /// The call borrows its callable receiver. The flag is its mutability.
    pub(crate) call_receiver: Option<bool>,
    pub(crate) receiver_has_empty_args: bool,
    pub(crate) inline_closure: bool,
    pub callable_result: bool,
    pub(crate) result_path: Vec<crate::facts::value_flow::ReturnPart>,
    pub(crate) result_is_resource: bool,
    pub(crate) result_try: Option<TryMove>,
    pub name: String,
    pub hash: u64,
    /// Set only on the copy a call's result event carries, when the
    /// resolved callee clones an `Rc` / `Arc` or downgrades one.
    pub rc_call: Option<RcCall>,
    /// Set only on the copy a call's result event carries, when the call
    /// is the operand of an `as` cast to another type (`v.len() as i32`):
    /// the value the variable gets is the call's result, converted to
    /// this type.
    pub cast_to: Option<String>,
    /// Set only on the copy a call's result event carries, when the
    /// variable gets a value from INSIDE what the call returns: `Some(m)
    /// = n.checked_mul(2)` or `parse()?`. "Option" / "Result" (a pattern
    /// on the return value), "Ok" / "Some" (`?`), or "" when the
    /// wrapper is not Option / Result.
    pub inside: Option<String>,
    /// D17 (flagged mode only): the call's callee as the source writes it
    /// (`String::from`, `s.clone`), set on the copy a call's result event
    /// carries. A clause naming the result says "returned by" it, without
    /// a `()` the source doesn't write after a callee.
    pub(crate) written: Option<String>,
    /// D19 (flagged mode only): the operator expression the student wrote
    /// where this call is an operator's, in words with the expression in
    /// backticks (`the comparison `a == b``), set on the callee a borrow goes to.
    pub(crate) operator_phrase: Option<String>,
    /// lfN (D22): the call is a method whose written receiver is a chain,
    /// so `written` is the bare method (`map`).
    pub(crate) chained_method: bool,
}

// ResourceTy is a wrapper for ResourceAccessPoints
// and what we use to populate an ExternalEvent. The wrapper is 
// necessary because it allows us to distinguish between the RAP being used as a
// Value (itself) or if its being dereferenced. 
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ResourceTy {
    Anonymous, // an anonymous resource holder
    Caller, // For expressing relationship between return expr and fn
    Value(ResourceAccessPoint),
}

impl ResourceTy {
    pub fn name(&self) -> String {
        match self {
            ResourceTy::Anonymous => "Anonymous resource".to_owned(),
            ResourceTy::Value(r) => r.name().to_owned(),
            ResourceTy::Caller => "Caller".to_owned()
        }
    }

    pub fn real_name(&self) -> String {
        self.name()
    }

    pub fn hash(&self) -> &u64 {
        match self {
            ResourceTy::Caller | ResourceTy::Anonymous => &std::u64::MAX,
            ResourceTy::Value(r) => r.hash(),
        }
    }

    pub fn extract_rap(&self) -> Option<&ResourceAccessPoint> {
        match self {
            ResourceTy::Anonymous | ResourceTy::Caller => None,
            ResourceTy::Value(r) => Some(r)
        }
    }

}

impl Hash for ResourceTy {
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.real_name().hash(state);
  }
}

/// Column label of the n-th (1-based) temporary in a fn that a `let`
/// borrows and so keeps alive to the end of the block (#400):
/// `(temporary)`, then `(temporary 2)`, … Not a Rust identifier, so it
/// can't clash with a variable's name. "temporary" is the word rustc's
/// own errors use ("temporary value dropped while borrowed").
pub fn temporary_label(n: usize) -> String {
    match n {
        1 => "(temporary)".to_owned(),
        n => format!("(temporary {})", n),
    }
}

/// Column label of the by-value parameter at place `n` (1-based) of the
/// signature whose pattern binds no name for its value (`_: String`,
/// `ref s: String`, #691, D75.5): `(parameter 1)`, `(parameter 2)`, …
/// Not a Rust identifier, like `temporary_label`.
pub fn parameter_label(n: usize) -> String {
    format!("(parameter {n})")
}

/// A model-driven arrow passed from `single::model_arrow_events` directly to
/// `timeline_panel::render_given_arrows`, decoupled from the 2.x walk's
/// `ExternalEvent`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GivenArrow {
    InitParam { param: ResourceAccessPoint, id: usize },
    Copy { from: ResourceTy, to: ResourceTy, id: usize },
    Move { from: ResourceTy, to: ResourceTy, id: usize },
    StaticBorrow { from: ResourceTy, to: ResourceTy, id: usize },
    MutableBorrow { from: ResourceTy, to: ResourceTy, id: usize },
    PassByStaticReference { from: ResourceTy, to: ResourceTy, id: usize },
    PassByMutableReference { from: ResourceTy, to: ResourceTy, id: usize },
    StaticDie { from: ResourceTy, to: ResourceTy, id: usize },
    MutableDie { from: ResourceTy, to: ResourceTy, id: usize },
}

impl GivenArrow {
    pub fn id(&self) -> usize {
        match self {
            Self::InitParam { id, .. }
            | Self::Copy { id, .. }
            | Self::Move { id, .. }
            | Self::StaticBorrow { id, .. }
            | Self::MutableBorrow { id, .. }
            | Self::PassByStaticReference { id, .. }
            | Self::PassByMutableReference { id, .. }
            | Self::StaticDie { id, .. }
            | Self::MutableDie { id, .. } => *id,
        }
    }

    pub fn endpoints(&self) -> (&ResourceTy, &ResourceTy) {
        match self {
            Self::Copy { from, to, .. }
            | Self::Move { from, to, .. }
            | Self::StaticBorrow { from, to, .. }
            | Self::MutableBorrow { from, to, .. }
            | Self::PassByStaticReference { from, to, .. }
            | Self::PassByMutableReference { from, to, .. }
            | Self::StaticDie { from, to, .. }
            | Self::MutableDie { from, to, .. } => (from, to),
            Self::InitParam { .. } => (&ResourceTy::Anonymous, &ResourceTy::Anonymous),
        }
    }

}

/// Is `evs` a line of arrows that all run between a `(parameter)` column
/// (#691) and the `ref` binding that borrows it: the borrows on the
/// signature's line, or their returns at the binding's last use? Those
/// arrows of different parameters sit in different columns and never
/// overlap, so they share one level instead of stacking a row each, and
/// the borrows (not the returns) run half a row below the line's row,
/// clear of the arrow bringing the caller's value into the column (#747).
impl ResourceAccessPoint {

    pub(crate) fn owner_local(&self) -> Option<rustc_middle::mir::Local> {
        match self {
            Self::Owner(o) => o.local,
            Self::Struct(s) => s.local,
            _ => None,
        }
    }

    /// A copy of this function RAP marked as a call that clones or
    /// downgrades an `Rc` / `Arc`.
    pub fn with_rc_call(&self, call: RcCall) -> ResourceAccessPoint {
        let mut rap = self.clone();
        if let ResourceAccessPoint::Function(f) = &mut rap {
            f.rc_call = Some(call);
        }
        rap
    }

    /// True iff this RAP is a lifetime-extended temporary (see
    /// `temporary_label`), not a variable.
    pub fn is_temporary(&self) -> bool {
        let n = self.name();
        n == "(temporary)" || (n.starts_with("(temporary ") && n.ends_with(')'))
    }

    // get the attribute hash
    pub fn hash(&self) -> &u64 {
        match self {
            ResourceAccessPoint::Owner(Owner{hash, ..}) => hash,
            ResourceAccessPoint::Struct(Struct{hash, ..}) => hash,
            ResourceAccessPoint::MutRef(MutRef{hash, ..}) => hash,
            ResourceAccessPoint::StaticRef(StaticRef{hash, ..}) => hash,
            ResourceAccessPoint::Function(Function{hash, ..}) => hash,
        }
    }

    // get the name field
    pub fn name(&self) -> &String {
        match self {
            ResourceAccessPoint::Owner(Owner{name, ..}) => name,
            ResourceAccessPoint::Struct(Struct{name, ..}) => name,
            ResourceAccessPoint::MutRef(MutRef{name, ..}) => name,
            ResourceAccessPoint::StaticRef(StaticRef{name, ..}) => name,
            ResourceAccessPoint::Function(Function{name, ..}) => name,
        }
    }

    // get the is_mut field, if any
    pub fn is_mut(&self) -> bool {
        match self {
            ResourceAccessPoint::Owner(Owner{is_mut, ..}) => *is_mut,
            ResourceAccessPoint::Struct(Struct{is_mut, ..}) => *is_mut,
            ResourceAccessPoint::MutRef(MutRef{is_mut, ..}) => *is_mut,
            ResourceAccessPoint::StaticRef(StaticRef{is_mut, ..}) => *is_mut,
            ResourceAccessPoint::Function(_) => false,
        }
    }

    pub fn is_ref(&self) -> bool {
        match self {
            ResourceAccessPoint::MutRef(_) | ResourceAccessPoint::StaticRef(_) => true,
            _ => false
        }
    }

    /// True iff dropping this binding never drops a resource. That holds
    /// when its type is `Copy` (no drop glue), for any reference (`&T` or
    /// `&mut T`: a reference never owns what it points to, so nothing is
    /// dropped when it goes out of scope, although `&mut T` is not itself
    /// `Copy`), and for functions, which model no resource at all. Not
    /// the same as "has a `Copy` type": see `is_copy_owner`.
    pub fn never_drops(&self) -> bool {
        match self {
            ResourceAccessPoint::Owner(Owner{is_copy, is_static, ..}) => *is_copy || *is_static,
            ResourceAccessPoint::Struct(Struct{is_copy, ..}) => *is_copy,
            ResourceAccessPoint::MutRef(_) | ResourceAccessPoint::StaticRef(_) => true,
            ResourceAccessPoint::Function(_) => true,
        }
    }

    /// True iff this RAP is a `static` item's column (`Owner::is_static`).
    pub fn is_static(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { is_static: true, .. }))
    }

    /// True if this RAP is part of a struct grouping — either the
    /// struct itself or any of its fields (Struct fields and
    /// ref-typed fields modelled as MutRef/StaticRef with
    /// `member_of` set).
    pub fn is_struct_group(&self) -> bool {
        match self {
            ResourceAccessPoint::Struct(_) => true,
            ResourceAccessPoint::MutRef(MutRef{member_of: Some(_), ..})
            | ResourceAccessPoint::StaticRef(StaticRef{member_of: Some(_), ..}) => true,
            _ => false,
        }
    }

    pub fn is_member(&self) -> bool {
        match self {
            ResourceAccessPoint::Struct(Struct{is_member, ..}) => *is_member,
            ResourceAccessPoint::MutRef(MutRef{member_of, ..})
            | ResourceAccessPoint::StaticRef(StaticRef{member_of, ..}) => member_of.is_some(),
            _ => false,
        }
    }

    pub fn get_owner(&self) -> u64 {
        match self {
            ResourceAccessPoint::Owner(Owner{hash, ..}) => hash.to_owned(),
            ResourceAccessPoint::Struct(Struct{owner, ..}) => owner.to_owned(),
            ResourceAccessPoint::MutRef(MutRef{hash, member_of, ..}) =>
                member_of.unwrap_or(*hash),
            ResourceAccessPoint::StaticRef(StaticRef{hash, member_of, ..}) =>
                member_of.unwrap_or(*hash),
            ResourceAccessPoint::Function(Function{hash, ..}) => hash.to_owned(),
        }
    }

    pub fn is_fn(&self) -> bool {
        match self {
            ResourceAccessPoint::Function(_) => true,
            _ => false
        }
    }
}

// 1. A list of the Branch names (we need these for the diagram)
//    For example: 
//      match a {
//        Some(_) => ...
//        None => ..
//      }
// Would have branch names ["Some", "None"]
/// The label of an `if let`'s first arm (the one its pattern matched),
/// in place of "If".
pub const IF_LET_ARM: &str = "If let";
/// D71.3: the arm label of an `if` with no `else`: the path where its
/// condition is false, which no written `else` names. Sentences say "If
/// the condition is false" (`hover_messages::on_arm_path`), never "On the
/// Else path".
pub const NO_ELSE_ARM: &str = "condition false";
/// D71.3 for an `if let` with no `else`: the path where its pattern
/// doesn't match ("If the pattern doesn't match"); an `if let` has no
/// boolean condition to be false.
pub const NO_ELSE_LET_ARM: &str = "pattern unmatched";
/// sp2: the path where a `let … else`'s pattern matches (its arm 1; its
/// arm 0, the `else` block, is `NO_ELSE_LET_ARM`'s "If the pattern doesn't
/// match"). Neither arm is written as a labelled branch, so both are said
/// by their case: "If the pattern matches".
pub const LET_ELSE_MATCH_ARM: &str = "pattern matched";

/// fubatch2 item 4: the clause for the implicit-else path of an `if`
/// whose condition is the literal `false` (or `true`): "false is false"
/// says nothing, so the path is said by what happens on it. Its label is
/// `condition false: ` and this clause.
pub const SKIPPED_BODY_CASE: &str = "the if body is skipped (its condition is false)";

/// The clause an implicit-else arm label (`NO_ELSE_ARM`,
/// `NO_ELSE_LET_ARM`) is said by ("If {it}", "the path where {it}"), or
/// None for a written arm.
pub fn no_else_case(label: &str) -> Option<&str> {
    match label {
        NO_ELSE_ARM => Some("the condition is false"),
        NO_ELSE_LET_ARM => Some("the pattern doesn't match"),
        LET_ELSE_MATCH_ARM => Some("the pattern matches"),
        _ => label
            .strip_prefix("condition false: ")
            .or_else(|| label.strip_prefix("condition true: ")),
    }
}

/// A move made by the `?` operator (#652). `r?` is
/// `match Try::branch(r) { Continue(v) => v, Break(e) => return
/// FromResidual::from_residual(e) }`: `Try::branch` takes `r` by value,
/// so a non-`Copy` `r` is moved on both paths. On success the value
/// inside goes on (to the variable bound to `r?`, if any); on failure
/// the function returns early, handing the error (converted with
/// `From`) or the `None` to the caller. Which success / failure the
/// tooltips name depends on `r`'s type.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum TryMove {
    Result,
    Option,
    /// Another `Try` type (`ControlFlow`, `Poll<Result<..>>`).
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineState {
    Full,
    Gray,
    // Dashed segment of a variable that has no value yet on this
    // path: `let s;` before a branch assigns it, or the
    // `let s = if … { … }` binding before its branch produces a value
    // (#234).
    Uninit,
}

// A State is a description of a ResourceAccessPoint IMMEDIATELY AFTER a specific line.
// We think of this as what read/write access we have to its resource.
#[derive(Clone, Debug)]
pub enum State {
    // This ResourceAccessPoint is the unique object that holds the ownership to the underlying resource.
    FullPrivilege {
        s: LineState
    },
    // More than one ResourceAccessPoint has access to the underlying resource
    // This means that it is not possible to create a mutable reference
    // on the next line.
    PartialPrivilege {
        s: LineState
    },
    // temporarily no read or write access right to the resource, but eventually
    // the privilege will come back. Occurs when mutably borrowed
    RevokedPrivilege,
    // A ManuallyDrop wrapper whose initialized storage may still contain
    // extracted contents. Its ordinary borrow state supplies the line style.
    ManuallyTaken { wrapper: Box<State> },
}

impl std::fmt::Display for State {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> Result {
        match self {
            State::FullPrivilege { .. } => write!(f, "FullPrivilege"),
            State::PartialPrivilege { .. } => write!(f, "PartialPrivilege"),
            State::RevokedPrivilege => write!(f, "RevokedPrivilege"),
            State::ManuallyTaken { .. } => write!(f, "ManuallyTaken"),
        }
    }
}

impl PartialEq for State {
    fn eq(&self, other: &State) -> bool {
        match (self, other) {
            (State::PartialPrivilege { s }, State::PartialPrivilege { s: s2 }) => s == s2,
            (State::FullPrivilege { s }, State::FullPrivilege { s: s2 }) => s == s2,
            (State::RevokedPrivilege, State::RevokedPrivilege) => true,
            (State::ManuallyTaken { wrapper: a }, State::ManuallyTaken { wrapper: b }) => a == b
                || matches!((a.as_ref(), b.as_ref()), (State::RevokedPrivilege, State::RevokedPrivilege)),
            _ => false
        }
    }
}

impl Eq for State {}

#[derive(Debug, Clone)]
pub struct Timeline {
    pub resource_access_point: ResourceAccessPoint,
}

// a vector of structs information
#[derive(Debug)]
pub struct StructsInfo {
    // struct owner hash, x val of struct owner, x val of the rightmost
    // member, half header-label width of the owner and of the rightmost
    // member
    pub structs: Vec<(i64, i64, i64, i64, i64)>,
}

// VisualizationData supplies all the information we need in the frontend,
// from rendering a PNG to px roducing an interactive HTML guide.
// The internal data is simple: a map from variable hash to its Timeline.
#[derive(Debug)]
#[cfg_attr(test, derive(Default))]
pub struct VisualizationData {
    // When displaying all timelines in the frontend of choice, one should
    // consider picking a hash function that gives the BTreeMap a sensible order.
    //      timelines: an orderred map from a Variable's hash to 
    //      the Variable's Timeline.
    pub timelines: BTreeMap<u64, Timeline>,

    /// rap.hash() → line of the fn signature where the RAP was
    /// registered. Used by the renderer to group columns and place
    /// labels per-fn instead of in one shared row at the top of
    /// the SVG. Populated from plugin.rs's merged rap_map.
    pub fn_start_lines: HashMap<u64, usize>,
    /// Exact source declaration for each column, independent of header placement.
    pub fn_source_lines: HashMap<u64, crate::facts::table::FunctionStart>,

    /// rap.hash() → what to say in the hover text of a numbered column
    /// header (`s₂`); only columns whose name is numbered have one.
    pub shadow_notes: HashMap<u64, ShadowNote>,

    /// Notes on dots saying what is simplified (`ApproxNote`), in the
    /// order the plugin found them.
    pub approx_notes: Vec<ApproxNote>,

    /// Each SVG row's model row and code-panel line (`svg_rows`).
    pub rows: Option<crate::row_space::SvgRows>,

    /// Columns (rap.hash()) of fns whose column headers go two rows above
    /// the signature instead of one, set by `render_svg`: a conditional
    /// whose arms share the signature's line (`fn pick(x, y) -> &str { if
    /// … { x } else { y } }`) forks a row above it, on the row the headers
    /// sit on (#1342).
    pub raised_headers: HashSet<u64>,

    /// RustViz 3: each column's state on each row, from MIR
    /// (`crate::facts::table`). Struct columns' line text is drawn from it.
    pub state_table: crate::facts::table::StateTable,

    /// Walk-free column & call RAP index (Layer 2: replaces walk reads of
    /// `row_layout.{column_places, synthetic_places, call_raps, callee_raps, macro_raps}`
    /// and walk `binding_columns` for `timeline_panel` / `single`).
    pub column_places: BTreeMap<u64, Vec<crate::facts::PlaceId>>,
    pub synthetic_places: BTreeMap<u64, crate::facts::PlaceId>,
    pub call_raps: BTreeMap<((u32, u32), rustc_middle::mir::Location, bool), ResourceAccessPoint>,
    pub callee_raps: BTreeMap<((u32, u32), bool, Option<RcCall>, bool), ResourceAccessPoint>,
    pub macro_raps: BTreeMap<(u32, u32), ResourceAccessPoint>,
    pub binding_columns: Vec<(u64, u64)>,
}

impl VisualizationData {
    /// Each SVG row's model row and code-panel line. `render_svg` sets
    /// them once the code panel is laid out, before anything on the
    /// timeline is drawn, and `render_timeline_panel` draws nothing
    /// without them, so every drawing step has them.
    pub fn svg_rows(&self) -> &crate::row_space::SvgRows {
        self.rows.as_ref().expect("the timeline is drawn after the code panel is laid out")
    }
}

/// A note saying that what the figure shows of a construct is a
/// simplification RustViz makes (a loop drawn as one pass, #853). It is
/// added to the tooltip of an event dot that is drawn anyway, never
/// drawn as a dot of its own: a column with no dot where a note would
/// go gets none.
#[derive(Debug, Clone)]
pub enum ApproxNote {
    /// A compiler-derived display row for an operation or binding that
    /// has a single pictured dot in this column.
    SourceRow { hash: u64, line: usize, event: NoteEvent, text: String },
    /// A compiler-backed operation matched by its MIR location (`at`).
    Operation { hash: u64, at: Option<rustc_middle::mir::Location>, text: String },
    /// Retained only for unit tests (`note_review_nested_for_uses_its_own_iterator_binding`).
    #[cfg(test)]
    Loop {
        head: usize,
        pass: (usize, usize),
        head_cols: Vec<u64>,
        nested: Vec<(usize, usize)>,
    },
}

/// The pictured operation a source anchor can describe.
#[derive(Debug, Clone, Copy)]
pub enum NoteEvent {
    Access,
    Parameter,
    Initialize,
    Acquire,
    Borrow,
    ScopeEnd,
}

impl ApproxNote {
    /// The note with its source lines mapped by `f` (lines hidden from
    /// the figure removed before it).
    pub fn map_lines(&mut self, f: impl Fn(usize) -> usize) {
        match self {
            ApproxNote::Operation { .. } => {}
            ApproxNote::SourceRow { line, .. } => *line = f(*line),
            #[cfg(test)]
            ApproxNote::Loop { head, pass, nested, .. } => {
                *head = f(*head);
                *pass = (f(pass.0), f(pass.1));
                for n in nested.iter_mut() {
                    *n = (f(n.0), f(n.1));
                }
            }
        }
    }
}

/// About a numbered column (`s₂`): a variable of the same name as an
/// earlier one in its fn.
#[derive(Debug, Clone)]
pub struct ShadowNote {
    /// The variable it shadows (its column name, e.g. `s`), if it
    /// shadows one.
    pub shadows: Option<String>,
    /// Source lines of the declarations drawn in this column: several
    /// when same-named variables of different branches or blocks share
    /// it.
    pub lines: Vec<usize>,
    /// Declaration lines of same-named variables in separate scopes
    /// that have columns of their own because they are a different
    /// kind of value (a reference, an owner, …; #598).
    pub apart_from: Vec<usize>,
    /// nfix1 (F2): each declaration drawn in this column, by its line,
    /// and whether it is declared `mut`, where they differ (`let label`
    /// in one arm, `let mut label` in another). Empty where every
    /// declaration of the column has the same mutability, which the
    /// header then states once.
    pub mutability: Vec<(usize, bool)>,
}

impl Visualizable for VisualizationData {
    fn get_name_from_hash(&self, hash: &u64) -> Option<String> {
        self.timelines.get(hash).map(|t| t.resource_access_point.name().clone())
    }

    fn is_mut(&self, hash: &u64) -> bool {
        self.timelines[hash].resource_access_point.is_mut()
    }
}
