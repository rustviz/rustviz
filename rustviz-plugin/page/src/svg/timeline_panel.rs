use crate::rows::{SvgRow, SvgRows};
use crate::graph_lines::lines::Falls;
use crate::data::{FIRST_ROW_Y, GivenArrow, ResourceAccessPoint, ResourceTy, State, StructsInfo, VisualizationData, LINE_SPACE};
use crate::svg::rv_attrs::{self, Identity, Rv, Stands};
use super::{names, RenderCtx};
use super::layout::{
    self, Piece, BRANCH_WEIGHT,
};
pub(crate) use super::layout::get_y_axis_pos;
use super::arrow_cost::Arc as Hop;
use handlebars::Handlebars;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use serde::Serialize;
use std::cmp;

/// The single-source renderer (round B2).
#[path = "single.rs"]
pub(crate) mod single;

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
    /// The column's name, the row the dot is on and the events drawn on
    /// it, for its `data-rv-*` attributes (`rv_attrs`).
    var: String,
    row: usize,
    events: Vec<&'static str>,
    operation_ids: Vec<usize>,
}

/// Collects the dots of every column, merging events that share a
/// point, then writes them out once the arrows (which add the call
/// icons and need the dot positions) are done.
#[derive(Default)]
struct DotLayer {
    /// The dots the model's painter drew.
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
    /// The dots an arrow leaves: a call icon on a dot that an arrow both lands
    /// on and leaves sits on the dot, not above it.
    outgoing: DotPositions,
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
    brackets: Vec<Piece>,
    headers: Vec<super::arrow_layout::Rect>,
    ticks: Vec<super::arrow_layout::TickSpec>,
    col_xs: Vec<f64>,
}

/// Geometry actually painted by a model renderer. The router consumes the
/// same obstacle classes as the history adapter, including glyph ownership.
#[derive(Default)]
pub(super) struct PaintedMarks {
    glyphs: Vec<PaintedGlyph>,
    positions: DotPositions,
    /// Each painted dot's column, centre and row.
    dots: Vec<(u64, i64, i64, usize)>,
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

impl Tick {
    fn spec(&self) -> super::arrow_layout::TickSpec {
        let radius = match self.drops {
            Falls::Never => 0.,
            Falls::Always => 5.,
            Falls::Sometimes => 6.,
        };
        super::arrow_layout::TickSpec { at: self.at, radius }
    }
}

/// The row whose dots are at a y (`get_y_axis_pos`).
fn row_at(y: i64) -> usize { ((y - get_y_axis_pos(0)) / LINE_SPACE) as usize }

impl DotLayer {
    /// Lays every arrow, side sign, and gutter item out through the single
    /// obstacle-verified router (`arrow_layout::lay`).
    fn lay_out(&mut self, settled: bool, code: &crate::code::CodeLines) -> (BTreeMap<i64, usize>, BTreeMap<i64, i64>) {
        use super::arrow_layout::{lay, Between, GutterItem, PlacedArrow, Scene, Side, SignObstacle};
        let at = |p: (i64, i64)| (p.0 as f64, p.1 as f64);
        self.lanes.recording = false;
        self.place_signs();
        let items = std::mem::take(&mut self.lanes.items);
        self.lanes.lay_gutter(&items);

        let mut between: Vec<Between> = self.lanes.ends.iter().map(|(&key, &(head, tail, _))| {
            let (t, h) = (at(tail), at(head));
            let tail_is_dot = self.positions.contains(&tail);
            let head_gap = 18.0 + if h.0 < t.0 && head_lands_on_call_icon(&h, self) { CALL_ICON_CLEARANCE } else { 0.0 };
            Between { key, tail: t, head: h, tail_is_dot, head_gap }
        }).collect();
        between.sort_by_key(|b| b.key);

        let mut scene = Scene {
            dots: self.positions.iter().map(|&p| at(p)).collect(),
            hollow_dots: self.notched.iter().map(|&p| at(p)).collect(),
            settled,
            lines: self.cols.iter().chain(self.branch_stretches().collect::<Vec<_>>().iter()).copied().collect(),
            brackets: self.brackets.clone(),
            headers: self.headers.clone(),
            tick_dots: self.ticks.clone(),
            col_xs: self.col_xs.clone(),
            ..Default::default()
        };
        if let Some(rows) = &self.lanes.rows {
            let mut seen = BTreeSet::new();
            for &(_, y) in &self.positions { seen.insert(y); }
            for it in &items { seen.insert(it.y); }
            for (model, svg_row) in rows.first_svg_rows() {
                if code.0.is_empty() || code.0.get(&model.0).is_some_and(|l| !l.text.trim().is_empty()) {
                    seen.insert(get_y_axis_pos(svg_row.0));
                }
            }
            scene.live_rows = seen.into_iter().map(|y| y as f64).collect();
        }
        for p in &self.call_spots {
            if self.raised(p) {
                scene.raised_calls.push(at(*p));
            } else {
                scene.call_signs.push(SignObstacle::on_call(p.0 as f64, p.1 as f64));
            }
        }
        for b in &between {
            if !b.tail_is_dot { scene.fixed_signs.push(SignObstacle::beside_fn(b.tail.0 - 5.0, b.tail.1 + 5.0)); }
        }
        scene.fixed_arrows.extend(self.lanes.fixed_arrows.drain(..));

        let mut sides = Vec::new();
        for it in &items {
            let y = it.y as f64;
            match it.kind {
                LaneKind::Logo => {
                    let Some(&(cx, cy, prefer_right, incoming, base_ext)) = self.lanes.logo_specs.get(&it.key) else { continue };
                    let head_gap = 18.0 + if incoming && head_lands_on_call_icon(&(cx, cy), self) { CALL_ICON_CLEARANCE } else { 0.0 };
                    sides.push(Side { key: it.key, dot: (cx, cy), turns: false, prefer_right, incoming, base_ext, head_gap });
                }
                LaneKind::CallerL => {
                    let Some(&(x, dot_y)) = self.lanes.corner_dots.get(&it.key) else { continue };
                    sides.push(Side { key: it.key, dot: (x, dot_y), turns: true, prefer_right: true, incoming: false, base_ext: 0.0, head_gap: 18.0 });
                }
                LaneKind::FnResult => {
                    let logo_x = self.lanes.gutter.get(&it.key).map_or(FN_RESULT_LOGO_X, |g| g.0);
                    let has_logo = self.lanes.fn_result_logos.contains(&it.key);
                    let bend_x = logo_x + FN_RESULT_BEND_X - FN_RESULT_LOGO_X;
                    let sx = if has_logo { logo_x + 16.0 } else { logo_x + 4.0 };
                    let hy = y - 6.0;
                    let head = [(bend_x - 6.0, hy), (bend_x, hy - 12.75), (bend_x + 6.0, hy)];
                    scene.fixed_arrows.push(PlacedArrow::from_fixed(vec![((sx, y), (bend_x, y)), ((bend_x, y), (bend_x, hy))], head, (sx, y), head[1]));
                    if has_logo { scene.fixed_signs.push(SignObstacle::beside_fn(logo_x, y + 5.0)); }
                    scene.gutter_items.push(GutterItem { key: it.key, logo_x, row_y: y, has_logo });
                }
                LaneKind::Fixed => {}
            }
        }
        let laid = lay(&scene, &between, &sides);
        for (k, (lx, dy)) in laid.gutter_overrides { self.lanes.gutter.insert(k, (lx, dy)); }
        self.lanes.routes = laid.routes;
        self.lanes.caller_routes = laid.caller_routes;
        self.lanes.logos = laid.logos;
        self.lanes.raised_call_pos = laid.raised_call_pos;
        (laid.extra, laid.extra_col_gap)
    }
}

impl ArrowPass {
    /// Whether a call's ƒ is on another row than the dot its value goes to.
    fn sign_apart(&self, id: usize, row: usize, dot: i64) -> bool {
        get_y_axis_pos(row) < dot && (dot - get_y_axis_pos(row)) % LINE_SPACE == 0 && self.end_ys.keys().any(|k| k.0 == id)
    }
}

impl DotLayer {
    /// A call's ƒ on its own row, beside the column its value goes to further
    /// down. (Where exactly, `place_signs` says once all arrows are known.)
    fn sign_apart(&mut self, key: (usize, usize), dot: (i64, i64), y: i64) {
        self.lanes.ends.insert(key, (dot, (dot.0 - 40, y), y));
        self.lanes.apart.insert(key);
    }

