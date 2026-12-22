//! Strokes for `lines::Drawn`: a plain picture, to judge lines by.
use super::lines::{waits, Drawn, Graph, NOTHING};
use std::fmt::Write;

const ROW: f64 = 24.0;
const LANE: f64 = 22.0;
const COLORS: [&str; 8] = ["#0b6fb8", "#b8410b", "#2a8a3e", "#8a2a86", "#a07800", "#0a8a8a", "#b01e4a", "#555599"];

fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }

pub(crate) fn render(g: &Graph, drawn: &[Drawn]) -> String {
    let first = g.source.first().map_or(1, |s| s.0);
    let y = |row: usize| 62.0 + (row - first) as f64 * ROW;
    let widest = g.source.iter().map(|s| s.1.trim_end().chars().count()).max().unwrap_or(0) as f64;
    let mut x0 = 72.0 + widest * 7.3;
    let height = y(first + g.source.len()) + 10.0;
    let mut body = String::new();
    for (row, text) in &g.source {
        let _ = write!(body, "<text x='30' y='{}' text-anchor='end' fill='#999'>{row}</text><text x='46' y='{}' xml:space='preserve'>{}</text>",
            y(*row) + 4.0, y(*row) + 4.0, escape(text.trim_end()));
    }
    for (i, d) in drawn.iter().enumerate() {
        if d.pieces.is_empty() && d.dots.is_empty() { continue; }
        let color = COLORS[i % COLORS.len()];
        let width = (d.lanes as f64 * LANE).max(d.name.chars().count() as f64 * 7.6) + 14.0;
        let x = |lane: usize| x0 + 8.0 + lane as f64 * LANE;
        let _ = write!(body, "<text x='{x0}' y='34' fill='{color}' font-weight='bold'>{}</text>", escape(&d.name));
        let node_lane = |n: usize| d.dots.iter().find(|x| x.node == n).map(|x| x.lane);
        for p in &d.pieces {
            let (a, b) = (d.rows[&p.from], d.rows[&p.to]);
            let (xa, xb, xl) = (x(node_lane(p.from).unwrap_or(p.lane)), x(node_lane(p.to).unwrap_or(p.lane)), x(p.lane));
            // Row by row, so that a stretch that only waits is dashed.
            let mut stops: Vec<usize> = p.rows.iter().copied().filter(|r| a < *r && *r < b).collect();
            stops.insert(0, a);
            stops.push(b);
            for w in stops.windows(2) {
                let (from, to) = (w[0], w[1]);
                let mut path = format!("M{} {}", if from == a { xa } else { xl }, y(from));
                if from == a && xa != xl { let _ = write!(path, "L{xl} {}", y(from) + ROW * 0.45); }
                if to == b && xb != xl { let _ = write!(path, "L{xl} {}", y(to) - ROW * 0.45); }
                let _ = write!(path, "L{} {}", if to == b { xb } else { xl }, y(to));
                let lost = p.state == NOTHING || p.state.starts_with("maybe") || p.state.starts_with("partly");
                let stroke = |w: f64, dash: &str, c: &str| format!("<path d='{path}' fill='none' stroke='{c}' stroke-width='{w}' stroke-linejoin='round'{dash}/>");
                // (A path that waits keeps its brush, dashed; one without a
                // usable value is a thin dashed line.)
                let dash = if waits(d, p, from, to) { " stroke-dasharray='6 5'" } else { "" };
                body.push_str(&if lost { stroke(2.0, " stroke-dasharray='3 4'", color) }
                    else if p.state.ends_with("+mut") { stroke(3.0, " stroke-dasharray='1.5 4' stroke-linecap='round'", color) }
                    else if p.state.ends_with("+shared") || !d.writable { stroke(5.0, dash, color) + &stroke(2.2, "", "#fff") }
                    else { stroke(5.0, dash, color) });
            }
        }
        for dot in &d.dots {
            if dot.spur {
                let _ = write!(body, "<path d='M{} {}l9 0m0 -5l0 10' stroke='{color}' stroke-width='2' fill='none'/>", x(dot.lane), y(dot.row));
            }
            let _ = write!(body, "<circle cx='{}' cy='{}' r='4.5' fill='{color}' stroke='#fff'><title>L{} {}</title></circle>",
                x(dot.lane), y(dot.row), dot.row, dot.what.iter().cloned().collect::<Vec<_>>().join(", "));
        }
        x0 += width;
    }
    format!("<svg xmlns='http://www.w3.org/2000/svg' width='{0}' height='{height}' font-family='Menlo, monospace' font-size='12'><rect width='{0}' height='{height}' fill='#fff'/>{body}</svg>", x0 + 20.0)
}
