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
use crate::svg_generator::hover_messages;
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

/// Whether a type can be mutated through a shared reference: it
/// contains an `UnsafeCell` (`Cell`, `RefCell`, `Mutex`, atomics, ...)
/// inline or behind a pointer it owns or borrows. `Unknown` when part
/// of it is opaque (`dyn Trait`, a type parameter, `impl Trait`): such
/// a part could hold a cell, or not, so neither "it has interior
/// mutability" nor "it is read-only" may be said (#706).
#[derive(Clone, Copy, Hash, PartialEq, Eq, Debug, Default)]
pub enum InteriorMut {
    #[default]
    No,
    Yes,
    Unknown,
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
    /// Prototype field-only slot tied to the reference through which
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
    /// Whether this owner's type can be mutated through a shared
    /// reference (`Cell`, `RefCell`, `Mutex`, `Rc<RefCell<T>>`, ...);
    /// see `ExprVisitor::ty_has_interior_mut`. An immutable borrow of
    /// such an owner doesn't make it read-only.
    pub interior_mut: InteriorMut,
    /// True iff this owner binds a closure literal (`let f = || ...`
    /// or `let f = move || ...`). Routes capture-related events
    /// (Move/StaticBorrow/MutableBorrow into `f`) and `f`'s scope-end
    /// to closure-flavoured tooltip text.
    pub is_closure: bool,
    /// True iff this owner's type is a `union`. Dropping or writing to
    /// a union never drops its fields (#191).
    pub is_union: bool,
    /// True iff this owner's type is `ManuallyDrop<T>`: it never drops
    /// the `T` inside it, at scope end or when overwritten (#283).
    pub is_manually_drop: bool,
    /// True iff this owner is a union (`is_union`) whose type has its
    /// own `Drop` impl: dropping or overwriting the whole union runs it,
    /// though its fields are still never dropped (#1146).
    pub union_drop: bool,
    /// True iff this owner's type is `MaybeUninit<T>`: like a
    /// `ManuallyDrop<T>`, it never drops the `T` inside it (#1146).
    pub is_maybe_uninit: bool,
    /// True iff this owner isn't a reference but its value holds a
    /// borrow of another variable: `let it = v.iter();` (an
    /// `Iter<'_, i32>`), `let third = v.get(2);` (an `Option<&i32>`).
    /// Such a column receives a borrow arrow from what it borrows and
    /// gives it back at the borrow's end, like a reference, while
    /// still owning its own value (#336).
    pub holds_borrow: bool,
    /// `Some` iff this owner's own type is `Rc<T>`, `Arc<T>` or one of
    /// their `Weak<T>`s: dropping it lowers a count and frees the shared
    /// value only if it was the last owner (#373).
    pub rc: Option<RcKind>,
    /// `Some(RcDrop::Inside { .. })` iff this owner's type only contains
    /// `Rc`s / `Arc`s / `Weak`s inside std containers (#373).
    pub rc_inside: Option<RcDrop>,
    /// For a collection / `Option` / `Box` whose elements need drop: the
    /// phrase a drop of it adds, e.g. `every String it holds` (#542).
    pub holds: Option<String>,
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
    /// Same as Owner::interior_mut.
    pub interior_mut: InteriorMut,
    /// Same as Owner::is_manually_drop, for a `ManuallyDrop<T>` field.
    pub is_manually_drop: bool,
    /// Same as Owner::is_union, for a union-typed field (#1146).
    pub is_union: bool,
    /// Same as Owner::union_drop.
    pub union_drop: bool,
    /// Same as Owner::is_maybe_uninit, for a `MaybeUninit<T>` field.
    pub is_maybe_uninit: bool,
    /// `Some` iff this member's own type is `Rc<T>`, `Arc<T>` or one of
    /// their `Weak<T>`s (same role as `Owner::rc`).
    pub rc: Option<RcKind>,
    /// `Some(k)` iff this is a struct whose every field that needs drop
    /// is a `k`, and the struct has no `Drop` impl of its own: dropping
    /// it only lowers counts (#373).
    pub rc_fields: Option<RcKind>,
    /// Same as `Owner::rc_inside`.
    pub rc_inside: Option<RcDrop>,
    /// Same as `Owner::holds`.
    pub holds: Option<String>,
    /// A `Box<T>` drawn as a group of `T`'s field columns (#602): a
    /// field was moved out through the box, so the box is partially
    /// moved. Whatever fields remain, and the box's own heap
    /// allocation, are still freed when it goes out of scope.
    pub is_box: bool,
    /// Same as `Owner::holds_borrow`, for a member that isn't a
    /// reference but whose value holds a borrow (`items: Vec<&'a str>`
    /// initialised with `vec![w.as_str()]`, #1088).
    pub holds_borrow: bool,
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

