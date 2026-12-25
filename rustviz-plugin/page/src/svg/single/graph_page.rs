//! A column from the control-flow graph: its strokes,
//! its dots, and what the arrows need to find the dots. Nothing here decides
//! what is drawn; that is said by the pieces and dots alone.
use super::*;
use crate::plan::Shown;

use crate::graph_lines::strokes::{brackets, strokes, Brush, Stroke};
use crate::data::LineState;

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

/// Cut the hit path at the actual row height, including when the
/// change is in one of the long sloping ends of a reference strand.
fn rail_section(points:[Xy;4],top:f64,bottom:f64) -> String {
    let at=|y:f64| {
        let [(x0,y0),(x1,y1),(x2,y2),(x3,y3)]=points;
        if y<=y0 {x0}
        else if y>=y3 {x3}
        else if y<y1 {x0+(x1-x0)*(y-y0)/(y1-y0)}
        else if y>y2 {x2+(x3-x2)*(y-y2)/(y3-y2)}
        else {x1}
    };
    let mut path=format!("M {} {}",at(top),top);
    for &(x,y) in &points[1..3] {
        if top<y && y<bottom {path.push_str(&format!(" L {x} {y}"));}
    }
    path.push_str(&format!(" L {} {}",at(bottom),bottom));
    path
}

#[test]
fn a_target_can_change_on_the_slant() {
    let p=[(20.,10.),(40.,50.),(40.,80.),(20.,120.)];
    assert_eq!(rail_section(p,10.,30.),"M 20 10 L 30 30");
    assert_eq!(rail_section(p,30.,100.),"M 30 30 L 40 50 L 40 80 L 30 100");
    assert_eq!(rail_section(p,100.,120.),"M 30 100 L 20 120");
}

/// The words of `data-rv-state` for a stroke.
fn state(stroke:&Stroke) -> State {
    // A path which is waiting has no state, including on a
    // segment otherwise painted as unusable, partial or lent.
    if stroke.waits {
        return State::FullPrivilege { s: LineState::Gray };
    }
    let s=LineState::Full;
    match stroke.brush {
        Brush::Solid=>State::FullPrivilege { s },
        Brush::Hollow=>State::PartialPrivilege { s },
        Brush::Lent=>State::RevokedPrivilege,
        Brush::Part|Brush::Unusable=>State::FullPrivilege { s:LineState::Uninit },
    }
}

fn paint(s: &Stroke, hash: u64, rv: &str, interactive:bool) -> String {
    let dash = |d: &str| if d.is_empty() { String::new() } else { format!(" stroke-dasharray: {d};") };
    let waits = if s.waits { "9 5" } else { "" };
    let line = |class: &str, p: &[Xy], dash: String| format!("<polyline data-hash=\"{hash}\" class=\"{class}\" points=\"{}\" style=\"fill: none; stroke-linejoin: round;{dash}\"/>", points(p));
    let draw = |p:&[Xy]| match s.brush {
        Brush::Solid => line("solid", p, dash(waits)),
        Brush::Hollow | Brush::Unusable => {
            let dashes = if s.waits || s.brush == Brush::Hollow { waits } else { "4 4" };
            [-SIDE, SIDE].map(|by| line("hollow", &beside(p, by), dash(dashes))).concat()
        }
        Brush::Lent => line("lent", p, dash(waits)),
        Brush::Part => line("part", p, dash(waits)),
    };
    let mut ink=String::new();
    for leg in &s.inlets {ink.push_str(&draw(leg));}
    ink.push_str(&draw(&s.points));
    if !interactive {
        return format!("        <g data-rv-hover=\"\"{rv}>{ink}</g>\n");
    }
    let dim = if s.dim { " opacity=\"0.4\"" } else { "" };
    format!("        <g class=\"tooltip-trigger\" data-rv-hover=\"\"{rv}{dim}>{ink}<polyline points=\"{}\" style=\"fill: none; stroke: transparent; stroke-width: 7px; pointer-events: stroke;\"/></g>\n", points(&s.points))
}

