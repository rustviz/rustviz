
use crate::rows::{ModelRow, PanelLine, SvgRows};
use crate::data::{VisualizationData, FIRST_ROW_Y, LINE_SPACE, OLD_FIRST_ROW_Y};
use crate::svg::templates::*;
use crate::svg::themes::theme_css;
use crate::svg::{code_panel, rv_attrs, timeline_panel};
use handlebars::Handlebars;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Serialize)]
struct SvgData {
    visualization_name: String,
    css: String,
    colours: String,
    code: String,
    diagram: String,
    tl_id: String,
    tl_width: i32,
    height: i32,
}

/// Empty space kept below the last code line's text baseline, in px.
const BOTTOM_MARGIN: i32 = 25;

fn printed(panel:&rustviz_words::Panel,line:usize)->Option<usize> {
    panel.row(std::num::NonZeroUsize::new(line)?).map(|row|row.number().get())
}

/// Drop the source lines the plugin marked `// rustviz: hide` (the whole fn
/// body, plus its leading blank line) and shift every line-keyed structure
/// down to close the gap.
fn hide_source_lines(
    annotated_src_str: &str,
    source_rs_str: &str,
    visualization_data: &mut VisualizationData,
    panel: &rustviz_words::Panel,
) -> (String, String) {
    if panel.is_complete() {
        return (annotated_src_str.to_string(), source_rs_str.to_string());
    }
    let pruned_a: String = annotated_src_str
        .lines()
        .enumerate()
        .filter(|(i, _)| printed(panel,i+1).is_some())
        .map(|(_, l)| l)
        .collect::<Vec<_>>()
        .join("\n");
    let pruned_s: String = source_rs_str
        .lines()
        .enumerate()
        .filter(|(i, _)| printed(panel,i+1).is_some())
        .map(|(_, l)| l)
        .collect::<Vec<_>>()
        .join("\n");

    // Drop fn_start_lines pointing into a hidden range (the fn is gone), shift the rest.
    visualization_data.fn_start_lines.retain(|_,line| {
        let Some(number)=printed(panel,*line) else {return false};
        *line=number;
        true
    });

    (pruned_a, pruned_s)
}

/// Force a blank source line before each non-first fn that doesn't already
/// have one: its column headers go there. Returns the padded annotated and
/// plain sources and the visual rows of the blanks inserted.
fn insert_blank_rows(
    annotated_src_str: &str,
    source_rs_str: &str,
    visualization_data: &mut VisualizationData,
) -> (String, String, HashSet<usize>) {
    let a_lines_orig: Vec<&str> = annotated_src_str.lines().collect();
    let s_lines_orig: Vec<&str> = source_rs_str.lines().collect();

    #[expect(clippy::disallowed_methods, reason = "sorted on the next statement")]
    let mut sorted_fn_starts: Vec<usize> = visualization_data
        .fn_start_lines
        .values()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    sorted_fn_starts.sort();

    let mut needs_blank_at: Vec<usize> = Vec::new();
    for &src_f in sorted_fn_starts.iter().skip(1) {
        if src_f < 2 {
            continue;
        }
        let prev = a_lines_orig.get(src_f - 2).map(|s| s.trim()).unwrap_or("");
        if !prev.is_empty() {
            needs_blank_at.push(src_f);
        }
    }

    let synthetic_blank_rows: HashSet<usize> = needs_blank_at
        .iter()
        .enumerate()
        .map(|(i, src)| src + i)
        .collect();

    let (new_a_str, new_s_str) = if needs_blank_at.is_empty() {
        (annotated_src_str.to_string(), source_rs_str.to_string())
    } else {
        let blanks_at = |line: usize| needs_blank_at.iter().filter(|&&l| l == line).count();
        let mut new_a: Vec<String> = Vec::with_capacity(a_lines_orig.len() + needs_blank_at.len());
        let mut new_s: Vec<String> = Vec::with_capacity(s_lines_orig.len() + needs_blank_at.len());
        for (i, line) in a_lines_orig.iter().enumerate() {
            new_a.extend(std::iter::repeat_n(String::new(), blanks_at(i + 1)));
            new_a.push((*line).to_string());
        }
        for (i, line) in s_lines_orig.iter().enumerate() {
            new_s.extend(std::iter::repeat_n(String::new(), blanks_at(i + 1)));
            new_s.push((*line).to_string());
        }
        let blanks = needs_blank_at.clone();
        let shift = |line: usize| -> usize { line + blanks.iter().filter(|&&f| f <= line).count() };
        #[expect(
            clippy::disallowed_methods,
            clippy::iter_over_hash_type,
            reason = "updates each value on its own"
        )]
        for v in visualization_data.fn_start_lines.values_mut() {
            *v = shift(*v);
        }
        (new_a.join("\n"), new_s.join("\n"))
    };
    (new_a_str, new_s_str, synthetic_blank_rows)
}