    pub fn is_ref(&self) -> bool {
        matches!(self, ResourceTy::Value(r) if r.is_ref())
    }

    pub fn is_closure(&self) -> bool {
        matches!(self, ResourceTy::Value(r) if r.is_closure())
    }

    pub fn extract_rap(&self) -> Option<&ResourceAccessPoint> {
        match self {
            ResourceTy::Anonymous | ResourceTy::Caller => None,
            ResourceTy::Value(r) => Some(r)
        }
    }

    pub(crate) fn callable_result(&self) -> Option<&Function> {
        match self {
            ResourceTy::Value(ResourceAccessPoint::Function(f)) if f.callable_result => Some(f),
            _ => None,
        }
    }

    pub fn is_same_underlying(&self, other: &ResourceTy) -> bool{
      match (self.extract_rap(), other.extract_rap()) {
        (Some(r), Some(o)) => {
          r.hash() == o.hash()
        }
        _ => false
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

/// bkfix3: what a call that takes a shared borrow of a value with interior
/// mutability (`Cell`, `RefCell`, `Mutex`, atomics, ...) can do to that
/// value's contents, decided from the callee (`semantics::interior_access`).
/// Ordered so that combining the records of one arrow keeps the strongest:
/// a `RefCell::borrow_mut` anywhere in it keeps its runtime-check wording.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum InteriorAccess {
    /// The callee only reads the contents (`Cell::get`, `Rc::clone`,
    /// `Vec::len` on a `Vec<Cell<_>>`): standard-library code that isn't
    /// one of the interior-mutability types' changing methods.
    ReadOnly,
    /// `RefCell::borrow`: a read-only `Ref`, checked at run time.
    RefCellBorrow,
    /// The callee may change the contents (`Cell::set`, `Mutex::lock`, a
    /// function of the student's), or it isn't known.
    MayChange,
    /// `RefCell::borrow_mut`: exclusive access checked at run time.
    RefCellBorrowMut,
}

/// A model-driven arrow passed from `single::model_arrow_events` directly to
/// `timeline_panel::render_given_arrows`, decoupled from the 2.x walk's
/// `ExternalEvent`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GivenArrow {
    InitParam {
        param: ResourceAccessPoint,
        id: usize,
    },
    Copy {
        from: ResourceTy,
        to: ResourceTy,
        is_partial: bool,
        into_closure: bool,
        closure_value: bool,
        into_ctor: Option<String>,
        break_alt: Option<BreakAlt>,
        id: usize,
    },
    Move {
        carried_with: Option<(String, String)>,
        from: ResourceTy,
        to: ResourceTy,
        is_partial: bool,
        into_closure: bool,
        loop_head: LoopHead,
        via_try: Option<TryMove>,
        break_alt: Option<BreakAlt>,
        closure_value: bool,
        id: usize,
    },
    StaticBorrow {
        from: ResourceTy,
        to: ResourceTy,
        is_partial: bool,
        is_reborrow: bool,
        break_alt: Option<BreakAlt>,
        via: Option<BorrowVia>,
        id: usize,
    },
    MutableBorrow {
        from: ResourceTy,
        to: ResourceTy,
        is_partial: bool,
        is_reborrow: bool,
        break_alt: Option<BreakAlt>,
        via: Option<BorrowVia>,
        id: usize,
    },
    PassByStaticReference {
        from: ResourceTy,
        to: ResourceTy,
        implicit: ImplicitRef,
        /// What the callee can do to the contents of a value with interior
        /// mutability it borrows (bkfix3; `InteriorAccess`).
        interior: InteriorAccess,
        pointee_interior_mut: bool,
        stored_in: StoredIn,
        break_alt: Option<BreakAlt>,
        of_ref_var: bool,
        deep: Option<DeepPlace>,
        /// sp1 A3: the part of the column's value the operand borrows
        /// (`an element of slots`), already styled, when it is a strict
        /// part with no column of its own: the generic title names it.
        part: Option<String>,
        id: usize,
    },
    PassByMutableReference {
        manually_takes: bool,
        from: ResourceTy,
        to: ResourceTy,
        is_reborrow: bool,
        ends_at_call: bool,
        repointed_reborrow: bool,
        /// r57k3 B4: a two-phase reborrow whose arguments run code while
        /// it is only reserved (`LoanInfo::reserved_uses`): the reference
        /// can still be read until the call starts.
        reserved: bool,
        implicit: ImplicitRef,
        stored_in: StoredIn,
        break_alt: Option<BreakAlt>,
        of_ref_var: bool,
        deep: Option<DeepPlace>,
        /// sp1 A3: the part of the column's value the operand borrows
        /// (`an element of slots`), already styled, when it is a strict
        /// part with no column of its own: the generic title names it.
        part: Option<String>,
        id: usize,
    },
    StaticDie {
        from: ResourceTy,
        to: ResourceTy,
        of_ref_var: bool,
        id: usize,
    },
    MutableDie {
        from: ResourceTy,
        to: ResourceTy,
        of_ref_var: bool,
        id: usize,
    },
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

    pub fn is_param_value_line(arrows: &[GivenArrow]) -> bool {
        let evs: Vec<&GivenArrow> = arrows.iter().filter(|e| !matches!(e, Self::InitParam { .. })
            && !matches!(e.endpoints().1, ResourceTy::Value(r) if r.is_fn())).collect();
        !evs.is_empty() && evs.iter().all(|e| {
            matches!(e, Self::StaticBorrow { .. } | Self::MutableBorrow { .. }
                | Self::StaticDie { .. } | Self::MutableDie { .. })
                && {
                    let (from, to) = e.endpoints();
                    let is_col = |t: &ResourceTy| matches!(t, ResourceTy::Value(r) if matches!(r, ResourceAccessPoint::Owner(_)) && r.name().starts_with("(parameter"));
                    is_col(from) || is_col(to)
                }
        })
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
    pub(crate) fn ref_local(&self) -> Option<rustc_middle::mir::Local> {
        match self {
            Self::StaticRef(r) => r.binding.local,
            Self::MutRef(r) => r.binding.local,
            _ => None,
        }
    }

    pub(crate) fn owner_local(&self) -> Option<rustc_middle::mir::Local> {
        match self {
            Self::Owner(o) => o.local,
            Self::Struct(s) => s.local,
            _ => None,
        }
    }

    /// The local whose storage this column represents. Temporary columns
    /// can hold the local for a residual operand without being that binding.
    pub(crate) fn scope_local(&self) -> Option<rustc_middle::mir::Local> {
        if self.is_temporary() || self.is_static() { return None; }
        match self {
            Self::StaticRef(r) => r.binding.scope_owner.or(r.binding.local),
            Self::MutRef(r) => r.binding.scope_owner.or(r.binding.local),
            _ => self.owner_local(),
        }
    }

    /// `Some` iff this RAP is an owner whose own type is `Rc` / `Arc` /
    /// `Weak`.
    pub fn rc_kind(&self) -> Option<RcKind> {
        match self {
            ResourceAccessPoint::Owner(Owner { rc, .. })
            | ResourceAccessPoint::Struct(Struct { rc, .. }) => *rc,
            _ => None,
        }
    }

    /// What a drop of this RAP should say about reference counts, if
    /// anything (#373): its own type is `Rc` / `Arc` / `Weak`, or it is a
    /// struct whose drop only drops such fields.
    pub fn rc_drop(&self) -> Option<RcDrop> {
        match self {
            ResourceAccessPoint::Struct(Struct { rc_fields: Some(k), .. }) => Some(RcDrop::Fields(*k)),
            ResourceAccessPoint::Owner(Owner { rc_inside: Some(d), .. })
            | ResourceAccessPoint::Struct(Struct { rc_inside: Some(d), .. }) => Some(*d),
            _ => self.rc_kind().map(RcDrop::Own),
        }
    }

    /// The parenthetical a drop of this RAP appends: the reference-count
    /// note (#373) if it has one, else what its elements are (#542),
    /// else empty.
    pub fn drop_note(&self) -> hover_messages::DropNote {
        if let Some(rc) = self.rc_drop() {
            return hover_messages::DropNote::after(hover_messages::rc_drop_note(Some(rc)));
        }
        match self {
            ResourceAccessPoint::Owner(Owner { holds: Some(h), .. })
            | ResourceAccessPoint::Struct(Struct { holds: Some(h), .. }) =>
                hover_messages::DropNote::holds(format!(" (including {})", hover_messages::escape_tooltip_name(h))),
            _ => hover_messages::DropNote::default(),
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

    /// True iff nothing is ever dropped when this binding's value is:
    /// `never_drops`, a non-Copy value with no drop glue (#484: a plain
    /// struct, a closure that captures no resource), or a `ManuallyDrop`
    /// (#283). A drop dot that says "only if ..., its resource is
    /// dropped" has nothing to say for it (#1137).
    ///
    /// Also a `MaybeUninit` and a union without a `Drop` impl of its own
    /// (#1146): neither ever drops what it holds.
    pub fn drops_nothing(&self) -> bool {
        self.never_drops() || self.is_plain_value() || self.is_manually_drop()
            || self.is_maybe_uninit() || (self.is_union() && !self.union_drop())
    }

    pub fn is_mutref(&self) -> bool {
        match self {
            ResourceAccessPoint::MutRef(_) => true,
            _ => false
        }
    }

    /// True iff this RAP is the binding of a closure literal — used
    /// by the tooltip layer to swap in capture-flavoured wording for
    /// events that flow into or out of a closure.
    pub fn is_closure(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { is_closure: true, .. }))
    }

    /// True iff this RAP is a `static` item's column (`Owner::is_static`).
    pub fn is_static(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { is_static: true, .. }))
    }

