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
    pub name: String,
    pub hash: u64,
    /// True iff this column is a `static` item the function uses (#690):
    /// it exists before the function runs and is never dropped.
    pub is_static: bool,
    pub static_def: Option<rustc_hir::def_id::DefId>,
}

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
    pub name: String,
    pub hash: u64,
    pub owner: u64,
    pub is_member: bool,
}

// a reference of type &mut T
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct MutRef {         // let (mut) r1 = &mut a;
    pub name: String,
    pub hash: u64,
    /// Hash of the parent struct when this ref is a struct field
    /// (e.g. `Excerpt { p: &mut x }` makes p a MutRef whose
    /// member_of is Excerpt's hash). None for free-standing refs.
    pub member_of: Option<u64>,
}

// a reference of type & T

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct StaticRef {                // let (mut) r1 = & a;
    pub name: String,
    pub hash: u64,
    /// Same as MutRef::member_of — set when this ref is a struct
    /// field. Lets the layout pass include it in the parent's
    /// bounding box.
    pub member_of: Option<u64>,
}

#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub struct Function {
    pub name: String,
    pub hash: u64,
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

    pub fn is_ref(&self) -> bool {
        match self {
            ResourceAccessPoint::MutRef(_) | ResourceAccessPoint::StaticRef(_) => true,
            _ => false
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
}

impl std::fmt::Display for State {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> Result {
        match self {
            State::FullPrivilege { .. } => write!(f, "FullPrivilege"),
            State::PartialPrivilege { .. } => write!(f, "PartialPrivilege"),
            State::RevokedPrivilege => write!(f, "RevokedPrivilege"),
        }
    }
}

impl PartialEq for State {
    fn eq(&self, other: &State) -> bool {
        match (self, other) {
            (State::PartialPrivilege { s }, State::PartialPrivilege { s: s2 }) => s == s2,
            (State::FullPrivilege { s }, State::FullPrivilege { s: s2 }) => s == s2,
            (State::RevokedPrivilege, State::RevokedPrivilege) => true,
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
    pub fn_source_lines: HashMap<u64, crate::body_columns::FunctionStart>,


    /// Each SVG row's model row and code-panel line (`svg_rows`).
    pub rows: Option<crate::row_space::SvgRows>,

    /// Columns (rap.hash()) of fns whose column headers go two rows above
    /// the signature instead of one, set by `render_svg`: a conditional
    /// whose arms share the signature's line (`fn pick(x, y) -> &str { if
    /// … { x } else { y } }`) forks a row above it, on the row the headers
    /// sit on (#1342).
    pub raised_headers: HashSet<u64>,

    /// Walk-free column & call RAP index (Layer 2: replaces walk reads of
    /// `row_layout.{column_places, synthetic_places, call_raps, callee_raps, macro_raps}`
    /// and walk `binding_columns` for `timeline_panel` / `single`).
    pub column_places: BTreeMap<u64, Vec<crate::checker::PlaceId>>,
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

impl Visualizable for VisualizationData {
    fn get_name_from_hash(&self, hash: &u64) -> Option<String> {
        self.timelines.get(hash).map(|t| t.resource_access_point.name().clone())
    }
}
