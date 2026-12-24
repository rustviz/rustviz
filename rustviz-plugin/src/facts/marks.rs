//! The marks of a drawn page, as a typed list. Whoever draws a page fills
//! it; whoever writes about the page reads it. The SVG is printed from the
//! same values and is never read back.
//!
//! A mark says what it stands for in the compiler's terms: events by their
//! identity (`EffectId`), points of the control-flow graph
//! (`SegmentPoint`), places (`PlaceId`). Names and row numbers are there to
//! be shown, never to find something by.
//!
//! Nothing here knows how a page is drawn. The present renderer fills the
//! list in `svg_frontend::rv_attrs::finalize`.
use super::effects::EffectId;
use super::{PlaceId, SegmentPoint};
use crate::row_space::ModelRow;
use rustc_middle::mir::Location;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum MarkKind {
    Dot,
    /// A piece of a column's line: one state, from one mark to the next.
    Line { beside: bool },
    /// The bar where a path ends that never comes back to the others.
    StopBar,
    /// A reference's bracket, along the stretch on which it is in use.
    Bracket,
    Arrow,
    /// The ƒ on a column: a call that uses the value there.
    Call,
    /// The ƒ at an arrow's end: the call the arrow leads to or comes from.
    Function,
    Header,
    /// A static, written beside the last column.
    Static,
    /// The frame around a closure's body.
    Frame,
    /// A row of the code panel.
    CodeLine,
    /// A name in the code panel, from one byte of its line to another. It
    /// lights up what it stands on, if that has a mark.
    CodeWord { from: usize, to: usize },
}

/// A variable's column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Column {
    /// Its number on this page (its color, and `data-hash`).
    pub hash: u64,
    /// The function it belongs to (its `DefIndex`), and the places it
    /// shows. No place: the page has a column the facts know nothing of.
    pub body: Option<u32>,
    pub places: Vec<PlaceId>,
    /// The name its header shows. Two columns can have the same.
    pub label: String,
}

/// Where a mark stands, or where an arrow starts or ends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum End {
    Column(Column),
    /// A function that is called, by its name.
    Function(String),
    /// The function's caller.
    Caller,
    /// The value a `return` hands over, where it has no column.
    Returned,
    /// A value without a column.
    Unnamed,
    Static(String),
    /// What the frame of a closure's body is called.
    Frame(String),
}

impl End {
    pub(crate) fn column(&self) -> Option<&Column> {
        match self { End::Column(c) => Some(c), _ => None }
    }
}

/// A point of the graph a mark is drawn at. An `Edge` joins two blocks;
/// between two statements of one block, the point is `After` the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Cut {
    pub at: SegmentPoint,
    /// The source row it is drawn on.
    pub row: usize,
}

