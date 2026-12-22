//! A column from the control-flow graph (`facts::graph_lines`): its strokes,
//! its dots, and what the arrows need to find the dots. Nothing here decides
//! what is drawn; that is said by the pieces and dots alone.
use super::*;
use crate::facts::graph_lines::lines::{seen, NOTHING};
use crate::facts::graph_lines::marks::{Lines, Shown};
use crate::facts::marks::{Mark, MarkKind, Shows};
use crate::facts::graph_lines::strokes::{brackets, strokes, Brush, Stroke};
use crate::svg_generator::data::LineState;

type Xy = (f64, f64);

/// How far from its middle each side of a hollow line lies.
const SIDE: f64 = 1.75;

fn points(p: &[Xy]) -> String { p.iter().map(|(x, y)| format!("{x},{y}")).collect::<Vec<_>>().join(" ") }

/// The same line, `by` to its left (seen along it), its corners joined.
fn beside(p: &[Xy], by: f64) -> Vec<Xy> {
    let unit = |a: Xy, b: Xy| { let (x, y) = (b.0 - a.0, b.1 - a.1); let l = x.hypot(y).max(1e-9); (x / l, y / l) };
    (0..p.len()).map(|i| {
        let before = (i > 0).then(|| unit(p[i - 1], p[i]));
        let after = (i + 1 < p.len()).then(|| unit(p[i], p[i + 1]));
        let (a, b) = (before.or(after).unwrap_or((0.0, 1.0)), after.or(before).unwrap_or((0.0, 1.0)));
        // Along the bisector, as far as both sides stay `by` away.
        let (n, m) = ((-a.1, a.0), (-b.1, b.0));
        let half = (n.0 + m.0, n.1 + m.1);
        let far = by / (1.0 + n.0 * m.0 + n.1 * m.1).max(0.2);
        let at = (p[i].0 - half.0 * far, p[i].1 - half.1 * far);
        ((at.0 * 100.0).round() / 100.0, (at.1 * 100.0).round() / 100.0)
    }).collect()
}

/// The words of `data-rv-state` for a stroke.
fn state(mark: &Mark) -> State {
    let Some(shown) = mark.state else { return State::FullPrivilege { s: LineState::Full } };
    let s = if shown.waits { LineState::Gray } else { LineState::Full };
    match shown.shows {
        Shows::All => State::FullPrivilege { s },
        Shows::ReadOnly => State::PartialPrivilege { s },
        Shows::Lent => State::RevokedPrivilege,
        _ => State::FullPrivilege { s: LineState::Uninit },
    }
}

/// A stroke's element. The whole of it is one target for the pointer.
fn paint(s: &Stroke, hash: u64, rv: &str) -> String {
    let dash = |d: &str| if d.is_empty() { String::new() } else { format!(" stroke-dasharray: {d};") };
    let waits = if s.waits { "9 5" } else { "" };
    let line = |class: &str, p: &[Xy], dash: String| format!("<polyline data-hash=\"{hash}\" class=\"{class}\" points=\"{}\" style=\"fill: none; stroke-linejoin: round;{dash}\"/>", points(p));
    let ink = match s.brush {
        Brush::Solid => line("solid", &s.points, dash(waits)),
        Brush::Hollow => [-SIDE, SIDE].map(|by| line("hollow", &beside(&s.points, by), dash(waits))).concat(),
        Brush::Lent => line("lent", &s.points, String::new()),
        Brush::Part => line("part", &s.points, String::new()),
        Brush::Unusable => line("part", &s.points, dash("4 4")),
    };
    let dim = if s.dim { " opacity=\"0.4\"" } else { "" };
    format!("        <g class=\"tooltip-trigger\" data-tooltip-text=\"\"{rv}{dim}>{ink}<polyline points=\"{}\" style=\"fill: none; stroke: transparent; stroke-width: 7px; pointer-events: stroke;\"/></g>\n", points(&s.points))
}

/// A dot's events by the names the page uses.
fn events(what: &BTreeSet<String>, owns: bool) -> Vec<&'static str> {
    what.iter().filter_map(|w| Some(match w.as_str() {
        "param" => "parameter",
        "init" | "change" => "acquire",
        "move" | "part" => rv_attrs::MOVE,
        "copy" => "duplicate",
        "borrow" => "borrow",
        "use" => "use",
        "test" => "test",
        "drop" if owns => "owner_go_out_of_scope",
        "scope" | "drop" => if owns { "owner_go_out_of_scope" } else { "ref_go_out_of_scope" },
        "never" => "diverges",
        _ => return None,
    })).collect::<BTreeSet<_>>().into_iter().collect()
}

/// Draws the columns of every body and says where their dots are.
pub(super) fn draw(rs: &mut RenderState<'_>) {
    for body in rs.bodies {
        for c in &body.graph.columns { column(rs, body, &body.graph, c); }
    }
}

