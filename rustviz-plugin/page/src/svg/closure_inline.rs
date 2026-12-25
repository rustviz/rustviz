//! Shade overlapping source ranges as one rectangle beneath the marks.
//! The border answers for all of the inline bodies it surrounds.

use crate::plan::Frame;
use super::super::rv_attrs::{FRAME, Identity, Rv, Stands};

pub(crate) fn frames_svg(vd: &crate::data::VisualizationData, bodies: &[super::SingleBody], width: i32, drawing: &super::super::rv_attrs::Drawing) -> String {
    use crate::rows::{ModelRow, SvgRow};
    use crate::data::LINE_SPACE;
    use super::super::layout::get_y_axis_pos;
    let Some(rows) = vd.rows.as_ref() else { return String::new() };
    let first_rows = rows.first_svg_rows();
    let mut frames:Vec<(Frame,Vec<Identity>)>=Vec::new();
    let mut own:Vec<_>=bodies.iter().filter_map(|b|
        Some((b.function.body.0,b.closure_frame.as_ref()?))).collect();
    own.sort_by_key(|(_,f)| (f.first, f.last));
    for (body,f) in own {
        let mark=Identity::of(body,&f.mark);
        match frames.last_mut() {
            Some((prev,marks)) if f.first <= prev.last => {
                prev.last = prev.last.max(f.last);
                if prev.label != f.label { prev.label = "closure".to_owned(); }
                marks.push(mark);
            }
            _ => frames.push((f.clone(),vec![mark])),
        }
    }
    let mut out = String::new();
    for (frame,marks) in frames {
        // (The frame's top row: its first row shown, or the next one.)
        let Some((_, &SvgRow(top))) = first_rows.range(ModelRow(frame.first)..=ModelRow(frame.last)).next() else { continue };
        let Some((_, &SvgRow(bottom_first))) = first_rows.range(ModelRow(frame.first)..=ModelRow(frame.last)).next_back() else { continue };
        // (The last row of the frame's last line: the rows added below it
        // for its arrows are its own.)
        let bottom = rows.next_numbered_after(SvgRow(bottom_first)).map_or(bottom_first, |SvgRow(next)| next.saturating_sub(1).max(bottom_first));
        let half = LINE_SPACE / 2;
        let y = get_y_axis_pos(top) - half + 2;
        let h = get_y_axis_pos(bottom) + half - 2 - y;
        let rv = Rv::new(FRAME).on(Stands::Frame, &frame.label).rows(top, bottom)
            .identity(&Identity::merge(marks));
        let w=(width-8).max(0);
        out.push_str(&format!(
            "        <g class=\"tooltip-trigger\" data-rv-hover=\"\"{}>\
             <rect class=\"closure-frame\" x=\"4\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"8\" ry=\"8\" pointer-events=\"none\" \
             style=\"fill:var(--rv-line-number);fill-opacity:0.07;stroke:var(--rv-line-number);stroke-opacity:0.7;stroke-width:1;stroke-dasharray:5 3;\"/>\
             <rect x=\"4\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"8\" ry=\"8\" fill=\"none\" stroke=\"transparent\" stroke-width=\"7\" pointer-events=\"stroke\"/></g>\n",
            drawing.slot(rv)));
    }
    if out.is_empty() { return out; }
    format!("    <g id=\"closure_frames\">\n{out}    </g>\n")
}