/// The points of a mark. All stretches of one line share a table: each has
/// those of some of its rows. (A line down a long function has thousands.)
#[derive(Clone, Debug, Default)]
pub(crate) struct Cuts { all: std::rc::Rc<CutTable>, rows: CutRows }
#[derive(Debug, Default)]
pub(crate) struct CutTable { list: Vec<Cut>, by_row: std::collections::BTreeMap<usize, Vec<u32>> }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum CutRows {
    #[default]
    All,
    /// On this row. (`None`: on none.)
    On(Option<usize>),
    /// Above `end` or on `top`, but not on `not`.
    Others { not: Option<usize>, end: usize, top: usize },
}
impl CutTable {
    pub(crate) fn new(list: Vec<Cut>) -> std::rc::Rc<Self> {
        let mut by_row: std::collections::BTreeMap<usize, Vec<u32>> = Default::default();
        for (i, c) in list.iter().enumerate() { by_row.entry(c.row).or_default().push(i as u32); }
        std::rc::Rc::new(CutTable { list, by_row })
    }
    pub(crate) fn on_row(&self, row: usize) -> impl Iterator<Item = &Cut> { self.by_row.get(&row).into_iter().flatten().map(|i| &self.list[*i as usize]) }
    pub(crate) fn at(&self, i: usize) -> SegmentPoint { self.list[i].at }
    /// Those of a stretch from `top` to `end`, by their places in the list:
    /// what leaves its rows; where nothing does, what came down to it.
    pub(crate) fn beside(&self, top: usize, end: usize) -> Vec<usize> {
        let mut all: Vec<usize> = self.by_row.range(top..end.max(top + 1)).flat_map(|(_, l)| l).map(|i| *i as usize).collect();
        if all.is_empty() { all = self.by_row.range(..=top).next_back().into_iter().flat_map(|(_, l)| l).map(|i| *i as usize).collect(); }
        all.sort_unstable();
        all
    }
    /// The last one on the lowest row.
    pub(crate) fn lowest(&self) -> Option<&Cut> { self.by_row.last_key_value().and_then(|(_, l)| l.last()).map(|i| &self.list[*i as usize]) }
}
impl Cuts {
    /// Those a stretch from `top` to `end` starts with, and the others it
    /// passes: it starts with what leaves its first row; where nothing does,
    /// with what came down to it.
    pub(crate) fn stretch(all: &std::rc::Rc<CutTable>, top: usize, end: usize) -> (Cuts, Cuts) {
        let above = all.by_row.range(..=top).next_back().map(|r| *r.0);
        (Cuts { all: all.clone(), rows: CutRows::On(above) }, Cuts { all: all.clone(), rows: CutRows::Others { not: above, end, top } })
    }
    fn has(&self, row: usize) -> bool {
        match self.rows { CutRows::All => true, CutRows::On(r) => r == Some(row), CutRows::Others { not, end, top } => (row < end || row == top) && Some(row) != not }
    }
    /// In the order of the graph's edges.
    pub(crate) fn iter(&self) -> Box<dyn Iterator<Item = &Cut> + '_> {
        match self.rows {
            CutRows::All => Box::new(self.all.list.iter()),
            CutRows::On(r) => Box::new(r.into_iter().flat_map(|r| self.all.on_row(r))),
            CutRows::Others { .. } => Box::new(self.all.list.iter().filter(|c| self.has(c.row))),
        }
    }
    pub(crate) fn is_empty(&self) -> bool { !self.all.by_row.keys().any(|r| self.has(*r)) }
}
impl From<Vec<Cut>> for Cuts { fn from(list: Vec<Cut>) -> Self { Cuts { all: CutTable::new(list), rows: CutRows::All } } }
impl PartialEq for Cuts { fn eq(&self, other: &Self) -> bool { std::rc::Rc::ptr_eq(&self.all, &other.all) && self.rows == other.rows || self.iter().eq(other.iter()) } }
impl Eq for Cuts {}
impl serde::Serialize for Cuts { fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.collect_seq(self.iter()) } }
impl<'a> IntoIterator for &'a Cuts { type Item = &'a Cut; type IntoIter = Box<dyn Iterator<Item = &'a Cut> + 'a>; fn into_iter(self) -> Self::IntoIter { self.iter() } }

/// One arm of a branch: the branch by its HIR id within the body's owner
/// (`SourceArm::branch.local_id`), the arm by its index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Arm {
    pub branch: u32,
    pub index: usize,
}

/// The part of the graph a mark stands for. A dot has only `on`; a line
/// comes `from` a point, passes others (`on`), and goes `to` one; an arrow
/// has its two ends.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Path {
    /// The arms it is in where a branch divides its column, outer first.
    pub arms: Vec<Arm>,
    pub from: Cuts,
    pub on: Cuts,
    pub to: Vec<Cut>,
}

/// What a line shows of its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Shows {
    /// It can be read and changed as its declaration allows.
    All,
    /// It is lent out to be read.
    ReadOnly,
    /// It is lent out to be changed.
    Lent,
    /// There is no value one could use.
    NoValue,
    /// A part of it was moved out, the rest is there.
    Partly,
    /// It has its value, but rustc refuses any use of it: what it borrows
    /// was moved, dropped or changed.
    Refused,
    /// It has its value, but rustc refuses any use of it: code that never
    /// runs would have moved it out, or would have given it no value, and the
    /// borrow checker counts that code.
    CountedGone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LineState {
    pub shows: Shows,
    /// The rows beside it run another path's code: this path waits.
    pub waits: bool,
    /// Whether any path that runs goes along it. (One that never runs is
    /// drawn pale.)
    pub runs: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Asked { pub place: PlaceId, pub at: SegmentPoint }

/// A move that took a value: the variable's, or this part of it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Gone {
    pub place: PlaceId,
    #[serde(serialize_with = "crate::facts::schema::location")]
    pub at: Location,
}

/// A loan that a line shows: one that restricts the value, or, on a refused
/// line, one the value itself holds and that something came in the way of.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Because {
    /// The loan by rustc's number (`BorrowIndex`) in this body.
    pub loan: usize,
    /// Where it is made, and whether it is a `&mut`. (Until the call a
    /// two-phase `&mut` is for, it only keeps the place from being changed.)
    #[serde(serialize_with = "crate::facts::schema::location")]
    pub made: Location,
    pub mutable: bool,
    /// What is lent: the line's place, a part of it, or what it is a part of.
    pub lent: PlaceId,
    /// The columns that have it there and are still used. (On a refused line
    /// the line's own column has it; it isn't listed.)
    pub holders: Vec<PlaceId>,
    /// The instruction that moved, dropped or changed what is lent.
    #[serde(serialize_with = "crate::facts::schema::optional_location")]
    pub against: Option<Location>,
}

