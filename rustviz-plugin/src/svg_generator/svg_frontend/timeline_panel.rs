extern crate handlebars;
use crate::row_space::{SvgRow, SvgRows};
use crate::facts::call_wording::ReferenceArgument;
use crate::svg_generator::data::{FIRST_ROW_Y, GivenArrow, ResourceAccessPoint, ResourceTy, State, StructsInfo, Visualizable, VisualizationData, LINE_SPACE};
use crate::facts::graph_lines::lines::Falls;
use crate::svg_generator::hover_messages::{self, styled_name_html};
use crate::svg_generator::svg_frontend::rv_attrs::{self, Identity, Rv, Stands};
use super::RenderCtx;
use super::layout::{
    self, Piece, BRANCH_WEIGHT, 
};
pub(crate) use super::layout::get_y_axis_pos;
use super::titles::{
    self, ApproxDot, ColumnIndex, DotNote, unreachable_title, with_approx_notes,
};
use super::arrow_cost::{
    off_piece, 
    Arc as Hop, 
};
use handlebars::Handlebars;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use serde::Serialize;
use std::cmp;

/// The single-source renderer (round B2).
#[path = "single.rs"]
pub(crate) mod single;
#[path = "source_fan.rs"]
mod source_fan;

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
    /// The dots with a drop's triangle.
    notched: DotPositions,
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
    /// Whether what the way holds is dropped there: at the tick's end, not on the line.
    drops: Falls,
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
        let mut scene = Scene { dots: self.positions.iter().map(|&p| at(p)).collect(), settled: !taken.is_empty(), ..Default::default() };
        scene.signs = self.call_spots.iter().map(|p| (p.0 as f64, p.1 as f64, if self.raised(p) { -RAISED_ICON as f64 } else { 0.0 })).collect();
        scene.lines = self.cols.iter().chain(self.branch_stretches().collect::<Vec<_>>().iter()).copied().collect();
        // (A call's ƒ away from its value's dot.)
        let apart: Vec<_> = between.iter().map(|b| b.tail).filter(|t| !scene.dots.contains(t)).map(|t| (t.0, t.1, 0.0)).collect();
        scene.signs.extend(apart);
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
        get_y_axis_pos(row) < dot && (dot - get_y_axis_pos(row)) % LINE_SPACE == 0 && self.end_ys.keys().any(|k| k.0 == id)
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
        key: data.key,  effect: String::new(),   
         pieces: drawn.pieces, tri: drawn.head.to_vec(), logo: None,
        arcs: drawn.hops.iter().map(|&(at, up)| Hop::half_circle(at, up, right)).collect(), 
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
        let drops = t.drops != Falls::Never;
        let far = if drops { 10.0 } else { 11.0 };
        let (bx, by) = (-5.0 * dy, 5.0 * dx);
        let bar = if drops { String::new() } else { format!(" m {} {} l {} {}", -bx, -by, 2.0 * bx, 2.0 * by) };
        let mut ink = format!("        <path data-hash=\"{hash}\" class=\"tick\" d=\"M {x} {y} l {} {}{bar}\" style=\"fill: none; stroke-width: 2px; pointer-events: none;\"/>\n", dx * far, dy * far);
        if let Some(said) = rv_attrs::drop_word(t.drops) {
            let (r, triangle) = triangle(t.drops, x + dx * 14.0, y + dy * 14.0);
            ink.push_str(&format!("        <g data-hash=\"{hash}\" class=\"tick\" data-rv-drop=\"{said}\" style=\"pointer-events: none;\"><circle cx=\"{}\" cy=\"{}\" r=\"{r}\"/>{triangle}</g>\n", x + dx * 14.0, y + dy * 14.0));
        }
        let entry = ensure_owner_entry(output, t.owner_key);
        if t.is_member { &mut entry.1 } else { &mut entry.0 }.timelines.push_str(&ink);
    }
}

