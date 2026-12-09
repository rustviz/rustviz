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

/// A conditional whose branches share source lines: all on one line
/// (`let s = if c { a } else { b };`), or with the join one line below
/// the split. There's no row between split and merge for the branch
/// columns, so they are drawn on the split..merge rows themselves (a
/// small diamond around them, see `render_branches`) instead of
/// between them (#117).
pub fn branch_is_collapsed(split_point: usize, merge_point: usize) -> bool {
    merge_point < split_point + 2
}

/// First and last row of a conditional's branch columns: the rows
/// strictly between the split and the join, or the split..join rows
/// themselves when there are none (`branch_is_collapsed`).
pub fn branch_column_rows(split_point: usize, merge_point: usize) -> (usize, usize) {
    if branch_is_collapsed(split_point, merge_point) {
        (split_point, merge_point.max(split_point))
    } else {
        (split_point + 1, merge_point - 1)
    }
}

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

/// Marks the copy of a RAP carried by a move event (`drop(x)`) whose
/// argument is dropped by the call: the argument's type needs drop. Not
/// part of the RAP's identity: it compares equal and hashes to nothing,
/// so a flagged copy is still the same RAP as the one in the table.
#[derive(Clone, Copy, Default, Debug)]
pub struct DropsOld(pub bool);

impl PartialEq for DropsOld { fn eq(&self, _: &Self) -> bool { true } }
impl Eq for DropsOld {}
impl Hash for DropsOld { fn hash<H: Hasher>(&self, _: &mut H) {} }

/// What a write through a place (`*r = e`, `r.f = e`, `v[i] = e`) does to the place's
/// old value. Carried on the copy of the RAP a write event holds (and on
/// `ResourceTy::DerefField`), and used only to pick the dot's tooltip
/// (2026-11-05 decision: a place assignment reads like a plain
/// assignment). It is not part of the RAP's identity: it compares equal
/// and hashes to nothing, so a flagged copy is still the same RAP as the
/// one in the table.
#[derive(Clone, Copy, Default, Debug)]
pub enum PlaceWrite {
    /// An in-place update (`*r += 1`), or not an assignment at all.
    #[default]
    Update,
    /// An in-place update of what a reference stored in an element
    /// points to (`*slots[0] += 10`), where that pointee holds a value
    /// (Copy, or nothing to drop) rather than a resource (#396, #484).
    UpdateValue,
    /// `*r = e` with a Copy value.
    AssignCopy,
    /// `*r = e` with an owned value over an old value that needs drop.
    AssignDropsOld,
    /// `*r = e` with an owned value over an old value with nothing to drop.
    AssignOwned,
    /// `*b = e` on a Box whose old contents (which need drop) were
    /// moved out on every path (`let w = *b;`, #928): nothing is
    /// dropped.
    AssignOverMoved,
    /// `*b = e` on a Box whose old contents (which need drop) were
    /// moved out on some paths only (#928): a runtime drop flag decides
    /// whether they are dropped. `by_cond`: see `moved_above`.
    AssignMaybeMoved { by_cond: bool, flag: bool },
}

impl PlaceWrite {
    /// The write an assignment becomes when its operator is `op=`: an
    /// in-place update. Remembers whether the old value is a value (no
    /// drop glue) for the `*slots[0] += 10` wording.
    pub fn into_update(self) -> PlaceWrite {
        match self {
            PlaceWrite::AssignCopy | PlaceWrite::AssignOwned | PlaceWrite::UpdateValue => PlaceWrite::UpdateValue,
            _ => PlaceWrite::Update,
        }
    }
}

impl PartialEq for PlaceWrite { fn eq(&self, _: &Self) -> bool { true } }
impl Eq for PlaceWrite {}
impl Hash for PlaceWrite { fn hash<H: Hasher>(&self, _: &mut H) {} }

/// What a place without a column of its own (`ResourceTy::DerefField`:
/// `self.n`, `p.x` reached through a reference) holds: a "value" (a Copy
/// type, or one with nothing to drop) or a "resource" (#484). Tooltips
/// about borrowing the place use it: `let r = &self.n;` with `n: usize`
/// reads "self.n's value is immutably borrowed by r" (#1100). Like
/// `PlaceWrite`, it is fixed by the place's type and not part of its
/// identity: it compares equal and hashes to nothing.
#[derive(Clone, Copy, Default, Debug)]
pub struct FieldHolds {
    pub value: bool,
}

impl PartialEq for FieldHolds { fn eq(&self, _: &Self) -> bool { true } }
impl Eq for FieldHolds {}
impl Hash for FieldHolds { fn hash<H: Hasher>(&self, _: &mut H) {} }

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

/// See `Owner::elems_left`: element names (`arr[0]`) in index order.
#[derive(Clone, Hash, PartialEq, Eq, Debug, Default)]
pub struct ElemsLeft {
    /// Slots with payload moves. True when every move from that slot takes a payload.
    pub payloads: std::collections::BTreeMap<String, bool>,
    pub moved: Vec<String>,
    pub left: Vec<String>,
    /// When `left` is empty (patterns on several lines move every
    /// element, #1302): the elements whose move empties the array, on
    /// the last of those lines. Empty when no one move does (the moves
    /// are in different arms).
    pub last: Vec<String>,
}

impl ElemsLeft {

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
    /// Exact MIR column identity, assigned once at the compiler registration boundary.
    pub column_place: Option<crate::facts::PlaceId>,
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
    /// True iff this owner is an unbound temporary (see
    /// `ResourceAccessPoint::is_unbound_temporary`).
    pub unbound_temp: bool,
    pub loop_iterator: bool,
    /// True iff this owner is the temporary that the struct / tuple /
    /// array literal on the right of a `let` builds (#439), which the
    /// variables in the literal are moved into.
    pub let_literal_temp: bool,
    /// With `let_literal_temp`: the literal is on the right of a
    /// destructuring assignment (`(a, _) = (make(), make());`, which
    /// rustc lowers to a `let`; #1387), not of a `let`.
    pub assign_literal_temp: bool,
    /// For an unbound temporary that something is moved out of before
    /// it is dropped (`make_p().name`, a `match` scrutinee whose pattern
    /// binds by value): what that is; the rest is dropped with it (#469).
    pub temp_part: Option<TempPart>,
    /// True iff this unbound temporary is a tuple struct / variant
    /// constructor's value (`Some(make());`): what the constructor was
    /// given is moved into it (#783).
    pub ctor_temp: bool,
    /// For an unbound temporary that is the scrutinee of a `match` /
    /// `if let` / `while let` / let chain (and nothing is moved out of it
    /// by value): what examines it ("`match`") and when it is dropped,
    /// for the tooltip of what moved into it.
    pub scrutinee: Option<(String, String)>,
    /// Set only on the copy a write event carries (see `PlaceWrite`).
    pub write: PlaceWrite,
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
    /// True iff this owner is a `Box<T>` whose whole contents are moved
    /// out somewhere in the body (`take(*b)`, #609): the contents' drop
    /// isn't the box's, but its heap allocation is still freed at scope
    /// end.
    pub box_contents_moved: bool,
    /// For an array of values that need drop from which a slice
    /// pattern moves some elements out but not all (`let [a, _] = arr;`,
    /// `match arr { [first, ..] => .. }`; #1144, #1166): the elements
    /// moved out and the ones left, which are dropped at scope end.
    pub elems_left: Option<ElemsLeft>,
    /// True iff this column is a `static` item the function uses (#690):
    /// it exists before the function runs and is never dropped.
    pub is_static: bool,
    pub static_def: Option<rustc_hir::def_id::DefId>,
}

