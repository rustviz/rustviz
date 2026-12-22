//! The drawn lines as the page's marks (`facts::marks`): one per stretch of
//! a piece, one per dot. The drawing puts each on the element it paints, and
//! the texts read the list; nothing of the picture is asked again.
use super::lines::{seen, waits, Drawn, Graph, Piece, NOTHING};
use super::strokes::stretches;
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
    /// Per node, the instruction it is. (A meeting point and a jump are none.)
    pub at: Vec<Option<Location>>,
    /// Per column: its places, and the event of each of its marks. (A call
    /// that never returns is a mark, but no event of a column.)
    pub columns: Vec<(Vec<PlaceId>, Vec<Option<EffectId>>)>,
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
}

/// What the page draws of one body.
#[derive(Clone, Debug, Default)]
pub(crate) struct Lines {
    pub columns: Vec<Shown>,
    /// The source row of each instruction.
    pub rows: std::collections::BTreeMap<Location, usize>,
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
    if matches!(state, NOTHING | "soon" | "barred") || state.starts_with("maybe") || state.starts_with("partly") { return Shows::NoValue; }
    if state.ends_with("+mut") { Shows::Lent } else if state.ends_with("+shared") { Shows::ReadOnly } else { Shows::All }
}

pub(super) fn shown(g: &Graph, drawn: Vec<Drawn>, meaning: &Meaning) -> Lines {
    let body = Some(g.body as u32);
    let first = g.source.first().map_or(1, |s| s.0);
    let rows = meaning.at.iter().zip(&g.nodes).filter_map(|(l, n)| Some(((*l)?, n.row))).collect();
    let columns = drawn.into_iter().zip(&meaning.columns).zip(&g.columns).map(|((d, (places, events)), column)| {
        let on = Some(End::Column(Column { hash: d.hash, body, places: places.clone(), label: display_text(&d.name) }));
        let mark = |kind, (a, b): (usize, usize), events, path, state, without| Mark { kind, body, on: on.clone(), to: None,
            rows: Some((ModelRow(a), ModelRow(b))), events, path, state, without };
        let line = |p: &Piece| {
            let all: Vec<Cut> = p.edges.iter().map(|&e| meaning.cut(g, e, first)).collect();
            stretches(&d, p).into_iter().map(|(top, end)| {
                // It starts with what leaves its first row; where nothing
                // does, with what came down to it.
                let above = all.iter().map(|c| c.row).filter(|r| *r <= top).max();
                let (from, on) = all.iter().filter(|c| c.row < end || c.row == top).partition(|c| Some(c.row) == above);
                let state = LineState { shows: shows(&p.state), waits: waits(&d, top, end) };
                mark(MarkKind::Line { beside: p.lane > 0 }, (top, end), Vec::new(), Path { from, on, ..Default::default() }, Some(state), Vec::new())
            }).collect()
        };
        let lines = d.pieces.iter().map(line).collect();
        let dots = d.dots.iter().map(|dot| {
            let events: Vec<EffectId> = dot.marks.iter().filter_map(|&i| events[i].clone()).collect();
            // It stands where the lines below it start, else where those above end.
            let below = d.pieces.iter().any(|p| p.from == dot.node);
            let near: BTreeSet<usize> = d.pieces.iter().filter(|p| if below { p.from == dot.node } else { p.to == dot.node }).flat_map(|p| p.edges.iter().copied()).collect();
            let on: Vec<Cut> = near.iter().map(|&e| meaning.cut(g, e, first)).filter(|c| c.row == dot.row).collect();
            let without = [(Without::ParameterArrives, "param"), (Without::ScopeEnds, "scope")].into_iter()
                .filter(|(_, what)| dot.what.contains(*what)).map(|(w, _)| w).collect();
            let at = |n: usize| meaning.at.get(n).copied().flatten();
            Dot { on: dot.nodes.iter().filter_map(|&n| at(n)).collect(), does: dot.marks.iter().filter_map(|&i| at(column.marks[i].node)).collect(),
                mark: mark(MarkKind::Dot, (dot.row, dot.row), events, Path { on, ..Default::default() }, None, without) }
        }).collect();
        Shown { lines, dots, drawn: d }
    }).collect();
    Lines { columns, rows }
}

/// The list alone, where no page is drawn: each mark under a name of its own.
pub(crate) fn list(columns: &[Shown]) -> Marks {
    let mut out = Marks::default();
    for c in columns {
        let label = display_text(&c.drawn.name);
        let lines = c.lines.iter().zip(&c.drawn.pieces).flat_map(|(ms, p)| ms.iter().map(move |m| (m, format!("line:{}", p.state))));
        let dots = c.dots.iter().zip(&c.drawn.dots).map(|(Dot { mark: m, .. }, d)| (m, if d.what.is_empty() { "dot".to_owned() } else { format!("dot:{}", d.what.iter().cloned().collect::<Vec<_>>().join("+")) }));
        for (m, name) in lines.chain(dots) {
            let (a, b) = m.rows.map_or((0, 0), |(a, b)| (a.0, b.0));
            let id = format!("{label}@{}:{name}", if a == b { format!("L{a}") } else { format!("L{a}-{b}") });
            let same = out.elements.iter().filter(|(x, _)| x.split('#').next() == Some(&id)).count();
            out.elements.push((if same == 0 { id } else { format!("{id}#{}", same + 1) }, out.list.len()));
            out.list.push(m.clone());
        }
    }
    out
}