/// A dot's events by the names the page uses.
fn events(what: &BTreeSet<String>, owns: bool) -> Vec<&'static str> {
    what.iter().filter_map(|w| Some(match w.as_str() {
        "param" => "parameter",
        "init" | "change" => "acquire",
        "move" | "part" => rv_attrs::MOVE,
        "copy" => "duplicate",
        "lend" | "borrow" => "borrow",
        "back" | "gives" => "return",
        "guard" | "raw" | "use" => "use",
        "old" | "old-if" => "drop",
        "test" => "test",
        "scope" | "drop" | "drop-if" => if owns { "owner_go_out_of_scope" } else { "ref_go_out_of_scope" },
        "never" => "no_drop",
        _ => return None,
    })).collect::<BTreeSet<_>>().into_iter().collect()
}

/// Join only consecutive parts of one lane. The drawing is allowed
/// to change the ink at a dot independently of changing a reason.
/// All contributing points must remain available to the page reader.
fn stretches(c:&Shown, strokes:Vec<Stroke>)->Vec<(Stroke,drawing::Mark)> {
    let line=|s:&Stroke|&c.lines[s.of.0][s.of.1];
    let lane=|s:&Stroke|c.drawn.pieces[s.of.0].lane;
    let mut sections=Vec::<(Stroke,drawing::Mark)>::new();
    let mut ends=BTreeMap::new();
    let mut order=strokes;
    order.sort_by_key(|s|s.rows.0);
    for s in order {
        let start=(s.rows.0,lane(&s));
        let end=(s.rows.1,lane(&s));
        let mut mark=line(&s).mark();
        for cause in &mut mark.causes {
            cause.site.interval=Some((ModelRow(s.rows.0),ModelRow(s.rows.1)));
        }
        let prev:Option<usize>=ends.remove(&start);
        if let Some(i)=prev {
            let (above,why)=&mut sections[i];
            if above.points.last()==s.points.first() &&
                above.waits==s.waits && above.dim==s.dim && above.brush==s.brush &&
                line(above).stretch==line(&s).stretch
            {
                above.points.extend(s.points.into_iter().skip(1));
                above.inlets.extend(s.inlets);
                above.rows.1=s.rows.1;
                why.causes.append(&mut mark.causes);
                ends.insert(end,i);
                continue;
            }
        }
        ends.insert(end,sections.len());
        sections.push((s,mark));
    }
    sections
}

/// Draws the columns of every body and says where their dots are.
pub(super) fn draw(rs: &mut RenderState<'_>) {
    for body in rs.bodies {
        for (n, c) in body.graph.columns.iter().enumerate() { column(rs, body, n, c); }
    }
}