/// What is moved out of an unbound temporary before Rust drops it and
/// what is left in it (#469).
#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub enum TempPart {
    /// `make_p().name`: this field (a path like `name` or `inner.name`)
    /// is moved out.
    Field(String),
    /// The scrutinee of a `match` whose arms' patterns bind parts of it
    /// by value. With a field path when the scrutinee is that field of
    /// the temporary (`match make_p().name { .. }`, #605).
    Match(Option<String>),
    /// The scrutinee of an `if let` whose pattern binds parts of it by
    /// value (or of that field of it).
    IfLet(Option<String>),
    /// The same for a `while let`.
    WhileLet(Option<String>),
    /// The same for a `let`-`else` (#605).
    LetElse(Option<String>),
    /// The same for a `let` in a let chain (`if a && let Ok(s) = make()`).
    LetChain(Option<String>),
    /// The same for a plain `let` whose pattern takes the value apart
    /// (`let (a, _) = pair();`, #623).
    Let(Option<String>),
    /// The same for a destructuring assignment (`(m, _) = pair();`,
    /// #625).
    Assign(Option<String>),
    /// The base of a struct update (`P { n: 1, ..make_p() }`): these
    /// fields, which the literal doesn't name, are moved out (#605).
    UpdateBase(Vec<String>),
    /// `make_q().name` as an element of an `if let` / `match` scrutinee
    /// tuple (`(z, make_q().name)`): the field (a path) is moved out into
    /// the temporary tuple (the literal's text) before any pattern is
    /// matched; the pattern takes it, if at all, from the tuple (#1350).
    TupleField(String, String),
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
    /// Exact MIR column identity, assigned once at the compiler registration boundary.
    pub column_place: Option<crate::facts::PlaceId>,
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
    pub slice_item: bool,
}

impl PartialEq for RefBinding { fn eq(&self, _: &Self) -> bool { true } }
impl Eq for RefBinding {}
impl Hash for RefBinding { fn hash<H: Hasher>(&self, _: &mut H) {} }

// a reference of type &mut T
#[derive(Clone, Debug)]
pub struct MutRef {         // let (mut) r1 = &mut a;
    /// Exact MIR column identity, assigned once at the compiler registration boundary.
    pub column_place: Option<crate::facts::PlaceId>,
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
    /// Set only on the copy a write event carries (see `PlaceWrite`).
    pub write: PlaceWrite,
}

// a reference of type & T
// Equality groups presentation columns; compiler places travel independently.
impl PartialEq for MutRef {
    fn eq(&self, other: &Self) -> bool { (&self.binding, &self.name, &self.hash, &self.is_mut, &self.pointee_copy, &self.member_of, &self.write) == (&other.binding, &other.name, &other.hash, &other.is_mut, &other.pointee_copy, &other.member_of, &other.write) }
}
impl Eq for MutRef {}
impl Hash for MutRef {
    fn hash<H: Hasher>(&self, state: &mut H) { (&self.binding, &self.name, &self.hash, &self.is_mut, &self.pointee_copy, &self.member_of, &self.write).hash(state); }
}

#[derive(Clone, Debug)]
pub struct StaticRef {                // let (mut) r1 = & a;
    /// Exact MIR column identity, assigned once at the compiler registration boundary.
    pub column_place: Option<crate::facts::PlaceId>,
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
    /// Set only on the copy a move event carries when the callee is
    /// `std::mem::drop` and the argument's type needs drop (see
    /// `DropsOld`): the call is where the value is dropped.
    pub drops_arg: DropsOld,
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
    Deref(ResourceAccessPoint), // Dereferencing a RAP
    // A field reached through a reference RAP: `p.x` / `self.c` /
    // `(*p).inner.v` where `p: &mut S`. Like `Deref`, the place is part
    // of the resource the reference points to (owned by its lender),
    // so the event is drawn on the reference's column. The String is
    // the place as written in the source, used in messages.
    // The PlaceWrite says whether the write is an assignment (and, if the
    // field's type needs drop, that the old value is dropped: the field
    // has no column to draw that on, so the write's tooltip says so).
    // The FieldHolds says whether the place holds a value (a Copy type,
    // or one with nothing to drop) rather than a resource (#1100).
    DerefField(ResourceAccessPoint, String, PlaceWrite, FieldHolds),
    Caller, // For expressing relationship between return expr and fn
    Value(ResourceAccessPoint),
    // A write to an element of the RAP's resource: the LHS of
    // `v[i] = x` / `a[i] += 1` / `r[i] = x`. Events land on the RAP's
    // column (elements have none of their own), but the RAP neither
    // acquires a new resource nor drops its old one; one element is
    // overwritten. The String is the place as written (`v[i]`), used
    // in tooltips and arrow labels. The PlaceWrite says whether this is
    // an assignment (and what it does to the old element: the element has
    // no column to draw a drop on, so the tooltip states it) or an
    // in-place update.
    Index(ResourceAccessPoint, String, PlaceWrite),
    // The temporary a literal in `let (ref a, ..) = (s, t);` builds: an
    // anonymous holder like `Anonymous`, but one whose drop is not
    // drawn (it has no column), so the move into it says when it is
    // dropped: at the end of the statement, or with a `ref` binding
    // (`extended`) at the end of the block. Only used for a value
    // whose type needs drop.
    //
    // `tuple`: instead, the tuple an `if let` / `match` scrutinee
    // `(x, y)` builds (#327), named by its source text (empty when too
    // long to quote). The move into it doesn't say when it's dropped:
    // a TupleTempDrop dot on the variable's column does, where the
    // tuple is dropped.
    Temporary { extended: bool, tuple: Option<String> },
}