/// Reserve blank visual rows below source lines whose model arrows stack or
/// form half-row bundles (`timeline_panel::plan_arrow_stack_rows`), absorbing
/// into pre-existing blank lines below and shifting `fn_start_lines` into
/// visual-row space.
fn compute_line_insertions(
    source_rs_str: &str,
    visualization_data: &mut VisualizationData,
    visible_lines: &[usize],
    synthetic_blank_rows: &HashSet<usize>,
    ctx: &mut super::RenderCtx,
) -> HashMap<usize, usize> {
    fn shift_starts(
        visualization_data: &mut VisualizationData,
        extras_by_iter: &std::collections::BTreeMap<usize, usize>,
    ) {
        #[expect(
            clippy::disallowed_methods,
            clippy::iter_over_hash_type,
            reason = "updates each value on its own"
        )]
        for fn_line in visualization_data.fn_start_lines.values_mut() {
            let before: usize = extras_by_iter.range(..*fn_line).map(|(_, &n)| n).sum();
            *fn_line += before;
        }
    }

    let lines: Vec<&str> = source_rs_str.lines().collect();

    // Iteratively reserve blank rows until `plan_arrow_stack_rows` reports no
    // further room needed on the actual shifted geometry (1 pass for ~97% of pages,
    // at most 3 passes for densely stacked rows). `plan_arrow_stack_rows` already
    // accounts for pre-existing blank lines in `provisional_row_lines`, so any
    // `extra` it returns is strictly additional rows needed beyond them.
    let orig_fn_starts = visualization_data.fn_start_lines.clone();
    let mut extras_by_iter: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
    let mut iter_of_src: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
    {
        let mut real_idx: usize = 0;
        for iter_idx in 1..=lines.len() {
            if synthetic_blank_rows.contains(&iter_idx) { continue; }
            if let Some(&src_line) = visible_lines.get(real_idx) {
                iter_of_src.insert(src_line, iter_idx);
                real_idx += 1;
            }
        }
    }

    for _ in 0..2 {
        let mut provisional_row_lines: Vec<Option<usize>> = vec![None];
        let mut real_idx: usize = 0;
        for iter_idx in 1..=lines.len() {
            if synthetic_blank_rows.contains(&iter_idx) {
                provisional_row_lines.push(None);
                continue;
            }
            if visible_lines.get(real_idx).is_none() {
                provisional_row_lines.push(None);
                continue;
            }
            real_idx += 1;
            provisional_row_lines.push(Some(real_idx));
            if let Some(&ex) = extras_by_iter.get(&iter_idx) {
                for _ in 0..ex { provisional_row_lines.push(None); }
            }
        }
        visualization_data.fn_start_lines = orig_fn_starts.clone();
        shift_starts(visualization_data, &extras_by_iter);
        visualization_data.rows = SvgRows::new(
            provisional_row_lines
                .iter()
                .map(|line| {
                    line.and_then(|line| Some((ModelRow(*visible_lines.get(line - 1)?), PanelLine(line))))
                })
                .collect(),
        );
        let more = timeline_panel::plan_arrow_stack_rows(visualization_data, ctx);
        visualization_data.rows = None;
        let mut changed = false;
        for (src_line, n) in more {
            if n > 0 {
                if let Some(&iter_idx) = iter_of_src.get(&src_line) {
                    *extras_by_iter.entry(iter_idx).or_default() += n;
                    changed = true;
                }
            }
        }
        if !changed { break; }
    }

    // Build final `line_insertion_map` and shift `fn_start_lines` into final visual-row space.
    let mut line_insertion_map: HashMap<usize, usize> = HashMap::new();
    let mut visual_row: usize = 1;
    let mut real_idx: usize = 0;
    for iter_idx in 1..=lines.len() {
        if synthetic_blank_rows.contains(&iter_idx) {
            visual_row += 1;
            continue;
        }
        if visible_lines.get(real_idx).is_none() {
            visual_row += 1;
            continue;
        }
        real_idx += 1;
        if let Some(&to_insert) = extras_by_iter.get(&iter_idx) {
            if to_insert > 0 {
                line_insertion_map.insert(visual_row, to_insert);
                visual_row += to_insert;
            }
        }
        visual_row += 1;
    }

    visualization_data.fn_start_lines = orig_fn_starts;
    shift_starts(visualization_data, &extras_by_iter);

    line_insertion_map
}