fn column(rs: &mut RenderState<'_>, body: &SingleBody, lines: &Lines, c: &Shown) {
    let d = &c.drawn;
    let Some(data) = rs.layout.get(&d.hash) else { return };
    if d.pieces.is_empty() && d.dots.is_empty() { return; }
    let (hash, index) = (d.hash, body.function.body.index);
    // (A row the author hid has no place: its marks stand on the next one.)
    let place = |row: usize| rs.display.range(ModelRow(row)..).next().or_else(|| rs.display.range(..ModelRow(row)).next_back()).map(|(_, &SvgRow(r))| r).unwrap_or(1);
    let y = |row: usize| get_y_axis_pos(place(row)) as f64;
    let x = |lane: usize| (data.x_val + lane as i64 * layout::BRANCH_WEIGHT) as f64;
    let owner_key = if data.is_struct_group { data.owner as i64 } else { -1 };
    let is_member = data.is_struct_group && data.is_member;
    let owns = d.reference == "own";

    let name = &d.name;
    let mut ink = String::new();
    for s in strokes(d, &x, &y) {
        let mark = c.lines[s.of.0][s.of.1].clone();
        let kind = if d.pieces[s.of.0].lane > 0 { rv_attrs::BRANCH_LINE } else { rv_attrs::LINE };
        let rv = rs.rctx.drawing.slot(Rv::new(kind).state(&state(&mark)).var_for(hash, name, &rs.rctx.column_ids).rows(place(s.rows.0), place(s.rows.1)).standing_for(Some(mark)));
        ink.push_str(&paint(&s, hash, &rv));
        rs.strokes.extend(s.points.windows(2).map(|w| (w[0], w[1])));
    }
    let mut rails = String::new();
    for b in brackets(d, &x, &y) {
        let [p, q, r, s] = b.points;
        let first = d.pieces.iter().position(|p| d.rows[&p.from] == b.rows.0 && seen(&p.state) != NOTHING).unwrap_or(0);
        let Some(mark) = c.lines.get(first).and_then(|l| l.first()) else { continue };
        let mark = Mark { kind: MarkKind::Bracket, rows: Some((ModelRow(b.rows.0), ModelRow(b.rows.1))), ..mark.clone() };
        let rv = rs.rctx.drawing.slot(Rv::new(rv_attrs::BRACKET).state(&State::PartialPrivilege { s: LineState::Full }).var_for(hash, name, &rs.rctx.column_ids).rows(place(b.rows.0), place(b.rows.1)).standing_for(Some(mark)));
        let (class, dash) = if b.dashed { ("staticref", " stroke-dasharray=\"3\"") } else { ("mutref", "") };
        rails.push_str(&format!("        <path data-hash=\"{hash}\" class=\"{class} tooltip-trigger\" style=\"fill: transparent; stroke-width: 2px; pointer-events: all;\"{dash} d=\"M {} {} L {} {} V {} L {} {}\" data-tooltip-text=\"\"{rv}/>\n", p.0, p.1, q.0, q.1, r.1, s.0, s.1));
        rs.painted.brackets.extend([(p, q), (r, s)]);
    }
    // A tick: a way ends at this dot, and the line of the others goes on.
    let mut ticks = String::new();
    for dot in d.dots.iter().filter(|dot| dot.spur) {
        let (cx, cy) = (x(dot.lane), y(dot.row));
        ticks.push_str(&format!("        <path data-hash=\"{hash}\" class=\"tick\" d=\"M {cx} {cy} h 11 m 0 -5 v 10\" style=\"fill: none; stroke-width: 2px; pointer-events: none;\"/>\n"));
    }
    if !rs.plan_only {
        let entry = ensure_owner_entry(rs.output, owner_key);
        let panel = if is_member { &mut entry.1 } else { &mut entry.0 };
        panel.timelines.push_str(&ink);
        panel.timelines.push_str(&ticks);
        panel.ref_line.push_str(&rails);
    }
    rs.col_lanes.entry(hash).or_default().extend((0..d.lanes).map(|l| x(l) as i64));
    rs.arrow_lanes.entry(hash).or_default().extend((0..d.lanes).map(|l| x(l) as i64));

    let model = body.model.column_place(rs.vd.column_places.get(&hash).map_or(&[], Vec::as_slice), rs.vd.synthetic_places.get(&hash)).map(|(p, _)| p);
    for (dot, (mark, at)) in d.dots.iter().zip(&c.dots) {
        let (cx, cy) = (x(dot.lane) as i64, y(dot.row) as i64);
        rs.bottom = rs.bottom.max(cy + 5);
        if let Some(p) = model { rs.col_dots.entry((index, DotColumn(p.place_ix, hash), cy)).or_default().push((cx, cy)); }
        let identity = MarkIdentity { effects: mark.events.clone(), ..Default::default() };
        rs.pending_dots.push(SingleDot {
            staged_stem: None, exit_spur: false, exit_junction: None, projected_access: false,
            body: index, locals: model.map(|p| p.locals.clone()).unwrap_or_default(), at: at.clone(),
            hash, x: cx, y: cy, owner_key, is_member, var: name.clone(), row: place(dot.row),
            events: events(&dot.what, owns), lines: Vec::new(), keys: Vec::new(), metas: Vec::new(),
            drop: d.needs_drop && dot.what.contains("drop"), notes: Vec::new(), dead: dot.unrun,
            stated_ends: Vec::new(), exit_conditions: BTreeMap::new(), identity, drops: Vec::new(), contract_mark: None,
            mark: Some(mark.clone()),
        });
    }
    // Where each point of the compiler's graph is on this column: on the dot
    // that stands for its instruction, else on the row's.
    let Some(p) = model else { return };
    let sites = rs.site_dots.entry((index, DotColumn(p.place_ix, hash))).or_default();
    let row_of = |l: Location| lines.rows.get(&l).copied();
    for site in body.model.sites.of_place(p.place_ix) {
        let Some(l) = site_location(&body.model, site.id) else { continue };
        let own = d.dots.iter().zip(&c.dots).filter(|(_, (_, at))| at.contains(&l)).map(|(dot, _)| (dot, 0u8));
        let same = d.dots.iter().filter(|dot| row_of(l) == Some(dot.row)).map(|dot| (dot, 2u8));
        for (dot, tier) in own.chain(same) {
            let at = sites.entry(site.id).or_default();
            let (cx, cy) = (x(dot.lane) as i64, y(dot.row) as i64);
            if !at.iter().any(|q| (q.0, q.1) == (cx, cy) && q.3 <= tier) { at.push((cx, cy, cy, tier)); }
        }
    }
}