impl ResourceTy {
    pub(crate) fn fact_place<'a>(&self, facts: &'a crate::facts::BodyFacts) -> Option<&'a crate::facts::PlaceId> {
        self.extract_rap()?.fact_place(facts)
    }

    pub fn name(&self) -> String {
        match self {
            ResourceTy::Anonymous | ResourceTy::Temporary { .. } => "Anonymous resource".to_owned(),
            ResourceTy::Value(r) => r.name().to_owned(),
            ResourceTy::Deref(r) => format!("*{}", r.name()),
            ResourceTy::Index(_, place, _) => place.clone(),
            ResourceTy::DerefField(_, place, _, _) => hover_messages::displayed_place(place),
            ResourceTy::Caller => "Caller".to_owned()
        }
    }

    pub fn real_name(&self) -> String {
        match self {
            ResourceTy::Anonymous | ResourceTy::Temporary { .. } => "Anonymous resource".to_owned(),
            ResourceTy::Value(r) | ResourceTy::Deref(r) | ResourceTy::Index(r, _, _) | ResourceTy::DerefField(r, _, _, _) => r.name().to_owned(),
            ResourceTy::Caller => "Caller".to_owned()
        }
    }

    pub fn hash(&self) -> &u64 {
        match self {
            ResourceTy::Caller | ResourceTy::Anonymous | ResourceTy::Temporary { .. } => &std::u64::MAX,
            ResourceTy::Value(r) | ResourceTy::Deref(r) | ResourceTy::Index(r, _, _) | ResourceTy::DerefField(r, _, _, _) => r.hash(),
        }
    }

    pub fn is_ref(&self) -> bool {
      match self {
        ResourceTy::Value(r) | ResourceTy::Deref(r) | ResourceTy::Index(r, _, _) | ResourceTy::DerefField(r, _, _, _) => r.is_ref(),
        _ => false
      }
    }

    pub fn is_mutref(&self) -> bool {
        match self {
            ResourceTy::Value(r) | ResourceTy::Deref(r) | ResourceTy::Index(r, _, _) | ResourceTy::DerefField(r, _, _, _) => r.is_mutref(),
            _ => false
          }
    }

    pub fn is_closure(&self) -> bool {
        match self {
            ResourceTy::Value(r) | ResourceTy::Deref(r) | ResourceTy::Index(r, _, _) | ResourceTy::DerefField(r, _, _, _) => r.is_closure(),
            _ => false
        }
    }

    pub fn extract_rap(&self) -> Option<&ResourceAccessPoint> {
        match self {
            ResourceTy::Anonymous | ResourceTy::Caller | ResourceTy::Temporary { .. } => None,
            ResourceTy::Deref(r) | ResourceTy::Value(r) | ResourceTy::Index(r, _, _) | ResourceTy::DerefField(r, _, _, _) => Some(r)
        }
    }

    pub(crate) fn callable_result(&self) -> Option<&Function> {
        match self {
            ResourceTy::Value(ResourceAccessPoint::Function(f)) if f.callable_result => Some(f),
            _ => None,
        }
    }

    /// The reference RAP a write through `*r` / `r.f` goes through.
    pub fn deref_rap(&self) -> Option<&ResourceAccessPoint> {
        match self {
            ResourceTy::Deref(r) | ResourceTy::DerefField(r, _, _, _) => Some(r),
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

/// Separates the parts of a place label that names the variables a write
/// may go into (`place_with_alternatives`). Not in any source text.
const ALT_SEP: char = '\u{1f}';
const ALT_ITEM_SEP: char = '\u{1e}';

/// The label of a write through `ptr` (`x` in `*x += 1`) drawn on each
/// of `holders`' columns because x points into one of them, which one
/// depending on the iteration (`for x in a.iter_mut().chain(b.iter_mut())`;
/// #1082): the place as written, then x, then each holder with whether
/// it is a reference and whether what it holds (or points to) is a value.
/// `split_alternatives` reads it back; only the dot's tooltip uses them.
pub fn place_with_alternatives(place: &str, ptr: &str, holders: &[ResourceAccessPoint]) -> String {
    let alts: Vec<String> = holders.iter().map(|h| {
        let (is_ref, value) = if h.is_ref() { (true, h.points_to_copy()) } else { (false, h.holds_value()) };
        format!("{}{}{}", if is_ref { 'r' } else { 'o' }, if value { 'v' } else { 'r' }, h.name())
    }).collect();
    format!("{place}{ALT_SEP}{ptr}{ALT_SEP}{}", alts.join(&ALT_ITEM_SEP.to_string()))
}

/// A place label without the alternatives `place_with_alternatives`
/// added, and those: the reference written through, and each holder
/// (name, is a reference, holds a value).
pub fn split_alternatives(place: &str) -> (&str, Option<(&str, Vec<(&str, bool, bool)>)>) {
    let mut parts = place.splitn(3, ALT_SEP);
    let label = parts.next().unwrap_or(place);
    match (parts.next(), parts.next()) {
        (Some(ptr), Some(alts)) => {
            let alts = alts.split(ALT_ITEM_SEP).filter_map(|a| {
                let mut cs = a.chars();
                let (k, v) = (cs.next()?, cs.next()?);
                Some((cs.as_str(), k == 'r', v == 'v'))
            }).collect();
            (label, Some((ptr, alts)))
        }
        _ => (label, None),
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
        refcell_borrow_mut: bool,
        pointee_interior_mut: bool,
        stored_in: StoredIn,
        break_alt: Option<BreakAlt>,
        of_ref_var: bool,
        deep: Option<DeepPlace>,
        id: usize,
    },
    PassByMutableReference {
        manually_takes: bool,
        from: ResourceTy,
        to: ResourceTy,
        is_reborrow: bool,
        ends_at_call: bool,
        repointed_reborrow: bool,
        implicit: ImplicitRef,
        stored_in: StoredIn,
        break_alt: Option<BreakAlt>,
        of_ref_var: bool,
        deep: Option<DeepPlace>,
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
    pub(crate) fn fact_place<'a>(&self, facts: &'a crate::facts::BodyFacts) -> Option<&'a crate::facts::PlaceId> {
        let place = self.column_place()?;
        facts.columns.iter().find(|c| c.place == *place).map(|c| &c.place)
    }

    pub(crate) fn column_place(&self) -> Option<&crate::facts::PlaceId> {
        match self {
            Self::Owner(r) => r.column_place.as_ref(),
            Self::Struct(r) => r.column_place.as_ref(),
            Self::StaticRef(r) => r.column_place.as_ref(),
            Self::MutRef(r) => r.column_place.as_ref(),
            Self::Function(_) => None,
        }
    }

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
    pub fn drop_note(&self) -> String {
        if let Some(rc) = self.rc_drop() {
            return hover_messages::rc_drop_note(Some(rc));
        }
        match self {
            ResourceAccessPoint::Owner(Owner { holds: Some(h), .. })
            | ResourceAccessPoint::Struct(Struct { holds: Some(h), .. }) =>
                format!(" (including {})", hover_messages::escape_tooltip_name(h)),
            _ => String::new(),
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

    /// A copy of this function RAP whose result is taken apart (a
    /// pattern or `?`) before the variable gets its value.
    pub fn with_inside(&self, wrapper: String) -> ResourceAccessPoint {
        let mut rap = self.clone();
        if let ResourceAccessPoint::Function(f) = &mut rap {
            f.inside = Some(wrapper);
        }
        rap
    }

    /// A copy of this function RAP whose result is cast to `ty`.
    pub fn with_cast_to(&self, ty: String) -> ResourceAccessPoint {
        let mut rap = self.clone();
        if let ResourceAccessPoint::Function(f) = &mut rap {
            f.cast_to = Some(ty);
        }
        rap
    }

    /// Mark the function endpoint as producing a call result.
    pub fn with_mir_result(&self) -> Self {
        let mut rap = self.clone();
        if let Self::Function(f) = &mut rap {
            f.mir_result = true;
        }
        rap
    }

    /// Mark a call to `std::mem::drop` whose argument needs drop.
    pub fn with_drops_arg(&self) -> ResourceAccessPoint {
        let mut rap = self.clone();
        if let ResourceAccessPoint::Function(f) = &mut rap {
            f.drops_arg = DropsOld(true);
        }
        rap
    }

    /// A copy of this RAP marked as the target of a place write `*r = e`
    /// (see `PlaceWrite`). Only owners (a `Box`) and `&mut` references
    /// can be written through.
    pub fn with_place_write(&self, write: PlaceWrite) -> ResourceAccessPoint {
        let mut rap = self.clone();
        match &mut rap {
            ResourceAccessPoint::Owner(o) => o.write = write,
            ResourceAccessPoint::MutRef(m) => m.write = write,
            _ => {}
        }
        rap
    }

    pub fn place_write(&self) -> PlaceWrite {
        match self {
            ResourceAccessPoint::Owner(o) => o.write,
            ResourceAccessPoint::MutRef(m) => m.write,
            _ => PlaceWrite::Update,
        }
    }

    /// See `Owner::elems_left`.
    pub fn elems_left(&self) -> Option<&ElemsLeft> {
        match self {
            ResourceAccessPoint::Owner(Owner { elems_left: Some(e), .. }) => Some(e),
            _ => None,
        }
    }

    pub fn is_unbound_temporary(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { unbound_temp: true, .. }))
    }

    /// True iff this RAP is the temporary of a `match` / `if let` /
    /// `while let` / let-chain scrutinee that a pattern can move
    /// something out of: its column forks into the arms (#1386).
    /// So is one nothing is moved out of, which a `ref` binding may
    /// borrow from.
    pub fn is_split_scrutinee_temporary(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner {
            unbound_temp: true,
            temp_part: Some(TempPart::Match(_) | TempPart::IfLet(_) | TempPart::WhileLet(_) | TempPart::LetChain(_)),
            ..
        }) | ResourceAccessPoint::Owner(Owner { unbound_temp: true, temp_part: None, scrutinee: Some(_), .. }))
    }

    /// True iff this RAP is the temporary a literal on the right of a
    /// `let` builds (#439); see `Owner::let_literal_temp`.
    pub fn is_let_literal_temporary(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { let_literal_temp: true, .. }))
    }

    /// True iff this RAP is the temporary a literal on the right of a
    /// destructuring assignment builds (#1387); see
    /// `Owner::assign_literal_temp`.
    pub fn is_assign_literal_temporary(&self) -> bool {
        matches!(self, ResourceAccessPoint::Owner(Owner { let_literal_temp: true, assign_literal_temp: true, .. }))
    }

    /// See `Owner::temp_part`.
    pub fn temp_part(&self) -> Option<&TempPart> {
        match self {
            ResourceAccessPoint::Owner(Owner { temp_part, .. }) => temp_part.as_ref(),
            _ => None,
        }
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
    /// a Copy type, or a non-Copy one with nothing to drop.
    pub fn holds_value(&self) -> bool {
        self.is_copy_owner() || self.is_plain_value()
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

/// The clause an implicit-else arm label (`NO_ELSE_ARM`,
/// `NO_ELSE_LET_ARM`) is said by ("If {it}", "the path where {it}"), or
/// None for a written arm.
pub fn no_else_case(label: &str) -> Option<&str> {
    match label {
        NO_ELSE_ARM => Some("the condition is false"),
        NO_ELSE_LET_ARM => Some("the pattern doesn't match"),
        _ => label.strip_prefix("condition false: "),
    }
}

/// How a branch of type `!` leaves, for the merge dot's wording: it
/// ends in a `return`, a `break` out of a loop, a `continue`, a panic
/// (`panic!()`, `unreachable!()`, ...), or some other call that never
/// returns (`std::process::exit`, a user `-> !` fn).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BranchExit {
    Return,
    Break,
    // A `break 'a` out of a labeled block (`'a: { … }`).
    BreakBlock,
    Continue,
    Panic,
    Other,
}

/// What a reference borrows when its lender has no column but the
/// visitor can still name it, because it is data that lives for the
/// whole program. Decided from the reference's initializer (an
/// `ExprKind::Lit`, or a path resolving to a `static` / `const` item)
/// and carried on the StaticDie / MutableDie that ends the borrow, so
/// the arrow can say what the borrow was of instead of "what it borrows
/// from isn't shown".
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StaticLender {
    /// `"hi"`, `b"hi"`, `c"hi"`. `noun` names the kind of literal
    /// ("string literal", "byte string literal", "C string literal").
    Literal { noun: &'static str },
    /// `&GREETING` for a `static GREETING`: a borrow of the static item.
    Static(String),
    /// `GREETING` for a `static GREETING: &T`: a copy of the static's
    /// reference, so it borrows what the static points to, not the
    /// static itself.
    PointeeOfStatic(String),
    /// `C` for a `const C: &T`: same, for a constant. A constant has
    /// no address of its own; the data its reference points to is
    /// `'static`.
    PointeeOfConst(String),
    /// `&C` for a `const C` whose value has no destructor and no
    /// interior mutability: Rust promotes the borrowed copy to a
    /// `'static`.
    PromotedConst(String),
    /// A `ref` / `ref mut` binding out of a tuple-literal scrutinee's
    /// element (`(Some(ref mut s), _)` on `(p, q)`) borrows the
    /// temporary tuple, which has no column: the borrow's end is a
    /// plain end dot with no arrow (#658).
    TupleTemporary,
    /// Not a reference's lender: the end, where a `for` loop ends, of the
    /// borrow its iterator holds (`for c in s.chars()`; #868). `call` is
    /// the method that lent the variable (`chars`). The renderer says
    /// the variable is borrowed by the loop's iterator from that call to
    /// here (#871). Never drawn as an arrow.
    LoopIterator { call: String },
    /// Like `LoopIterator`, for a head written `&v` / `&mut v` whose
    /// loop variables borrow none of it (`for &y in &v`, `for _ in
    /// &v`; #885): only the loop's iterator holds the borrow. `lend` is
    /// the id of the borrow drawn on the `for` line, which the renderer
    /// also titles as the iterator's. Never drawn as an arrow.
    LoopHeadBorrow { lend: usize },
}

/// Whether the `&` / `&mut` of a pass-by-reference event was written in
/// the source or inserted by Rust. Drives the call dot's tooltip: without
/// a note, `println!("{}", s)` or `s.len()` reads like it moves `s`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ImplicitRef {
    /// Written (`f(&s)`, `(&s).len()`), or the argument already is a
    /// reference (`r.len()` with `r: &String`).
    No,
    /// A shared or mutable borrow supplied by a macro expansion.
    MacroArg { place: Option<String> },
    /// The compiler lowered this borrow as a formatting argument.
    FormatArg { place: Option<String> },
    /// A closure argument captures this place by reference.
    Capture { place: String, unique: bool, interior_mut: bool },
    /// A method receiver, with or without an implicit borrow: `s.len()` is
    /// `String::len(&s)`, `s.push_str(t)` is `String::push_str(&mut s, t)`.
    Receiver { autoref: bool, place: Option<String> },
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

impl StoredIn {
    /// Takes the later holders (all but the place) from `other`.
    pub fn set_holders(&mut self, other: &StoredIn) {
        self.1 = other.1.clone();
        self.2 = other.2.clone();
        self.3 = other.3;
        self.4 = other.4.clone();
        self.5 = other.5;
        self.6 = other.6.clone();
    }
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TiedInputs {
    pub reassigned: bool,
    pub count: usize,
    pub total: usize,
    pub nested: bool,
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

/// Where the tuple an `if let` / `match` scrutinee `(x, y)` builds is
/// dropped (#327), as its drop dot says. In edition 2024 an `if let`'s
/// scrutinee temporaries are dropped at the end of the if branch, or,
/// when the pattern doesn't match, before the else branch runs; a
/// `match`'s at the end of the statement holding the match.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TupleDropAt {
    /// At the end of the if branch (the dot is on its last line).
    IfEnd,
    /// The if branch leaves early (`return`, `break`, a panic), and
    /// the tuple is dropped then.
    IfExit,
    /// The pattern didn't match: before the else branch runs.
    Else,
    /// The pattern didn't match, and there is no else.
    NoElse,
    /// After this match arm, when the match ends.
    MatchArm,
    /// After this match arm, at the end of the statement the match is
    /// in (a later line than the match's end).
    MatchArmStmt,
    /// This match arm leaves the match early.
    MatchArmExit,
    /// Here, at the end of the match (a one-arm match, drawn inline).
    MatchHere,
    /// Only if the `?` here, inside the arm or if branch, returns early
    /// (#653).
    TryReturns,
}

/// What a reassignment of a struct or tuple whose parts were moved out
/// earlier drops of its previous value (#628), by part name: like the
/// scope end of such a struct (`event_dot_struct_partial_go_out_of_scope`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ReassignParts {
    pub(crate) empty: bool,
    pub(crate) previous_option: Option<crate::facts::PreviousOption>,
    /// Some dropped components have no column.
    pub other_drops: bool,
    pub flag: bool,
    pub box_parts: bool,
    pub box_has_allocation: bool,
    pub box_payload: Option<String>,
    /// Moved out on every path.
    pub moved: Vec<String>,
    /// Moved out on some paths only: dropped by a drop flag.
    pub maybe_moved: Vec<String>,
    /// Parts that only hold a value where they were given one again.
    pub refilled: Vec<String>,
    /// Leaf parts that still hold a value that needs drop.
    pub dropped: Vec<String>,
    /// Some of `maybe_moved` were moved by a `let` or-pattern (#597) or
    /// a let-chain's condition (#281), not a branch: "nothing above".
    pub by_cond: bool,
}

impl ReassignParts {
    pub(crate) fn drops_nothing(&self) -> bool {
        !self.box_parts && !self.other_drops && self.dropped.is_empty()
            && self.maybe_moved.is_empty() && self.refilled.is_empty()
    }
}

/// A variable whose value, or part of it (`rest`: the pattern moved
/// some of it out), is still in a scrutinee tuple when it's dropped.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TupleLeft {
    pub name: String,
    pub rest: bool,
    pub rc: Option<RcDrop>,
    /// An or-pattern arm whose alternatives take different parts of the
    /// tuple (`(Some(x), _) | (_, Some(x))`, #533): the names that may
    /// have taken some of this variable's value, depending on which
    /// alternative matched at run time. Empty otherwise.
    pub takers: Vec<String>,
}

/// Where an `ExternalEvent::LoopExitMove` happens.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MaybeMovedAt {
    /// The end of a loop. `nothing_above`: a move on the path to a
    /// `break` that isn't in a branch which then breaks (`loop {
    /// drop(s); if c { break; } s = … }`, #980), so a drop-flag text
    /// says "nothing above" moved it, not "no branch above". `kept`:
    /// other time rounds come back round with it holding a value (a
    /// bare `loop` whose body moves it on some time rounds only, left
    /// by a `break` before the move), so whether it holds one after the
    /// loop isn't down to whether something above moved it: as
    /// `LoopRound { kept: true }`, a drop flag's text says "only if it
    /// still holds it" (#1029).
    /// `carried`: a `break` that doesn't come after the move moves it
    /// itself (`break s`, #1504): with `definite`, every way out moves
    /// it, by then or by its value.
    Loop { nothing_above: bool, kept: bool, carried: bool, only_breaks: bool },
    /// An unnamed payload can be moved, so the whole binding is unusable.
    LoopPartial,
    /// The end of a labeled block (`'a: { … break 'a; … }`).
    /// `skipped`: the move is on the way to the block's end, and a
    /// `break` out of it before the move skips it (`'a: { if c { break
    /// 'a; } drop(s); }`, #1286); otherwise a `break` comes after it.
    /// `carried`: as for `Loop`.
    LabeledBlock { skipped: bool, carried: bool, runtime_only: bool },
    /// The start of the `else` branch (`path`: or the implicit empty
    /// one) of an `if` whose let-chain condition moves the variable in
    /// a part that a part which can be false comes after
    /// (`if let Some(a) = x && a.len() > 5`, #281), or of a later arm
    /// of a `match` whose guard moved it and then failed (#247). On that path the
    /// move has happened by the time the condition fails. `to`: where
    /// the condition moves it (variable or function names; empty when
    /// it has no name). `dropped`: the chain's bindings among `to` that
    /// are dropped when the condition fails (they hold what was moved
    /// and need drop). `how`: what the condition does to it (#579).
    ChainFail { to: Vec<String>, dropped: Vec<String>, path: FailPath, how: ChainFailHow },
    /// The end of a `while` loop whose condition moves the variable
    /// (`while let Some(x) = it.next() && { let w = s; … }`, `while
    /// let Some(c) = first(s)`, #968): the loop ends when the condition
    /// turns out false, which may be after that move. `to`, `dropped`,
    /// `how`: as for `ChainFail`. Like `ChainFail`, its drop flag reads
    /// "nothing above" moved it, not "no branch above".
    WhileCondFail { to: Vec<String>, dropped: Vec<String>, how: ChainFailHow },
    /// The start of a loop's body (#992), for a variable that holds its
    /// value where the loop starts but that the body may leave moved
    /// where the loop comes back round (a move further down, or before
    /// a `continue`, with no new value after it): until the body gives
    /// it a new value, it is maybe-moved (rustc: "value moved here, in
    /// previous iteration of loop"). The loop body is drawn once (#853),
    /// so this stands for the later times round.
    LoopHead,
    /// The end of a `while` / `for` loop with a `LoopHead` event for
    /// the variable: the loop can end (its condition false, its
    /// iterator done) after a time round that moved it (#992).
    /// `kept`: other time rounds leave it holding a value (or a branch
    /// above moved it before the loop, #1012), so whether it holds one
    /// after the loop isn't down to whether "something above" moved it:
    /// a drop flag's text says "only if it still holds one" (#1019).
    LoopRound { kept: bool },
}

