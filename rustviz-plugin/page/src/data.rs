//! The page's column and endpoint types. A body number is local to
//! one figure. Two bodies can use the same local numbers and names.
use crate::rows::{ModelRow, SvgRows};
use rustviz_words::Place;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize)]
pub struct BodyId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct FunctionStart {
    pub body: BodyId,
    pub line: ModelRow,
}

#[derive(Debug, Default, Serialize)]
pub struct Columns {
    pub timelines: BTreeMap<u64, Timeline>,
    /// Disambiguation for same-label columns in the exported checks.
    pub aliases: BTreeMap<u64, String>,
    /// All places represented by a column, including guard bindings.
    pub places: BTreeMap<u64, (BodyId, Vec<Place>)>,
}

pub static LINE_SPACE: i64 = 30;
/// Baseline y of the first code row. Both panels hang off this one value
/// (the code rows, the timeline's row grid, its column-label row and the
/// default struct box), so they stay aligned. The one-line caption sits
/// one caption-line (20px) above it.
pub const FIRST_ROW_Y: i64 = 70;
/// Where the first row used to sit, under the old two-line caption.
pub const OLD_FIRST_ROW_Y: i64 = 90;

/// The three column shapes used by layout. Shared and exclusive
/// references have the same label width and grouping rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ColumnKind {
    Value,
    Reference,
    Static,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ResourceAccessPoint {
    Column {
        name: String,
        hash: u64,
        kind: ColumnKind,
        /// None for a standalone column. The group's id is its root's id.
        group: Option<u64>,
    },
    Function(Function),
}

#[derive(Clone, Hash, PartialEq, Eq, Debug, Serialize)]
pub struct Function {
    pub name: String,
    pub hash: u64,
}

/// Either a registered endpoint or one with no column.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ResourceTy {
    Anonymous, // an anonymous resource holder
    Caller,    // For expressing relationship between return expr and fn
    Value(ResourceAccessPoint),
}

impl ResourceTy {
    pub fn hash(&self) -> &u64 {
        match self {
            ResourceTy::Caller | ResourceTy::Anonymous => &u64::MAX,
            ResourceTy::Value(r) => r.hash(),
        }
    }

    pub fn extract_rap(&self) -> Option<&ResourceAccessPoint> {
        match self {
            ResourceTy::Anonymous | ResourceTy::Caller => None,
            ResourceTy::Value(r) => Some(r),
        }
    }
}

/// An arrow between two resolved endpoints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GivenArrow {
    InitParam {
        param: ResourceAccessPoint,
        id: usize,
    },
    Copy {
        from: ResourceTy,
        to: ResourceTy,
        id: usize,
    },
    Move {
        from: ResourceTy,
        to: ResourceTy,
        id: usize,
    },
    StaticBorrow {
        from: ResourceTy,
        to: ResourceTy,
        id: usize,
    },
    MutableBorrow {
        from: ResourceTy,
        to: ResourceTy,
        id: usize,
    },
    PassByStaticReference {
        from: ResourceTy,
        to: ResourceTy,
        id: usize,
    },
    PassByMutableReference {
        from: ResourceTy,
        to: ResourceTy,
        id: usize,
    },
    StaticDie {
        from: ResourceTy,
        to: ResourceTy,
        id: usize,
    },
    MutableDie {
        from: ResourceTy,
        to: ResourceTy,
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
}

impl ResourceAccessPoint {
    pub fn hash(&self) -> &u64 {
        match self {
            Self::Column { hash, .. } | Self::Function(Function { hash, .. }) => hash,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Column { name, .. } | Self::Function(Function { name, .. }) => name,
        }
    }

    pub fn is_ref(&self) -> bool {
        matches!(
            self,
            Self::Column {
                kind: ColumnKind::Reference,
                ..
            }
        )
    }

    pub fn is_static(&self) -> bool {
        matches!(
            self,
            Self::Column {
                kind: ColumnKind::Static,
                ..
            }
        )
    }

    pub fn is_fn(&self) -> bool {
        matches!(self, Self::Function(_))
    }

    fn group(&self) -> Option<u64> {
        match self {
            Self::Column { group, .. } => *group,
            Self::Function(_) => None,
        }
    }