    /// True iff this RAP is a non-reference owner, or a struct member
    /// drawn as one column, whose value holds a borrow (see
    /// `Owner::holds_borrow`, `Struct::holds_borrow`).
    pub fn holds_borrow(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { holds_borrow: true, .. })
            | ResourceAccessPoint::Struct(Struct { holds_borrow: true, .. }))
    }

    /// True iff this RAP is an owner of a Copy type (i32 etc.). The
    /// "ownership" framing in tooltip text doesn't fit primitives —
    /// they're values, not heap resources — so this lets the tooltip
    /// dispatcher pick non-ownership wording where appropriate.
    pub fn has_interior_mut(&self) -> bool {
        self.interior_mut() == InteriorMut::Yes
    }

    /// Not known to be free of interior mutability: it has some, or
    /// part of its type is opaque (see `InteriorMut::Unknown`).
    pub fn may_have_interior_mut(&self) -> bool {
        self.interior_mut() != InteriorMut::No
    }

    fn interior_mut(&self) -> InteriorMut {
        match self {
            ResourceAccessPoint::Owner(Owner { interior_mut, .. })
            | ResourceAccessPoint::Struct(Struct { interior_mut, .. }) => *interior_mut,
            _ => InteriorMut::No,
        }
    }

    pub fn is_union(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { is_union: true, .. })
                     | ResourceAccessPoint::Struct(Struct { is_union: true, .. }))
    }

    /// True iff this is a union whose type implements `Drop` (#1146).
    pub fn union_drop(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { union_drop: true, .. })
                     | ResourceAccessPoint::Struct(Struct { union_drop: true, .. }))
    }

    /// True iff this owner's (or field's) type is `MaybeUninit<T>` (#1146).
    pub fn is_maybe_uninit(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { is_maybe_uninit: true, .. })
                     | ResourceAccessPoint::Struct(Struct { is_maybe_uninit: true, .. }))
    }

    pub fn is_manually_drop(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { is_manually_drop: true, .. })
                     | ResourceAccessPoint::Struct(Struct { is_manually_drop: true, .. }))
    }

    /// True iff this is a reference whose referent type is Copy
    /// (`&i32`, `&mut bool`): what it points to is a "value" (#312).
    pub fn points_to_copy(&self) -> bool {
        matches!(self, ResourceAccessPoint::MutRef(MutRef { pointee_copy: true, .. })
                     | ResourceAccessPoint::StaticRef(StaticRef { pointee_copy: true, .. }))
    }

    /// True iff this is an owner (or struct / field) whose type isn't
    /// Copy but has no drop glue (#484).
    pub fn is_plain_value(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { is_plain_value: true, .. })
                     | ResourceAccessPoint::Struct(Struct { is_plain_value: true, .. }))
    }

    /// True iff what this owner holds is called a "value" in tooltips:
    /// a Copy type, a plain owner or a type with no guaranteed payload.
    pub fn holds_value(&self) -> bool {
        self.is_copy_owner() || self.is_plain_value() || self.conditional_payload()
    }

    pub fn conditional_payload(&self) -> bool {
        matches!(self,
            Self::Owner(Owner { conditional_payload: true, .. })
            | Self::Struct(Struct { conditional_payload: true, .. }))
    }

    pub fn is_copy_owner(&self) -> bool {
        // A Copy struct or Copy field (`p.x: i32`) holds a value like a
        // Copy owner does (#178).
        matches!(self, ResourceAccessPoint::Owner(Owner { is_copy: true, .. })
                     | ResourceAccessPoint::Struct(Struct { is_copy: true, .. }))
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

/// Whether the `&` / `&mut` of a pass-by-reference event was written in
/// the source or inserted by Rust. Drives the call dot's tooltip: without
/// a note, `println!("{}", s)` or `s.len()` reads like it moves `s`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ImplicitRef {
    /// Borrowed operand(s) inside a by-value aggregate argument: `(source, component, mutable)`
    /// where `mutable` reflects the final component's MIR reference type.
    ArgumentParts(Vec<(String, String, bool)>),
    /// Written (`f(&s)`, `(&s).len()`), or the argument already is a
    /// reference (`r.len()` with `r: &String`).
    No,
    /// A shared or mutable borrow supplied by a macro expansion. `written`:
    /// the operand the student wrote is itself a borrow expression
    /// (`assert_eq!(&a, &b)`), its source text and whether it is `&mut`;
    /// `place` is then the place that expression borrows. `copy`: the
    /// borrowed operand's type is `Copy` (typeck), so a by-value use would
    /// copy it and "isn't moved" would teach a move that can't happen.
    MacroArg { place: Option<String>, written: Option<(String, bool)>, copy: bool },
    /// The compiler lowered this borrow as a formatting argument (`written`
    /// as for `MacroArg`: `println!("{}", &s)`).
    FormatArg { place: Option<String>, written: Option<(String, bool)>, copy: bool },
    /// A closure argument captures this place by reference.
    Capture { place: String, unique: bool, interior_mut: bool },
    /// A method receiver, with or without an implicit borrow: `s.len()` is
    /// `String::len(&s)`, `s.push_str(t)` is `String::push_str(&mut s, t)`.
    /// `written`: the receiver is a borrow the student wrote,
    /// `(&mut s).push_str(..)` (r57k1 F3): not implicit.
    Receiver { autoref: bool, place: Option<String>, written: bool },
    /// Both operands of an overloaded comparison are borrowed.
    Comparison { place: Option<String> },
    /// An overloaded operator implicitly borrows this operand.
    Autoref,
}

