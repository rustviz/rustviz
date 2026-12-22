use super::*;

/// A route attached to a particular painted terminal. Only the drawing
/// adapter can propose one. The verifier must still recover the actual
/// written exit, normal path and end of this local independently.
pub(super) struct ExitDot {
    pub(super) node: usize,
    pub(super) domain: Domain,
    pub(super) subject: PlaceId,
    pub(super) anchor: Location,
    pub(super) line: usize,
    pub(super) hir: rustc_hir::HirId,
    pub(super) kind: ExitCause,
    pub(super) own: BTreeSet<Location>,
    pub(super) tail: BTreeSet<Location>,
    pub(super) departures: Vec<(Location, Location)>,
    pub(super) copy: bool,
    pub(super) other: Option<Box<ExitDot>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) enum ExitCause {
    Return,
    Question,
    Break,
    Continue,
    DivergingCall,
}

#[derive(Serialize)]
pub(super) struct BoundExit {
    pub(super) site: u32,
    #[serde(serialize_with = "location")]
    pub(super) anchor: Location,
    pub(super) kind: ExitCause,
    pub(super) line: usize,
    #[serde(serialize_with = "location")]
    pub(super) departure: Location,
    #[serde(serialize_with = "location")]
    pub(super) end: Location,
    pub(super) parameter: bool,
    pub(super) trigger: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) other: Option<Box<BoundExit>>,
}
