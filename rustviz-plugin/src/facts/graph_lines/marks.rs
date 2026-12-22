//! The drawn lines as the page's list of marks (`facts::marks`): one mark
//! per stretch of a piece, one per dot. The texts read the list; nothing of
//! the picture is asked again.
use super::lines::{seen, waits, Drawn, Graph, Piece, NOTHING};
use crate::expr_visitor_utils::display_text;
use crate::facts::effects::EffectId;
use crate::facts::marks::{Column, Cut, End, LineState, Mark, MarkKind, Marks, Path, Shows, Without};
use crate::facts::{PlaceId, SegmentPoint};
use crate::row_space::ModelRow;
use rustc_middle::mir::Location;
use std::collections::BTreeSet;

/// What the plain graph stands for in the compiler's terms.
pub(super) struct Meaning {
    /// Per edge of the graph.
    pub points: Vec<SegmentPoint>,
    /// Per column: its places, and the event of each of its marks. (A call
    /// that never returns is a mark, but no event of a column.)
    pub columns: Vec<(Vec<PlaceId>, Vec<Option<EffectId>>)>,
}

impl Meaning {
    /// The point on an edge, and the row of the node the edge leaves. (The
    /// edge after the last one leads into the function.)
    fn cut(&self, g: &Graph, edge: usize, first: usize) -> Cut {
        match self.points.get(edge) {
            Some(&at) => Cut { at, row: g.nodes[g.edges[edge].0].row },
            None => Cut { at: SegmentPoint::Before(Location::START), row: first },
        }
    }
}

/// What a line in one of the states of `lines` shows.
fn shows(state: &str) -> Shows {
    let state = seen(state);
    if state == NOTHING || state == "soon" || state.starts_with("maybe") || state.starts_with("partly") { return Shows::NoValue; }
    if state.ends_with("+mut") { Shows::Lent } else if state.ends_with("+shared") { Shows::ReadOnly } else { Shows::All }
}

pub(super) fn marks(g: &Graph, drawn: &[Drawn], meaning: &Meaning) -> Marks {
    let mut out = Marks::default();
    let body = Some(g.body as u32);
    let first = g.source.first().map_or(1, |s| s.0);
    for (d, (places, events)) in drawn.iter().zip(&meaning.columns) {
        let label = display_text(&d.name);
        let on = Some(End::Column(Column { hash: d.hash, body, places: places.clone(), label: label.clone() }));
        let mut add = |kind, name: String, (a, b): (usize, usize), events, path, state, without| {
            let rows = if a == b { format!("L{a}") } else { format!("L{a}-{b}") };
            let id = format!("{label}@{rows}:{name}");
            let same = out.elements.iter().filter(|(x, _)| x.split('#').next() == Some(&id)).count();
            out.elements.push((if same == 0 { id } else { format!("{id}#{}", same + 1) }, out.list.len()));
            out.list.push(Mark { kind, body, on: on.clone(), to: None, rows: Some((ModelRow(a), ModelRow(b))), events, path, state, without });
        };
        let cuts = |p: &Piece| p.edges.iter().map(|&e| meaning.cut(g, e, first)).collect::<Vec<_>>();
        for p in &d.pieces {
            // A stretch that waits is drawn apart from one that doesn't.
            let (top, end) = (d.rows[&p.from], d.rows[&p.to]);
            let mut stops: Vec<usize> = p.rows.iter().copied().filter(|r| top < *r && *r < end).collect();
            stops.insert(0, top);
            stops.push(end);
            let all = cuts(p);
            for w in stops.windows(2) {
                // It starts with what leaves its first row; where nothing
                // does, with what came down to it.
                let above = all.iter().map(|c| c.row).filter(|r| *r <= w[0]).max();
                let (from, on) = all.iter().filter(|c| c.row < w[1] || c.row == w[0]).partition(|c| Some(c.row) == above);
                let state = LineState { shows: shows(&p.state), waits: waits(d, p, w[0], w[1]) };
                add(MarkKind::Line { beside: p.lane > 0 }, format!("line:{}", p.state), (w[0], w[1]), Vec::new(), Path { from, on, ..Default::default() }, Some(state), Vec::new());
            }
        }
        for dot in &d.dots {
            let events: Vec<EffectId> = dot.marks.iter().filter_map(|&i| events[i].clone()).collect();
            // It stands where the lines below it start, else where those above end.
            let from = |p: &&Piece| p.from == dot.node;
            let near: BTreeSet<usize> = if d.pieces.iter().any(|p| p.from == dot.node) { d.pieces.iter().filter(from).flat_map(|p| p.edges.iter().copied()).collect() }
                else { d.pieces.iter().filter(|p| p.to == dot.node).flat_map(|p| p.edges.iter().copied()).collect() };
            let on: Vec<Cut> = near.iter().map(|&e| meaning.cut(g, e, first)).filter(|c| c.row == dot.row).collect();
            let without = [(Without::ParameterArrives, "param"), (Without::ScopeEnds, "scope")].into_iter()
                .filter(|(_, what)| dot.what.contains(*what)).map(|(w, _)| w).collect();
            let name = if dot.what.is_empty() { "dot".to_owned() } else { format!("dot:{}", dot.what.iter().cloned().collect::<Vec<_>>().join("+")) };
            add(MarkKind::Dot, name, (dot.row, dot.row), events, Path { on, ..Default::default() }, None, without);
        }
    }
    out
}