/// Where a condition leads when it turns out false after an effect that
/// lasts (`MaybeMovedAt::ChainFail`, `ExternalEvent::ChainFailAssign`,
/// `ExternalEvent::ChainFailUse`).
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

/// A new reference a let-chain condition (or a match guard) assigned
/// before it failed (#603, #1068): see `ExternalEvent::OrAltBorrow`.
/// `rhs`: the assigned expression as written (`&s`, `first(&v)`,
/// `longest(&a, &b)`). `new`: how many of the event's `from` names are
/// lenders of that new reference; the rest are the lenders of the one
/// it held before.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChainRef {
    pub path: FailPath,
    pub rhs: String,
    pub new: usize,
    /// The new / old reference came from a call's result (`first(&v)`):
    /// it points into its lenders, not at them.
    pub new_via_call: bool,
    pub old_via_call: bool,
    /// What the old reference pointed to when that has no column (`let
    /// mut r: &str = "lit";`): not among `from`.
    pub old_static: Option<StaticLender>,
}

/// How a let-chain's condition moves a variable (`MaybeMovedAt::ChainFail`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ChainFailHow {
    /// Moves it (`let Some(a) = x`, `take(s)`).
    Move,
    /// Moves a projected value out of an enum variant.
    Payload(String),
    /// Moves out of the place it owns, written as the String: `*b` of a
    /// `Box` (#579).
    Out(String),
    /// Calls it, a closure that can only be called once (#579).
    Call,
    /// Moves it into the temporary that a literal scrutinee builds
    /// (`Some(o)`, `(a, 1)`), whose text this is, for a pattern that can
    /// fail to take apart (`if let Some(Some(x)) = Some(o) && ..`, #949).
    Literal(String),
    /// Gives it a new value when it may hold none (#603): `drop(z); if
    /// let Some(a) = y && { z = a; … }`. On the failing path it holds the
    /// new value or nothing (or, with `before: NoValueBefore::Maybe`,
    /// also its previous value): rustc rejects a use (E0382) and a drop
    /// flag decides what's dropped. Like a move, it can't be used.
    AssignNoValue { before: NoValueBefore },
    /// Gives it a new value, then moves it (#603): `{ z = a; true } &&
    /// take(z)`. On the failing path it holds its previous value or
    /// nothing. `place`: the write is to the place reached through it
    /// (`*b`), as written. `drops_old`: the write drops the old value.
    AssignThenMove { place: Option<String>, drops_old: bool, to: Vec<String> },
    /// Moves it, then gives it a new value (#603): `take(z) && { z = a;
    /// true }`. On the failing path it holds the new value or nothing,
    /// and with `old` (a part that can fail comes before the move) also
    /// possibly its previous value.
    MoveThenAssign { old: bool, to: Vec<String> },
}

