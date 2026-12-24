use anyhow::Result;
use rustviz_page::Panels;
use serde::Serialize;
use std::{fs, path::PathBuf};

/// The rendered visualization. This is also the plugin's output format:
/// it is printed to stdout as one JSON object and read back by
/// `rustviz-lib`'s `PluginOutput`, so the two structs must agree.
#[derive(Serialize)]
pub struct Rustviz {
    #[serde(flatten)]
    pub panels: Panels,
    /// The optional compiler inventory. It is independent of rendering.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facts: Option<serde_json::Value>,
    /// What the reader of this figure must be told: its text is missing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// What this figure leaves out by design.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Rustviz {
    pub(crate) fn emit(&self, mut path: PathBuf, write_to_cwd: bool) -> Result<()> {
        if write_to_cwd {
            path.pop();
            fs::write(path.join("vis_code.svg"), &self.panels.code_panel)?;
            fs::write(path.join("vis_timeline.svg"), &self.panels.timeline_panel)?;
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