/// Where a call may store the reference it is passed, per its
/// signature: `point(&mut hold, &t)` with
/// `fn point<'a>(h: &mut H<'a>, t: &'a String)` may store `&t` in
/// `hold` (#513). The borrow then outlives the call, so the lender's
/// borrow doesn't end at the call; a separate StaticDie / MutableDie
/// ends it where the borrow checker does. Holds the place's name, the
/// variables its value later moves on to while the borrow is live
/// (`let w = hold;`, #990), which hold the borrow after it, and the
/// copies of its value (`let w = hold;` with `hold: Option<&String>`,
/// #997), which hold it as well; true when the moves are in different
/// arms of an `if` / `match`, so only one of them happens; the clones
/// of its value (`let w = hold.clone();`, #1003), which hold it as
/// copies do; true when a move is of a clone's value (`let x = w;`
/// after `let w = hold.clone();`), so it comes after the clone; and the
/// other values made from hold's that rustc says hold the borrow too
/// (`let w: Vec<&String> = hold.iter().copied().collect();`, #1015),
/// each with the holder it was made from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredIn(pub Option<StoreDestination>, pub Vec<String>, pub Vec<String>, pub bool, pub Vec<String>, pub bool, pub Vec<(String, String)>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreDestination {
    pub slot: String,
    pub holder: String,
    pub sibling_use: bool,
}

