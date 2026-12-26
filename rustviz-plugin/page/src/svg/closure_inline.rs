//! Containment of inline bodies is a relation on source *spans*. Two
//! closures can have the same first and last line, even the same parent,
//! without one being inside the other.

use super::super::rv_attrs::{FRAME, Identity, Rv, Stands};
use super::SingleBody;
use crate::data::BodyId;
use crate::rows::{ModelRow, SvgRow};
use std::cmp::Reverse;
use std::collections::BTreeMap;

pub(crate) type Order = (usize, Reverse<usize>, BodyId);

fn order(b: &SingleBody) -> Option<Order> {
    let f = b.closure_frame.as_ref()?;
    // If a source range was lost, keep the border separate. Neither
    // the first row nor the last can establish containment on its own.
    let span = f
        .mark
        .causes
        .iter()
        .find(|r| r.fact == crate::plan::Key::Closure)
        .and_then(|r| r.piece.as_ref());
    let (lo, hi) = span.map_or((usize::MAX, usize::MAX), |p| (p.0, p.1));
    Some((lo, Reverse(hi), b.function.body))
}

/// In source order all descendants precede the next unrelated body.
/// A frame includes the reserved bands of its children.
#[derive(Default)]
pub(crate) struct Bands {
    reserved: BTreeMap<BodyId, (i64, i64)>,
    pub(crate) ink: Ink,
}

/// Extents of each body's routed marks. In particular a busy row can
/// send a sign or a shaft beyond the last numbered line of its body.
#[derive(Default, Debug)]
pub(crate) struct Ink(BTreeMap<BodyId, (i64, i64, i64, i64)>);

impl Ink {
    pub(crate) fn point(&mut self, id: Option<&Identity>, (x, y): (f64, f64), pad: i64) {
        let Some(body) = id.and_then(Identity::body) else {
            return;
        };
        let (x, y) = (x.round() as i64, y.round() as i64);
        let (l, t, r, b) = self.0.entry(BodyId(body)).or_insert((x, y, x, y));
        *l = (*l).min(x - pad);
        *r = (*r).max(x + pad);
        *t = (*t).min(y - pad);
        *b = (*b).max(y + pad);
    }
}

impl Bands {
    pub(crate) fn order(bodies: &[SingleBody]) -> BTreeMap<BodyId, Order> {
        bodies.iter().filter_map(order).map(|k| (k.2, k)).collect()
    }
    /// The border of a parent includes every child, even a child
    /// several rows above the parent's last mark. Reuse its space
    /// only after all those enclosing expressions have ended.
    pub(crate) fn extent(
        vd: &crate::data::VisualizationData,
        bodies: &[SingleBody],
        key: Order,
    ) -> (usize, usize) {
        let (start, Reverse(end), _) = key;
        let mut lo = usize::MAX;
        let mut hi = 0;
        let mut headers = Vec::new();
        let mut ancestors = 0usize;
        for b in bodies {
            let Some((a, Reverse(z), _)) = order(b) else {
                continue;
            };
            if a <= start && end <= z {
                ancestors += 1;
                let Some(f) = b.closure_frame.as_ref() else {
                    continue;
                };
                for c in &b.graph.columns {
                    let hash = c.drawn.hash;
                    if let Some(&line) = vd.fn_start_lines.get(&hash) {
                        let up = super::super::header_rows_up(&vd.raised_headers, hash);
                        headers.push(line.saturating_sub(up as usize));
                    }
                }
                lo = lo.min(f.first).min(b.function.line.0);
                hi = hi.max(f.last).max(b.closing_line);
            }
        }
        // The headers can start several lines earlier, at the
        // function containing the closure. Allow for the actual
        // raised header and each enclosing border.
        lo = lo.saturating_sub(2);
        let margin = (21 + 9 * (ancestors - 1) + 12).div_ceil(crate::data::LINE_SPACE as usize);
        if let Some(base) = headers.into_iter().min() {
            lo = lo.min(
                vd.svg_rows()
                    .model_row(SvgRow(base.saturating_sub(margin)))
                    .0,
            );
        }
        (lo, hi + 2)
    }
    pub(crate) fn reserve(&mut self, body: BodyId, left: i64, right: i64) {
        self.reserved.insert(body, (left, right));
    }
    pub(crate) fn gutter(&self, identity: &Identity) -> i64 {
        identity
            .body()
            .and_then(|b| self.reserved.get(&BodyId(b)))
            .map_or(0, |&(x, _)| x)
    }
}

