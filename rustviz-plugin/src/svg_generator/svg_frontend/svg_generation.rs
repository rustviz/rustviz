extern crate handlebars;

use crate::row_space::{ModelRow, PanelLine, SvgRows};
use crate::svg_generator::data::{VisualizationData, FIRST_ROW_Y, LINE_SPACE, OLD_FIRST_ROW_Y};
use crate::svg_generator::svg_frontend::templates::*;
use crate::svg_generator::svg_frontend::themes::theme_css;
use crate::svg_generator::svg_frontend::{code_panel, rv_attrs, timeline_panel};
use handlebars::Handlebars;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Serialize)]
struct SvgData {
    visualization_name: String,
    css: String,
    code: String,
    diagram: String,
    tl_id: String,
    tl_width: i32,
    height: i32,
    /// Attributes for the timeline's root `<svg>` that draw nothing
    /// (`rv_attrs::fact_boundaries_attr`).
    tl_rv: String,
}

/// Empty space kept below the last code line's text baseline, in px.
const BOTTOM_MARGIN: i32 = 25;

/// Drop the source lines the plugin marked `// rustviz: hide` (the whole fn
/// body, plus its leading blank line) and shift every line-keyed structure
/// down to close the gap.
fn hide_source_lines(
    annotated_src_str: &str,
    source_rs_str: &str,
    visualization_data: &mut VisualizationData,
    hide_lines: &HashSet<usize>,
) -> (String, String) {
    if hide_lines.is_empty() {
        return (annotated_src_str.to_string(), source_rs_str.to_string());
    }
    #[expect(clippy::disallowed_methods, reason = "sorted on the next line")]
    let mut sorted: Vec<usize> = hide_lines.iter().copied().collect();
    sorted.sort();
    let removed_set: HashSet<usize> = hide_lines.clone();
    // Number of hidden lines strictly less than `l`.
    let removed_before = move |l: usize| -> usize { sorted.iter().take_while(|&&r| r < l).count() };
    let shift = |l: usize| -> usize { l - removed_before(l) };

    let pruned_a: String = annotated_src_str
        .lines()
        .enumerate()
        .filter(|(i, _)| !removed_set.contains(&(i + 1)))
        .map(|(_, l)| l)
        .collect::<Vec<_>>()
        .join("\n");
    let pruned_s: String = source_rs_str
        .lines()
        .enumerate()
        .filter(|(i, _)| !removed_set.contains(&(i + 1)))
        .map(|(_, l)| l)
        .collect::<Vec<_>>()
        .join("\n");

    // Drop fn_start_lines pointing into a hidden range (the fn is gone), shift the rest.
    visualization_data
        .fn_start_lines
        .retain(|_, l| !removed_set.contains(l));
    #[expect(
        clippy::disallowed_methods,
        clippy::iter_over_hash_type,
        reason = "updates each value on its own"
    )]
    for v in visualization_data.fn_start_lines.values_mut() {
        *v = shift(*v);
    }

    // Prune source anchors before shifting rows so a hidden note
    // cannot land on the event that takes its place.
    visualization_data.approx_notes.retain(|note| {
        !matches!(
            note,
            crate::svg_generator::data::ApproxNote::SourceRow { line, .. }
                if removed_set.contains(line)
        )
    });
    for note in visualization_data.approx_notes.iter_mut() {
        note.map_lines(shift);
    }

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
    let lines: Vec<&str> = source_rs_str.lines().collect();

    // Pass 1: a provisional `SvgRows` so `timeline_panel::plan_arrow_stack_rows`
    // can plan the exact arrows `model_arrow_events` draws on each source line.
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
    }

    visualization_data.rows = SvgRows::new(
        provisional_row_lines
            .iter()
            .map(|line| {
                line.and_then(|line| Some((ModelRow(*visible_lines.get(line - 1)?), PanelLine(line))))
            })
            .collect(),
    );
    let stack_rows_by_src = timeline_panel::plan_arrow_stack_rows(visualization_data, ctx);
    visualization_data.rows = None;

    // Pass 2: absorb `stack_rows` into pre-existing blank lines below and
    // shift `fn_start_lines` into final visual-row space.
    let mut line_insertion_map: HashMap<usize, usize> = HashMap::new();
    let mut extras_at_post_blank: Vec<(usize, usize)> = Vec::new();
    let mut visual_row: usize = 1;
    let mut real_idx: usize = 0;

    for iter_idx in 1..=lines.len() {
        if synthetic_blank_rows.contains(&iter_idx) {
            visual_row += 1;
            continue;
        }
        let Some(&src_line) = visible_lines.get(real_idx) else {
            visual_row += 1;
            continue;
        };
        real_idx += 1;
        let stack_rows = stack_rows_by_src.get(&src_line).copied().unwrap_or(0);
        let to_insert = if stack_rows > 0 {
            let trailing_blanks = lines[iter_idx..]
                .iter()
                .take_while(|l| l.trim().is_empty())
                .count();
            stack_rows.saturating_sub(trailing_blanks)
        } else {
            0
        };
        if to_insert > 0 {
            line_insertion_map.insert(visual_row, to_insert);
            extras_at_post_blank.push((iter_idx, to_insert));
            visual_row += to_insert;
        }
        visual_row += 1;
    }

    #[expect(
        clippy::disallowed_methods,
        clippy::iter_over_hash_type,
        reason = "updates each value on its own"
    )]
    for fn_line in visualization_data.fn_start_lines.values_mut() {
        let extras_before: usize = extras_at_post_blank
            .iter()
            .take_while(|&&(l, _)| l < *fn_line)
            .map(|&(_, n)| n)
            .sum();
        *fn_line += extras_before;
    }

    line_insertion_map
}