/// A method call whose receiver r is a reference to a reference
/// borrows what's `derefs + 1` references away, not what r points to:
/// `r.len()` with `r: &&String` is `str::len(&***r)` and borrows the
/// String `**r`, which `*r` points to (#952). `holds_value`: that place
/// is a "value" (Copy or nothing to drop, #484), not a resource.
/// The receiver can also be a `Box` holding a reference (`k.push('!')`
/// with `k: Box<&mut String>` is `String::push(&mut **k, '!')`): the
/// call borrows what the reference `*k` points to, through k, not k's
/// Box (#1282). `held_mut` is then that reference's mutability; `None`
/// for a receiver that is itself a reference.
/// Or an element of a local array that holds a reference (`k[0].push('!')`
/// with `k: [&mut String; 1]`, #1319): `elem` is that element as written
/// (`k[0]`), `derefs` counts the derefs past it, and `held_mut` is set as
/// for a Box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeepPlace {
    pub derefs: usize,
    pub holds_value: bool,
    pub held_mut: Option<bool>,
    pub elem: Option<String>,
}

impl DeepPlace {

    /// What the call borrows through: the element (`k[0]`), else the
    /// variable `name` itself.
    pub fn via(&self, name: &str) -> String {
        self.elem.clone().unwrap_or_else(|| name.to_owned())
    }
}
/// A by-value capture of an `FnOnce` closure that needs accounting for
/// at its call: the captured place's name, what happens to it, and
/// whether its type has drop glue.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct CapturedFate {
    pub name: String,
    pub outcomes: std::collections::BTreeSet<crate::facts::call_relationships::CaptureFate>,
    pub needs_drop: bool,
    pub borrowed: bool,
}

