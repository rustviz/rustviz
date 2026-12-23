//! A column from the control-flow graph (`facts::graph_lines`): its strokes,
//! its dots, and what the arrows need to find the dots. Nothing here decides
//! what is drawn; that is said by the pieces and dots alone.
use super::*;
use crate::facts::graph_lines::lines::{seen, Falls, NOTHING};
use crate::facts::graph_lines::marks::{Dot, Lines, Shown};
use crate::svg_generator::svg_frontend::statement::LogoNote;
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
        Brush::Hollow | Brush::Unusable => {
            let dashes = if s.brush == Brush::Hollow { waits } else { "4 4" };
            [-SIDE, SIDE].map(|by| line("hollow", &beside(&s.points, by), dash(dashes))).concat()
        }
        Brush::Lent => line("lent", &s.points, String::new()),
        Brush::Part => line("part", &s.points, String::new()),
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
        "scope" | "drop" | "drop-if" => if owns { "owner_go_out_of_scope" } else { "ref_go_out_of_scope" },
        "never" => "diverges",
        _ => return None,
    })).collect::<BTreeSet<_>>().into_iter().collect()
}

/// Draws the columns of every body and says where their dots are.
pub(super) fn draw(rs: &mut RenderState<'_>) {
    for body in rs.bodies {
        for (n, c) in body.graph.columns.iter().enumerate() { column(rs, body, &body.graph, n, c); }
    }
}

fn column(rs: &mut RenderState<'_>, body: &SingleBody, lines: &Lines, n: usize, c: &Shown) {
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
        let d = format!("M {} {} L {} {} V {} L {} {}", p.0, p.1, q.0, q.1, r.1, s.0, s.1);
        // (Inside it is the line it belongs to, with a text of its own.)
        rails.push_str(&format!("        <g class=\"tooltip-trigger\" data-tooltip-text=\"\"{rv}><path data-hash=\"{hash}\" class=\"{class}\" style=\"fill: none; stroke-width: 2px;\"{dash} d=\"{d}\"/><path d=\"{d}\" style=\"fill: none; stroke: transparent; stroke-width: 7px; pointer-events: stroke;\"/></g>\n"));
        rs.painted.brackets.extend([(p, q), (r, s)]);
    }
    rs.painted.ticks.extend(d.dots.iter().filter(|dot| dot.spur).map(|dot| Tick {
        hash, owner_key, is_member, at: (x(dot.lane), y(dot.row)), drops: dot.tick_falls == Falls::Always }));
    if !rs.plan_only {
        let entry = ensure_owner_entry(rs.output, owner_key);
        let panel = if is_member { &mut entry.1 } else { &mut entry.0 };
        panel.timelines.push_str(&ink);
        panel.ref_line.push_str(&rails);
    }
    rs.col_lanes.entry(hash).or_default().extend((0..d.lanes).map(|l| x(l) as i64));
    rs.arrow_lanes.entry(hash).or_default().extend((0..d.lanes).map(|l| x(l) as i64));

    let model = body.model.column_place(rs.vd.column_places.get(&hash).map_or(&[], Vec::as_slice), rs.vd.synthetic_places.get(&hash)).map(|(p, _)| p);
    for (k, (dot, Dot { mark, does, gets, back, .. })) in d.dots.iter().zip(&c.dots).enumerate() {
        let (cx, cy) = (x(dot.lane) as i64, y(dot.row) as i64);
        rs.tips.insert((index, n, k), (place(dot.row), cx, cy));
        rs.bottom = rs.bottom.max(cy + 5);
        if let Some(p) = model { rs.col_dots.entry((index, DotColumn(p.place_ix, hash), cy)).or_default().push((cx, cy)); }
        if let Some(p) = model { rs.doers.entry((index, DotColumn(p.place_ix, hash))).or_default()
            .extend([(does, Does::Something), (gets, Does::Gets), (back, Does::GetsBack)].into_iter().flat_map(|(all, what)| all.iter().map(move |&l| (l, cx, cy, what)))); }
        let identity = MarkIdentity { effects: mark.events.clone(), ..Default::default() };
        rs.pending_dots.push(SingleDot {
            staged_stem: None, exit_spur: false, exit_junction: None, projected_access: false,
            body: index, locals: model.map(|p| p.locals.clone()).unwrap_or_default(), at: does.clone(),
            hash, x: cx, y: cy, owner_key, is_member, var: name.clone(), row: place(dot.row),
            events: events(&dot.what, owns), lines: Vec::new(), keys: Vec::new(), metas: Vec::new(),
            drop: dot.falls == Falls::Always, notes: Vec::new(), dead: dot.unrun,
            identity,
            mark: Some(mark.clone()),
        });
    }
    // Where each point of the compiler's graph is on this column: on the dot
    // that stands for its instruction, else on the row's.
    let Some(p) = model else { return };
    let sites = rs.site_dots.entry((index, DotColumn(p.place_ix, hash))).or_insert_with(|| ColumnDots { place: p.place_ix, at: BTreeMap::new(), acting: vec![] });
    let (mut on, mut in_row): (BTreeMap<Location, Vec<_>>, BTreeMap<usize, Vec<_>>) = Default::default();
    for (dot, m) in d.dots.iter().zip(&c.dots) {
        for l in &m.on { on.entry(*l).or_default().push((dot, if m.does.contains(l) { 0u8 } else { 1 })); }
        in_row.entry(dot.row).or_default().push((dot, 2u8));
    }
    let mut looked = None;
    for site in body.model.sites.of_place(p.place_ix) {
        let Some(l) = site_location(&body.model, site.id) else { continue };
        if looked != Some(l) && !sites.at.contains_key(&l) {
            let mut at: Vec<(i64, i64, i64, u8)> = vec![];
            for &(dot, tier) in on.get(&l).into_iter().chain(lines.rows.get(&l).and_then(|r| in_row.get(r))).flatten() {
                let (cx, cy) = (x(dot.lane) as i64, y(dot.row) as i64);
                if !at.iter().any(|q| (q.0, q.1) == (cx, cy) && q.3 <= tier) { at.push((cx, cy, cy, tier)); }
            }
            if !at.is_empty() { sites.at.insert(l, at); }
        }
        looked = Some(l);
        if !site.effects.is_empty() || matches!(site.origin, SiteOrigin::Effect { .. }) { sites.acting.push(site.id); }
    }
}