/// Why a variable may hold no value where a condition gives it a new
/// one (`ChainFailHow::AssignNoValue`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NoValueBefore {
    /// It was moved before the condition (on this line, if known).
    Moved(Option<usize>),
    /// The condition's first part moved it (on this line, if known).
    MovedByCondition(Option<usize>),
    /// It was moved on some paths above only: it may still hold its
    /// previous value.
    Maybe,
}

impl ChainFailHow {
}

/// The `return`s directly in a loop body (not in an `if` / `match`
/// drawn as a branch) that can leave the function before a scope end is
/// reached (#1020). Their drops aren't drawn on their own rows: the loop
/// body is drawn inline, and it may not run. So the scope end, where the
/// drop is drawn, says it happens at the `return` instead: `always`, on
/// every path that gets that far (a variable of the loop body, whose
/// closing brace the body never reaches; or a scope end after a `loop`
/// that nothing breaks out of, which the code never reaches, #1041), or
/// `maybe`, if that `return` runs (a variable declared before the loop,
/// the loop's iterator).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct EarlyReturns {
    /// Lines of the `return`s where it is always dropped instead: at
    /// whichever of them runs.
    pub always: Vec<usize>,
    /// Lines of the `return`s where it is dropped if they run.
    pub maybe: Vec<usize>,
    /// With `always`: lines of the `?`s it is in scope at before those
    /// `return`s, any of which may return first and drop it there
    /// instead (#1044).
    pub tries: Vec<usize>,
    /// A scope end after a `loop` that nothing breaks out of and no
    /// `return` directly in it leaves (#1043), which the code never
    /// reaches: drawn instead at the loop's closing `}`, the last row
    /// the code reaches while the loop keeps running, where it ends the
    /// column without dropping anything (#1057).
    pub runs_on: Option<LoopRunsOn>,
    /// The scope end of a variable in scope at a call to
    /// `process::exit` (or `abort`), drawn at the call (#1172): the
    /// process ends there without running any destructor, so nothing is
    /// dropped. Names the call. Also at a call to a function of the
    /// user's that never returns and doesn't (always) panic (#1553).
    pub process_exit: Option<NoDropExit>,
}