/// The triangle in a dot at which a value is dropped, and how large the dot is:
/// filled if that is so on every way that comes there, hollow if on some there
/// is nothing left to drop. (Two shapes, whatever the size and the color.)
fn triangle(drops: Falls, x: f64, y: f64) -> (u8, String) {
    let shape = |w: f64, top: f64, tip: f64, style: &str| format!("<polygon points=\"{},{} {},{} {x},{}\" style=\"{style} pointer-events: none;\"/>", x - w, y - top, x + w, y - top, y + tip);
    match drops {
        Falls::Never => (5, String::new()),
        Falls::Always => (5, shape(3.0, 1.0, 3.0, "fill: var(--rv-drop-notch); stroke: none;")),
        Falls::Sometimes => (6, shape(3.7, 1.9, 3.9, "fill: none; stroke: var(--rv-drop-notch); stroke-width: 1.2px;")),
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
    drop: Falls,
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
                event: false, call: false,
                var: column.name.clone(), row, events: Vec::new(), operation_ids: Vec::new(), projected_access: false, notes: Vec::new(),
            });
            dots.len() - 1
        });
        &mut self.dots[i]
    }

    /// An arrow's head lands on the dot of column `hash` at (`x`, `y`).
    fn note_incoming_arrow(&mut self, hash: u64, x: i64, y: i64) {
        if !self.lanes.recording {
            self.incoming.insert((hash, x, y));
        } else {
            self.planned_incoming.insert((x, y));
        }
    }

    /// The raised call icons (`raised_icons`), from the recording pass's
    /// heads and the dots with a drop notch: a call icon on one of those
    /// dots goes 14 px above it.
    fn note_outgoing_arrow(&mut self, x: i64, y: i64) {
        self.outgoing.insert((x, y));
    }

    /// Whether a dot's call icon goes above it.
    fn raised(&self, spot: &(i64, i64)) -> bool {
        self.planned_incoming.contains(spot) && !self.outgoing.contains(spot) || self.notched.contains(spot)
    }

    fn plan_raised_icons(&mut self) {
        self.raised_icons = self.call_spots.iter().filter(|spot| self.raised(spot)).map(|&(x, y)| (x, y - RAISED_ICON)).collect();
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
        for dot in dots {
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
    let rv = Rv::new(kind).events(&dot.events).var_for(dot.hash, &dot.var, &ctx.column_ids).row(dot.row).identity(&identity);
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
        let data = EventDotData { hash: dot.hash, dot_x: cx, dot_y: cy, title };
        return registry.render("dot_template", &WithRv { data: &data, rv }).unwrap();
    }
    // D42.1: the ƒ on its dot, as rv3 draws it.
    call_on_dot_svg(&title, &rv, dot.hash, cx, cy, raised)
}

