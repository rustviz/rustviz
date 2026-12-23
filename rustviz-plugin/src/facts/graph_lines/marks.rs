//! The drawn lines as the page's marks (`facts::marks`): one per stretch of
//! a piece, one per dot. The drawing puts each on the element it paints, and
//! the texts read the list; nothing of the picture is asked again.
use super::lines::{seen, waits, Drawn, Graph, Piece, NOTHING};
use super::strokes::stretches;
use crate::expr_visitor_utils::display_text;
use crate::facts::effects::EffectId;
use crate::facts::marks::{Arm, Asked, Because, Column, Gone, Cut, End, LineState, Mark, MarkKind, Path, Shows, Without};
use crate::facts::{PlaceId, SegmentPoint};
use crate::row_space::ModelRow;
use rustc_middle::mir::{BasicBlock, Location};
use std::collections::{BTreeMap, BTreeSet};

/// What a plain column stands for.
#[derive(Default)]
pub(super) struct Behind {
    pub places: Vec<PlaceId>,
    pub events: Vec<Option<EffectId>>,
    /// Per edge, which of the places has the column's state there.
    pub which: Vec<usize>,
    /// Per edge, the moves that took the value or a part of it.
    pub gone: BTreeMap<usize, Vec<Gone>>,
    /// Per edge, the loans behind the state.
    pub because: BTreeMap<usize, Vec<Because>>,
}

/// What the plain graph stands for in the compiler's terms.
pub(super) struct Meaning {
    /// Per edge of the graph.
    pub points: Vec<SegmentPoint>,
    /// Per edge, the arms of branches it is in, outer first.
    pub arms: Vec<Vec<Arm>>,
    /// Per node, the instruction it is. (A meeting point and a jump are none.)
    pub at: Vec<Option<Location>>,
    /// Per column.
    pub columns: Vec<Behind>,
    pub ways: Vec<super::through::Way>,
    pub flows: Vec<super::through::Flow>,
    pub held: Vec<super::ends::Held>,
    /// The loan made at an instruction.
    pub loans: BTreeMap<Location, usize>,
    /// The parameters that aren't references.
    pub given: Vec<PlaceId>,
    /// Loans that columns hold as a part of their value: where they end, the
    /// holder, the lender, and the loan.
    pub back: Vec<super::ends::End>,
    pub onward: BTreeMap<BasicBlock, Vec<BasicBlock>>,
}

/// One column as the page draws it.
#[derive(Clone, Debug)]
pub(crate) struct Shown {
    pub drawn: Drawn,
    /// Per piece, a mark for each of its stretches (`strokes::stretches`).
    pub lines: Vec<Vec<Mark>>,
    pub dots: Vec<Dot>,
}

#[derive(Clone, Debug)]
pub(crate) struct Dot {
    pub mark: Mark,
    /// All that runs on its row on its paths, one after the other.
    pub on: BTreeSet<Location>,
    /// What of that does something to the column.
    pub does: BTreeSet<Location>,
    /// What of that gives the column its value, or prepares it.
    pub gets: BTreeSet<Location>,
    /// Where a loan of it ends.
    pub back: BTreeSet<Location>,
}

/// What the page draws of one body.
#[derive(Clone, Debug, Default)]
pub(crate) struct Lines {
    pub columns: Vec<Shown>,
    /// The source row of each instruction.
    pub rows: std::collections::BTreeMap<Location, usize>,
    /// The values that go from column to column through what has none.
    pub ways: Vec<super::through::Way>,
    pub back: Vec<super::ends::End>,
    pub arrows: Vec<super::arrows::Arrow>,
    /// From each block to the next ones, but for the loops' ways round.
    pub onward: BTreeMap<BasicBlock, Vec<BasicBlock>>,
}

impl Meaning {
    /// The point on an edge of a piece, and the row the piece leaves there.
    /// (The edge after the last one leads into the function.)
    fn cut(&self, d: &Drawn, p: &Piece, edge: usize) -> Cut {
        let top = d.rows[&p.from];
        let row = d.leaves.get(&edge).and_then(|rows| rows.iter().copied().find(|r| p.rows.contains(r))).unwrap_or(top);
        let at = match self.points.get(edge) {
            Some(&SegmentPoint::Edge { from, to }) if to == from.successor_within_block() => SegmentPoint::After(from),
            Some(&at) => at,
            None => SegmentPoint::Before(Location::START),
        };
        Cut { at, row }
    }
}

/// The loans behind a piece: those of its edges, each once.
fn all_of(because: &BTreeMap<usize, Vec<Because>>, edges: &[usize]) -> Vec<Because> {
    let mut all: BTreeMap<(usize, Option<Location>), Because> = BTreeMap::new();
    for b in edges.iter().filter_map(|e| because.get(e)).flatten() {
        let have = all.entry((b.loan, b.against)).or_insert_with(|| Because { holders: Vec::new(), ..b.clone() });
        for h in &b.holders { if !have.holders.contains(h) { have.holders.push(h.clone()); } }
    }
    all.into_values().collect()
}

/// What a line in one of the states of `lines` shows.
fn shows(state: &str) -> Shows {
    let state = seen(state);
    if matches!(state, NOTHING | "soon") || state.starts_with("maybe") { return Shows::NoValue; }
    if state == "barred" { return Shows::Refused; }
    if state == "counted" { return Shows::CountedGone; }
    if state.starts_with("partly") { return Shows::Partly; }
    if state.ends_with("+mut") { Shows::Lent } else if state.ends_with("+shared") { Shows::ReadOnly } else { Shows::All }
}

