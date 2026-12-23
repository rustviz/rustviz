use crate::svg_generator::{
  data::{ApproxNote, VisualizationData},
  svg_frontend::svg_generation
};
use anyhow::Result;
use serde::Serialize;
use std::collections::HashSet;

/// The rendered visualization. This is also the plugin's output format:
/// it is printed to stdout as one JSON object and read back by
/// `rustviz-lib`'s `PluginOutput`, so the two structs must agree.
#[derive(Serialize)]
pub struct Rustviz {
  /// SVG for the code panel (the annotated source listing).
  pub code_panel: String,
  /// SVG for the timeline panel.
  pub timeline_panel: String,
  /// Height in px shared by both panels.
  pub height: i32,
  /// RustViz 3 facts (`RV3_FACTS`, see `crate::facts`); absent otherwise.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub facts: Option<serde_json::Value>,
  /// What each mark says, as data (`RV_CLAIMS`): its id and its sentences,
  /// with their kind, places, lines and conditions. For tests and checks.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub claims: Option<serde_json::Value>,
  /// What the drawing tests judge the figure by (`RV3_CHECKS=1`): `marks`,
  /// its marks as a typed list, and `rustc`, the compiler's own events, read
  /// apart from everything the figure is made of. Absent otherwise.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub checks: Option<serde_json::Value>,
  /// What the reader of this figure must be told: its text is missing.
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub warnings: Vec<String>,
  /// What this figure leaves out by design.
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub notes: Vec<String>,
}

impl Rustviz {
  #[allow(clippy::too_many_arguments)]
  pub(crate) fn new(
    a_src_str: &str,
    src_str: &str,
    drawing_columns: crate::body_columns::DrawingColumns,
    hidden_source_lines: HashSet<usize>,
    approx_notes: Vec<ApproxNote>,
    state_table: crate::facts::table::StateTable,
    ctx: &mut crate::svg_generator::svg_frontend::RenderCtx,
  ) -> Result<Rustviz>{
    /* ******************************************
            --- Build VisualizationData ---
    ****************************************** */
    let fn_start_lines = drawing_columns.fn_start_lines();
    let mut vd = VisualizationData {
      timelines: drawing_columns.timelines,
      fn_start_lines,
      fn_source_lines: drawing_columns.fn_source_lines,
      shadow_notes: drawing_columns.shadow_notes,
      approx_notes,
      rows: None,
      raised_headers: HashSet::new(),
      state_table,
      column_places: drawing_columns.column_places,
      synthetic_places: drawing_columns.synthetic_places,
      call_raps: drawing_columns.call_raps,
      callee_raps: drawing_columns.callee_raps,
      macro_raps: drawing_columns.macro_raps,
      binding_columns: drawing_columns.binding_columns,
    };
    /* ******************************************
            --- Render SVG images ---
    ****************************************** */
    let (code_panel, timeline_panel, height) =
      svg_generation::render_svg(a_src_str, src_str, &mut vd, &hidden_source_lines, ctx);
    let (code_panel, timeline_panel) = (crate::utils::xml_chars(code_panel), crate::utils::xml_chars(timeline_panel));
    Ok(Rustviz { code_panel, timeline_panel, height, facts: None, claims: None, checks: None, warnings: Vec::new(), notes: Vec::new() })
  }
}