pub(crate) fn render_svg(
    annotated_src_str: &str,
    source_rs_str: &str,
    visualization_data: &mut VisualizationData,
    hide_lines: &HashSet<usize>,
    ctx: &mut super::RenderCtx,
) -> (String, String, i32) {
    let visible_lines: Vec<_> = (1..=source_rs_str.lines().count())
        .filter(|line| !hide_lines.contains(line))
        .collect();
    let (post_hide_a, post_hide_s) =
        hide_source_lines(annotated_src_str, source_rs_str, visualization_data, hide_lines);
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

    ctx.source_functions = ctx.code.0.iter().filter(|(row, _)| !hide_lines.contains(row))
        .flat_map(|(_, line)| &line.words).filter(|w| w.function).map(|w| w.hash).collect();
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
        model: &|body| bodies.iter().find(|b| b.function.body.index.as_u32() == body).map(|b| &b.model),
    };
    let (timeline_panel_string, marks) =
        rv_attrs::finalize(&timeline_panel_string, &ctx.drawing, visualization_data.rows.as_ref(), &page);
    ctx.marks = marks;
    if let Some(rows) = &visualization_data.rows { rv_attrs::code_marks(&ctx.code, rows, &page, &mut ctx.marks); }
    let mut tl_rv = String::new();
    let unreachable = visualization_data
        .state_table
        .unreachable_rows()
        .filter_map(|((line, col), row)| {
            let line = visible_lines.binary_search(&line).ok()? + 1;
            let row = visible_lines.binary_search(&row).ok()? + 1;
            Some(format!("{line}:{col}:{row}"))
        })
        .collect::<Vec<_>>()
        .join(" ");
    if !unreachable.is_empty() {
        tl_rv.push_str(&format!(" data-rv-unreachable-rows=\"{unreachable}\""));
    }
    // S5e: what the drawing left out on purpose, for the contract check
    // (`RV3_CONTRACT=1` only: nothing is declared otherwise).
    let unplaced = std::mem::take(&mut ctx.unplaced);
    if !unplaced.is_empty() {
        tl_rv.push_str(&format!(" data-rv-unplaced=\"{}\"", unplaced.join(" ")));
    }

    let code_panel_width = std::cmp::max(400, (max_x_space as i32) * 9 + 40);
    let mut svg_data = SvgData {
        visualization_name: "vis".to_owned(),
        css: theme_css()
            + CSS_TEMPLATE
            + &hash_css(max_hash_in(&code_panel_string).max(max_hash_in(&timeline_panel_string))),
        code: code_panel_string,
        diagram: timeline_panel_string,
        tl_id: "tl_".to_owned() + "vis",
        tl_width: code_panel_width,
        height: ((num_lines + 1) * LINE_SPACE as i32 + BOTTOM_MARGIN
            - (OLD_FIRST_ROW_Y - FIRST_ROW_Y) as i32)
            .max(min_height),
        tl_rv,
    };

    let final_code_svg_content = handlebars.render("code_svg_template", &svg_data).unwrap();
    svg_data.tl_width = std::cmp::max(max_width, 200);
    let final_timeline_svg_content = handlebars
        .render("timeline_svg_template", &svg_data)
        .unwrap();

    // A column of a variable of the same name as another in a separate
    // scope is named with marks the output doesn't show (#598). Tooltips are
    // already serialized and XML-escaped by `statement::serialize_*` when each
    // SVG element is built.
    use crate::expr_visitor_utils::display_text;
    let timeline = display_text(&final_timeline_svg_content);
    // S5d: the per-mark contract records, from the marks of the final SVG
    // (`RV3_CONTRACT=1` only).
    let bodies = std::rc::Rc::clone(&ctx.bodies);
    ctx.contract.marks_from_svg(&timeline, visualization_data, &bodies);
    // geo7c: the cell checks, against the strokes the final SVG draws.
    ctx.contract.cells_from_svg(&timeline);
    (
        display_text(&final_code_svg_content),
        timeline,
        svg_data.height,
    )
}