pub(super) fn shown(g: &Graph, drawn: Vec<Drawn>, meaning: &Meaning) -> Lines {
    let body = Some(g.body as u32);
    let rows = meaning.at.iter().zip(&g.nodes).filter_map(|(l, n)| Some(((*l)?, n.row))).collect();
    let columns = drawn.into_iter().zip(&meaning.columns).zip(&g.columns).map(|((d, Behind { places, events, which, gone, because }), column)| {
        let on = Some(End::Column(Column { hash: d.hash, body, places: places.clone(), label: display_text(&d.name) }));
        let mark = |kind, (a, b): (usize, usize), events, path, state, asked, because, gone, without| Mark { kind, body, on: on.clone(), to: None,
            rows: Some((ModelRow(a), ModelRow(b))), events, path, state, asked, because, gone, without };
        let cuts = |p: &Piece| p.edges.iter().map(|&e| meaning.cut(&d, p, e)).collect::<Vec<_>>();
        let line = |p: &Piece| {
            let all = cuts(p);
            // It is in the arms that all of it is in.
            let mut each = p.edges.iter().filter_map(|&e| meaning.arms.get(e));
            let arms: Vec<Arm> = each.next().map_or(Vec::new(), |first| each.fold(first.clone(), |mut have, more| { have.retain(|a| more.contains(a)); have }));
            stretches(&d, p).into_iter().map(|(top, end)| {
                // It starts with what leaves its first row; where nothing
                // does, with what came down to it.
                let above = all.iter().map(|c| c.row).filter(|r| *r <= top).max();
                let edges = |here: &dyn Fn(usize) -> bool| p.edges.iter().zip(&all).filter(|(_, c)| here(c.row)).map(|(&e, _)| e).collect::<Vec<_>>();
                let mut beside = edges(&|r| r >= top && r < end.max(top + 1));
                if beside.is_empty() { beside = edges(&|r| Some(r) == above); }
                let (from, on) = all.iter().filter(|c| c.row < end || c.row == top).partition(|c| Some(c.row) == above);
                let asked = beside.first().and_then(|&e| Some(Asked { place: places.get(which.get(e).copied().unwrap_or(0))?.clone(), at: meaning.cut(&d, p, e).at }));
                let lost: Vec<Gone> = beside.iter().filter_map(|e| gone.get(e)).flatten().cloned().collect::<BTreeSet<_>>().into_iter().collect();
                let state = LineState { shows: shows(&p.state), waits: waits(&d, p.from, top, end), runs: !p.state.starts_with(super::lines::UNRUN) };
                mark(MarkKind::Line { beside: p.lane > 0 }, (top, end), Vec::new(), Path { arms: arms.clone(), from, on, ..Default::default() }, Some(state), asked, all_of(because, &beside), lost, Vec::new())
            }).collect()
        };
        let lines = d.pieces.iter().map(line).collect();
        let dots = d.dots.iter().map(|dot| {
            let events: Vec<EffectId> = dot.marks.iter().filter_map(|&i| events[i].clone()).collect();
            // It stands where the lines below it start, else where those above end.
            let below: Vec<Cut> = d.pieces.iter().filter(|p| p.from == dot.node).flat_map(cuts).filter(|c| c.row == dot.row).collect();
            let on = if below.is_empty() { d.pieces.iter().filter(|p| p.to == dot.node).filter_map(|p| cuts(p).into_iter().max_by_key(|c| c.row)).collect() } else { below };
            let without = [(Without::ParameterArrives, "param"), (Without::ScopeEnds, "scope"), (Without::GuardReads, "guard"),
                (Without::Tested, "test"), (Without::PathEnds, "end"), (Without::NeverReturns, "never")].into_iter()
                .filter(|(_, what)| dot.what.contains(*what)).map(|(w, _)| w).collect();
            let beside = d.pieces.iter().filter(|p| p.from == dot.node).find_map(|p| Some((p, *p.edges.iter().next()?)))
                .or_else(|| d.pieces.iter().filter(|p| p.to == dot.node).find_map(|p| Some((p, *p.edges.iter().next_back()?))));
            let asked = beside.and_then(|(p, e)| Some(Asked { place: places.get(which.get(e).copied().unwrap_or(0))?.clone(), at: meaning.cut(&d, p, e).at }));
            let at = |n: usize| meaning.at.get(n).copied().flatten();
            let marked = |what: &[&str]| -> BTreeSet<Location> { dot.marks.iter().filter(|&&i| what.contains(&column.marks[i].what.as_str())).filter_map(|&i| at(column.marks[i].node)).collect() };
            let all: BTreeSet<Location> = dot.nodes.iter().filter_map(|&n| at(n)).collect();
            let mut gets = marked(&["init", "change"]);
            // (A value that is made here, but goes into its whole further down.)
            if d.pieces.iter().any(|p| p.from == dot.node && p.state == "soon") { gets.extend(&all); }
            Dot { on: all, gets, back: marked(&["back"]), does: dot.marks.iter().filter_map(|&i| at(column.marks[i].node)).collect(),
                mark: mark(MarkKind::Dot, (dot.row, dot.row), events, Path { on, ..Default::default() }, None, asked, Vec::new(), Vec::new(), without) }
        }).collect();
        Shown { lines, dots, drawn: d }
    }).collect();
    Lines { columns, rows, ways: Vec::new(), back: Vec::new(), arrows: Vec::new(), onward: BTreeMap::new() }
}