/// A borrow that reaches a variable through the reference a call
/// returned: `let w = first_word(&s);` makes `w` borrow `s`, and
/// `let r = longest(&a, &b);` makes `r` borrow both `a` and `b`,
/// because the signature ties the result's lifetime to both arguments
/// (#171).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BorrowVia {
    /// The call whose result holds the borrow (`first_word`).
    pub func: String,
    /// Every variable the result borrows from, in argument order.
    pub lenders: Vec<String>,
    /// The signature also ties the result to an argument whose data
    /// has no column (a string literal, the caller's data behind a
    /// reference parameter), so it may point there instead.
    pub also_unnamed: bool,
    /// Which of the call's arguments the signature ties the result to.
    pub tie: ArgTie,
    /// What the call returned that carries the borrow.
    pub carrier: ViaCarrier,
    /// Calls chained on `func`'s result that only pass the borrow on
    /// (`unwrap` in `w.last_mut().unwrap()`, #1266), innermost first.
    pub passed_on: Vec<String>,
}

/// Direct reference parameters tied to this result lifetime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TiedInputs {
    pub reassigned: bool,
    pub count: usize,
    pub total: usize,
    pub nested: bool,
    /// txp2: the tied parameters' names, in the signature's order, where
    /// each is a plain binding (`x`, `y` of `choose(x, y, f)`).
    pub names: Vec<String>,
}

/// Which arguments of a call a returned reference's lifetime is tied
/// to by the callee's signature. Positions count the receiver of a
/// method call as position 0; it only shapes the tooltip wording.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ArgTie {
    /// The call is a method call (`s.as_str()`): position 0 is the receiver.
    pub receiver: bool,
    /// The receiver parameter itself has reference type.
    pub receiver_is_ref: bool,
    /// Number of arguments, counting the receiver.
    pub total: usize,
    /// Tied positions, in order.
    pub tied: Vec<usize>,
    /// How many of the tied arguments have no column to draw (a
    /// literal, a value that isn't tracked).
    pub unnamed: usize,
    /// The one tied argument is a literal aggregate (`Pair { l: &s, r: &t }`,
    /// `[&s, &t]`): its value holds each of its borrows at once, so the
    /// result holds all of them; nothing is chosen between them.
    pub holds_all: bool,
    /// Tied positions whose parameter is a reference that the result's
    /// lifetime appears only *inside* (`rows: &Vec<&'a Vec<i32>>` with
    /// result `&'a i32`): the result has the lifetime of the references
    /// stored in that argument, not the argument's own, so the caller's
    /// variable isn't kept borrowed (#1084).
    pub stored_in: Vec<StoredTie>,
    /// Some tied argument has a lifetime that only outlives the
    /// result's (`'a: 'b`, #1125): "the same lifetime" isn't true of it.
    pub via_outlives: bool,
    /// The one tied reference operand came from this MIR call.
    pub reference_source: Option<(String, Option<&'static str>, bool)>,
    /// Body return assignments directly derive from each tied reference parameter.
    pub returns_alternatives: bool,
    /// An input the callee's body always returns and its known caller place.
    pub proven_lender: Option<String>,
    /// Return-variant payloads with a single proven lender in each case.
    pub variant_lenders: Vec<(String, String)>,
    /// Whether an enum result is known to contain a reference on every return.
    pub enum_holds_reference: Option<bool>,
    /// The resolved callee constructs a variant with the argument in it.
    pub constructs_variant: bool,
}

