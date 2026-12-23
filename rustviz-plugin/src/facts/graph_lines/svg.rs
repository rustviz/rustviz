//! The trial's own picture of `lines::Drawn`: lines and dots alone, without
//! the compiler. Standard library only.
use super::lines::{Drawn, Falls, Graph};
use super::strokes::{brackets, strokes, Brush};
use std::collections::BTreeMap;
use std::fmt::Write;

const ROW: f64 = 30.0;
const LANE: f64 = 25.0;
const COLORS: [&str; 12] = ["#1893ff", "#ff7f50", "#8635ff", "#dc143c", "#0a810a", "#008080", "#ff6cce", "#00d6fc", "#b99f35", "#15a710", "#000000", "#463ae9"];

fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\'', "&apos;") }

fn line(points: &[(f64, f64)], color: &str, brush: Brush, waits: bool, dim: bool, rv: &str) -> String {
    let at = points.iter().map(|p| format!("{},{}", p.0, p.1)).collect::<Vec<_>>().join(" ");
    let (name, width, extra, dash) = match brush {
        Brush::Solid => ("solid", 5.0, "", if waits { "9 5" } else { "" }),
        Brush::Hollow => ("hollow", 5.0, "", if waits { "9 5" } else { "" }),
        Brush::Lent => ("lent", 2.5, " stroke-linecap='round' stroke-opacity='0.6'", "0 6"),
        Brush::Part => ("thin", 1.8, "", ""),
        Brush::Unusable => ("unusable", 5.0, "", "4 4"),
    };
    let dash = if dash.is_empty() { String::new() } else { format!(" stroke-dasharray='{dash}'") };
    let dim = if dim { " opacity='0.4'" } else { "" };
    let mut out = format!("<g data-rv-kind='line' data-brush='{name}'{rv}{dim}><polyline points='{at}' fill='none' stroke='{color}' stroke-width='{width}' stroke-linejoin='round'{extra}{dash}/>");
    if matches!(brush, Brush::Hollow | Brush::Unusable) { let _ = write!(out, "<polyline points='{at}' fill='none' stroke='#f1f1f1' stroke-width='2' stroke-linejoin='round'/>"); }
    out + "</g>"
}

pub(crate) fn render(g: &Graph, drawn: &[Drawn]) -> String {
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
        let rv = |kind: &str, (from, to): (usize, usize)| format!(" data-rv-line='{}' data-rv-line-end='{}' data-rv-mark='k={kind};b={};h={}'", shown[&from], shown[&to], g.body, d.hash);
        let _ = write!(body, "<text x='{center}' y='35' style='text-anchor:middle' fill='{color}' font-weight='bold'>{}</text>", escape(&label));
        for s in strokes(d, &x, &y) { body.push_str(&line(&s.points, color, s.brush, s.waits, s.dim, &rv("stroke", s.rows))); }
        for b in brackets(d, &x, &y) {
            let [p, q, r, s] = b.points;
            let dash = if b.dashed { " stroke-dasharray='3'" } else { "" };
            let _ = write!(body, "<path d='M{} {}L{} {}V{}L{} {}' fill='none' stroke='{color}' stroke-width='2'{dash} data-rv-kind='bracket'{}/>", p.0, p.1, q.0, q.1, r.1, s.0, s.1, rv("bracket", b.rows));
        }
        for dot in &d.dots {
            let (cx, cy) = (x(dot.lane), y(dot.row));
            let notch = |body: &mut String, cx: f64| { let _ = write!(body, "<polygon points='{},{} {},{} {cx},{}' fill='#fff'/>", cx - 3.0, cy - 1.0, cx + 3.0, cy - 1.0, cy + 3.0); };
            if dot.spur { let _ = write!(body, "<path d='M{cx} {cy}l11 0m0 -5l0 10' stroke='{color}' stroke-width='2' fill='none'/>"); }
            if dot.spur && dot.tick_falls == Falls::Always { let _ = write!(body, "<circle cx='{}' cy='{cy}' r='5' fill='{color}'/>", cx + 14.0); notch(&mut body, cx + 14.0); }
            let what = dot.what.iter().cloned().collect::<Vec<_>>().join(" ");
            let dim = if dot.unrun { " opacity='0.4'" } else { "" };
            let _ = write!(body, "<circle cx='{cx}' cy='{cy}' r='5' fill='{color}' data-rv-kind='dot' data-rv-event='{what}'{}{dim}><title>L{} {what}</title></circle>", rv("dot", (dot.row, dot.row)), shown[&dot.row]);
            if dot.falls == Falls::Always { notch(&mut body, cx); }
        }
        x0 = center + (half + 10.0).max((d.lanes.max(1) - 1) as f64 * LANE + rail + 18.0);
    }
    let width = x0 + 10.0;
    format!("<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='{height}' font-family='Source Code Pro, Menlo, monospace' font-size='14'><rect width='{width}' height='{height}' fill='#f1f1f1'/>{body}</svg>")
}