    pub fn is_struct_group(&self) -> bool {
        self.group().is_some()
    }
    pub fn is_member(&self) -> bool {
        self.group().is_some_and(|id| id != *self.hash())
    }
    pub fn get_owner(&self) -> u64 {
        self.group().unwrap_or(*self.hash())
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    // This ResourceAccessPoint is the unique object that holds the ownership to the underlying resource.
    FullPrivilege { s: LineState },
    // More than one ResourceAccessPoint has access to the underlying resource
    // This means that it is not possible to create a mutable reference
    // on the next line.
    PartialPrivilege { s: LineState },
    // temporarily no read or write access right to the resource, but eventually
    // the privilege will come back. Occurs when mutably borrowed
    RevokedPrivilege,
}

impl std::fmt::Display for State {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            State::FullPrivilege { .. } => write!(f, "FullPrivilege"),
            State::PartialPrivilege { .. } => write!(f, "PartialPrivilege"),
            State::RevokedPrivilege => write!(f, "RevokedPrivilege"),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Timeline {
    /// Start of this body, independent of header placement.
    pub start: FunctionStart,
    /// Enclosing function for closures drawn alongside their parent.
    pub header: ModelRow,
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

/// Only the renderer shifts header rows and computes the raised set.
#[derive(Debug, Default)]
pub struct VisualizationData {
    pub timelines: BTreeMap<u64, Timeline>,
    pub fn_start_lines: HashMap<u64, usize>,
    /// Each SVG row's model row and code-panel line (`svg_rows`).
    pub rows: Option<SvgRows>,

    /// Columns (rap.hash()) of fns whose column headers go two rows above
    /// the signature instead of one, set by `render_svg`: a conditional
    /// whose arms share the signature's line (`fn pick(x, y) -> &str { if
    /// … { x } else { y } }`) forks a row above it, on the row the headers
    /// sit on (#1342).
    pub raised_headers: HashSet<u64>,
}

impl VisualizationData {
    pub fn new(timelines: BTreeMap<u64, Timeline>) -> Self {
        let fn_start_lines = timelines.iter().map(|(&id, t)| (id, t.header.0)).collect();
        Self {
            timelines,
            fn_start_lines,
            ..Self::default()
        }
    }
    /// Each SVG row's model row and code-panel line. `render_svg` sets
    /// them once the code panel is laid out, before anything on the
    /// timeline is drawn, and `render_timeline_panel` draws nothing
    /// without them, so every drawing step has them.
    pub fn svg_rows(&self) -> &SvgRows {
        self.rows
            .as_ref()
            .expect("the timeline is drawn after the code panel is laid out")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_field_is_a_distinct_endpoint_in_its_parents_header() {
        let column = |hash, kind| ResourceAccessPoint::Column {
            name: format!("c{hash}"),
            hash,
            kind,
            group: Some(4),
        };
        let parent = column(4, ColumnKind::Value);
        let field = column(5, ColumnKind::Reference);
        assert_ne!(parent.hash(), field.hash());
        assert!(parent.is_struct_group() && !parent.is_member());
        assert!(field.is_member() && field.is_ref());
        assert_eq!(field.get_owner(), *parent.hash());
        assert_eq!(serde_json::to_value(&field).unwrap()["Column"]["group"], 4);
    }

    #[test]
    fn an_inline_header_keeps_the_childs_body_and_source_row() {
        let mut columns = Columns::default();
        let start = FunctionStart {
            body: BodyId(6),
            line: ModelRow(11),
        };
        let resource_access_point = ResourceAccessPoint::Column {
            name: "n".into(),
            hash: 7,
            kind: ColumnKind::Value,
            group: None,
        };
        columns.timelines.insert(
            7,
            Timeline {
                start,
                header: ModelRow(3),
                resource_access_point,
            },
        );
        columns.places.insert(
            7,
            (
                start.body,
                vec![Place {
                    local: 2,
                    projection: vec![],
                }],
            ),
        );
        let value = serde_json::to_value(&columns).unwrap();
        assert_eq!(value["places"]["7"][0], 6);
        assert_eq!(value["places"]["7"][1][0]["local"], 2);
        let vd = VisualizationData::new(columns.timelines);
        assert_eq!(vd.timelines[&7].start, start);
        assert_eq!(vd.fn_start_lines[&7], 3);
    }
}
