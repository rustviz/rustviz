//! Shade overlapping source ranges as one rectangle beneath the marks.
//! A frame has no event and answers no pointer.

use crate::checker::Frame;
use super::super::rv_attrs::{FRAME, Rv, Stands};

pub(crate) fn frames_svg(vd: &crate::svg_generator::data::VisualizationData, bodies: &[super::SingleBody], width: i32, drawing: &super::super::rv_attrs::Drawing) -> String {
    use rustviz_page::rows::{ModelRow, SvgRow};
    use crate::svg_generator::data::LINE_SPACE;
    use super::super::layout::get_y_axis_pos;
    let Some(rows) = vd.rows.as_ref() else { return String::new() };
    let first_rows = rows.first_svg_rows();
    let mut frames:Vec<Frame>=Vec::new();
    let mut own:Vec<_>=bodies.iter().filter_map(|b| b.closure_frame.as_ref()).collect();
    own.sort_by_key(|f| (f.first, f.last));
    for f in own {
        match frames.last_mut() {
            Some(prev) if f.first <= prev.last => {
                prev.last = prev.last.max(f.last);
                if prev.label != f.label { prev.label = "closure".to_owned(); }
            }
            _ => frames.push(f.clone()),
        }
    }
    let mut out = String::new();
    for frame in &frames {
        // (The frame's top row: its first row shown, or the next one.)
        let Some((_, &SvgRow(top))) = first_rows.range(ModelRow(frame.first)..=ModelRow(frame.last)).next() else { continue };
        let Some((_, &SvgRow(bottom_first))) = first_rows.range(ModelRow(frame.first)..=ModelRow(frame.last)).next_back() else { continue };
        // (The last row of the frame's last line: the rows added below it
        // for its arrows are its own.)
        let bottom = rows.next_numbered_after(SvgRow(bottom_first)).map_or(bottom_first, |SvgRow(next)| next.saturating_sub(1).max(bottom_first));
        let half = LINE_SPACE / 2;
        let y = get_y_axis_pos(top) - half + 2;
        let h = get_y_axis_pos(bottom) + half - 2 - y;
        let rv = Rv::new(FRAME).on(Stands::Frame, &frame.label).rows(top, bottom);
        out.push_str(&format!(
            "        <rect class=\"closure-frame\" x=\"4\" y=\"{y}\" width=\"{}\" height=\"{h}\" rx=\"8\" ry=\"8\" \
             style=\"fill:var(--rv-line-number);fill-opacity:0.07;stroke:var(--rv-line-number);stroke-opacity:0.7;stroke-width:1;stroke-dasharray:5 3;\" \
             pointer-events=\"none\"{}/>\n",
            (width - 8).max(0), drawing.slot(rv)));
    }
    if out.is_empty() { return out; }
    format!("    <g id=\"closure_frames\">\n{out}    </g>\n")
}