#[derive(Clone, Copy, Debug)]
struct Border {
    order: Order,
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

impl Border {
    fn includes(self, b: Self) -> bool {
        let (a, Reverse(z), _) = self.order;
        let (first, Reverse(last), _) = b.order;
        a <= first && last <= z && (a < first || last < z)
    }
    fn enclose(&mut self, child: Self) {
        self.left = self.left.min(child.left - 9).max(4);
        self.top = self.top.min(child.top - 9).max(4);
        self.right = self.right.max(child.right + 9);
        self.bottom = self.bottom.max(child.bottom + 9);
    }
}

pub(crate) fn frames_svg(
    vd: &crate::data::VisualizationData,
    bodies: &[SingleBody],
    bands: &Bands,
    drawing: &super::super::rv_attrs::Drawing,
) -> (String, i32, i64) {
    use super::super::layout::get_y_axis_pos;
    let Some(rows) = vd.rows.as_ref() else {
        return Default::default();
    };
    let first_rows = rows.first_svg_rows();
    let mut frames = Vec::new();
    for body in bodies {
        let Some(f) = &body.closure_frame else {
            continue;
        };
        let Some(order) = order(body) else { continue };
        let Some(&(left, right)) = bands.reserved.get(&body.function.body) else {
            continue;
        };
        let mut visible = first_rows.range(ModelRow(f.first)..=ModelRow(f.last));
        let Some((_, &SvgRow(top))) = visible.next() else {
            continue;
        };
        let end = visible.next_back().map_or(top, |(_, r)| r.0);
        let bottom = rows
            .next_numbered_after(SvgRow(end))
            .map_or(end, |SvgRow(next)| next.saturating_sub(1).max(end));
        // A parameter or scope end can be visible above or below the
        // expression, especially when a closure begins on a separate row.
        let mut first = top;
        let mut last = bottom;
        for col in &body.graph.columns {
            for dot in &col.drawn.dots {
                if let Some(&SvgRow(row)) = first_rows.get(&ModelRow(dot.row)) {
                    first = first.min(row);
                    last = last.max(row);
                }
            }
        }
        let mut y = get_y_axis_pos(first) - 23;
        for col in &body.graph.columns {
            let hash = col.drawn.hash;
            if let Some(&header) = vd.fn_start_lines.get(&hash) {
                let up = super::super::header_rows_up(&vd.raised_headers, hash);
                y = y.min(get_y_axis_pos(header) - crate::data::LINE_SPACE * up - 21);
            }
        }
        let mut border = Border {
            order,
            left,
            right,
            top: y.max(4),
            bottom: get_y_axis_pos(last) + 23,
        };
        if let Some(&(l, t, r, b)) = bands.ink.0.get(&order.2) {
            border.left = border.left.min(l).max(4);
            border.right = border.right.max(r);
            border.top = border.top.min(t).max(4);
            border.bottom = border.bottom.max(b);
        }
        frames.push((border, top, bottom, f));
    }
    frames.sort_by_key(|f| f.0.order);
    let mut nested = vec![false; frames.len()];
    for i in (0..frames.len()).rev() {
        let child = frames[i].0;
        if let Some(parent) = frames[..i].iter_mut().rev().find(|p| p.0.includes(child)) {
            parent.0.enclose(child);
            nested[i] = true;
        }
    }
    let mut out = String::new();
    let (mut width, mut height) = (0, 0);
    for ((border, top, bottom, frame), inside) in frames.into_iter().zip(nested) {
        let body = border.order.2.0;
        let shade = if inside { "0.025" } else { "0.07" };
        let (x, y) = (border.left, border.top);
        let (w, h) = (border.right - x, border.bottom - y);
        width = width.max((border.right + 4) as i32);
        height = height.max(border.bottom + 4);
        let rv = Rv::new(FRAME)
            .on(Stands::Frame, &frame.label)
            .rows(top, bottom)
            .identity(&Identity::of(body, &frame.mark));
        out.push_str(&format!(
            "        <g class=\"tooltip-trigger\" data-rv-hover=\"\"{}>\
             <rect class=\"closure-frame\" x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"8\" ry=\"8\" pointer-events=\"none\" \
             fill=\"var(--rv-line-number)\" fill-opacity=\"{shade}\" stroke=\"var(--rv-line-number)\" stroke-opacity=\"0.7\" stroke-width=\"1\" stroke-dasharray=\"5 3\"/>\
             <rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"8\" ry=\"8\" fill=\"none\" stroke=\"transparent\" stroke-width=\"7\" pointer-events=\"stroke\"/></g>\n",
            drawing.slot(rv)));
    }
    if out.is_empty() {
        return Default::default();
    }
    (
        format!("    <g id=\"closure_frames\">\n{out}    </g>\n"),
        width,
        height,
    )
}

#[test]
fn siblings_on_one_row_share_only_the_outside_frame() {
    let frame = |lo, hi, id, left| Border {
        order: (lo, Reverse(hi), BodyId(id)),
        left,
        top: 12,
        right: left + 40,
        bottom: 52,
    };
    let mut outer = frame(10, 70, 2, 20);
    let a = frame(16, 32, 3, 80);
    let b = frame(33, 66, 4, 140);
    assert!(outer.includes(a) && outer.includes(b));
    assert!(!a.includes(b) && !b.includes(a));
    outer.enclose(a);
    outer.enclose(b);
    assert!(outer.right > b.right && outer.top < a.top && outer.bottom > a.bottom);
}