/// A call that never returns and, unlike a panic, doesn't (or may not)
/// drop what is in scope (#1172, #1553).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NoDropExit {
    /// The function called, as the tooltip names it (`process::exit`,
    /// `spin`).
    pub call: String,
    pub how: NeverReturns,
}

/// How a call that never returns leaves (`NoDropExit`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NeverReturns {
    /// It ends the process (`process::exit`, `abort`, or a function
    /// of the user's every path of which calls one): no destructor runs.
    Exits,
    /// A function of the user's that loops forever (`loop {}`): the
    /// code after it never runs, and nothing is dropped.
    Spins,
    /// A function of the user's whose body doesn't settle how it never
    /// returns: it may panic (and unwind, dropping what is in scope),
    /// run forever or end the process.
    Unknown,
}

/// A variable still in scope while a `loop` that nothing breaks out of
/// keeps running, at the loop's closing `}` (#1057).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LoopRunsOn {
    /// What can leave the loop.
    pub exits: LoopExits,
    /// Whether the loop moves the variable (at one of its exits:
    /// `return g`), so it isn't always dropped there.
    pub moved: bool,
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

/// Where a `for` loop's iterator is dropped (#482, #592).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoopLeft {
    /// Where the loop ends.
    End,
    /// At a `return` inside the loop.
    Return,
    /// At a `break` out of the loop, or to an outer loop, leaving this one.
    Break,
    /// At a `?` inside the loop, if it returns early (#649).
    Try,
    /// At a `panic!()` inside the loop, as it unwinds (#649).
    Panic,
    /// At a `continue` to an outer loop, leaving this one.
    Continue,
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IteratorExhaustion {
    pub target: rustc_hir::HirId,
    pub closing_row: usize,
    pub loan: usize,
    pub edge: crate::facts::Occurrence,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SkippedHold {
    /// Loan ID and, if known, the lender and its last holder on the skip path.
    pub loans: BTreeMap<usize, Option<(String, String)>>,
    pub event: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallTiming { Direct, AfterArguments, Never, Skipped }

/// What a fn parameter's pattern leaves of the argument (#1181).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ParamRest {
    /// The function the parameter belongs to.
    pub fn_name: String,
    /// The parts of the argument the pattern leaves unbound that need
    /// drop, as field paths (`bio`, `1`, `inner.tag`). Empty: the
    /// pattern binds no name at all (`_: String`), and the whole
    /// argument is in a `(parameter)` column of its own (#1243).
    pub parts: Vec<String>,
}

/// A `ref` / `ref mut` binding in a by-value fn parameter's pattern
/// borrows the parameter value, which the function owns (#377).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OwnParam {
    /// The function the parameter belongs to.
    pub fn_name: String,
    /// `ref s: String` (the whole value) rather than `(ref a, b)`
    /// (part of it).
    pub whole: bool,
    /// The borrowed value's type needs drop: no column shows that drop
    /// (when `fn_name` returns), so the dot's tooltip states it.
    pub drops: bool,
}