fn column(rs: &mut RenderState<'_>, body: &SingleBody, n: usize, c: &Shown) {
    let d = &c.drawn;
    let Some(data) = rs.layout.get(&d.hash) else { return };
    if d.pieces.is_empty() && d.dots.is_empty() { return; }
    let (hash, index) = (d.hash, body.function.body);
    // (A row the author hid has no place: its marks stand on the next one.)
    let place = |row: usize| rs.display.range(ModelRow(row)..).next().or_else(|| rs.display.range(..ModelRow(row)).next_back()).map(|(_, &SvgRow(r))| r).unwrap_or(1);
    let y = |row: usize| get_y_axis_pos(place(row)) as f64;
    let x = |lane: usize| (data.x_val + lane as i64 * layout::BRANCH_WEIGHT) as f64;
    let owner_key = if data.is_struct_group { data.owner as i64 } else { -1 };
    let is_member = data.is_struct_group && data.is_member;
    let owns = d.reference == "own";

    let name = &d.name;
    let mut ink = String::new();
    let strokes=strokes(d,&x,&y);
    // Arrow layout uses exactly the unjoined segments, in their
    // original order, including the inlets at a meeting of paths.
    for s in &strokes {
        rs.strokes.extend(s.inlets.iter().map(|p|(p[0],p[1])));
        rs.strokes.extend(s.points.windows(2).map(|w| (w[0], w[1])));
    }
    for (s,mark) in stretches(c,strokes) {
        let line=&c.lines[s.of.0][s.of.1];
        let interactive=!matches!(line.stretch,rustviz_words::Stretch::Inside{..});
        let kind = if d.pieces[s.of.0].lane > 0 { rv_attrs::BRANCH_LINE } else { rv_attrs::LINE };
        let rv = rs.rctx.drawing.slot(Rv::new(kind).state(&state(&s)).var_for(hash, name, &rs.rctx.column_ids).rows(place(s.rows.0), place(s.rows.1)).standing_for(Some(mark)));
        ink.push_str(&paint(&s, hash, &rv,interactive));
    }
    let mut rails = String::new();
    for b in brackets(d, &x, &y) {
        let [p,q,r,s]=b.points;
        rs.brackets.extend([(p, q), (q, r), (r, s)]);
        let (class,dash)=if b.dashed {("staticref"," stroke-dasharray=\"3\"")} else {("mutref","")};
        // One visible path preserves both the outline and the phase of
        // the dashes. Its wider hit target is divided at changes of fact.
        let path=format!("M {} {} L {} {} V {} L {} {}",p.0,p.1,q.0,q.1,r.1,s.0,s.1);
        rails.push_str(&format!("        <path data-hash=\"{hash}\" class=\"{class}\" style=\"fill: none; stroke-width: 2px; pointer-events: none;\"{dash} d=\"{path}\"/>\n"));
        for section in c.strand.iter().filter(|part|b.rows.0<=part.above && part.below<=b.rows.1) {
            let a=section.above;
            let z=section.below;
            let state=if section.line.stretch==rustviz_words::Stretch::Elsewhere {
                State::FullPrivilege {s:LineState::Gray}
            } else {State::PartialPrivilege {s:LineState::Full}};
            let rv=rs.rctx.drawing.slot(Rv::new(rv_attrs::BRACKET).state(&state)
                .var_for(hash,name,&rs.rctx.column_ids).rows(place(a),place(z)).standing_for(Some(section.line.mark())));
            let hit=rail_section(b.points,y(a),y(z));
            let (attr,events)=if matches!(section.line.stretch,rustviz_words::Stretch::Inside {..}) {
                ("pointer-events=\"none\"","none")
            } else {("class=\"tooltip-trigger\" data-rv-hover=\"\"","stroke")};
            rails.push_str(&format!("        <g {attr}{rv}><path data-hash=\"{hash}\" d=\"{hit}\" style=\"fill: none; stroke: transparent; stroke-width: 7px; pointer-events: {events};\"/></g>\n"));
        }
    }
    rs.painted.ticks.extend(d.dots.iter().filter(|dot| dot.spur).map(|dot| Tick {
        hash, owner_key, is_member, at: (x(dot.lane), y(dot.row)), drops: dot.tick_falls }));
    if !rs.plan_only {
        let entry = ensure_owner_entry(rs.output, owner_key);
        let panel = if is_member { &mut entry.1 } else { &mut entry.0 };
        panel.timelines.push_str(&ink);
        panel.ref_line.push_str(&rails);
    }
    rs.arrow_lanes.entry(hash).or_default().extend((0..d.lanes).map(|l| x(l) as i64));

    for (k,(dot,mark)) in d.dots.iter().zip(&c.dots).enumerate() {
        let (cx, cy) = (x(dot.lane) as i64, y(dot.row) as i64);
        rs.tips.insert((index, n, k), (place(dot.row), cx, cy));
        rs.bottom = rs.bottom.max(cy + 5);
        let identity=Identity::of(index.0,mark);
        rs.pending_dots.push(SingleDot {
            hash, x: cx, y: cy, owner_key, is_member, var: name.clone(), row: place(dot.row),
            events: events(&dot.what, owns),
            drop: dot.falls, dead: dot.unrun,
            identity,
        });
    }
}

/// Expressions which give the caller a value without a named source.
/// Each has its own checked arrow, even when it shares its row with
/// another return (for example a closure on the same line).
pub(super) fn ways_out(bodies: &[SingleBody], marks: &mut Vec<OwnMark>, place: &dyn Fn(usize) -> usize) {
    for body in bodies {
        let ix=body.function.body;
        for arrow in &body.graph.arrows {
            let drawing::End::Expression {row,early} = arrow.from else { continue };
            marks.push(OwnMark {
                id: OWN_MARK_BASE+marks.len(), row: place(row), early,
                identity: Identity::of(ix.0,&arrow.mark),
            });
        }
    }
}