pub(crate) fn render_svg(
    annotated_src_str: &str,
    source_rs_str: &str,
    visualization_data: &mut VisualizationData,
    panel: &rustviz_words::Panel,
    ctx: &mut super::RenderCtx,
) -> (String, String, i32) {
    let visible_lines: Vec<_> = (1..=source_rs_str.lines().count())
        .filter(|line| printed(panel,*line).is_some())
        .collect();
    let (post_hide_a, post_hide_s) =
        hide_source_lines(annotated_src_str, source_rs_str, visualization_data, panel);
    let (new_a_str, new_s_str, synthetic_blank_rows) = insert_blank_rows(
        post_hide_a.as_str(),
        post_hide_s.as_str(),
        visualization_data,
    );
    let line_insertion_map = compute_line_insertions(
        new_s_str.as_str(),
        visualization_data,
        &visible_lines,
        &synthetic_blank_rows,
        ctx,
    );

    let a_lines = new_a_str.lines();
    let s_lines = new_s_str.lines();

    let mut handlebars = Handlebars::new();
    handlebars.register_escape_fn(handlebars::no_escape);
    assert!(handlebars
        .register_template_string("code_svg_template", CODE_PANEL_TEMPLATE)
        .is_ok());
    assert!(handlebars
        .register_template_string("timeline_svg_template", TIMELINE_PANEL_TEMPLATE)
        .is_ok());

    let mut max_x_space: i64 = 0;
    let (code_panel_string, num_lines, row_lines) = code_panel::render_code_panel(
        a_lines,
        s_lines,
        &mut max_x_space,
        &line_insertion_map,
        &synthetic_blank_rows,
    );
    visualization_data.rows = SvgRows::new(
        row_lines
            .iter()
            .map(|line| {
                line.and_then(|line| Some((ModelRow(*visible_lines.get(line - 1)?), PanelLine(line))))
            })
            .collect(),
    );
    ctx.rows.clone_from(&visualization_data.rows);
    let (timeline_panel_string, max_width, min_height) = if visualization_data.rows.is_some() {
        timeline_panel::render_timeline_panel(visualization_data, ctx)
    } else {
        (String::new(), 0, 0)
    };

    let bodies = std::rc::Rc::clone(&ctx.bodies);
    let page = rv_attrs::Page {
        columns: &ctx.columns,
        header: &|hash| bodies.iter().flat_map(|b| &b.graph.columns).find(|c| c.drawn.hash==hash).map(|c|&c.header),
    };
    let (timeline_panel_string, marks) =
        rv_attrs::finalize(&timeline_panel_string, &ctx.drawing, visualization_data.rows.as_ref(), &page);
    ctx.marks = marks;
    if let Some(rows) = &visualization_data.rows { rv_attrs::code_marks(&ctx.code, rows, &page, &mut ctx.marks); }
    let code_panel_width = std::cmp::max(400, (max_x_space as i32) * 9 + 40);
    let colours = Colours::new(&ctx.code, visualization_data);
    let mut svg_data = SvgData {
        visualization_name: "vis".to_owned(),
        colours: colours.attribute(),
        css: theme_css(colours.count())
            + CSS_TEMPLATE
            + &colours.css(max_hash_in(&code_panel_string).max(max_hash_in(&timeline_panel_string))),
        code: code_panel_string,
        diagram: timeline_panel_string,
        tl_id: "tl_".to_owned() + "vis",
        tl_width: code_panel_width,
        height: ((num_lines + 1) * LINE_SPACE as i32 + BOTTOM_MARGIN
            - (OLD_FIRST_ROW_Y - FIRST_ROW_Y) as i32)
            .max(min_height),
    };

    let final_code_svg_content = handlebars.render("code_svg_template", &svg_data).unwrap();
    svg_data.tl_width = std::cmp::max(max_width, 200);
    let final_timeline_svg_content = handlebars
        .render("timeline_svg_template", &svg_data)
        .unwrap();

    // A column of a variable of the same name as another in a separate
    // scope is named with marks the output doesn't show (#598). Tooltips are
    // already XML-escaped.
    use crate::code::display_text;
    let timeline = display_text(&final_timeline_svg_content);
    (
        display_text(&final_code_svg_content),
        timeline,
        svg_data.height,
    )
}
