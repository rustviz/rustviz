//! A column from the control-flow graph (`facts::graph_lines`): its strokes,
//! its dots, and what the arrows need to find the dots. Nothing here decides
//! what is drawn; that is said by the pieces and dots alone.
use super::*;
use crate::facts::graph_lines::lines::{seen, Falls, NOTHING};
use crate::facts::graph_lines::marks::{Dot, Lines, Shown};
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
    for (dot, Dot { mark, does, .. }) in d.dots.iter().zip(&c.dots) {
        let (cx, cy) = (x(dot.lane) as i64, y(dot.row) as i64);
        rs.bottom = rs.bottom.max(cy + 5);
        if let Some(p) = model { rs.col_dots.entry((index, DotColumn(p.place_ix, hash), cy)).or_default().push((cx, cy)); }
        if let Some(p) = model { rs.doers.entry((index, DotColumn(p.place_ix, hash))).or_default().extend(does.iter().map(|&l| (l, cx, cy))); }
        let identity = MarkIdentity { effects: mark.events.clone(), ..Default::default() };
        rs.pending_dots.push(SingleDot {
            staged_stem: None, exit_spur: false, exit_junction: None, projected_access: false,
            body: index, locals: model.map(|p| p.locals.clone()).unwrap_or_default(), at: does.clone(),
            hash, x: cx, y: cy, owner_key, is_member, var: name.clone(), row: place(dot.row),
            events: events(&dot.what, owns), lines: Vec::new(), keys: Vec::new(), metas: Vec::new(),
            drop: dot.falls == Falls::Always, notes: Vec::new(), dead: dot.unrun,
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
        let own = d.dots.iter().zip(&c.dots).filter(|(_, m)| m.on.contains(&l)).map(|(dot, m)| (dot, if m.does.contains(&l) { 0u8 } else { 1 }));
        let same = d.dots.iter().filter(|dot| row_of(l) == Some(dot.row)).map(|dot| (dot, 2u8));
        for (dot, tier) in own.chain(same) {
            let at = sites.entry(site.id).or_default();
            let (cx, cy) = (x(dot.lane) as i64, y(dot.row) as i64);
            if !at.iter().any(|q| (q.0, q.1) == (cx, cy) && q.3 <= tier) { at.push((cx, cy, cy, tier)); }
        }
    }
}

/// An arrow is on the row its ends stand on, whatever row its event has.
pub(super) fn settle(arrows: &mut ModelArrows) {
    // (Two of one kind between the same two dots, one of them with no event of
    // its own: that says again what the other says.)
    let ends = |(row, e): &(usize, GivenArrow)| arrows.ends.range((e.id(), 0)..=(e.id(), u64::MAX)).map(|(k, x)| (k.1, *x, arrows.end_ys.get(k).copied().unwrap_or(get_y_axis_pos(*row)))).collect::<Vec<_>>();
    let same = |a: &(usize, GivenArrow), b: &(usize, GivenArrow)| {
        let name = |e: &GivenArrow| { let (f, t) = e.endpoints(); (rv_attrs::given_arrow_event_name(e), rv_attrs::party_name(f).to_string(), rv_attrs::party_name(t).to_string()) };
        name(&a.1) == name(&b.1) && !ends(a).is_empty() && ends(a) == ends(b)
    };
    let bare = |e: &GivenArrow| arrows.identities.get(&e.id()).is_none_or(|i| i.effect_tokens().is_empty());
    let twice: BTreeSet<usize> = arrows.events.iter().filter(|a| bare(&a.1) && arrows.events.iter().any(|b| a.1.id() != b.1.id() && same(a, b) && (!bare(&b.1) || b.1.id() < a.1.id()))).map(|a| a.1.id()).collect();
    // One lending is one arrow. A pattern can borrow twice for one name: the
    // value it tests, and in the arm the part it names. The second says it;
    // and what a part says at its end, its whole needn't.
    let kind = |e: &GivenArrow| rv_attrs::given_arrow_event_name(e);
    let names = |e: &GivenArrow| { let (f, t) = e.endpoints(); (rv_attrs::party_name(f).to_string(), rv_attrs::party_name(t).to_string()) };
    let end = |e: &(usize, GivenArrow), of: &ResourceTy| of.extract_rap().and_then(|r| ends(e).into_iter().find(|x| x.0 == *r.hash())).map(|x| (x.1, x.2));
    let part = |part: &str, whole: &str| part.strip_prefix(whole).is_some_and(|r| r.starts_with('.'));
    let again: BTreeSet<usize> = arrows.events.iter().filter(|a| {
        let (from, to) = a.1.endpoints();
        let ((f, t), (tail, head)) = (names(&a.1), (end(a, from), end(a, to)));
        if tail.is_none() || head.is_none() { return false; }
        arrows.events.iter().filter(|b| b.1.id() != a.1.id() && kind(&b.1) == kind(&a.1)).any(|b| {
            let (from, to) = b.1.endpoints();
            let ((g, u), (tail2, head2)) = (names(&b.1), (end(b, from), end(b, to)));
            match a.1 {
                GivenArrow::StaticBorrow { .. } | GivenArrow::MutableBorrow { .. } => t == u && head == head2 && (f == g || part(&g, &f)) && tail2.zip(tail).is_some_and(|(x, y)| x.1 > y.1),
                GivenArrow::StaticDie { .. } | GivenArrow::MutableDie { .. } => f == g && tail == tail2 && part(&u, &t) && head2.zip(head).is_some_and(|(x, y)| x.1 == y.1),
                _ => false,
            }
        })
    }).map(|a| a.1.id()).collect();
    arrows.events.retain(|e| !twice.contains(&e.1.id()) && !again.contains(&e.1.id()));
    let mut moved: BTreeMap<usize, usize> = BTreeMap::new();
    for (row, ev) in &mut arrows.events {
        let id = ev.id();
        let own = get_y_axis_pos(*row);
        let ys: BTreeSet<i64> = arrows.ends.range((id, 0)..=(id, u64::MAX)).map(|(k, _)| arrows.end_ys.get(k).copied().unwrap_or(own)).collect();
        let (Some(&y), 1) = (ys.first(), ys.len()) else { continue };
        // (An end can stand between rows only where a lane leans.)
        if y == own || (y - own) % LINE_SPACE != 0 { continue; }
        *row = (*row as i64 + (y - own) / LINE_SPACE) as usize;
        arrows.end_ys.retain(|k, _| k.0 != id);
        moved.insert(id, *row);
    }
    for (_, row, id, _) in &mut arrows.logos { if let Some(&r) = moved.get(id) { *row = r; } }
    for (_, row, id, ..) in &mut arrows.caller_arrows { if let Some(&r) = moved.get(id) { *row = r; } }
}

/// A value no column ever holds: the calls it comes from and goes into, or
/// the caller it is returned to.
struct Unseen { row: usize, at: Option<Location>, from: BTreeSet<Location>, into: BTreeSet<Location>, returned: bool, effects: Vec<EffectId> }

fn unseen(body: &SingleBody, arrows: &ModelArrows, dots: &[SingleDot], page_row: &dyn Fn(usize) -> Option<usize>) -> Vec<Unseen> {
    let ix = body.function.body.index;
    // (A column that gets it on this row shows it.)
    let received = |row: usize, first: Vec<rustc_middle::mir::Local>| {
        let mut held = first;
        let mut i = 0;
        while i < held.len() {
            for &(into, r) in body.moved_into.get(&held[i]).into_iter().flatten() { if r == row && !held.contains(&into) { held.push(into); } }
            i += 1;
        }
        dots.iter().any(|d| d.body == ix && Some(d.row) == page_row(row) && held.iter().any(|l| d.locals.contains(l)))
    };
    let mut out = Vec::new();
    for t in body.model.transfers.iter().filter(|t| t.input.is_none() && t.column.is_empty() && t.input_column.is_none()) {
        let from: BTreeSet<Location> = t.producer.into_iter().chain(t.made_by).collect();
        let into: BTreeSet<Location> = (t.how == "argument").then_some(t.at).into_iter().collect();
        // (What it goes into is no call: that has the value from here on.)
        if into.is_empty() && !t.returned { continue; }
        let store = t.proof.store.as_ref().map(|p| p.local).into_iter().chain(t.producer.and_then(|at| body.call_destinations.get(&at).copied())).collect();
        if !t.returned && received(t.row, store) { continue; }
        out.push(Unseen { row: t.row, at: Some(t.at), from, into, returned: t.returned, effects: t.proof.effects.clone() });
    }
    for u in arrows.unhomed.iter().filter(|u| u.body == ix) {
        out.push(Unseen { row: u.row, at: None, from: u.producers.clone(), into: u.receivers.clone(), returned: false, effects: Vec::new() });
    }
    for (_, from, into) in arrows.handoffs.iter().filter(|(b, ..)| *b == ix) {
        let Some(row) = into.iter().chain(from).find_map(|l| body.graph.rows.get(l)).copied() else { continue };
        out.push(Unseen { row, at: None, from: from.clone(), into: into.clone(), returned: false, effects: Vec::new() });
    }
    // A call's result that is dropped where it was made.
    for d in body.model.drop_records.iter().filter(|d| d.temporary && d.place.projection.is_empty() && d.route != crate::facts::DropRoute::Unwind) {
        let from: BTreeSet<Location> = body.call_destinations.iter().filter(|(_, l)| **l == d.place.local).map(|(at, _)| *at).collect();
        if !from.is_empty() { out.push(Unseen { row: d.row, at: None, from, into: BTreeSet::new(), returned: false, effects: vec![d.id.clone()] }); }
    }
    out
}

/// The ƒ of a call, by its name and colour elsewhere on the page.
fn call_sign(vd: &VisualizationData, body: &SingleBody, at: Location) -> Option<crate::svg_generator::svg_frontend::statement::OwnMarkKind> {
    use crate::svg_generator::svg_frontend::statement::OwnMarkKind;
    let c = body.model.calls.get(&at)?;
    let key = |d: rustc_hir::def_id::DefId| (d.krate.as_u32(), d.index.as_u32());
    let rc = body.model.rc_calls.get(&at).copied();
    let rap = if c.is_macro { c.macro_def.and_then(|d| vd.macro_raps.get(&key(d))) } else {
        vd.call_raps.get(&(key(body.function.body), at, c.operator)).or_else(|| c.callee.and_then(|d|
            [false, true].iter().find_map(|m| vd.callee_raps.get(&(key(d), c.operator, rc, *m)))))
    };
    let (title, hash) = match rap {
        Some(ResourceAccessPoint::Function(f)) => (crate::svg_generator::hover_messages::function_logo_title(f), f.hash),
        _ => (styled_name_html(&c.name), vd.timelines.keys().chain(vd.call_raps.values().chain(vd.callee_raps.values()).chain(vd.macro_raps.values()).map(|f| f.hash())).copied().max().unwrap_or(0) + 1),
    };
    Some(OwnMarkKind::Call { name: c.name.clone(), title, hash })
}

/// A value that goes from one call straight into another, or to the caller,
/// has no column to be shown on: the call's own sign shows it, at the edge of
/// the row, unless the page has that call already.
pub(super) fn calls_between_calls(rs: &mut RenderState<'_>, arrows: &ModelArrows) {
    use crate::svg_generator::svg_frontend::statement::{OwnMark, OwnMarkKind, OWN_MARK_BASE};
    for body in rs.bodies {
        let ix = body.function.body.index;
        let one = |at: &Location| *body.model.macro_sites.get(at).unwrap_or(at);
        let shown = |at: &BTreeSet<Location>| arrows.logos.iter().any(|(b, _, _, l)| *b == ix && l.records.iter().chain(&l.endpoint).any(|r| at.contains(r) || at.contains(&one(r))));
        let display = &rs.display;
        let page_row = |row: usize| display.get(&ModelRow(row)).map(|&SvgRow(r)| r);
        for u in unseen(body, arrows, &rs.pending_dots, &page_row) {
            let Some(row) = page_row(u.row) else { continue };
            let call = if u.returned { None } else {
                // (The one that was written; receiving before giving, a macro last.)
                let written = |at: &&Location| body.model.calls.get(*at).is_some_and(|c| c.protocol.is_none());
                let calls = |at: &&Location| written(at) && !body.model.calls[*at].is_macro;
                let (into, from): (Vec<_>, Vec<_>) = (u.into.iter().map(one).collect(), u.from.iter().map(one).collect());
                let Some(at) = into.iter().find(calls).or_else(|| from.iter().find(calls)).or_else(|| into.iter().chain(&from).find(written)).or(into.first()).or(from.first()).copied() else { continue };
                // (One that is shown says it already. That a call it gets a
                // value from is shown is enough for a macro, which only looks
                // at it.)
                let has = |calls: &[Location]| shown(&calls.iter().flat_map(|l| [*l, one(l)]).collect());
                if has(&[at]) || body.model.calls.get(&at).is_some_and(|c| c.is_macro) && has(&from) { continue; }
                Some(at)
            };
            // (An arrow has it already: this very value, not one of its parts.)
            if u.returned && (arrows.caller_arrows.iter().any(|(b, r, _, ats, _)| *b == ix && *r == u.row && u.at.is_some_and(|at| ats.contains(&at)))
                || arrows.logos.iter().any(|(b, r, id, l)| *b == ix && *r == u.row && arrows.returns.contains(id) && !l.records.is_disjoint(&u.from))) { continue; }
            let mut identity = MarkIdentity::default();
            for e in &u.effects { identity.effect(e.clone()); }
            if let Some((.., have)) = rs.own_marks.iter_mut().find(|(b, at, _, m, _)| *b == ix && *at == call && (call.is_some() || m.row == row)) { have.extend(&identity); continue; }
            let Some(kind) = (match call { Some(at) => call_sign(rs.vd, body, at), None => Some(OwnMarkKind::Return) }) else { continue };
            let id = OWN_MARK_BASE + rs.own_marks.len();
            rs.own_marks.push((ix, call, u.row, OwnMark { id, row, kind, identity: Identity::default() }, identity));
        }
        // (Every call that was written and runs has its sign somewhere.)
        for (at, c) in &body.model.calls {
            if c.protocol.is_some() || c.is_macro || body.model.macro_sites.contains_key(at) || shown(&BTreeSet::from([*at])) || rs.own_marks.iter().any(|(b, a, ..)| *b == ix && *a == Some(*at)) { continue; }
            let Some((model_row, row)) = body.graph.rows.get(at).and_then(|&r| Some((r, page_row(r)?))) else { continue };
            let Some(kind) = call_sign(rs.vd, body, *at) else { continue };
            let id = OWN_MARK_BASE + rs.own_marks.len();
            rs.own_marks.push((ix, Some(*at), model_row, OwnMark { id, row, kind, identity: Identity::default() }, MarkIdentity::default()));
        }
    }
}