/// The ways out that no column shows: a value no column ever holds, or what a
/// failing `?` hands on, goes to the caller. One sign at the edge of a row,
/// unless an arrow of the row goes there. (A call that touches no variable has
/// no sign.)
pub(super) fn ways_out(rs: &mut RenderState<'_>, arrows: &ModelArrows, notes: &mut BTreeMap<usize, Vec<LogoNote>>) {
    use crate::facts::exits::{ExitKind, ExitTarget};
    use crate::svg_generator::svg_frontend::statement::{OwnMark, OwnMarkKind, OWN_MARK_BASE};
    for body in rs.bodies.iter().filter(|b| b.is_fn) {
        let ix = body.function.body.index;
        let mut out: BTreeMap<usize, (MarkIdentity, bool)> = BTreeMap::new();
        for t in body.model.transfers.iter().filter(|t| t.returned && t.input.is_none() && t.column.is_empty() && t.input_column.is_none()) {
            let (identity, _) = out.entry(t.row).or_default();
            for e in &t.proof.effects { identity.effect(e.clone()); }
        }
        // (`Ok(x + y)`: built here, from what no variable holds. A closure on
        // one line of a function gives nothing at the function's edge.)
        let within = |b: &SingleBody| b.function.body != body.function.body && b.fn_line <= body.fn_line && body.closing_line <= b.closing_line;
        let aside = body.fn_line == body.closing_line && rs.bodies.iter().any(within);
        for at in body.gives.iter().filter(|_| !aside).filter(|at| !arrows.to_caller.contains(&(ix, **at))) {
            if let Some(&row) = body.graph.rows.get(at) { out.entry(row).or_default(); }
        }
        for e in body.model.exit_points.iter().filter(|e| e.kind == ExitKind::Try && e.target == ExitTarget::Return && !e.departure.is_empty()) {
            // (On the row of the `?`, not on the first one of what it looks at.)
            let row = e.departure.iter().filter_map(|(from, _)| body.graph.rows.get(from)).copied().max().unwrap_or(0).max(e.written.0);
            out.entry(row).or_insert_with(|| (MarkIdentity::default(), true));
        }
        for (model_row, (identity, fails)) in out {
            let Some(&SvgRow(row)) = rs.display.get(&ModelRow(model_row)) else { continue };
            if arrows.caller_rows.contains(&(ix, row)) { continue; }
            // (A closure's way out on the row of its function's: one sign.)
            if let Some((.., have)) = rs.own_marks.iter_mut().find(|(_, _, _, m, _)| m.row == row) { have.extend(&identity); continue; }
            let id = OWN_MARK_BASE + rs.own_marks.len();
            let text = if fails { "When ? fails, it returns to the caller" } else { "The value goes to the caller" };
            notes.entry(id).or_default().push(LogoNote { text: text.to_owned(), off_row: false, tokens: Vec::new(), sentence: true });
            rs.own_marks.push((ix, None, model_row, OwnMark { id, row, kind: OwnMarkKind::Return, identity: Identity::default() }, identity));
        }
    }
}
