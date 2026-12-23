extern crate handlebars;
use crate::row_space::{SvgRow, SvgRows};
use crate::facts::call_wording::ReferenceArgument;
use crate::svg_generator::data::{FIRST_ROW_Y, GivenArrow, LineState, ResourceAccessPoint, ResourceTy, State, StructsInfo, Visualizable, VisualizationData, LINE_SPACE};
use crate::svg_generator::hover_messages::{self, styled_name_html};
use crate::svg_generator::svg_frontend::line_styles::{determine_owner_line_styles, OwnerLine};
use crate::svg_generator::svg_frontend::rv_attrs::{self, Identity, Rv, Stands};
use super::RenderCtx;
use super::layout::{
    self, BracketInput, Piece,
    BRANCH_HALF_W, BRANCH_WEIGHT, render_stop_bar,
};
pub(crate) use super::layout::get_y_axis_pos;
use super::titles::{
    self, ApproxDot, ColumnIndex, DotNote, unreachable_title, with_approx_notes,
};
use super::arrow_cost::{
    self, dist, inside_tri, off_piece, off_tri, samples, shaft_on_leg, stretch_within, tri_edges,
    Arc as Hop, ArrowCost, Finding, Invariant, On,
};
use handlebars::Handlebars;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The single-source renderer (round B2).
#[path = "single.rs"]
pub(crate) mod single;
#[path = "source_fan.rs"]
mod source_fan;
use serde::Serialize;
use std::cmp;


/// Centres `(x, y)` of the event dots drawn so far. Ordered, so the
/// SVG doesn't depend on hash iteration order.
type DotPositions = BTreeSet<(i64, i64)>;

/// One dot on a variable's column: every event (and call) that lands on
/// the same line of that column. Two events on one line used to get two
/// dots at the same point, and only the top one could be hovered
/// (#309). They now share one dot whose tooltip lists each event.
#[derive(Clone)]
struct PendingDot {
    hash: u64,
    x: i64,
    y: i64,
    /// `output` key (`-1` outside struct groups) and whether the column
    /// is a struct member, the same routing `append_dot` used to do.
    owner_key: i64,
    is_member: bool,
    /// Tooltip lines in the order the events were recorded. The id is
    /// set for a lend to a function (`f(&s)`), so the call's own line
    /// ("f reads from s") can go right after it.
    lines: Vec<(Option<usize>, super::statement::Statement)>,
    /// Some event here drops a resource: draw the drop triangle.
    drop: bool,
    /// An event dot is drawn here (not just a function call).
    event: bool,
    /// A function-call icon (`f`) is drawn here.
    call: bool,
    /// The column's name, the row the dot is on and the events drawn on
    /// it, for its `data-rv-*` attributes (`rv_attrs`).
    var: String,
    row: usize,
    events: Vec<&'static str>,
    operation_ids: Vec<usize>,
    projected_access: bool,
    /// Approximation notes (`ApproxNote`), after the events' text.
    notes: Vec<DotNote>,
}

impl ApproxDot for PendingDot {
    fn hash(&self) -> u64 { self.hash }
    fn row(&self) -> usize { self.row }
    fn is_event(&self) -> bool { self.event }
    fn events(&self) -> &[&'static str] { &self.events }
    fn projected_access(&self) -> bool { self.projected_access }
    fn push_note(&mut self, note: DotNote) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }
}

/// Collects the dots of every column, merging events that share a
/// point, then writes them out once the arrows (which add the call
/// icons and need the dot positions) are done.
#[derive(Default)]
struct DotLayer {
    /// The model painter's dots, written out with the call icons
    /// (`flush`), each at its place in its panel's layer (`glyph_at`).
    glyphs: Vec<PaintedGlyph>,
    glyph_at: BTreeMap<(i64, bool), usize>,
    /// The dots an arrow's head lands on: a call icon there goes above
    /// the dot, clear of the head (as rv3 draws it).
    incoming: BTreeSet<(u64, i64, i64)>,
    /// The dots the recording pass's heads land on (`incoming`, known
    /// before the arrows are painted).
    planned_incoming: DotPositions,
    /// lfO (D63): the dots an arrow between two columns leaves from. A
    /// call icon on a dot that an arrow both lands on and leaves from (a
    /// lend or copy in and its release out, where rv3 drew two dots: the
    /// arrival, then the call with the release) sits on the dot, not
    /// above it: the single renderer draws the one dot.
    outgoing: DotPositions,
    /// Where a call icon goes above its dot (`call_on_dot_svg`'s raised
    /// icon), known before the arrows are painted: an arrow passing over
    /// one hops it as it hops a dot (D56, D42.1).
    raised_icons: DotPositions,
    dots: Vec<PendingDot>,
    at: BTreeMap<(u64, i64, i64), usize>,
    positions: DotPositions,
    /// Where a call icon (`f`) will be drawn on a dot, known before the
    /// arrows are: an arrow ending on such a dot stops short of the icon,
    /// which is wider than the dot (#578).
    call_spots: DotPositions,
    /// Where each arrow of a row goes so that none lies on another
    /// (`ArrowLanes`): filled by a first, recording pass of the arrows.
    lanes: ArrowLanes,
    /// The centres of the columns' stop bars (`render_branches`): an arrow
    /// drawn along one hides it (#1344).
    bars: Vec<(f64, f64)>,
    /// The columns' slanted legs into and out of a conditional's arms
    /// (`render_branches`): an arrow's head lying along one hides the end
    /// of the leg (#1476).
    legs: Vec<Piece>,
    /// Vertical portions of the branch timelines, also kept in `cols`.
    branch_cols: Vec<Piece>,
    /// The columns' vertical stretches (`render_timeline`,
    /// `render_branches`): an arrow's head coming steeply up (or down)
    /// into a dot lies along the column under (or over) it (#1488).
    cols: Vec<Piece>,
    /// The slanted ends of the references' brackets (`render_ref_line`):
    /// a head lengthened off a column (#1488) mustn't lie along one.
    brackets: Vec<Piece>,
    /// Each painted dot's column and line, by its centre (`cost_scene`).
    dot_cols: BTreeMap<(i64, i64), (u64, usize)>,
}

/// Geometry actually painted by a model renderer. The router consumes the
/// same obstacle classes as the history adapter, including glyph ownership.
#[derive(Default)]
pub(super) struct PaintedMarks {
    positions: DotPositions,
    /// Each painted dot's column, centre and row.
    dots: Vec<(u64, i64, i64, usize)>,
    glyphs: Vec<PaintedGlyph>,
    bars: Vec<(f64, f64)>,
    legs: Vec<Piece>,
    branch_cols: Vec<Piece>,
    cols: Vec<Piece>,
    brackets: Vec<Piece>,
    ticks: Vec<Tick>,
}

/// A way ends at a dot, and the line of the others goes on.
pub(super) struct Tick {
    hash: u64,
    owner_key: i64,
    is_member: bool,
    at: (f64, f64),
    /// What the way holds is dropped there: at the tick's end, not on the line.
    drops: bool,
}

/// The row whose dots are at a y (`get_y_axis_pos`).
fn row_at(y: i64) -> usize { ((y - get_y_axis_pos(0)) / LINE_SPACE) as usize }

impl DotLayer {
    /// Lays every arrow out, once, from what the recording pass has: the ends
    /// of each, and what the others take. Gives the blank rows it needs.
    fn lay_out(&mut self, signs: &BTreeSet<usize>, taken: &BTreeMap<usize, usize>) -> (BTreeMap<i64, usize>, BTreeMap<usize, usize>) {
        use super::arrow_layout::{lay, Between, Scene, Side};
        let at = |p: (i64, i64)| (p.0 as f64, p.1 as f64);
        self.lanes.recording = false;
        let items = std::mem::take(&mut self.lanes.items);
        let mut between: Vec<Between> = self.lanes.ends.iter().filter(|(_, (head, tail, _))| head != tail)
            .map(|(&key, &(head, tail, _))| Between { key, tail: at(tail), head: at(head) }).collect();
        between.sort_by_key(|b| b.key);
        let mut scene = Scene { dots: self.positions.iter().map(|&p| at(p)).collect(), signs: self.call_spots.iter().map(|&p| at(p)).collect(), ..Default::default() };
        // (A call's ƒ away from its value's dot.)
        scene.signs.extend(between.iter().map(|b| b.tail).filter(|t| !scene.dots.contains(t)));
        let mut sides = Vec::new();
        for it in &items {
            let y = it.y as f64;
            match it.kind {
                LaneKind::Logo { alt } => {
                    let Some(&dot_y) = self.lanes.logo_rows.get(&it.key) else { continue };
                    // (Its stretch starts at its dot's edge.)
                    let x = if alt.0 > it.lo { it.hi + DOT_RADIUS } else { it.lo - DOT_RADIUS };
                    sides.push(Side { key: it.key, dot: (x, dot_y as f64), likes: (it.lo, it.hi), other: alt, turns: false });
                }
                LaneKind::Fixed => scene.fixed.push((it.lo, y - 12.0, it.hi, y + 4.0)),
                LaneKind::CallerL => {
                    let Some(&(x, dot_y)) = self.lanes.corner_dots.get(&it.key) else { continue };
                    sides.push(Side { key: it.key, dot: (x, dot_y), likes: (x + 5.25, x + 34.0), other: (x - 34.0, x - 5.25), turns: true });
                }
                LaneKind::FnResult => scene.fixed.push((it.lo, y - 18.0, it.hi, y + 4.0)),
                _ => {}
            }
        }
        if let Some(rows) = &self.lanes.rows {
            for &(_, y) in &self.positions {
                let row = row_at(y);
                let n = rows.next_numbered_after(SvgRow(row)).map_or(0, |next| next.0 - row - 1);
                if n > 0 { scene.blank.insert(y, n); }
            }
        }
        sides.sort_by_key(|s| !s.turns);
        let laid = lay(&scene, &between, &sides, taken);
        for s in &sides {
            let Some(&(other, d)) = laid.sides.get(&s.key) else { continue };
            if s.turns { self.lanes.corners.insert(s.key, (if other { -1.0 } else { 1.0 }, (d / 15.0) as i64)); continue; }
            if other { self.lanes.flipped.insert(s.key); }
            if d != 0.0 { self.lanes.lane_y.insert(s.key, (s.dot.1 + d) as i64); }
        }
        self.lanes.routes = laid.routes.into_iter().collect();
        self.lanes.lay_gutter(items, signs);
        (laid.extra, laid.taken)
    }
}

impl ArrowPass {
    /// Whether a call's ƒ is on another row than the dot its value goes to.
    fn sign_apart(&self, id: usize, row: usize, dot: i64) -> bool {
        crate::facts::graph_lines::enabled() && get_y_axis_pos(row) < dot && (dot - get_y_axis_pos(row)) % LINE_SPACE == 0 && self.end_ys.keys().any(|k| k.0 == id)
    }
}

impl DotLayer {
    /// Puts a call's ƒ on its own row, beside the column its value goes to
    /// further down: on the first place no line or dot is on.
    fn sign_apart(&mut self, key: (usize, usize), dot: (i64, i64), y: i64) {
        let taken = |x: i64| self.positions.iter().any(|p| (p.0 - x).abs() < 16 && (p.1 - y).abs() < 16)
            || self.cols.iter().any(|(p, q)| p.0.min(q.0) < x as f64 + 10.0 && p.0.max(q.0) > x as f64 - 10.0 && p.1.min(q.1) < y as f64 + 10.0 && p.1.max(q.1) > y as f64 - 10.0);
        let x = [-40, -32, 40, 65, 90].into_iter().map(|d| dot.0 + d).find(|&x| !taken(x)).unwrap_or(dot.0 - 40);
        self.lanes.ends.insert(key, (dot, (x, y), y));
    }
}

/// An arrow along its route.
fn draw_route(route: &[(f64, f64)], data: &ArrowData, from: &ResourceTy, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, layout: &BTreeMap<u64, TimelineColumnData>, dots: &mut DotLayer, arrows: &ArrowPass) {
    let (tail, head) = (route[0], route[route.len() - 1]);
    let gap = 18.0 + if head.0 < tail.0 && head_lands_on_call_icon(&head, dots) { CALL_ICON_CLEARANCE } else { 0.0 };
    let on_row: Vec<(f64, f64)> = dots.positions.iter().map(|&(x, y)| (x as f64, y as f64)).collect();
    let others: Vec<Vec<(f64, f64)>> = dots.lanes.routes.iter().filter(|(k, _)| **k != data.key).map(|(_, r)| r.clone()).collect();
    let drawn = super::arrow_layout::shaft(route, &|p| on_row.contains(&p), &on_row, &others, gap);
    let right = head.0 > tail.0;
    dots.lanes.capture(Drawn {
        key: data.key, tip: data.title.clone(), effect: String::new(), event: data.event, var: data.names.0.clone(), to: data.names.1.clone(),
        columns: data.columns, pieces: drawn.pieces, tri: drawn.head.to_vec(), logo: None,
        arcs: drawn.hops.iter().map(|&(at, up)| Hop::half_circle(at, HOP_RADIUS, up, right)).collect(), track_hops: 0,
    }, arrows);
    let [a, b, c] = drawn.head;
    let rendered = format!(
        "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
            \x20           <path class=\"arrow-shaft\" stroke-width=\"5px\" d=\"{d}\" style=\"fill: none;\"/>\n\
            \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
            \x20       </g>\n",
        a.0, a.1, b.0, b.1, c.0, c.1, title = super::statement::serialize_plain(&data.title), rv = data.rv, d = drawn.path,
    );
    file_arrow(rendered, from, output, layout);
}

/// How far a tick reaches from its dot, a drop's circle included.
const TICK: f64 = 19.0;

/// Draws the ticks once all arrows stand: each on a side of its dot that no
/// arrow uses, the right one first.
fn paint_ticks(ticks: &[Tick], shafts: &[Piece], strokes: &[&[Piece]], output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>) {
    for t in ticks {
        let (x, y) = t.at;
        let meets = |side: f64, pieces: &[Piece]| {
            let (lo, hi) = (x.min(x + side * TICK) + 0.5, x.max(x + side * TICK) - 0.5);
            pieces.iter().any(|&(p, q)| p.0.min(q.0) < hi && p.0.max(q.0) > lo && p.1.min(q.1) < y + 3.0 && p.1.max(q.1) > y - 3.0)
        };
        // (Its own column's lines start at the dot and lean away from it.)
        let clear = |side: f64| !strokes.iter().any(|s| meets(side, &s.iter().copied().filter(|(p, q)| p != &t.at && q != &t.at).collect::<Vec<_>>()));
        // (Where arrows use both, down to the right.)
        let free = [1.0, -1.0].into_iter().find(|&s| !meets(s, shafts) && (s > 0.0 || clear(s)));
        let (dx, dy) = free.map_or((0.8, 0.8), |side| (side, 0.0));
        let hash = t.hash;
        let far = if t.drops { 10.0 } else { 11.0 };
        let (bx, by) = (-5.0 * dy, 5.0 * dx);
        let bar = if t.drops { String::new() } else { format!(" m {} {} l {} {}", -bx, -by, 2.0 * bx, 2.0 * by) };
        let mut ink = format!("        <path data-hash=\"{hash}\" class=\"tick\" d=\"M {x} {y} l {} {}{bar}\" style=\"fill: none; stroke-width: 2px; pointer-events: none;\"/>\n", dx * far, dy * far);
        if t.drops {
            let (ex, ey) = (x + dx * 14.0, y + dy * 14.0);
            ink.push_str(&format!("        <g data-hash=\"{hash}\" class=\"tick\" data-rv-drop=\"true\" style=\"pointer-events: none;\"><circle cx=\"{ex}\" cy=\"{ey}\" r=\"5\"/><polygon points=\"{},{} {},{} {ex},{}\" style=\"fill: var(--rv-drop-notch); stroke: none;\"/></g>\n",
                ex - 3.0, ey - 1.0, ex + 3.0, ey - 1.0, ey + 3.0));
        }
        let entry = ensure_owner_entry(output, t.owner_key);
        if t.is_member { &mut entry.1 } else { &mut entry.0 }.timelines.push_str(&ink);
    }
}

/// A dot the model painter drew: its tooltip and `data-rv-*` attributes,
/// written out by `DotLayer::flush` with any call icon on it.
pub(super) struct PaintedGlyph {
    hash: u64,
    x: i64,
    y: i64,
    owner_key: i64,
    is_member: bool,
    drop: bool,
    title: String,
    rv: String,
}

impl DotLayer {
    fn branch_stretches(&self) -> impl Iterator<Item = Piece> + '_ {
        self.legs.iter().chain(&self.branch_cols).copied()
    }

    fn entry(&mut self, hash: u64, x: i64, y: i64, row: usize, column: &TimelineColumnData) -> &mut PendingDot {
        let (owner_key, is_member) = if column.is_struct_group {
            (column.owner as i64, column.is_member)
        } else {
            (-1, false)
        };
        let dots = &mut self.dots;
        let i = *self.at.entry((hash, x, y)).or_insert_with(|| {
            dots.push(PendingDot {
                hash, x, y, owner_key, is_member,
                lines: Vec::new(),
                drop: false, event: false, call: false,
                var: column.name.clone(), row, events: Vec::new(), operation_ids: Vec::new(), projected_access: false, notes: Vec::new(),
            });
            dots.len() - 1
        });
        &mut self.dots[i]
    }

    /// An arrow's head lands on the dot of column `hash` at (`x`, `y`).
    fn note_incoming_arrow(&mut self, hash: u64, x: i64, y: i64) {
        if !self.lanes.recording && !self.lanes.probing {
            self.incoming.insert((hash, x, y));
        } else if self.lanes.recording {
            self.planned_incoming.insert((x, y));
        }
    }

    /// The raised call icons (`raised_icons`), from the recording pass's
    /// heads and the dots with a drop notch: a call icon on one of those
    /// dots goes 14 px above it.
    fn note_outgoing_arrow(&mut self, x: i64, y: i64) {
        if !self.lanes.probing { self.outgoing.insert((x, y)); }
    }

    fn plan_raised_icons(&mut self) {
        let notched: DotPositions = self.glyphs.iter().filter(|g| g.drop).map(|g| (g.x, g.y)).collect();
        self.raised_icons = self.call_spots.iter()
            .filter(|spot| self.planned_incoming.contains(spot) && !self.outgoing.contains(spot) || notched.contains(spot))
            .map(|&(x, y)| (x, y - RAISED_ICON)).collect();
    }

    /// The `f` icon of a call that borrows the variable (`f(&s)`), from
    /// the external event `id`. Its line goes right after the lend that
    /// event recorded, if that is drawn here: borrowed by f, f reads
    /// from s, no longer borrowed.
    fn add_call(&mut self, hash: u64, x: i64, y: i64, column: &TimelineColumnData,
                stmt: super::statement::Statement, id: usize, ev: &'static str, row: usize) {
        let dot = self.entry(hash, x, y, row, column);
        dot.call = true;
        dot.operation_ids.push(id);
        dot.events.push(ev);
        let lend = dot.lines.iter().position(|(lend, _)| *lend == Some(id));
        let at = lend.map_or(dot.lines.len(), |i| i + 1);
        dot.lines.insert(at, (None, stmt));
    }

    fn flush(self, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, registry: &Handlebars, ctx: &RenderCtx) {
        let DotLayer { dots, glyphs, glyph_at, incoming, outgoing, .. } = self;
        // (lfO, D63: not where an arrow also leaves the dot.)
        let incoming: BTreeSet<(u64, i64, i64)> = incoming.into_iter().filter(|&(_, x, y)| !outgoing.contains(&(x, y))).collect();
        let mut rendered: BTreeMap<(i64, bool), String> = BTreeMap::new();
        // D42.1: a call's icon on a dot the model painter drew goes on that
        // dot, as rv3 draws it, over it: after the painter's dots, in the
        // calls' order (`render_call_on_glyph`).
        // (The first glyph at a spot, if two share one.)
        let glyph_of: BTreeMap<(u64, i64, i64), &PaintedGlyph> = glyphs.iter().rev().map(|g| ((g.hash, g.x, g.y), g)).collect();
        let mut icons: BTreeMap<(i64, bool), String> = BTreeMap::new();
        for mut dot in dots {
            // Two calls sharing a glyph can be registered in borrow-kind
            // order. Keep the operation IDs paired with the physical mark,
            // but read their statements in MIR order (test before arm).
            if dot.call && !dot.event && dot.lines.len() > 1
                && dot.lines.len() == dot.operation_ids.len() && dot.lines.iter().all(|(l, _)| l.is_none()) {
                if let Some(mut order) = dot.operation_ids.iter().enumerate()
                    .map(|(i, id)| Some((ctx.arrows.exec.get(id)?.exec?, i))).collect::<Option<Vec<_>>>() {
                    order.sort();
                    dot.lines = order.into_iter().map(|(_, i)| dot.lines[i].clone()).collect();
                }
            }
            let spot = (dot.hash, dot.x, dot.y);
            match glyph_of.get(&spot) {
                Some(glyph) if dot.call && !dot.event => icons.entry((glyph.owner_key, glyph.is_member)).or_default()
                    .push_str(&render_call_on_glyph(glyph, &dot, registry, incoming.contains(&spot), ctx)),
                _ => rendered.entry((dot.owner_key, dot.is_member)).or_default()
                    .push_str(&render_pending_dot(&dot, registry, incoming.contains(&spot), ctx)),
            }
        }
        let mut painted: BTreeMap<(i64, bool), String> = BTreeMap::new();
        for glyph in &glyphs {
            painted.entry((glyph.owner_key, glyph.is_member)).or_default().push_str(&render_glyph(glyph, registry));
        }
        for (key, svg) in icons {
            painted.entry(key).or_default().push_str(&svg);
        }
        // The painter's dots go where it would have written them, before
        // what the arrow pass put in the layer (function logos).
        for ((owner_key, is_member), svg) in painted {
            let entry = ensure_owner_entry(output, owner_key);
            let panel = if is_member { &mut entry.1 } else { &mut entry.0 };
            panel.dots.insert_str(glyph_at.get(&(owner_key, is_member)).copied().unwrap_or(0), &svg);
        }
        // Dots go before anything the arrow pass already put in the
        // layer (function logos), as they did when drawn straight away.
        for ((owner_key, is_member), svg) in rendered {
            let entry = ensure_owner_entry(output, owner_key);
            let panel = if is_member { &mut entry.1 } else { &mut entry.0 };
            panel.dots.insert_str(0, &svg);
        }
    }
}

/// Template data plus the `data-rv-*` attributes (`{{rv}}`).
#[derive(Serialize)]
struct WithRv<'a, T: Serialize> {
    #[serde(flatten)]
    data: &'a T,
    rv: String,
}

/// The tooltip of a pending call icon (already serialized).
fn pending_dot_title(dot: &PendingDot) -> (String, Vec<super::statement::Seg>) {
    use super::statement::{serialize_tooltip_tagged, Statement};
    // (geo6 (d): the single renderer's call icon states each clause
    // once. One transfer drawn by two model arrows, `self` and
    // `self.items` both lent to `pick` in `pick(&self.items, ..)`,
    // gives it the same clause twice, not always one after the other.)
    let mut seen = BTreeMap::new();
    let mut kept: Vec<Statement> = vec![];
    for (_, s) in &dot.lines {
        let rendered = s.render_line();
        if rendered.is_empty() {
            continue;
        }
        let idx: usize = *seen.entry(rendered).or_insert(kept.len());
        if idx == kept.len() {
            kept.push(s.clone());
        } else {
            for c in &s.clauses {
                super::statement::carry_claims(&mut kept[idx].clauses, c);
            }
        }
    }
    let multi = kept.len() > 1;
    for s in &mut kept {
        s.bullet = multi;
    }
    let mut stmts = kept;
    let extra = with_approx_notes(String::new(), &dot.notes);
    if !extra.is_empty() {
        for line in extra.split("&lt;br&gt;").filter(|l| !l.trim().is_empty()) {
            stmts.push(Statement::plain(line));
        }
    }
    serialize_tooltip_tagged(&stmts)
}

/// The `data-rv-*` attributes of a pending dot, or of a call icon.
/// (home1: a call icon's tagged clauses, the statements D46 homes on a
/// call's ƒ, `LogoNote::tokens`, go in its `data-rv-stmt`.)
fn pending_dot_rv(dot: &PendingDot, segs: &[super::statement::Seg], ctx: &RenderCtx) -> String {
    let kind = if dot.event { rv_attrs::DOT } else { rv_attrs::CALL };
    // (Task A: a call icon is the given arrows' calls that pass the column
    // here: their identities.)
    let identity = if dot.event { Identity::default() } else {
        let ids: Vec<usize> = dot.operation_ids.iter().copied().chain(dot.lines.iter().filter_map(|(lend, _)| *lend)).collect();
        Identity::merge(ids.into_iter().map(|id| ctx.arrows.arrow_identity(id)))
    };
    let rv = Rv::new(kind).events(&dot.events).var_for(dot.hash, &dot.var, &ctx.column_ids).row(dot.row).drop(dot.drop).identity(&identity);
    ctx.drawing.slot(if dot.event { rv } else { rv.stmts(segs, ctx.contract.enabled()) })
}

/// `raised`: an arrow's head lands on the dot (`DotLayer::incoming`).
fn render_pending_dot(dot: &PendingDot, registry: &Handlebars, raised: bool, ctx: &RenderCtx) -> String {
    let (title, segs) = pending_dot_title(dot);
    let (cx, cy) = (dot.x, dot.y);
    let rv = pending_dot_rv(dot, &segs, ctx);
    if !dot.event {
        let data = FunctionDotData { hash: dot.hash, x: cx, y: cy, title };
        return registry.render("function_dot_template", &WithRv { data: &data, rv }).unwrap();
    }
    if !dot.call {
        if dot.drop {
            let data = DropDotData {
                hash: dot.hash, dot_x: cx, dot_y: cy, title,
                p1x: cx - 3, p1y: cy - 1,
                p2x: cx + 3, p2y: cy - 1,
                p3x: cx,     p3y: cy + 3,
            };
            return registry.render("drop_dot_template", &WithRv { data: &data, rv }).unwrap();
        }
        let data = EventDotData { hash: dot.hash, dot_x: cx, dot_y: cy, title };
        return registry.render("dot_template", &WithRv { data: &data, rv }).unwrap();
    }
    // D42.1: the ƒ on its dot, as rv3 draws it.
    call_on_dot_svg(&title, &rv, dot.hash, cx, cy, dot.drop, raised)
}

/// A dot the model painter drew, with no call icon on it.
fn render_glyph(glyph: &PaintedGlyph, registry: &Handlebars) -> String {
    // `glyph.title` is already serialized via `statement::serialize_tooltip_tagged` in `single.rs`.
    let (hash, x, y, title, rv) = (glyph.hash, glyph.x, glyph.y, glyph.title.clone(), glyph.rv.clone());
    if glyph.drop {
        let data = DropDotData {
            hash, dot_x: x, dot_y: y, title,
            p1x: x - 3, p1y: y - 1, p2x: x + 3, p2y: y - 1, p3x: x, p3y: y + 3,
        };
        registry.render("drop_dot_template", &WithRv { data: &data, rv }).unwrap()
    } else {
        let data = EventDotData { hash, dot_x: x, dot_y: y, title };
        registry.render("dot_template", &WithRv { data: &data, rv }).unwrap()
    }
}

/// D42.1: a call's icon on a dot the model painter drew, drawn over the
/// dot as rv3 draws it: on its centre, or 14 px above it where an arrow's
/// head lands on the dot (`raised`) or the drop notch is drawn in it. The
/// icon and the dot each keep their own tooltip: over the centre only the
/// icon's glyph is the icon's hover target, so the rest of the dot is
/// still the dot's (rv3 merged the two texts into one target).
fn render_call_on_glyph(glyph: &PaintedGlyph, call: &PendingDot, registry: &Handlebars, raised: bool, ctx: &RenderCtx) -> String {
    let y = if raised || glyph.drop { glyph.y - 14 } else { glyph.y };
    let (title, segs) = pending_dot_title(call);
    let data = FunctionDotData { hash: call.hash, x: glyph.x, y, title };
    let hit = if y == glyph.y { " pointer-events=\"visibleStroke\"" } else { "" };
    registry.render("function_dot_template", &WithRv { data: &data, rv: pending_dot_rv(call, &segs, ctx) + hit }).unwrap()
}

/// D42.1: an event dot with a call's `f` on it, one hover target for
/// both, drawn as rv3 draws it: the icon over the dot's centre, or 14 px
/// above it where an arrow's head lands on the dot (`raised`) or the drop
/// notch is drawn in it.
fn call_on_dot_svg(title: &str, rv: &str, hash: u64, cx: i64, cy: i64, drop: bool, raised: bool) -> String {
    let icon_y = if raised || drop { cy - 14 } else { cy };
    let notch = if drop {
        format!(
            "            <polygon points=\"{},{} {},{} {},{}\" style=\"fill: var(--rv-drop-notch); stroke: none; pointer-events: none;\"/>\n",
            cx - 3, cy - 1, cx + 3, cy - 1, cx, cy + 3,
        )
    } else {
        String::new()
    };
    format!(
        "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
         \x20           <circle cx=\"{cx}\" cy=\"{cy}\" r=\"5\" data-hash=\"{hash}\"/>\n\
         {notch}\
         \x20           <use xlink:href=\"#functionDot\" data-hash=\"{hash}\" x=\"{cx}\" y=\"{icon_y}\"/>\n\
         \x20       </g>\n",
    )
}

#[derive(Debug, Clone)]
pub struct TimelineColumnData {
    pub name: String,
    pub x_val: i64,
    pub title: String,
    pub is_ref: bool,
    pub is_struct_group: bool,
    pub is_member: bool,
    pub owner: u64
}

#[derive(Serialize)]
pub(super) struct TimelinePanelData {
    labels: String,
    dots: String,
    timelines: String,
    ref_line: String,
    arrows: String
}

impl TimelinePanelData {
    fn empty() -> Self {
        TimelinePanelData { labels: String::new(), dots: String::new(), timelines: String::new(),
            ref_line: String::new(), arrows: String::new() }
    }
}

#[derive(Serialize)]
struct ResourceAccessPointLabelData {
    x_val: i64,
    y_val: i64,
    hash: String,
    name: String,
    title: String,
    rv: String,
}

#[derive(Serialize)]
struct EventDotData {
    hash: u64,
    dot_x: i64,
    dot_y: i64,
    title: String,
}

// Variant of EventDotData carrying the inner-triangle vertices for the
// drop-dot visual (rendered when an owner goes out of scope while still
// holding its resource). Computed at render time from the dot's center
// so the triangle fits cleanly inside the 5px-radius circle.
#[derive(Serialize)]
struct DropDotData {
    hash: u64,
    dot_x: i64,
    dot_y: i64,
    title: String,
    p1x: i64,
    p1y: i64,
    p2x: i64,
    p2y: i64,
    p3x: i64,
    p3y: i64,
}

#[derive(Serialize)]
struct FunctionDotData {
    hash: u64,
    x: i64,
    y: i64,
    title: String
}

#[derive(Serialize)]
struct ArrowData {
    coordinates: Vec<(f64, f64)>,
    coordinates_hbs: String,
    // Pre-rendered "x1,y1 x2,y2 x3,y3" for the arrow head triangle,
    // drawn inline as a sibling polygon of the polyline so that the
    // head shares the same hover region as the shaft. Replaces the
    // marker-end approach (markers live in a separate <defs> scope
    // and don't inherit hover events from the referencing element).
    head_points: String,
    title: String,
    rv: String,
    /// The arrow's (event id, line) and the names of its two ends, as
    /// `data-rv-var` / `data-rv-to` give them (`Drawn`).
    #[serde(skip)]
    key: (usize, usize),
    #[serde(skip)]
    names: (String, String),
    #[serde(skip)]
    columns: (Option<u64>, Option<u64>),
    #[serde(skip)]
    event: &'static str,
    /// An arrow from a column to itself (a literal's or static's borrow
    /// ending, drawn beside the column) drawn on the dot's right instead
    /// of its left (`ArrowLanes::self_right`).
    #[serde(skip)]
    self_right: bool,
}

#[derive(Serialize)]
struct FunctionLogoData {
    hash: u64,
    x: i64,
    y: i64,
    title: String,
    rv: String,
}

#[derive(Serialize)]
struct BoxData {
    name: u64,
    hash: u64,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
    title: String
}


#[derive(Serialize, Clone)]
struct VerticalLineData {
    line_class: String,
    hash: u64,
    x1: f64,
    x2: f64,
    y1: i64,
    y2: i64,
    title: String,
    opacity: f64,
    /// SVG `stroke-dasharray`. "none" for a solid line; "4 3" or
    /// similar to dash an inactive (Gray-state) branch column so
    /// readers can tell which lines a given branch is "passive" on.
    dasharray: String,
    /// The lane's own attributes, then the line's (`append_line`).
    rv: String,
    /// What the line is.
    #[serde(skip)]
    of: Rv,
    #[serde(skip)]
    round_cap: bool,
}

#[derive(Serialize, Clone, Debug)]
struct HollowPaint {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    x3: f64,
    y3: f64,
    x4: f64,
    y4: f64,
}

#[derive(Serialize, Clone, Debug)]
struct HollowLineData {
    paint: HollowPaint,
    line_class: String,
    hash: u64,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    x3: f64,
    y3: f64,
    x4: f64,
    y4: f64,
    title: String,
    opacity: f64,
    /// Mirrors VerticalLineData::dasharray; propagated through
    /// `compute_hollow_line_data` so a Gray-state hollow segment
    /// renders dashed.
    dasharray: String,
    rv: String,
}

#[derive(Serialize)]
struct OutputStringData {
    struct_name: String,
    struct_instance: String,
    struct_members: String
}

/// Look up the (parent_panel, members_panel) entry for a struct
/// owner key, lazy-inserting an empty pair if missing.
///
/// Why: `output[parent_hash]` is created on-demand by `append_line`
/// when a Timeline's `states` produces at least one drawable
/// segment. A parent struct whose history is "exists but never had
/// a real ownership / borrow event" produces no such segment, so
/// `append_line` skips it and the entry never appears. Subsequent
/// passes (labels, dots, arrows, refs) still iterate the column
/// layout and would unwrap None for that owner key — so route every
/// per-owner write through here instead of `.get_mut(...).unwrap()`.
fn ensure_owner_entry<'a>(
    output: &'a mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    owner_key: i64,
) -> &'a mut (TimelinePanelData, TimelinePanelData) {
    output.entry(owner_key).or_insert_with(|| {
        let blank = || TimelinePanelData {
            labels: String::new(),
            dots: String::new(),
            timelines: String::new(),
            ref_line: String::new(),
            arrows: String::new(),
        };
        (blank(), blank())
    })
}

pub(crate) fn render_timeline_panel(visualization_data : & mut VisualizationData, ctx: &mut RenderCtx) -> (String, i32, i32) {
    ctx.column_ids = single::column_identities(visualization_data, &ctx.bodies);
    ctx.header_notes.clear();
    ctx.header_bindings.clear();
    /* Template creation */
    let mut registry = Handlebars::new();
    prepare_registry(&mut registry);

    let mut structs_info = StructsInfo { structs: Vec::new() };

    // hash -> TimelineColumnData
    let (resource_owners_layout, width) = compute_column_layout(visualization_data, &mut structs_info, &ctx.bodies);

    let mut output : BTreeMap<i64, (TimelinePanelData, TimelinePanelData)> = BTreeMap::new();
    output.insert(-1, (TimelinePanelData{ labels: String::new(), dots: String::new(), timelines: String::new(), 
        ref_line: String::new(), arrows: String::new() }, TimelinePanelData{ labels: String::new(), dots: String::new(), 
            timelines: String::new(), ref_line: String::new(), arrows: String::new() })); 
    // Note: key {-1} = non-struct timelines
    
    // The single-source renderer: the model's strokes, dots and
    // arrows; the walk's column headers.
    let (bottom, width) = single::render(&mut output, visualization_data, &resource_owners_layout, &registry, width, ctx);
    if std::env::var_os("RV3_ARROW_TIMING").is_some() { eprintln!("RV3_ARROW_TIMING single done, bottom {bottom}"); }
    // (No header over a column with nothing drawn, `single::hidden_columns`.)
    let mut labelled: BTreeMap<u64, TimelineColumnData> = resource_owners_layout.iter().map(|(h, c)| (*h, c.clone())).collect();
    // (lfM, D62: a never-runs note whose function draws only these columns.)
    // (S5: each note's statement segment, for the header's `data-rv-stmt`.)
    let mut header_segs: BTreeMap<u64, Vec<super::statement::Seg>> = BTreeMap::new();
    for (hash, notes) in std::mem::take(&mut ctx.header_notes) {
        if let Some(column) = labelled.get_mut(&hash) {
            for (note, tokens) in notes {
                column.title = format!("{}. {note}", column.title.trim_end_matches('.'));
                header_segs.entry(hash).or_default().push(super::statement::Seg { tokens, qualifier: String::new(), text: note });
            }
        }
    }
    for (hash, token) in std::mem::take(&mut ctx.header_bindings) {
        if let Some(column) = labelled.get(&hash) {
            // Do not bind a mixed declaration or a separate shadow note.
            if !header_segs.contains_key(&hash) && (column.title.ends_with(", immutable") || column.title.ends_with(", mutable")) {
                header_segs.insert(hash, vec![super::statement::Seg {
                    tokens: vec![token], qualifier: String::new(), text: column.title.clone(),
                }]);
            }
        }
    }
    render_labels_string(&mut output, &labelled, &header_segs, &visualization_data.fn_start_lines, &visualization_data.raised_headers, &registry, &ctx.column_ids, &ctx.drawing, ctx.contract.enabled());
    render_struct_box(&mut output, &structs_info, &visualization_data.fn_start_lines, &visualization_data.raised_headers, &registry);
    // (clos1: inline closures' frames, beneath every mark.)
    let mut output_string = single::closure_inline::frames_svg(visualization_data, &ctx.bodies, width, &ctx.drawing);
    for (hash, (timelinepanel, member_timelinepanel)) in output {
        let struct_name = if hash == -1 { String::from("non-struct") } else {
            visualization_data.get_name_from_hash(&(hash as u64)).unwrap_or_default()
        };
        let output_data = OutputStringData {
            struct_name,
            struct_instance: registry.render("timeline_panel_template", &timelinepanel).unwrap(),
            struct_members: registry.render("timeline_panel_template", &member_timelinepanel).unwrap(),
        };
        output_string.push_str(&registry.render("struct_template", &output_data).unwrap());
    }
    if std::env::var_os("RV3_ARROW_TIMING").is_some() { eprintln!("RV3_ARROW_TIMING panel done"); }
    (output_string, width, bottom as i32)
}

fn prepare_registry(registry: &mut Handlebars) {
    // We want to preserve the inputs `as is`, and want to make no changes based on html escape.
    registry.register_escape_fn(handlebars::no_escape);

    // Arrows come before events so dots and function icons paint (and
    // hit-test) above the arrow shafts that start or end at their centres.
    let timeline_panel_template =
        "    <g id=\"labels\">\n{{ labels }}    </g>\n\n    \
        <g id=\"timelines\">\n{{ timelines }}    </g>\n\n    \
        <g id=\"ref_line\">\n{{ ref_line }}    </g>\n\n    \
        <g id=\"arrows\">\n{{ arrows }}    </g>\n\n    \
        <g id=\"events\">\n{{ dots }}    </g>";

    let struct_template  = 
        "    <g id=\"{{struct_name}}\">\n\
             \t<g class=\"struct_instance\">\n{{ struct_instance }}</g>\n\
             \t<g class=\"struct_members\">\n{{ struct_members }}</g>\n\
             \t</g>\n    ";
    
    let label_template =
        "        <text x=\"{{x_val}}\" y=\"{{y_val}}\" style=\"text-anchor:middle\" data-hash=\"{{hash}}\" class=\"label tooltip-trigger\" data-tooltip-text=\"{{title}}\"{{rv}}>{{name}}</text>\n";
    let dot_template =
        "        <circle cx=\"{{dot_x}}\" cy=\"{{dot_y}}\" r=\"5\" data-hash=\"{{hash}}\" class=\"tooltip-trigger\" data-tooltip-text=\"{{title}}\"{{rv}}/>\n";
    // Used for Owner end-of-scope dots when the owner is still
    // holding the resource at that point — i.e. the resource is
    // dropped here. The visual is a normal dot with a small white
    // down-pointing triangle inside, so users can see that a drop
    // happened without having to hover for the tooltip. The
    // surrounding <g> carries the same hash + tooltip metadata as a
    // regular dot so existing UI behavior (highlighting on hash
    // hover, tooltip text) is unchanged.
    let drop_dot_template =
        "        <g data-hash=\"{{hash}}\" class=\"tooltip-trigger\" data-tooltip-text=\"{{title}}\"{{rv}}>\n            <circle cx=\"{{dot_x}}\" cy=\"{{dot_y}}\" r=\"5\"/>\n            <polygon points=\"{{p1x}},{{p1y}} {{p2x}},{{p2y}} {{p3x}},{{p3y}}\" style=\"fill: var(--rv-drop-notch); stroke: none; pointer-events: none;\"/>\n        </g>\n";
    let function_dot_template =    
        "        <use xlink:href=\"#functionDot\" data-hash=\"{{hash}}\" x=\"{{x}}\" y=\"{{y}}\" class=\"tooltip-trigger\" data-tooltip-text=\"{{title}}\"{{rv}}/>\n";
    let function_logo_template =
        "        <text x=\"{{x}}\" y=\"{{y}}\" data-hash=\"{{hash}}\" class=\"functionLogo tooltip-trigger fn-trigger\" data-tooltip-text=\"{{title}}\"{{rv}}>f</text>\n";
    // Arrow = shaft (polyline) + head (polygon) wrapped in a single
    // <g class="tooltip-trigger"> so the pair is treated as one
    // hover target: hovering either child triggers `:hover` on the
    // group, which runs the glow filter over the whole arrow and
    // bubbles the mousemove event up to the listener on the group.
    // Previously each child carried its own tooltip-trigger and
    // glowed independently, which made the shaft and head feel like
    // two separate things.
    //
    // Replaces the older marker-end="url(#arrowHead)" approach —
    // markers live in <defs> scope and don't receive hover events
    // from the polylines that reference them.
    let arrow_template =
        "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{{title}}\"{{rv}}>\n            <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{{coordinates_hbs}}\" style=\"fill: none;\"/>\n            <polygon points=\"{{head_points}}\" class=\"arrow-head\"/>\n        </g>\n";
    let vertical_line_template =
        "        <line data-hash=\"{{hash}}\" class=\"{{line_class}} tooltip-trigger\" x1=\"{{x1}}\" x2=\"{{x2}}\" y1=\"{{y1}}\" y2=\"{{y2}}\" data-tooltip-text=\"{{title}}\"{{rv}} style=\"opacity: {{opacity}}; stroke-dasharray: {{dasharray}};\"/>\n";
    let hollow_line_template =
        "        <path data-hash=\"{{hash}}\" class=\"hollow tooltip-trigger\" style=\"fill:transparent;\" d=\"M {{x1}},{{y1}} V {{y2}} h 3.5 V {{y1}} h -3.5\" data-tooltip-text=\"{{title}}\"/>\n";
    // Hollow column rendering: two parallel `<line>` elements,
    // one per side of the strip. No closing horizontal at top or
    // bottom — those were the source of the "stray dash tick" at
    // segment boundaries (closed/open paths drew a dashed
    // horizontal connector that appeared as an extra mark where a
    // dashed segment met a solid one). Two independent lines have
    // `stroke-linecap: butt` by default, so adjacent state
    // segments — dashed leading + solid body + dashed trailing —
    // meet at exact y-coordinates with nothing between them, and
    // the column reads as one continuous strip with two textures.
    // Hollow column = two thin parallel lines plus a transparent
    // fill polygon over the gap between them. The polygon catches
    // mouse events in the strip's interior so hovering anywhere
    // inside the column (not just precisely on a line) fires the
    // wrapping `<g>`'s tooltip + glow. Without it, the cursor had
    // to land on one of the 1.5px line strokes to highlight.
    // (Same hover-capture pattern as branch strips in render_branch_run.)
    let new_hollow_line_template = "<g class=\"tooltip-trigger\" data-tooltip-text=\"{{title}}\"{{rv}}>\n            <line data-hash=\"{{hash}}\" class=\"hollow\" x1=\"{{paint.x1}}\" y1=\"{{paint.y1}}\" x2=\"{{paint.x2}}\" y2=\"{{paint.y2}}\" style=\"stroke-opacity: {{opacity}}; stroke-dasharray: {{dasharray}};\"/>\n            <line data-hash=\"{{hash}}\" class=\"hollow\" x1=\"{{paint.x4}}\" y1=\"{{paint.y4}}\" x2=\"{{paint.x3}}\" y2=\"{{paint.y3}}\" style=\"stroke-opacity: {{opacity}}; stroke-dasharray: {{dasharray}};\"/>\n            <polygon data-hash=\"{{hash}}\" points=\"{{x1}},{{y1}} {{x2}},{{y2}} {{x3}},{{y3}} {{x4}},{{y4}}\" style=\"fill:transparent; stroke:none; pointer-events:fill;\"/>\n        </g>\n";
    // Borrow-region trapezoids — visible as outlines (fill is
    // transparent), but `pointer-events:all` makes the fill area
    // hit-test too so hovering anywhere inside the trapezoid fires
    // the tooltip + glow, not just on the 2px outline strokes.
    let solid_ref_line_template =
        "        <path data-hash=\"{{hash}}\" class=\"mutref {{line_class}} tooltip-trigger\" style=\"fill:transparent; stroke-width: 2px !important; pointer-events: all;\" d=\"M {{x1}} {{y1}} l {{dx}} {{dy}} v {{v}} l -{{dx}} {{dy}}\" data-tooltip-text=\"{{title}}\"{{rv}}/>\n";
    let hollow_ref_line_template =
        "        <path data-hash=\"{{hash}}\" class=\"staticref tooltip-trigger\" style=\"fill: transparent; pointer-events: all;\" stroke-width=\"2px\" stroke-dasharray=\"3\" d=\"M {{x1}} {{y1}} l {{dx}} {{dy}} v {{v}} l -{{dx}} {{dy}}\" data-tooltip-text=\"{{title}}\"{{rv}}/>\n";
    let box_template =
        "        <rect id=\"{{name}}\" x=\"{{x}}\" y=\"{{y}}\" rx=\"20\" ry=\"20\" width=\"{{w}}\" height=\"{{h}}\" style=\"fill:var(--rv-struct-fill);stroke:var(--rv-struct-stroke);stroke-width:3;opacity:0.1\" pointer-events=\"none\" />\n";

    assert!(
        registry.register_template_string("new_hollow_line_template", new_hollow_line_template).is_ok()
    );
    assert!(
        registry.register_template_string("struct_template", struct_template).is_ok()
    );
    assert!(
        registry.register_template_string("timeline_panel_template", timeline_panel_template).is_ok()
    );
    assert!(
        registry.register_template_string("label_template", label_template).is_ok()
    );
    assert!(
        registry.register_template_string("dot_template", dot_template).is_ok()
    );
    assert!(
        registry.register_template_string("drop_dot_template", drop_dot_template).is_ok()
    );
    assert!(
        registry.register_template_string("arrow_template", arrow_template).is_ok()
    );
    assert!(
        registry.register_template_string("vertical_line_template", vertical_line_template).is_ok()
    );
    assert!(
        registry.register_template_string("function_dot_template", function_dot_template).is_ok()
    );
    assert!(
        registry.register_template_string("function_logo_template", function_logo_template).is_ok()
    );
    assert!(
        registry.register_template_string("hollow_line_template", hollow_line_template).is_ok()
    );
    assert!(
        registry.register_template_string("solid_ref_line_template", solid_ref_line_template).is_ok()
    );
    assert!(
        registry.register_template_string("hollow_ref_line_template", hollow_ref_line_template).is_ok()
    );
    assert!(
        registry.register_template_string("box_template", box_template).is_ok()
    );
}

 
// Header labels are monospace at 0.875em (14px); a glyph is about
// 0.6em wide. Round up so the estimate errs towards more room.
const LABEL_CHAR_PX: i64 = 9;
// Minimum blank space between two neighbouring header labels.
const LABEL_GAP: i64 = 10;
// Blank space between a struct box's edge and the label inside it that
// reaches furthest (#477). Neighbouring labels keep this much extra
// room so a widened box doesn't touch them.
const BOX_PAD: i64 = 6;

fn label_half_width(chars: i64) -> i64 {
    (chars * LABEL_CHAR_PX + 1) / 2
}

// Returns: a binary tree map from the hash of the ResourceOwner to its Column information
fn compute_column_layout<'a>(
    visualization_data: &'a mut VisualizationData,
    structs_info: &'a mut StructsInfo,
    bodies: &[single::SingleBody],
) -> (BTreeMap< u64, TimelineColumnData>, i32) {
    let mut resource_owners_layout = BTreeMap::new();
    let mut max_x: i64 = 0;
    let mut extent_map: HashMap<u64, (i64, i64)> = HashMap::new();

    // get the left/right extent of each timeline (in BRANCH_WEIGHT units):
    // the room its places' lane trees reserve, `single::column_extents`.
    let model_extents = single::column_extents(visualization_data, bodies);
    for h in visualization_data.timelines.keys() {
        extent_map.insert(*h, model_extents.get(h).copied().unwrap_or((0, 0)));
    }

    // Group RAPs by their owning fn so each fn's columns get their
    // own x-axis (restarting from 0). Different fns occupy different
    // y ranges, so columns sharing x positions across fns don't
    // collide visually. Within a group, hashes are sorted to keep
    // declaration order.
    let mut by_fn: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
    // (lfF: no slot for a column the single renderer draws nothing for,
    // `single::placeless_columns`.)
    let placeless = single::placeless_columns(visualization_data, bodies);
    for (hash, timeline) in visualization_data.timelines.iter() {
        if matches!(timeline.resource_access_point, ResourceAccessPoint::Function(_)) || placeless.contains(hash) {
            continue;
        }
        let fn_line = visualization_data.fn_start_lines.get(hash).copied().unwrap_or(0);
        by_fn.entry(fn_line).or_default().push(*hash);
    }
    // A pattern binding drawn side by side with the variable it binds
    // from (`if let Some(a) = &x && let Some(b) = y {`) gets its column
    // right after that variable's, so that their arrows don't overlap
    // (#510): x, a, y, b.
    for hashes in by_fn.values_mut() {
        for (from, to) in &visualization_data.binding_columns {
            let (Some(_), Some(j)) = (hashes.iter().position(|h| h == from), hashes.iter().position(|h| h == to)) else { continue };
            let to = hashes.remove(j);
            let i = hashes.iter().position(|h| h == from).unwrap_or(j);
            hashes.insert(i + 1, to);
        }
    }

    // Reference projections share the normal header cartouche.
    // They stay out of the ownership hierarchy: in particular the
    // parent reference does not drop its referent.
    let via=|h:&u64|match &visualization_data.timelines[h].resource_access_point {
        ResourceAccessPoint::Owner(owner)=>owner.borrowed_via,
        _=>None,
    };
    let mut borrowed_parents=BTreeSet::new();
    if crate::body_columns::event_fields(){
        for hashes in by_fn.values_mut(){
            let mut children=BTreeMap::<u64,Vec<u64>>::new();
            for &h in hashes.iter(){
                if let Some(parent)=via(&h).filter(|p|hashes.contains(p)){
                    children.entry(parent).or_default().push(h);
                    borrowed_parents.insert(parent);
                }
            }
            if !children.is_empty(){
                let mut ordered=Vec::with_capacity(hashes.len());
                for &h in hashes.iter(){
                    if via(&h).is_some_and(|p|borrowed_parents.contains(&p)){continue}
                    ordered.push(h);
                    if let Some(fields)=children.get(&h){ordered.extend(fields)}
                }
                *hashes=ordered;
            }
        }
    }
    // If two functions share a source row, the next header is
    // already visible at the end of the first function's timeline.
    // Reserve disjoint column intervals on that boundary. In every
    // other case the new function can start at the left as usual.
    let mut boundary = BTreeMap::<usize, i64>::new();
    let starts = &visualization_data.fn_source_lines;
    for hashes in by_fn.values() {
        // Panel rows can be shifted by arrow lanes. Compare source
        // lines on both sides, before the panel's inserted rows.
        let mut x = hashes.iter()
            .filter_map(|h| boundary.get(&starts.get(h)?.line))
            .copied().max().unwrap_or(0);
        let mut owner: i64 = -1;
        let mut owner_x: i64 = 0;
        let mut last_x: i64 = 0;
        // Half the header-label widths of the open struct's first and
        // last columns (#477): the box must reach past both.
        let mut owner_half: i64 = 0;
        let mut last_half: i64 = 0;
        // Half the header-label width of the previous column in this
        // fn, so the next column can keep clear of it (#361).
        let mut prev_label: Option<(i64, i64)> = None; // (centre x, half width)

        for hash in hashes {
            let timeline = &visualization_data.timelines[hash];
            let name = match visualization_data.get_name_from_hash(hash) {
                Some(_name) => _name,
                None => panic!("internal state: no variable has hash {}", hash),
            };
            // Sized by what's shown (`SCOPE_MARK`s aren't).
            let shown = crate::expr_visitor_utils::display_text(&name);
            let mut x_space = cmp::max(70, (&(shown.len() as i64) - 1) * 13);
            let (extent_left, extent_right) = *extent_map.get(hash).unwrap();
            let left_px = extent_left * BRANCH_WEIGHT;
            let right_px = extent_right * BRANCH_WEIGHT;
            x = x + x_space + left_px;
            let title = match visualization_data.is_mut(hash) {
                true => String::from("mutable"),
                false => String::from("immutable"),
            };
            let mut ref_bool = false;

            let borrowed_via=via(hash);
            // render reference label
            let label_len = if timeline.resource_access_point.is_ref() {
                let temp_name = shown.clone() + "|*" + &shown;
                x = x - x_space;
                x_space = cmp::max(90, (&(temp_name.len() as i64) - 1) * 7);
                x = x + x_space;
                ref_bool = true;
                temp_name.chars().count() as i64
            } else {
                shown.chars().count() as i64
            };

            // Labels are centred on their column, so the previous
            // label's right half and this label's left half share the
            // gap between the two columns. The spacing above only
            // looks at this column's own name, so a long label on the
            // left (`h.e.part|*h.e.part`) ran into a short one on its
            // right (#361). Widen the gap just enough when that would
            // happen; columns that already fit keep their position.
            let label_half = label_half_width(label_len);
            let rap = &timeline.resource_access_point;
            let starts_struct = rap.is_struct_group() && !rap.is_member() || borrowed_parents.contains(hash);
            let extends_open_struct = owner != -1 && (rap.is_member() &&
                rap.get_owner() as i64 == owner || borrowed_via==Some(owner as u64));
            if let Some((prev_x, prev_half)) = prev_label {
                // A struct box ends after the previous column or starts
                // at this one: leave room for the box padding too.
                let mut needed = prev_half + label_half + LABEL_GAP;
                if owner != -1 && !extends_open_struct {
                    needed += BOX_PAD;
                }
                if starts_struct {
                    needed += BOX_PAD;
                }
                if x - prev_x < needed {
                    x = prev_x + needed;
                }
            }
            prev_label = Some((x, label_half));
            let label_x = x;

            let styled_name = styled_name_html(&name);

            // Struct boxes: a box spans a struct's own column and the
            // columns of its members that directly follow it (members
            // are registered right after their struct, so their hashes
            // are contiguous). A member extends the open box only if it
            // belongs to that struct (`get_owner`), and a new struct
            // closes the open box and opens its own, so two structs
            // declared back to back get one box each. `last_x` starts
            // at the struct's own column: a struct none of whose fields
            // got a column (none was ever used) gets a box around its
            // own label rather than a negative width (#192).
            if owner != -1 && !extends_open_struct {
                structs_info.structs.push((owner, owner_x, last_x, owner_half, last_half));
                owner = -1;
            }
            if starts_struct {
                owner = *rap.hash() as i64;
                owner_x = x;
                last_x = x;
                owner_half = label_half;
                last_half = label_half;
            } else if extends_open_struct {
                last_x = x;
                last_half = label_half;
            }

            resource_owners_layout.insert(*hash, TimelineColumnData
                {
                    name: name.clone(),
                    x_val: x,
                    // (nfix1, F2: declarations of differing mutability are
                    // each named by the note, never one word for all.)
                    title: styled_name.clone()
                        + &(if visualization_data.shadow_notes.get(hash).is_some_and(|n| !hover_messages::mixed_mutability_words(&n.mutability).is_empty()) {
                            String::new()
                        } else { ", ".to_owned() + &title })
                        + &hover_messages::shadowed_name_note(&name, visualization_data.shadow_notes.get(hash)),
                    is_ref: ref_bool,
                    is_struct_group: timeline.resource_access_point.is_struct_group(),
                    is_member: timeline.resource_access_point.is_member(),
                    owner: timeline.resource_access_point.get_owner(),
                });
            x += right_px;
            // Keep the rightmost label inside the panel (its width is
            // max_x + 100).
            max_x = cmp::max(max_x, label_x + label_half + LABEL_GAP - 100);
        }
        // Finalize any open struct group at the end of this fn
        // (same trailing-struct fix as before, scoped per-fn).
        if owner != -1 {
            structs_info.structs.push((owner, owner_x, last_x, owner_half, last_half));
        }
        max_x = cmp::max(max_x, x);
        if crate::text_oracle::v2::enabled() {
            for body in bodies.iter().filter(|b| b.closing_line > b.fn_line &&
                hashes.iter().any(|h| starts.get(h).is_some_and(|start| start.body == b.function.body))) {
                let edge = prev_label.map_or(x, |(at, half)| x.max(at + half + BOX_PAD));
                let prior = boundary.entry(body.closing_line).or_default();
                *prior = (*prior).max(edge + LABEL_GAP);
            }
        }
    }

    (resource_owners_layout, (max_x as i32) + 100)
}

/// How many rows above its fn's signature the column header of `hash` is
/// drawn: one, or two over a one-line conditional's fork on the signature
/// row (`VisualizationData::raised_headers`, #1342).
fn header_rows_up(raised_headers: &HashSet<u64>, hash: u64) -> i64 {
    if raised_headers.contains(&hash) { 2 } else { 1 }
}

fn render_labels_string(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    header_segs: &BTreeMap<u64, Vec<super::statement::Seg>>,
    fn_start_lines: &HashMap<u64, usize>,
    raised_headers: &HashSet<u64>,
    registry: &Handlebars,
    column_ids: &BTreeMap<u64, String>,
    drawing: &rv_attrs::Drawing,
    contract_enabled: bool,
) {
    // Default label-y matches the legacy "all labels at the top of
    // the SVG" behavior; per-fn RAPs override below.
    const DEFAULT_LABEL_Y: i64 = FIRST_ROW_Y - 20;
    for (hash, column_data) in resource_owners_layout.iter() {
        // Position the label on the row directly above the fn's
        // first source line so each fn gets its own label header
        // adjacent to its body. `get_y_axis_pos(line)` is the
        // baseline for source line `line`; subtracting LINE_SPACE
        // puts us on the row above. Falls back to the legacy
        // top-of-svg position for RAPs without an fn association
        // (e.g. globals — none today, but defensive).
        let y_val = match fn_start_lines.get(hash) {
            // A row higher over a one-line conditional's fork (#1342).
            Some(&line) => get_y_axis_pos(line) - LINE_SPACE * header_rows_up(raised_headers, *hash),
            None => DEFAULT_LABEL_Y,
        };
        let mut data = ResourceAccessPointLabelData {
            x_val: column_data.x_val,
            y_val,
            hash: hash.to_string(),
            name: column_data.name.clone(),
            title: super::statement::serialize_plain(&column_data.title),
            rv: drawing.slot(Rv::new(rv_attrs::HEADER).var_for(*hash, &column_data.name, column_ids)
                .stmts(header_segs.get(hash).map_or(&[][..], Vec::as_slice), contract_enabled)),
        };

        if column_data.is_ref {
            let new_name = column_data.name.to_owned() + "<tspan stroke=\"none\">|</tspan>*" + &column_data.name;
            data.name = new_name;
        }

        // push to individual timelines
        if column_data.is_struct_group {
            let owner_entry = ensure_owner_entry(output, column_data.owner as i64);
            if column_data.is_member {
                owner_entry.1.labels.push_str(&registry.render("label_template", &data).unwrap());
            } else {
                owner_entry.0.labels.push_str(&registry.render("label_template", &data).unwrap());
            }
        }
        else {
            output.get_mut(&-1).unwrap().0.labels.push_str(&registry.render("label_template", &data).unwrap());
        }
    }
}


fn unreachable_binding(vd: &VisualizationData, rap: &ResourceAccessPoint) -> Option<bool> {
    let local = rap.scope_local()?;
    let body = vd.fn_source_lines.get(rap.hash())?.body;
    vd.state_table.unreachable_bindings.get(&body)?.get(&local).copied()
}

fn option_ref_copy(vd: &VisualizationData, hash: &u64, _name: &str, row: Option<usize>) -> Option<bool> {
    let fn_line = *vd.fn_source_lines.get(hash)?;
    let mut copies = vd.column_places.get(hash)?.iter().map(|place|
        vd.state_table.option_ref_copy(fn_line, place, row.map(|r| vd.svg_rows().model_row(SvgRow(r)).0)));
    let first = copies.next()??;
    copies.all(|copy| copy == Some(first)).then_some(first)
}

/// Which side of its dot a call's logo goes on by default: an arm dot is
/// off its column's own x, so its outer side is away from the column, clear
/// of its other legs. `None` on the trunk.
fn diamond_arm_outer_left(hash: &u64, ro_layout: &BTreeMap<u64, TimelineColumnData>, x: i64, arrows: &ArrowPass) -> Option<bool> {
    let parent_x = ro_layout.get(hash)?.x_val;
    // (the side with no other lane of the column within a logo's
    // reach: a head beside a sibling arm's lane runs along it)
    let near = |left: bool| arrows.lanes.get(hash).is_some_and(|lanes| lanes.iter()
        .any(|&lx| lx != x && if left { lx < x && x - lx <= 32 } else { lx > x && lx - x <= 32 }));
    if x != parent_x {
        match (near(true), near(false)) {
            (false, true) => return Some(true),
            (true, false) => return Some(false),
            _ => {}
        }
    }
    (x != parent_x).then_some(x < parent_x)
}

/// A given arrow's logo moved out past the column's other lanes within its
/// reach on that side (a head or logo beside a sibling arm's lane lies
/// along it): how many px further out.
fn given_lane_extension(hash: &u64, x: i64, right: bool, reach: i64, arrows: &ArrowPass) -> i64 {
    arrows.lanes.get(hash).and_then(|lanes| lanes.iter()
        .filter(|&&lx| if right { lx > x && lx - x <= reach } else { lx < x && x - lx <= reach })
        .map(|&lx| (lx - x).abs()).max()).map_or(0, |far| (far + 12 - reach).max(0))
}

/// Leave the same end of the arrow at its dot. Move the other end
/// and its italic f together if a branch shoulder runs through the f.
/// The cap, stem and foot are offset from the text's baseline origin.
fn clear_logo(dots: &DotLayer, x: i64, y: i64, right: bool, inward: i64) -> i64 {
    if !crate::text_oracle::v2::enabled() {
        return 0;
    }
    let y = y as f64;
    let near = |&((a, b), (c, d)): &Piece| {
        b.min(d) < y + 9.0 && b.max(d) > y - 19.0
            && a.min(c) < x as f64 + 35.0 && a.max(c) > x as f64 - 29.0
    };
    let free = |offset: i64| {
        let x = (x + if right { offset } else { -offset }) as f64;
        dots.legs.iter().chain(&dots.cols).chain(&dots.branch_cols)
            .copied().filter(near).all(|piece| {
                off_piece((x + 6.0, y - 11.0), piece) > 8.5
                    && off_piece((x + 3.5, y - 5.0), piece) > 6.5
                    && off_piece((x - 1.0, y + 2.5), piece) > 8.0
            })
    };
    if free(0) {
        return 0;
    }
    // A call taking a value has a short head. Fit that head and
    // the glyph before the neighbouring rail whenever possible.
    // A result pointing back at its dot needs its whole shaft.
    (-inward..0).rev().chain(1..=20).find(|&d| {
        let next = x + if right { d } else { -d };
        next >= 3 && free(d) && !dots.positions.iter().any(|&(u,v)| {
            (v as f64 - y + 5.0).abs() < 15.0 && (u - next - 3).abs() < 13
        })
    }).unwrap_or(0)
}

/// Explicit per-pass arrow state owned by `RenderCtx::arrows`, replacing the
/// 18 former `ARROW_*` thread-locals and all 6 per-render `Box::leak`s.
#[derive(Default)]
pub(crate) struct ArrowPass {
    /// The arrows the arrow pass draws (`single::render` / `plan_arrow_stack_rows`).
    events: Vec<(usize, GivenArrow)>,
    /// Their rows' events.
    line_map: BTreeMap<usize, Vec<GivenArrow>>,
    /// Where the given arrows' ends are drawn: the column at the x of its dot on
    /// that row, by `(event id, column hash)`.
    ends: BTreeMap<(usize, u64), TimelineColumnData>,
    /// D50, D59: the given arrows' bundles (`Bundles::of`).
    bundles: Bundles,
    /// D59: the given arrows' probes, row by row (`ArrowBudget`).
    budget: std::cell::RefCell<Option<ArrowBudget>>,
    /// A given arrow's title from its model record.
    titles: BTreeMap<usize, String>,
    /// tr3: a given call icon's title from its model record.
    call_titles: BTreeMap<usize, String>,
    call_claims: BTreeMap<usize, String>,
    /// gd1: a given call's effect on its reference argument and destination.
    reference_arguments: BTreeMap<usize, (ReferenceArgument, Option<String>)>,
    call_store_notes: BTreeMap<usize, String>,
    /// D43: what the logo of a given arrow out of a call says of calls into it.
    logo_notes: BTreeMap<usize, Vec<super::statement::LogoNote>>,
    /// Loan id(s) of each given release arrow (`Arrow::Release`).
    loans: BTreeMap<usize, Vec<usize>>,
    /// Whether a given release arrow's holder definitely holds the released loan.
    named_ends: BTreeMap<usize, bool>,
    /// A given arrow's end on a dot that isn't on its row's line: that dot's y.
    end_ys: BTreeMap<(usize, u64), i64>,
    /// Book c10_06: an arrow to the caller's sub-row on its row, where its
    /// arm and another return on one line (`single::one_line_arm_returns`).
    arm_tracks: BTreeMap<usize, i64>,
    /// The lane x's each column draws (its own and its arms').
    lanes: BTreeMap<u64, BTreeSet<i64>>,
    /// Task A: a given arrow's identity attributes, by event id.
    identity: BTreeMap<usize, Identity>,
    /// G3: a given release arrow's path qualifier, by event id.
    paths: BTreeMap<usize, String>,
    /// nrfix5: where each given arrow runs (`InstanceKey`), by event id.
    exec: BTreeMap<usize, InstanceKey>,
    /// nrfix5: the painter's dots by row, `(column hash, x)`, for `row_order`.
    row_dots: BTreeMap<usize, Vec<(u64, i64)>>,
    /// d46r1: the marks of statements whose subject has no column and
    /// whose call or return the drawing has no other mark of.
    own_marks: Vec<super::statement::OwnMark>,
}

impl ArrowPass {
    fn clear(&mut self) {
        *self = Self::default();
    }

    /// Task A: the identity attributes of a given arrow.
    fn arrow_identity(&self, id: usize) -> Identity {
        self.identity.get(&id).cloned().unwrap_or_default()
    }

    /// A given arrow's effects, as `data-rv-effect` says them.
    fn given_effect(&self, id: usize) -> String {
        self.identity.get(&id).map(Identity::effect_tokens).unwrap_or_default()
    }

    /// S5: what a call's logo's notes state (`LogoNote::tokens`), each note
    /// its own segment.
    fn logo_stmts(&self, id: usize) -> Vec<super::statement::Seg> {
        self.logo_notes.get(&id).into_iter().flatten()
            .map(|n| super::statement::Seg { tokens: n.tokens.clone(), qualifier: String::new(), text: n.text.clone() }).collect()
    }

    /// D43/D46: a call's logo title with the statements it carries in the
    /// single renderer.
    fn with_logo_notes(&self, title: String, id: usize) -> String {
        // (d46r1: the statements given this mark as their own, each a
        // sentence after the rest.)
        let (sentences, notes): (Vec<_>, Vec<_>) = self.logo_notes.get(&id).into_iter().flatten().cloned().partition(|n| n.sentence);
        let title = self.with_notes(title, (!notes.is_empty()).then_some(&notes));
        if sentences.is_empty() { return title; }
        let joined: Vec<&str> = sentences.iter().map(|n| n.text.trim_end_matches('.')).collect();
        format!("{}. {}.", title.trim_end_matches('.'), joined.join(". "))
    }

    fn with_notes(&self, title: String, notes: Option<&Vec<super::statement::LogoNote>>) -> String {
        match notes {
            Some(notes) if notes.first().is_some_and(|n| n.off_row) => {
                let joined: Vec<&str> = notes.iter().map(|n| n.text.as_str()).collect();
                format!("{title}. {}", joined.join(". "))
            }
            Some(notes) if !notes.is_empty() => {
                let joined: Vec<&str> = notes.iter().map(|n| n.text.as_str()).collect();
                format!("{title}: {}", joined.join(". "))
            }
            _ => title,
        }
    }

    /// R9 (lfU): whether two given arrows run on exclusive paths.
    fn exclusive_paths(&self, a: usize, b: usize) -> bool {
        self.exec.get(&a).zip(self.exec.get(&b))
            .is_some_and(|(a, b)| a.body == b.body && !a.apart.is_disjoint(&b.records))
    }

    /// D50, D59: a given arrow's bundle (an index) and rank (`Bundle`).
    fn bundle_of(&self, id: usize) -> Option<(usize, usize)> {
        self.bundles.of.get(&id).copied()
    }

    /// D50, D59: a given arrow's rank in its bundle or call-logo group, and
    /// the group's first member (rank 0).
    fn given_track(&self, id: usize) -> Option<(i64, usize)> {
        let (bundle, rank) = self.bundle_of(id)?;
        self.bundles.list.get(bundle).map(|g| (rank as i64, g.members[0]))
    }

    /// D50, D59: the members of `id`'s bundle (not a call-logo group), in
    /// rank order, with its row.
    fn bundle_members(&self, id: usize) -> Option<(usize, Vec<usize>)> {
        let (bundle, _) = self.bundle_of(id)?;
        self.bundles.list.get(bundle).filter(|g| !g.logos).map(|g| (g.row, g.members.clone()))
    }

    fn start_budget(&self) {
        let per_row = std::env::var("RV3_ROW_PROBES").ok().and_then(|n| n.parse().ok()).unwrap_or(ROW_PROBES);
        *self.budget.borrow_mut() = Some(ArrowBudget { per_row, ..Default::default() });
    }

    fn end_budget(&self) {
        *self.budget.borrow_mut() = None;
    }

    fn budget_stage(&self, stage: Option<RouteRepair>) {
        if let Some(b) = self.budget.borrow_mut().as_mut() { b.stage = stage; b.row = None; }
    }

    fn budget_charge(&self, row: Option<usize>) {
        if let Some(b) = self.budget.borrow_mut().as_mut() { b.row = row; }
    }

    fn budget_search(&self, row: usize) -> bool {
        self.budget_charge(Some(row));
        !self.budget_spent() && self.budget.borrow().as_ref().is_none_or(|b|
            b.stage.is_some() || b.steps.get(&row).copied().unwrap_or(0) < ROW_STEPS)
    }

    fn budget_stage_row(&self) -> Option<usize> {
        self.budget.borrow().as_ref().and_then(|b| b.row)
    }

    fn budget_spent(&self) -> bool {
        self.budget.borrow().as_ref().is_some_and(|b| b.pairs >= FIGURE_PAIRS ||
            b.row.is_some_and(|r| b.probes.get(&(b.stage, r)).copied().unwrap_or(0) >= b.per_row))
    }

    fn budget_charge_probe(&self, arrows: usize) {
        if let Some(b) = self.budget.borrow_mut().as_mut() {
            b.pairs += arrows * arrows;
            if let Some(r) = b.row { *b.probes.entry((b.stage, r)).or_default() += 1; }
        }
    }

    fn budget_step(&self, row: usize) {
        if let Some(b) = self.budget.borrow_mut().as_mut() { *b.steps.entry(row).or_default() += 1; }
    }

    fn budget_spent_rows(&self) -> BTreeSet<usize> {
        self.budget.borrow().as_ref().map(|b| b.probes.iter().filter(|(_, n)| **n >= b.per_row)
            .map(|((_, r), _)| *r).collect()).unwrap_or_default()
    }

    fn budget_report(&self, stage: &str) {
        if let Some(b) = self.budget.borrow().as_ref() {
            let spent: Vec<_> = b.probes.iter().filter(|(_, n)| **n >= b.per_row).map(|(r, _)| *r).collect();
            eprintln!("RV3_ARROW_TIMING after {stage}: {} probes on {} rows, {} arrow pairs; spent {:?}", b.probes.values().sum::<usize>(),
                b.probes.keys().map(|(_, r)| r).collect::<BTreeSet<_>>().len(), b.pairs, spent);
        }
    }
}

/// The first id of the given arrows' events: no walk event has one this
/// large.
pub(super) const GIVEN_ARROW_IDS: usize = 1 << 40;

/// D43: what a call's result passed straight into another call
/// (`Box::new(String::from(..))`) is, said where it is stated: the
/// receiving call's logo.
pub(super) fn call_into_call_title(from: &crate::svg_generator::data::Function, to: &crate::svg_generator::data::Function) -> String {
    let destination = styled_name_html(&to.name);
    if from.result_try.is_some() {
        hover_messages::callable_result(&destination, from, None)
    } else {
        let value = hover_messages::function_result_value(from);
        format!("The {} is passed to {destination}", value.trim_start_matches("the "))
    }
}

/// D59 (lanerev §3.2): what the model says a given arrow is (one per
/// distinct effect, `ArrowInstance`): its body, and where it runs there,
/// in execution order (`ArrowInstance::exec`).
#[derive(Clone, Debug)]
pub(super) struct InstanceKey {
    pub body: rustc_hir::def_id::DefIndex,
    pub exec: Option<(usize, usize)>,
    /// R9 (lfU): its records (`BodyModel::arrow_records`), and the records
    /// of its row that run on a path exclusive of its own
    /// (`BodyModel::record_apart`).
    pub records: BTreeSet<usize>,
    pub apart: BTreeSet<usize>,
}

/// D50, D59 (lanerev §3.2): the arrows of one row that would lie on each
/// other drawn as usual. Every given arrow is a distinct effect (D25), so
/// none may: each member takes a track of its own, half a row apart
/// (`LANE_STEP`), in the order it runs (its rank, by `InstanceKey::exec`).
#[derive(Clone, Debug)]
struct Bundle {
    row: usize,
    /// The member event ids, in rank order.
    members: Vec<usize>,
    logos: bool,
}

#[derive(Default)]
struct Bundles {
    list: Vec<Bundle>,
    /// A member's bundle (an index into `list`) and rank.
    of: BTreeMap<usize, (usize, usize)>,
}

impl Bundles {
    /// The bundles of the given arrows (`render_given_arrows`): `line_map`'s
    /// arrows by row, ranked by `instances`.
    fn of(line_map: &BTreeMap<usize, Vec<GivenArrow>>, instances: &BTreeMap<usize, InstanceKey>) -> Bundles {
        let end = |t: &ResourceTy| match t {
            ResourceTy::Caller => Some(None),
            t => t.extract_rap().filter(|r| !r.is_fn()).map(|r| Some(*r.hash())),
        };
        let call = |t: &ResourceTy| t.extract_rap().filter(|r| r.is_fn()).map(|r| *r.hash());
        let mut out = Bundles::default();
        for (&row, evs) in line_map {
            let mut groups: Vec<((bool, Option<u64>, Option<u64>, Option<std::mem::Discriminant<GivenArrow>>), Vec<(usize, usize)>)> = Vec::new();
            for (order, e) in evs.iter().enumerate() {
                let (from, to) = e.endpoints();
                let key = match (end(from), end(to), call(from), call(to)) {
                    (Some(a), Some(b), _, _) if a != b => (false, a.min(b), a.max(b), None),
                    (_, Some(Some(column)), Some(f), _) | (Some(Some(column)), _, _, Some(f)) =>
                        (true, Some(f), Some(column), Some(std::mem::discriminant(e))),
                    _ => continue,
                };
                match groups.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, members)) => members.push((e.id(), order)),
                    None => groups.push((key, vec![(e.id(), order)])),
                }
            }
            for ((logos, ..), mut members) in groups.into_iter().filter(|(_, m)| m.len() > 1) {
                let exec = |id: usize| instances.get(&id).map(|k| (k.body, k.exec.is_none(), k.exec));
                members.sort_by_key(|&(id, order)| (exec(id), order));
                let index = out.list.len();
                for (rank, &(id, _)) in members.iter().enumerate() {
                    out.of.insert(id, (index, rank));
                }
                out.list.push(Bundle { row, members: members.into_iter().map(|(id, _)| id).collect(), logos });
            }
        }
        out
    }
}

/// How many probe drawings the arrow search may make for one row's
/// arrows, and how many improvements of them it may keep.
const ROW_PROBES: usize = 300;
const ROW_STEPS: usize = 24;
/// How many pairs of arrows all probe drawings of a figure may compare. Each
/// probe draws the whole figure and looks at each arrow beside each other,
/// so a file with a hundred functions would spend a minute on tracks that
/// differ in one of them. Then every row keeps the best drawing so far.
const FIGURE_PAIRS: usize = 100_000_000;

/// D59 (lanerev §3.1): the arrow search's budget, row by row.
#[derive(Default)]
struct ArrowBudget {
    per_row: usize,
    /// Pairs of arrows compared by probes so far (`FIGURE_PAIRS`).
    pairs: usize,
    stage: Option<RouteRepair>,
    row: Option<usize>,
    probes: BTreeMap<(Option<RouteRepair>, usize), usize>,
    steps: BTreeMap<usize, usize>,
}

/// Runs the default's arrow pass (lanes, logo lanes, clearance, route
/// repair) on `events` instead of the walk's, against the given dots and
/// column strokes, for the single-source renderer. Returns the painted
/// bottom.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_given_arrows(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    events: Vec<(usize, GivenArrow)>,
    ends: BTreeMap<(usize, u64), i64>,
    titles: BTreeMap<usize, String>,
    call_titles: BTreeMap<usize, String>,
    call_claims: BTreeMap<usize, String>,
    reference_arguments: BTreeMap<usize, (ReferenceArgument, Option<String>)>,
    call_store_notes: BTreeMap<usize, String>,
    logo_notes: BTreeMap<usize, Vec<super::statement::LogoNote>>,
    instances: &BTreeMap<usize, InstanceKey>,
    loans: BTreeMap<usize, Vec<usize>>,
    named_ends: BTreeMap<usize, bool>,
    end_ys: BTreeMap<(usize, u64), i64>,
    arm_tracks: BTreeMap<usize, i64>,
    identities: BTreeMap<usize, Identity>,
    paths: BTreeMap<usize, String>,
    lanes: BTreeMap<u64, BTreeSet<i64>>,
    marks: PaintedMarks,
    width: i32,
    ctx: &mut RenderCtx,
    own_marks: Vec<super::statement::OwnMark>,
) -> (f64, i32) {
    // (`RV3_OMIT_ARROW_LINES=28,46`: the figure without the arrows of those
    // lines, to check that the others are drawn as they were, D59.)
    let events = match std::env::var("RV3_OMIT_ARROW_LINES") {
        Ok(lines) => {
            let omit: BTreeSet<usize> = lines.split(',').filter_map(|l| l.trim().parse().ok()).collect();
            events.into_iter().filter(|(row, _)| !omit.contains(&vd.svg_rows().panel_line(SvgRow(*row)).0)).collect()
        }
        Err(_) => events,
    };
    let mut line_map: BTreeMap<usize, Vec<GivenArrow>> = BTreeMap::new();
    for (row, ev) in &events { line_map.entry(*row).or_default().push(ev.clone()); }
    // D50, D59: the arrows that would lie on each other, by identity.
    let bundles = if crate::facts::graph_lines::enabled() { Bundles::default() } else { Bundles::of(&line_map, instances) };
    if std::env::var_os("RV3_TRACK_DUMP").is_some() {
        for b in &bundles.list {
            for (rank, id) in b.members.iter().enumerate() {
                eprintln!("RV3_TRACK {id} {rank} {} {:?} logos {}", b.members[0], line_map[&b.row].iter().find(|e| e.id() == *id).map(|e| { let (f, t) = e.endpoints(); (rv_attrs::given_arrow_event_name(e), f.name(), t.name()) }), b.logos);
            }
        }
    }
    let ends: BTreeMap<(usize, u64), TimelineColumnData> = ends.into_iter()
        .filter_map(|((id, hash), x)| Some(((id, hash), TimelineColumnData { x_val: x, ..layout.get(&hash)?.clone() }))).collect();
    let PaintedMarks { positions, dots: painted_dots, glyphs, bars, legs, branch_cols, cols, brackets, ticks } = marks;
    let glyph_at = glyphs.iter().map(|g| (g.owner_key, g.is_member)).collect::<BTreeSet<_>>().into_iter()
        .map(|(key, member)| ((key, member), output.get(&key).map_or(0, |(a, b)| if member { b.dots.len() } else { a.dots.len() })))
        .collect();
    let mut row_dots: BTreeMap<usize, Vec<(u64, i64)>> = BTreeMap::new();
    for &(hash, x, _, row) in &painted_dots { row_dots.entry(row).or_default().push((hash, x)); }

    ctx.arrows = ArrowPass {
        events,
        line_map,
        ends,
        bundles,
        budget: std::cell::RefCell::new(None),
        titles,
        call_titles,
        call_claims,
        reference_arguments,
        call_store_notes,
        logo_notes,
        loans,
        named_ends,
        end_ys,
        arm_tracks,
        lanes,
        identity: identities,
        paths,
        exec: instances.clone(),
        row_dots,
        own_marks,
    };
    ctx.arrows.start_budget();

    let dot_cols = painted_dots.iter().map(|&(hash, x, y, row)| ((x, y), (hash, vd.svg_rows().panel_line(SvgRow(row)).0))).collect();
    let mut dots = DotLayer { positions, bars, legs, branch_cols, cols, brackets, dot_cols,
        glyphs, glyph_at, ..Default::default() };
    render_arrows_string_external_events_version(output, vd, layout, &mut dots, registry, ctx);
    let painted = dots.lanes.painted_bottom;
    paint_ticks(&ticks, &dots.lanes.painted_shafts, &[&dots.legs, &dots.cols], output);
    let t = std::time::Instant::now();
    dots.flush(output, registry, ctx);
    if std::env::var_os("RV3_ARROW_TIMING").is_some() { eprintln!("RV3_ARROW_TIMING flush {:?} painted {painted}", t.elapsed()); }
    ctx.arrows.end_budget();
    ctx.arrows.clear();
    (painted, width)
}

/// Computes the number of extra blank visual rows needed below each source line
/// from the exact arrows `single::plan_arrows` will draw and the exact track
/// placement `ArrowLanes::resolve` assigns on each row.
pub(crate) fn plan_arrow_stack_rows(vd: &mut VisualizationData, ctx: &mut RenderCtx) -> BTreeMap<usize, usize> {
    let mut out = BTreeMap::new();
    if vd.rows.is_none() {
        return out;
    }
    ctx.column_ids = single::column_identities(vd, &ctx.bodies);
    let mut structs_info = StructsInfo { structs: Vec::new() };
    let (layout, _width) = compute_column_layout(vd, &mut structs_info, &ctx.bodies);
    let Some(planned) = single::plan_arrows(vd, &layout, ctx) else {
        return out;
    };
    if planned.events.is_empty() {
        return out;
    }

    let mut line_map: BTreeMap<usize, Vec<GivenArrow>> = BTreeMap::new();
    for (row, ev) in &planned.events {
        line_map.entry(*row).or_default().push(ev.clone());
    }
    let bundles = if crate::facts::graph_lines::enabled() { Bundles::default() } else { Bundles::of(&line_map, &planned.instances) };
    let ends: BTreeMap<(usize, u64), TimelineColumnData> = planned
        .ends
        .into_iter()
        .filter_map(|((id, hash), x)| {
            Some(((id, hash), TimelineColumnData { x_val: x, ..layout.get(&hash)?.clone() }))
        })
        .collect();
    let mut row_dots_map: BTreeMap<usize, Vec<(u64, i64)>> = BTreeMap::new();
    for &(hash, x, _, row) in &planned.dots {
        row_dots_map.entry(row).or_default().push((hash, x));
    }

    ctx.arrows = ArrowPass {
        events: planned.events,
        line_map,
        ends,
        bundles,
        end_ys: planned.end_ys,
        arm_tracks: planned.arm_tracks,
        exec: planned.instances,
        row_dots: row_dots_map,
        ..ArrowPass::default()
    };

    let mut registry = Handlebars::new();
    prepare_registry(&mut registry);
    let mut scratch: BTreeMap<i64, (TimelinePanelData, TimelinePanelData)> = BTreeMap::new();
    scratch.insert(-1, (TimelinePanelData::empty(), TimelinePanelData::empty()));

    let mut dots = DotLayer {
        positions: planned.dots.iter().map(|&(_, x, y, _)| (x, y)).collect(),
        dot_cols: planned
            .dots
            .iter()
            .map(|&(hash, x, y, row)| ((x, y), (hash, vd.svg_rows().panel_line(SvgRow(row)).0)))
            .collect(),
        lanes: ArrowLanes {
            recording: true,
            rows: Some(vd.svg_rows().clone()),
            ..Default::default()
        },
        ..Default::default()
    };
    for &(row, ref ev) in &ctx.arrows.events {
        if let GivenArrow::PassByStaticReference { from, to, .. }
        | GivenArrow::PassByMutableReference { from, to, .. } = ev
        {
            if let (Some(rap), ResourceTy::Value(ResourceAccessPoint::Function(_))) =
                (from.extract_rap(), to)
            {
                if !rap.is_fn() && layout.contains_key(rap.hash()) {
                    let x = fetch_timeline(rap.hash(), &layout, ev.id(), &ctx.arrows).x_val;
                    dots.call_spots
                        .insert((x, column_event_y(rap.hash(), ev.id(), row, &ctx.arrows)));
                }
            }
        }
    }
    render_all_arrows(&mut scratch, vd, &layout, &mut dots, &registry, ctx);
    if crate::facts::graph_lines::enabled() {
        ctx.arrows.clear();
        let rows = vd.svg_rows();
        let (extra, taken) = dots.lay_out(&BTreeSet::new(), &BTreeMap::new());
        ctx.arrow_ways = taken;
        return extra.into_iter().map(|(y, n)| (rows.model_row(SvgRow(row_at(y))).0, n)).filter(|(line, _)| *line != 0).collect();
    }

    let mut by_row: BTreeMap<usize, Vec<LaneItem>> = BTreeMap::new();
    for item in std::mem::take(&mut dots.lanes.items) {
        by_row.entry(item.key.1).or_default().push(item);
    }
    let mut dots_by_row: BTreeMap<usize, DotPositions> = BTreeMap::new();
    for &(_, x, y, row) in &planned.dots {
        dots_by_row.entry(row).or_default().insert((x, y));
    }
    let svg_rows = vd.svg_rows();
    for (row, row_items) in by_row {
        let src_line = svg_rows.model_row(SvgRow(row)).0;
        if src_line == 0 {
            continue;
        }
        let line_y = get_y_axis_pos(row);
        let mut row_ends = BTreeMap::new();
        for it in &row_items {
            if let Some(&e) = dots.lanes.ends.get(&it.key) {
                row_ends.insert(it.key, e);
            }
        }
        let mut row_dots = dots_by_row.remove(&row).unwrap_or_default();
        for &(_, x, y, dr) in &planned.dots {
            if dr != row && y > line_y - LINE_SPACE && y < line_y + LINE_SPACE {
                row_dots.insert((x, y));
            }
        }
        let mut row_lanes = ArrowLanes {
            recording: true,
            items: row_items,
            ends: row_ends,
            rows: Some(svg_rows.clone()),
            ..Default::default()
        };
        let placed = row_lanes.resolve(&row_dots, &ctx.arrows);
        let mut max_dy: i64 = 0;
        for (key, y) in placed {
            let dy = match row_lanes.ends.get(&key) {
                Some(&((_, y1), (_, y2), _)) => {
                    let same_row =
                        (y1 - line_y).abs() < LINE_SPACE && (y2 - line_y).abs() < LINE_SPACE;
                    if same_row {
                        (y - line_y).max(0)
                    } else if y > y1.max(y2) {
                        y - y1.max(y2)
                    } else {
                        0
                    }
                }
                None => (y - line_y).max(0),
            };
            max_dy = max_dy.max(dy);
        }
        // When an arrow starts below the baseline on an arm slant,
        // a neighboring return may dip a full row below the arm dot.
        // The recorder groups those returns independently. Count the
        // distinct shifted endpoints across the entire original row.
        let shifted = ctx.arrows.line_map.get(&row).into_iter().flatten()
            .flat_map(|ev| ctx.arrows.end_ys.range((ev.id(), 0)..=(ev.id(), u64::MAX)))
            .filter(|(_, y)| **y > line_y && **y < line_y + LINE_SPACE).count();
        if shifted >= 3 {
            max_dy = max_dy.max(LINE_SPACE);
        }
        let extra = (max_dy as usize) / (LINE_SPACE as usize);
        if extra > 0 {
            out.entry(src_line)
                .and_modify(|e| *e = (*e).max(extra))
                .or_insert(extra);
        }
    }

    ctx.arrows.clear();
    out
}

fn fetch_timeline<'a>(hash: &u64, ro_layout: &'a BTreeMap<u64, TimelineColumnData>, id: usize, arrows: &'a ArrowPass) -> &'a TimelineColumnData {
    arrows.ends.get(&(id, *hash)).unwrap_or(&ro_layout[hash])
}

fn fetch_line_map<'a>(arrows: &'a ArrowPass) -> &'a BTreeMap<usize, Vec<GivenArrow>> {
    &arrows.line_map
}

/// How much farther than a plain dot an arrow's head stops from a dot that
/// also carries a call icon: the `f` glyph pokes out of the dot's 5px radius
/// to the right (its italic hook), so the tip of a head coming in from the
/// right would touch it (#578). Heads coming in from the left clear the
/// glyph's left edge already.
const CALL_ICON_CLEARANCE: f64 = 3.0;

/// Does an arrow head aimed at `target` land on a dot with a call icon?
fn head_lands_on_call_icon(target: &(f64, f64), dots: &DotLayer) -> bool {
    target.0.fract() == 0.0
        && target.1.fract() == 0.0
        && dots.call_spots.contains(&(target.0 as i64, target.1 as i64))
}

/// How far an arrow's tail starts from the centre of its source dot:
/// the dot's 5px radius plus the hairline the caller-return L already
/// leaves (`source_x = cx + 5.25`).
const TAIL_CLEARANCE: f64 = 5.25;

/// Where an arrow whose tail is at `tail`, heading towards `next`,
/// should start. Arrows are drawn after dots, so a tail on a dot's
/// centre covers the middle of that dot and hovering there shows the
/// arrow's tooltip instead of the dot's (#269). When a dot is drawn at
/// `tail`, start at its edge instead, the way the head is pulled back
/// by `head_offset`. A tail with no dot under it stays put.
fn tail_off_dot(tail: (f64, f64), next: (f64, f64), dots: &DotPositions) -> (f64, f64) {
    let on_dot = tail.0.fract() == 0.0
        && tail.1.fract() == 0.0
        && dots.contains(&(tail.0 as i64, tail.1 as i64));
    let (dx, dy) = (next.0 - tail.0, next.1 - tail.1);
    let len = (dx * dx + dy * dy).sqrt();
    if !on_dot || len <= TAIL_CLEARANCE {
        return tail;
    }
    (tail.0 + dx / len * TAIL_CLEARANCE, tail.1 + dy / len * TAIL_CLEARANCE)
}

/// Build the SVG markup for a straight horizontal arrow that hops
/// over any event dot it would otherwise pass through.
///
/// Arrows are drawn after dots, so an arrow running straight through
/// a dot covers it, and the arrow's tooltip wins the hover: the dot's
/// own tooltip can't be reached. Each dot strictly between the two
/// ends gets a half-circle hop around it instead. A column's stroke
/// (a line, a fork or join leg) is crossed straight: only dots are
/// hopped (D56).
///
/// `x1` is where the head lands, `x2` the source column (the caller's
/// convention). Returns `None` when there are no crossings; the caller
/// then draws the usual polyline, so those arrows are unchanged.
/// Also returns what it draws (`Drawn`: its straight pieces, the arcs
/// left out, and its head).
fn render_hopping_arrow(
    x1: i64, y: i64, x2: i64,
    title: &str,
    rv: &str,
    dots: &DotLayer,
    head_offset: f64,
    legs: &[Piece],
    turn: Option<i64>,
) -> Option<(String, Vec<Piece>, Vec<(f64, f64)>, Vec<Hop>)> {
    let (lo_x, hi_x) = if x1 < x2 { (x1, x2) } else { (x2, x1) };
    let dot_positions = &dots.positions;

    // Pull every (x, y) dot position that sits at this arrow's y
    // and strictly between source/target x. Source and target dots
    // (at exactly lo_x or hi_x) aren't intervening — they're the
    // endpoints we're connecting. Ascending and duplicate-free,
    // since `DotPositions` is a set ordered by (x, y).
    // (D56, D42.1: and every call icon raised above its dot that the
    // shaft passes over, at the icon's x: a hop clears it as it clears
    // an icon on its dot's centre.)
    let mut overlap_xs: BTreeSet<i64> = dot_positions
        .iter()
        .filter_map(|(dx, dy)| {
            if *dy == y && *dx > lo_x && *dx < hi_x { Some(*dx) } else { None }
        })
        .collect();
    let room = 2 * HOP_RADIUS as i64;
    for x in icons_passed(&dots.raised_icons, y, lo_x as f64 + HOP_RADIUS, hi_x as f64 - HOP_RADIUS).collect::<Vec<_>>() {
        if overlap_xs.range(x - room..=x + room).next().is_none() { overlap_xs.insert(x); }
    }
    if overlap_xs.is_empty() { return None; }

    // The arrowhead is 12.75 units long and pulled back 18 from the
    // dot center (matching the polyline path) so the tip lands on
    // the dot's near edge. Sign of `head_dir` tells the head
    // polygon which way to point.
    let r = HOP_RADIUS;
    let y_f = y as f64;
    let source_x = x2 as f64;

    // Always emit the path source → endpoint. Endpoint is x1 with
    // pullback applied along the arrow's direction.
    let goes_right = x2 < x1;
    let head_dir = if goes_right { 1.0 } else { -1.0 };
    let end_x_pulled = if goes_right {
        x1 as f64 - head_offset
    } else {
        x1 as f64 + head_offset
    };
    // Order the hops by path direction so we draw L/A segments in
    // travel order. `overlap_xs` is ascending; reverse when going
    // right-to-left.
    let hops: Vec<i64> = if goes_right {
        overlap_xs.into_iter().collect()
    } else {
        overlap_xs.into_iter().rev().collect()
    };

    let first_x = match hops.first() {
        Some(&ox) => ox as f64,
        None => end_x_pulled,
    };
    let (source_x, _) = tail_off_dot((source_x, y_f), (first_x, y_f), dot_positions);
    let mut d = format!("M {} {}", source_x, y_f);
    let mut pieces = Vec::new();
    let mut arcs = Vec::new();
    let mut at = source_x;
    for ox in &hops {
        let oxf = *ox as f64;
        let near = if goes_right { oxf - r } else { oxf + r };
        let far  = if goes_right { oxf + r } else { oxf - r };
        // (Over a raised icon, up: its dot is below it.)
        let up = !dot_positions.contains(&(*ox, y)) || hop_opens_up((*ox, y), true, dot_positions);
        // (geo9: away from a slanted leg that ends at the dot, an exit
        // stub's slant into its mark from above, where the other side
        // meets no column's stroke and no dot.)
        let into_dot: Vec<Piece> = dots.legs.iter().copied().filter(|&(p, q)| dist(p, (oxf, y_f)).min(dist(q, (oxf, y_f))) <= DOT_RADIUS).collect();
        let strokes: Vec<Piece> = dots.legs.iter().chain(&dots.cols).chain(&dots.branch_cols).copied().collect();
        let up = if dot_positions.contains(&(*ox, y)) && hop_meets_stroke((oxf, y_f), up, &into_dot)
            && !hop_meets_stroke((oxf, y_f), !up, &strokes) && hop_opens_up((*ox, y), !up, dot_positions) == !up { !up } else { up };
        let sweep = u8::from(goes_right == up);
        // Straight on to just before the dot, then a half-circle
        // arc over it, then continue.
        append_arrow_shaft(&mut d, &mut pieces, ((at, y_f), (near, y_f)), legs, turn);
        d.push_str(&format!(" A {} {} 0 0 {} {} {}", r, r, sweep, far, y_f));
        arcs.push(Hop::half_circle((oxf, y_f), HOP_RADIUS, up, goes_right));
        at = far;
    }
    let mut base = (end_x_pulled, y_f);
    let mut triangle = vec![(base.0, y_f - 6.0), (base.0 + 12.75 * head_dir, y_f), (base.0, y_f + 6.0)];
    let on_leg = |triangle: &[(f64, f64)]| legs.iter().any(|&leg| {
        let (a, b) = leg;
        if triangle.iter().all(|p| p.0 < a.0.min(b.0) - 1.0)
            || triangle.iter().all(|p| p.0 > a.0.max(b.0) + 1.0)
            || triangle.iter().all(|p| p.1 < a.1.min(b.1) - 1.0)
            || triangle.iter().all(|p| p.1 > a.1.max(b.1) + 1.0) { return false; }
        samples(&[leg]).into_iter().filter(|&point| inside_tri(triangle, point) > -1.0).nth(6).is_some()
    });
    // When a borrow ends on a nested fork, a level head can hide the
    // incoming leg. Keep the hops on their row and turn just the final
    // part of the approach, past the last intervening dot.
    let mut tail = (at, y_f);
    if head_offset == 18.0 && (at - x1 as f64).abs() > 5.0 * head_offset && on_leg(&triangle) {
        let corner = (x1 as f64 - 4.0 * head_dir * head_offset, y_f);
        for dy in [-15.0, 15.0] {
            let bend = (x1 as f64 - head_dir * head_offset, y_f + dy);
            let (head, mid) = head_triangle(bend, (x1 as f64, y_f));
            if on_leg(&head) || legs.iter().any(|&leg| shaft_on_leg((corner, bend), leg) || shaft_on_leg((bend, mid), leg)) { continue; }
            d.push_str(&format!(" L {} {} L {} {}", corner.0, corner.1, bend.0, bend.1));
            pieces.extend([(tail, corner), (corner, bend)]);
            tail = bend;
            triangle = head;
            base = mid;
            break;
        }
    }
    append_arrow_shaft(&mut d, &mut pieces, (tail, base), legs, turn);
    let (v1, v2, v3) = (triangle[0], triangle[1], triangle[2]);

    Some((format!(
        "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
            \x20           <path class=\"arrow-shaft\" stroke-width=\"5px\" d=\"{d}\" style=\"fill: none;\"/>\n\
            \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
            \x20       </g>\n",
        v1.0, v1.1, v2.0, v2.1, v3.0, v3.1,
        title = super::statement::serialize_plain(title), d = d, rv = rv,
    ), pieces, vec![v1, v2, v3], arcs))
}

fn append_arrow_shaft(
    path: &mut String, pieces: &mut Vec<Piece>, (from, to): Piece, legs: &[Piece], turn: Option<i64>,
) {
    let route = [from, to];
    let jog;
    let route = if let Some(dy) = turn {
        jog = turn_across_legs(&route, legs, dy as f64);
        jog.as_slice()
    } else {
        route.as_slice()
    };
    for points in route.windows(2) {
        let (p, q) = (points[0], points[1]);
        path.push_str(&format!(" L {} {}", q.0, q.1));
        pieces.push((p, q));
    }
}

/// What one arrow (or function logo with its short arrow) covers on a
/// horizontal track, recorded by the first pass of the arrows
/// (`ArrowLanes::recording`).
#[derive(Clone, Debug)]
struct LaneItem {
    /// (event id, line): an event can be drawn on more than one line.
    key: (usize, usize),
    /// The track's y, and the stretch of it covered (head and logo
    /// included).
    y: i64,
    lo: f64,
    hi: f64,
    kind: LaneKind,
    /// Render order, for ties.
    order: usize,
    /// An arrow between two columns' dots: the dots' y and the x of its
    /// head's and tail's dots.
    ends: Option<(i64, f64, f64)>,
}

#[derive(Clone, Debug)]
enum LaneKind {
    /// An arrow between two columns: `base` is the y of its two dots, and
    /// it may move to another track of that row (`free_lane`).
    Movable { base: i64, die: bool },
    /// D50, D59: a member of a bundle (`Bundle`) whose two dots are level
    /// at `base`: the bundle is placed as a block, its member ranked `rank`
    /// `rank` tracks (`LANE_STEP`) below (or above) its first, and moves
    /// only as a whole (`LaneSettings::set_lane`).
    Bundled { base: i64 },
    /// An arrow dipping whole rows below its line (its place among the
    /// line's arrows, `arrow_order_of`); `line_y` is the line's row.
    WholeRows { line_y: i64, dip: i64 },
    /// A call's logo and its short arrow on a column's dot; `alt` is the
    /// stretch it covers drawn on the dot's other side.
    Logo { alt: (f64, f64) },
    /// A call's result handed to the caller (the logo in the gutter).
    FnResult,
    /// A column's L to the caller (`render_return_to_caller_arrow`).
    CallerL,
    /// Anything else (an L to or from the caller): stays where it is.
    Fixed,
}

/// Where the arrows of a row go so that no two lie along one stretch
/// (#1300), no logo sits on another arrow (#1307), no two results to the
/// caller share the gutter's spot (#1299), and arrows dipping below a
/// line don't cross (#1312). The arrows are drawn twice: a first pass
/// records what each covers (`items`) without drawing; `resolve` then
/// picks the tracks, and the second pass draws with them.
#[derive(Default, Debug)]
struct ArrowLanes {
    recording: bool,
    items: Vec<LaneItem>,
    /// A movable arrow's track's y, where it isn't its own row's.
    lane_y: HashMap<(usize, usize), i64>,
    /// A whole-row dip, where the arrows of a line swap tracks.
    dip: HashMap<(usize, usize), i64>,
    /// A logo drawn on its dot's other side.
    flipped: std::collections::HashSet<(usize, usize)>,
    /// A result to the caller's place in the gutter, after the row's first.
    slot: HashMap<(usize, usize), i64>,
    /// A result to the caller in the gutter and a left arm's L to the
    /// caller on the same row, both drawn narrower (`GUTTER_SQUEEZED_*`).
    squeezed: std::collections::HashSet<(usize, usize)>,
    /// How far along the row a dipping arrow's leg runs from its head's
    /// (`true`) or tail's dot, where it isn't the usual 20 px.
    leg_dx: HashMap<((usize, usize), bool), i64>,
    /// Arrows whose track runs on past the target's dot, so the head
    /// comes back to it from the far side (#1316).
    far: std::collections::HashSet<(usize, usize)>,
    /// A column's arrow to itself drawn right of its dot (#1316).
    self_right: std::collections::HashSet<(usize, usize)>,
    /// Arrows on a track whose head comes into its dot level along the
    /// dot's row, or at a few degrees off it (the value), from the side
    /// `far` says (#1499): the leg from the track turns `LEVEL_IN_DX` px
    /// before the dot.
    level_in: HashMap<(usize, usize), i64>,
    /// Every arrow between two columns' dots, by the first pass: its
    /// head's dot, its tail's dot and its line's row.
    ends: BTreeMap<(usize, usize), ((i64, i64), (i64, i64), i64)>,
    /// Borrow ends drawn as a short stub at a single column dot.
    borrow_end_stubs: BTreeSet<ArrowKey>,
    /// A probing pass (`untangle`): what each arrow and
    /// logo is drawn as goes into `drawn`, and nothing is added to the
    /// dots.
    probing: bool,
    drawn: Vec<Drawn>,
    /// Bottom edge of the arrows and standalone logos painted in the final pass.
    painted_bottom: f64,
    /// Where the arrows between two dots run, from tail to head
    /// (`arrow_layout`).
    routes: BTreeMap<ArrowKey, Vec<(f64, f64)>>,
    /// Where the signs at a row's edge stand: x, and how far below the row.
    gutter: HashMap<ArrowKey, (f64, i64)>,
    /// The dots of the arrows to the caller, and each one's side and track.
    corner_dots: HashMap<ArrowKey, (f64, f64)>,
    /// The ones at the edge that only show their ƒ: the last one of their row
    /// has the arrow to the caller.
    gutter_signs: BTreeSet<ArrowKey>,
    /// The ƒ drawn on another row than their value's dot.
    signs_apart: BTreeSet<(i64, i64, u64)>,
    corners: HashMap<ArrowKey, (f64, i64)>,
    /// Their shafts, in the final pass.
    painted_shafts: Vec<Piece>,
    /// A probing pass draws a track's hops over dots (`track_hops`), as
    /// the final drawing always does (`untangle` searches both ways).
    probe_hops: bool,
    /// A call's logo's dot's y, by the first pass.
    logo_rows: HashMap<(usize, usize), i64>,
    /// Vertical clearance for a local turn across a shallow fork leg.
    leg_turn: HashMap<ArrowKey, i64>,
    /// Arrows the crossing repair put back on their event row, where they
    /// cross branch stretches straight (D56: no hop over a stroke).
    on_row: BTreeSet<ArrowKey>,
    /// The code panel's line of each row (`VisualizationData::svg_rows`),
    /// as `data-rv-line` gives a mark's row (`cost_mark`).
    rows: Option<SvgRows>,
}

type ArrowKey = (usize, usize);

/// An arrow or a function logo as a probing pass draws it: the shaft's
/// straight pieces (a hop's arcs left out), the head's triangle, or the
/// logo's anchor; the same reading of the drawing as the geometric checks
/// (`rustviz-lib/tests/common/geometry.rs`).
#[derive(Clone, Debug, Default)]
struct Drawn {
    key: ArrowKey,
    tip: String,
    /// `data-rv-event`.
    event: &'static str,
    /// A given arrow's `data-rv-effect` (`arrow_cost::one_arrow`; set by
    /// `ArrowLanes::capture`).
    effect: String,
    /// `data-rv-var` / `data-rv-to`.
    var: String,
    to: String,
    columns: (Option<u64>, Option<u64>),
    pieces: Vec<Piece>,
    tri: Vec<(f64, f64)>,
    logo: Option<(f64, f64)>,
    arcs: Vec<Hop>,
    /// How many dots its track (off its dots' row) hops (`track_hops`):
    /// `untangle` tries another track for it first.
    track_hops: usize,
}

/// How far below or above its dot a call's logo moved off it goes
/// (`ArrowLanes::alternatives`): more than a logo's height.
const LOGO_DIP: i64 = 20;
/// How far apart a row's tracks are: half a row, between two rows.
const LANE_STEP: i64 = LINE_SPACE / 2;
/// Two stretches on one track share more than this: they overlap.
const LANE_OVERLAP: f64 = 2.0;
/// How wide an arrowhead is, in degrees, seen from the centre of the dot
/// it points at (6 px either side, 18 px out).
const HEAD_WIDTH_DEG: f64 = 36.0;
/// Where a result to the caller's logo goes in the gutter, and the x of
/// its L's bend (`render_function_result_arrow`); each later result on
/// the row goes half a row lower, with its bend this much farther right.
const FN_RESULT_LOGO_X: f64 = 14.0;
const FN_RESULT_BEND_X: f64 = 44.0;
const FN_RESULT_SLOT_DX: f64 = 14.0;
const FN_RESULT_SLOT_LOGO_DX: f64 = 12.0;
/// A result to the caller whose gutter spot lies on a left arm's L to
/// the caller (`if c { *b } else { String::new() }`, b the first column,
/// #1309): its L bends here, its logo `FN_RESULT_SLOT_LOGO_DX` farther
/// left, and the arm's L bends no farther left than
/// `GUTTER_SQUEEZED_ARM_BEND_X`, so the two heads are apart.
const GUTTER_SQUEEZED_BEND_X: f64 = 28.0;
const GUTTER_SQUEEZED_ARM_BEND_X: f64 = 48.0;

fn stretches_overlap(a: (f64, f64), b: (f64, f64)) -> bool {
    a.0.max(b.0) < a.1.min(b.1) - LANE_OVERLAP
}

impl ArrowLanes {
    /// The code panel's line of SVG row `row`, as `data-rv-line` gives it.
    /// (Lanes the unit tests build have no code panel: their rows stand
    /// for lines.)
    fn line(&self, row: usize) -> usize {
        self.rows.as_ref().map_or(row, |rows| rows.panel_line(SvgRow(row)).0)
    }

    fn record(&mut self, key: (usize, usize), y: i64, lo: f64, hi: f64, kind: LaneKind) {
        if self.recording {
            let order = self.items.len();
            self.items.push(LaneItem { key, y, lo: lo.min(hi), hi: lo.max(hi), kind, order, ends: None });
        }
    }

    /// `record` for an arrow from the dot at (`from_x`, `dot_y`) to the
    /// one at (`to_x`, `dot_y`).
    fn record_arrow(&mut self, key: (usize, usize), y: i64, dot_y: i64, to_x: f64, from_x: f64, kind: LaneKind) {
        self.record(key, y, to_x, from_x, kind);
        if let Some(it) = self.items.last_mut().filter(|_| self.recording) {
            it.ends = Some((dot_y, to_x, from_x));
        }
    }

    /// Picks every arrow's track from what the first pass recorded, returning
    /// each placed item's `(key, resolved_y)`.
    fn resolve(&mut self, dots: &DotPositions, arrows: &ArrowPass) -> Vec<(ArrowKey, i64)> {
        let mut items = std::mem::take(&mut self.items);

        // #1312: the arrows dipping whole rows below one line take their
        // tracks narrowest first, so one whose span lies inside
        // another's runs above it and they don't cross.
        let mut lines: BTreeMap<(i64, usize), Vec<usize>> = BTreeMap::new();
        for (i, it) in items.iter().enumerate() {
            if let LaneKind::WholeRows { line_y, .. } = it.kind {
                lines.entry((line_y, it.key.1)).or_default().push(i);
            }
        }
        // (Task E: and a given arrow drawn level on the line's row, the
        // first of the line's, which would otherwise run over the head's
        // dot of a narrower arrow dipping under it: `o` copied into `x` and
        // `_y` on one row. Include 2-member bundles starting on a whole-row
        // dip of the same line so they nest by width with the other arrows
        // instead of sending a narrower arrow's head through their shafts.)
        for (i, it) in items.iter().enumerate() {
            if matches!(it.kind, LaneKind::Movable { base, .. } if base == it.y) {
                if let Some(group) = lines.get_mut(&(it.y, it.key.1)) { group.push(i); }
            } else if let LaneKind::Bundled { base } = it.kind {
                let d0 = it.y - base;
                let is_two_bundle_first = arrows.bundle_of(it.key.0).is_some_and(|(_, rank)| rank == 0)
                    && arrows.bundle_members(it.key.0).is_some_and(|(_, m)| m.len() == 2);
                if is_two_bundle_first && d0 >= 0 && d0 % LINE_SPACE == 0 {
                    if let Some(group) = lines.get_mut(&(base, it.key.1)) { group.push(i); }
                }
            }
        }
        let dip_of = |it: &LaneItem| match it.kind {
            LaneKind::WholeRows { dip, .. } => dip,
            LaneKind::Bundled { base } => (it.y - base).max(0),
            _ => 0,
        };
        // (Task E: given arrows that all point one way, among those that dip,
        // are crossed at a head, which then lies on the other's shaft, where
        // a deeper arrow's head comes up through a shallower one's track:
        // they take their tracks by where their heads are, the first reached
        // shallowest, after the nesting below, so any crossing is of two
        // shafts.)
        let head = |it: &LaneItem| it.ends.map(|(_, to, from)| (to, from < to));
        for pass in [false, true] {
            for group in lines.values().filter(|g| g.len() > 1) {
                let one_way = group.iter().all(|&i| head(&items[i]).is_some())
                    && group.iter().map(|&i| head(&items[i]).map(|h| h.1)).collect::<BTreeSet<_>>().len() == 1;
                if pass && !one_way { continue; }
                let group: Vec<usize> = group.iter().copied().filter(|&i| !pass || dip_of(&items[i]) > 0).collect();
                // Only where one arrow's span lies inside another's that runs
                // above it (they cross); otherwise the line's order stands.
                let inside = |a: &LaneItem, b: &LaneItem| a.lo >= b.lo && a.hi <= b.hi && a.hi - a.lo < b.hi - b.lo;
                let head_crossed = |a: &LaneItem, b: &LaneItem| head(a).is_some_and(|(x, _)| x > b.lo + 0.5 && x < b.hi - 0.5);
                let crossed = |a: usize, b: usize| if pass { head_crossed(&items[a], &items[b]) } else { inside(&items[a], &items[b]) };
                if !group.iter().any(|&a| group.iter().any(|&b| crossed(a, b) && dip_of(&items[a]) > dip_of(&items[b]))) {
                    continue;
                }
                let mut dips: Vec<i64> = group.iter().map(|&i| dip_of(&items[i])).collect();
                dips.sort();
                let mut by_width = group.clone();
                let reached = |it: &LaneItem| head(it).map_or(0.0, |(x, right)| if right { x } else { -x });
                by_width.sort_by(|&a, &b| if pass { reached(&items[a]).total_cmp(&reached(&items[b])) } else { std::cmp::Ordering::Equal }
                    .then((items[a].hi - items[a].lo).total_cmp(&(items[b].hi - items[b].lo)))
                    .then(dip_of(&items[a]).cmp(&dip_of(&items[b]))));
                for (&i, &dip) in by_width.iter().zip(&dips) {
                    match items[i].kind {
                        LaneKind::WholeRows { line_y, dip: old } if dip != old => {
                            self.dip.insert(items[i].key, dip);
                            items[i].y = line_y + dip;
                            items[i].kind = if dip == 0 { LaneKind::Movable { base: line_y, die: false } } else { LaneKind::WholeRows { line_y, dip } };
                        }
                        LaneKind::Movable { base, .. } if dip != 0 => {
                            self.dip.insert(items[i].key, dip);
                            items[i].y = base + dip;
                            items[i].kind = LaneKind::WholeRows { line_y: base, dip };
                        }
                        LaneKind::Bundled { base } if dip != items[i].y - base => {
                            if let Some((_, members)) = arrows.bundle_members(items[i].key.0) {
                                let line = items[i].key.1;
                                for (rank, &m) in members.iter().enumerate() {
                                    let y = base + dip + rank as i64 * LANE_STEP;
                                    if let Some(it) = items.iter_mut().find(|it| it.key == (m, line)) {
                                        it.y = y;
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        self.assign_row_tracks(&mut items, dots, arrows);
        self.rows_back(&mut items, dots, arrows);

        // #1299: results to the caller on one row, one below the other.
        // (d46r1: each in the first slot whose y no earlier row's has
        // taken: a row's third mark lies on the next row's y.)
        let mut taken: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
        let mut gutter: Vec<usize> = (0..items.len()).filter(|&i| matches!(items[i].kind, LaneKind::FnResult)).collect();
        gutter.sort_by_key(|&i| (items[i].y, items[i].order));
        for i in gutter {
            let it = &mut items[i];
            let mut k = 0;
            while taken.contains(&(it.y + k * LANE_STEP)) { k += 1; }
            taken.insert(it.y + k * LANE_STEP);
            if k > 0 {
                self.slot.insert(it.key, k);
                it.y += k * LANE_STEP;
                it.hi += k as f64 * FN_RESULT_SLOT_DX;
                if k % 2 == 1 {
                    it.lo -= FN_RESULT_SLOT_LOGO_DX;
                }
            }
        }
        // #1309: the row's first result to the caller and a left arm's L
        // to the caller reaching into the gutter: both narrower.
        for i in 0..items.len() {
            if !matches!(items[i].kind, LaneKind::FnResult) || self.slot.contains_key(&items[i].key) {
                continue;
            }
            let ls: Vec<usize> = (0..items.len()).filter(|&j| matches!(items[j].kind, LaneKind::CallerL)
                && items[j].y == items[i].y && stretches_overlap((items[i].lo, items[i].hi), (items[j].lo, items[j].hi))).collect();
            if ls.is_empty() {
                continue;
            }
            self.squeezed.insert(items[i].key);
            items[i].lo = FN_RESULT_LOGO_X - FN_RESULT_SLOT_LOGO_DX - 2.0;
            items[i].hi = GUTTER_SQUEEZED_BEND_X + 6.0;
            for j in ls {
                self.squeezed.insert(items[j].key);
                items[j].lo = items[j].lo.max(GUTTER_SQUEEZED_ARM_BEND_X - 6.0);
            }
        }

        // #1307: a logo on another arrow or logo goes to its dot's other
        // side, if that is free.
        let clash = |items: &[LaneItem], i: usize, y: i64, span: (f64, f64)| {
            items.iter().enumerate().any(|(j, o)| j != i && o.y == y && stretches_overlap(span, (o.lo, o.hi)))
        };
        for i in 0..items.len() {
            let LaneKind::Logo { alt } = items[i].kind else { continue };
            let y = items[i].y;
            if clash(&items, i, y, (items[i].lo, items[i].hi)) && !clash(&items, i, y, alt) {
                self.flipped.insert(items[i].key);
                let old = (items[i].lo, items[i].hi);
                items[i].lo = alt.0;
                items[i].hi = alt.1;
                items[i].kind = LaneKind::Logo { alt: old };
            }
        }

        // #1300: movable arrows, narrowest first, each on its own track
        // where that lies on nothing placed; then each of the others on
        // the first track of its row (half a row apart) where it lies on
        // nothing placed and passes no dot.
        let (bundled, items): (Vec<LaneItem>, Vec<LaneItem>) =
            items.into_iter().partition(|it| matches!(it.kind, LaneKind::Bundled { .. }));
        let (mut movable, mut placed): (Vec<LaneItem>, Vec<LaneItem>) =
            items.into_iter().partition(|it| matches!(it.kind, LaneKind::Movable { .. }));
        // D50, D59: each bundle as a block, before the arrows that move one
        // at a time: as it falls (its first member level with its dots,
        // or as many whole rows below as the line's arrows before it), or
        // else at the first other place (`bundle_blocks`) where no member
        // lies on what is placed or passes a dot.
        let mut blocks: Vec<Vec<LaneItem>> = Vec::new();
        for it in bundled {
            let members = arrows.bundle_members(it.key.0).map(|(_, m)| m).unwrap_or_default();
            match blocks.iter_mut().find(|b| b[0].key.1 == it.key.1 && members.contains(&b[0].key.0)) {
                Some(b) => b.push(it),
                None => blocks.push(vec![it]),
            }
        }
        for mut block in blocks {
            let rank = |it: &LaneItem| arrows.bundle_of(it.key.0).map_or(0, |(_, r)| r);
            block.sort_by_key(rank);
            let LaneKind::Bundled { base, .. } = block[0].kind else { continue };
            let first = block[0].y - rank(&block[0]) as i64 * LANE_STEP;
            let free = |y0: i64| block.iter().all(|it| {
                let y = y0 + rank(it) as i64 * LANE_STEP;
                !placed.iter().any(|o| o.y == y && stretches_overlap((it.lo, it.hi), (o.lo, o.hi))) && !passes_dot(it, y, base, dots)
            });
            let y0 = bundle_blocks(base, first, block.len()).into_iter().find(|&y0| free(y0)).unwrap_or(first);
            for mut it in block {
                it.y = y0 + rank(&it) as i64 * LANE_STEP;
                self.lane_y.insert(it.key, it.y);
                placed.push(it);
            }
        }
        movable.sort_by(|a, b| (a.hi - a.lo).total_cmp(&(b.hi - b.lo))
            .then((matches!(a.kind, LaneKind::Movable { die: true, .. }))
                .cmp(&matches!(b.kind, LaneKind::Movable { die: true, .. })))
            .then(a.order.cmp(&b.order)));
        let lies_on = |it: &LaneItem, y: i64, placed: &[LaneItem]| {
            placed.iter().any(|o| o.y == y && stretches_overlap((it.lo, it.hi), (o.lo, o.hi)))
        };
        let mut left = Vec::new();
        for it in movable {
            // (Task E: a given arrow whose own row's track grazes a dot it
            // can't hop, one a few px off the row such as a fork's port,
            // takes another track as one lying on an arrow does.)
            if lies_on(&it, it.y, &placed) || grazes_dot(&it, it.y, dots) {
                left.push(it);
            } else {
                placed.push(it);
            }
        }
        for mut it in left {
            if let Some(y) = free_lane(&it, &placed, dots) {
                self.lane_y.insert(it.key, y);
                it.y = y;
                placed.push(it);
                continue;
            }
            // No track of its own: it stays, and the one arrow it lies on
            // moves instead, if that one has a track to go to.
            let blockers: Vec<usize> = placed.iter().enumerate()
                .filter(|(_, o)| matches!(o.kind, LaneKind::Movable { .. }) && o.y == it.y
                    && stretches_overlap((it.lo, it.hi), (o.lo, o.hi)))
                .map(|(j, _)| j).collect();
            if let [j] = blockers[..] {
                let mut b = placed.remove(j);
                placed.push(it.clone());
                if let Some(y) = free_lane(&b, &placed, dots) {
                    self.lane_y.insert(b.key, y);
                    b.y = y;
                    placed.push(b);
                    continue;
                }
                placed.pop();
                placed.insert(j, b);
            }
            placed.push(it);
        }
        self.spread_legs(&placed);
        self.recording = false;
        placed.into_iter().map(|it| (it.key, it.y)).collect()
    }

    /// Whether `items[i]`, an arrow whose two dots are on the row at `y`,
    /// may be drawn along that row (`rows_back`'s test): nothing of the
    /// row lies along its stretch (`level(j)` says whether item `j` is
    /// on the row), no other arrow meets one of its dots, no dot lies
    /// between its ends, it grazes no dot, and no arrow of its line runs
    /// on a path exclusive of its own.
    fn may_take_row(&self, items: &[LaneItem], i: usize, y: i64, dots: &DotPositions, arrows: &ArrowPass, level: &dyn Fn(usize) -> bool) -> bool {
        let it = &items[i];
        let Some((_, to, from)) = it.ends else { return false };
        let own_dot = |x: f64| (x - to).abs() < 0.5 || (x - from).abs() < 0.5;
        let in_way = items.iter().enumerate().any(|(j, o)| j != i && (
            // (Along its stretch on the row, its dots' clearance included.)
            level(j) && o.lo < it.hi + DOT_CLEARANCE && o.hi > it.lo - DOT_CLEARANCE
            // (Or at one of its dots, wherever it runs.)
            || o.ends.is_some_and(|(dot_y, oto, ofrom)| dot_y == y && (own_dot(oto) || own_dot(ofrom)))));
        let hops = dots.iter().any(|&(dx, dy)| dy == y && (dx as f64) > it.lo + 0.5 && (dx as f64) < it.hi - 0.5 && !own_dot(dx as f64));
        let other_arm = items.iter().any(|o| o.key != it.key && o.key.1 == it.key.1 && arrows.exclusive_paths(it.key.0, o.key.0));
        !(in_way || hops || other_arm || grazes_dot(it, y, dots))
    }

    /// pol2: the tracks of a line's arrows whose two dots are on its event
    /// row (nrfix5's follow-up 3: which of them stays on the row is a
    /// track assignment, not an order; arrows with a dot on a fork's port,
    /// off the row, keep nrfix5's `row_order`). Of the arrows of a line
    /// that run in one body (`ArrowInstance::exec`), each order is tried: its
    /// first takes the row if the line's first track is theirs, each later
    /// one too where it may (`may_take_row`, as `rows_back` would bring it
    /// back), and the others the line's whole-row dips, shallowest first,
    /// the lowest left empty. The cheapest is kept, by:
    /// 1. the arrow that runs first on the row (nrfix5) drawn level, where
    ///    it passes no dot there (where it would, a hop, or a fold back
    ///    over the other end of an arrow sharing its dot, this counts for
    ///    nothing);
    /// 2. the dots its arrows pass (D56: an arrow hops only dots, so a
    ///    dot under a shaft is a hop), and the crossings, where an arrow
    ///    dipping deeper leaves a dot under a shallower one's track, each
    ///    as two hops (a hop still reads as one arrow; two shafts
    ///    crossing, as two arrows that may have swapped), a fold back (an
    ///    arrow on the row over the other dot of one that leaves one of
    ///    its dots below it: the Book's fan into one dot keeps the
    ///    narrowest on the row, D81.1) as two more, and two heads coming
    ///    up into one dot from below, as one;
    /// 3. the fewest arrows dipping, then the least depth;
    /// 4. the tracks as the line's order gave them.
    ///
    /// The fan into one dot keeps the narrowest on the row (the Book's
    /// convention, c4_06): a wider one would pass its dot. Lines with
    /// arrows on paths exclusive of each other keep a row each (design
    /// Q1), and bundles (D50) are placed as blocks, so neither is here.
    fn assign_row_tracks(&mut self, items: &mut [LaneItem], dots: &DotPositions, arrows: &ArrowPass) {
        let mut lines: BTreeMap<(i64, usize), Vec<usize>> = BTreeMap::new();
        for (i, it) in items.iter().enumerate() {
            let line_y = match it.kind {
                LaneKind::WholeRows { line_y, dip } if dip > 0 && it.y == line_y + dip => line_y,
                LaneKind::Movable { base, .. } if base == it.y => base,
                _ => continue,
            };
            let on_row = self.ends.get(&it.key).is_some_and(|&((_, head_y), (_, tail_y), row)| {
                row == line_y && head_y == line_y && tail_y == line_y
            });
            if on_row && it.ends.is_some_and(|(dot_y, to, from)| dot_y == line_y && (to - from).abs() > 0.5)
                && arrows.bundle_of(it.key.0).is_none() {
                lines.entry((line_y, it.key.1)).or_default().push(i);
            }
        }
        let exec = |id: usize| arrows.exec.get(&id).and_then(|k| Some((k.body, k.exec?)));
        for ((line_y, _), group) in lines {
            if group.len() < 2 || group.len() > 6 {
                continue;
            }
            let execs: Vec<_> = group.iter().map(|&i| exec(items[i].key.0)).collect();
            let Some(Some((body, _))) = execs.first().copied() else { continue };
            if execs.iter().any(|e| e.is_none_or(|(b, _)| b != body))
                || group.iter().any(|&a| group.iter().any(|&b| a != b && arrows.exclusive_paths(items[a].key.0, items[b].key.0))) {
                continue;
            }
            let first = (0..group.len()).min_by_key(|&k| execs[k].map(|(_, e)| e)).unwrap_or(0);
            let dip_of = |it: &LaneItem| it.y - line_y;
            let now: Vec<i64> = group.iter().map(|&i| dip_of(&items[i])).collect();
            let slot = now.contains(&0);
            let mut deeper: Vec<i64> = now.iter().copied().filter(|&d| d > 0).collect();
            deeper.sort();
            let in_group = |j: usize| group.iter().position(|&g| g == j);
            // The dots a track passes: those on it between its ends (its
            // own two left out on the row), and those it grazes.
            let passed = |k: usize, dip: i64| {
                let it = &items[group[k]];
                let y = line_y + dip;
                let own = |dx: i64| dip == 0 && it.ends.is_some_and(|(_, to, from)| (dx as f64 - to).abs() < 0.5 || (dx as f64 - from).abs() < 0.5);
                dots.iter().filter(|&&(dx, dy)| dy == y && (dx as f64) > it.lo + 0.5 && (dx as f64) < it.hi - 0.5 && !own(dx)).count()
                    + usize::from(grazes_dot(it, y, dots))
            };
            let mut best: Option<((usize, usize, usize, i64, usize), Vec<i64>)> = None;
            let mut order: Vec<usize> = (0..group.len()).collect();
            let mut perms = Vec::new();
            permutations(&mut order, 0, &mut perms);
            for perm in perms {
                let mut dips = vec![-1i64; group.len()];
                let mut rest = Vec::new();
                for (n, &k) in perm.iter().enumerate() {
                    let level = |j: usize| match in_group(j) {
                        Some(g) => dips[g] == 0,
                        None => (items[j].y - line_y).abs() < DOT_SHAFT_CLEARANCE.ceil() as i64,
                    };
                    if (slot && n == 0) || self.may_take_row(items, group[k], line_y, dots, arrows, &level) {
                        dips[k] = 0;
                    } else {
                        rest.push(k);
                    }
                }
                if rest.len() > deeper.len() {
                    continue;
                }
                for (&k, &d) in rest.iter().zip(&deeper) {
                    dips[k] = d;
                }
                let mut cost = (0..group.len()).map(|k| passed(k, dips[k])).sum::<usize>();
                for a in 0..group.len() {
                    for b in 0..group.len() {
                        let (ia, ib) = (&items[group[a]], &items[group[b]]);
                        let (Some((_, to, from)), Some((_, ato, afrom))) = (ib.ends, ia.ends) else { continue };
                        if dips[a] > 0 && dips[a] < dips[b] {
                            cost += 2 * [to, from].iter().filter(|&&x| x > ia.lo + 0.5 && x < ia.hi - 0.5).count();
                        }
                        // (A fold back: `b` on the row over the other dot of
                        // `a`, which leaves one of `b`'s dots, dipping.)
                        let shared = |x: f64| (x - to).abs() < 0.5 || (x - from).abs() < 0.5;
                        if dips[b] == 0 && dips[a] > 0 && (shared(ato) || shared(afrom))
                            && [ato, afrom].iter().any(|&x| !shared(x) && x > ib.lo + 0.5 && x < ib.hi - 0.5) {
                            cost += 2;
                        }
                        // (Two heads coming up into one dot from below.)
                        if a < b && dips[a] > 0 && dips[b] > 0 && (ato - to).abs() < 0.5 {
                            cost += 1;
                        }
                    }
                }
                let key = (
                    usize::from(dips[first] != 0 && passed(first, 0) == 0),
                    cost,
                    rest.len(),
                    dips.iter().sum::<i64>(),
                    (0..group.len()).filter(|&k| dips[k] != now[k]).count(),
                );
                if best.as_ref().is_none_or(|(b, _)| key < *b) {
                    best = Some((key, dips));
                }
            }
            let Some((_, dips)) = best else { continue };
            for (k, &dip) in dips.iter().enumerate() {
                let i = group[k];
                if dip == now[k] {
                    continue;
                }
                self.dip.insert(items[i].key, dip);
                items[i].y = line_y + dip;
                items[i].kind = if dip == 0 {
                    LaneKind::Movable { base: line_y, die: false }
                } else {
                    LaneKind::WholeRows { line_y, dip }
                };
            }
        }
    }

    /// R9 (lfU): the lane of each arrow that the line's order stacked whole
    /// rows below its event row (`WholeRows`, `arrow_order_of`), keyed to
    /// that row: an arrow whose two dots are on the row takes the row back
    /// where nothing else of the row is in its way, so the line's arrows
    /// are drawn side by side (#510: `if let Some(a) = &x && let Some(b) =
    /// y`, x→a dipped under the line only because y→b came first in the
    /// line's order). The stack is kept (the arrow stays a row lower) where
    /// another arrow or logo of the row lies along its stretch, where
    /// another arrow meets one of its dots (two arrows through one dot read
    /// as one, #577), where a dot lies between its ends, which it would
    /// hop (the rv3 Book convention, the narrowest of a fan into one dot on
    /// the row and the wider ones nested below it, c4_06 and c4_08,
    /// stands), and where another arrow of the line runs on a path
    /// exclusive of its own (design Q1).
    /// Narrowest first, each against the ones already back.
    fn rows_back(&mut self, items: &mut [LaneItem], dots: &DotPositions, arrows: &ArrowPass) {
        let mut order: Vec<usize> = (0..items.len()).filter(|&i| match items[i].kind {
            LaneKind::WholeRows { line_y, dip } => dip > 0 && self.ends.get(&items[i].key)
                .is_some_and(|&((_, head_y), (_, tail_y), row)| {
                    row == line_y && head_y == tail_y && (head_y - line_y).abs() < LINE_SPACE
                }),
            _ => false,
        }).collect();
        let row_of = |i: usize| match items[i].kind {
            LaneKind::WholeRows { line_y, .. } => line_y,
            _ => items[i].y,
        };
        order.sort_by(|&a, &b| {
            row_of(a)
                .cmp(&row_of(b))
                .then((items[a].hi - items[a].lo).total_cmp(&(items[b].hi - items[b].lo)))
                .then(items[a].order.cmp(&items[b].order))
        });
        for i in order {
            let LaneKind::WholeRows { line_y, .. } = items[i].kind else { continue };
            let target_y = self.ends.get(&items[i].key).map_or(line_y, |&((_, head_y), ..)| head_y);
            // (Nor where another arrow of its line runs on a path exclusive
            // of its own, the other arm of a one-line conditional, `if c { a
            // = f } else { b = h }`: design Q1 gives each arm a row of its
            // own, and the dip is that row: `may_take_row`.)
            let level = |j: usize| (items[j].y - target_y).abs() < DOT_SHAFT_CLEARANCE.ceil() as i64;
            if !self.may_take_row(items, i, target_y, dots, arrows, &level) {
                continue;
            }
            self.dip.insert(items[i].key, 0);
            items[i].y = target_y;
            items[i].kind = LaneKind::Movable { base: target_y, die: false };
        }
    }

    /// D50, D59: how far along the row a bundle's member's leg runs from
    /// either dot (both are its bundle's, `dot_y` their row) down (or up)
    /// to its track at `y`: the members on that side of the row fan out
    /// evenly from 38 degrees, the deeper steeper, so that none crosses a
    /// shallower one's track, none steeper than 62 degrees (a head
    /// steeper than that lies along the column under or over its dot),
    /// and a lone one at 42 (as `spread_legs` draws one beside a
    /// level arrow). `None` for an arrow in no bundle, or before the
    /// bundle is placed.
    fn bundle_leg(&self, key: ArrowKey, dot_y: i64, y: i64, width: f64, arrows: &ArrowPass) -> Option<i64> {
        let (_, members) = arrows.bundle_members(key.0)?;
        let mut depths: Vec<i64> = members.iter().map(|&m| self.lane_y.get(&(m, key.1)).map(|&my| my - dot_y))
            .collect::<Option<Vec<_>>>()?.into_iter().filter(|d| *d != 0 && d.signum() == (y - dot_y).signum()).collect();
        depths.sort_by_key(|d| d.abs());
        let k = depths.iter().position(|&d| d == y - dot_y)?;
        let angle: f64 = if depths.len() == 1 { 42.0 } else { 38.0 + k as f64 * 24.0 / (depths.len() - 1) as f64 };
        let d = ((y - dot_y).abs() as f64 / angle.to_radians().tan()).round() as i64;
        Some(d.clamp(2, ((width / 2.0) as i64).max(2)))
    }

    /// Where arrows meet at a dot from the same side, one arriving (its
    /// head) and another arriving or leaving, the legs of those that dip
    /// leave the dot at angles far enough apart that no head lies on the
    /// other arrow (#1312: v's borrow returned and v lent again, on one
    /// dot). A head is about 36 degrees wide seen from the dot, so the
    /// legs go 42 and 84 degrees below (or above) a level arrow there,
    /// else 28 and 72 (20, 55 and 85 for three).
    fn spread_legs(&mut self, placed: &[LaneItem]) {
        // (dot's y, its x, goes right) -> (item, is its head, depth).
        let mut at: BTreeMap<(i64, i64, bool), Vec<(usize, bool, i64)>> = BTreeMap::new();
        for (i, it) in placed.iter().enumerate() {
            let Some((dot_y, to, from)) = it.ends else { continue };
            if !matches!(it.kind, LaneKind::Movable { .. } | LaneKind::WholeRows { .. }) {
                continue;
            }
            let depth = it.y - dot_y;
            at.entry((dot_y, to.round() as i64, from > to)).or_default().push((i, true, depth));
            at.entry((dot_y, from.round() as i64, to > from)).or_default().push((i, false, depth));
        }
        for legs in at.values() {
            if legs.len() < 2 || !legs.iter().any(|l| l.1) {
                continue;
            }
            let level: Vec<&(usize, bool, i64)> = legs.iter().filter(|l| l.2 == 0).collect();
            for down in [true, false] {
                let mut side: Vec<&(usize, bool, i64)> = legs.iter().filter(|l| l.2 != 0 && (l.2 > 0) == down).collect();
                if side.is_empty() || (side.len() == 1 && level.is_empty()) {
                    continue;
                }
                side.sort_by_key(|l| (l.2.abs(), placed[l.0].order));
                // Only where, drawn as usual, a head comes within a head's
                // width of another leg.
                let usual = |&&(i, _, depth): &&(usize, bool, i64)| {
                    let it = &placed[i];
                    let d = if self.lane_y.contains_key(&it.key) { ((it.hi - it.lo) / 3.0).min(20.0) } else { 20.0 };
                    (depth.abs() as f64).atan2(d).to_degrees()
                };
                let mut fan: Vec<(f64, bool)> = level.iter().map(|l| (0.0, l.1)).chain(side.iter().map(|l| (usual(l), l.1))).collect();
                fan.sort_by(|a, b| a.0.total_cmp(&b.0));
                if !fan.windows(2).any(|w| (w[0].1 || w[1].1) && w[1].0 - w[0].0 < HEAD_WIDTH_DEG) {
                    continue;
                }
                let outgoing = level.len() == 1 && !level[0].1 && crate::text_oracle::v2::enabled();
                let level = !level.is_empty();
                let angles: &[f64] = match (level, side.len()) {
                    (true, 1) => &[42.0],
                    // Heads beside a level outgoing shaft
                    // can use its narrower clearance. Leave more
                    // than one head width between the incoming legs.
                    (true, 2..=3) if outgoing && side.iter().all(|l| l.1) => &[31.0, 69.0],
                    (true, _) => &[32.0, 65.0],
                    (false, 2) => &[28.0, 72.0],
                    _ => &[20.0, 55.0, 85.0],
                };
                for (k, &&(i, head, depth)) in side.iter().enumerate() {
                    let it = &placed[i];
                    let angle = angles[k.min(angles.len() - 1)].to_radians();
                    let d = (depth.abs() as f64 / angle.tan()).round() as i64;
                    let d = d.clamp(2, (((it.hi - it.lo) / 2.0) as i64).max(2));
                    self.leg_dx.insert((it.key, head), d);
                }
            }
        }
    }
}

/// pol2: every order of `order[k..]` after `order[..k]`, into `out`.
fn permutations(order: &mut Vec<usize>, k: usize, out: &mut Vec<Vec<usize>>) {
    if k + 1 >= order.len() {
        out.push(order.clone());
        return;
    }
    for i in k..order.len() {
        order.swap(k, i);
        permutations(order, k + 1, out);
        order.swap(k, i);
    }
}

/// Whether `it` drawn on the track at `y` passes a dot it can't hop: one
/// whose centre is off the track by less than a shaft's clearance
/// (`DOT_SHAFT_CLEARANCE`) but not on it, between its ends, or one beside
/// its head (`DOT_CLEARANCE` from the head's 6 px half-width) that isn't
/// the dot the head points at.
fn grazes_dot(it: &LaneItem, y: i64, dots: &DotPositions) -> bool {
    let Some((dot_y, to, from)) = it.ends else { return false };
    let own = |dx: f64, dy: i64| dy == dot_y && ((dx - to).abs() < 0.5 || (dx - from).abs() < 0.5);
    let toward = if from > to { 1.0 } else { -1.0 };
    let (head_lo, head_hi) = { let (a, b) = (to + toward * 5.25, to + toward * 18.0); (a.min(b), a.max(b)) };
    dots.iter().any(|&(dx, dy)| {
        let (dx, off) = (dx as f64, (dy - y).abs() as f64);
        if own(dx, dy) { return false; }
        let shaft = dy != y && off < DOT_SHAFT_CLEARANCE && dx > it.lo && dx < it.hi;
        let head = y == dot_y && off < 6.0 + DOT_CLEARANCE && dx + DOT_CLEARANCE > head_lo && dx - DOT_CLEARANCE < head_hi;
        shaft || head
    })
}

/// Whether `it` drawn on the track at `y` (its dots at `base`) passes a
/// dot: one on the track, off its dots' row, between its ends, or one it
/// grazes (`grazes_dot`).
fn passes_dot(it: &LaneItem, y: i64, base: i64, dots: &DotPositions) -> bool {
    y != base && dots.iter().any(|&(dx, dy)| dy == y && (dx as f64) > it.lo && (dx as f64) < it.hi)
        || grazes_dot(it, y, dots)
}

/// D50, D59: where a bundle whose dots are at `base` may be placed
/// (`LaneKind::Bundled`): its first member's track, the others half a
/// row apart below it. First as it falls (`first`), then moved as a
/// whole half a row down or up, or back level with its dots or half a
/// row below them, then lower, by half a row at a time, until it clears
/// its own depth (`n` members) and a track more. Never more than half a row above
/// its dots (it would run among the line above's marks). (The members
/// always stack down, so they read top to bottom in the order they run;
/// stacked up, a bundle would read backwards.)
fn bundle_blocks(base: i64, first: i64, n: usize) -> Vec<i64> {
    let mut out = vec![first];
    let below = (2..n as i64 + 3).map(|k| first + k * LANE_STEP);
    for y0 in [first + LANE_STEP, first - LANE_STEP, base, base + LANE_STEP].into_iter().chain(below) {
        if y0 >= base - LANE_STEP && !out.contains(&y0) {
            out.push(y0);
        }
    }
    out
}

/// A track of `it`'s row other than its own (half a row apart, or below
/// the rows inserted under it) where it lies on no placed arrow or logo,
/// passes no dot, its legs down (or up) to the track don't run along
/// another arrow's legs out of the same dot, and it doesn't cross the leg
/// into another arrow's head.
fn free_lane(it: &LaneItem, placed: &[LaneItem], dots: &DotPositions) -> Option<i64> {
    let LaneKind::Movable { base, .. } = it.kind else { return None };
    let lies_on = |y: i64| placed.iter().any(|o| o.y == y && stretches_overlap((it.lo, it.hi), (o.lo, o.hi)));
    let passes_dot = |y: i64| passes_dot(it, y, base, dots);
    // A leg: its dot's x, the way it goes along the row (towards the
    // arrow's other end), up or down, and whether it ends in the head.
    // (Two tails leaving one dot fork; a head beside another leg doesn't
    // read.)
    let legs = |o: &LaneItem, y: i64| -> Vec<(f64, bool, bool, bool)> {
        match o.ends {
            Some((dot_y, to, from)) if y != dot_y => vec![(to, from > to, y > dot_y, true), (from, to > from, y > dot_y, false)],
            _ => Vec::new(),
        }
    };
    let legs_meet = |y: i64| legs(it, y).iter().any(|&(x, right, down, head)| placed.iter().any(|o| {
        o.ends.is_some_and(|(dy, _, _)| Some(dy) == it.ends.map(|e| e.0))
            && legs(o, o.y).iter().any(|&(ox, oright, odown, ohead)|
                (ox - x).abs() < 1.0 && oright == right && odown == down && (head || ohead))
    }));
    // The track would cross the leg into another dipping arrow's head.
    let crosses_head = |y: i64| placed.iter().any(|o| match o.ends {
        Some((dot_y, to, from)) if o.y != dot_y && (y - dot_y).signum() == (o.y - dot_y).signum()
            && (y - dot_y).abs() < (o.y - dot_y).abs() => {
            let d = ((to - from).abs() / 3.0).min(20.0) * (y - dot_y) as f64 / (o.y - dot_y) as f64;
            let x = if from > to { to + d } else { to - d };
            x > it.lo && x < it.hi
        }
        _ => false,
    });
    // Below the arrows dipping whole rows under the row, if there are any:
    // the rows inserted for them leave room.
    let deepest = placed.iter()
        .filter(|o| o.ends.is_some_and(|(dy, _, _)| dy == base) && o.y - base >= LINE_SPACE)
        .map(|o| o.y).max();
    [base, base + LANE_STEP, base - LANE_STEP, it.y + LANE_STEP, it.y - LANE_STEP].into_iter()
        .chain(deepest.map(|y| y + LANE_STEP))
        .find(|&y| y != it.y && !lies_on(y) && !passes_dot(y) && !legs_meet(y) && !crosses_head(y))
}

impl ArrowLanes {
    /// The calls with no column of their own, side by side at the edge of
    /// their row.
    fn lay_gutter(&mut self, items: Vec<LaneItem>, signs: &BTreeSet<usize>) {
        let mut rows: BTreeMap<i64, Vec<ArrowKey>> = BTreeMap::new();
        for it in items.into_iter().filter(|it| matches!(it.kind, LaneKind::FnResult)) { rows.entry(it.y).or_default().push(it.key); }
        for (_, mut keys) in rows {
            // (Several results that go to the caller on one row: their ƒ side by
            // side, and one arrow up, on the right of the last.)
            keys.sort_by_key(|k| (!signs.contains(&k.0), k.0));
            let room = keys.len().min(3) as f64;
            let first = if room > 1.0 { (FN_RESULT_LOGO_X - 8.0 * (room - 1.0)).max(0.0) } else { FN_RESULT_LOGO_X };
            let last = keys.len() - 1;
            for (i, key) in keys.into_iter().enumerate() {
                // (More than three: the first ones above.)
                let (at, line) = if i + 3 > last { (room - 1.0 - (last - i) as f64, 0) } else { ((i % 3) as f64, ((last - i) / 3) as i64) };
                self.gutter.insert(key, (first + at * 15.0, -line * LANE_STEP));
                if i < last { self.gutter_signs.insert(key); }
            }
        }
    }

    /// Keeps what a probing pass draws (`untangle`).
    fn capture(&mut self, mut d: Drawn, arrows: &ArrowPass) {
        if d.logo.is_none() {
            d.effect = arrows.given_effect(d.key.0);
        }
        if self.probing {
            self.drawn.push(d);
        } else if !self.recording {
            self.painted_bottom = d.pieces.iter()
                .map(|&(a, b)| a.1.max(b.1) + 2.5)
                .chain(d.arcs.iter().map(|arc| arc.center.1 + if arc.up { 2.5 } else { HOP_RADIUS + 2.5 }))
                .chain(d.tri.iter().map(|p| p.1))
                .chain(d.logo.map(|(_, y)| y + 3.0))
                .fold(self.painted_bottom, f64::max);
            self.painted_shafts.extend(&d.pieces);
        }
    }

    fn settings(&self) -> LaneSettings {
        LaneSettings {
            lane_y: self.lane_y.clone(), flipped: self.flipped.clone(), slot: self.slot.clone(),
            leg_dx: self.leg_dx.clone(), far: self.far.clone(), self_right: self.self_right.clone(),
            level_in: self.level_in.clone(),
            leg_turn: self.leg_turn.clone(),
            on_row: self.on_row.clone(),
        }
    }

    fn set(&mut self, s: LaneSettings) {
        self.lane_y = s.lane_y;
        self.flipped = s.flipped;
        self.slot = s.slot;
        self.leg_dx = s.leg_dx;
        self.far = s.far;
        self.self_right = s.self_right;
        self.level_in = s.level_in;
        self.leg_turn = s.leg_turn;
        self.on_row = s.on_row;
    }

    /// The other ways `untangle` may draw the arrow or logo `key`, given
    /// how it is drawn now (`drawn`): a column's arrow to itself on its
    /// dot's other side; a logo on its dot's other side; an arrow between
    /// two columns on another track (level with either dot, or half or a
    /// whole row off either, at most half a row above them, within `ys`),
    /// and, where it runs on a track, with its legs at other angles. With
    /// `far` (a last resort) also: its track running on past its head's
    /// dot, a logo off its dot's row, a result to the caller half a row
    /// lower, and, for an arrow whose head lies on another's shaft, its
    /// head coming in level or nearly, from either side (`level_in_ways`).
    fn alternatives(&self, key: (usize, usize), drawn: &[Drawn], ys: (i64, i64), far: bool, on_leg: bool, arrows: &ArrowPass) -> Vec<LaneSettings> {
        let now = self.settings();
        let mut out = Vec::new();
        let mine: Vec<&Drawn> = drawn.iter().filter(|d| d.key == key).collect();
        if let Some(&((tx, ty), (fx, fy), line_y)) = self.ends.get(&key) {
            if (tx, ty) == (fx, fy) {
                let mut s = now.clone();
                if !s.self_right.remove(&key) {
                    s.self_right.insert(key);
                }
                out.push(s);
                return out;
            }
            let width = (tx - fx).abs();
            // Never dip onto or past the next statement's row when both
            // endpoints sit above it (symmetric to the upper bound below).
            let next_stmt_y = self
                .rows
                .as_ref()
                .and_then(|rows| rows.next_numbered_after(SvgRow(key.1)))
                .map(|r| get_y_axis_pos(r.0));
            let past_next_row = |y: i64| {
                next_stmt_y.is_some_and(|ny| ny > ty.max(fy) + 10 && y as f64 >= ny as f64 - SHAFT_HALF)
            };
            // (A head coming in level, or nearly, is a last resort for a
            // head on another arrow's shaft, #1499: elsewhere it loops
            // round its dot for less.)
            let boxed = far && mine.iter().filter(|a| a.logo.is_none()).any(|a| drawn.iter()
                .any(|b| b.logo.is_none() && b.var != "caller" && b.to != "caller" && {
                    let (a, b) = (cost_mark(a, self), cost_mark(b, self));
                    !arrow_cost::one_arrow(&a, &b) && arrow_cost::head_on_shaft(&a, &b)
                }));
            // The track it runs on now, if any: a trapezoid's middle piece.
            let track = mine.iter().find(|d| d.logo.is_none() && d.pieces.len() == 3)
                .map(|d| d.pieces[1].0 .1.round() as i64);
            // D50, D59: a bundle's member moves only with its bundle: to
            // the bundle's other places, as a block (`bundle_blocks`), with
            // its legs as they fall; then its own legs at other angles.
            let bundled = arrows.bundle_members(key.0).filter(|_| ty == fy).is_some();
            if let Some((_, members)) = arrows.bundle_members(key.0).filter(|_| ty == fy) {
                let rank = arrows.bundle_of(key.0).map_or(0, |(_, r)| r) as i64;
                let y0 = self.lane_y.get(&(members[0], key.1)).copied().unwrap_or(track.unwrap_or(ty) - rank * LANE_STEP);
                let span = (members.len() as i64 - 1) * LANE_STEP;
                for b0 in bundle_blocks(ty, y0, members.len()).into_iter().take(6) {
                    if b0 == y0 || b0 < ys.0 || b0 + span > ys.1 || past_next_row(b0 + span) {
                        continue;
                    }
                    let mut s = now.clone();
                    s.set_block(key, b0, arrows);
                    for &m in &members {
                        s.leg_dx.remove(&((m, key.1), true));
                        s.leg_dx.remove(&((m, key.1), false));
                        s.far.remove(&(m, key.1));
                        s.level_in.remove(&(m, key.1));
                    }
                    out.push(s);
                }
            }
            if let Some(track) = track {
                let depth = (track - ty).abs() as f64;
                let tail_depth = (track - fy).abs() as f64;
                let lane = self.lane_y.contains_key(&key);
                let default = if lane { (width / 3).min(20) } else { 20 };
                let tail = self.leg_dx.get(&(key, false)).copied().unwrap_or(default);
                // No leg steeper than 75 degrees: it would run along the
                // column it leaves or reaches.
                let steepest = |depth: f64| (depth * 15f64.to_radians().tan()).ceil() as i64;
                let mut legs = Vec::new();
                for angle in [25.0_f64, 35.0, 45.0, 55.0, 65.0, 75.0] {
                    let d = (depth / angle.to_radians().tan()).round() as i64;
                    if d < 2 || d > width - 6 {
                        continue;
                    }
                    // The tail's leg at the same angle (nested inside, or
                    // around, another arrow between the same two dots), or
                    // as it is, if there is room.
                    for t in [(tail_depth / angle.to_radians().tan()).round() as i64, tail.min(width - d - 4)] {
                        if t >= 2 && t >= steepest(tail_depth) && d + t <= width - 4 && !legs.contains(&(d, t)) {
                            legs.push((d, t));
                        }
                    }
                }
                for (d, t) in legs {
                    let mut s = now.clone();
                    s.leg_dx.insert((key, true), d);
                    s.leg_dx.insert((key, false), t);
                    out.push(s);
                }
                if far {
                    let mut s = now.clone();
                    if !s.far.remove(&key) {
                        s.far.insert(key);
                    }
                    out.push(s);
                }
            }
            // (A bundle's member: none of the tracks below, `bundled`.)
            if bundled {
                return out;
            }
            let mut cands = vec![ty, fy];
            for base in [ty, fy, line_y] {
                for k in [1, -1, 2, -2] {
                    cands.push(base + k * LANE_STEP);
                }
            }
            let mut seen = std::collections::HashSet::new();
            for y in cands {
                // (Never more than half a row above its higher dot: it
                // would run among the line above's marks; nor onto/past
                // the next statement row below.)
                if y < ys.0 || y > ys.1 || y < ty.min(fy) - LANE_STEP || past_next_row(y) || Some(y) == track || !seen.insert(y) {
                    continue;
                }
                // Level, on its own row: no track at all.
                if y == ty && ty == fy && track.is_none() {
                    continue;
                }
                let mut s = now.clone();
                s.lane_y.insert(key, y);
                s.leg_dx.remove(&(key, true));
                s.leg_dx.remove(&(key, false));
                s.far.remove(&key);
                s.level_in.remove(&key);
                out.push(s.clone());
                // (A last resort: the head coming in level along its dot's
                // row, or nearly, from either side, #1499.)
                if boxed && y != ty {
                    for (past, angle) in level_in_ways() {
                        let mut s = s.clone();
                        s.level_in.insert(key, angle);
                        if past { s.far.insert(key); }
                        out.push(s);
                    }
                }
            }
            // (Its current track, the head coming in level.)
            if boxed && track.is_some() {
                for (past, angle) in level_in_ways() {
                    let mut s = now.clone();
                    s.leg_dx.remove(&(key, true));
                    s.leg_dx.remove(&(key, false));
                    s.level_in.insert(key, angle);
                    if past { s.far.insert(key); } else { s.far.remove(&key); }
                    if s.level_in != now.level_in || s.far != now.far {
                        out.push(s);
                    }
                }
            }
            if on_leg {
                // Wide forks leave shallow diagonals across several columns.
                // The usual half-row tracks and 20px bends can all follow
                // one of those diagonals. Try intermediate tracks, varying
                // both bends together so neither end has to follow a leg.
                let mut leg_tracks = BTreeSet::new();
                for base in [fy, ty] {
                    for offset in [0, 8, -8, 15, -15, 23, -23, 30, -30, 38, -38, 45, -45, 53, -53, 60, -60,
                        5, -5, 11, -11, 19, -19, 26, -26, 34, -34] {
                        let y = base + offset;
                        if y < ys.0 || y > ys.1 || y < ty.min(fy) - 2 * LINE_SPACE || (y == ty && y == fy)
                            || !leg_tracks.insert(y) {
                            continue;
                        }
                        for (head, tail) in [(28, 8), (8, 28), (32, 32), (12, 12), (40, 20), (20, 40),
                            (48, 48), (30, 54), (54, 30)] {
                            if head + tail + 4 > width {
                                continue;
                            }
                            let mut s = now.clone();
                            s.lane_y.insert(key, y);
                            s.leg_dx.insert((key, true), head);
                            s.leg_dx.insert((key, false), tail);
                            s.far.remove(&key);
                            s.level_in.remove(&key);
                            out.push(s);
                        }
                    }
                }
            }
        }
        for d in &mine {
            if d.logo.is_none() {
                continue;
            }
            if d.to == "caller" {
                // (A last resort too: its L may cross the row's arrows.)
                if !far {
                    continue;
                }
                let mut s = now.clone();
                let k = s.slot.get(&key).copied().unwrap_or(0);
                s.slot.insert(key, k + 1);
                out.push(s);
            } else {
                let mut s = now.clone();
                if !s.flipped.remove(&key) {
                    s.flipped.insert(key);
                }
                out.push(s.clone());
                // Below or above its dot, on either side of it, clear of
                // a logo left on the dot (a last resort, with `far`).
                for dy in [LOGO_DIP, -LOGO_DIP].into_iter().filter(|_| far) {
                    for flip in [now.flipped.contains(&key), !now.flipped.contains(&key)] {
                        let mut s = now.clone();
                        let Some(&base) = self.logo_rows.get(&key) else { continue };
                        if base + dy < ys.0 || base + dy > ys.1 {
                            continue;
                        }
                        s.lane_y.insert(key, base + dy);
                        if flip { s.flipped.insert(key); } else { s.flipped.remove(&key); }
                        out.push(s);
                    }
                }
            }
        }
        out
    }

    /// Event-row crossings and local bends before moving a whole track.
    fn local_routes(&self, key: ArrowKey, arrows: &ArrowPass) -> Vec<LaneSettings> {
        let Some(&((tx, ty), (fx, fy), _)) = self.ends.get(&key) else { return Vec::new() };
        if tx == fx || ty != fy {
            return Vec::new();
        }
        let mut row = self.settings();
        row.set_lane(key, ty, arrows);
        row.far.remove(&key);
        row.level_in.remove(&key);
        row.leg_turn.remove(&key);
        let mut routes = vec![row.clone()];
        routes.extend(row.with_local_turns(key));
        routes
    }

    /// Put the obstructed track on its event row and fan the other heads
    /// into the same dot from the column side of the gutter. Moving one
    /// arrow at a time cannot make room between three existing heads.
    fn fan_into_dot(&self, key: ArrowKey, drawn: &[Drawn], row: &LaneSettings, ys: (i64, i64), arrows: &ArrowPass) -> Vec<LaneSettings> {
        let Some(&(head @ (tx, ty), (fx, fy), _)) = self.ends.get(&key) else { return Vec::new() };
        // (D50: not a bundle's member, nor into one: a bundle moves only as
        // a whole.)
        if fy != ty || fx == tx || arrows.bundle_members(key.0).is_some() { return Vec::new(); }
        let mut peers: Vec<_> = drawn.iter().filter(|a| a.key != key && a.logo.is_none())
            .filter_map(|a| {
                let &(target, (x, y), _) = self.ends.get(&a.key)?;
                (target == head && y == ty && (x - tx).signum() == (fx - tx).signum())
                    .then_some(((x - tx).abs(), a.key))
            }).collect();
        // One level head and up to two on either side fit in the
        // approach from one side without covering the vertical column.
        if peers.is_empty() || peers.len() > 4 || peers.iter().any(|(_, k)| self.on_row.contains(k) || arrows.bundle_members(k.0).is_some()) {
            return Vec::new();
        }
        // A wider span takes the outer track, so the shorter tail does
        // not cross it on the way out to its own track.
        peers.sort_unstable();
        let mut routes = Vec::new();
        'fan: for sign in [-1, 1] {
            let mut s = row.clone();
            for (i, &(width, k)) in peers.iter().enumerate() {
                let side = if i % 2 == 0 { sign } else { -sign };
                // Separate the heads by 33 degrees. The outer track
                // still leaves clearance around dots on the next row.
                let (depth, angle) = if i < 2 { (LANE_STEP, 33.0_f64) }
                    else { (LINE_SPACE - DOT_SHAFT_CLEARANCE.ceil() as i64, 66.0_f64) };
                let dx = (depth as f64 / angle.to_radians().tan()).round() as i64;
                let tail = (width / 3).min(20);
                let y = ty + side * depth;
                if dx + tail + 4 > width || !(ys.0..=ys.1).contains(&y) { continue 'fan; }
                s.lane_y.insert(k, y);
                s.leg_dx.insert((k, true), dx);
                s.leg_dx.insert((k, false), tail);
                s.far.remove(&k);
                s.level_in.remove(&k);
            }
            routes.push(s);
        }
        routes
    }

    fn repair_alternatives(&self, key: ArrowKey, drawn: &[Drawn], ys: (i64, i64), far: bool, local: bool, arrows: &ArrowPass) -> Vec<LaneSettings> {
        let mut routes = if local { self.local_routes(key, arrows) } else { Vec::new() };
        if local && !routes.first().is_some_and(|s| s.lane_y.get(&key) == self.lane_y.get(&key)
            && !self.far.contains(&key) && !self.level_in.contains_key(&key)) {
            routes.extend(self.settings().with_local_turns(key));
        }
        routes.extend(self.alternatives(key, drawn, ys, far, false, arrows));
        routes
    }
}

/// The ways `ArrowLanes::alternatives` brings a head in level (#1499):
/// on the tail's side or past its dot (`far`), level or at
/// `LEVEL_IN_SLANT` degrees. (Coming in level from past its dot, it can
/// read as one arrow with another leaving the dot straight on, #1349; at
/// that slant it doesn't, and its head still keeps clear of a track half
/// a row off the dot.)
fn level_in_ways() -> [(bool, i64); 4] {
    [(false, 0), (true, 0), (false, LEVEL_IN_SLANT), (true, LEVEL_IN_SLANT)]
}

/// The settings of `ArrowLanes` that `untangle` changes.
#[derive(Clone)]
struct LaneSettings {
    lane_y: HashMap<(usize, usize), i64>,
    flipped: std::collections::HashSet<(usize, usize)>,
    slot: HashMap<(usize, usize), i64>,
    leg_dx: HashMap<((usize, usize), bool), i64>,
    far: std::collections::HashSet<(usize, usize)>,
    self_right: std::collections::HashSet<(usize, usize)>,
    level_in: HashMap<(usize, usize), i64>,
    leg_turn: HashMap<ArrowKey, i64>,
    on_row: BTreeSet<ArrowKey>,
}

impl LaneSettings {
    /// Puts `key` on the track at `y`. A bundle's member moves its bundle
    /// as a whole (D50, D59: never one member alone).
    fn set_lane(&mut self, key: ArrowKey, y: i64, arrows: &ArrowPass) {
        match arrows.bundle_of(key.0).filter(|_| arrows.bundle_members(key.0).is_some()) {
            Some((_, rank)) => self.set_block(key, y - rank as i64 * LANE_STEP, arrows),
            None => { self.lane_y.insert(key, y); }
        }
    }

    /// Puts `key`'s bundle with its first member on the track at `y0`,
    /// the others below it, half a row apart in rank order.
    fn set_block(&mut self, key: ArrowKey, y0: i64, arrows: &ArrowPass) {
        let Some((_, members)) = arrows.bundle_members(key.0) else { return };
        for (k, m) in members.into_iter().enumerate() {
            self.lane_y.insert((m, key.1), y0 + k as i64 * LANE_STEP);
        }
    }

    fn with_local_turns(&self, key: ArrowKey) -> [Self; 2] {
        [12, -12].map(|dy| {
            let mut route = self.clone();
            route.leg_turn.insert(key, dy);
            route
        })
    }
}

/// The arrows between two columns' dots, by key (`ArrowLanes::ends`).
type Ends = BTreeMap<(usize, usize), ((i64, i64), (i64, i64), i64)>;

/// A drawn mark as the arrow invariants read it (`arrow_cost::Mark`):
/// its line is the row's line in the code panel (`ArrowLanes::line`),
/// as `data-rv-line` gives it, and it runs between two columns when the
/// first pass found it between two of their dots (`ArrowLanes::ends`).
fn cost_mark<'a>(d: &'a Drawn, lanes: &ArrowLanes) -> arrow_cost::Mark<'a, u64> {
    arrow_cost::Mark {
        var: &d.var, to: &d.to, line: lanes.line(d.key.1), event: d.event, tip: &d.tip, effect: &d.effect,
        from: d.columns.0, into: d.columns.1,
        between: d.logo.is_none() && lanes.ends.get(&d.key).is_some_and(|(t, f, _)| t != f),
        pieces: &d.pieces, arcs: &d.arcs,
        miters: if d.logo.is_none() { arrow_cost::shaft_miters(&d.pieces, &d.arcs) } else { Vec::new() },
        tri: &d.tri, logo: d.logo,
    }
}

/// What the arrows are drawn among (`arrow_cost::Scene`): the painted
/// dots (`DotLayer::dot_cols` gives each its column and line), the
/// columns' strokes (`legs`, then `cols`) and the stop bars.
fn cost_scene<'a>(drawn: &'a [Drawn], dots: &DotLayer) -> arrow_cost::Scene<'a, u64> {
    arrow_cost::Scene {
        marks: drawn.iter().map(|d| cost_mark(d, &dots.lanes)).collect(),
        dots: dots.positions.iter().map(|&(x, y)| {
            let (col, line) = dots.dot_cols.get(&(x, y)).copied().unwrap_or((u64::MAX, usize::MAX));
            arrow_cost::Dot { x: x as f64, y: y as f64, col, line, radius: DOT_RADIUS, painted_radius: DOT_RADIUS + 0.5 }
        }).collect(),
        segs: dots.legs.iter().chain(&dots.cols).copied().collect(),
        stops: dots.bars.clone(),
    }
}

/// The violations of the arrow invariants the checker would find in this
/// drawing (`arrow_cost::findings`), its marks indexed as in `drawn`, its
/// strokes as in `cost_scene`.
fn arrow_findings(drawn: &[Drawn], dots: &DotLayer) -> Vec<Finding> {
    arrow_cost::findings(&cost_scene(drawn, dots))
}

/// The two drawn marks a finding is about (indices into `drawn`): the
/// mark and the one it lies on, or the mark twice.
fn finding_marks(f: &Finding) -> (usize, usize) {
    match f.on {
        On::Mark(j) => (f.mark, j),
        _ => (f.mark, f.mark),
    }
}

/// The drawn marks' rows: an arrow's key's line (`ArrowKey`).
fn mark_rows(drawn: &[Drawn], f: &Finding) -> [usize; 2] {
    let (i, j) = finding_marks(f);
    [drawn[i].key.1, drawn[j].key.1]
}

const SHAFT_HALF: f64 = arrow_cost::SHAFT_HALF;
/// A dot's radius (`<circle r="5">`), and how far a shaft's centre line
/// keeps from a dot's centre: the dot's 5 px radius plus half its stroke
/// and 1 px of visible space, plus half the shaft.
const DOT_RADIUS: f64 = 5.0;
const DOT_CLEARANCE: f64 = DOT_RADIUS + 0.5 + 1.0;
const DOT_SHAFT_CLEARANCE: f64 = DOT_CLEARANCE + SHAFT_HALF;
const HOP_RADIUS: f64 = 10.0;
/// How far above its dot a raised call icon is drawn (`call_on_dot_svg`).
const RAISED_ICON: i64 = 14;
/// A shaft this close (in y) to a call icon's centre passes over the
/// icon's glyph (an `f` 20 px high, centred on it).
const ICON_REACH: i64 = 8;

/// The raised call icons (`DotLayer::raised_icons`) a level shaft at `y`
/// passes over, strictly between `lo` and `hi`: their x.
fn icons_passed(icons: &DotPositions, y: i64, lo: f64, hi: f64) -> impl Iterator<Item = i64> + '_ {
    icons.iter().filter(move |&&(x, iy)| (iy - y).abs() <= ICON_REACH && x as f64 > lo && (x as f64) < hi).map(|&(x, _)| x)
}

/// Whether a hop's arc (one of the renderer's level half-circles) runs
/// into the head `tri`, within 1.5 px of it.
fn hop_overlaps_head(hop: &Hop, tri: &[(f64, f64)]) -> bool {
    const TOLERANCE: f64 = 1.5;
    let (x, y) = hop.center;
    if inside_tri(tri, hop.center) < -HOP_RADIUS - TOLERANCE {
        return false;
    }
    let (start, end) = hop.chord;
    let in_head = |p| inside_tri(tri, p) >= -TOLERANCE - 1e-9;
    if in_head(start) || in_head(end) {
        return true;
    }
    // If neither endpoint is inside the expanded triangle, the arc
    // must cross one of its three offset edges to enter it.
    let area = (tri[1].0 - tri[0].0) * (tri[2].1 - tri[0].1)
        - (tri[2].0 - tri[0].0) * (tri[1].1 - tri[0].1);
    tri_edges(tri).into_iter().any(|(a, b)| {
        let length = dist(a, b);
        if length < 1e-9 {
            return false;
        }
        let tangent = ((b.0 - a.0) / length, (b.1 - a.1) / length);
        let normal = (-tangent.1 * area.signum(), tangent.0 * area.signum());
        let offset = (a.0 - x) * normal.0 + (a.1 - y) * normal.1 - TOLERANCE;
        if offset.abs() > HOP_RADIUS {
            return false;
        }
        let along = (HOP_RADIUS * HOP_RADIUS - offset * offset).sqrt();
        [-along, along].into_iter().any(|s| {
            let p = (x + offset * normal.0 + s * tangent.0, y + offset * normal.1 + s * tangent.1);
            (if hop.up { p.1 <= y } else { p.1 >= y }) && in_head(p)
        })
    })
}

/// geo9: whether a hop over the dot at `center`, opening `up` or down,
/// runs over a column's stroke on that side (`strokes`: the slanted legs
/// and the vertical stretches): an exit stub's slant ends at its dot from
/// above, and nothing goes on below it.
fn hop_meets_stroke(center: (f64, f64), up: bool, strokes: &[Piece]) -> bool {
    let hop = Hop::half_circle(center, HOP_RADIUS, up, true);
    let side = |pt: (f64, f64)| (pt.0 - center.0).abs() < HOP_RADIUS - 2.0 && if up { pt.1 < center.1 - 2.0 } else { pt.1 > center.1 + 2.0 };
    strokes.iter().filter(|&&p| off_piece(center, p) <= HOP_RADIUS + SHAFT_HALF + 2.0)
        .any(|&p| samples(&[p]).into_iter().any(|pt| side(pt) && hop.distance_to(pt) < SHAFT_HALF + 2.0))
}

fn hop_opens_up((x, y): (i64, i64), preferred: bool, dots: &DotPositions) -> bool {
    let extent = (HOP_RADIUS + DOT_SHAFT_CLEARANCE).ceil() as i64;
    let clear = |up| {
        let hop = Hop::half_circle((x as f64, y as f64), HOP_RADIUS, up, true);
        dots.range((x - extent, i64::MIN)..=(x + extent, i64::MAX))
            .all(|&(dx, dy)| hop.distance_to((dx as f64, dy as f64)) >= DOT_SHAFT_CLEARANCE)
    };
    if !clear(preferred) && clear(!preferred) { !preferred } else { preferred }
}

/// The stop bars a shaft runs along or a head lies on, beyond what
/// `shaft-through-mark` checks (a level shaft through the bar's middle):
/// a shaft's centre line within 4.5 px of the bar's middle, or a head
/// within 2 px of the bar (12 px wide, level). (arrow, bar) pairs.
fn crowded_bars(drawn: &[Drawn], dots: &DotLayer) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (i, d) in drawn.iter().enumerate().filter(|(_, d)| d.logo.is_none()) {
        for (mark, &c) in dots.bars.iter().enumerate() {
            let bar = ((c.0 - 6.0, c.1), (c.0 + 6.0, c.1));
            if d.pieces.iter().any(|&p| off_piece(c, p) < 4.5)
                || (d.tri.len() == 3 && samples(&[bar]).into_iter().any(|p| off_tri(&d.tri, p) < 2.0)) {
                out.push((i, mark));
            }
        }
    }
    out
}

/// The arrows whose shaft lies along a column's vertical stretch (the
/// checker reads only heads there, `arrow-along-leg`; a shaft along a
/// column hides it as well): (arrow, stretch) pairs.
fn shafts_on_cols(drawn: &[Drawn], cols: &[Piece]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (i, d) in drawn.iter().enumerate().filter(|(_, d)| d.logo.is_none()) {
        for (mark, &col) in cols.iter().enumerate() {
            if d.pieces.iter().any(|&piece| shaft_on_leg(piece, col)) {
                out.push((i, mark));
            }
        }
    }
    out
}

/// The head an arrow from `from` into the dot at `dot` is drawn with
/// (its tip on the dot's edge, 12.75 px long, 12 px wide), and the
/// middle of its base, where its shaft stops.
fn head_triangle(from: (f64, f64), dot: (f64, f64)) -> (Vec<(f64, f64)>, (f64, f64)) {
    let l = dist(from, dot).max(1e-9);
    let (ux, uy) = ((dot.0 - from.0) / l, (dot.1 - from.1) / l);
    let tip = (dot.0 - 5.25 * ux, dot.1 - 5.25 * uy);
    let base = (tip.0 - 12.75 * ux, tip.1 - 12.75 * uy);
    (vec![(base.0 - 6.0 * uy, base.1 + 6.0 * ux), tip, (base.0 + 6.0 * uy, base.1 - 6.0 * ux)], base)
}

/// Whether an arrow (its pieces, its head's triangle) lies along one of
/// the references' brackets' slanted ends: its head over more than 6 px
/// of it, or a piece within 4.5 px of it for more than 8 px at less than
/// 30 degrees (`along_leg`'s second rule, wherever it is).
fn on_bracket(pieces: &[Piece], tri: &[(f64, f64)], brackets: &[Piece]) -> bool {
    brackets.iter().any(|&b| {
        let lb = dist(b.0, b.1);
        if lb < 1.0 {
            return false;
        }
        let head = tri.len() == 3 && samples(&[b]).into_iter().filter(|&c| inside_tri(tri, c) > -1.0).count() > 6;
        head || pieces.iter().any(|&p| {
            let lp = dist(p.0, p.1);
            lp >= 1.0 && arrow_cost::sin_between(p, b) < 0.5 && stretch_within(p, b, 4.5) > 8.0
        })
    })
}

/// What `untangle` tries to draw another way, as pairs of indices into
/// `drawn` (a mark on itself, `(i, i)`, for one on a dot, a stroke, a
/// stop bar or the gutter): the arrow invariants' violations
/// (`arrow_findings`), heads on another arrow's hop, tracks hopping dots
/// (`track_hops`; another track that passes none is better) and crowded
/// stop bars.
fn defects(drawn: &[Drawn], dots: &DotLayer, findings: &[Finding]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = findings.iter().map(finding_marks).collect();
    out.extend(head_arc_hits(drawn).map(|(head, arc, _)| (head, arc)));
    out.extend((0..drawn.len()).filter(|&i| drawn[i].track_hops > 0).map(|i| (i, i)));
    out.extend(crowded_bars(drawn, dots).into_iter().map(|(i, _)| (i, i)));
    out
}

fn head_arc_hits(drawn: &[Drawn]) -> impl Iterator<Item = (usize, usize, &Hop)> {
    drawn.iter().enumerate().filter(|(_, a)| a.tri.len() == 3).flat_map(move |(i, a)| {
        drawn.iter().enumerate().filter(move |(j, b)| i != *j && a.tip != b.tip)
            .flat_map(move |(j, b)| b.arcs.iter().filter(move |arc| hop_overlaps_head(arc, &a.tri)).map(move |arc| (i, j, arc)))
    })
}

/// D59: what a drawing of the arrows costs (`ArrowCost`). First the
/// violations of the arrow invariants the checker would report
/// (`arrow_findings`); then the marks read wrongly: two arrows' pieces in
/// line and touching (one running on where the other stops reads as one
/// arrow, however short the shared stretch), two logos on one spot (even
/// of one function) and a crowded stop bar; then a head on another
/// arrow's hop and the dots a track hops; then how many times two arrows
/// cross.
fn arrow_cost(drawn: &[Drawn], dots: &DotLayer, findings: &[Finding]) -> ArrowCost {
    let (crossings, read_wrongly) = arrow_pairs(drawn, dots);
    let on_arcs = head_arc_hits(drawn).map(|(i, _, _)| i).collect::<BTreeSet<_>>().len();
    let hops: usize = drawn.iter().map(|d| d.track_hops).sum();
    let bars = crowded_bars(drawn, dots).len();
    ArrowCost { invariants: findings.len(), visual: read_wrongly.len() + bars, soft: on_arcs + hops,
        crossings: crossings.iter().map(|(_, _, n)| n).sum() }
}

/// The pairs of drawn marks (indices into `drawn`) whose shafts cross, and
/// how many times; and the pairs read wrongly: two arrows' pieces in line
/// and touching, two logos on one spot.
#[allow(clippy::type_complexity)]
fn arrow_pairs(drawn: &[Drawn], dots: &DotLayer) -> (Vec<(usize, usize, usize)>, Vec<(usize, usize)>) {
    let arrows: Vec<usize> = (0..drawn.len()).filter(|&i| drawn[i].logo.is_none()).collect();
    // (Two shafts whose boxes, 4 px wider, don't meet neither cross nor
    // touch.)
    let boxes: Vec<(f64, f64, f64, f64)> = arrows.iter().map(|&i| drawn[i].pieces.iter().flat_map(|&(p, q)| [p, q])
        .fold((f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
            |b, p| (b.0.min(p.0 - 4.0), b.1.min(p.1 - 4.0), b.2.max(p.0 + 4.0), b.3.max(p.1 + 4.0)))).collect();
    let meet = |i: usize, j: usize| {
        let (a, b) = (boxes[i], boxes[j]);
        a.0 <= b.2 && b.0 <= a.2 && a.1 <= b.3 && b.1 <= a.3
    };
    let in_line = |a: Piece, b: Piece| {
        let (la, lb) = (dist(a.0, a.1), dist(b.0, b.1));
        if la < 1.0 || lb < 1.0 {
            return false;
        }
        arrow_cost::sin_between(a, b) < 0.17 && [off_piece(a.0, b), off_piece(a.1, b), off_piece(b.0, a), off_piece(b.1, a)].iter().any(|&d| d < 4.0)
    };
    let marks: Vec<_> = arrows.iter().map(|&i| cost_mark(&drawn[i], &dots.lanes)).collect();
    let (mut crossings, mut wrong) = (Vec::new(), Vec::new());
    for (n, &i) in arrows.iter().enumerate() {
        for (m, &j) in arrows.iter().enumerate().skip(n + 1) {
            if !meet(n, m) {
                continue;
            }
            let (a, b) = (&drawn[i], &drawn[j]);
            let k = shaft_crossings(a, b);
            if k > 0 { crossings.push((i, j, k)); }
            if !arrow_cost::one_arrow(&marks[n], &marks[m]) && a.pieces.iter().any(|&p| b.pieces.iter().any(|&q| in_line(p, q))) {
                wrong.push((i, j));
            }
        }
    }
    let logos: Vec<(usize, (f64, f64))> = drawn.iter().enumerate().filter_map(|(i, d)| d.logo.map(|l| (i, l))).collect();
    for (n, &(i, a)) in logos.iter().enumerate() {
        if let Some(&(j, _)) = logos[n + 1..].iter().find(|(_, b)| (a.0 - b.0).abs() < 12.0 && (a.1 - b.1).abs() < 18.0) {
            wrong.push((i, j));
        }
    }
    (crossings, wrong)
}

fn shaft_crossings(a: &Drawn, b: &Drawn) -> usize {
    let cross = |(p, q): Piece, (r, t): Piece| {
        let d = (q.0 - p.0) * (t.1 - r.1) - (q.1 - p.1) * (t.0 - r.0);
        if d.abs() < 1e-9 {
            return false;
        }
        let u = ((r.0 - p.0) * (t.1 - r.1) - (r.1 - p.1) * (t.0 - r.0)) / d;
        let v = ((r.0 - p.0) * (q.1 - p.1) - (r.1 - p.1) * (q.0 - p.0)) / d;
        u > 0.0 && u < 1.0 && v > 0.0 && v < 1.0
    };
    a.pieces.iter().map(|&p| b.pieces.iter().filter(|&&q| cross(p, q)).count()).sum()
}
/// How many rows below its line an arrow is stacked: its place among the
/// arrows its line map lists for `row`. An arrow the map doesn't list (a
/// borrow's end placed in its arm) is drawn
/// first on its line, and so is a return from a reference to itself.
fn arrow_order_of(row: usize, ev: &GivenArrow, arrows: &ArrowPass) -> i64 {
    let line_map = fetch_line_map(arrows);
    let column = |t: &ResourceTy| t.extract_rap().filter(|r| !r.is_fn()).map(|r| *r.hash());
    let own = arrows.bundle_members(ev.id()).and_then(|(_, m)| line_map.get(&row)?.iter().find(|x| x.id() == m[0])).unwrap_or(ev);
    let (own_from, own_to) = own.endpoints();
    let (own_from, own_to) = (column(own_from), column(own_to));
    let bundled = arrows.bundle_members(ev.id()).is_some();
    let logo = |x: &GivenArrow| bundled && matches!(x, GivenArrow::PassByStaticReference { to, .. } | GivenArrow::PassByMutableReference { to, .. }
        if to.extract_rap().is_some_and(|r| r.is_fn()));
    let tracked = |x: &GivenArrow| !logo(x) && {
        let (from, to) = x.endpoints();
        let (from, to) = (column(from), column(to));
        from.is_some() && to.is_some() || to.is_some() && to == own_from || from.is_some() && from == own_to
    };
    let first = arrows.given_track(ev.id()).map(|(_, first)| first);
    let at = |x: &GivenArrow| match first { Some(first) => x.id() == first, None => x == ev };
    let later_instance = |x: &GivenArrow| arrows.given_track(x.id()).is_some_and(|(track, _)| track > 0);
    let rows_of = |x: &GivenArrow| arrows.bundle_members(x.id()).map_or(1, |(_, m)| m.len().div_ceil(2));
    let order = line_map.get(&row)
        .and_then(|evs| {
            let before: Vec<&GivenArrow> = row_order(row, evs, arrows).into_iter().filter(|x| !later_instance(x) && (at(x) || tracked(x))).collect();
            let k = before.iter().position(|x| at(x))?;
            Some(before[..k].iter().map(|x| rows_of(x)).sum::<usize>())
        })
        .unwrap_or(0) as i64;
    match ev {
        GivenArrow::StaticDie { from, to, .. } | GivenArrow::MutableDie { from, to, .. }
            if from.is_same_underlying(to) => 0,
        _ => order,
    }
}

fn row_order<'a>(row: usize, evs: &'a [GivenArrow], arrows: &ArrowPass) -> Vec<&'a GivenArrow> {
    let mut out: Vec<&GivenArrow> = evs.iter().collect();
    let exec = |x: &GivenArrow| arrows.exec.get(&x.id()).and_then(|k| Some((k.body, k.exec?)));
    let column = |t: &ResourceTy| t.extract_rap().filter(|r| !r.is_fn()).map(|r| *r.hash());
    let ends = |x: &GivenArrow| { let (f, t) = x.endpoints(); (column(f), column(t)) };
    let x = |id: usize, hash: u64| arrows.ends.get(&(id, hash)).map(|c| c.x_val);
    let one_way = |first: &GivenArrow, (p, q): (u64, u64), second: &GivenArrow, r: u64| {
        let (Some(xp), Some(xq), Some(xq2), Some(xr)) = (x(first.id(), p), x(first.id(), q), x(second.id(), q), x(second.id(), r)) else { return false };
        let clear = |a: i64, b: i64| !arrows.row_dots.get(&row).is_some_and(|dots| dots.iter()
            .any(|&(h, x)| h != p && h != q && h != r && x > a.min(b) && x < a.max(b)));
        xq == xq2 && (xp < xq && xq < xr || xp > xq && xq > xr) && clear(xp, xq) && clear(xq, xr)
    };
    let earlier = |a: &GivenArrow, b: &GivenArrow| {
        let ((Some(af), Some(at)), (Some(bf), Some(bt))) = (ends(a), ends(b)) else { return false };
        let chained = at == bf && af != bt && one_way(a, (af, at), b, bt) || bt == af && bf != at && one_way(b, (bf, bt), a, at);
        chained && af != at && bf != bt && matches!((exec(a), exec(b)), (Some((ab, ae)), Some((bb, be))) if ab == bb && be < ae)
    };
    let mut changed = true;
    while changed {
        changed = false;
        for j in 1..out.len() {
            if let Some(i) = (0..j).find(|&i| earlier(out[i], out[j])) {
                out.swap(i, j);
                changed = true;
            }
        }
    }
    out
}

/// `#624`: a row whose arrows (ignoring in-dot call-reference icons) are
/// exactly two non-bundled column-to-column arrows, both touching a
/// struct/tuple member, uses half-row tracks (`LANE_STEP`) instead of full rows.
fn is_member_half_row_line(evs: &[GivenArrow], arrows: &ArrowPass) -> bool {
    let mut count = 0usize;
    for e in evs {
        if matches!(
            e,
            GivenArrow::PassByStaticReference { to, .. }
                | GivenArrow::PassByMutableReference { to, .. }
                if to.extract_rap().is_some_and(|r| r.is_fn())
        ) {
            continue;
        }
        let (ResourceTy::Value(from), ResourceTy::Value(to)) = e.endpoints() else {
            return false;
        };
        if from.is_fn()
            || to.is_fn()
            || from.hash() == to.hash()
            || !(from.is_member() || to.is_member())
            || arrows.bundle_of(e.id()).is_some()
        {
            return false;
        }
        count += 1;
    }
    count == 2
}

fn arrow_dip_of(row: usize, ev: &GivenArrow, arrows: &ArrowPass) -> i64 {
    let line_evs = fetch_line_map(arrows).get(&row);
    if let Some(evs) = line_evs.filter(|evs| GivenArrow::is_param_value_line(evs)) {
        if evs.iter().any(|x| x == ev) {
            return if matches!(ev, GivenArrow::StaticBorrow { .. } | GivenArrow::MutableBorrow { .. }) { LINE_SPACE / 2 } else { 0 };
        }
    }
    let arrow_order = arrow_order_of(row, ev, arrows);
    let step = if line_evs.is_some_and(|evs| is_member_half_row_line(evs, arrows)) {
        LANE_STEP
    } else {
        LINE_SPACE
    };
    step * arrow_order + arrows.given_track(ev.id()).map_or(0, |(track, _)| track * LANE_STEP)
}

fn returns_chain_on_row(row: usize, ev: &GivenArrow, arrows: &ArrowPass) -> bool {
    let (GivenArrow::StaticDie { from, .. } | GivenArrow::MutableDie { from, .. }) = ev else { return false };
    let Some(src) = from.extract_rap() else { return false };
    arrows.events.iter().any(|&(l, ref other)| {
        let (GivenArrow::StaticDie { from: of, to: ot, .. } | GivenArrow::MutableDie { from: of, to: ot, .. }) = other else { return false };
        let (Some(of_rap), Some(ot_rap)) = (of.extract_rap(), ot.extract_rap()) else { return false };
        let id = other.id();
        l == row
            && id != ev.id()
            && !of.is_same_underlying(ot)
            && ot_rap.hash() == src.hash()
            && of_rap.hash() != src.hash()
            && arrow_dip_of(l, other, arrows) == 0
            && column_event_y(of_rap.hash(), id, l, arrows) == column_event_y(ot_rap.hash(), id, l, arrows)
    })
}

fn return_overlaps_borrow_on_row(row: usize, ev: &GivenArrow, arrows: &ArrowPass) -> bool {
    let (GivenArrow::StaticDie { from, to, .. } | GivenArrow::MutableDie { from, to, .. }) = ev else { return false };
    let (Some(src), Some(dst)) = (from.extract_rap(), to.extract_rap()) else { return false };
    arrows.events.iter().any(|&(l, ref other)| {
        let (GivenArrow::StaticBorrow { from: of, to: ot, .. } | GivenArrow::MutableBorrow { from: of, to: ot, .. }) = other else { return false };
        let (Some(of_rap), Some(ot_rap)) = (of.extract_rap(), ot.extract_rap()) else { return false };
        l == row
            && of_rap.hash() == dst.hash()
            && ot_rap.hash() == src.hash()
            && arrow_dip_of(l, other, arrows) == 0
    })
}

// render arrow
#[allow(clippy::too_many_arguments)]
fn render_arrow (
    line_number : &usize,
    arrow: &GivenArrow,
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    visualization_data: &VisualizationData,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
) {
    match arrow {
        GivenArrow::InitParam { param, id } => render_init_param_arrow(line_number, param, id, output, visualization_data, resource_owners_layout, dots, ctx),
        GivenArrow::Move { from: ResourceTy::Value(ResourceAccessPoint::Function(f)), to: ResourceTy::Caller, .. }
        | GivenArrow::MutableBorrow { from: ResourceTy::Value(ResourceAccessPoint::Function(f)), to: ResourceTy::Caller, .. }
        | GivenArrow::StaticBorrow { from: ResourceTy::Value(ResourceAccessPoint::Function(f)), to: ResourceTy::Caller, .. }
        | GivenArrow::Copy { from: ResourceTy::Value(ResourceAccessPoint::Function(f)), to: ResourceTy::Caller, .. } => render_function_result_arrow(line_number, arrow, f, output, visualization_data, registry, dots, ctx),
        GivenArrow::Move { from, to: ResourceTy::Caller, id, .. }
        | GivenArrow::MutableBorrow { from, to: ResourceTy::Caller, id, .. }
        | GivenArrow::StaticBorrow { from, to: ResourceTy::Caller, id, .. }
        | GivenArrow::Copy { from, to: ResourceTy::Caller, id, .. } => render_return_to_caller_arrow(line_number, arrow, from, id, output, visualization_data, resource_owners_layout, dots, ctx),
        _ => render_generic_arrow(line_number, arrow, output, visualization_data, resource_owners_layout, dots, registry, ctx),
    }
}

/// `render_arrow` for every other event: an arrow from one column to
/// another, or a function logo with its short arrow.
#[allow(clippy::too_many_arguments)]
fn render_generic_arrow(
    line_number : &usize,
    arrow: &GivenArrow,
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    visualization_data: &VisualizationData,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
) {
    let (from, to) = arrow.endpoints();
    if arrow_is_undrawn(arrow, from, to) {
        return;
    }
    let option_ref = matches!(arrow, GivenArrow::StaticBorrow { via: Some(_), .. } | GivenArrow::MutableBorrow { via: Some(_), .. })
        && to.extract_rap().is_some_and(|rap| option_ref_copy(visualization_data, rap.hash(), rap.name(), Some(*line_number)).is_some());
    let id = arrow.id();
    let mut title = match arrow {
        GivenArrow::StaticDie { of_ref_var, .. } | GivenArrow::MutableDie { of_ref_var, .. } => {
            let table = &visualization_data.state_table;
            let lookup = |id| table.loan(*visualization_data.fn_source_lines.get(from.hash())?, id);
            let given_ids = ctx.arrows.loans.get(&id).cloned();
            let ids = given_ids.as_deref().unwrap_or_default();
            let loan = match ids { [loan] => lookup(*loan), _ => None };
            let kind_of = |id| lookup(id).and_then(hover_messages::loan_kind_word);
            let kind = ids.first().and_then(|id| kind_of(*id)).filter(|k| ids.iter().all(|id| kind_of(*id) == Some(*k)));
            let endpoint_places = |endpoint: &ResourceTy| endpoint.extract_rap()
                .and_then(|rap| visualization_data.fn_source_lines.get(rap.hash()).map(|start|
                    visualization_data.places(start.body, rap))).unwrap_or_default();
            let from_places = endpoint_places(from);
            let to_places = endpoint_places(to);
            let named_end = ctx.arrows.named_ends.get(&id).copied();
            if named_end == Some(false) {
                let mut t = hover_messages::arrow_end_title(from, to, *of_ref_var, None, kind,
                    None, Some(false), &from_places, &to_places);
                if !*of_ref_var && loan.is_some_and(|l| l.runs && to_places.iter().any(|p| l.whole.contains(p))) {
                    let value = if crate::svg_generator::data::holds_copy_value(to) { "value" } else { "resource" };
                    t.push_str(&format!(". Ending the borrow doesn't move the {value}"));
                }
                t
            } else {
                hover_messages::arrow_end_title(from, to, *of_ref_var, loan, kind,
                    None, named_end, &from_places, &to_places)
            }
        }
        _ => hover_messages::arrow_full_title(arrow, from, to, option_ref),
    };
    if let Some(given) = ctx.arrows.titles.get(&id).cloned() { title = given; }
    // (G3: the release's path, in place of a bare "On this path".)
    if let Some(words) = ctx.arrows.paths.get(&id).cloned() {
        let bare = title.strip_prefix("On this path, ").unwrap_or(&title);
        // (bkfix2 9: no words, a holder that exists only on the path its
        // loan was taken on: no "On this path" either.)
        title = if words.is_empty() {
            let mut c = bare.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        } else { format!("{words}: {bare}") };
    }
    let involved = || [from.extract_rap(), to.extract_rap()].into_iter().flatten();
    let unreachable = involved().find_map(|rap| unreachable_binding(visualization_data, rap));
    if let Some(checked) = unreachable {
        title = unreachable_title(checked, &title);
    }

    let event_name = rv_attrs::given_arrow_event_name(arrow);
    // order of points is to -> from
    let mut data = ArrowData {
        coordinates: Vec::new(),
        coordinates_hbs: String::new(),
        head_points: String::new(),
        title: title,
        rv: ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event(event_name)
            .var_party(from, &ctx.column_ids).to_party(to, &ctx.column_ids).row(*line_number)
            .identity(&ctx.arrows.arrow_identity(id))),
        key: (id, *line_number),
        names: (rv_attrs::party_name(from).to_string(), rv_attrs::party_name(to).to_string()),
        columns: (from.extract_rap().map(|r| *r.hash()), to.extract_rap().map(|r| *r.hash())),
        event: event_name,
        self_right: dots.lanes.self_right.contains(&(id, *line_number)),
    };

    let arrow_length = 20;
    let mut head_offset: f64 = 18.0;

    match (from, to, arrow) {
        (ResourceTy::Value(ResourceAccessPoint::Function(from_function)), to_variable, _)  => {
            let to_timeline = fetch_timeline(to_variable.hash(), resource_owners_layout, id, &ctx.arrows);
            let x1 = to_timeline.x_val;
            let y1 = column_event_y(to_variable.hash(), id, *line_number, &ctx.arrows);
            dots.note_incoming_arrow(*to_variable.hash(), x1, y1);
            let y2 = y1;
            if ctx.arrows.sign_apart(id, *line_number, y1) {
                let key = (id, *line_number);
                if dots.lanes.recording { dots.sign_apart(key, (x1, y1), get_y_axis_pos(*line_number)); }
                let (Some(&(_, (x, y), _)), Some(route)) = (dots.lanes.ends.get(&key), dots.lanes.routes.get(&key).cloned()) else { return };
                draw_route(&route, &data, to_variable, output, resource_owners_layout, dots, &ctx.arrows);
                let sign = FunctionLogoData {
                    x: x - 5, y: y + 5, hash: from_function.hash.to_owned() as u64,
                    title: super::statement::serialize_plain(&ctx.arrows.with_logo_notes(hover_messages::function_logo_title(from_function), id)),
                    rv: ctx.drawing.slot(Rv::new(rv_attrs::FN).event(event_name)
                        .on(Stands::Function, &from_function.name).to_party(to_variable, &ctx.column_ids).row(*line_number)
                        .identity(&ctx.arrows.arrow_identity(id)).stmts(&ctx.arrows.logo_stmts(id), ctx.contract.enabled())),
                };
                // (Its value can go to several dots: one sign.)
                if !dots.lanes.signs_apart.insert((x, y, sign.hash)) { return; }
                let ink = registry.render("function_logo_template", &sign).unwrap();
                let entry = ensure_owner_entry(output, if to_timeline.is_struct_group { to_timeline.owner as i64 } else { -1 });
                if to_timeline.is_struct_group && to_timeline.is_member { &mut entry.1 } else { &mut entry.0 }.dots.push_str(&ink);
                return;
            }
            let clearance = if head_lands_on_call_icon(&(x1 as f64, y1 as f64), dots) {
                CALL_ICON_CLEARANCE as i64
            } else {
                0
            };
            let key = (id, *line_number);
            let track_dip = ctx.arrows.given_track(id).map_or(0, |(track, _)| track / 2 * LANE_STEP);
            let y2 = dots.lanes.lane_y.get(&key).copied().unwrap_or(y2 + track_dip);
            let right = (x1 as f64 + 5.0, (x1 + arrow_length + clearance + 15) as f64);
            let left = (x1 as f64 - (arrow_length + 15) as f64, x1 as f64 - 5.0);
            let prefer_left = diamond_arm_outer_left(to_variable.hash(), resource_owners_layout, x1, &ctx.arrows) == Some(true);
            let (preferred, other) = if prefer_left { (left, right) } else { (right, left) };
            dots.lanes.record(key, y1 + track_dip, preferred.0, preferred.1, LaneKind::Logo { alt: other });
            if dots.lanes.recording {
                dots.lanes.logo_rows.insert(key, y1);
            }
            let flip = dots.lanes.flipped.contains(&key) != prefer_left;
            let ext = given_lane_extension(to_variable.hash(), x1, !flip, arrow_length + clearance, &ctx.arrows);
            let origin = if flip { x1 - arrow_length - 12 - ext } else { x1 + arrow_length + clearance + 3 + ext };
            let ext = ext + clear_logo(dots, origin, y2 + 5, !flip, 0);
            let (x2, logo_x) = if flip {
                (x1 - arrow_length - ext, x1 - arrow_length - 12 - ext)
            } else {
                (x1 + arrow_length + clearance + ext, x1 + arrow_length + clearance + 3 + ext)
            };
            data.coordinates.push((x1 as f64, y1 as f64));
            data.coordinates.push((x2 as f64, y2 as f64));

            let logo = super::statement::serialize_plain(&ctx.arrows.with_logo_notes(hover_messages::function_logo_title(from_function), id));
            let function_data = FunctionLogoData {
                x: logo_x,
                y: y2 + 5,
                hash: from_function.hash.to_owned() as u64,
                title: logo,
                rv: ctx.drawing.slot(Rv::new(rv_attrs::FN).event(event_name)
                    .on(Stands::Function, &from_function.name).to_party(to_variable, &ctx.column_ids).row(*line_number)
                    .identity(&ctx.arrows.arrow_identity(id)).stmts(&ctx.arrows.logo_stmts(id), ctx.contract.enabled())),
            };
            dots.lanes.capture(Drawn {
                key, tip: function_data.title.clone(), event: event_name, var: from_function.name.clone(),
                to: rv_attrs::party_name(to_variable).to_string(),
                logo: Some((logo_x as f64, (y2 + 5) as f64)), ..Default::default()
            }, &ctx.arrows);

            if dots.lanes.probing {
            } else if to_timeline.is_struct_group {
                let owner_entry = ensure_owner_entry(output, to_timeline.owner as i64);
                if to_timeline.is_member {
                    owner_entry.1.dots.push_str(&registry.render("function_logo_template", &function_data).unwrap());
                } else {
                    owner_entry.0.dots.push_str(&registry.render("function_logo_template", &function_data).unwrap());
                }
            }
            else {
                output.get_mut(&-1).unwrap().0.dots.push_str(&registry.render("function_logo_template", &function_data).unwrap());
            }
        }
        (from_variable, ResourceTy::Value(ResourceAccessPoint::Function(function)), GivenArrow::PassByStaticReference { .. })
        | (from_variable, ResourceTy::Value(ResourceAccessPoint::Function(function)), GivenArrow::PassByMutableReference { .. }) => {
            let from_timeline = fetch_timeline(from_variable.hash(), resource_owners_layout, id, &ctx.arrows);

            let given_effect = ctx.arrows.reference_arguments.get(&id).cloned();
            let effect = given_effect.as_ref().map(|(e, _)| *e);
            let given = ctx.arrows.call_titles.get(&id).cloned();
            let mut clauses = match given {
                Some(g) => vec![super::statement::Clause::new(g)],
                None => hover_messages::arrow_call_title_clauses(arrow, function, from_variable, false),
            };
            if let Some(note) = ctx.arrows.call_store_notes.get(&id).cloned() {
                clauses.push(super::statement::Clause::new(note));
            }
            if let Some(effect) = effect {
                let destination = given_effect.as_ref().and_then(|(_, d)| d.as_deref());
                let mut part = hover_messages::mem_transfer(effect, destination).to_owned();
                if let Some(destination) = destination {
                    part.push_str(destination);
                    part.push('.');
                }
                clauses.push(super::statement::Clause::new(part));
            }
            // Choose the closure's call description before appending
            // its statements, including a successful `?` argument.
            if function.name == from_variable.name().as_str() {
                let mutable = matches!(arrow, GivenArrow::PassByMutableReference { .. });
                clauses = vec![super::statement::Clause::new(format!(
                    "{n} is called here. The call {} {n} through a {} reference",
                    if mutable { "may read or write" } else { "may read" },
                    if mutable { "mutable" } else { "shared" },
                    n = styled_name_html(&function.name),
                ))];
            }
            if let (Some(token), Some(main)) = (ctx.arrows.call_claims.get(&id), clauses.first_mut()) {
                main.tokens.0.push(token.clone());
            }
            if let Some(notes) = ctx.arrows.logo_notes.get(&id).cloned() {
                for note in notes {
                    let mut clause = super::statement::Clause::new(note.text);
                    clause.tokens = super::statement::StmtTokens(note.tokens);
                    clauses.push(clause);
                }
            }
            if let Some(checked) = unreachable {
                let raw = super::statement::render_clauses(&clauses);
                clauses = vec![super::statement::Clause::new(unreachable_title(checked, &raw))];
            }
            if dots.lanes.recording || dots.lanes.probing {
                return;
            }

            let mut stmt = super::statement::Statement::from_clauses(clauses, super::statement::StmtKind::Plain);
            if let Some(words) = ctx.arrows.paths.get(&id).cloned()
                .filter(|w| w.starts_with("If ") && !stmt.clauses.first().is_some_and(|c| c.text.starts_with("If "))) {
                let plain = super::statement::strip_html_spans(&words);
                stmt.qualifiers.push(super::statement::PathQualifier::phrase(words, plain, false));
            } else if let Some(words) = ctx.arrows.paths.get(&id).cloned().filter(|w| w.starts_with("On ")) {
                // (txfix25 C094: the arm a call's argument was made on.)
                let plain = super::statement::strip_html_spans(&words);
                stmt.qualifiers.push(super::statement::PathQualifier::branch_on(words, plain, false));
            }
            dots.add_call(
                from_variable.hash().to_owned() as u64,
                from_timeline.x_val,
                column_event_y(from_variable.hash(), id, *line_number, &ctx.arrows),
                from_timeline,
                stmt,
                id,
                event_name,
                *line_number,
            );
        }
        (from_variable, ResourceTy::Value(ResourceAccessPoint::Function(to_function)), _e) => {
            let styled_fn_name = hover_messages::function_logo_title(to_function);
            let from_timeline = fetch_timeline(from_variable.hash(), resource_owners_layout, id, &ctx.arrows);
            head_offset = 10.0;
            let y1 = column_event_y(from_variable.hash(), id, *line_number, &ctx.arrows);
            let y2 = y1;
            let cx = from_timeline.x_val;
            let key = (id, *line_number);
            let left = ((cx - 5 - arrow_length - 12) as f64, cx as f64 - 5.0);
            let right = (cx as f64 + 5.0, (cx + 5 + arrow_length + 15) as f64);
            let prefer_right = diamond_arm_outer_left(from_variable.hash(), resource_owners_layout, cx, &ctx.arrows) == Some(false);
            let (preferred, other) = if prefer_right { (right, left) } else { (left, right) };
            let track_dip = ctx.arrows.given_track(id).map_or(0, |(track, _)| track / 2 * LANE_STEP);
            dots.lanes.record(key, y1 + track_dip, preferred.0, preferred.1, LaneKind::Logo { alt: other });
            if dots.lanes.recording {
                dots.lanes.logo_rows.insert(key, y1);
            }
            let flip = dots.lanes.flipped.contains(&key) != prefer_right;
            let ext = given_lane_extension(from_variable.hash(), cx, flip, 5 + arrow_length, &ctx.arrows);
            let y1 = dots.lanes.lane_y.get(&key).copied().unwrap_or(y1 + track_dip);
            let origin = if flip { cx + 5 + arrow_length + 5 + ext } else { cx - 5 - arrow_length - 10 - ext };
            let ext = ext + clear_logo(dots, origin, y1 + 5, flip, ext + 3);
            // A break can keep the intact owner beside the path passing it
            // to a call and returning. The head extends ten units inwards
            // from the routed end. Keep its base off both hollow sides of
            // that bypass. The call icon must still fit at the new origin.
            let ext = if crate::text_oracle::v2::enabled() && !flip
                && matches!(arrow, GivenArrow::Move { .. }) && origin >= 6
                && dots.branch_cols.iter().any(|&((x, top), (u, end))| {
                    let base = (cx - 5 - arrow_length - ext) as f64 + head_offset;
                    x == u && top < y1 as f64 - 6.0 && end > y1 as f64 + 6.0
                        && x > base && x - base < 4.0 && x - base + 3.0 >= 4.0
                        && dots.legs.iter().any(|&(a, b)| a == (x, end) && b.0 == cx as f64 && b.1 > end)
                })
                && clear_logo(dots, origin - 3, y1 + 5, false, 0) == 0
                && !dots.positions.iter().any(|&(x, y)| (y - y1).abs() < 15 && (x - origin).abs() < 13)
            { ext + 3 } else { ext };
            let (x1, x2, logo_x) = if flip {
                (cx + 5 + arrow_length + ext, cx + 5, cx + 5 + arrow_length + 5 + ext)
            } else {
                (cx - 5 - arrow_length - ext, cx - 5, cx - 5 - arrow_length - 10 - ext)
            };
            data.coordinates.push((x1 as f64, y1 as f64));
            data.coordinates.push((x2 as f64, y2 as f64));

            let function_data = FunctionLogoData {
                x: logo_x,
                y: y1 + 5,
                hash: to_function.hash.to_owned() as u64,
                title: super::statement::serialize_plain(&ctx.arrows.with_logo_notes(styled_fn_name, id)),
                rv: ctx.drawing.slot(Rv::new(rv_attrs::FN).event(event_name)
                    .var_party(from_variable, &ctx.column_ids).to(Stands::Function, &to_function.name).row(*line_number)
                    .identity(&ctx.arrows.arrow_identity(id)).stmts(&ctx.arrows.logo_stmts(id), ctx.contract.enabled())),
            };
            dots.lanes.capture(Drawn {
                key, tip: function_data.title.clone(), event: event_name, var: rv_attrs::party_name(from_variable).to_string(),
                to: to_function.name.clone(),
                logo: Some((logo_x as f64, (y1 + 5) as f64)), ..Default::default()
            }, &ctx.arrows);

            if dots.lanes.probing {
            } else if from_timeline.is_struct_group {
                let owner_entry = ensure_owner_entry(output, from_timeline.owner as i64);
                if from_timeline.is_member {
                    owner_entry.1.dots.push_str(&registry.render("function_logo_template", &function_data).unwrap());
                } else {
                    owner_entry.0.dots.push_str(&registry.render("function_logo_template", &function_data).unwrap());
                }
            }
            else {
                output.get_mut(&-1).unwrap().0.dots.push_str(&registry.render("function_logo_template", &function_data).unwrap());
            }
        },
        (from_variable, to_variable, _) => {
            if plan_variable_arrow(line_number, arrow, from_variable, to_variable, &mut data, head_offset, output, visualization_data, resource_owners_layout, dots, &ctx.arrows) {
                return;
            }
        }
    }

    finish_arrow(data, head_offset, from, output, resource_owners_layout, dots, registry, &ctx.arrows);
}

/// `render_arrow` for an owned function parameter's init (see the comment
/// in `render_arrow`): the L-shaped arrow from outside the scope.
#[allow(clippy::too_many_arguments)]
fn render_init_param_arrow(line_number: &usize, param: &ResourceAccessPoint, id: &usize, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, _visualization_data: &VisualizationData, resource_owners_layout: &BTreeMap<u64, TimelineColumnData>, dots: &mut DotLayer, ctx: &RenderCtx) {
        let is_owned = matches!(
            param,
            ResourceAccessPoint::Owner(_) | ResourceAccessPoint::Struct(_)
        );
        // A static doesn't come from the caller (#690).
        if !is_owned || param.is_static() {
            return;
        }
        let timeline = fetch_timeline(param.hash(), resource_owners_layout, *id, &ctx.arrows);
        let cx = timeline.x_val as f64;
        let y = column_event_y(param.hash(), *id, *line_number, &ctx.arrows);
        dots.note_incoming_arrow(*param.hash(), timeline.x_val, y);
        let cy = y as f64;

        // L sized so the visible horizontal span equals
        // `target_visible` from the bend out to the arrow
        // tip. The vertical leg is shortened to a third of
        // that so it doesn't poke up into the row above —
        // the param dot sits at the same y as the function-
        // header line, and the variable's bold name label is
        // drawn just above the dot. A leg the full
        // `target_visible` tall would cut across the label.
        let leg: f64 = 10.0;
        let head_offset: f64 = 18.0;
        let arrow_tip_protrusion: f64 = 12.75;
        let target_visible: f64 = leg + arrow_tip_protrusion;
        let vertical_line: f64 = target_visible / 3.0;
        let bend_x = cx + head_offset + leg;
        let top_y = cy - vertical_line;
        // Horizontal head end after pullback: the leg of the
        // polyline runs from (bend_x, cy) leftward; pulling
        // back by 18 puts the polyline endpoint at cx + 18.
        // The arrow head's tip then extends 12.75 further
        // leftward, landing 0.25px past the dot's right edge.
        let head_x = cx + head_offset;
        let head_y = cy;
        dots.lanes.record((*id, *line_number), cy as i64, cx + 5.0, bend_x + 3.0, LaneKind::Fixed);

        // Polyline string in render order (source → bend → head).
        let polyline_pts = format!(
            "{} {} {} {} {} {}",
            bend_x, top_y,   // source = top of vertical leg
            bend_x, cy,      // bend
            head_x, head_y,  // head end (pulled-back)
        );

        // Arrowhead at the polyline endpoint, tip extends
        // 12.75 leftward into the dot's right edge; base is 6
        // above and below. Same geometry the other arrow arms
        // produce.
        let bot_v1 = (head_x, head_y + 6.0);
        let bot_v2 = (head_x - 12.75, head_y);
        let bot_v3 = (head_x, head_y - 6.0);

        let title = if param.is_copy_owner() {
            hover_messages::event_dot_copy_init_from_caller(&param.name().to_string())
        } else if param.holds_value() {
            hover_messages::event_dot_owner_init_from_caller_value(&param.name().to_string())
        } else {
            hover_messages::event_dot_owner_init_from_caller(&param.name().to_string())
        };

        // Reuses the regular arrow_template shape (one polygon
        // for the head) but emitted inline because we already
        // have ArrowData populated and assembling the template
        // is overkill for one site.
        let rv = ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event("init_ref_param")
            .on(Stands::Caller, "caller").to_for(*param.hash(), param.name(), &ctx.column_ids).row(*line_number).identity(&ctx.arrows.arrow_identity(*id)));
        dots.lanes.capture(Drawn {
            key: (*id, *line_number), tip: title.clone(), effect: String::new(), event: "init_ref_param", var: "caller".into(), to: param.name().to_string(),
            columns: (None, Some(*param.hash())),
            pieces: vec![((bend_x, top_y), (bend_x, cy)), ((bend_x, cy), (head_x, head_y))],
            tri: vec![bot_v1, bot_v2, bot_v3], logo: None, arcs: Vec::new(), track_hops: 0,
        }, &ctx.arrows);
        let rendered = format!(
            "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
                \x20           <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{polyline_pts}\" style=\"fill: none;\"/>\n\
                \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
                \x20       </g>\n",
            bot_v1.0, bot_v1.1, bot_v2.0, bot_v2.1, bot_v3.0, bot_v3.1,
            title = super::statement::serialize_plain(&title),
            rv = rv,
            polyline_pts = polyline_pts,
        );

        if timeline.is_struct_group {
            let owner_entry = ensure_owner_entry(output, timeline.owner as i64);
            if timeline.is_member {
                owner_entry.1.arrows.push_str(&rendered);
            } else {
                owner_entry.0.arrows.push_str(&rendered);
            }
        } else {
            output.get_mut(&-1).unwrap().0.arrows.push_str(&rendered);
        }
}

/// Both kinds of return arrows can carry the producing occurrence's path.
fn qualified_return_title(ctx: &RenderCtx, id: usize, title: String) -> String {
    match ctx.arrows.paths.get(&id).filter(|w| (w.starts_with("If ") || w.starts_with("On "))
        && !title.starts_with("If ") && !title.starts_with("On ")) {
        Some(words) => format!("{words}: {title}"),
        None => title,
    }
}

/// `render_arrow` for a call's result handed to the caller (#783): the
/// function's logo in the gutter and the L up to the caller.
#[allow(clippy::too_many_arguments)]
fn render_function_result_arrow(line_number: &usize, arrow: &GivenArrow, f: &crate::svg_generator::data::Function, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, _visualization_data: &VisualizationData, registry: &Handlebars, dots: &mut DotLayer, ctx: &RenderCtx) {
        let row_y = get_y_axis_pos(*line_number) as f64;
        let id = arrow.id();
        let key = (id, *line_number);
        dots.lanes.record(key, row_y as i64, FN_RESULT_LOGO_X - 2.0, FN_RESULT_BEND_X + 6.0, LaneKind::FnResult);
        let slot = dots.lanes.slot.get(&key).copied().unwrap_or(0);
        let y = row_y + (slot * LANE_STEP) as f64;
        let squeezed = dots.lanes.squeezed.contains(&key);
        let logo_x = FN_RESULT_LOGO_X - if slot % 2 == 1 || squeezed { FN_RESULT_SLOT_LOGO_DX } else { 0.0 };
        let bend_x = if squeezed { GUTTER_SQUEEZED_BEND_X } else { FN_RESULT_BEND_X + slot as f64 * FN_RESULT_SLOT_DX };
        let (logo_x, y, bend_x) = dots.lanes.gutter.get(&key).map_or((logo_x, y, bend_x), |&(x, d)| (x, row_y + d as f64, x + FN_RESULT_BEND_X - FN_RESULT_LOGO_X));
        let source_x = logo_x + 16.0;
        let head_end_y = row_y - 5.0;
        let tip: f64 = 12.75;
        let styled_fn = styled_name_html(&f.name);
        let last = f.name.rsplit("::").next().unwrap_or(&f.name);
        let named_call = !last.starts_with(|c: char| c.is_uppercase()) && !f.name.ends_with('!');
        let mut title = if f.mir_result && matches!(arrow, GivenArrow::Copy { .. }) {
            let inside = match arrow {
                GivenArrow::Copy { into_ctor: Some(name), .. } => Some(hover_messages::ctor_value_phrase(name)),
                _ => None,
            };
            let result = hover_messages::function_result_value(f);
            match inside {
                Some(value) => format!("The caller receives {value} holding {result}"),
                None => format!("The caller receives {result}"),
            }
        } else if f.callable_result && matches!(arrow, GivenArrow::Move { .. }) {
            hover_messages::arrow_callable_result(f, "the caller")
        } else { hover_messages::arrow_fn_return_title(matches!(arrow, GivenArrow::Copy { .. }), named_call, &styled_fn, f) };
        if f.callable_result {
            let alt = match arrow {
                GivenArrow::Move { break_alt, .. } | GivenArrow::Copy { break_alt, .. } => break_alt.as_ref(),
                _ => None,
            };
            if let Some(alt) = alt {
                if let Some(skipped) = hover_messages::skipped_break_alt(alt) {
                    title = skipped;
                } else {
                    title.push_str(&hover_messages::break_alt_if_suffix(alt));
                }
            }
        }
        if let Some(given) = ctx.arrows.titles.get(&id).cloned() { title = given; }
        title = qualified_return_title(ctx, id, title);
        let ev = rv_attrs::given_arrow_event_name(arrow);
        let rv = ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event(ev).on(Stands::Function, &f.name).to(Stands::Caller, "caller").row(*line_number)
            .identity(&ctx.arrows.arrow_identity(id)));
        let rendered = format!(
            "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
                \x20           <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{source_x} {y} {bend_x} {y} {bend_x} {head_end_y}\" style=\"fill: none;\"/>\n\
                \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
                \x20       </g>\n",
            bend_x - 6.0, head_end_y, bend_x, head_end_y - tip, bend_x + 6.0, head_end_y,
            title = super::statement::serialize_plain(&title),
        );
        let logo = FunctionLogoData {
            x: logo_x as i64,
            y: y as i64 + 5,
            hash: f.hash as u64,
            title: super::statement::serialize_plain(&ctx.arrows.with_logo_notes(hover_messages::function_logo_title(f), id)),
            rv: ctx.drawing.slot(Rv::new(rv_attrs::FN).event(ev).on(Stands::Function, &f.name).to(Stands::Caller, "caller").row(*line_number)
                .identity(&ctx.arrows.arrow_identity(id)).stmts(&ctx.arrows.logo_stmts(id), ctx.contract.enabled())),
        };
        let alone = dots.lanes.gutter_signs.contains(&key);
        if !alone { dots.lanes.capture(Drawn {
            key, tip: title.clone(), effect: String::new(), event: ev, var: f.name.clone(), to: "caller".into(),
            columns: (None, None),
            pieces: vec![((source_x, y), (bend_x, y)), ((bend_x, y), (bend_x, head_end_y))],
            tri: vec![(bend_x - 6.0, head_end_y), (bend_x, head_end_y - tip), (bend_x + 6.0, head_end_y)], logo: None, arcs: Vec::new(), track_hops: 0,
        }, &ctx.arrows); }
        dots.lanes.capture(Drawn {
            key, tip: logo.title.clone(), event: ev, var: f.name.clone(), to: "caller".into(),
            logo: Some((logo.x as f64, logo.y as f64)), ..Default::default()
        }, &ctx.arrows);
        if !dots.lanes.probing {
            let out = &mut output.get_mut(&-1).unwrap().0;
            if !alone { out.arrows.push_str(&rendered); }
            out.dots.push_str(&registry.render("function_logo_template", &logo).unwrap());
        }
}

/// `render_arrow` for a Move/Copy out to the caller (a function's tail
/// expression): the L on the dot's right side.
#[allow(clippy::too_many_arguments)]
fn render_return_to_caller_arrow(line_number: &usize, arrow: &GivenArrow, from: &ResourceTy, id: &usize, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, _visualization_data: &VisualizationData, resource_owners_layout: &BTreeMap<u64, TimelineColumnData>, dots: &mut DotLayer, ctx: &RenderCtx) {
        let rap = match from.extract_rap() {
            Some(r) => r,
            None => return,
        };
        let timeline = fetch_timeline(rap.hash(), resource_owners_layout, *id, &ctx.arrows);
        let cx = timeline.x_val as f64;
        let cy = column_event_y(rap.hash(), *id, *line_number, &ctx.arrows) as f64;

        let leg: f64 = 10.0;
        let head_offset: f64 = 18.0;
        let arrow_tip_protrusion: f64 = 12.75;
        let side = if caller_l_blocked(cx, cy, 1.0, dots) && !caller_l_blocked(cx, cy, -1.0, dots) { -1.0 } else { 1.0 };
        let corner = dots.lanes.corners.get(&(*id, *line_number)).copied();
        if dots.lanes.recording { dots.lanes.corner_dots.insert((*id, *line_number), (cx, cy)); }
        let side = corner.map_or(side, |c| c.0);
        let source_x = cx + side * 5.25;
        let mut bend_x = cx + side * (head_offset + leg);
        if dots.lanes.squeezed.contains(&(*id, *line_number)) {
            bend_x = bend_x.max(GUTTER_SQUEEZED_ARM_BEND_X);
        }
        let vertical_line: f64 = leg / 2.0;
        let track = ctx.arrows.given_track(*id)
            .map_or_else(|| ctx.arrows.arm_tracks.get(id).copied().unwrap_or(0), |(track, _)| track);
        let track = corner.map_or(track, |c| c.1);
        let track_y = cy + (track * LANE_STEP) as f64;
        bend_x += side * track as f64 * FN_RESULT_SLOT_DX;
        let head_end_y = track_y - vertical_line;
        let tail: Vec<(f64, f64)> = if track == 0 {
            vec![(source_x, cy)]
        } else {
            let edge = 5.25 * std::f64::consts::FRAC_1_SQRT_2;
            vec![(cx + side * edge, cy + edge), (cx + side * (track_y - cy), track_y)]
        };
        dots.lanes.record((*id, *line_number), track_y as i64, tail[0].0, bend_x + side * 6.0, LaneKind::CallerL);

        let route: Vec<(f64, f64)> = tail.iter().copied().chain([(bend_x, track_y), (bend_x, head_end_y)]).collect();
        let polyline_pts = route.iter().map(|(x, y)| format!("{x} {y}")).collect::<Vec<_>>().join(" ");

        let head_v1 = (bend_x - 6.0, head_end_y);
        let head_v2 = (bend_x, head_end_y - arrow_tip_protrusion);
        let head_v3 = (bend_x + 6.0, head_end_y);

        let ptc = rap.points_to_copy();
        let message: Box<dyn Fn(&String) -> String> = match arrow {
            GivenArrow::Copy { from: ResourceTy::Value(ResourceAccessPoint::StaticRef(_)), .. } =>
                Box::new(hover_messages::event_dot_copy_ref_to_caller),
            GivenArrow::Copy { .. } => Box::new(hover_messages::event_dot_copy_to_caller),
            GivenArrow::Move { from: ResourceTy::Value(ResourceAccessPoint::MutRef(_)), .. } =>
                Box::new(move |name: &String| hover_messages::event_dot_ref_moved(name, true, ptc, true)),
            _ => { let v = rap.holds_value(); Box::new(move |name: &String| hover_messages::event_dot_move_to_caller(name, v)) }
        };
        let title = match arrow {
            GivenArrow::Move { carried_with: Some((parent, _)), .. } =>
                hover_messages::event_dot_copy_field_returned(rap.name(), parent),
            GivenArrow::Move { via_try: Some(kind), .. } =>
                hover_messages::event_dot_move_into_try(rap.name(), Some("the caller"), *kind, rap.holds_value(), false),
            _ => message(&rap.name().to_string()),
        };

        let alt = match arrow {
            GivenArrow::Move { break_alt, .. } | GivenArrow::Copy { break_alt, .. } => break_alt.as_ref(),
            _ => None,
        };
        let title = if let Some(skipped) = alt.and_then(hover_messages::skipped_break_alt) {
            skipped
        } else {
            let mut title = title;
            if let Some(alt) = alt { title.push_str(&hover_messages::break_alt_if_suffix(alt)); }
            title
        };
        let title = ctx.arrows.titles.get(id).cloned().unwrap_or(title);
        // (txfix27 C015/C100: a return from the right side of `&&`/`||`,
        // `e && l`, happens only where the left side lets it run, MIR
        // `switchInt(e)` before `_0 = copy l`: "If `e` is true: l's value
        // is copied to the caller", as the dot says.)
        let title = qualified_return_title(ctx, *id, title);
        let title = ctx.arrows.with_logo_notes(title, *id);
        let ev = rv_attrs::given_arrow_event_name(arrow);
        let rv = ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event(ev)
            .var_for(*rap.hash(), rap.name(), &ctx.column_ids).to(Stands::Caller, "caller").row(*line_number).identity(&ctx.arrows.arrow_identity(*id))
            .stmts(&ctx.arrows.logo_stmts(*id), ctx.contract.enabled()));
        dots.lanes.capture(Drawn {
            key: (*id, *line_number), tip: title.clone(), effect: String::new(), event: ev, var: rap.name().to_string(), to: "caller".into(),
            columns: (Some(*rap.hash()), None),
            pieces: route.windows(2).map(|w| (w[0], w[1])).collect(),
            tri: vec![head_v1, head_v2, head_v3], logo: None, arcs: Vec::new(), track_hops: 0,
        }, &ctx.arrows);
        let rendered = format!(
            "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
                \x20           <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{polyline_pts}\" style=\"fill: none;\"/>\n\
                \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
                \x20       </g>\n",
            head_v1.0, head_v1.1, head_v2.0, head_v2.1, head_v3.0, head_v3.1,
            title = super::statement::serialize_plain(&title),
            rv = rv,
            polyline_pts = polyline_pts,
        );

        if timeline.is_struct_group {
            let owner_entry = ensure_owner_entry(output, timeline.owner as i64);
            if timeline.is_member {
                owner_entry.1.arrows.push_str(&rendered);
            } else {
                owner_entry.0.arrows.push_str(&rendered);
            }
        } else {
            output.get_mut(&-1).unwrap().0.arrows.push_str(&rendered);
        }
}

/// Whether the L to the caller from the dot at (`cx`, `cy`), drawn to
/// `side`, meets a painted mark: a dot within a head's half-width of its
/// level stretch, or a column's vertical stretch or slanted leg crossed by
/// or running along its stretch or its vertical leg.
fn caller_l_blocked(cx: f64, cy: f64, side: f64, dots: &DotLayer) -> bool {
    let bend_x = cx + side * 28.0;
    let (lo, hi) = ((cx + side * 5.25).min(bend_x + side * 6.0), (cx + side * 5.25).max(bend_x + side * 6.0));
    let (top, bottom) = (cy - 5.0 - 12.75, cy);
    let dot = dots.positions.iter().any(|&(x, y)| (x as f64 != cx || y as f64 != cy)
        && (y as f64 - cy).abs() < 11.0 && x as f64 + 5.0 > lo && (x as f64) - 5.0 < hi);
    let near = |x: f64| x > lo - 2.5 && x < hi + 2.5;
    let stroke = dots.cols.iter().chain(&dots.legs).any(|&((x1, y1), (x2, y2))| {
        let (ylo, yhi) = (y1.min(y2), y1.max(y2));
        // (Crossing the level stretch, or alongside the vertical leg.)
        (ylo < cy && yhi > cy - 0.5 && near(x1 + (x2 - x1) * if (y2 - y1).abs() > 0.0 { (cy - y1) / (y2 - y1) } else { 0.0 }))
            || ((x1 - bend_x).abs() < 6.0 && (x2 - bend_x).abs() < 6.0 && ylo < bottom && yhi > top)
    });
    dot || stroke
}

/// Whether an arrow event is not drawn as an arrow at all (to the caller,
/// to or from an anonymous value, fn to fn, an element's borrow ...).
fn arrow_is_undrawn(arrow: &GivenArrow, from: &ResourceTy, to: &ResourceTy) -> bool {
    match (from, to) {
        (ResourceTy::Anonymous, _) | (_, ResourceTy::Caller) | (_, ResourceTy::Anonymous)
        | (ResourceTy::Value(ResourceAccessPoint::Function(_)), ResourceTy::Value(ResourceAccessPoint::Function(_))) => return true,
        (ResourceTy::Caller, _)
            if matches!(arrow, GivenArrow::StaticBorrow { .. } | GivenArrow::MutableBorrow { .. }) => return true,
        _ => {}
    }
    false
}

/// The arrow between two variables' columns, as the polyline points in
/// `data` (a straight line, or a trapezoid when it dips; see below). Returns
/// true when the arrow was already drawn whole (hopping over dots).
#[allow(clippy::too_many_arguments)]
fn plan_variable_arrow(line_number: &usize, arrow: &GivenArrow, from_variable: &ResourceTy, to_variable: &ResourceTy, data: &mut ArrowData, head_offset: f64, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, _visualization_data: &VisualizationData, resource_owners_layout: &BTreeMap<u64, TimelineColumnData>, dots: &mut DotLayer, arrows: &ArrowPass) -> bool {
        let id = arrow.id();
        let from_timeline = fetch_timeline(from_variable.hash(), resource_owners_layout, id, arrows);
        let to_timeline = fetch_timeline(to_variable.hash(), resource_owners_layout, id, arrows);

        let x1 = to_timeline.x_val;
        let x2 = from_timeline.x_val;
        let y1 = column_event_y(to_variable.hash(), id, *line_number, arrows);
        let y2 = column_event_y(from_variable.hash(), id, *line_number, arrows);
        if (x1, y1) != (x2, y2) {
            dots.note_incoming_arrow(*to_variable.hash(), x1, y1);
            dots.note_outgoing_arrow(x2, y2);
        }
        let key = (id, *line_number);
        if let Some(route) = dots.lanes.routes.get(&key).cloned() {
            draw_route(&route, data, from_variable, output, resource_owners_layout, dots, arrows);
            return true;
        }
        let natural_dip = arrow_dip_of(*line_number, arrow, arrows);
        let dip = dots.lanes.dip.get(&key).copied().unwrap_or(natural_dip);
        let bundled = y1 == y2 && arrows.bundle_members(id).is_some();
        let chained = !bundled && dip == 0 && y1 == y2
            && (returns_chain_on_row(*line_number, arrow, arrows)
                || return_overlaps_borrow_on_row(*line_number, arrow, arrows));
        let row_drop = if chained { LINE_SPACE / 2 } else { dip };
        let line_y = get_y_axis_pos(*line_number);
        let mut y_row = if chained { y1 + row_drop } else { line_y + row_drop };
        let (lo, hi) = (x1.min(x2) as f64, x1.max(x2) as f64);
        if dots.lanes.recording {
            dots.lanes.ends.insert(key, ((x1, y1), (x2, y2), line_y));
            if from_variable.hash() == to_variable.hash() && (x1, y1) == (x2, y2)
                && matches!(arrow, GivenArrow::StaticDie { .. } | GivenArrow::MutableDie { .. }) {
                dots.lanes.borrow_end_stubs.insert(key);
            }
        }
        let whole_rows = !bundled && !chained && dip > 0 && dip % LINE_SPACE == 0
            && !fetch_line_map(arrows).get(line_number).is_some_and(|evs| GivenArrow::is_param_value_line(evs));
        let die = matches!(arrow, GivenArrow::StaticDie { .. } | GivenArrow::MutableDie { .. });
        if whole_rows {
            dots.lanes.record_arrow(key, y_row, y1, x1 as f64, x2 as f64, LaneKind::WholeRows { line_y, dip });
        } else if bundled {
            dots.lanes.record_arrow(key, y_row, y1, x1 as f64, x2 as f64, LaneKind::Bundled { base: y1 });
        } else if y1 == y2 {
            // On its row or a track half a row off it: it may move to
            // another track of the row, where it lies on no other arrow
            // (#1300).
            let y = if row_drop > 0 { y_row } else { y1 };
            dots.lanes.record_arrow(key, y, y1, x1 as f64, x2 as f64, LaneKind::Movable { base: y1, die });
        }
        // Moved to another track of its row: a trapezoid down (or up) to
        // it and back, the way a dipping arrow is drawn.
        // (Back on its own row: straight, hopping any dot between.)
        let lane = dots.lanes.lane_y.get(&key).copied();
        let row_drop = match lane {
            Some(y) => {
                y_row = y;
                y - y1
            }
            None => row_drop,
        };
        // (A track level with the head's dot is one for an arrow whose
        // tail's dot is higher or lower.)
        let lane = lane.filter(|&y| y != y1 || y1 != y2);
        if lane.is_some() || row_drop > 0 {
            // A trapezoid: down (or up) from the source's dot to the track,
            // along it, and back to the target's dot. Its legs are 20 px
            // wide, or as `ArrowLanes::spread_legs` sets them where they
            // meet another arrow at a dot.
            let default = if lane.is_some() { ((hi - lo) / 3.0).min(20.0) as i64 } else { 20 };
            let d_from = dots.lanes.leg_dx.get(&(key, false)).copied()
                .or_else(|| dots.lanes.bundle_leg(key, y1, y_row, hi - lo, arrows)).unwrap_or(default);
            // (Its track running on past the head's dot, the head comes
            // back to it from the far side: `ArrowLanes::far`.)
            let far = if dots.lanes.far.contains(&key) { -1 } else { 1 };
            // A track more than a row off the head's dot, its target's
            // column running on towards it: the 20 px leg would bring the
            // head in at 70 degrees or more, along the column under (or
            // over) the dot (#1488). The head's leg comes in at a one-row
            // dip's angle instead (56 degrees), where the arrow is wide
            // enough.
            let d_to = dots.lanes.leg_dx.get(&(key, true)).copied()
                .or_else(|| dots.lanes.bundle_leg(key, y1, y_row, hi - lo, arrows)).unwrap_or_else(|| {
                let depth = (y_row - y1).abs();
                let toward = (y_row - y1).signum() as f64;
                let (hx, hy) = (x1 as f64, y1 as f64);
                let column_on = dots.cols.iter().any(|&(p, q)| (p.0 - hx).abs() < 0.5 && (q.0 - hx).abs() < 0.5
                    && p.1.min(q.1) <= hy.min(hy + toward * 10.0) + 0.5 && p.1.max(q.1) >= hy.max(hy + toward * 10.0) - 0.5);
                if column_on && depth as f64 > default as f64 * 60f64.to_radians().tan() {
                    // (Coming back from past the dot, `far`, the leg has
                    // the room.)
                    let room = if far == 1 { (hi - lo) as i64 - d_from - 4 } else { i64::MAX };
                    // (At 65 degrees where the 56-degree head would lie on
                    // a reference's bracket leaving the dot on that side;
                    // if that does too, as it was, for `untangle`.)
                    let toward_x = if x2 <= x1 { -far } else { far };
                    [depth * 2 / 3, depth * 7 / 15].into_iter().map(|d| d.min(room).max(default)).find(|&d| {
                        let from = ((x1 + toward_x * d) as f64, y_row as f64);
                        let (tri, base) = head_triangle(from, (hx, hy));
                        !on_bracket(&[(from, base)], &tri, &dots.brackets)
                    }).unwrap_or(default)
                } else {
                    default
                }
            });
            let (x3, x4) = if x2 <= x1 { (x2 + d_from, x1 - far * d_to) } else { (x2 - d_from, x1 + far * d_to) };
            // The head coming in level along its dot's row, or nearly
            // (#1499): from the track, the leg turns `LEVEL_IN_DX` px
            // before the dot, on the tail's side or (`far`) the other one.
            if let Some(bend) = level_in_bend(dots.lanes.level_in.get(&key).copied(), far, (x1, y1), (x2, y2), y_row, d_from) {
                data.coordinates.push((x1 as f64, y1 as f64));
                data.coordinates.extend(bend.iter().map(|&(x, y)| (x as f64, y as f64)));
                data.coordinates.push((x3 as f64, y_row as f64));
                data.coordinates.push((x2 as f64, y2 as f64));
                return false;
            }
            data.coordinates.push((x1 as f64, y1 as f64));
            data.coordinates.push((x4 as f64, y_row as f64));
            data.coordinates.push((x3 as f64, y_row as f64));
            data.coordinates.push((x2 as f64, y2 as f64));
        } else { // straight line
            // Hop over any event dot that sits between the
            // arrow's source and target columns at this line.
            // Without the hop the arrow's polyline runs
            // straight through those middle dots, visually
            // overlapping them and (more importantly) eating
            // their hover events because the arrow's <g>
            // tooltip-trigger sits on top. (Not when one end
            // is on a split dot and the other isn't, see
            // `event_dot_y`: that arrow isn't level.)
            if let Some((rendered, pieces, tri, arcs)) = (y1 == y2).then(|| render_hopping_arrow(
                x1, y1, x2,
                &data.title,
                &data.rv,
                dots,
                if x2 > x1 && head_lands_on_call_icon(&(x1 as f64, y1 as f64), dots) { head_offset + CALL_ICON_CLEARANCE } else { head_offset },
                if dots.lanes.leg_turn.contains_key(&key) || die {
                    &dots.legs
                } else {
                    &[]
                },
                dots.lanes.leg_turn.get(&key).copied(),
            )).flatten() {
                dots.lanes.capture(Drawn {
                    key, tip: data.title.clone(), effect: String::new(), event: data.event, var: data.names.0.clone(), to: data.names.1.clone(),
                    columns: data.columns,
                    pieces, tri, logo: None, arcs, track_hops: 0,
                }, arrows);
                // Inline render done; push to the right
                // output bucket and bypass the post-match
                // polyline pipeline by leaving coordinates
                // empty.
                if resource_owners_layout.contains_key(from_variable.hash()) && resource_owners_layout[from_variable.hash()].is_struct_group {
                    let is_member = resource_owners_layout[from_variable.hash()].is_member;
                    let owner_key = resource_owners_layout[from_variable.hash()].owner as i64;
                    let owner_entry = ensure_owner_entry(output, owner_key);
                    if is_member {
                        owner_entry.1.arrows.push_str(&rendered);
                    } else {
                        owner_entry.0.arrows.push_str(&rendered);
                    }
                } else {
                    output.get_mut(&-1).unwrap().0.arrows.push_str(&rendered);
                }
                return true;
            }
            data.coordinates.push((x1 as f64, y1 as f64));
            // (Task E: a given arrow between dots a port's offset apart, an
            // arm's dot just under its fork, runs level from its tail and
            // turns to its head's dot at the end, rather than slanting the
            // whole way along the fork's legs and past its dot.)
            if y1 != y2 && (y1 - y2).abs() < LANE_STEP && (x2 - x1).abs() > 60 {
                data.coordinates.push(((x1 + (x2 - x1).signum() * 20) as f64, y2 as f64));
            }
            data.coordinates.push((x2 as f64, y2 as f64));
        }
    false
}

/// How far before its dot an arrow whose head comes in level
/// (`ArrowLanes::level_in`) turns level: the head (18 px) and room before
/// it. This also bounds the horizontal extent of a far-side approach.
const LEVEL_IN_DX: i64 = 26;
/// The slant, in degrees, of a head coming in nearly level
/// (`level_in_ways`).
const LEVEL_IN_SLANT: i64 = 14;

/// The two bends of an arrow whose head comes into its dot (`head`) level,
/// or `angle` degrees off level towards its track at `y_row`
/// (`ArrowLanes::level_in`, #1499), head first: where its last leg starts,
/// `LEVEL_IN_DX` px before the dot on the tail's side (`far` 1) or the
/// other (`far` -1), and where the leg before it leaves the track. A
/// far-side bend keeps that leg close to the target column. `None` where
/// it isn't asked for, the track is the dot's row, the legs wouldn't fit
/// between the dot and the tail's leg,
/// or they would run out of the figure on the left.
fn level_in_bend(angle: Option<i64>, far: i64, head: (i64, i64), tail: (i64, i64), y_row: i64, d_from: i64) -> Option<[(i64, i64); 2]> {
    let ((x1, y1), (x2, _)) = (head, tail);
    let angle = angle?;
    if y_row == y1 || x1 == x2 {
        return None;
    }
    let dir = (x2 - x1).signum() * far;
    let a = (angle as f64).to_radians();
    let (dx, dy) = ((LEVEL_IN_DX as f64 * a.cos()).round() as i64, (LEVEL_IN_DX as f64 * a.sin()).round() as i64);
    let by = y1 + (y_row - y1).signum() * dy;
    if (y_row - by).abs() < 4 {
        return None;
    }
    let track_dx = if far == -1 { LEVEL_IN_DX } else { dx + ((y_row - by).abs() * 2 / 3).max(8) };
    let (bx, lx) = (x1 + dir * dx, x1 + dir * track_dx);
    let fits = far == -1 || (lx - x1).abs() + d_from + 4 <= (x2 - x1).abs();
    (fits && bx.min(lx) >= 12).then_some([(bx, by), (lx, y_row)])
}

/// The end of `render_arrow`'s generic case: pull the head back, add the
/// arrowhead and file the finished arrow under its column.
/// Room left between an arrowhead's base and the bend before it (px).
const HEAD_BEND_CLEARANCE: f64 = 3.0;

/// Moves the bend before an arrow's endpoint (`route[1]`, the route
/// running head first) back along the leg before it (towards `route[2]`)
/// until the last leg is `need` px long, if it is shorter. Not past
/// `route[2]`.
fn ensure_head_room(route: &mut [(f64, f64)], need: f64) {
    if route.len() < 3 {
        return;
    }
    let (c0, c1, c2) = (route[0], route[1], route[2]);
    let last = ((c1.0 - c0.0).powi(2) + (c1.1 - c0.1).powi(2)).sqrt();
    let prev = ((c2.0 - c1.0).powi(2) + (c2.1 - c1.1).powi(2)).sqrt();
    if last >= need || prev < 0.5 {
        return;
    }
    let u = ((c2.0 - c1.0) / prev, (c2.1 - c1.1) / prev);
    let w = (c1.0 - c0.0, c1.1 - c0.1);
    let wu = w.0 * u.0 + w.1 * u.1;
    let disc = wu * wu - (w.0 * w.0 + w.1 * w.1) + need * need;
    if disc < 0.0 {
        return;
    }
    let t = (-wu + disc.sqrt()).min(prev);
    if t > 0.0 {
        route[1] = (c1.0 + t * u.0, c1.1 + t * u.1);
    }
}

#[allow(clippy::too_many_arguments)]
fn finish_arrow(mut data: ArrowData, mut head_offset: f64, from: &ResourceTy, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, resource_owners_layout: &BTreeMap<u64, TimelineColumnData>, dots: &mut DotLayer, registry: &Handlebars, arrows: &ArrowPass) {
    // draw arrow only if data.x1 is not default value
    if !data.coordinates.is_empty() {
        let last_index = data.coordinates.len() - 1;
        if head_offset == 18.0 && data.coordinates[last_index].0 > data.coordinates[0].0
            && head_lands_on_call_icon(&data.coordinates[0], dots) {
            head_offset += CALL_ICON_CLEARANCE;
        }

        if data.coordinates.len() == 2 && data.coordinates[0].1 == data.coordinates[1].1 {
            // [0]     [last index]
            // <-------------------
            // (An arrow from a column to itself points left, or right
            // where `self_right` says.)
            if data.coordinates[0].0 < data.coordinates[last_index].0
                || (data.self_right && data.coordinates[0].0 == data.coordinates[last_index].0) {

                data.coordinates[0].0 += head_offset;
            }
            // [last index]     [0]
            // ------------------->
            else {
                data.coordinates[0].0 -= head_offset;
            }
        } else {
            // The head is pulled back along the last leg by `head_offset`.
            // A last leg shorter than that (a track a few px above its
            // target dot, turning down into it) put the endpoint past the
            // bend, and the head, drawn from the bend to the endpoint,
            // pointed away from the dot (#1540). The bend moves back along
            // the leg before it, far enough that the last leg comes into
            // the dot at an angle and keeps the head clear of the bend.
            ensure_head_room(&mut data.coordinates, head_offset + HEAD_BEND_CLEARANCE);

            if data.coordinates[0].0 < data.coordinates[last_index].0 {
                let hypotenuse = (((data.coordinates[1].0 - data.coordinates[0].0) as f64).powi(2) + ((data.coordinates[1].1 - data.coordinates[0].1) as f64).powi(2)).sqrt();
                let cos_ratio = ((data.coordinates[1].0 - data.coordinates[0].0) as f64) / hypotenuse;
                let sin_ratio = ((data.coordinates[1].1 - data.coordinates[0].1) as f64) / hypotenuse;
                data.coordinates[0].0 += cos_ratio * head_offset;
                data.coordinates[0].1 += sin_ratio * head_offset;
            }
            else {
                let hypotenuse = (((data.coordinates[0].0 - data.coordinates[1].0) as f64).powi(2) + ((data.coordinates[1].1 - data.coordinates[0].1) as f64).powi(2)).sqrt();
                let cos_ratio = ((data.coordinates[0].0 - data.coordinates[1].0) as f64) / hypotenuse;
                let sin_ratio = ((data.coordinates[1].1 - data.coordinates[0].1) as f64) / hypotenuse;
                data.coordinates[0].0 -= cos_ratio * head_offset;
                data.coordinates[0].1 += sin_ratio * head_offset;
            }
        }

        // The last point is the tail. Start it at the edge of
        // the source dot rather than its centre. Done after the
        // head pullback so an arrow between the two halves of
        // one column (`s` to `*s`, where both ends start on the
        // same dot) leaves the dot in the direction it points.
        let n = data.coordinates.len();
        data.coordinates[n - 1] =
            tail_off_dot(data.coordinates[n - 1], data.coordinates[n - 2], &dots.positions);
        if let Some(&clearance) = dots.lanes.leg_turn.get(&data.key) {
            data.coordinates = turn_across_legs(&data.coordinates, &dots.legs, clearance as f64);
        }

        // Compute the inline arrow-head triangle, sized to
        // match the previous SVG marker (viewBox 0 0 10 10,
        // markerWidth=3 × strokeWidth=5, path M 0 0 L 8.5 4
        // L 0 8 z). In user coordinates the marker is 15px
        // square; the path's tip at viewBox (8.5, 4) maps
        // to 12.75 user units forward of the reference, and
        // the base half-height is 6 user units. Reference
        // point sits at the polyline endpoint coord[0].
        //
        // Direction at the endpoint = vector from coord[1]
        // (the segment immediately preceding the endpoint
        // in the polyline traversal, both for 2-point lines
        // and for the kinked trapezoid form) to coord[0].
        {
            let ex = data.coordinates[0].0;
            let ey = data.coordinates[0].1;
            let dx = ex - data.coordinates[1].0;
            let dy = ey - data.coordinates[1].1;
            let len = (dx * dx + dy * dy).sqrt();
            let (cos, sin) = if len > 0.0 { (dx / len, dy / len) } else { (1.0, 0.0) };
            // V1 / V3 are the two base corners (perpendicular
            // ±6 from the endpoint), V2 is the tip 12.75 along
            // the line direction beyond the endpoint.
            let v1 = (ex + 6.0 * sin, ey - 6.0 * cos);
            let v2 = (ex + 12.75 * cos, ey + 12.75 * sin);
            let v3 = (ex - 6.0 * sin, ey + 6.0 * cos);
            data.head_points = format!(
                "{},{} {},{} {},{}",
                v1.0, v1.1, v2.0, v2.1, v3.0, v3.1
            );
            // A track off its dots' row hops the dots on it (#1344), the
            // way an arrow level on its row does (`render_hopping_arrow`).
            let route: Vec<(f64, f64)> = data.coordinates.iter().rev().copied().collect();
            let hops = if dots.lanes.probing && !dots.lanes.probe_hops { None } else { track_hops(&route, &dots.positions, &dots.raised_icons) };
            if let Some((d, pieces, arcs, n)) = hops {
                dots.lanes.capture(Drawn {
                    key: data.key, tip: data.title.clone(), effect: String::new(), event: data.event, var: data.names.0.clone(), to: data.names.1.clone(),
                    columns: data.columns,
                    pieces, tri: vec![v1, v2, v3], logo: None, arcs, track_hops: n,
                }, arrows);
                let rendered = format!(
                    "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
                        \x20           <path class=\"arrow-shaft\" stroke-width=\"5px\" d=\"{d}\" style=\"fill: none;\"/>\n\
                        \x20           <polygon points=\"{head}\" class=\"arrow-head\"/>\n\
                        \x20       </g>\n",
                    title = super::statement::serialize_plain(&data.title), rv = data.rv, d = d, head = data.head_points,
                );
                file_arrow(rendered, from, output, resource_owners_layout);
                return;
            }
            dots.lanes.capture(Drawn {
                key: data.key, tip: data.title.clone(), effect: String::new(), event: data.event, var: data.names.0.clone(), to: data.names.1.clone(),
                columns: data.columns,
                pieces: route.windows(2).map(|w| (w[0], w[1])).collect(),
                tri: vec![v1, v2, v3], logo: None, arcs: Vec::new(), track_hops: 0,
            }, arrows);
        }

        while !data.coordinates.is_empty() {
            let recent = data.coordinates.pop();
            data.coordinates_hbs.push_str(&recent.unwrap().0.to_string());
            data.coordinates_hbs.push_str(&String::from(" "));
            data.coordinates_hbs.push_str(&recent.unwrap().1.to_string());
            data.coordinates_hbs.push_str(&String::from(" "));
        }

        // (A probe reads what was captured, not the SVG.)
        if !dots.lanes.probing {
            data.title = super::statement::serialize_plain(&data.title);
            file_arrow(registry.render("arrow_template", &data).unwrap(), from, output, resource_owners_layout);
        }
    }
}

/// Files a drawn arrow under its source's column (a struct's group, or
/// the plain columns).
fn file_arrow(rendered: String, from: &ResourceTy, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, resource_owners_layout: &BTreeMap<u64, TimelineColumnData>) {
    // will need to change this later for structs in conditionals
    if resource_owners_layout.contains_key(from.hash()) && resource_owners_layout[from.hash()].is_struct_group {
        let is_member = resource_owners_layout[from.hash()].is_member;
        let owner_key = resource_owners_layout[from.hash()].owner as i64;
        let owner_entry = ensure_owner_entry(output, owner_key);
        if is_member {
            owner_entry.1.arrows.push_str(&rendered);
        } else {
            owner_entry.0.arrows.push_str(&rendered);
        }
    } else {
        output.get_mut(&-1).unwrap().0.arrows.push_str(&rendered);
    }
}

/// An arrow's route (tail first) with more than one piece, as a path
/// whose level pieces hop over the dots on them (#1344: `match (a, (b,
/// c))`'s `b -> x` dipping through c's dot): its `d`, its straight pieces,
/// its arcs, and how many dots it hops. `None` when no such
/// dot is in the way (a level arrow of one piece is
/// `render_hopping_arrow`'s). A hop bulges up, or down where a dot
/// half a row above would be under it.
fn track_hops(route: &[(f64, f64)], dots: &DotPositions, icons: &DotPositions) -> Option<(String, Vec<Piece>, Vec<Hop>, usize)> {
    const R: f64 = HOP_RADIUS;
    if route.len() < 3 {
        return None;
    }
    let on = |(p, q): Piece| -> Vec<i64> {
        if (p.1 - q.1).abs() > 1e-9 || p.1.fract() != 0.0 {
            return Vec::new();
        }
        let (lo, hi) = (p.0.min(q.0), p.0.max(q.0));
        let mut xs: Vec<i64> = dots.iter().filter(|&&(x, y)| y == p.1 as i64 && x as f64 > lo + R && (x as f64) < hi - R)
            .map(|&(x, _)| x).collect();
        // (D56, D42.1: a call icon raised above its dot that the track
        // passes over is hopped too, where no dot's hop already is.)
        let room = 2 * R as i64;
        let raised: Vec<i64> = icons_passed(icons, p.1 as i64, lo + R, hi - R).filter(|&x| !xs.iter().any(|&d| (d - x).abs() <= room)).collect();
        xs.extend(raised);
        xs.sort_unstable();
        if q.0 < p.0 {
            xs.reverse();
        }
        xs
    };
    if route.windows(2).all(|w| on((w[0], w[1])).is_empty()) {
        return None;
    }
    let mut d = format!("M {} {}", route[0].0, route[0].1);
    let (mut pieces, mut arcs, mut n) = (Vec::new(), Vec::new(), 0);
    for w in route.windows(2) {
        let (p, q) = (w[0], w[1]);
        let mut at = p;
        for x in on((p, q)) {
            let (xf, y) = (x as f64, p.1);
            let right = q.0 > p.0;
            let (near, far) = if right { (xf - R, xf + R) } else { (xf + R, xf - R) };
            let prefer_up = !dots.contains(&(x, y as i64 - LANE_STEP)) || dots.contains(&(x, y as i64 + LANE_STEP));
            // (Over a raised icon, up: its dot is below it.)
            let up = !dots.contains(&(x, y as i64)) || hop_opens_up((x, y as i64), prefer_up, dots);
            // Sweep 1 turns clockwise on screen: going right, over the top.
            let sweep = if right == up { 1 } else { 0 };
            d.push_str(&format!(" L {} {} A {} {} 0 0 {} {} {}", near, y, R, R, sweep, far, y));
            pieces.push((at, (near, y)));
            arcs.push(Hop::half_circle((xf, y), HOP_RADIUS, up, right));
            at = (far, y);
            n += 1;
        }
        d.push_str(&format!(" L {} {}", q.0, q.1));
        pieces.push((at, q));
    }
    Some((d, pieces, arcs, n))
}

/// Turn a level shaft across a shallow leg at a steeper angle, leaving
/// the tracks near its dots alone. The route is checked again after drawing.
fn turn_across_legs(route: &[(f64, f64)], legs: &[Piece], clearance: f64) -> Vec<(f64, f64)> {
    let mut out = vec![route[0]];
    for points in route.windows(2) {
        let (p, q) = (points[0], points[1]);
        if (p.1 - q.1).abs() < 1e-9 {
            let dir = (q.0 - p.0).signum();
            let mut crossings: Vec<_> = legs.iter().filter_map(|&(a, b)| {
                if (b.1 - a.1).abs() < 1e-9 || !shaft_on_leg((p, q), (a, b)) {
                    return None;
                }
                let fraction = (p.1 - a.1) / (b.1 - a.1);
                (0.0..=1.0).contains(&fraction).then(|| a.0 + fraction * (b.0 - a.0))
            }).collect();
            crossings.sort_by(|a, b| (dir * a).total_cmp(&(dir * b)));
            for x in crossings {
                if dir * (x - out.last().unwrap().0) > 18.0 && dir * (q.0 - x) > 18.0 {
                    out.extend([(x - dir * 18.0, p.1), (x - dir * 8.0, p.1 + clearance),
                        (x + dir * 8.0, p.1 + clearance), (x + dir * 18.0, p.1)]);
                }
            }
        }
        out.push(q);
    }
    out
}

/// Where a column crosses a horizontal shaft, including a leg that
/// meets the row at its endpoint.
fn horizontal_crossing_x((p, q): Piece, (a, b): Piece) -> Option<f64> {
    if p.1 != q.1 || a.1 == b.1 {
        return None;
    }
    let t = (p.1 - a.1) / (b.1 - a.1);
    let x = a.0 + t * (b.0 - a.0);
    ((0.0..=1.0).contains(&t) && p.0.min(q.0) < x && x < p.0.max(q.0)).then_some(x)
}

// render arrows that support function
fn render_arrows_string_external_events_version(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    visualization_data: &VisualizationData,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
){
    for &(row, ref ev) in &ctx.arrows.events {
        // The arrows that draw a call icon (see `render_arrow`).
        if let GivenArrow::PassByStaticReference { from, to, .. } | GivenArrow::PassByMutableReference { from, to, .. } = ev {
            if let (Some(rap), ResourceTy::Value(ResourceAccessPoint::Function(_))) = (from.extract_rap(), to) {
                if rap.is_fn() || !resource_owners_layout.contains_key(rap.hash()) {
                    continue;
                }
                let x = fetch_timeline(rap.hash(), resource_owners_layout, ev.id(), &ctx.arrows).x_val;
                dots.call_spots.insert((x, column_event_y(rap.hash(), ev.id(), row, &ctx.arrows)));
            }
        }
    }
    // First only recording what each arrow covers, into a scratch
    // output, so that the tracks can be picked (`ArrowLanes`); then
    // probing passes (`untangle`); then for real.
    let mut scratch: BTreeMap<i64, (TimelinePanelData, TimelinePanelData)> = BTreeMap::new();
    scratch.insert(-1, (TimelinePanelData::empty(), TimelinePanelData::empty()));
    let timing = std::env::var_os("RV3_ARROW_TIMING").is_some();
    let t0 = std::time::Instant::now();
    dots.lanes = ArrowLanes { recording: true, rows: Some(visualization_data.svg_rows().clone()), ..Default::default() };
    render_all_arrows(&mut scratch, visualization_data, resource_owners_layout, dots, registry, ctx);
    dots.plan_raised_icons();
    // (From the compiler's graph every dot stands by now: the arrows are laid
    // out once, and drawn.)
    if crate::facts::graph_lines::enabled() {
        dots.lay_out(&ctx.arrows.own_marks.iter().filter(|m| matches!(m.kind, super::statement::OwnMarkKind::Call { .. })).map(|m| m.id).collect(), &ctx.arrow_ways);
        render_all_arrows(output, visualization_data, resource_owners_layout, dots, registry, ctx);
        return;
    }
    if timing { eprintln!("RV3_ARROW_TIMING record {:?} ({} events)", t0.elapsed(), ctx.arrows.events.len()); }
    let positions = dots.positions.clone();
    dots.lanes.resolve(&positions, &ctx.arrows);
    if timing { eprintln!("RV3_ARROW_TIMING resolve {:?}", t0.elapsed()); }
    if timing {
        let (drawn, findings, cost) = probe(visualization_data, resource_owners_layout, dots, registry, ctx);
        eprintln!("RV3_ARROW_TIMING start: {cost:?}");
        for f in findings.iter().take(4) { eprintln!("RV3_ARROW_TIMING {} {:?} on {:?}", f.invariant.name(), drawn[f.mark].key, f.on); }
    }
    // (`RV3_NO_UNTANGLE`: the tracks as `resolve` picked them, to check
    // the arrow cost's reading against the checker's on a tangled
    // drawing.)
    if std::env::var_os("RV3_NO_UNTANGLE").is_none() {
        untangle(visualization_data, resource_owners_layout, dots, registry, ctx);
    }
    if timing { eprintln!("RV3_ARROW_TIMING untangle {:?}", t0.elapsed()); }
    // (`RV3_COST_DUMP`: the violations the drawing's cost counts, by the
    // checker's name, line and ends, to compare with the checker's.)
    if std::env::var_os("RV3_COST_DUMP").is_some() {
        dots.lanes.probe_hops = true;
        let (drawn, findings, cost) = probe(visualization_data, resource_owners_layout, dots, registry, ctx);
        eprintln!("RV3_COST total {cost:?}");
        for f in &findings {
            let d = &drawn[f.mark];
            let on = match f.on { On::Seg(k) => format!("{:?}", dots.legs.iter().chain(&dots.cols).nth(k)), on => format!("{on:?}") };
            eprintln!("RV3_COST\t{}\t{}\t{}>{}\t{on}", f.invariant.name(), dots.lanes.line(d.key.1), d.var, d.to);
        }
    }
    render_all_arrows(output, visualization_data, resource_owners_layout, dots, registry, ctx);
    if timing { eprintln!("RV3_ARROW_TIMING render {:?}", t0.elapsed()); ctx.arrows.budget_report("render"); }
    // (`RV3_SPENT_DUMP`: the lines whose arrows used a stage's probes.)
    if std::env::var_os("RV3_SPENT_DUMP").is_some() {
        for row in ctx.arrows.budget_spent_rows() {
            eprintln!("RV3_SPENT\t{}", dots.lanes.line(row));
        }
    }
}

fn render_all_arrows(
    out: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    visualization_data: &VisualizationData,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
) {
    for (line_number, arrow) in &ctx.arrows.events {
        match arrow {
            // A place moved out and back into the same place (`p.b` in
            // `p = Pair { a: .., b: p.b };`, #1411): its dot says both;
            // an arrow from the column to itself would read as a stub.
            GivenArrow::Move { from: ResourceTy::Value(f), to: ResourceTy::Value(t), .. } if f.hash() == t.hash() => {}
            _ => render_arrow(line_number, arrow, out, visualization_data, resource_owners_layout, dots, registry, ctx),
        }
    }
    for mark in &ctx.arrows.own_marks {
        render_own_mark(mark, out, dots, registry, ctx);
    }
}

/// d46r1: a statement's own mark where the drawing has none (`OwnMark`),
/// in the gutter on its row as a call's result handed to the caller is
/// (`render_function_result_arrow`), sharing its slots: a call's ƒ, or a
/// return mark, the L up to the caller with no column or ƒ at its start.
fn render_own_mark(mark: &super::statement::OwnMark, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, dots: &mut DotLayer, registry: &Handlebars, ctx: &RenderCtx) {
    let row_y = get_y_axis_pos(mark.row) as f64;
    let key = (mark.id, mark.row);
    dots.lanes.record(key, row_y as i64, FN_RESULT_LOGO_X - 2.0, FN_RESULT_BEND_X + 6.0, LaneKind::FnResult);
    let slot = dots.lanes.slot.get(&key).copied().unwrap_or(0);
    let y = row_y + (slot * LANE_STEP) as f64;
    let squeezed = dots.lanes.squeezed.contains(&key);
    let logo_x = FN_RESULT_LOGO_X - if slot % 2 == 1 || squeezed { FN_RESULT_SLOT_LOGO_DX } else { 0.0 };
    let (logo_x, y) = dots.lanes.gutter.get(&key).map_or((logo_x, y), |&(x, d)| (x, row_y + d as f64));
    match &mark.kind {
        super::statement::OwnMarkKind::Call { name, title, hash } => {
            let logo = FunctionLogoData {
                x: logo_x as i64,
                y: y as i64 + 5,
                hash: *hash,
                title: super::statement::serialize_plain(&ctx.arrows.with_logo_notes(title.clone(), mark.id)),
                rv: ctx.drawing.slot(Rv::new(rv_attrs::FN).event("call").on(Stands::Function, name).to(Stands::Unnamed, "").row(mark.row).identity(&mark.identity)
                    .stmts(&ctx.arrows.logo_stmts(mark.id), ctx.contract.enabled())),
            };
            dots.lanes.capture(Drawn {
                key, tip: logo.title.clone(), event: "call", var: name.clone(), to: String::new(),
                logo: Some((logo.x as f64, logo.y as f64)), ..Default::default()
            }, &ctx.arrows);
            if !dots.lanes.probing {
                output.get_mut(&-1).unwrap().0.dots.push_str(&registry.render("function_logo_template", &logo).unwrap());
            }
        }
        super::statement::OwnMarkKind::Return => {
            let notes: Vec<&str> = ctx.arrows.logo_notes.get(&mark.id).into_iter().flatten().map(|n| n.text.as_str()).collect();
            let title = notes.iter().map(|n| n.trim_end_matches('.')).collect::<Vec<_>>().join(". ") + ".";
            let source_x = logo_x + 4.0;
            let bend_x = if squeezed { GUTTER_SQUEEZED_BEND_X } else if dots.lanes.gutter.contains_key(&key) { logo_x + FN_RESULT_BEND_X - FN_RESULT_LOGO_X } else { FN_RESULT_BEND_X + slot as f64 * FN_RESULT_SLOT_DX };
            let head_end_y = row_y - 5.0;
            let tip: f64 = 12.75;
            let rv = ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event("return").on(Stands::Returned, "return").to(Stands::Caller, "caller").row(mark.row).identity(&mark.identity)
                .stmts(&ctx.arrows.logo_stmts(mark.id), ctx.contract.enabled()));
            let rendered = format!(
                "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
                    \x20           <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{source_x} {y} {bend_x} {y} {bend_x} {head_end_y}\" style=\"fill: none;\"/>\n\
                    \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
                    \x20       </g>\n",
                bend_x - 6.0, head_end_y, bend_x, head_end_y - tip, bend_x + 6.0, head_end_y,
                title = super::statement::serialize_plain(&title),
            );
            dots.lanes.capture(Drawn {
                key, tip: title.clone(), effect: String::new(), event: "return", var: "return".into(), to: "caller".into(),
                columns: (None, None),
                pieces: vec![((source_x, y), (bend_x, y)), ((bend_x, y), (bend_x, head_end_y))],
                tri: vec![(bend_x - 6.0, head_end_y), (bend_x, head_end_y - tip), (bend_x + 6.0, head_end_y)], logo: None, arcs: Vec::new(), track_hops: 0,
            }, &ctx.arrows);
            if !dots.lanes.probing {
                output.get_mut(&-1).unwrap().0.arrows.push_str(&rendered);
            }
        }
    }
}

/// What the arrows are drawn as with `dots.lanes`' current settings,
/// drawn into a scratch output (`ArrowLanes::probing`). A probe is
/// charged to the row being searched (`ArrowBudget`).
fn probe_arrows(
    visualization_data: &VisualizationData,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
) -> Vec<Drawn> {
    let mut scratch: BTreeMap<i64, (TimelinePanelData, TimelinePanelData)> = BTreeMap::new();
    scratch.insert(-1, (TimelinePanelData::empty(), TimelinePanelData::empty()));
    dots.lanes.probing = true;
    dots.lanes.drawn.clear();
    render_all_arrows(&mut scratch, visualization_data, resource_owners_layout, dots, registry, ctx);
    dots.lanes.probing = false;
    ctx.arrows.budget_charge_probe(dots.lanes.drawn.len());
    std::mem::take(&mut dots.lanes.drawn)
}

/// A probe's drawing, the arrow invariants' violations in it, and its
/// cost.
type Probe = (Vec<Drawn>, Vec<Finding>, ArrowCost);

/// `probe_arrows`, read: what it costs (`arrow_cost`).
fn probe(
    visualization_data: &VisualizationData,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
) -> Probe {
    let drawn = probe_arrows(visualization_data, resource_owners_layout, dots, registry, ctx);
    let findings = arrow_findings(&drawn, dots);
    let cost = arrow_cost(&drawn, dots, &findings);
    (drawn, findings, cost)
}

/// D59: what each row's arrows cost in a drawing: the `arrow_cost` of the
/// violations, hops, crowded bars and crossings that involve a mark of
/// that row (one involving two rows counts on both).
fn row_costs(drawn: &[Drawn], dots: &DotLayer, findings: &[Finding]) -> BTreeMap<usize, ArrowCost> {
    let mut out: BTreeMap<usize, ArrowCost> = drawn.iter().map(|d| (d.key.1, ArrowCost::default())).collect();
    let mut add = |rows: [usize; 2], f: &dyn Fn(&mut ArrowCost)| {
        f(out.entry(rows[0]).or_default());
        if rows[1] != rows[0] { f(out.entry(rows[1]).or_default()); }
    };
    for f in findings {
        add(mark_rows(drawn, f), &|c| c.invariants += 1);
    }
    for (i, _, _) in head_arc_hits(drawn) {
        add([drawn[i].key.1; 2], &|c| c.soft += 1);
    }
    for d in drawn.iter().filter(|d| d.track_hops > 0) {
        let n = d.track_hops;
        add([d.key.1; 2], &|c| c.soft += n);
    }
    for (i, _) in crowded_bars(drawn, dots) {
        add([drawn[i].key.1; 2], &|c| c.visual += 1);
    }
    let (crossings, read_wrongly) = arrow_pairs(drawn, dots);
    for (i, j, k) in crossings {
        add([drawn[i].key.1, drawn[j].key.1], &|c| c.crossings += k);
    }
    for (i, j) in read_wrongly {
        add([drawn[i].key.1, drawn[j].key.1], &|c| c.visual += 1);
    }
    out
}

/// D59: `a` with the settings of the arrows on `rows` taken from `b`.
fn with_rows_of(a: &LaneSettings, b: &LaneSettings, rows: &BTreeSet<usize>) -> LaneSettings {
    #[expect(clippy::disallowed_methods, reason = "collected into a hash map again")]
    fn take<K: Eq + std::hash::Hash + Clone, V: Clone>(a: &HashMap<K, V>, b: &HashMap<K, V>, row: impl Fn(&K) -> bool) -> HashMap<K, V> {
        a.iter().filter(|(k, _)| !row(k)).chain(b.iter().filter(|(k, _)| row(k))).map(|(k, v)| (k.clone(), v.clone())).collect()
    }
    #[expect(clippy::disallowed_methods, reason = "collected into a hash set again")]
    fn take_set<K: Eq + std::hash::Hash + Clone>(a: &HashSet<K>, b: &HashSet<K>, row: impl Fn(&K) -> bool) -> HashSet<K> {
        a.iter().filter(|k| !row(k)).chain(b.iter().filter(|k| row(k))).cloned().collect()
    }
    let on = |k: &ArrowKey| rows.contains(&k.1);
    LaneSettings {
        lane_y: take(&a.lane_y, &b.lane_y, on),
        flipped: take_set(&a.flipped, &b.flipped, on),
        slot: take(&a.slot, &b.slot, on),
        leg_dx: take(&a.leg_dx, &b.leg_dx, |(k, _)| on(k)),
        far: take_set(&a.far, &b.far, on),
        self_right: take_set(&a.self_right, &b.self_right, on),
        level_in: take(&a.level_in, &b.level_in, on),
        leg_turn: take(&a.leg_turn, &b.leg_turn, on),
        on_row: a.on_row.iter().filter(|k| !on(k)).chain(b.on_row.iter().filter(|k| on(k))).copied().collect(),
    }
}

/// D59: of two drawings, the one that draws each row's arrows the way
/// the cheaper of the two draws them (`row_costs`), where that costs no
/// more than the cheaper drawing as a whole; else the cheaper one. A
/// row's drawing then doesn't depend on which drawing another row's
/// arrows were better in. `prefer(row, a, b)`: whether `b` draws the row
/// better.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn merge_rows(
    visualization_data: &VisualizationData,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
    (a, pa): (LaneSettings, &Probe),
    (b, pb): (LaneSettings, &Probe),
    prefer: &dyn Fn(usize, ArrowCost, ArrowCost) -> bool,
) -> (LaneSettings, Probe) {
    let (ra, rb) = (row_costs(&pa.0, dots, &pa.1), row_costs(&pb.0, dots, &pb.1));
    let rows: BTreeSet<usize> = rb.iter().filter(|(r, c)| prefer(**r, ra.get(r).copied().unwrap_or_default(), **c)).map(|(r, _)| *r).collect();
    let best = |a: (LaneSettings, &Probe), b: (LaneSettings, &Probe)| if b.1.2 < a.1.2 { (b.0, b.1.clone()) } else { (a.0, a.1.clone()) };
    if rows.is_empty() {
        return (a, pa.clone());
    }
    if rows.len() == rb.len() && ra.keys().all(|r| rb.contains_key(r)) {
        return (b, pb.clone());
    }
    let merged = with_rows_of(&a, &b, &rows);
    dots.lanes.set(merged.clone());
    let pm = probe(visualization_data, resource_owners_layout, dots, registry, ctx);
    let (s, p) = best((a, pa), (b, pb));
    if std::env::var_os("RV3_ARROW_TIMING").is_some() { eprintln!("RV3_ARROW_TIMING merge rows {rows:?}: {:?} vs {:?} / {:?}", pm.2, pa.2, pb.2); }
    if pm.2 <= p.2 { (merged, pm) } else { (s, p) }
}

/// The heads and logos that still lie on another arrow once `resolve`
/// has picked the tracks (#1316): several arrows into one dot from one
/// side, an arrow whose two dots are on different heights, a column's
/// arrow to itself beside an arrow into its dot, a call's logo on a
/// result to the caller, an arrow dipping into a row that has dots
/// (#1323). Probing passes draw the arrows into a scratch output; for
/// each mark on another, the two arrows' (or logos') other ways of being
/// drawn (`ArrowLanes::alternatives`) are tried, and the one that costs
/// least (`ArrowCost`: first the arrow invariants the checker reads) is
/// kept, if it costs less than now. Rows are never added: the tracks stay
/// between the figure's first and last dots or tracks.
///
/// Also a shaft through a dot or along a stop bar, and two arrows end to
/// end (#1344, #1349, `defects`). A track still on a dot hops it
/// (`track_hops`); the search is run with the probes drawing those hops
/// and without (where a hop costs little, the greedy search can settle
/// on one beside a head on a shaft, where without it would have found a
/// clean drawing), and each row keeps the better of the two drawings of
/// its arrows (`merge_rows`).
///
/// D59: every stage keeps a change only if the drawing's `ArrowCost`
/// doesn't get worse, and spends the probes of the row it is redrawing
/// (`ArrowBudget`).
fn untangle(
    visualization_data: &VisualizationData,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
) {
    let start = dots.lanes.settings();
    if std::env::var_os("RV3_ARROW_AUDIT").is_some() {
        dots.lanes.probe_hops = true;
        let (_, _, cost) = probe(visualization_data, resource_owners_layout, dots, registry, ctx);
        eprintln!("RV3_ARROW_AUDIT\tstart\t{}\t{}\t{}", cost.invariants, cost.visual, cost.crossings);
    }
    let mut results = Vec::new();
    ctx.arrows.budget_stage(None);
    for hops in [false, true] {
        dots.lanes.set(start.clone());
        dots.lanes.probe_hops = hops;
        untangle_search(visualization_data, resource_owners_layout, dots, registry, ctx);
        dots.lanes.probe_hops = true;
        let p = probe(visualization_data, resource_owners_layout, dots, registry, ctx);
        results.push((dots.lanes.settings(), p));
    }
    // (A row keeps the drawing without hops weighed on a tie.)
    let (with_hops, without) = (results.pop().unwrap(), results.pop().unwrap());
    let (best, _) = merge_rows(visualization_data, resource_owners_layout, dots, registry, ctx,
        (without.0, &without.1), (with_hops.0, &with_hops.1), &|_, a, b| b < a);
    dots.lanes.set(best);
    // (`RV3_ARROW_AUDIT`: the drawing's cost after each stage, its hops
    // drawn as they will be, D59's "no stage makes it worse".)
    let audit = std::env::var_os("RV3_ARROW_AUDIT").is_some();
    let probes = |stage: &str, dots: &mut DotLayer| {
        if std::env::var_os("RV3_ARROW_TIMING").is_some() {
            ctx.arrows.budget_report(stage);
        }
        if audit {
            let (row, hops) = (ctx.arrows.budget_stage_row(), dots.lanes.probe_hops);
            ctx.arrows.budget_charge(None);
            dots.lanes.probe_hops = true;
            let (_, _, cost) = probe(visualization_data, resource_owners_layout, dots, registry, ctx);
            dots.lanes.probe_hops = hops;
            ctx.arrows.budget_charge(row);
            eprintln!("RV3_ARROW_AUDIT\t{stage}\t{}\t{}\t{}", cost.invariants, cost.visual, cost.crossings);
        }
    };
    probes("search", dots);
    let drawn = probe_arrows(visualization_data, resource_owners_layout, dots, registry, ctx);
    ctx.arrows.budget_stage(Some(RouteRepair::Dots));
    let drawn = if needs_route_repair(&drawn, dots) {
        repair_dot_routes(visualization_data, resource_owners_layout, dots, registry, ctx, &start, drawn);
        probe_arrows(visualization_data, resource_owners_layout, dots, registry, ctx)
    } else {
        drawn
    };
    probes("dot routes", dots);
    ctx.arrows.budget_stage(Some(RouteRepair::Crossings));
    let drawn = if drawn.iter().any(|a| crosses_branches_off_row(a, dots)) {
        repair_arrow_routes(visualization_data, resource_owners_layout, dots, registry, ctx, drawn, RouteRepair::Crossings)
    } else {
        drawn
    };
    probes("crossings", dots);
    ctx.arrows.budget_stage(Some(RouteRepair::Heads));
    let drawn = repair_arrow_routes(visualization_data, resource_owners_layout, dots, registry, ctx, drawn, RouteRepair::Heads);
    probes("heads", dots);
    ctx.arrows.budget_stage(Some(RouteRepair::Gutter));
    let drawn = repair_arrow_routes(visualization_data, resource_owners_layout, dots, registry, ctx, drawn, RouteRepair::Gutter);
    if crate::text_oracle::v2::enabled() {
        source_fan::separate(dots, &drawn, |dots| probe(visualization_data, resource_owners_layout, dots, registry, ctx));
    }
    probes("gutter", dots);
}

fn repair_dot_routes(
    visualization_data: &VisualizationData,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
    start: &LaneSettings,
    drawn: Vec<Drawn>,
) {
    let drawn = repair_arrow_routes(visualization_data, resource_owners_layout, dots, registry, ctx, drawn, RouteRepair::Dots);
    let score = |d: &[Drawn], f: &[Finding], dots: &DotLayer| {
        let gaps = f.iter().filter(|f| matches!(f.on, On::Dot(_))).count();
        let loops = d.iter().filter(|a| runs_past_ends(a, &dots.lanes.ends)).count();
        let detours = d.iter().map(|a| high_track_length(a, &dots.lanes.ends)).sum::<f64>();
        (gaps, loops, detours)
    };
    let findings = arrow_findings(&drawn, dots);
    let mut quality = score(&drawn, &findings, dots);
    if quality == (0, 0, 0.0) {
        return;
    }
    // The affected arrow may need a lane already taken by another
    // arrow. Revisit the lanes together with dot clearance in the cost.
    let hard_hits = |d: &[Drawn], f: &[Finding], dots: &DotLayer| {
        route_hits(d, dots, f).into_iter()
            .filter(|h| !matches!(h, RouteHit::Crossing(..))).collect::<BTreeSet<_>>()
    };
    let mut hits = hard_hits(&drawn, &findings, dots);
    let mut cost = arrow_cost(&drawn, dots, &findings);
    let mut best = dots.lanes.settings();
    for hops in [true, false] {
        dots.lanes.set(start.clone());
        dots.lanes.probe_hops = hops;
        untangle_search(visualization_data, resource_owners_layout, dots, registry, ctx);
        dots.lanes.probe_hops = true;
        let (d, f, c) = probe(visualization_data, resource_owners_layout, dots, registry, ctx);
        let candidate = score(&d, &f, dots);
        if candidate < quality && c.no_worse(cost) {
            let next = hard_hits(&d, &f, dots);
            if next.is_subset(&hits) {
                best = dots.lanes.settings();
                hits = next;
                quality = candidate;
                cost = c;
            }
        }
        if quality == (0, 0, 0.0) {
            break;
        }
    }
    dots.lanes.set(best);
}

/// The violations `untangle_search`'s main pass redraws: all but heads
/// along a column's vertical stretch, which its last pass turns on their
/// own track (they count in the cost all the same).
fn on_column(f: &Finding, dots: &DotLayer) -> bool {
    matches!(f.on, On::Seg(k) if k >= dots.legs.len()) && f.invariant == Invariant::ArrowAlongLeg
}

/// One of `untangle`'s searches, from the current settings.
fn untangle_search(
    visualization_data: &VisualizationData,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
) {
    let (mut drawn, mut findings, mut cost) = probe(visualization_data, resource_owners_layout, dots, registry, ctx);
    let main = |findings: &[Finding], dots: &DotLayer| findings.iter().filter(|f| !on_column(f, dots)).copied().collect::<Vec<_>>();
    let tangled = !defects(&drawn, dots, &main(&findings, dots)).is_empty();
    if !tangled && !findings.iter().any(|f| on_column(f, dots)) {
        return;
    }
    let dot_ys = dots.positions.iter().map(|&(_, y)| y);
    let drawn_ys = drawn.iter().flat_map(|d| d.pieces.iter().flat_map(|&(p, q)| [p.1, q.1])).map(|y| y.round() as i64);
    let ys = (dots.positions.iter().map(|&(_, y)| y).min().unwrap_or(0), dot_ys.chain(drawn_ys).max().unwrap_or(0));
    // (A drawing is tried only while its row has probes left.)
    let eval = |dots: &mut DotLayer, s: &LaneSettings| -> Option<Probe> {
        if ctx.arrows.budget_spent() {
            return None;
        }
        dots.lanes.set(s.clone());
        Some(probe(visualization_data, resource_owners_layout, dots, registry, ctx))
    };
    let keys_of = |d: &[Drawn], (i, j): (usize, usize)| {
        let mut keys = vec![d[i].key, d[j].key];
        keys.dedup();
        keys
    };
    if tangled {
        loop {
            let now = dots.lanes.settings();
            let marks = defects(&drawn, dots, &main(&findings, dots));
            if marks.is_empty() {
                break;
            }
            let local_keys: BTreeSet<_> = findings.iter()
                .filter(|f| matches!(f.on, On::Dot(_) | On::Stop(_)) || (f.invariant == Invariant::ArrowAlongLeg && !on_column(f, dots)))
                .map(|f| drawn[f.mark].key).collect();
            // One arrow or logo drawn another way, for the first mark where
            // that helps; else two, the second for a mark the first leaves
            // (on its own row, or one the first is part of); a track running
            // on past its head's dot only where nothing else helps. Of the
            // drawings that cost less, the cheapest. (Only for rows with
            // probes and steps left, `ArrowBudget`.)
            let mut best: Option<(ArrowKey, LaneSettings, Probe)> = None;
            let better = |c: ArrowCost, best: &Option<(ArrowKey, LaneSettings, Probe)>| {
                c.better(cost) && best.as_ref().is_none_or(|b| c < b.2.2)
            };
            for far in [false, true] {
                'one: for &m in &marks {
                    for key in keys_of(&drawn, m) {
                        if !ctx.arrows.budget_search(key.1) {
                            continue;
                        }
                        for s in dots.lanes.repair_alternatives(key, &drawn, ys, far, local_keys.contains(&key), &ctx.arrows) {
                            let Some(p) = eval(dots, &s) else { break };
                            if better(p.2, &best) {
                                best = Some((key, s, p));
                            }
                        }
                        dots.lanes.set(now.clone());
                    }
                    if best.is_some() {
                        break 'one;
                    }
                }
                if best.is_some() {
                    break;
                }
                for &m in &marks {
                    for key in keys_of(&drawn, m) {
                        if !ctx.arrows.budget_search(key.1) {
                            continue;
                        }
                        for s1 in dots.lanes.repair_alternatives(key, &drawn, ys, far, true, &ctx.arrows) {
                            ctx.arrows.budget_search(key.1);
                            let Some((d1, f1, c1)) = eval(dots, &s1) else { break };
                            if c1.invariants > cost.invariants + 1 {
                                dots.lanes.set(now.clone());
                                continue;
                            }
                            for m2 in defects(&d1, dots, &main(&f1, dots)) {
                                // (A mark of another row only where it is
                                // on this arrow, or this arrow on it.)
                                let with_key = d1[m2.0].key == key || d1[m2.1].key == key;
                                for key2 in keys_of(&d1, m2).into_iter().filter(|k| k.1 == key.1 || with_key) {
                                    if !ctx.arrows.budget_search(key2.1) {
                                        continue;
                                    }
                                    dots.lanes.set(s1.clone());
                                    for s2 in dots.lanes.repair_alternatives(key2, &d1, ys, far, true, &ctx.arrows) {
                                        let Some(p) = eval(dots, &s2) else { break };
                                        if better(p.2, &best) {
                                            best = Some((key, s2, p));
                                        }
                                    }
                                }
                            }
                            dots.lanes.set(now.clone());
                        }
                    }
                    if best.is_some() {
                        break;
                    }
                }
                if best.is_some() {
                    break;
                }
            }
            dots.lanes.set(now);
            let Some((key, s, p)) = best else { break };
            if std::env::var_os("RV3_ARROW_TIMING").is_some() { eprintln!("RV3_ARROW_TIMING step {key:?}: {:?} -> {:?}", cost, p.2); ctx.arrows.budget_report("step"); }
            ctx.arrows.budget_step(key.1);
            dots.lanes.set(s);
            (drawn, findings, cost) = p;
        }
    }
    ctx.arrows.budget_charge(None);
    // Then a head still along a column (#1488): the same track with its
    // legs at other angles, or running on past the head's dot and coming
    // back to it from the far side (#1316), so that the rows a dipping
    // arrow was given aren't left empty by moving it to another track.
    // (After the search above, which runs as it did without the heads.)
    // (Never bringing its head nearer another's than it was: several
    // arrows into one dot from below fan out at set angles, #1312.)
    let heads_touching = |d: &[Drawn]| {
        let heads: Vec<&Drawn> = d.iter().filter(|a| a.logo.is_none() && a.tri.len() == 3).collect();
        heads.iter().enumerate().map(|(n, a)| heads[n + 1..].iter()
            .filter(|b| samples(&tri_edges(&b.tri)).into_iter().any(|p| inside_tri(&a.tri, p) > -1.0)).count()).sum::<usize>()
    };
    // (Nor running out of the figure on the left, where it would be cut
    // off, or more than a leg's width past its right side.)
    let hi_x = dots.positions.iter().map(|&(x, _)| x as f64)
        .chain(drawn.iter().flat_map(|d| d.pieces.iter().flat_map(|&(p, q)| [p.0, q.0])))
        .fold(f64::NEG_INFINITY, f64::max);
    let inside = |d: &[Drawn]| d.iter().flat_map(|d| d.pieces.iter().flat_map(|&(p, q)| [p.0, q.0])).all(|x| x >= 10.0 && x <= hi_x + 45.0);
    // (Nor along a reference's bracket, #1544's review.)
    let brackets = dots.brackets.clone();
    let brackets_hit = |d: &[Drawn]| d.iter().filter(|a| a.logo.is_none() && on_bracket(&a.pieces, &a.tri, &brackets)).count();
    let on_cols = |f: &[Finding], dots: &DotLayer| f.iter().filter(|f| on_column(f, dots)).count();
    let mut keys: Vec<ArrowKey> = findings.iter().filter(|f| on_column(f, dots)).map(|f| drawn[f.mark].key).collect();
    keys.dedup();
    for key in keys {
        if !ctx.arrows.budget_search(key.1) {
            continue;
        }
        let now = dots.lanes.settings();
        let mut best: Option<(LaneSettings, Probe)> = None;
        // (Its head's leg as `plan_variable_arrow` lengthens it, on this
        // side of the dot or the far one, where `spread_legs` set it.)
        let mut cands = Vec::new();
        if now.leg_dx.contains_key(&(key, true)) {
            for far in [false, true] {
                let mut s = now.clone();
                s.leg_dx.remove(&(key, true));
                if far != s.far.contains(&key) {
                    if far { s.far.insert(key); } else { s.far.remove(&key); }
                }
                cands.push(s);
            }
        }
        cands.extend(dots.lanes.alternatives(key, &drawn, ys, true, false, &ctx.arrows));
        // (geoW1's follow-up, D59: also a track half a row off the head's
        // dot, for an arrow, or another place of its bundle, as a block,
        // `bundle_blocks`: the rows a dipping arrow was given aren't left
        // empty, and a head along a column can come in at a half-row
        // track's angle instead.)
        let key_ends = dots.lanes.ends.get(&key).copied();
        let half_row = |s: &LaneSettings| {
            let Some(((_, ty), (_, fy), _)) = key_ends else { return false };
            #[expect(clippy::disallowed_methods, reason = "collected into a sorted set")]
            let moved: BTreeSet<ArrowKey> = s.lane_y.iter().filter(|(k, y)| now.lane_y.get(k) != Some(y)).map(|(k, _)| *k).collect();
            match ctx.arrows.bundle_members(key.0) {
                Some(_) => moved.iter().all(|k| ctx.arrows.bundle_members(k.0).is_some_and(|(_, m)| m.contains(&key.0)) && k.1 == key.1),
                None => ty == fy && moved == BTreeSet::from([key]) && s.lane_y.get(&key).is_some_and(|&y| (y - ty).abs() == LANE_STEP),
            }
        };
        for s in cands {
            if s.lane_y.get(&key) != now.lane_y.get(&key) && !half_row(&s) || s.slot != now.slot || s.flipped != now.flipped || s.self_right != now.self_right
                || s.level_in != now.level_in {
                continue;
            }
            let Some(p) = eval(dots, &s) else { break };
            // (Fewer heads along columns, and nothing else worse: no other
            // violation, no new crossing of two arrows.)
            let c = p.2;
            if c.invariants < cost.invariants && c.visual <= cost.visual && c.soft <= cost.soft && c.crossings <= cost.crossings
                && on_cols(&p.1, dots) < on_cols(&findings, dots) && best.as_ref().is_none_or(|b| c < b.1.2)
                && heads_touching(&p.0) <= heads_touching(&drawn) && inside(&p.0) && brackets_hit(&p.0) <= brackets_hit(&drawn) {
                best = Some((s, p));
            }
        }
        dots.lanes.set(now);
        if let Some((s, p)) = best {
            if std::env::var_os("RV3_ARROW_TIMING").is_some() { eprintln!("RV3_ARROW_TIMING column {key:?}: {cost:?} -> {:?}", p.2); }
            dots.lanes.set(s);
            (drawn, findings, cost) = p;
        }
    }
    ctx.arrows.budget_charge(None);
    // (The given arrows' search keeps the full clearance: their heads
    // along legs are repaired as well as their gaps beside dots.)
    let drawn = repair_arrow_routes(visualization_data, resource_owners_layout, dots, registry, ctx, drawn, RouteRepair::Legs);
    repair_arrow_routes(visualization_data, resource_owners_layout, dots, registry, ctx, drawn, RouteRepair::Dots);
}

fn needs_route_repair(drawn: &[Drawn], dots: &DotLayer) -> bool {
    // A track may deliberately dip under its event row to fan out
    // arrows to the same column. A long track above it warrants a try.
    drawn.iter().any(|a| runs_past_ends(a, &dots.lanes.ends) || high_track_length(a, &dots.lanes.ends) > 0.0)
        || arrow_findings(drawn, dots).iter().any(|f| matches!(f.on, On::Dot(_)))
}

/// The length of a full track more than half a row above its event dots.
/// Crossing arcs can split that track into several straight pieces.
fn high_track_length(arrow: &Drawn, ends: &Ends) -> f64 {
    let Some(&((tx, ty), (fx, fy), _)) = ends.get(&arrow.key) else { return 0.0 };
    if ty != fy {
        return 0.0;
    }
    let above = (ty - LANE_STEP) as f64;
    let length = arrow.pieces.iter().copied().chain(arrow.arcs.iter().map(|arc| arc.chord))
        .filter(|(p, q)| p.1 == q.1 && p.1 < above)
        .map(|(p, q)| (p.0 - q.0).abs()).sum::<f64>();
    if length > (tx - fx).abs() as f64 / 2.0 { length } else { 0.0 }
}

/// A brief approach from the far side is sometimes needed to fan out
/// two heads. Extra coverage beyond that approach reads as a loop.
fn runs_past_ends(arrow: &Drawn, ends: &Ends) -> bool {
    let Some(&((tx, _), (fx, _), _)) = ends.get(&arrow.key) else { return false };
    if tx == fx {
        return false;
    }
    let (lo, hi) = ((tx.min(fx) - LEVEL_IN_DX) as f64, (tx.max(fx) + LEVEL_IN_DX) as f64);
    arrow.pieces.iter().any(|&(p, q)| p.0.min(q.0) < lo || p.0.max(q.0) > hi)
}

/// A displaced track crossing a branch can read as part of the branch.
/// Try putting the main track back at the height of its two event dots.
fn crosses_branches_off_row(arrow: &Drawn, dots: &DotLayer) -> bool {
    let Some(&((tx, ty), (fx, fy), _)) = dots.lanes.ends.get(&arrow.key) else { return false };
    if ty != fy || tx == fx {
        return false;
    }
    let row = ((fx as f64, fy as f64), (tx as f64, ty as f64));
    let crosses = |piece, leg| horizontal_crossing_x(piece, leg).is_some();
    let fork_on_row = dots.legs.iter().copied().any(|leg| crosses(row, leg));
    arrow.pieces.iter().copied().filter(|piece| piece.0.1 != ty as f64 && piece.0.1 == piece.1.1)
        .any(|piece| {
            if fork_on_row {
                dots.branch_stretches().any(|leg| crosses(piece, leg))
            } else {
                dots.legs.iter().copied().any(|leg| crosses(piece, leg))
            }
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum RouteRepair { Legs, Dots, Crossings, Heads, Gutter }

fn repair_arrow_routes(
    visualization_data: &VisualizationData,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
    mut drawn: Vec<Drawn>,
    repair: RouteRepair,
) -> Vec<Drawn> {
    let painted = repair != RouteRepair::Legs;
    let findings = arrow_findings(&drawn, dots);
    let mut keys = BTreeSet::new();
    if matches!(repair, RouteRepair::Legs | RouteRepair::Dots) {
        keys.extend(findings.iter().filter(|f| f.invariant == Invariant::ArrowAlongLeg).map(|f| drawn[f.mark].key));
    }
    if repair == RouteRepair::Dots {
        keys.extend(findings.iter().filter(|f| matches!(f.on, On::Dot(_))).map(|f| drawn[f.mark].key));
        keys.extend(drawn.iter().filter(|a| high_track_length(a, &dots.lanes.ends) > 0.0
            || runs_past_ends(a, &dots.lanes.ends)).map(|a| a.key));
    }
    if repair == RouteRepair::Crossings {
        keys.extend(drawn.iter().filter(|a| crosses_branches_off_row(a, dots)).map(|a| a.key));
    }
    if repair == RouteRepair::Heads {
        keys.extend(findings.iter().filter(|f| f.invariant == Invariant::HeadsOrLogosOverlap && drawn[f.mark].logo.is_none())
            .flat_map(|f| { let (i, j) = finding_marks(f); [drawn[i].key, drawn[j].key] }));
    }
    // Caller and function arrows can end in the gutter
    // (`arrow-in-gutter`).
    if repair == RouteRepair::Gutter {
        keys.extend(findings.iter().filter(|f| f.invariant == Invariant::ArrowInGutter).map(|f| drawn[f.mark].key));
    }
    if keys.is_empty() {
        return drawn;
    }
    let mut keys: Vec<_> = keys.into_iter().collect();
    if repair == RouteRepair::Crossings {
        // Overlapping tracks cannot both take the event row. Start with
        // the wider arrow, where the detour hides more of the crossing.
        keys.sort_by_key(|key| {
            let ((tx, _), (fx, _), _) = dots.lanes.ends[key];
            std::cmp::Reverse((tx - fx).abs())
        });
    }
    let dot_ys = dots.positions.iter().map(|&(_, y)| y);
    let ys = (dot_ys.clone().min().unwrap_or(0), dot_ys.chain(drawn.iter().flat_map(|d| d.pieces.iter())
        .flat_map(|&(p, q)| [p.1, q.1]).map(|y| y.round() as i64)).max().unwrap_or(0));
    let hi_x = dots.positions.iter().map(|&(x, _)| x as f64)
        .chain(drawn.iter().flat_map(|d| d.pieces.iter().flat_map(|&(p, q)| [p.0, q.0])))
        .fold(f64::NEG_INFINITY, f64::max);
    // A later head repair can adjust a bend or move its neighbor
    // while keeping the crossings already placed by the dot repair.
    let arc_crossings = |drawing: &[Drawn]| {
        drawing.iter().flat_map(|a| {
            a.arcs.iter().map(move |arc| (a.key, arc.center.0 as i64, arc.center.1 as i64))
        }).collect::<BTreeSet<_>>()
    };
    let crossings = if repair == RouteRepair::Heads { arc_crossings(&drawn) } else { BTreeSet::new() };
    let allowed = |d: &[Drawn], ends: &Ends, loops: &BTreeSet<ArrowKey>| {
        d.iter().flat_map(|d| d.pieces.iter().flat_map(|&(p, q)| [p.0, q.0])).all(|x| x >= 10.0 && x <= hi_x + 45.0)
            && (crossings.is_empty() || crossings.is_subset(&arc_crossings(d)))
            && d.iter().all(|a| !runs_past_ends(a, ends) || loops.contains(&a.key))
    };
    let obstructions = |d: &[Drawn], f: &[Finding], dots: &DotLayer| {
        let mut hits = route_hits(d, dots, f);
        if repair == RouteRepair::Gutter {
            hits.extend(d.iter().filter(|a| crosses_branches_off_row(a, dots))
                .map(|a| RouteHit::OffRowBranch(a.key)));
        }
        hits
    };
    // (A route is drawn only while its row has probes left.)
    let redraw = |dots: &mut DotLayer, settings: LaneSettings| {
        if ctx.arrows.budget_spent() {
            return None;
        }
        dots.lanes.set(settings);
        let (drawn, findings, cost) = probe(visualization_data, resource_owners_layout, dots, registry, ctx);
        let hits = obstructions(&drawn, &findings, dots);
        Some((drawn, hits, cost))
    };
    let mut hits = obstructions(&drawn, &findings, dots);
    let mut cost = arrow_cost(&drawn, dots, &findings);
    // One search proposes routes without track hops. Before accepting
    // any of its proposals, check the arcs the final drawing will paint.
    let painted_arc_hits = |dots: &mut DotLayer| {
        dots.lanes.probe_hops = true;
        let actual = probe_arrows(visualization_data, resource_owners_layout, dots, registry, ctx);
        dots.lanes.probe_hops = false;
        arc_head_route_hits(&actual).collect::<BTreeSet<_>>()
    };
    let mut actual_arc_hits = (!dots.lanes.probe_hops).then(|| painted_arc_hits(dots));
    let mut arcs_are_safe = |dots: &mut DotLayer| {
        let Some(before) = actual_arc_hits.as_mut() else { return true };
        let after = painted_arc_hits(dots);
        if !after.is_subset(before) {
            return false;
        }
        *before = after;
        true
    };
    for key in keys {
        if !ctx.arrows.budget_search(key.1) {
            continue;
        }
        let loops: BTreeSet<_> = drawn.iter().filter(|a| runs_past_ends(a, &dots.lanes.ends)).map(|a| a.key).collect();
        let obstructed = |hit: &RouteHit| {
            matches!(hit, RouteHit::Leg(k, _) | RouteHit::Column(k, _) | RouteHit::Gutter(k) if *k == key)
                || (repair == RouteRepair::Dots && matches!(hit, RouteHit::Dot(k, _) if *k == key))
                || (repair == RouteRepair::Heads
                    && matches!(hit, RouteHit::Arrow((a, false), (b, _), ArrowMarkHit::Head) if *a == key || *b == key))
        };
        let blocked = hits.iter().any(obstructed);
        let crossing = repair == RouteRepair::Crossings;
        if repair != RouteRepair::Dots && !crossing && !blocked {
            continue;
        }
        let now = dots.lanes.settings();
        let shape = |d: &[Drawn], ends: &Ends| d.iter().find(|a| a.key == key && a.logo.is_none())
            .map_or((false, 0.0), |a| (runs_past_ends(a, ends), high_track_length(a, ends)));
        let original_shape = shape(&drawn, &dots.lanes.ends);
        let improves_route = |d: &[Drawn], dots: &DotLayer| {
            if crossing {
                d.iter().any(|a| a.key == key && !crosses_branches_off_row(a, dots))
            } else {
                blocked || shape(d, &dots.lanes.ends) < original_shape
            }
        };
        let mut pairs = Vec::new();
        let mut routes = Vec::new();
        if crossing {
            routes.extend(dots.lanes.local_routes(key, &ctx.arrows).into_iter().map(|mut s| {
                s.on_row.insert(key);
                s
            }));
        } else if painted {
            routes.extend(dots.lanes.local_routes(key, &ctx.arrows));
            if let Some(row) = routes.first().filter(|_| matches!(repair, RouteRepair::Gutter | RouteRepair::Heads)) {
                routes.extend(dots.lanes.fan_into_dot(key, &drawn, row, ys, &ctx.arrows));
            }
            if let Some(&y) = now.lane_y.get(&key).filter(|_| blocked) {
                // A close pass can need only a pixel or two of extra
                // space. Keep the same bends and move the track first.
                for offset in [-1, 1, -2, 2, -3, 3] {
                    if (ys.0..=ys.1).contains(&(y + offset)) {
                        let mut s = now.clone();
                        s.set_lane(key, y + offset, &ctx.arrows);
                        routes.push(s);
                    }
                }
            }
            for s in dots.lanes.alternatives(key, &drawn, ys, false, false, &ctx.arrows).into_iter().filter(|s| !s.far.contains(&key)) {
                routes.push(s.clone());
                routes.extend(s.with_local_turns(key));
            }
            if blocked {
                routes.extend(now.with_local_turns(key));
            }
        }
        if blocked && !crossing {
            routes.extend(dots.lanes.alternatives(key, &drawn, ys, true, true, &ctx.arrows));
        }
        if !painted {
            routes.extend(now.with_local_turns(key));
        }
        let mut accepted = false;
        for s in routes {
            let Some((d, candidate, c)) = redraw(dots, s.clone()) else { break };
            if candidate.iter().any(obstructed) || !allowed(&d, &dots.lanes.ends, &loops)
                || !improves_route(&d, dots) {
                continue;
            }
            if candidate.is_subset(&hits) && c.no_worse(cost) && arcs_are_safe(dots) {
                if std::env::var_os("RV3_ARROW_TIMING").is_some() { eprintln!("RV3_ARROW_TIMING repair {repair:?} {key:?}: {cost:?} -> {c:?}"); }
                hits = candidate;
                cost = c;
                drawn = d;
                accepted = true;
                break;
            }
            let can_move = |other: &ArrowKey| {
                if now.on_row.contains(other) {
                    return false;
                }
                if crossing {
                    // A return dips off the row when its borrow traces
                    // the same span in reverse (#710). Keep that order.
                    let (target, source, _) = dots.lanes.ends[&key];
                    if dots.lanes.ends.get(other).is_some_and(|&(t, s, _)| t == source && s == target) {
                        return false;
                    }
                }
                true
            };
            if let Some(other) = single_route_blocker(&hits, &candidate, key).filter(can_move) {
                let arc_blocker = candidate.difference(&hits).any(|h| matches!(h, RouteHit::ArcHead(_, _, _)));
                pairs.push((s, d, other, arc_blocker));
            }
        }
        if accepted {
            continue;
        }
        // A borrow and its return can share both dots. Try moving the
        // blocking arrow too when it is the only mark in the way.
        let mut remaining = 400;
        'pair: for (s, d, other, arc_blocker) in pairs {
            dots.lanes.set(s);
            let mut alternatives = dots.lanes.repair_alternatives(other, &d, ys, true, true, &ctx.arrows);
            if arc_blocker || repair == RouteRepair::Gutter {
                // The half-row tracks can already be occupied. The
                // blocker may need an intermediate track to avoid
                // hopping through the other arrow's new head.
                alternatives.extend(dots.lanes.alternatives(other, &d, ys, false, true, &ctx.arrows));
            }
            for s in alternatives {
                if remaining == 0 {
                    break 'pair;
                }
                remaining -= 1;
                let Some((d, candidate, c)) = redraw(dots, s) else { break 'pair };
                if !candidate.iter().any(obstructed) && candidate.is_subset(&hits) && c.no_worse(cost)
                    && allowed(&d, &dots.lanes.ends, &loops) && improves_route(&d, dots) && arcs_are_safe(dots) {
                    if std::env::var_os("RV3_ARROW_TIMING").is_some() { eprintln!("RV3_ARROW_TIMING repair {repair:?} {key:?} with {other:?}: {cost:?} -> {c:?}"); }
                    hits = candidate;
                    cost = c;
                    drawn = d;
                    accepted = true;
                    break 'pair;
                }
            }
        }
        if !accepted {
            dots.lanes.set(now);
        }
    }
    ctx.arrows.budget_charge(None);
    drawn
}

/// A drawn mark: an arrow's key, and whether it is its call's logo.
type ArrowMark = (ArrowKey, bool);

/// How a mark lies on another (`arrows-overlap`, a head or a logo on it,
/// `heads-or-logos-overlap`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ArrowMarkHit { SharedShaft, Head, Logo }

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum RouteHit {
    Arrow(ArrowMark, ArrowMark, ArrowMarkHit),
    ArcHead(ArrowKey, ArrowKey, (i64, i64)),
    EndToEnd(ArrowKey, ArrowKey),
    Crossing(ArrowKey, ArrowKey, usize),
    Gutter(ArrowKey),
    OffRowBranch(ArrowKey),
    Dot(ArrowKey, usize),
    StopBar(ArrowKey, usize),
    Leg(ArrowKey, usize),
    Column(ArrowKey, usize),
    ColumnShaft(ArrowKey, usize),
    Bracket(ArrowKey, usize),
}

fn single_route_blocker(before: &BTreeSet<RouteHit>, after: &BTreeSet<RouteHit>, key: ArrowKey) -> Option<ArrowKey> {
    let mut partners = after.difference(before).map(|hit| {
        let (a, b) = match *hit {
            RouteHit::Arrow((a, _), (b, _), _) | RouteHit::ArcHead(a, b, _)
            | RouteHit::Crossing(a, b, _) | RouteHit::EndToEnd(a, b) => (a, b),
            _ => return None,
        };
        if a == key { Some(b) } else if b == key { Some(a) } else { None }
    });
    let other = partners.next()??;
    (other != key && partners.all(|p| p == Some(other))).then_some(other)
}

fn arc_head_route_hits(drawn: &[Drawn]) -> impl Iterator<Item = RouteHit> + '_ {
    head_arc_hits(drawn).map(move |(i, j, arc)| {
        RouteHit::ArcHead(drawn[i].key, drawn[j].key, (arc.center.0 as i64, arc.center.1 as i64))
    })
}

/// Each obstruction keeps the identities of the marks that meet. Clearing
/// one of them cannot pay for introducing another, even of the same kind:
/// the arrow invariants' violations (`findings`, of this drawing), heads
/// on hop arcs, crowded stop bars, shafts along columns, crossings and
/// brackets.
fn route_hits(drawn: &[Drawn], dots: &DotLayer, findings: &[Finding]) -> BTreeSet<RouteHit> {
    let mark = |i: usize| (drawn[i].key, drawn[i].logo.is_some());
    let mut hits = BTreeSet::new();
    let legs = dots.legs.len();
    for f in findings {
        let key = drawn[f.mark].key;
        hits.insert(match (f.invariant, f.on) {
            (Invariant::ArrowsOverlap, On::Mark(j)) => RouteHit::Arrow(mark(f.mark), mark(j), ArrowMarkHit::SharedShaft),
            (Invariant::HeadsOrLogosOverlap | Invariant::MarksOnOneSpot, On::Mark(j)) =>
                RouteHit::Arrow(mark(f.mark), mark(j), if drawn[f.mark].logo.is_some() { ArrowMarkHit::Logo } else { ArrowMarkHit::Head }),
            (Invariant::ArrowsEndToEnd, On::Mark(j)) => RouteHit::EndToEnd(key, drawn[j].key),
            (_, On::Dot(m)) => RouteHit::Dot(key, m),
            (_, On::Stop(m)) => RouteHit::StopBar(key, m),
            (_, On::Seg(m)) if m < legs => RouteHit::Leg(key, m),
            (_, On::Seg(m)) => RouteHit::Column(key, m - legs),
            (_, On::Gutter) => RouteHit::Gutter(key),
            (_, On::Mark(j)) => RouteHit::Arrow(mark(f.mark), mark(j), ArrowMarkHit::Head),
        });
    }
    hits.extend(arc_head_route_hits(drawn));
    hits.extend(crowded_bars(drawn, dots).into_iter().map(|(i, m)| RouteHit::StopBar(drawn[i].key, m)));
    hits.extend(shafts_on_cols(drawn, &dots.cols).into_iter().map(|(i, m)| RouteHit::ColumnShaft(drawn[i].key, m)));
    for (i, a) in drawn.iter().enumerate().filter(|(_, a)| a.logo.is_none()) {
        for b in drawn[i + 1..].iter().filter(|b| b.logo.is_none()) {
            let (lo, hi) = (a.key.min(b.key), a.key.max(b.key));
            hits.extend((0..shaft_crossings(a, b)).map(|n| RouteHit::Crossing(lo, hi, n)));
        }
        hits.extend(dots.brackets.iter().enumerate()
            .filter(|&(_, b)| on_bracket(&a.pieces, &a.tri, std::slice::from_ref(b)))
            .map(|(m, _)| RouteHit::Bracket(a.key, m)));
    }
    hits
}

/// A column's faint dotted segment while it is mutably lent out
/// (RevokedPrivilege, #722): it can't be used, but it's still there,
/// and the events of the lend (another `&mut` taken through it, a
/// sub-borrow ending, the borrow's end) sit on it. One thin line of
/// round dots (`.lent`) under a transparent strip as wide as a hollow
/// column, which takes the hover: the dots' gaps alone would be hard
/// to hit. Hovering it underlines the rows from the segment's first up
/// to the one it ends on, as a solid line's does (`data-underline-y`
/// names rows; helpers.js).
fn lent_line_string(data: &VerticalLineData) -> String {
    let w = BRANCH_HALF_W;
    format!(
        "<g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv} data-underline-y=\"{y1} {last}\">\n            <line data-hash=\"{hash}\" class=\"lent\" x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\"/>\n            <polygon data-hash=\"{hash}\" points=\"{l1},{y1} {r1},{y1} {r2},{y2} {l2},{y2}\" style=\"fill:transparent; stroke:none; pointer-events:fill;\"/>\n        </g>\n",
        title = data.title, hash = data.hash, rv = data.rv,
        x1 = data.x1, y1 = data.y1, x2 = data.x2, y2 = data.y2, last = (data.y2 - 3).max(data.y1),
        l1 = data.x1 - w, r1 = data.x1 + w, l2 = data.x2 - w, r2 = data.x2 + w,
    )
}

fn compute_hollow_line_data(v_data: VerticalLineData, w: f64, ends: layout::HollowEnds) -> HollowLineData{
    // Direction vector components
    let x1 = v_data.x1 as f64;
    let x2 = v_data.x2 as f64;
    let y1 = v_data.y1 as f64;
    let y2 = v_data.y2 as f64;
    let dx = x1 - x2;
    let dy = y1 - y2;

    // Length of the direction vector. Zero-length inputs (a state
    // segment whose top and bottom landed on the same line) would
    // produce NaN coordinates downstream when we divide by it; the
    // rendering filters such segments out today, but a defensive
    // fallback to a vertical orientation keeps the output finite
    // for any future caller that hasn't done that filtering.
    let d_length = (dx.powi(2) + dy.powi(2)).sqrt();
    let (ux, uy) = if d_length < 1e-9 {
        (0.0_f64, 1.0_f64)
    } else {
        (dx / d_length, dy / d_length)
    };

    let p_x = -uy * (-w / 2.0);
    let p_y =  ux * (-w / 2.0);

    // create new x and y coordinates
    let x1 = x1 + p_x;
    let x2 = x2 + p_x;
    let y1 = y1 + p_y;
    let y2 = y2 + p_y;
    
    // Perpendicular vector components, normalized and scaled by the width
    let px = -uy * w;
    let py =  ux * w;

    // Compute the remaining points
    let x3 = x1 + px;
    let y3 = y1 + py;
    let x4 = x2 + px;
    let y4 = y2 + py;

    let mut paint = HollowPaint {x1,y1,x2,y2,x3:x4,y3:y4,x4:x3,y4:y3};
    if let Some((dx,dy))=ends.start {
        paint.x1=v_data.x1+dx;
        paint.y1=v_data.y1 as f64+dy;
        paint.x4=v_data.x1-dx;
        paint.y4=v_data.y1 as f64-dy;
    }
    if let Some((dx,dy))=ends.end {
        paint.x2=v_data.x2+dx;
        paint.y2=v_data.y2 as f64+dy;
        paint.x3=v_data.x2-dx;
        paint.y3=v_data.y2 as f64-dy;
    }
    HollowLineData {
        paint,
        line_class: v_data.line_class,
        hash: v_data.hash,
        x1: x1, x2: x2, x3: x4, x4: x3,
        y1: y1, y2: y2, y3: y4, y4: y3,
        title: v_data.title,
        opacity: v_data.opacity,
        dasharray: v_data.dasharray,
        rv: v_data.rv,
    }
}

// generate a Owner Line string from the RAP and its State
fn create_owner_line_string(
    rap: &ResourceAccessPoint,
    state: &State,
    data: &mut VerticalLineData,
    registry: &Handlebars,
    ends: layout::HollowEnds,
) -> String {
    // TODO: prevent creating line when function dot already exists
    let style = determine_owner_line_styles(rap, state);

    // Gray-state segments are conditional-branch portions where
    // *this* branch isn't actively doing anything on the line. Dash
    // them so readers can scan vertically and see at-a-glance which
    // arm is producing the events at each row. Faded opacity alone
    // wasn't visually distinct enough — both arms read as solid
    // columns to first glance.
    // Gray-state segments: render at full opacity so they read as
    // the same line as the active solid segments, just textured
    // differently. Pre-fix the dashed legs sat at 0.5 opacity which
    // made the dashed-then-solid transitions look like two
    // independent lines instead of one continuous timeline. The
    // dash pattern is the only inactive cue now.
    match state {
        State::FullPrivilege { s: LineState::Gray | LineState::Uninit } | State::PartialPrivilege { s: LineState::Gray } => {
            data.dasharray = "4 4".to_owned();
        }
        _ => {}
    }
    match style {
        OwnerLine::Solid => {
            data.line_class = String::from("solid");
            // (The historical "binding can be reassigned" suffix
            // mixed a binding property into a state message; the
            // state text alone is enough.)
            registry.render("vertical_line_template", &data).unwrap()
        },
        OwnerLine::Hollow => {
            let hollow_line_data = data.clone();
            let new_hollow_line_data = compute_hollow_line_data(hollow_line_data, 3.5, ends);
            registry.render("new_hollow_line_template", &new_hollow_line_data).unwrap()
        },
        OwnerLine::Dotted => lent_line_string(data),
        OwnerLine::Empty => String::new(),
    }
}

// generate Reference Line(s) string from the RAP and its State
fn create_reference_line_string(
    rap: &ResourceAccessPoint,
    state: &State,
    data: &mut VerticalLineData,
    registry: &Handlebars,
    ends: layout::HollowEnds,
) -> String {
    // Gray-state segments: render at full opacity so they read as
    // the same line as the active solid segments, just textured
    // differently. Pre-fix the dashed legs sat at 0.5 opacity which
    // made the dashed-then-solid transitions look like two
    // independent lines instead of one continuous timeline. The
    // dash pattern is the only inactive cue now.
    match state {
        State::FullPrivilege { s: LineState::Gray | LineState::Uninit } | State::PartialPrivilege { s: LineState::Gray } => {
            data.dasharray = "4 4".to_owned();
        }
        _ => {}
    }
    match (state, rap.is_mut()) {
        (State::FullPrivilege{..}, true) => {
            data.line_class = String::from("solid");
            registry.render("vertical_line_template", &data).unwrap()
        },
        (State::FullPrivilege{..}, false) => {
            let hollow_line_data = data.clone();
            registry.render("new_hollow_line_template", &compute_hollow_line_data(hollow_line_data, 3.5, ends)).unwrap()
        },
        (State::PartialPrivilege{ .. }, _muta) => {
            data.line_class = String::from("solid");
            let hollow_line_data = data.clone();
            registry.render("new_hollow_line_template", &compute_hollow_line_data(hollow_line_data, 3.5, ends)).unwrap()
        },
        // Mutably reborrowed (`let r2 = &mut *r;`) or, for a `&T`
        // binding, itself borrowed `&mut` (#722).
        (State::RevokedPrivilege, _) => lent_line_string(data),
        _ => "".to_owned(),
    }
}

/// Whether anything was drawn (an out-of-scope or moved-out stretch
/// draws nothing).
fn append_line(
    state: &State,
    data: & mut VerticalLineData,
    rap: &ResourceAccessPoint,
    timeline_data: &TimelineColumnData,
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    registry: &Handlebars,
    ends: layout::HollowEnds,
    drawing: &rv_attrs::Drawing,
) -> bool {
    data.title = super::statement::serialize_plain(&data.title);
    data.rv.push_str(&drawing.slot(data.of.clone()));
    // Close the bends of a solid jump on the main column.
    if data.round_cap { data.rv.push_str(" stroke-linecap=\"round\""); }
    let line = match rap {
        ResourceAccessPoint::Function(_) => return false, // Don't do anything
        ResourceAccessPoint::Owner(_) | ResourceAccessPoint::Struct(_) => create_owner_line_string(rap, state, data, registry, ends),
        ResourceAccessPoint::StaticRef(_) | ResourceAccessPoint::MutRef(_) => create_reference_line_string(rap, state, data, registry, ends),
    };
    match rap {
        ResourceAccessPoint::Function(_) => {},
        ResourceAccessPoint::Owner(_) | ResourceAccessPoint::Struct(_) => {
            if timeline_data.is_struct_group { //TODO: not sure if this is correct
                if !output.contains_key(&(timeline_data.owner.to_owned() as i64)) {
                    output.insert(timeline_data.owner.to_owned() as i64, (TimelinePanelData{ labels: String::new(), dots: String::new(), timelines: String::new(), 
                        ref_line: String::new(), arrows: String::new() }, TimelinePanelData{ labels: String::new(), dots: String::new(), 
                            timelines: String::new(), ref_line: String::new(), arrows: String::new() })); 
                }
                if timeline_data.is_member {
                    output.get_mut(&(timeline_data.owner.to_owned() as i64)).unwrap().1.timelines.push_str(&line);
                } else {
                    output.get_mut(&(timeline_data.owner.to_owned() as i64)).unwrap().0.timelines.push_str(&line);
                }
            }
            else {
                output.get_mut(&-1).unwrap().0.timelines.push_str(&line);
            }
        },
        ResourceAccessPoint::StaticRef(_) | ResourceAccessPoint::MutRef(_) => {
            // Ref RAPs that participate in a struct group (member_of
            // is set) get routed under the parent's output entry,
            // same as Struct members above. Otherwise the struct
            // bounding box doesn't pick them up and the ref-line /
            // timeline lands outside the box.
            if timeline_data.is_struct_group && timeline_data.is_member {
                let owner = timeline_data.owner.to_owned() as i64;
                if !output.contains_key(&owner) {
                    output.insert(owner, (
                        TimelinePanelData{ labels: String::new(), dots: String::new(), timelines: String::new(), ref_line: String::new(), arrows: String::new() },
                        TimelinePanelData{ labels: String::new(), dots: String::new(), timelines: String::new(), ref_line: String::new(), arrows: String::new() },
                    ));
                }
                output.get_mut(&owner).unwrap().1.timelines.push_str(&line);
            } else {
                output.get_mut(&-1).unwrap().0.timelines.push_str(&line);
            }
        },
    }
    !line.is_empty()
}

// ── Branch column rendering ────────────────────────────────────────
//
// A branch event renders as one strip per recorded arm. Each arm's
// strip is a sequence of segments:
//
//   leading converge:  (parent split-dot) → (top of branch column)
//   body:              one per `branch.states` segment
//   trailing converge: (bottom of branch column) → (parent merge-dot)
//
// Every segment carries the State that drives its rendering. The
// per-segment style decision goes through `determine_owner_line_styles`
// — the same classifier the regular column uses — so the branch
// strip honors mut-vs-immut and PartialPrivilege identically to a
// non-branch column. Gray states (the convention for "this row
// belongs to a different arm") get a dashed stroke regardless of
// solid/hollow.
//
// Structural invariants:
//
//   * The leading converge is dropped when the parent's pre-branch
//     state classifies as Empty (variable not alive entering the
//     branch). Synthesized to FullPrivilege::Full for let-as-rhs,
//     where the parent state is OOS but the branch is about to
//     bring the variable into scope.
//   * The trailing converge is dropped when the branch's last
//     state classifies as Empty. A Move terminates the column at
//     the move event; nothing diagonal trails toward the merge.
//   * Body segments with Empty classification (OOS / Moved) drop
//     out, so a Move mid-body ends the visible column right there.
//   * Segments are grouped into centerline-contiguous runs before
//     rendering. A run is a maximal subsequence whose adjacent
//     segments meet at the same centerline point. When a parent
//     branch's body span is taken over by a nested Branch event
//     (leading ends at line N, trailing starts many rows later,
//     no body in between), each becomes its own run with its own
//     hover polygons — the gap stays empty rather than getting
//     bridged.

impl ColumnIndex for VisualizationData {
    fn places(&self, body: rustc_hir::def_id::DefId, rap: &ResourceAccessPoint) -> Vec<crate::facts::PlaceId> {
        single::registered_places(self, body, rap)
    }
    fn column_for_place(&self, body: rustc_hir::def_id::DefId, place: &crate::facts::PlaceId) -> Option<&ResourceAccessPoint> {
        self.timelines.values().map(|t| &t.resource_access_point).find(|r|
            self.fn_source_lines.get(r.hash()).is_some_and(|start| start.body == body)
                && self.places(body, r).contains(place))
    }

    fn unique_temp_root(&self, body: rustc_hir::def_id::DefId, local: rustc_middle::mir::Local) -> Option<&ResourceAccessPoint> {
        let mut roots = self.timelines.values().map(|t| &t.resource_access_point).filter(|r| {
            r.is_temporary() && r.owner_local() == Some(local)
                && self.fn_source_lines.get(r.hash()).is_some_and(|f| f.body == body)
        });
        let root = roots.next()?;
        roots.next().is_none().then_some(root)
    }
}

/// Whether the conditional `history[i]` (over several lines) has a
/// The y of the dot for the given arrow `id` on `hash`'s column, or the
/// line's row when no end-y override was recorded.
fn column_event_y(hash: &u64, id: usize, line: usize, arrows: &ArrowPass) -> i64 {
    arrows.end_ys.get(&(id, *hash)).copied().unwrap_or_else(|| get_y_axis_pos(line))
}

#[allow(clippy::too_many_arguments)]
fn append_reference_bracket(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    registry: &Handlebars,
    brackets: &mut Vec<Piece>,
    vd: &VisualizationData,
    rap: &ResourceAccessPoint,
    column: &TimelineColumnData,
    (start, end): (usize, usize),
    (y1, y2): (i64, i64),
    state: &State,
    token: Option<String>,
    lender_title: Option<&str>,
    mut identity: Identity,
    ctx: &RenderCtx,
) {
    let column_ids = &ctx.column_ids;
    let mutable = rap.is_mutref();
    let styled = styled_name_html(rap.name());
    let title = if mutable || matches!(state, State::FullPrivilege { .. }) {
        hover_messages::ref_line_holds_reference(&styled, mutable)
    } else {
        hover_messages::ref_line_holds_immutable_reference(&styled)
    };
    let title = lender_title.map_or_else(|| title.clone(), |lender| format!("{title}. {lender}"));
    let title = match unreachable_binding(vd, rap) {
        Some(checked) => unreachable_title(checked, &title),
        None => title,
    };
    if let Some(token) = token {
        identity.claims(&[super::statement::Seg {
            text: title.clone(), tokens: vec![token], qualifier: String::new(),
        }]);
    }
    let (svg, ends) = layout::reference_bracket(registry, BracketInput {
        hash: *rap.hash(), name: &column.name, mutable, rows: (start, end), x: column.x_val, ys: (y1, y2), state, title, identity: &identity, column_ids, drawing: &ctx.drawing,
    });
    brackets.extend(ends);
    output.get_mut(&-1).unwrap().0.ref_line.push_str(&svg);
}

fn render_struct_box(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    structs_info: &StructsInfo,
    fn_start_lines: &HashMap<u64, usize>,
    raised_headers: &HashSet<u64>,
    registry: &Handlebars,
) {
    // Default y matches the legacy "all labels at the top of the
    // SVG" layout (label_y=70, box=50..80). Per-fn struct boxes
    // override below to track their fn's label row.
    const DEFAULT_BOX_Y: i64 = FIRST_ROW_Y - 40;
    for (owner, owner_x, last_x, owner_half, last_half) in structs_info.structs.iter() {
        if owner_x==last_x && crate::body_columns::event_fields(){continue}
        let owner_hash = *owner as u64;
        let y = match fn_start_lines.get(&owner_hash) {
            // Labels sit on the row directly above the fn signature
            // (see render_labels_string). Box centers on that label
            // row: 20px above (matches the legacy 70 - 20 = 50 offset)
            // and 30px tall.
            Some(&line) => get_y_axis_pos(line) - LINE_SPACE * header_rows_up(raised_headers, owner_hash) - 20,
            None => DEFAULT_BOX_Y,
        };
        // Fixed padding around the end columns, or the end labels'
        // extent plus BOX_PAD if that is wider (#477). Labels between
        // the two ends lie between the end columns, so they fit.
        let left = cmp::min(owner_x - 20, owner_x - owner_half - BOX_PAD);
        let right = cmp::max(last_x + 40, last_x + last_half + BOX_PAD);
        let box_data = BoxData {
            name: owner_hash,
            hash: 0,
            x: left,
            y,
            w: right - left,
            h: 30,
            title: String::new(),
        };
        ensure_owner_entry(output,*owner).1.arrows.push_str(&registry.render("box_template", &box_data).unwrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    /// The obstructions a repair weighs in a drawing (`route_hits`).
    fn hits(drawn: &[Drawn], dots: &DotLayer) -> BTreeSet<RouteHit> {
        route_hits(drawn, dots, &arrow_findings(drawn, dots))
    }

    /// The arrow invariants' violations: (invariant, mark, what it's on).
    fn found(drawn: &[Drawn], dots: &DotLayer) -> Vec<(Invariant, usize, On)> {
        arrow_findings(drawn, dots).into_iter().map(|f| (f.invariant, f.mark, f.on)).collect()
    }

    #[test]
    fn clearing_a_leg_cannot_trade_one_covered_mark_for_another() {
        let key = (1, 1);
        let before = Drawn { key, pieces: vec![((0.0, 0.0), (40.0, 0.0))], ..Default::default() };
        let after = Drawn { key, pieces: vec![((0.0, 20.0), (40.0, 20.0))], ..Default::default() };
        let dots = DotLayer {
            positions: BTreeSet::from([(20, 0), (20, 20)]),
            legs: vec![((5.0, 0.0), (35.0, 0.0))],
            ..Default::default()
        };
        let before = hits(&[before], &dots);
        let after = hits(&[after], &dots);
        assert!(before.contains(&RouteHit::Leg(key, 0)));
        assert!(!after.contains(&RouteHit::Leg(key, 0)));
        assert!(!after.is_subset(&before));
    }

    #[test]
    fn fallback_checks_heads_against_dots_and_stop_bars() {
        let key = (1, 1);
        let arrow = Drawn {
            key, pieces: vec![((0.0, 20.0), (30.0, 20.0))],
            tri: vec![(30.0, 14.0), (43.0, 20.0), (30.0, 26.0)],
            ..Default::default()
        };
        let dots = DotLayer {
            positions: BTreeSet::from([(39, 20)]), bars: vec![(40.0, 22.0)],
            ..Default::default()
        };
        let hits = hits(&[arrow], &dots);
        assert!(hits.contains(&RouteHit::Dot(key, 0)));
        assert!(hits.contains(&RouteHit::StopBar(key, 0)));
    }


    #[test]
    fn routing_counts_the_dots_stroke() {
        let arrow = Drawn {
            pieces: vec![((10.0, 20.25), (50.0, 20.25))],
            ..Default::default()
        };
        let dots = DotLayer { positions: BTreeSet::from([(30, 29)]), ..Default::default() };
        assert_eq!(found(&[arrow], &dots), vec![(Invariant::ArrowNearDot, 0, On::Dot(0))]);
    }

    #[test]
    fn routing_counts_the_painted_corner_of_a_bend() {
        let arrow = Drawn {
            pieces: vec![((15.0, 20.0), (40.0, 20.0)), ((40.0, 20.0), (40.0, 40.0))],
            ..Default::default()
        };
        // Both centerlines are sqrt(85) away. The miter at (42.5, 17.5)
        // passes within sqrt(32.5) of the dot, leaving less than 1 px.
        let dots = DotLayer { positions: BTreeSet::from([(46, 13)]), ..Default::default() };
        assert_eq!(found(&[arrow], &dots), vec![(Invariant::ArrowNearDot, 0, On::Dot(0))]);
    }

    #[test]
    fn a_head_corner_can_crowd_a_dot_over_twenty_pixels_from_the_tip() {
        let arrow = Drawn {
            tri: vec![(30.4, 14.5), (43.15, 20.5), (30.4, 26.5)],
            ..Default::default()
        };
        let dots = DotLayer { positions: BTreeSet::from([(25, 12)]), ..Default::default() };
        assert_eq!(found(&[arrow], &dots), vec![(Invariant::ArrowNearDot, 0, On::Dot(0))]);
    }

    #[test]
    fn high_tracks_need_repair_even_without_dot_hits() {
        let key = (1, 1);
        let mut dots = DotLayer::default();
        dots.lanes.ends.insert(key, ((100, 80), (0, 80), 80));
        let mut arrow = Drawn { key, pieces: vec![((24.0, 40.0), (76.0, 40.0))], ..Default::default() };
        assert!(needs_route_repair(std::slice::from_ref(&arrow), &dots));

        dots.positions.insert((50, 40));
        let (_, pieces, arcs, _) = track_hops(&[(0.0, 80.0), (24.0, 40.0), (76.0, 40.0), (100.0, 80.0)], &dots.positions, &BTreeSet::new()).unwrap();
        arrow.pieces = pieces;
        arrow.arcs = arcs;
        let drawing = [arrow];
        assert!(!found(&drawing, &dots).iter().any(|(_, _, on)| matches!(on, On::Dot(_))));
        assert_eq!(high_track_length(&drawing[0], &dots.lanes.ends), 52.0);
        assert!(needs_route_repair(&drawing, &dots));
    }

    #[test]
    fn a_repair_cannot_put_a_crossing_arc_through_another_head() {
        let dots = DotLayer::default();
        let head = Drawn {
            key: (1, 1), tip: "head".into(),
            tri: vec![(55.0, 37.0), (43.0, 40.0), (55.0, 43.0)],
            ..Default::default()
        };
        let route = [(15.0, 52.0), (25.0, 50.0), (75.0, 50.0)];
        let (_, pieces, arcs, _) = track_hops(&route, &BTreeSet::from([(50, 50)]), &BTreeSet::new()).unwrap();
        let shaft = Drawn { key: (2, 2), tip: "hop".into(), pieces, ..Default::default() };
        let before = hits(&[head.clone(), shaft.clone()], &dots);
        let after = hits(&[head, Drawn { arcs, ..shaft }], &dots);
        assert!(!after.is_subset(&before));
        assert_eq!(single_route_blocker(&before, &after, (2, 2)), Some((1, 1)));
    }

    #[test]
    fn a_repair_cannot_trade_a_column_head_overlap_for_a_shaft_overlap() {
        let key = (1, 1);
        let dots = DotLayer { cols: vec![((40.0, 8.0), (40.0, 58.0))], ..Default::default() };
        let head_overlap = Drawn {
            key,
            tri: vec![(34.0, 25.0), (46.0, 25.0), (40.0, 38.0)],
            ..Default::default()
        };
        let shaft_overlap = Drawn {
            key,
            pieces: vec![((40.0, 15.0), (40.0, 35.0)), ((40.0, 35.0), (60.0, 35.0))],
            tri: vec![(60.0, 29.0), (60.0, 41.0), (73.0, 35.0)],
            ..Default::default()
        };
        let before = hits(&[head_overlap], &dots);
        let after = hits(&[shaft_overlap], &dots);
        assert_eq!(before, BTreeSet::from([RouteHit::Column(key, 0)]));
        assert!(!after.is_subset(&before), "the candidate introduces a shaft overlap");
    }

    #[test]
    fn both_arrows_in_a_pair_can_take_a_local_bend() {
        let mut lanes = ArrowLanes::default();
        let (a, b) = ((1, 1), (2, 1));
        lanes.ends.insert(a, ((200, 80), (20, 80), 80));
        lanes.ends.insert(b, ((20, 80), (200, 80), 80));
        let arrows = ArrowPass::default();
        let first = lanes.repair_alternatives(a, &[], (20, 120), false, true, &arrows).into_iter()
            .find(|s| s.leg_turn.get(&a) == Some(&12)).unwrap();
        lanes.set(first);
        for far in [false, true] {
            assert!(lanes.repair_alternatives(b, &[], (20, 120), far, true, &arrows).iter()
                .any(|s| s.leg_turn.get(&a) == Some(&12) && s.leg_turn.get(&b) == Some(&-12)));
        }
    }

    #[test]
    fn fallback_checks_for_a_crossing_with_the_other_arrow() {
        let a = Drawn { key: (1, 1), pieces: vec![((0.0, 15.0), (40.0, 15.0))], ..Default::default() };
        let b = Drawn { key: (2, 2), pieces: vec![((20.0, 0.0), (20.0, 30.0))], ..Default::default() };
        assert!(hits(&[a, b], &DotLayer::default()).contains(&RouteHit::Crossing((1, 1), (2, 2), 0)));
    }

    /// #1468: a level return on the track half a row below its dots, and
    /// a binding arrow rising across that track at under 5 degrees: their
    /// strokes lie on each other for 47 px, a mark `untangle` redraws.
    /// Crossing it at 30 degrees, they touch for 10 px: no mark.
    #[test]
    fn shafts_on_each_other_at_a_shallow_angle_are_marks() {
        let arrow = |tip: &str, pts: &[(f64, f64)]| Drawn {
            tip: tip.into(),
            pieces: pts.windows(2).map(|w| (w[0], w[1])).collect(),
            ..Default::default()
        };
        let overlaps = |d: &[Drawn]| found(d, &DotLayer::default()).into_iter()
            .filter(|(i, _, _)| *i == Invariant::ArrowsOverlap).map(|(_, a, on)| (a, on)).collect::<Vec<_>>();
        let ret = arrow("pair>a", &[(305.8, 218.15), (290.0, 230.0), (90.0, 230.0), (84.4, 225.8)]);
        let slant = arrow("a>x", &[(100.23, 244.56), (432.06, 216.52)]);
        let steep = arrow("a>x", &[(150.0, 260.0), (300.0, 173.4)]);
        let shared = arrow_cost::shared_stretch(ret.pieces[1], slant.pieces[0]);
        assert!((shared - 47.0).abs() < 1.0, "{shared}");
        assert_eq!(overlaps(&[ret.clone(), slant]), vec![(0, On::Mark(1))]);
        assert!(overlaps(&[ret.clone(), steep]).is_empty());
        // On one track, the common stretch.
        let along = arrow("b>c", &[(150.0, 230.0), (400.0, 230.0)]);
        assert_eq!(arrow_cost::shared_stretch(ret.pieces[1], along.pieces[0]), 140.0);
    }

    /// D59: two drawings merged row by row take each row's arrows from
    /// the drawing that draws that row better, and nothing else of it.
    #[test]
    fn rows_are_merged_by_their_own_keys() {
        let (a, b) = ((1, 3), (2, 4));
        let mut x = ArrowLanes::default().settings();
        let mut y = x.clone();
        x.lane_y.insert(a, 10);
        x.lane_y.insert(b, 20);
        y.lane_y.insert(a, 30);
        y.lane_y.insert(b, 40);
        y.far.insert(b);
        y.leg_dx.insert((a, true), 5);
        let merged = with_rows_of(&x, &y, &BTreeSet::from([4]));
        assert_eq!(merged.lane_y.get(&a), Some(&10));
        assert_eq!(merged.lane_y.get(&b), Some(&40));
        assert!(merged.far.contains(&b) && merged.leg_dx.is_empty());
    }

    #[test]
    fn level_in_bends() {
        // Head at (340, 1115), tail right of it at (960, 1115), track a
        // row below: from past the dot, level, then 14 degrees off level.
        assert_eq!(level_in_bend(Some(0), -1, (340, 1115), (960, 1115), 1145, 20), Some([(314, 1115), (314, 1145)]));
        assert_eq!(level_in_bend(Some(14), -1, (340, 1115), (960, 1115), 1145, 20), Some([(315, 1121), (314, 1145)]));
        // On the tail's side; not asked for; out of the figure.
        assert_eq!(level_in_bend(Some(0), 1, (340, 1115), (960, 1115), 1145, 20), Some([(366, 1115), (386, 1145)]));
        assert_eq!(level_in_bend(None, 1, (340, 1115), (960, 1115), 1145, 20), None);
        assert_eq!(level_in_bend(Some(0), -1, (30, 1115), (960, 1115), 1145, 20), None);
    }
}
