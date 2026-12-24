use crate::svg_generator::{data::VisualizationData, svg_frontend::svg_generation};
use anyhow::Result;
use rustviz_page::data::Timeline;
use serde::Serialize;
use std::collections::BTreeMap;
use std::{fs, path::PathBuf};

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
    pub(crate) fn draw(
        syntax: &rustviz_page::syntax::Syntax,
        timelines: BTreeMap<u64, Timeline>,
        panel: rustviz_words::Panel,
        ctx: &mut crate::svg_generator::svg_frontend::RenderCtx,
    ) -> Rustviz {
        let (source, markup) = ctx.code.panels(syntax);
        let mut vd = VisualizationData::new(timelines);
        let (code_panel, timeline_panel, height) =
            svg_generation::render_svg(&markup, &source, &mut vd, &panel, ctx);
        let code_panel = rustviz_page::code::xml_chars(code_panel);
        Rustviz {
            code_panel,
            timeline_panel,
            height,
            facts: None,
            claims: None,
            checks: None,
            warnings: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub(crate) fn emit(&self, mut path: PathBuf, write_to_cwd: bool) -> Result<()> {
        if write_to_cwd {
            path.pop();
            fs::write(path.join("vis_code.svg"), &self.code_panel)?;
            fs::write(path.join("vis_timeline.svg"), &self.timeline_panel)?;
            if let Some(facts) = &self.facts {
                fs::write(
                    path.join("vis_facts.json"),
                    serde_json::to_string_pretty(facts)?,
                )?;
            }
        } else {
            println!("{}", serde_json::to_string(self)?);
        }
        Ok(())
    }
}