#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TempMoveDisplay {
    pub value: crate::facts::TempValue,
    /// Empty for the whole pictured place, absent for mixed or unknown fields.
    pub field: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineState {
    ConditionalRemainder,
    Full,
    Gray,
    // Dashed segment of a variable that has no value yet on this
    // path: `let s;` before a branch assigns it, or the
    // `let s = if … { … }` binding before its branch produces a value
    // (#234). Converts back to OutOfScope.
    Uninit,
    // The reference slot is initialized but carries no live borrow.
    ReferenceEnded,
}

// A State is a description of a ResourceAccessPoint IMMEDIATELY AFTER a specific line.
// We think of this as what read/write access we have to its resource.
#[derive(Clone, Debug)]
pub enum State {
    // The viable is no longer in the scope after this line.
    OutOfScope,
    // The resource is transferred on this line or before this line,
    // thus it is impossible to access this variable anymore.
    ResourceMoved {
        move_to: ResourceTy,
        move_at_line: usize,
        // The value was dropped by `ManuallyDrop::drop` rather than
        // moved anywhere (`move_to` is then Anonymous).
        dropped_by_hand: bool
    },
    // This ResourceAccessPoint is the unique object that holds the ownership to the underlying resource.
    FullPrivilege {
        s: LineState
    },
    // More than one ResourceAccessPoint has access to the underlying resource
    // This means that it is not possible to create a mutable reference
    // on the next line.
    // About borrow_count: this value is at least one at any time.
    //      When the first static reference of this ResourceAccessPoint is created,
    //          this value is set to 1;
    //      When a new static reference is borrowed from this variable, increment by 1;
    //      When a static reference goes out of scope, decrement this value by 1;
    //      When a decrement happens while the borrow_count is 1, the state becomes
    //          FullPrivilege once again.
    PartialPrivilege {
        s: LineState
    },
    // temporarily no read or write access right to the resource, but eventually
    // the privilege will come back. Occurs when mutably borrowed
    RevokedPrivilege {
        to: ResourceTy,
        borrow_to: ResourceTy,
        prev_state: Box<State>
    },
    // A ManuallyDrop wrapper whose initialized storage may still contain
    // extracted contents. Its ordinary borrow state supplies the line style.
    ManuallyTaken { wrapper: Box<State> },
}