/// A dot the model painter drew, with no call icon on it.
fn render_glyph(glyph: &PaintedGlyph, registry: &Handlebars) -> String {
    // `glyph.title` is already serialized via `statement::serialize_tooltip_tagged` in `single.rs`.
    let (hash, x, y, title, rv) = (glyph.hash, glyph.x, glyph.y, glyph.title.clone(), glyph.rv.clone());
    if glyph.drop != Falls::Never {
        let (r, triangle) = triangle(glyph.drop, x as f64, y as f64);
        format!("        <g data-hash=\"{hash}\" class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n            <circle cx=\"{x}\" cy=\"{y}\" r=\"{r}\"/>\n            {triangle}\n        </g>\n")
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
    let y = if raised || glyph.drop != Falls::Never { glyph.y - 14 } else { glyph.y };
    let (title, segs) = pending_dot_title(call);
    let data = FunctionDotData { hash: call.hash, x: glyph.x, y, title };
    let hit = if y == glyph.y { " pointer-events=\"visibleStroke\"" } else { "" };
    registry.render("function_dot_template", &WithRv { data: &data, rv: pending_dot_rv(call, &segs, ctx) + hit }).unwrap()
}

/// D42.1: an event dot with a call's `f` on it, one hover target for
/// both, drawn as rv3 draws it: the icon over the dot's centre, or 14 px
/// above it where an arrow's head lands on the dot (`raised`) or the drop
/// notch is drawn in it.
fn call_on_dot_svg(title: &str, rv: &str, hash: u64, cx: i64, cy: i64, raised: bool) -> String {
    let icon_y = if raised { cy - 14 } else { cy };
    format!(
        "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
         \x20           <circle cx=\"{cx}\" cy=\"{cy}\" r=\"5\" data-hash=\"{hash}\"/>\n\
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
    let model_extents = single::column_extents( bodies);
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
                let right = if owner != -1 && !extends_open_struct { box_right(prev_half) } else { prev_half };
                let left = if starts_struct { box_left(label_half) } else { label_half };
                let needed = right + left + LABEL_GAP;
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
        for body in bodies.iter().filter(|b| b.closing_line > b.fn_line &&
            hashes.iter().any(|h| starts.get(h).is_some_and(|start| start.body == b.function.body))) {
            let edge = prev_label.map_or(x, |(at, half)| x.max(at + half + BOX_PAD));
            let prior = boundary.entry(body.closing_line).or_default();
            *prior = (*prior).max(edge + LABEL_GAP);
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
            // (A static in a trait's function: `<T as Tr>::f::X`.)
            name: super::statement::escape_xml_attr(&column_data.name),
            title: super::statement::serialize_plain(&column_data.title),
            rv: drawing.slot(Rv::new(rv_attrs::HEADER).var_for(*hash, &column_data.name, column_ids)
                .stmts(header_segs.get(hash).map_or(&[][..], Vec::as_slice), contract_enabled)),
        };

        if column_data.is_ref {
            let new_name = data.name.clone() + "<tspan stroke=\"none\">|</tspan>*" + &data.name;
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
    /// Where the given arrows' ends are drawn: the column at the x of its dot on
    /// that row, by `(event id, column hash)`.
    ends: BTreeMap<(usize, u64), TimelineColumnData>,
    /// D43: what the logo of a given arrow out of a call says of calls into it.
    logo_notes: BTreeMap<usize, Vec<super::statement::LogoNote>>,
    /// A given arrow's end on a dot that isn't on its row's line: that dot's y.
    end_ys: BTreeMap<(usize, u64), i64>,
    /// The lane x's each column draws (its own and its arms').
    lanes: BTreeMap<u64, BTreeSet<i64>>,
    /// Task A: a given arrow's identity attributes, by event id.
    identity: BTreeMap<usize, Identity>,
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
    pub exec: Option<(usize, usize)>,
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
    logo_notes: BTreeMap<usize, Vec<super::statement::LogoNote>>,
    end_ys: BTreeMap<(usize, u64), i64>,
    identities: BTreeMap<usize, Identity>,
    lanes: BTreeMap<u64, BTreeSet<i64>>,
    marks: PaintedMarks,
    width: i32,
    ctx: &mut RenderCtx,
    own_marks: Vec<super::statement::OwnMark>,
) -> (f64, i32) {
    let mut line_map: BTreeMap<usize, Vec<GivenArrow>> = BTreeMap::new();
    for (row, ev) in &events { line_map.entry(*row).or_default().push(ev.clone()); }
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
        ends,
        logo_notes,
        end_ys,
        lanes,
        identity: identities,
        own_marks,
    };

    let notched = glyphs.iter().filter(|g| g.drop != Falls::Never).map(|g| (g.x, g.y)).collect();
    let mut dots = DotLayer { positions, notched, legs, branch_cols, cols, 
        glyphs, glyph_at, ..Default::default() };
    render_arrows_string_external_events_version(output, vd, layout, &mut dots, registry, ctx);
    let painted = dots.lanes.painted_bottom;
    paint_ticks(&ticks, &dots.lanes.painted_shafts, &[&dots.legs, &dots.cols], output);
    dots.flush(output, registry, ctx);
    ctx.arrows.clear();
    (painted, width)
}

/// Computes the number of extra blank visual rows needed below each source line
/// from the exact arrows `single::plan_arrows` will draw and the exact track
/// placement `ArrowLanes::resolve` assigns on each row.
pub(crate) fn plan_arrow_stack_rows(vd: &mut VisualizationData, ctx: &mut RenderCtx) -> BTreeMap<usize, usize> {
    let out = BTreeMap::new();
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
        ends,
        end_ys: planned.end_ys,
        ..ArrowPass::default()
    };

    let mut registry = Handlebars::new();
    prepare_registry(&mut registry);
    let mut scratch: BTreeMap<i64, (TimelinePanelData, TimelinePanelData)> = BTreeMap::new();
    scratch.insert(-1, (TimelinePanelData::empty(), TimelinePanelData::empty()));

    let mut dots = DotLayer {
        positions: planned.dots.iter().map(|&(_, x, y, _)| (x, y)).collect(),
        cols: planned.strokes,
        notched: planned.drops,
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
    ctx.arrows.clear();
    let rows = vd.svg_rows();
    let (extra, taken) = dots.lay_out(&BTreeSet::new(), &BTreeMap::new());
    ctx.arrow_ways = taken;
    extra.into_iter().map(|(y, n)| (rows.model_row(SvgRow(row_at(y))).0, n)).filter(|(line, _)| *line != 0).collect()
}

fn fetch_timeline<'a>(hash: &u64, ro_layout: &'a BTreeMap<u64, TimelineColumnData>, id: usize, arrows: &'a ArrowPass) -> &'a TimelineColumnData {
    arrows.ends.get(&(id, *hash)).unwrap_or(&ro_layout[hash])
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
    /// A logo drawn on its dot's other side.
    flipped: std::collections::HashSet<(usize, usize)>,
    /// Every arrow between two columns' dots, by the first pass: its
    /// head's dot, its tail's dot and its line's row.
    ends: BTreeMap<(usize, usize), ((i64, i64), (i64, i64), i64)>,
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
    /// A call's logo's dot's y, by the first pass.
    logo_rows: HashMap<(usize, usize), i64>,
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
    /// A given arrow's `data-rv-effect` (`arrow_cost::one_arrow`; set by
    /// `ArrowLanes::capture`).
    effect: String,
    pieces: Vec<Piece>,
    tri: Vec<(f64, f64)>,
    logo: Option<(f64, f64)>,
    arcs: Vec<Hop>,
}

/// How far apart a row's tracks are: half a row, between two rows.
const LANE_STEP: i64 = LINE_SPACE / 2;
/// Where a result to the caller's logo goes in the gutter, and the x of
/// its L's bend (`render_function_result_arrow`); each later result on
/// the row goes half a row lower, with its bend this much farther right.
const FN_RESULT_LOGO_X: f64 = 14.0;
const FN_RESULT_BEND_X: f64 = 44.0;
const FN_RESULT_SLOT_DX: f64 = 14.0;

impl ArrowLanes {

    fn record(&mut self, key: (usize, usize), y: i64, lo: f64, hi: f64, kind: LaneKind) {
        if self.recording {
            self.items.push(LaneItem { key, y, lo: lo.min(hi), hi: lo.max(hi), kind});
        }
    }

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
        if !self.recording {
            self.painted_bottom = d.pieces.iter()
                .map(|&(a, b)| a.1.max(b.1) + 2.5)
                .chain(d.arcs.iter().map(|arc| arc.center.1 + if arc.up { 2.5 } else { HOP_RADIUS + 2.5 }))
                .chain(d.tri.iter().map(|p| p.1))
                .chain(d.logo.map(|(_, y)| y + 3.0))
                .fold(self.painted_bottom, f64::max);
            self.painted_shafts.extend(&d.pieces);
            // (Its head too: a tick isn't drawn under it.)
            if let [a, tip, b] = d.tri[..] { self.painted_shafts.push((((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), tip)); }
        }
    }

}

/// A dot's radius (`<circle r="5">`), and how far a shaft's centre line
/// keeps from a dot's centre: the dot's 5 px radius plus half its stroke
/// and 1 px of visible space, plus half the shaft.
const DOT_RADIUS: f64 = 5.0;
const HOP_RADIUS: f64 = 10.0;
/// How far above its dot a raised call icon is drawn (`call_on_dot_svg`).
const RAISED_ICON: i64 = 14;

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
    let id = arrow.id();
    let event_name = rv_attrs::given_arrow_event_name(arrow);
    // order of points is to -> from
    let mut data = ArrowData {
        coordinates: Vec::new(),
        coordinates_hbs: String::new(),
        head_points: String::new(),
        title: String::new(),
        rv: ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event(event_name)
            .var_party(from, &ctx.column_ids).to_party(to, &ctx.column_ids).row(*line_number)
            .identity(&ctx.arrows.arrow_identity(id))),
        key: (id, *line_number),
        
        
        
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
            let y2 = dots.lanes.lane_y.get(&key).copied().unwrap_or(y2);
            let right = (x1 as f64 + 5.0, (x1 + arrow_length + clearance + 15) as f64);
            let left = (x1 as f64 - (arrow_length + 15) as f64, x1 as f64 - 5.0);
            let prefer_left = diamond_arm_outer_left(to_variable.hash(), resource_owners_layout, x1, &ctx.arrows) == Some(true);
            let (preferred, other) = if prefer_left { (left, right) } else { (right, left) };
            dots.lanes.record(key, y1, preferred.0, preferred.1, LaneKind::Logo { alt: other });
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
                key,   
                
                logo: Some((logo_x as f64, (y2 + 5) as f64)), ..Default::default()
            }, &ctx.arrows);

            if to_timeline.is_struct_group {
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

            if dots.lanes.recording {
                return;
            }
            let stmt = super::statement::Statement::from_clauses(Vec::new(), super::statement::StmtKind::Plain);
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
            dots.lanes.record(key, y1, preferred.0, preferred.1, LaneKind::Logo { alt: other });
            if dots.lanes.recording {
                dots.lanes.logo_rows.insert(key, y1);
            }
            let flip = dots.lanes.flipped.contains(&key) != prefer_right;
            let ext = given_lane_extension(from_variable.hash(), cx, flip, 5 + arrow_length, &ctx.arrows);
            let y1 = dots.lanes.lane_y.get(&key).copied().unwrap_or(y1);
            let origin = if flip { cx + 5 + arrow_length + 5 + ext } else { cx - 5 - arrow_length - 10 - ext };
            let ext = ext + clear_logo(dots, origin, y1 + 5, flip, ext + 3);
            // A break can keep the intact owner beside the path passing it
            // to a call and returning. The head extends ten units inwards
            // from the routed end. Keep its base off both hollow sides of
            // that bypass. The call icon must still fit at the new origin.
            let ext = if !flip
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
                key,   
                
                logo: Some((logo_x as f64, (y1 + 5) as f64)), ..Default::default()
            }, &ctx.arrows);

            if from_timeline.is_struct_group {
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
            if plan_variable_arrow(line_number, arrow, from_variable, to_variable, &mut data, output, visualization_data, resource_owners_layout, dots, &ctx.arrows) {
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
            key: (*id, *line_number),  effect: String::new(),   
            
            pieces: vec![((bend_x, top_y), (bend_x, cy)), ((bend_x, cy), (head_x, head_y))],
            tri: vec![bot_v1, bot_v2, bot_v3], logo: None, arcs: Vec::new(), 
        }, &ctx.arrows);
        let rendered = format!(
            "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
                \x20           <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{polyline_pts}\" style=\"fill: none;\"/>\n\
                \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
                \x20       </g>\n",
            bot_v1.0, bot_v1.1, bot_v2.0, bot_v2.1, bot_v3.0, bot_v3.1,
            title = "",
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

/// `render_arrow` for a call's result handed to the caller (#783): the
/// function's logo in the gutter and the L up to the caller.
#[allow(clippy::too_many_arguments)]
fn render_function_result_arrow(line_number: &usize, arrow: &GivenArrow, f: &crate::svg_generator::data::Function, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, _visualization_data: &VisualizationData, registry: &Handlebars, dots: &mut DotLayer, ctx: &RenderCtx) {
        let row_y = get_y_axis_pos(*line_number) as f64;
        let id = arrow.id();
        let key = (id, *line_number);
        dots.lanes.record(key, row_y as i64, FN_RESULT_LOGO_X - 2.0, FN_RESULT_BEND_X + 6.0, LaneKind::FnResult);
        let (logo_x, y, bend_x) = dots.lanes.gutter.get(&key).map_or((FN_RESULT_LOGO_X, row_y, FN_RESULT_BEND_X), |&(x, d)| (x, row_y + d as f64, x + FN_RESULT_BEND_X - FN_RESULT_LOGO_X));
        let source_x = logo_x + 16.0;
        let head_end_y = row_y - 5.0;
        let tip: f64 = 12.75;
        let ev = rv_attrs::given_arrow_event_name(arrow);
        let rv = ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event(ev).on(Stands::Function, &f.name).to(Stands::Caller, "caller").row(*line_number)
            .identity(&ctx.arrows.arrow_identity(id)));
        let rendered = format!(
            "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
                \x20           <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{source_x} {y} {bend_x} {y} {bend_x} {head_end_y}\" style=\"fill: none;\"/>\n\
                \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
                \x20       </g>\n",
            bend_x - 6.0, head_end_y, bend_x, head_end_y - tip, bend_x + 6.0, head_end_y,
            title = "",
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
            key,  effect: String::new(),   
            
            pieces: vec![((source_x, y), (bend_x, y)), ((bend_x, y), (bend_x, head_end_y))],
            tri: vec![(bend_x - 6.0, head_end_y), (bend_x, head_end_y - tip), (bend_x + 6.0, head_end_y)], logo: None, arcs: Vec::new(), 
        }, &ctx.arrows); }
        dots.lanes.capture(Drawn {
            key,    
            logo: Some((logo.x as f64, logo.y as f64)), ..Default::default()
        }, &ctx.arrows);
        let out = &mut output.get_mut(&-1).unwrap().0;
        if !alone { out.arrows.push_str(&rendered); }
        out.dots.push_str(&registry.render("function_logo_template", &logo).unwrap());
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
        let vertical_line: f64 = leg / 2.0;
        let track = corner.map_or(0, |c| c.1);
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

        let ev = rv_attrs::given_arrow_event_name(arrow);
        let rv = ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event(ev)
            .var_for(*rap.hash(), rap.name(), &ctx.column_ids).to(Stands::Caller, "caller").row(*line_number).identity(&ctx.arrows.arrow_identity(*id))
            .stmts(&ctx.arrows.logo_stmts(*id), ctx.contract.enabled()));
        dots.lanes.capture(Drawn {
            key: (*id, *line_number),  effect: String::new(),   
            
            pieces: route.windows(2).map(|w| (w[0], w[1])).collect(),
            tri: vec![head_v1, head_v2, head_v3], logo: None, arcs: Vec::new(), 
        }, &ctx.arrows);
        let rendered = format!(
            "        <g class=\"tooltip-trigger\" data-tooltip-text=\"{title}\"{rv}>\n\
                \x20           <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{polyline_pts}\" style=\"fill: none;\"/>\n\
                \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
                \x20       </g>\n",
            head_v1.0, head_v1.1, head_v2.0, head_v2.1, head_v3.0, head_v3.1,
            title = "",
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
fn plan_variable_arrow(line_number: &usize, arrow: &GivenArrow, from_variable: &ResourceTy, to_variable: &ResourceTy, data: &mut ArrowData, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, _visualization_data: &VisualizationData, resource_owners_layout: &BTreeMap<u64, TimelineColumnData>, dots: &mut DotLayer, arrows: &ArrowPass) -> bool {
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
        // (Without a route both ends are the same dot.)
        if dots.lanes.recording {
            dots.lanes.ends.insert(key, ((x1, y1), (x2, y2), get_y_axis_pos(*line_number)));
        }
    true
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
            if data.coordinates[0].0 < data.coordinates[last_index].0 {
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
        let route: Vec<(f64, f64)> = data.coordinates.iter().rev().copied().collect();
        dots.lanes.capture(Drawn {
            key: data.key,  effect: String::new(),   

            pieces: route.windows(2).map(|w| (w[0], w[1])).collect(),
            tri: vec![v1, v2, v3], logo: None, arcs: Vec::new(), 
        }, arrows);

        while !data.coordinates.is_empty() {
            let recent = data.coordinates.pop();
            data.coordinates_hbs.push_str(&recent.unwrap().0.to_string());
            data.coordinates_hbs.push_str(&String::from(" "));
            data.coordinates_hbs.push_str(&recent.unwrap().1.to_string());
            data.coordinates_hbs.push_str(&String::from(" "));
        }

        data.title = super::statement::serialize_plain(&data.title);
        file_arrow(registry.render("arrow_template", &data).unwrap(), from, output, resource_owners_layout);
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
    dots.lanes = ArrowLanes { recording: true, rows: Some(visualization_data.svg_rows().clone()), ..Default::default() };
    render_all_arrows(&mut scratch, visualization_data, resource_owners_layout, dots, registry, ctx);
    dots.plan_raised_icons();
    // (From the compiler's graph every dot stands by now: the arrows are laid
    // out once, and drawn.)
    dots.lay_out(&ctx.arrows.own_marks.iter().filter(|m| matches!(m.kind, super::statement::OwnMarkKind::Call { .. })).map(|m| m.id).collect(), &ctx.arrow_ways);
    render_all_arrows(output, visualization_data, resource_owners_layout, dots, registry, ctx);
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
    let (logo_x, y) = dots.lanes.gutter.get(&key).map_or((FN_RESULT_LOGO_X, row_y), |&(x, d)| (x, row_y + d as f64));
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
                key,    
                logo: Some((logo.x as f64, logo.y as f64)), ..Default::default()
            }, &ctx.arrows);
            output.get_mut(&-1).unwrap().0.dots.push_str(&registry.render("function_logo_template", &logo).unwrap());
        }
        super::statement::OwnMarkKind::Return => {
            let notes: Vec<&str> = ctx.arrows.logo_notes.get(&mark.id).into_iter().flatten().map(|n| n.text.as_str()).collect();
            let title = notes.iter().map(|n| n.trim_end_matches('.')).collect::<Vec<_>>().join(". ") + ".";
            let source_x = logo_x + 4.0;
            let bend_x = logo_x + FN_RESULT_BEND_X - FN_RESULT_LOGO_X;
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
                title = "",
            );
            dots.lanes.capture(Drawn {
                key,  effect: String::new(),   
                
                pieces: vec![((source_x, y), (bend_x, y)), ((bend_x, y), (bend_x, head_end_y))],
                tri: vec![(bend_x - 6.0, head_end_y), (bend_x, head_end_y - tip), (bend_x + 6.0, head_end_y)], logo: None, arcs: Vec::new(), 
            }, &ctx.arrows);
            output.get_mut(&-1).unwrap().0.arrows.push_str(&rendered);
        }
    }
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

}

/// Whether the conditional `history[i]` (over several lines) has a
/// The y of the dot for the given arrow `id` on `hash`'s column, or the
/// line's row when no end-y override was recorded.
fn column_event_y(hash: &u64, id: usize, line: usize, arrows: &ArrowPass) -> i64 {
    arrows.end_ys.get(&(id, *hash)).copied().unwrap_or_else(|| get_y_axis_pos(line))
}

/// How far a struct's box reaches beyond its first and its last column, whose
/// labels are half this wide.
fn box_left(half: i64) -> i64 { cmp::max(20, half + BOX_PAD) }
fn box_right(half: i64) -> i64 { cmp::max(40, half + BOX_PAD) }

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
        if owner_x==last_x {continue}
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
        let left = owner_x - box_left(*owner_half);
        let right = last_x + box_right(*last_half);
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