    fn place_signs(&mut self) {
        let mut placed: Vec<(f64, f64)> = Vec::new();
        let all_dots: Vec<(f64, f64)> = self.positions.iter().map(|&(x, y)| (x as f64, y as f64)).collect();
        let all_lines: Vec<Piece> = self.cols.iter().chain(self.branch_stretches().collect::<Vec<_>>().iter()).copied().collect();
        for key in std::mem::take(&mut self.lanes.apart) {
            let Some(&(dot, (_, y), row)) = self.lanes.ends.get(&key) else { continue };
            let ends_info: Vec<((f64, f64), (f64, f64))> = self.lanes.ends.iter()
                .filter(|(k, (h, t, _))| **k != key && h != t && self.positions.contains(t))
                .map(|(_, (h, t, _))| ((h.0 as f64, h.1 as f64), (t.0 as f64, t.1 as f64)))
                .collect();
            let turns = self.lanes.corner_dots.values().any(|&(x, cy)| (x as i64, cy as i64) == dot);
            let x = super::arrow_layout::place_apart_sign(
                (dot.0 as f64, dot.1 as f64), y as f64, &placed, &all_dots,
                &all_lines, &self.brackets, &self.headers, turns, &ends_info,
            ).round() as i64;
            placed.push((x as f64, y as f64));
            self.lanes.ends.insert(key, (dot, (x, y), row));
        }
    }
}

/// Emits a verified `Route` directly into SVG and records it for tick avoidance.
fn draw_route(route: &super::arrow_layout::Route, rv: &str, from: &ResourceTy, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, layout: &BTreeMap<u64, TimelineColumnData>, dots: &mut DotLayer, identity: Option<&Identity>) {
    let head = route.head();
    let tail_pt = route.pieces().first().map_or(head[1], |s| s.0);
    dots.lanes.placed_arrows.push(super::arrow_layout::PlacedArrow::from_fixed(route.pieces().to_vec(), head, tail_pt, head[1]));
    dots.lanes.capture(Drawn {
        pieces: route.pieces().to_vec(), tri: head.to_vec(), logo: None,
        arcs: route.hops().iter().map(|&(at, up)| Hop::half_circle(at, up)).collect(),
    }, identity);
    let [a, b, c] = head;
    let rendered = format!(
        "        <g class=\"tooltip-trigger\" data-rv-hover=\"\"{rv}>\n\
            \x20           <path class=\"arrow-shaft\" stroke-width=\"5px\" d=\"{d}\" style=\"fill: none;\"/>\n\
            \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
            \x20       </g>\n",
        a.0, a.1, b.0, b.1, c.0, c.1, d = route.path(),
    );
    file_arrow(rendered, from, output, layout);
}

/// Each tip shares the pointer of the dot at the root of its tick.
type TickEnds = BTreeMap<(u64, i64, i64), String>;

/// Route the strokes with the arrows, then include the tips in the
/// corresponding dot groups so the same caption is reachable at both.
fn paint_ticks(
    ticks: &[Tick],
    arrows: &[super::arrow_layout::PlacedArrow],
    signs: &[super::arrow_layout::SignObstacle],
    brackets: &[Piece],
    strokes: &[&[Piece]],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
) -> TickEnds {
    let mut ends = TickEnds::new();
    for t in ticks {
        let (x, y) = t.at;
        let other_lines: Vec<Piece> = strokes.iter().flat_map(|s| s.iter().copied())
            .filter(|&(p, q)| (p.0 - x).hypot(p.1 - y) > 0.6 && (q.0 - x).hypot(q.1 - y) > 0.6)
            .collect();
        let drops = t.drops != Falls::Never;
        let spec = t.spec();
        let (dx, dy) = super::arrow_layout::pick_tick_dir(spec, arrows, signs, brackets, &other_lines);
        let hash = t.hash;
        let far = if drops { 10.0 } else { 11.0 };
        let (bx, by) = (-5.0 * dy, 5.0 * dx);
        let bar = if drops { String::new() } else { format!(" m {} {} l {} {}", -bx, -by, 2.0 * bx, 2.0 * by) };
        let ink = format!("        <path data-hash=\"{hash}\" class=\"tick\" d=\"M {x} {y} l {} {}{bar}\" style=\"fill: none; stroke-width: 2px; pointer-events: none;\"/>\n", dx * far, dy * far);
        if let Some(said) = rv_attrs::drop_word(t.drops) {
            let tip = point(x + dx * 14.0, y + dy * 14.0, t.drops, false);
            // A notch at the end of a way and its dot answer for the
            // same mark. Paint the two shapes in one pointer group.
            ends.insert((hash,x as i64,y as i64),format!("        <g data-hash=\"{hash}\" class=\"tick\" data-rv-drop=\"{said}\">{tip}</g>\n"));
        }
        let entry = ensure_owner_entry(output, t.owner_key);
        if t.is_member { &mut entry.1 } else { &mut entry.0 }.timelines.push_str(&ink);
    }
    ends
}

/// The triangle in a dot at which a value is dropped, and how large the dot is:
/// filled if that is so on every way that comes there, hollow if on some there
/// is nothing left to drop. (Two shapes, whatever the size and the color.)
fn point(x: f64, y: f64, drops: Falls, binding: bool) -> String {
    let r = if drops == Falls::Sometimes { 6 } else { 5 };
    let mut svg = format!("<circle cx=\"{x}\" cy=\"{y}\" r=\"{r}\" data-rv-binding=\"{binding}\"/>");
    let (w,top,tip,fill,stroke,width) = match drops {
        Falls::Never => return svg,
        Falls::Always => (3., 1., 3., "var(--rv-drop-notch)", "none", ""),
        Falls::Sometimes => (3.7, 1.9, 3.9, "none", "var(--rv-drop-notch)", " stroke-width: 1.2px;"),
    };
    svg.push_str(&format!("<polygon points=\"{},{} {},{} {x},{}\" style=\"fill: {fill}; stroke: {stroke};{width} pointer-events: none;\"/>", x - w, y - top, x + w, y - top, y + tip));
    svg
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
    binding: Option<i64>,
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
                var: column.name.clone(), row, events: Vec::new(), operation_ids: Vec::new(),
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

    /// An arrow leaves the dot at (`x`, `y`).
    fn note_outgoing_arrow(&mut self, x: i64, y: i64) {
        self.outgoing.insert((x, y));
    }

    /// Whether a dot's call icon goes above it.
    fn raised(&self, spot: &(i64, i64)) -> bool {
        self.planned_incoming.contains(spot) && !self.outgoing.contains(spot) || self.notched.contains(spot)
    }

    /// The `f` icon of a call that borrows the variable (`f(&s)`), from
    /// the arrow `id`.
    fn add_call(&mut self, hash: u64, x: i64, y: i64, column: &TimelineColumnData,
                id: usize, ev: &'static str, row: usize) {
        let dot = self.entry(hash, x, y, row, column);
        dot.operation_ids.push(id);
        dot.events.push(ev);
    }

    fn flush(self, exits: TickEnds, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, registry: &Handlebars, ctx: &RenderCtx) {
        let DotLayer { dots, glyphs, glyph_at, incoming, outgoing, lanes, .. } = self;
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
                Some(glyph) => icons.entry((glyph.owner_key, glyph.is_member)).or_default()
                    .push_str(&render_call_on_glyph(glyph, &dot, registry, incoming.contains(&spot), lanes.raised_call_pos.get(&(glyph.x, glyph.y)).copied(), ctx)),
                None => rendered.entry((dot.owner_key, dot.is_member)).or_default()
                    .push_str(&render_call(&dot, dot.x, dot.y, "", registry, ctx)),
            }
        }
        let mut painted: BTreeMap<(i64, bool), String> = BTreeMap::new();
        for glyph in &glyphs {
            let exit = exits.get(&(glyph.hash, glyph.x, glyph.y)).map_or("", String::as_str);
            painted.entry((glyph.owner_key, glyph.is_member)).or_default().push_str(&render_glyph(glyph, exit, registry));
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

/// The `data-rv-*` attributes of a call icon: it is the given arrows' calls
/// that pass the column here, their identities.
fn pending_dot_rv(dot: &PendingDot, ctx: &RenderCtx) -> String {
    let identity = Identity::merge(dot.operation_ids.iter().map(|&id| ctx.arrows.arrow_identity(id)));
    ctx.drawing.slot(Rv::new(rv_attrs::CALL).events(&dot.events).var_for(dot.hash, &dot.var, &ctx.column_ids).row(dot.row).identity(&identity))
}

/// A call's icon, at `(x, y)`. `hit`: how it takes the pointer.
fn render_call(call: &PendingDot, x: i64, y: i64, hit: &str, registry: &Handlebars, ctx: &RenderCtx) -> String {
    let data = FunctionDotData { hash: call.hash, x, y };
    registry.render("function_dot_template", &WithRv { data: &data, rv: pending_dot_rv(call, ctx) + hit }).unwrap()
}

/// A dot the model painter drew, with no call icon on it.
fn render_glyph(glyph: &PaintedGlyph, exit: &str, registry: &Handlebars) -> String {
    let (hash, x, y, rv) = (glyph.hash, glyph.x, glyph.y, glyph.rv.clone());
    if glyph.drop != Falls::Never || glyph.binding.is_some() || !exit.is_empty() {
        let primary = point(x as f64, y as f64, glyph.drop, false);
        let other = glyph.binding.map(|b|point(b as f64,y as f64,Falls::Never,true)).unwrap_or_default();
        format!("        <g data-hash=\"{hash}\" class=\"tooltip-trigger\" data-rv-hover=\"\"{rv}>\n            {primary}{other}{exit}\n        </g>\n")
    } else {
        registry.render("dot_template", &WithRv { data: &EventDotData { hash, dot_x: x, dot_y: y }, rv }).unwrap()
    }
}

/// D42.1: a call's icon on a dot the model painter drew, drawn over the
/// dot as rv3 draws it: on its centre, or placed clear of the dot (`placed`
/// from `arrow_layout::lay`, default `RAISED_ICON` px above) where an arrow's
/// head lands on the dot (`raised`) or the drop notch is drawn in it. The
/// icon and the dot each keep their own tooltip: over the centre only the
/// icon's glyph is the icon's hover target, so the rest of the dot is
/// still the dot's (rv3 merged the two texts into one target).
fn render_call_on_glyph(glyph: &PaintedGlyph, call: &PendingDot, registry: &Handlebars, raised: bool, placed: Option<(i64, i64)>, ctx: &RenderCtx) -> String {
    let (x, y) = if raised || glyph.drop != Falls::Never {
        placed.unwrap_or((glyph.x, glyph.y - RAISED_ICON))
    } else {
        (glyph.x, glyph.y)
    };
    let hit = if x == glyph.x && y == glyph.y { " pointer-events=\"visibleStroke\"" } else { "" };
    render_call(call, x, y, hit, registry, ctx)
}

#[derive(Debug, Clone)]
pub struct TimelineColumnData {
    pub name: String,
    pub x_val: i64,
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
    rv: String,
}

#[derive(Serialize)]
struct EventDotData {
    hash: u64,
    dot_x: i64,
    dot_y: i64,
}

// Variant of EventDotData carrying the inner-triangle vertices for the

#[derive(Serialize)]
struct FunctionDotData {
    hash: u64,
    x: i64,
    y: i64,
}

#[derive(Serialize)]
struct FunctionLogoData {
    hash: u64,
    x: i64,
    y: i64,
    rv: String,
}

#[derive(Serialize)]
struct BoxData {
    name: u64,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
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
    /* Template creation */
    let mut registry = Handlebars::new();
    prepare_registry(&mut registry);

    let mut structs_info = StructsInfo { structs: Vec::new() };

    // hash -> TimelineColumnData
    let (resource_owners_layout, width, bands) = compute_column_layout(visualization_data, &mut structs_info, &ctx.bodies, &ctx.extra_col_gaps);
    ctx.bands=bands;

    let mut output : BTreeMap<i64, (TimelinePanelData, TimelinePanelData)> = BTreeMap::new();
    output.insert(-1, (TimelinePanelData{ labels: String::new(), dots: String::new(), timelines: String::new(), 
        ref_line: String::new(), arrows: String::new() }, TimelinePanelData{ labels: String::new(), dots: String::new(), 
            timelines: String::new(), ref_line: String::new(), arrows: String::new() })); 
    // Note: key {-1} = non-struct timelines
    // The single-source renderer: the model's strokes, dots and
    // arrows.
    let (bottom, width) = single::render(&mut output, visualization_data, &resource_owners_layout, &registry, width, ctx);
    // (No header over a column with nothing drawn, `single::hidden_columns`.)
    render_labels_string(&mut output, &resource_owners_layout, &visualization_data.fn_start_lines, &visualization_data.raised_headers, &registry, &ctx.column_ids, &ctx.drawing);
    render_struct_box(&mut output, &structs_info, &visualization_data.fn_start_lines, &visualization_data.raised_headers, &registry);
    // (clos1: inline closures' frames, beneath every mark.)
    let (mut output_string,frame_width,frame_height) = single::closure_inline::frames_svg(
        visualization_data, &ctx.bodies, &ctx.bands, &ctx.drawing);
    let width=width.max(frame_width);
    let bottom=bottom.max(frame_height);
    for (hash, (timelinepanel, member_timelinepanel)) in output {
        // A label can repeat (shadowing, equal types) and contain Rust
        // punctuation. The owner already has a unique key for this page.
        let struct_name = if hash == -1 { String::from("non-struct") } else {
            format!("owner-{hash}")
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
        "        <text x=\"{{x_val}}\" y=\"{{y_val}}\" style=\"text-anchor:middle\" data-hash=\"{{hash}}\" class=\"label tooltip-trigger\" data-rv-hover=\"\"{{rv}}>{{name}}</text>\n";
    let dot_template =
        "        <circle cx=\"{{dot_x}}\" cy=\"{{dot_y}}\" r=\"5\" data-hash=\"{{hash}}\" class=\"tooltip-trigger\" data-rv-hover=\"\"{{rv}}/>\n";
    let function_dot_template =    
        "        <use xlink:href=\"#functionDot\" data-hash=\"{{hash}}\" x=\"{{x}}\" y=\"{{y}}\" class=\"tooltip-trigger\" data-rv-hover=\"\"{{rv}}/>\n";
    let function_logo_template =
        "        <text x=\"{{x}}\" y=\"{{y}}\" data-hash=\"{{hash}}\" class=\"functionLogo tooltip-trigger fn-trigger\" data-rv-hover=\"\"{{rv}}>f</text>\n";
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
        "        <g class=\"tooltip-trigger\" data-rv-hover=\"\"{{rv}}>\n            <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{{coordinates_hbs}}\" style=\"fill: none;\"/>\n            <polygon points=\"{{head_points}}\" class=\"arrow-head\"/>\n        </g>\n";
    let box_template =
        "        <rect id=\"{{name}}\" x=\"{{x}}\" y=\"{{y}}\" rx=\"20\" ry=\"20\" width=\"{{w}}\" height=\"{{h}}\" style=\"fill:var(--rv-struct-fill);stroke:var(--rv-struct-stroke);stroke-width:3;opacity:0.1\" pointer-events=\"none\" />\n";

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
        registry.register_template_string("function_dot_template", function_dot_template).is_ok()
    );
    assert!(
        registry.register_template_string("function_logo_template", function_logo_template).is_ok()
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
    extra_col_gaps: &BTreeMap<i64, i64>,
) -> (BTreeMap<u64, TimelineColumnData>, i32, single::closure_inline::Bands) {
    use single::closure_inline::Bands;
    let mut bands=Bands::default();
    let frames=Bands::order(bodies);
    let mut resource_owners_layout = BTreeMap::new();
    // One complete caller arrow for each expression or call result,
    // even for several functions or arms on the same source row.
    use crate::plan::End;
    let mut results = BTreeMap::new();
    for b in bodies {
        for a in &b.graph.arrows {
            if a.to != End::Caller { continue; }
            let row = match a.from {
                End::Call(n) => b.rows[n],
                End::Expression {row,..} => row,
                End::Dot(..)|End::Caller => continue,
            };
            *results.entry((frames.get(&b.function.body).copied(),row)).or_insert(0i64) += 1;
        }
    }
    let returns=|frame|results.iter().filter(|((f,_),_)|*f==frame)
        .map(|(_,n)|*n).max().unwrap_or(0);
    let gutter=(returns(None).max(1)-1)*RESULT_SPACE;
    let mut max_x = gutter;
    let mut extent_map: HashMap<u64, (i64, i64)> = HashMap::new();

    // get the left/right extent of each timeline (in BRANCH_WEIGHT units):
    // the room its places' lane trees reserve, `single::column_extents`.
    let model_extents = single::column_extents(bodies);
    for h in visualization_data.timelines.keys() {
        extent_map.insert(*h, model_extents.get(h).copied().unwrap_or((0, 0)));
    }

    // Group RAPs by their owning fn so each fn's columns get their
    // own x-axis (restarting from 0). Different fns occupy different
    // y ranges, so columns sharing x positions across fns don't
    // collide visually. Within a group, hashes are sorted to keep
    // declaration order.
    let mut by_fn=BTreeMap::new();
    // A closure may have no named column, or only a return sign.
    for &order in frames.values() {by_fn.insert((Some(order),0),Vec::<u64>::new());}
    // (lfF: no slot for a column the single renderer draws nothing for,
    // `single::placeless_columns`.)
    let placeless = single::placeless_columns(visualization_data, bodies);
    for (hash, timeline) in visualization_data.timelines.iter() {
        if matches!(timeline.resource_access_point, ResourceAccessPoint::Function(_)) || placeless.contains(hash) {
            continue;
        }
        let fn_line = visualization_data.fn_start_lines.get(hash).copied().unwrap_or(0);
        let key=match frames.get(&timeline.start.body) {
            Some(&order)=>(Some(order),0),
            None=>(None,fn_line),
        };
        by_fn.entry(key).or_default().push(*hash);
    }

    // Reference projections share the normal header cartouche.
    // They stay out of the ownership hierarchy: in particular the
    // parent reference does not drop its referent.
    let via=|h:&u64|match &visualization_data.timelines[h].resource_access_point {
        rap if rap.is_member()=>Some(rap.get_owner()),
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
    // Reserve disjoint horizontal bands for any two functions whose vertical
    // source-line spans overlap (including nested `fn` inside an outer `fn`, F3).
    let mut fn_spans: Vec<(usize, usize, i64)> = Vec::new();
    let starts = &visualization_data.timelines;
    for (&(frame,_),hashes) in &by_fn {
        let mut lo = usize::MAX;
        let mut hi = 0usize;
        for b in bodies.iter().filter(|b| hashes.iter().any(|h| starts.get(h).is_some_and(|t| t.start.body == b.function.body))) {
            lo = lo.min(b.function.line.0);
            hi = hi.max(b.closing_line.max(b.function.line.0));
        }
        for h in hashes {
            if let Some(t) = starts.get(h) { lo = lo.min(t.start.line.0); hi = hi.max(t.start.line.0); }
        }
        if let Some(key)=frame {
            let (first,last)=Bands::extent(visualization_data,bodies,key);
            lo=lo.min(first);
            hi=hi.max(last);
        }
        let mut x = fn_spans.iter()
            .filter(|&&(a, b, _)| lo <= b && a <= hi)
            .map(|&(_, _, edge)| edge)
            .max().unwrap_or(0).max(gutter);
        let left=x+58;
        let mut end=left;
        if frame.is_some() {
            let take=returns(frame);
            end+=64+(take-1).max(0)*RESULT_SPACE;
            x=if take==0 {left} else {end-38};
        }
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
            let name = timeline.resource_access_point.name();
            // Sized by what's shown (`SCOPE_MARK`s aren't).
            let shown = crate::code::display_text(name);
            let mut x_space = cmp::max(70, (&(shown.len() as i64) - 1) * 13);
            let (extent_left, extent_right) = *extent_map.get(hash).unwrap();
            let left_px = extent_left * BRANCH_WEIGHT;
            let right_px = extent_right * BRANCH_WEIGHT;
            x = x + x_space + left_px;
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
            if let Some(&add) = extra_col_gaps.get(&x) { x += add; }
            prev_label = Some((x, label_half));
            let label_x = x;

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
                    name: name.to_owned(),
                    x_val: x,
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
        let mut edge = prev_label.map_or(x, |(at, half)| x.max(at + half + BOX_PAD));
        if let Some((_,_,id))=frame {
            edge=if hashes.is_empty() {end} else {edge.max(end-48)+48};
            bands.reserve(id,left,edge);
            max_x=max_x.max(edge-88);
        }
        if lo <= hi { fn_spans.push((lo, hi, edge + LABEL_GAP)); }
    }

    (resource_owners_layout, (max_x as i32) + 100, bands)
}

fn collect_headers(layout: &BTreeMap<u64, TimelineColumnData>, vd: &VisualizationData) -> Vec<super::arrow_layout::Rect> {
    let mut out = Vec::with_capacity(layout.len());
    for (&hash, col) in layout {
        let shown = crate::code::display_text(&col.name);
        let chars = if col.is_ref { (shown.len() * 2 + 2) as i64 } else { shown.chars().count() as i64 };
        let half = (label_half_width(chars) as f64).max(chars as f64 * 4.35);
        let y_base = match vd.fn_start_lines.get(&hash) {
            Some(&line) => (get_y_axis_pos(line) - LINE_SPACE * header_rows_up(&vd.raised_headers, hash)) as f64,
            None => (FIRST_ROW_Y - 20) as f64,
        };
        out.push(super::arrow_layout::Rect::label(col.x_val as f64, y_base, half));
    }
    out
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
    fn_start_lines: &HashMap<u64, usize>,
    raised_headers: &HashSet<u64>,
    registry: &Handlebars,
    column_ids: &BTreeMap<u64, String>,
    drawing: &rv_attrs::Drawing,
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
            name: names::escape_label(&column_data.name),
            rv: drawing.slot(Rv::new(rv_attrs::HEADER).var_for(*hash, &column_data.name, column_ids)),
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

/// Explicit per-pass arrow state owned by `RenderCtx::arrows`, replacing the
/// 18 former `ARROW_*` thread-locals and all 6 per-render `Box::leak`s.
#[derive(Default)]
pub(crate) struct ArrowPass {
    /// The arrows the arrow pass draws (`single::render` / `plan_arrow_stack_rows`).
    events: Vec<(usize, GivenArrow)>,
    /// Where the given arrows' ends are drawn: the column at the x of its dot on
    /// that row, by `(event id, column hash)`.
    ends: BTreeMap<(usize, u64), TimelineColumnData>,
    /// A given arrow's end on a dot that isn't on its row's line: that dot's y.
    end_ys: BTreeMap<(usize, u64), i64>,
    /// The lane x's each column draws (its own and its arms').
    lanes: BTreeMap<u64, BTreeSet<i64>>,
    /// Task A: a given arrow's identity attributes, by event id.
    identity: BTreeMap<usize, Identity>,
    /// d46r1: the marks of statements whose subject has no column and
    /// whose call or return the drawing has no other mark of.
    own_marks: Vec<OwnMark>,
}

impl ArrowPass {
    fn clear(&mut self) {
        *self = Self::default();
    }

    /// Task A: the identity attributes of a given arrow.
    fn arrow_identity(&self, id: usize) -> Identity {
        self.identity.get(&id).cloned().unwrap_or_default()
    }

}

/// A way to the caller that no column shows (`graph_page::ways_out`), on a row
/// of the page.
#[derive(Clone, Debug)]
pub(super) struct OwnMark {
    pub(super) id: usize,
    pub(super) row: usize,
    /// A failing `?` goes this way.
    pub(super) early: bool,
    pub(super) identity: Identity,
}

/// The first id of the `OwnMark`s, above every arrow's (`GIVEN_ARROW_IDS`).
pub(super) const OWN_MARK_BASE: usize = 1 << 50;

/// The first id of the given arrows' events: no walk event has one this
/// large.
pub(super) const GIVEN_ARROW_IDS: usize = 1 << 40;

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
    end_ys: BTreeMap<(usize, u64), i64>,
    identities: BTreeMap<usize, Identity>,
    lanes: BTreeMap<u64, BTreeSet<i64>>,
    marks: PaintedMarks,
    width: i32,
    ctx: &mut RenderCtx,
    own_marks: Vec<OwnMark>,
) -> (f64, i32) {
    let ends: BTreeMap<(usize, u64), TimelineColumnData> = ends.into_iter()
        .filter_map(|((id, hash), x)| Some(((id, hash), TimelineColumnData { x_val: x, ..layout.get(&hash)?.clone() }))).collect();
    let PaintedMarks { positions, dots: _, glyphs, legs, branch_cols, cols, brackets, ticks } = marks;
    let glyph_at = glyphs.iter().map(|g| (g.owner_key, g.is_member)).collect::<BTreeSet<_>>().into_iter()
        .map(|(key, member)| ((key, member), output.get(&key).map_or(0, |(a, b)| if member { b.dots.len() } else { a.dots.len() })))
        .collect();

    ctx.arrows = ArrowPass {
        events,
        ends,
        end_ys,
        lanes,
        identity: identities,
        own_marks,
    };

    let notched = glyphs.iter().filter(|g| g.drop != Falls::Never).map(|g| (g.x, g.y)).collect();
    let tick_specs: Vec<_> = ticks.iter().map(Tick::spec).collect();
    let headers = collect_headers(layout, vd);
    let col_xs: Vec<f64> = layout.values().map(|c| c.x_val as f64).collect();
    let mut dots = DotLayer { positions, notched, legs, branch_cols, cols, brackets, headers, ticks: tick_specs, col_xs,
        glyphs, glyph_at, ..Default::default() };
    render_arrows_string_external_events_version(output, vd, layout, &mut dots, registry, ctx);
    let mut painted = dots.lanes.painted_bottom;
    let mut width = width;
    let mut all_signs = dots.lanes.placed_signs.clone();
    for p in &dots.call_spots {
        let (sx, sy) = if dots.raised(p) {
            let pos = dots.lanes.raised_call_pos.get(p).copied().unwrap_or((p.0, p.1 - RAISED_ICON));
            painted = painted.max(pos.1 as f64 + 10.0);
            width = width.max((pos.0 + 10) as i32);
            (pos.0 as f64, pos.1 as f64)
        } else {
            (p.0 as f64, p.1 as f64)
        };
        all_signs.push(super::arrow_layout::SignObstacle::on_call(sx, sy));
    }
    ctx.bands.ink=std::mem::take(&mut dots.lanes.ink);
    for call in &dots.dots {
        let spot=(call.x,call.y);
        let (x,y)=dots.lanes.raised_call_pos.get(&spot).copied().unwrap_or(spot);
        for id in &call.operation_ids {
            ctx.bands.ink.point(ctx.arrows.identity.get(id),(x as f64,y as f64),20);
        }
    }
    let exits = paint_ticks(&ticks, &dots.lanes.placed_arrows, &all_signs, &dots.brackets, &[&dots.legs, &dots.cols], output);
    dots.flush(exits, output, registry, ctx);
    ctx.arrows.clear();
    (painted, width)
}

/// Computes the number of extra blank visual rows needed below each source line
/// from the exact arrows `single::plan_arrows` will draw and the single router.
pub(crate) fn plan_arrow_stack_rows(vd: &mut VisualizationData, ctx: &mut RenderCtx) -> BTreeMap<usize, usize> {
    let out = BTreeMap::new();
    if vd.rows.is_none() {
        return out;
    }
    let mut structs_info = StructsInfo { structs: Vec::new() };
    let (layout, _width, bands) = compute_column_layout(vd, &mut structs_info, &ctx.bodies, &ctx.extra_col_gaps);
    ctx.bands=bands;
    let Some(planned) = single::plan_arrows(vd, &layout, ctx) else {
        return out;
    };
    if planned.events.is_empty() && planned.own_marks.is_empty() {
        return out;
    }
    let ends: BTreeMap<(usize, u64), TimelineColumnData> = planned
        .ends
        .into_iter()
        .filter_map(|((id, hash), x)| {
            Some(((id, hash), TimelineColumnData { x_val: x, ..layout.get(&hash)?.clone() }))
        })
        .collect();

    ctx.arrows = ArrowPass {
        events: planned.events,
        identity: planned.identities,
        ends,
        end_ys: planned.end_ys,
        own_marks: planned.own_marks,
        ..ArrowPass::default()
    };

    let mut registry = Handlebars::new();
    prepare_registry(&mut registry);
    let mut scratch: BTreeMap<i64, (TimelinePanelData, TimelinePanelData)> = BTreeMap::new();
    scratch.insert(-1, (TimelinePanelData::empty(), TimelinePanelData::empty()));

    let (legs, cols) = planned.strokes.into_iter().partition(|((x1, _), (x2, _))| (x1 - x2).abs() > 0.5);
    let headers = collect_headers(&layout, vd);
    let col_xs: Vec<f64> = layout.values().map(|c| c.x_val as f64).collect();
    let mut dots = DotLayer {
        positions: planned.dots.iter().map(|&(_, x, y, _)| (x, y)).collect(),
        legs,
        cols,
        brackets: planned.brackets,
        headers,
        ticks: planned.ticks,
        col_xs,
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
    render_all_arrows(&mut scratch, &layout, &mut dots, &registry, ctx);
    ctx.arrows.clear();
    let rows = vd.svg_rows();
    let (extra, col_gaps) = dots.lay_out(false, &ctx.code);
    ctx.extra_col_gaps = col_gaps;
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

/// Does an arrow head aimed at `target` land on a dot with an unraised call icon?
fn head_lands_on_call_icon(target: &(f64, f64), dots: &DotLayer) -> bool {
    let spot = (target.0 as i64, target.1 as i64);
    target.0.fract() == 0.0
        && target.1.fract() == 0.0
        && dots.call_spots.contains(&spot)
        && !dots.raised(&spot)
}

/// What one arrow (or function logo with its short arrow) covers on a
/// horizontal track, recorded by the first pass of the arrows
/// (`ArrowLanes::recording`).
#[derive(Clone, Debug)]
struct LaneItem {
    key: (usize, usize),
    y: i64,
    kind: LaneKind,
}

#[derive(Clone, Debug)]
enum LaneKind {
    Logo,
    FnResult,
    CallerL,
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
    /// The origin of the caller gutter in the owning body.
    origins: BTreeMap<ArrowKey,i64>,
    ink: single::closure_inline::Ink,
    recording: bool,
    items: Vec<LaneItem>,
    /// Every arrow between two columns' dots, by the first pass: its
    /// head's dot, its tail's dot and its line's row.
    ends: BTreeMap<(usize, usize), ((i64, i64), (i64, i64), i64)>,
    /// Bottom edge of the arrows and standalone logos painted in the final pass.
    painted_bottom: f64,
    /// Verified routes for arrows between dots / apart signs (`arrow_layout`).
    routes: BTreeMap<ArrowKey, super::arrow_layout::Route>,
    /// Verified routes for return-to-caller L arrows.
    caller_routes: BTreeMap<ArrowKey, super::arrow_layout::Route>,
    /// Verified beside `fn` logo placements and short arrows.
    logos: BTreeMap<ArrowKey, super::arrow_layout::PlacedLogo>,
    /// Verified `(x, y)` positions for raised on-column call icons, keyed by dot `(x, y)`.
    raised_call_pos: BTreeMap<(i64, i64), (i64, i64)>,
    /// Recorded spec for each beside `fn` logo: `(cx, cy, prefer_right, incoming, base_ext)`.
    logo_specs: BTreeMap<ArrowKey, (f64, f64, bool, bool, f64)>,
    /// Fixed arrows (`InitParam`) recorded in pass 1 as obstacles.
    fixed_arrows: Vec<super::arrow_layout::PlacedArrow>,
    /// Gutter keys that also draw an `f` logo (`FnResult`, not `OwnMark`).
    fn_result_logos: BTreeSet<ArrowKey>,
    /// All painted arrows & signs in the final pass (for `paint_ticks`).
    placed_arrows: Vec<super::arrow_layout::PlacedArrow>,
    placed_signs: Vec<super::arrow_layout::SignObstacle>,
    /// Where the signs at a row's edge stand: x, and how far below the row.
    gutter: BTreeMap<ArrowKey, (f64, i64)>,
    /// The dots of the arrows to the caller.
    corner_dots: BTreeMap<ArrowKey, (f64, f64)>,
    /// Those that are a failing `?`'s way out.
    early: BTreeSet<ArrowKey>,
    /// The arrows from a ƒ on another row than their dot, to be placed.
    apart: BTreeSet<ArrowKey>,
    /// Their shafts, in the final pass.
    painted_shafts: Vec<Piece>,
    /// The code panel's line of each row (`VisualizationData::svg_rows`).
    rows: Option<SvgRows>,
}

type ArrowKey = (usize, usize);

/// An arrow or a function logo as a probing pass draws it: the shaft's
/// straight pieces (a hop's arcs left out), the head's triangle, or the
/// logo's anchor; the same reading of the drawing as the geometric checks
/// (`rustviz-lib/tests/common/geometry.rs`).
#[derive(Clone, Debug, Default)]
struct Drawn {
    pieces: Vec<Piece>,
    tri: Vec<(f64, f64)>,
    logo: Option<(f64, f64)>,
    arcs: Vec<Hop>,
}

const FN_RESULT_LOGO_X: f64 = 14.0;
const RESULT_SPACE: i64 = 46;
const FN_RESULT_BEND_X: f64 = 44.0;

impl ArrowLanes {

    fn record(&mut self, key: (usize, usize), y: i64, _lo: f64, _hi: f64, kind: LaneKind) {
        if self.recording {
            self.items.push(LaneItem { key, y, kind });
        }
    }

}

impl ArrowLanes {
    /// The calls with no column of their own, side by side at the edge of
    /// their row.
    fn lay_gutter(&mut self, items: &[LaneItem]) {
        let mut rows: BTreeMap<_, Vec<ArrowKey>> = BTreeMap::new();
        for it in items.iter().filter(|it| matches!(it.kind, LaneKind::FnResult)) {
            let origin=self.origins.get(&it.key).copied().unwrap_or(0);
            rows.entry((origin,it.y)).or_default().push(it.key);
        }
        for ((origin,_), mut keys) in rows {
            keys.sort_by_key(|k| (self.early.contains(k), k.0));
            for (i,key) in keys.into_iter().enumerate() {
                self.gutter.insert(key,(origin as f64 + FN_RESULT_LOGO_X + i as f64 * RESULT_SPACE as f64,0));
            }
        }
    }

    /// Keeps what a probing pass draws (`untangle`).
    fn capture(&mut self, d: Drawn, identity: Option<&Identity>) {
        if !self.recording {
            for p in d.pieces.iter().flat_map(|&(a,b)|[a,b]).chain(d.tri.iter().copied()) {
                self.ink.point(identity,p,9);
            }
            for arc in &d.arcs { self.ink.point(identity,arc.center,19); }
            if let Some((x,y))=d.logo {
                self.ink.point(identity,(x+5.0,y-5.0),20);
            }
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

const HOP_RADIUS: f64 = 10.0;

/// Default distance above its dot for a raised call icon (`render_call_on_glyph`).
const RAISED_ICON: i64 = 18;

// render arrow
#[allow(clippy::too_many_arguments)]
fn render_arrow (
    line_number : &usize,
    arrow: &GivenArrow,
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
) {
    match arrow {
        GivenArrow::InitParam { param, id } => render_init_param_arrow(line_number, param, id, output, resource_owners_layout, dots, ctx),
        GivenArrow::Move { from: ResourceTy::Value(ResourceAccessPoint::Function(f)), to: ResourceTy::Caller, .. }
        | GivenArrow::MutableBorrow { from: ResourceTy::Value(ResourceAccessPoint::Function(f)), to: ResourceTy::Caller, .. }
        | GivenArrow::StaticBorrow { from: ResourceTy::Value(ResourceAccessPoint::Function(f)), to: ResourceTy::Caller, .. }
        | GivenArrow::Copy { from: ResourceTy::Value(ResourceAccessPoint::Function(f)), to: ResourceTy::Caller, .. } => render_function_result_arrow(line_number, arrow, f, output, registry, dots, ctx),
        GivenArrow::Move { from, to: ResourceTy::Caller, id, .. }
        | GivenArrow::MutableBorrow { from, to: ResourceTy::Caller, id, .. }
        | GivenArrow::StaticBorrow { from, to: ResourceTy::Caller, id, .. }
        | GivenArrow::Copy { from, to: ResourceTy::Caller, id, .. } => render_return_to_caller_arrow(line_number, arrow, from, id, output, resource_owners_layout, dots, ctx),
        _ => render_generic_arrow(line_number, arrow, output, resource_owners_layout, dots, registry, ctx),
    }
}

/// `render_arrow` for every other event: an arrow from one column to
/// another, or a function logo with its short arrow.
#[allow(clippy::too_many_arguments)]
fn render_generic_arrow(
    line_number : &usize,
    arrow: &GivenArrow,
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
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
    let rv = ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event(event_name)
        .var_party(from, &ctx.column_ids).to_party(to, &ctx.column_ids).row(*line_number)
        .identity(&ctx.arrows.arrow_identity(id)));
    let arrow_length = 20;

    match (from, to, arrow) {
        (ResourceTy::Value(ResourceAccessPoint::Function(from_function)), to_variable, _) => {
            let to_timeline = fetch_timeline(to_variable.hash(), resource_owners_layout, id, &ctx.arrows);
            let x1 = to_timeline.x_val;
            let y1 = column_event_y(to_variable.hash(), id, *line_number, &ctx.arrows);
            dots.note_incoming_arrow(*to_variable.hash(), x1, y1);
            let key = (id, *line_number);
            if ctx.arrows.sign_apart(id, *line_number, y1) {
                if dots.lanes.recording { dots.sign_apart(key, (x1, y1), get_y_axis_pos(*line_number)); return; }
                let &(_, (x, y), _) = dots.lanes.ends.get(&key).expect("sign_apart endpoint recorded");
                let route = dots.lanes.routes.get(&key).cloned().expect("total router guarantees every sign_apart arrow has a route");
                draw_route(&route, &rv, to_variable, output, resource_owners_layout, dots, ctx.arrows.identity.get(&id));
                let sign = FunctionLogoData {
                    x: x - 5, y: y + 5, hash: from_function.hash.to_owned() as u64,
                    rv: ctx.drawing.slot(Rv::new(rv_attrs::FN).event(event_name)
                        .on(Stands::Function, &from_function.name).to_party(to_variable, &ctx.column_ids).row(*line_number)
                        .identity(&ctx.arrows.arrow_identity(id))),
                };
                dots.lanes.placed_signs.push(super::arrow_layout::SignObstacle::beside_fn(sign.x as f64, sign.y as f64));
                dots.lanes.ink.point(ctx.arrows.identity.get(&id),(x as f64,y as f64),20);
                let ink = registry.render("function_logo_template", &sign).unwrap();
                let entry = ensure_owner_entry(output, if to_timeline.is_struct_group { to_timeline.owner as i64 } else { -1 });
                if to_timeline.is_struct_group && to_timeline.is_member { &mut entry.1 } else { &mut entry.0 }.dots.push_str(&ink);
                return;
            }
            let clearance = if head_lands_on_call_icon(&(x1 as f64, y1 as f64), dots) { CALL_ICON_CLEARANCE as i64 } else { 0 };
            let prefer_left = diamond_arm_outer_left(to_variable.hash(), resource_owners_layout, x1, &ctx.arrows) == Some(true);
            let ext = given_lane_extension(to_variable.hash(), x1, !prefer_left, arrow_length + clearance, &ctx.arrows);
            if dots.lanes.recording {
                dots.lanes.record(key, y1, x1 as f64, x1 as f64, LaneKind::Logo);
                dots.lanes.logo_specs.insert(key, (x1 as f64, y1 as f64, !prefer_left, true, (arrow_length + clearance + ext) as f64));
                return;
            }
            let placed = dots.lanes.logos.get(&key).cloned().expect("total router guarantees every incoming fn logo has a route");
            draw_route(&placed.route, &rv, from, output, resource_owners_layout, dots, ctx.arrows.identity.get(&id));
            let function_data = FunctionLogoData {
                x: placed.x.round() as i64,
                y: placed.y_base.round() as i64,
                hash: from_function.hash.to_owned() as u64,
                rv: ctx.drawing.slot(Rv::new(rv_attrs::FN).event(event_name)
                    .on(Stands::Function, &from_function.name).to_party(to_variable, &ctx.column_ids).row(*line_number)
                    .identity(&ctx.arrows.arrow_identity(id))),
            };
            dots.lanes.placed_signs.push(super::arrow_layout::SignObstacle::beside_fn(placed.x, placed.y_base));
            dots.lanes.capture(Drawn { logo: Some((placed.x, placed.y_base)), ..Default::default() }, ctx.arrows.identity.get(&id));
            let entry = ensure_owner_entry(output, if to_timeline.is_struct_group { to_timeline.owner as i64 } else { -1 });
            if to_timeline.is_struct_group && to_timeline.is_member { &mut entry.1 } else { &mut entry.0 }
                .dots.push_str(&registry.render("function_logo_template", &function_data).unwrap());
        }
        (from_variable, ResourceTy::Value(ResourceAccessPoint::Function(_)), GivenArrow::PassByStaticReference { .. })
        | (from_variable, ResourceTy::Value(ResourceAccessPoint::Function(_)), GivenArrow::PassByMutableReference { .. }) => {
            let from_timeline = fetch_timeline(from_variable.hash(), resource_owners_layout, id, &ctx.arrows);
            if dots.lanes.recording { return; }
            dots.add_call(
                from_variable.hash().to_owned() as u64,
                from_timeline.x_val,
                column_event_y(from_variable.hash(), id, *line_number, &ctx.arrows),
                from_timeline,
                id,
                event_name,
                *line_number,
            );
        }
        (from_variable, ResourceTy::Value(ResourceAccessPoint::Function(to_function)), _e) => {
            let from_timeline = fetch_timeline(from_variable.hash(), resource_owners_layout, id, &ctx.arrows);
            let y1 = column_event_y(from_variable.hash(), id, *line_number, &ctx.arrows);
            let cx = from_timeline.x_val;
            let key = (id, *line_number);
            let prefer_right = diamond_arm_outer_left(from_variable.hash(), resource_owners_layout, cx, &ctx.arrows) == Some(false);
            let ext = given_lane_extension(from_variable.hash(), cx, prefer_right, 5 + arrow_length, &ctx.arrows);
            if dots.lanes.recording {
                dots.lanes.record(key, y1, cx as f64, cx as f64, LaneKind::Logo);
                dots.lanes.logo_specs.insert(key, (cx as f64, y1 as f64, prefer_right, false, (arrow_length + ext) as f64));
                return;
            }
            let placed = dots.lanes.logos.get(&key).cloned().expect("total router guarantees every outgoing fn logo has a route");
            draw_route(&placed.route, &rv, from_variable, output, resource_owners_layout, dots, ctx.arrows.identity.get(&id));
            let function_data = FunctionLogoData {
                x: placed.x.round() as i64,
                y: placed.y_base.round() as i64,
                hash: to_function.hash.to_owned() as u64,
                rv: ctx.drawing.slot(Rv::new(rv_attrs::FN).event(event_name)
                    .var_party(from_variable, &ctx.column_ids).to(Stands::Function, &to_function.name).row(*line_number)
                    .identity(&ctx.arrows.arrow_identity(id))),
            };
            dots.lanes.placed_signs.push(super::arrow_layout::SignObstacle::beside_fn(placed.x, placed.y_base));
            dots.lanes.capture(Drawn { logo: Some((placed.x, placed.y_base)), ..Default::default() }, ctx.arrows.identity.get(&id));
            let entry = ensure_owner_entry(output, if from_timeline.is_struct_group { from_timeline.owner as i64 } else { -1 });
            if from_timeline.is_struct_group && from_timeline.is_member { &mut entry.1 } else { &mut entry.0 }
                .dots.push_str(&registry.render("function_logo_template", &function_data).unwrap());
        }
        (from_variable, to_variable, _) => {
            plan_variable_arrow(line_number, arrow, from_variable, to_variable, &rv, output, resource_owners_layout, dots, &ctx.arrows);
        }
    }
}

/// `render_arrow` for an owned function parameter's init (see the comment
/// in `render_arrow`): the L-shaped arrow from outside the scope.
#[allow(clippy::too_many_arguments)]
fn render_init_param_arrow(line_number: &usize, param: &ResourceAccessPoint, id: &usize, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, resource_owners_layout: &BTreeMap<u64, TimelineColumnData>, dots: &mut DotLayer, ctx: &RenderCtx) {
        // Only an incoming argument passage can request this
        // arrow. A reference is passed by the caller too.
        debug_assert!(!param.is_static());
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
        let pieces = vec![((bend_x, top_y), (bend_x, cy)), ((bend_x, cy), (head_x, head_y))];
        let pa = super::arrow_layout::PlacedArrow::from_fixed(pieces.clone(), [bot_v1, bot_v2, bot_v3], (bend_x, top_y), (cx, cy));
        if dots.lanes.recording { dots.lanes.fixed_arrows.push(pa); return; }
        dots.lanes.placed_arrows.push(pa);

        // Reuses the regular arrow_template shape (one polygon
        // for the head) but emitted inline because we already
        // have ArrowData populated and assembling the template
        // is overkill for one site.
        let rv = ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event("init_ref_param")
            .on(Stands::Caller, "caller").to_for(*param.hash(), param.name(), &ctx.column_ids).row(*line_number).identity(&ctx.arrows.arrow_identity(*id)));
        dots.lanes.capture(Drawn {
            pieces: vec![((bend_x, top_y), (bend_x, cy)), ((bend_x, cy), (head_x, head_y))],
            tri: vec![bot_v1, bot_v2, bot_v3], logo: None, arcs: Vec::new(), 
        }, ctx.arrows.identity.get(id));
        let rendered = format!(
            "        <g class=\"tooltip-trigger\" data-rv-hover=\"\"{rv}>\n\
                \x20           <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{polyline_pts}\" style=\"fill: none;\"/>\n\
                \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
                \x20       </g>\n",
            bot_v1.0, bot_v1.1, bot_v2.0, bot_v2.1, bot_v3.0, bot_v3.1,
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
fn render_function_result_arrow(line_number: &usize, arrow: &GivenArrow, f: &crate::data::Function, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, registry: &Handlebars, dots: &mut DotLayer, ctx: &RenderCtx) {
        let row_y = get_y_axis_pos(*line_number) as f64;
        let id = arrow.id();
        let key = (id, *line_number);
        dots.lanes.record(key, row_y as i64, FN_RESULT_LOGO_X - 2.0, FN_RESULT_BEND_X + 6.0, LaneKind::FnResult);
        if dots.lanes.recording {
            dots.lanes.origins.insert(key,ctx.bands.gutter(&ctx.arrows.arrow_identity(id)));
            dots.lanes.fn_result_logos.insert(key);
            return;
        }
        let (logo_x, y, bend_x) = dots.lanes.gutter.get(&key).map_or((FN_RESULT_LOGO_X, row_y, FN_RESULT_BEND_X), |&(x, d)| (x, row_y + d as f64, x + FN_RESULT_BEND_X - FN_RESULT_LOGO_X));
        let source_x = logo_x + 16.0;
        let head_end_y = y - 6.0;
        let tip: f64 = 12.75;
        let ev = rv_attrs::given_arrow_event_name(arrow);
        let rv = ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event(ev).on(Stands::Function, &f.name).to(Stands::Caller, "caller").row(*line_number)
            .identity(&ctx.arrows.arrow_identity(id)));
        let rendered = format!(
            "        <g class=\"tooltip-trigger\" data-rv-hover=\"\"{rv}>\n\
                \x20           <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{source_x} {y} {bend_x} {y} {bend_x} {head_end_y}\" style=\"fill: none;\"/>\n\
                \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
                \x20       </g>\n",
            bend_x - 6.0, head_end_y, bend_x, head_end_y - tip, bend_x + 6.0, head_end_y,
        );
        let logo = FunctionLogoData {
            x: logo_x as i64,
            y: y as i64 + 5,
            hash: f.hash as u64,
            rv: ctx.drawing.slot(Rv::new(rv_attrs::FN).event(ev).on(Stands::Function, &f.name).to(Stands::Caller, "caller").row(*line_number)
                .identity(&ctx.arrows.arrow_identity(id))),
        };
        let pcs = vec![((source_x, y), (bend_x, y)), ((bend_x, y), (bend_x, head_end_y))];
        let tri = [(bend_x - 6.0, head_end_y), (bend_x, head_end_y - tip), (bend_x + 6.0, head_end_y)];
        dots.lanes.placed_arrows.push(super::arrow_layout::PlacedArrow::from_fixed(pcs.clone(), tri, (source_x, y), tri[1]));
        dots.lanes.placed_signs.push(super::arrow_layout::SignObstacle::beside_fn(logo_x, y + 5.0));
        dots.lanes.capture(Drawn { pieces: pcs, tri: tri.to_vec(), logo: None, arcs: Vec::new() }, ctx.arrows.identity.get(&id));
        dots.lanes.capture(Drawn { logo: Some((logo.x as f64, logo.y as f64)), ..Default::default() }, ctx.arrows.identity.get(&id));
        let out = &mut output.get_mut(&-1).unwrap().0;
        out.arrows.push_str(&rendered);
        out.dots.push_str(&registry.render("function_logo_template", &logo).unwrap());
}

/// `render_arrow` for a Move/Copy out to the caller (a function's tail
/// expression): the verified L on the dot's clear side.
#[allow(clippy::too_many_arguments)]
fn render_return_to_caller_arrow(line_number: &usize, arrow: &GivenArrow, from: &ResourceTy, id: &usize, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, resource_owners_layout: &BTreeMap<u64, TimelineColumnData>, dots: &mut DotLayer, ctx: &RenderCtx) {
        let Some(rap) = from.extract_rap() else { return };
        let timeline = fetch_timeline(rap.hash(), resource_owners_layout, *id, &ctx.arrows);
        let cx = timeline.x_val as f64;
        let cy = column_event_y(rap.hash(), *id, *line_number, &ctx.arrows) as f64;
        let key = (*id, *line_number);
        if dots.lanes.recording {
            dots.lanes.corner_dots.insert(key, (cx, cy));
            dots.lanes.record(key, cy as i64, cx, cx, LaneKind::CallerL);
            return;
        }
        let route = dots.lanes.caller_routes.get(&key).cloned().expect("total router guarantees every return-to-caller arrow has a route");
        let ev = rv_attrs::given_arrow_event_name(arrow);
        let rv = ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event(ev)
            .var_for(*rap.hash(), rap.name(), &ctx.column_ids).to(Stands::Caller, "caller").row(*line_number).identity(&ctx.arrows.arrow_identity(*id)));
        draw_route(&route, &rv, from, output, resource_owners_layout, dots, ctx.arrows.identity.get(id));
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

/// Emits a variable-to-variable arrow using its verified `Route` (or records endpoints in Pass 1).
#[allow(clippy::too_many_arguments)]
fn plan_variable_arrow(line_number: &usize, arrow: &GivenArrow, from_variable: &ResourceTy, to_variable: &ResourceTy, rv: &str, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, resource_owners_layout: &BTreeMap<u64, TimelineColumnData>, dots: &mut DotLayer, arrows: &ArrowPass) {
    let id = arrow.id();
    let from_timeline = fetch_timeline(from_variable.hash(), resource_owners_layout, id, arrows);
    let to_timeline = fetch_timeline(to_variable.hash(), resource_owners_layout, id, arrows);
    let (x1, x2) = (to_timeline.x_val, from_timeline.x_val);
    let (y1, y2) = (column_event_y(to_variable.hash(), id, *line_number, arrows), column_event_y(from_variable.hash(), id, *line_number, arrows));
    if (x1, y1) != (x2, y2) {
        dots.note_incoming_arrow(*to_variable.hash(), x1, y1);
        dots.note_outgoing_arrow(x2, y2);
    }
    let key = (id, *line_number);
    if dots.lanes.recording {
        dots.lanes.ends.insert(key, ((x1, y1), (x2, y2), get_y_axis_pos(*line_number)));
    } else {
        let route = dots.lanes.routes.get(&key).cloned().expect("total router guarantees every variable arrow has a route");
        draw_route(&route, rv, from_variable, output, resource_owners_layout, dots, arrows.identity.get(&id));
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
    render_all_arrows(&mut scratch, resource_owners_layout, dots, registry, ctx);
    // (From the compiler's graph every dot stands by now: the arrows are laid
    // out once, and drawn.)
    dots.lay_out(true, &ctx.code);
    render_all_arrows(output, resource_owners_layout, dots, registry, ctx);
}

fn render_all_arrows(
    out: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    resource_owners_layout: &BTreeMap<u64, TimelineColumnData>,
    dots: &mut DotLayer,
    registry: &Handlebars,
    ctx: &RenderCtx,
) {
    for (line_number, arrow) in &ctx.arrows.events {
        render_arrow(line_number, arrow, out, resource_owners_layout, dots, registry, ctx);
    }
    for mark in &ctx.arrows.own_marks {
        render_own_mark(mark, out, dots, ctx);
    }
}

/// A way to the caller that no column shows, in the gutter on its row as a
/// call's result handed to the caller is (`render_function_result_arrow`),
/// sharing its slots: the L up to the caller with no column or ƒ at its start.
fn render_own_mark(mark: &OwnMark, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, dots: &mut DotLayer, ctx: &RenderCtx) {
    let row_y = get_y_axis_pos(mark.row) as f64;
    let key = (mark.id, mark.row);
    dots.lanes.record(key, row_y as i64, FN_RESULT_LOGO_X - 2.0, FN_RESULT_BEND_X + 6.0, LaneKind::FnResult);
    if mark.early { dots.lanes.early.insert(key); }
    if dots.lanes.recording {
        dots.lanes.origins.insert(key,ctx.bands.gutter(&mark.identity));
        return;
    }
    let (logo_x, y) = dots.lanes.gutter.get(&key).map_or((FN_RESULT_LOGO_X, row_y), |&(x, d)| (x, row_y + d as f64));
    let bend_x = logo_x + FN_RESULT_BEND_X - FN_RESULT_LOGO_X;
    let source_x = logo_x + 4.0;
    let head_end_y = y - 6.0;
    let tip: f64 = 12.75;
    let rv = ctx.drawing.slot(Rv::new(rv_attrs::ARROW).event("return").on(Stands::Returned, "return").to(Stands::Caller, "caller").row(mark.row).identity(&mark.identity));
    let rendered = format!(
        "        <g class=\"tooltip-trigger\" data-rv-hover=\"\"{rv}>\n\
            \x20           <polyline class=\"arrow-shaft\" stroke-width=\"5px\" points=\"{source_x} {y} {bend_x} {y} {bend_x} {head_end_y}\" style=\"fill: none;\"/>\n\
            \x20           <polygon points=\"{},{} {},{} {},{}\" class=\"arrow-head\"/>\n\
            \x20       </g>\n",
        bend_x - 6.0, head_end_y, bend_x, head_end_y - tip, bend_x + 6.0, head_end_y,
    );
    let pcs = vec![((source_x, y), (bend_x, y)), ((bend_x, y), (bend_x, head_end_y))];
    let tri = [(bend_x - 6.0, head_end_y), (bend_x, head_end_y - tip), (bend_x + 6.0, head_end_y)];
    dots.lanes.placed_arrows.push(super::arrow_layout::PlacedArrow::from_fixed(pcs.clone(), tri, (source_x, y), tri[1]));
    dots.lanes.capture(Drawn { pieces: pcs, tri: tri.to_vec(), logo: None, arcs: Vec::new() }, Some(&mark.identity));
    output.get_mut(&-1).unwrap().0.arrows.push_str(&rendered);
}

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
            x: left,
            y,
            w: right - left,
            h: 30,
        };
        ensure_owner_entry(output,*owner).1.arrows.push_str(&registry.render("box_template", &box_data).unwrap());
    }
}
