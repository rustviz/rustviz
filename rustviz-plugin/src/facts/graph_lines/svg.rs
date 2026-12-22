//! Strokes for `lines::Drawn`, in the look of today's page.
use super::lines::{seen, waits, Drawn, Graph, Piece, NOTHING, UNRUN};
use std::collections::BTreeMap;
use std::fmt::Write;

const ROW: f64 = 30.0;
const LANE: f64 = 25.0;
/// How far below or above a dot a lane has reached its own place.
const SLANT: f64 = 10.0;
const COLORS: [&str; 12] = ["#1893ff", "#ff7f50", "#8635ff", "#dc143c", "#0a810a", "#008080", "#ff6cce", "#00d6fc", "#b99f35", "#15a710", "#000000", "#463ae9"];

/// How dashes tell a path that waits from a value that can't be used.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Dashes {
    /// Long dashes in the line's own brush, and a thin dashed line.
    Two,
    /// Today's one kind for both.
    One,
    /// As `Two`, with the other look for a value of which a part is left.
    Other,
}

/// Where the function's first row stands, and the picture's size.
pub(crate) struct Sheet { pub text: String, #[allow(dead_code)] pub width: f64, #[allow(dead_code)] pub height: f64 }

fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\'', "&apos;") }

/// No usable value: moved, not there yet, perhaps moved, partly moved, or
/// what it borrows is gone.
fn unusable(state: &str) -> bool {
    let state = seen(state);
    matches!(state, NOTHING | "soon" | "barred") || state.starts_with("maybe") || state.starts_with("partly")
}

fn stroke(points: &[(f64, f64)], color: &str, brush: &str, dash: &str, dim: bool, rv: &str) -> String {
    let line = points.iter().map(|p| format!("{},{}", p.0, p.1)).collect::<Vec<_>>().join(" ");
    let (width, extra) = match brush { "solid" => (5.0, ""), "hollow" => (5.0, ""), "lent" => (2.5, " stroke-linecap='round' stroke-opacity='0.6'"), _ => (1.8, "") };
    let dash = match (brush, dash) { ("lent", _) => "0 6", (_, d) => d };
    let dash = if dash.is_empty() { String::new() } else { format!(" stroke-dasharray='{dash}'") };
    let dim = if dim { " opacity='0.4'" } else { "" };
    let mut out = format!("<g data-rv-kind='line' data-brush='{brush}'{rv}{dim}><polyline points='{line}' fill='none' stroke='{color}' stroke-width='{width}' stroke-linejoin='round'{extra}{dash}/>");
    if brush == "hollow" { let _ = write!(out, "<polyline points='{line}' fill='none' stroke='#f1f1f1' stroke-width='2' stroke-linejoin='round'/>"); }
    out + "</g>"
}