/// An argument a call's result is tied to only through the references
/// stored in what it points to (see `ArgTie::stored_in`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StoredTie {
    /// Its position, counting the receiver.
    pub index: usize,
    /// The caller's variable it points to, when the argument is `&rows`
    /// or an auto-referenced `rows`.
    pub name: Option<String>,
    /// What it points to is itself the reference the result copies
    /// (`first(&t)` with `t: &String`, parameter `&&'a String`).
    pub referent_is_ref: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViaCarrier {
    /// The borrower is the reference the call returned (#171).
    Reference,
    /// The borrower isn't a reference but a value that holds one
    /// (`let it = v.iter();`, an `Iter<'_, i32>`; #336).
    Value,
    /// The borrower is a reference field of the struct the call
    /// returned (`Excerpt::new(&novel)` → `ex.part`; #336).
    StructField,
    /// The borrower is a reference element of the tuple the call
    /// returned (`pair(&s)` → `q.0`; #1341).
    TupleField,
    /// The borrower is the receiver a `&mut self` method stored the
    /// borrow in (`refs.push(&s)`; #392). `func` names the method.
    StoredBy,
    /// The borrower is a reference a pattern copied (or, for `&mut`,
    /// moved) out of a value that holds one (`Some(x)` on `third =
    /// v.get(2)`; #391). `func` names that value, or the function whose
    /// result was matched when `from_call`. With `field_of`, the
    /// borrower is a reference field of a struct the pattern bound
    /// (`x.part` for `Some(x)` on `o: Option<Part>`; #692), and `moved`
    /// says how that struct was bound.
    PatternBinding { from_call: bool, moved: bool, field_of: bool },
    /// The borrower is a binding by reference into what the reference a
    /// call returned points to (`Some(s)` on `pick(&a, &b)` returning
    /// `&Option<String>`; #1368). `func` names the call.
    PatternRef,
    /// The borrower is a closure variable bound to the closure a call
    /// returned (`let g = keep(|| s.len());`; #686), which holds the
    /// reference its capture made. `func` names the call; `through_ref`
    /// when the capture reborrows what a reference variable points to.
    ReturnedClosure { mutable: bool, through_ref: bool },
    /// The borrower is a binding of a pattern matched against a borrow of
    /// a whole struct or tuple (`let (a, b) = &mut t;`), which points to
    /// one part of it (#1130). `func` names the part (`t.0`), `lenders`
    /// the whole: the one loan is of all of it.
    Part,
    /// The borrower is a reference variable a call may have stored the
    /// borrow in, through a `&mut` to it (`store_s(&mut r, &b)` with
    /// `dst: &mut &'a String`; #1353). `func` names the call.
    StoredThrough,
}

/// Where a condition leads when it turns out false after an effect that
/// lasts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FailPath {
    /// The `else` branch of an `if` whose let-chain condition failed
    /// (#281).
    Else,
    /// No `else`: the path that skips the `if`'s body.
    NoElse,
    /// The later arms of a `match`, after the guard on this line failed
    /// (#247, #248): matching goes on with them. The borrow checker
    /// counts every later arm as one that may run after it, whatever
    /// its pattern.
    Guard(usize),
}

/// What can leave a `loop` that nothing breaks out of (#1057).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoopExits {
    /// A `return`, a `?` or a panic, which drop what is in scope.
    Dropping,
    /// None that drop anything: only `std::process::exit` / `abort`
    /// (which drop nothing), or a panic in a call or arithmetic, which
    /// isn't drawn.
    Other,
    /// Nothing: the loop never ends (`loop {}`).
    None,
}

/// What a `for` loop does with a head it moves (`for s in v`, `for s
/// in it`), when the loop's iterator has drop glue (#482).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum LoopHead {
    /// Not a `for` loop's head (or its iterator has nothing to drop).
    #[default]
    No,
    /// A collection (`v: Vec<String>`): moved into the iterator
    /// `IntoIterator::into_iter` builds from it.
    Collection,
    /// A collection of Copy elements (`ys: Vec<i32>`, `Vec<&String>`):
    /// moved into the iterator like `Collection`; each element the loop
    /// variable gets is a copy (#1372).
    CollectionCopy,
    /// One binding of a destructuring pattern in the head (`for (s, k)
    /// in names`, `for &(a, b) in &pairs`, #1390), drawn like `let (s, k)
    /// = pair;`: an arrow from the collection per binding. `path` is the
    /// part of each element the binding gets (`.0`, `.name`, `.0.1`;
    /// empty for the whole element, `for &y in &v`), `copy` whether it is
    /// a copy. `moved`: the collection is moved into the loop's iterator
    /// (each binding's event says so on its column, once); else it is
    /// borrowed by it (`&pairs`, its loan drawn on its own), and each
    /// binding copies a value inside it.
    Part { path: String, copy: bool, moved: bool },
    /// Already an iterator (`it: vec::IntoIter<String>`):
    /// `into_iter` returns it unchanged, so it becomes the loop's
    /// iterator, dropped when the loop ends (`LoopIteratorDrop`).
    Iterator,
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

