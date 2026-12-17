//! Values at a compiler cut and histories used in the drawing.
//! An empty place may have been moved on one path and never assigned
//! on another. Conversely, a move on every executing arm can leave a
//! value on an imaginary borrow-check edge. Keep both answers.
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Availability {
    Whole,
    Partial,
    Conditional,
    Empty,
}

/// Why a column is empty on some incoming path. A checked-only
/// move precludes a use, without implying that execution moved it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EmptyCause {
    Moved,
    Unassigned,
    Imaginary,
}

impl EmptyCause {
    /// A join can be explained by a single cause only if paths agree.
    pub(crate) fn single(moved: bool, unassigned: bool) -> Option<Self> {
        match (moved, unassigned) {
            (true, false) => Some(Self::Moved),
            (false, true) => Some(Self::Unassigned),
            _ => None,
        }
    }
}

/// A column's value on a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Init {
    Own,
    Moved,
    /// Moved or unassigned on some paths only.
    Maybe,
    /// Some fields moved out (`parts` says which).
    Partly,
    Unassigned,
    /// Drawing-only boundary for a path that cannot rejoin. This
    /// marker makes no claim that the destructor ran.
    #[serde(rename = "dropped")]
    Departed,
}

impl Init {
    pub(crate) fn has_value(self) -> bool {
        matches!(self, Init::Own | Init::Partly | Init::Maybe)
    }

    pub(crate) fn definitely_present(self) -> bool {
        matches!(self, Init::Own | Init::Partly)
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Init::Own => "own",
            Init::Moved => "moved",
            Init::Maybe => "maybe",
            Init::Partly => "partly",
            Init::Unassigned => "unassigned",
            Init::Departed => "dropped",
        }
    }
}

impl std::fmt::Display for Init {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