impl std::fmt::Display for State {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> Result {
        match self {
            State::OutOfScope => write!(f, "OutOfScope"),
            State::ResourceMoved { .. } => write!(f, "ResourceMoved"),
            State::FullPrivilege { .. } => write!(f, "FullPrivilege"),
            State::PartialPrivilege { .. } => write!(f, "PartialPrivilege"),
            State::RevokedPrivilege { .. } => write!(f, "RevokedPrivilege"),
            State::ManuallyTaken { .. } => write!(f, "ManuallyTaken"),
        }
    }
}


// Whether `rty` is an owner (`i32`, a Copy struct or field, or a non-Copy
// one with nothing to drop), whose tooltips say "value" rather than
// "resource" (#274, #484). A `*r`
// place isn't: what it holds belongs to r's lender.
pub(crate) fn holds_copy_value(rty: &ResourceTy) -> bool {
    lender_holds_value(rty)
        // A borrow from / returned to a reference r (or `*r`) is of
        // what r points to (#313), a value if that's Copy (#312).
        || matches!(rty, ResourceTy::Value(r) | ResourceTy::Deref(r) if r.points_to_copy())
}

// Whether the lender `rty` of a borrow holds a "value" (#274, #484): an
// owner of a Copy type or one with nothing to drop, or such a field
// reached through a reference (`&self.n` with `n: usize`, #1100).
pub(crate) fn lender_holds_value(rty: &ResourceTy) -> bool {
    matches!(rty, ResourceTy::Value(r) if r.holds_value())
        || matches!(rty, ResourceTy::DerefField(_, _, _, FieldHolds { value: true }))
}


impl State {
    pub fn print_message_with_name(&self, my_name: &String) -> String {
        match self {
            State::OutOfScope => {
                hover_messages::state_out_of_scope(my_name)
            }
            State::ResourceMoved{ dropped_by_hand: true, .. } => {
                hover_messages::state_dropped_by_hand(my_name)
            }
            State::ResourceMoved{ move_at_line: _, .. } => {
                hover_messages::state_resource_moved(my_name)
            }
            State::FullPrivilege { s: LineState::ConditionalRemainder } => hover_messages::temporary_alternative_remainder(my_name),
            State::FullPrivilege { s: LineState::Uninit } => {
                hover_messages::state_uninitialized(my_name)
            }
            State::FullPrivilege { s: LineState::ReferenceEnded } => {
                hover_messages::state_ref_without_live_borrow(my_name)
            }
            State::FullPrivilege {..}=> {
                hover_messages::state_full_privilege(my_name)
            }
            State::PartialPrivilege { .. } => {
                hover_messages::state_partial_privilege(my_name, false)
            }
            State::RevokedPrivilege { to: _, borrow_to: _, prev_state: _} => {
                hover_messages::state_resource_revoked(my_name)
            }
            State::ManuallyTaken { .. } => hover_messages::state_manually_taken(my_name, "value", true, false),
        }
    }
}

impl PartialEq for State {
    fn eq(&self, other: &State) -> bool {
        match (self, other) {
            (State::OutOfScope, State::OutOfScope) => true,
            (State::PartialPrivilege { s }, State::PartialPrivilege { s: s2 }) => s == s2,
            (State::FullPrivilege { s }, State::FullPrivilege { s: s2 }) => s == s2,
            (State::RevokedPrivilege { .. }, State::RevokedPrivilege { .. }) => true,
            (State::ResourceMoved { .. }, State::ResourceMoved { .. }) => true,
            (State::ManuallyTaken { wrapper: a }, State::ManuallyTaken { wrapper: b }) => a == b
                || matches!((a.as_ref(), b.as_ref()), (State::RevokedPrivilege { .. }, State::RevokedPrivilege { .. })),
            _ => false
        }
    }
}

impl Eq for State {}


/// Why a `let x;` local may have no value where it's assigned, so that
/// a drop flag decides whether the assignment drops an old value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InitBy {
    /// Only some branches of a conditional above assigned it (#244).
    Branch,
    /// A loop above assigns it, but may have ended before doing so
    /// (#786).
    Loop,
    /// The assignment is in a loop body and x had no value before the
    /// loop: the first time round it initializes x, later times round
    /// it drops what an earlier iteration assigned, if x still holds it
    /// (#786).
    EarlierIteration,
    /// The first thing the body of a loop inside another loop does to
    /// a variable declared before the outer one, which only may hold a
    /// value where the inner loop is entered (a branch above moved it
    /// on some paths): as `EarlierIteration` with `maybe_moved` (#1012),
    /// but a run of the inner loop may follow an earlier one, so its
    /// first time round isn't only after the branch (#1019). `moves`:
    /// the loops may also move it, so only "if it still holds one" is
    /// sure.
    OuterLoop { moves: bool },
    /// An assignment in a loop's body to a variable that rustc says
    /// only may hold a value here (#1027): a loop above, inside this
    /// one, may have ended before giving it a value (`if c { drop(s); }
    /// for … { while … { s = …; } s = …; }`), drawn as a `LoopMaybeInit`
    /// with `nested` at that loop's end (#1032). Only a drop flag knows.
    DropFlag,
    /// Replacement depends on initialization, with no proved runtime flag.
    IfInitialized,
    /// As `EarlierIteration` with `maybe_moved`, in a loop that never
    /// comes back round (every pass leaves it, #1467): the old value is
    /// dropped only if no branch above moved it, and the loop may end
    /// before the assignment runs (a `while` / `for` whose body doesn't
    /// run, a `break` before it): then the old value, if any, is still
    /// there after the loop (a `LoopMaybeInit` at its end says so).
    FirstPass,
}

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
        locals: Vec<u64>,
        nested: Vec<(usize, usize)>,
        text: String,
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

/// The RAPs of `raps` in declaration order: by RAP hash (assigned from
/// a counter as the visitor registers each RAP, so it follows the
/// source), then by name.
///
/// Use this instead of iterating a `HashSet`/`HashMap` of RAPs directly
/// whenever the loop emits events or assigns event ids: std's hash
/// collections iterate in a per-process random order, so the plugin's
/// output would differ from run to run (#211).
pub fn in_decl_order<'a>(raps: impl IntoIterator<Item = &'a ResourceAccessPoint>) -> Vec<&'a ResourceAccessPoint> {
    let mut v: Vec<&ResourceAccessPoint> = raps.into_iter().collect();
    v.sort_by(|a, b| ResourceAccessPoint::hash(a).cmp(ResourceAccessPoint::hash(b)).then_with(|| a.name().cmp(b.name())));
    v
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
