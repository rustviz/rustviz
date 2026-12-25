//! The extent of each inline closure, beneath its timeline marks.
//! Each border answers for the captures of one compiler body.

use super::super::rv_attrs::{FRAME, Identity, Rv, Stands};
use std::cmp::Reverse;

/// The borders of two bodies sharing a line need different horizontal
/// positions. Give the outside body the outside border. After the end
/// of a body, a later closure can use its position again.
#[derive(Default)]
struct Borders {
    last: Vec<usize>,
}

impl Borders {
    fn place(&mut self, first: usize, last: usize) -> usize {
        if let Some(i) = self.last.iter().position(|&end| end < first) {
            self.last[i] = last;
            i
        } else {
            self.last.push(last);
            self.last.len() - 1
        }
    }
}

pub(crate) fn frames_svg(vd: &crate::data::VisualizationData, bodies: &[super::SingleBody], width: i32, drawing: &super::super::rv_attrs::Drawing) -> String {
    use crate::rows::{ModelRow, SvgRow};
    use crate::data::LINE_SPACE;
    use super::super::layout::get_y_axis_pos;

    let Some(rows) = vd.rows.as_ref() else { return String::new() };
    let first_rows = rows.first_svg_rows();
    let mut frames: Vec<_> = bodies.iter().filter_map(|body| {
        let f = body.closure_frame.as_ref()?;
        let mut visible = first_rows.range(ModelRow(f.first)..=ModelRow(f.last));
        let (_, &SvgRow(top)) = visible.next()?;
        let end = visible.next_back().map_or(top, |(_, line)| line.0);
        // The rows added below the last line for its arrows belong
        // within the same box.
        let bottom = rows.next_numbered_after(SvgRow(end))
            .map_or(end, |SvgRow(next)| next.saturating_sub(1).max(end));
        Some((top, bottom, body.function.body.0, f))
    }).collect();
    frames.sort_by_key(|&(top, bottom, body, _)| (top, Reverse(bottom), body));

    let mut borders = Borders::default();
    let levels: Vec<_> = frames.iter().map(|&(top, bottom, ..)| borders.place(top, bottom)).collect();
    let depth = borders.last.len().saturating_sub(1).max(1) as i32;
    let space = (width - 28).max(0) / 2;
    let mut out = String::new();
    for ((top, bottom, body, frame), level) in frames.into_iter().zip(levels) {
        // Keep side targets seven pixels wide. When many closures
        // occupy one row, share the available width among all of them
        // instead of putting the last several on the same border.
        let level = level as i32;
        let inset = (level * 9).min(level * space / depth);
        let x = 4 + inset;
        let w = (width - x * 2).max(0);
        let pad = 2 + i64::from((level * 4).min(9));
        let shade = if level == 0 { "0.07" } else { "0.025" };
        let half = LINE_SPACE / 2;
        let y = get_y_axis_pos(top) - half + pad;
        let h = get_y_axis_pos(bottom) + half - pad - y;
        let rv = Rv::new(FRAME).on(Stands::Frame, &frame.label).rows(top, bottom)
            .identity(&Identity::of(body, &frame.mark));
        out.push_str(&format!(
            "        <g class=\"tooltip-trigger\" data-rv-hover=\"\"{}>\
             <rect class=\"closure-frame\" x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"8\" ry=\"8\" pointer-events=\"none\" \
             fill=\"var(--rv-line-number)\" fill-opacity=\"{shade}\" stroke=\"var(--rv-line-number)\" stroke-opacity=\"0.7\" stroke-width=\"1\" stroke-dasharray=\"5 3\"/>\
             <rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"8\" ry=\"8\" fill=\"none\" stroke=\"transparent\" stroke-width=\"7\" pointer-events=\"stroke\"/></g>\n",
            drawing.slot(rv)));
    }
    if out.is_empty() { return out; }
    format!("    <g id=\"closure_frames\">\n{out}    </g>\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_overlapping_body_has_its_own_edge() {
        let mut borders = Borders::default();
        assert_eq!(borders.place(4,11),0);
        assert_eq!(borders.place(4,4),1);
        assert_eq!(borders.place(4,4),2);
        assert_eq!(borders.place(5,7),1);
        assert_eq!(borders.place(7,8),2);
        assert_eq!(borders.place(8,9),1);
        assert_eq!(borders.place(12,12),0);
    }
}