/// Why an arrow is drawn: the one thing it shows. Whoever decides to draw it
/// says so there (`graph_lines::arrows`), and its text says this and nothing
/// else. What happens at several places has one entry for each: the branches of
/// a `let` share an arrow, and so do two loans of one place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Reason {
    /// A value goes from one end to the other. A call's result, too: it starts
    /// at the call.
    Goes { copied: bool, each: Vec<Goes> },
    /// The same, but what arrives isn't what left: a `for` hands it out on each
    /// pass, a `?` takes it out of its `Ok`.
    Arrives { copied: bool, each: Vec<Goes> },
    /// One end lends to the other, or hands on a loan it has. (`arrives`: on
    /// each pass of a loop anew.)
    Lent { mutable: bool, arrives: bool, each: Vec<Lent> },
    /// A loan ends: `out` is its holder's last use, `into` where it ends.
    Back { mutable: bool, each: Vec<Lent> },
    /// A parameter gets its value from the caller.
    Given,
    /// The caller gets a value that no column and no call stands for: made at
    /// these places. (`early`: a `?` that fails gives it.)
    Returned { early: bool, each: Vec<Return> },
}

/// Where a value is handed to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Return { #[serde(serialize_with = "crate::facts::schema::location")] pub at: Location }

/// One loan, or a `&` that is only passed on (`loan`: none), on its way along
/// an arrow: where it leaves, and where it arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Lent {
    /// By rustc's number (`BorrowIndex`).
    pub loan: Option<usize>,
    #[serde(serialize_with = "crate::facts::schema::location")]
    pub out: Location,
    #[serde(serialize_with = "crate::facts::schema::location")]
    pub into: Location,
}

/// A value that goes along an arrow: where it is before that (a temporary's
/// place too), and the instruction that takes it from there. (Of `v[i]` the one
/// that takes the element; of what a call makes, the call.) `into`: the one it
/// arrives with, and what it becomes there, if that has a place. `part`: it
/// becomes only a part of what the arrow leads to (`Some(String::from(..))`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Goes {
    pub place: PlaceId,
    #[serde(serialize_with = "crate::facts::schema::location")]
    pub at: Location,
    #[serde(serialize_with = "crate::facts::schema::location")]
    pub into: Location,
    pub becomes: Option<PlaceId>,
    pub part: bool,
}

/// What a dot shows that no statement of the MIR does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Without {
    /// A parameter has its value when the function starts.
    ParameterArrives,
    /// A field's value is ready before its struct is.
    FieldReady,
    /// The variable's scope ends.
    ScopeEnds,
    /// A pattern's variable can be read by its guard; it gets its value
    /// only after that.
    GuardReads,
    /// A `match`, `if let` or `let … else` looks at it.
    Tested,
    /// Its path ends here, that of others goes on (a `return`, a `break`).
    PathEnds,
    /// The same, while the line of the others goes on: the tick beside the dot.
    Tick,
    /// A call that never comes back ends the path.
    NeverReturns,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Mark {
    pub kind: MarkKind,
    /// The function it is about (its `DefIndex`), if the drawing knows it.
    pub body: Option<u32>,
    /// The column it stands on; for an arrow, where it starts.
    pub on: Option<End>,
    /// Where an arrow leads.
    pub to: Option<End>,
    /// The first and the last source row it is drawn on.
    pub rows: Option<(ModelRow, ModelRow)>,
    pub events: Vec<EffectId>,
    pub path: Path,
    pub state: Option<LineState>,
    /// Where a line's state was asked: the place (a column can stand for
    /// several variables of one name), and a point of the line. The state
    /// holds on all of the line. For a dot: a point right below it, or right
    /// above it if no line goes on.
    pub asked: Option<Asked>,
    /// The loans behind a line's state.
    pub because: Vec<Because>,
    /// Where there is no value, or not all of it: the moves that took it, those
    /// that reach this line on some way.
    pub gone: Vec<Gone>,
    pub without: Vec<Without>,
    /// An arrow's one reason; for the ƒ of a call, those of its arrows.
    pub why: Vec<Reason>,
    /// The triangle of a dot, or of its tick: whether what stands there drops
    /// the value on every way that comes, on some, or on none.
    pub falls: Option<super::graph_lines::lines::Falls>,
}

impl Mark {
    pub(crate) fn column(&self) -> Option<&Column> { self.on.as_ref().and_then(End::column) }
}

/// The marks of one page, and the elements that draw them.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct Marks {
    pub list: Vec<Mark>,
    /// Each element's id on the page, in the page's order, and its mark's
    /// index in `list`. (A line can be two strokes and the area one points
    /// at.)
    pub elements: Vec<(String, usize)>,
}

impl Marks {
}