/// A value that one of several `break`s carries out of a `loop` to
/// the loop's receiver (`let r = loop { if c { break a; } else {
/// break b; } };`, #561). Each is paired with the receiver where the
/// loop ends (as a single `break` in a branch is, #431), but only the
/// `break` that ended the loop ran, so the transfer happened only if
/// it was this one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BreakAlt {
    pub runtime: AltRuntime,
    /// Loan issued by the MIR reborrow of this break operand, when unique.
    pub reborrow: Option<usize>,
    /// The `break` as written (`break a`), or `None` when it is too
    /// long to quote in a tooltip.
    pub brk: Option<String>,
    /// The moved variable is declared inside the loop, so it goes out
    /// of scope with it: on the paths through the other `break`s it
    /// was dropped there (#410) or never created, and nothing is left
    /// for a drop flag at the loop's end.
    pub in_loop: bool,
    /// What the value ends: a `loop`, or a labeled block (`let x = 'a:
    /// { if c { break 'a s; } t };`, #1134), through a `break` or by
    /// running to its last expression.
    pub end: AltEnd,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AltRuntime {
    Possible,
    Selected,
    Skipped,
}

/// See BreakAlt::end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AltEnd {
    Loop,
    Block,
    BlockTail,
}

/// A borrow of a variable declared outside an `if` let-chain that the
/// condition makes in a part before one that fails (#688): it lends the
/// variable to `to`, a function it calls (`y.take()`) or, with
/// `binding`, a binding of the chain (`let Some(a) = &x`); `to` is empty
/// when the borrower has no name. `changes`: a mutable borrow that can
/// change the variable: by a call, or by a binding that a later part
/// writes or lends on through.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChainUse {
    pub to: String,
    pub mutable: bool,
    pub binding: bool,
    pub changes: bool,
    pub call_receiver: bool,
    pub definite: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallTiming { Direct, AfterArguments, Never }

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


// Whether `rty` is an owner (`i32`, a Copy struct or field, or a non-Copy
// one with nothing to drop), whose tooltips say "value" rather than
// "resource" (#274, #484).
pub(crate) fn holds_copy_value(rty: &ResourceTy) -> bool {
    lender_holds_value(rty)
        // A borrow from / returned to a reference r is of
        // what r points to (#313), a value if that's Copy (#312).
        || matches!(rty, ResourceTy::Value(r) if r.points_to_copy())
}

// Whether the lender `rty` of a borrow holds a "value" (#274, #484): an
// owner of a Copy type or one with nothing to drop.
pub(crate) fn lender_holds_value(rty: &ResourceTy) -> bool {
    matches!(rty, ResourceTy::Value(r) if r.holds_value())
}


impl State {
    pub fn print_message_with_name(&self, my_name: &String) -> String {
        match self {
            State::FullPrivilege { s: LineState::Uninit } => {
                hover_messages::state_uninitialized(my_name)
            }
            State::FullPrivilege {..}=> {
                hover_messages::state_full_privilege(my_name)
            }
            State::PartialPrivilege { .. } => {
                hover_messages::state_partial_privilege(my_name, false)
            }
            State::RevokedPrivilege => {
                hover_messages::state_resource_revoked(my_name)
            }
            State::ManuallyTaken { .. } => hover_messages::state_manually_taken(my_name, "value", true, false),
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
    /// rustc checks this transfer after a closure call whose body cannot return.
    UnreachedTransfer { scope_ends: Vec<(u64, usize)> },
    UnreachedValue { hash: u64 },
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
            ApproxNote::Operation { .. } | ApproxNote::UnreachedValue { .. } => {}
            ApproxNote::UnreachedTransfer { scope_ends } => {
                for (_, end) in scope_ends { *end = f(*end); }
            }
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

/// `Some` iff `from` is the result of an `Rc` / `Arc` clone or
/// downgrade call: the new owner shares the value, it doesn't copy it.
pub fn rc_call_of(from: &ResourceTy) -> Option<RcCall> {
    match from.extract_rap() {
        Some(ResourceAccessPoint::Function(f)) => f.rc_call,
        _ => None,
    }
}

/// Whether a borrow is kept by a closure a call returned (#686).
pub fn returned_closure(via: &Option<BorrowVia>) -> bool {
    matches!(via, Some(BorrowVia { carrier: ViaCarrier::ReturnedClosure { .. }, .. }))
}


impl Visualizable for VisualizationData {
    fn get_name_from_hash(&self, hash: &u64) -> Option<String> {
        self.timelines.get(hash).map(|t| t.resource_access_point.name().clone())
    }

    fn is_mut(&self, hash: &u64) -> bool {
        self.timelines[hash].resource_access_point.is_mut()
    }
}