pub(crate) fn render(g: &Graph, drawn: &[Drawn], dashes: Dashes) -> Sheet {
    let first = g.source.first().map_or(1, |s| s.0);
    let y = |row: usize| 65.0 + (row - first) as f64 * ROW;
    let widest = g.source.iter().map(|s| s.2.trim_end().chars().count()).max().unwrap_or(0) as f64;
    let mut x0 = 90.0 + widest * 8.4;
    let height = y(first + g.source.len()) - 10.0;
    let mut body = String::new();
    let shown: BTreeMap<usize, usize> = g.source.iter().map(|s| (s.0, s.1)).collect();
    for (row, printed, text) in &g.source {
        let _ = write!(body, "<text class='code' x='20' y='{}' data-rv-line='{printed}' xml:space='preserve' fill='#6e6b5e'><tspan fill='#aaa'>{printed:>2}  </tspan>{}</text>", y(*row) + 5.0, escape(text.trim_end()));
    }
    for d in drawn {
        if d.pieces.is_empty() && d.dots.is_empty() { continue; }
        let color = COLORS[(d.hash.max(1) as usize - 1) % COLORS.len()];
        let label = if d.reference == "own" { d.name.clone() } else { format!("{0}|*{0}", d.name) };
        let half = label.chars().count() as f64 * 4.6;
        let rail = if d.reference == "own" { 0.0 } else { 15.0 };
        let center = x0 + half.max(8.0);
        let x = |lane: usize| center + lane as f64 * LANE;
        let rv = |kind: &str, from: usize, to: usize| format!(" data-rv-line='{}' data-rv-line-end='{}' data-rv-mark='k={kind};b={};h={}'", shown[&from], shown[&to], g.body, d.hash);
        let _ = write!(body, "<text x='{center}' y='35' style='text-anchor:middle' fill='{color}' font-weight='bold'>{}</text>", escape(&label));
        let node_lane = |n: usize| d.dots.iter().find(|x| x.node == n).map(|x| x.lane);
        for p in &d.pieces {
            let (a, b) = (d.rows[&p.from], d.rows[&p.to]);
            let (xa, xb, xl) = (x(node_lane(p.from).unwrap_or(p.lane)), x(node_lane(p.to).unwrap_or(p.lane)), x(p.lane));
            // Row by row, so that a stretch that only waits is dashed.
            let mut stops: Vec<usize> = p.rows.iter().copied().filter(|r| a < *r && *r < b).collect();
            stops.insert(0, a);
            stops.push(b);
            let dim = p.state.starts_with(UNRUN);
            let state = seen(&p.state);
            for w in stops.windows(2) {
                let (from, to) = (w[0], w[1]);
                let mut points = vec![(if from == a { xa } else { xl }, y(from))];
                if from == a && xa != xl { points.push((xl, y(from) + SLANT)); }
                if to == b && xb != xl { points.push((xl, y(to) - SLANT)); }
                points.push((if to == b { xb } else { xl }, y(to)));
                let (brush, dash) = match dashes {
                    // Something is still here, but not the whole.
                    Dashes::Two if state.starts_with("partly") => ("thin", ""),
                    Dashes::Other if state.starts_with("partly") => ("thin", "12 3 2 3"),
                    Dashes::Two | Dashes::Other if unusable(state) => ("thin", "4 4"),
                    Dashes::One if unusable(state) => ("hollow", "4 4"),
                    _ if state.ends_with("+mut") => ("lent", ""),
                    _ => (if state.ends_with("+shared") || !d.writable { "hollow" } else { "solid" },
                        if waits(d, from, to) { if dashes == Dashes::One { "4 4" } else { "9 5" } } else { "" }),
                };
                body.push_str(&stroke(&points, color, brush, dash, dim, &rv("stroke", from, to)));
            }
        }
        if d.reference != "own" { brackets(&mut body, d, color, &y, &x, &rv); }
        for dot in &d.dots {
            let (cx, cy) = (x(dot.lane), y(dot.row));
            if dot.spur { let _ = write!(body, "<path d='M{cx} {cy}l11 0m0 -5l0 10' stroke='{color}' stroke-width='2' fill='none'/>"); }
            let what = dot.what.iter().cloned().collect::<Vec<_>>().join(" ");
            let dim = if dot.unrun { " opacity='0.4'" } else { "" };
            let _ = write!(body, "<circle cx='{cx}' cy='{cy}' r='5' fill='{color}' data-rv-kind='dot' data-rv-event='{what}'{}{dim}><title>L{} {what}</title></circle>", rv("dot", dot.row, dot.row), shown[&dot.row]);
            if d.needs_drop && dot.what.contains("drop") { let _ = write!(body, "<polygon points='{},{} {},{} {cx},{}' fill='#fff'/>", cx - 3.0, cy - 1.0, cx + 3.0, cy - 1.0, cy + 3.0); }
        }
        x0 = center + (half + 10.0).max((d.lanes.max(1) - 1) as f64 * LANE + rail + 18.0);
    }
    let width = x0 + 10.0;
    Sheet { width, height, text: format!("<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='{height}' font-family='Source Code Pro, Menlo, monospace' font-size='14'><rect width='{width}' height='{height}' fill='#f1f1f1'/>{body}</svg>") }
}

/// A reference's bracket: along each stretch on which it is in use, over all
/// its lanes. Dashed for `&`, unbroken for `&mut`, as today.
fn brackets(body: &mut String, d: &Drawn, color: &str, y: &dyn Fn(usize) -> f64, x: &dyn Fn(usize) -> f64, rv: &dyn Fn(&str, usize, usize) -> String) {
    let live = |p: &&Piece| { !matches!(seen(&p.state), NOTHING | "soon" | "barred") };
    let mut spans: Vec<(usize, usize, usize)> = d.pieces.iter().filter(live).map(|p| (d.rows[&p.from], d.rows[&p.to], p.lane)).collect();
    spans.sort_unstable();
    let mut whole: Vec<(usize, usize, usize)> = Vec::new();
    for (a, b, lane) in spans {
        match whole.last_mut() { Some(l) if a <= l.1 => (l.1, l.2) = (l.1.max(b), l.2.max(lane)), _ => whole.push((a, b, lane)) }
    }
    for (a, b, lane) in whole {
        // (It leaves the line at its first dot and comes back at its last.)
        let at = |row: usize, last: bool| d.pieces.iter().filter(live).filter(|p| d.rows[if last { &p.to } else { &p.from }] == row)
            .map(|p| d.dots.iter().find(|x| x.node == if last { p.to } else { p.from }).map_or(p.lane, |x| x.lane)).min().unwrap_or(lane);
        let (first, end, x) = (x(at(a, false)), x(at(b, true)), x(lane) + 15.0);
        let slant = (y(b) - y(a)) / 5.0;
        let dash = if d.reference == "mut" { "" } else { " stroke-dasharray='3'" };
        let _ = write!(body, "<path d='M{first} {}L{x} {}V{}L{end} {}' fill='none' stroke='{color}' stroke-width='2'{dash} data-rv-kind='bracket'{}/>", y(a), y(a) + slant, y(b) - slant, y(b), rv("bracket", a, b));
    }
}
