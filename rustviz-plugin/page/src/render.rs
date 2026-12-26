//! One complete input. Only layout work and optional exports are local
//! to the render. Nothing here reads a file, an environment or a compiler.
use crate::{
    code::{xml_chars, CodeLines},
    data::{Columns, VisualizationData},
    plan::Body,
    svg::{page_texts, svg_generation, timeline_panel::single, RenderCtx},
    syntax::Syntax,
};
use rustviz_words::Panel;
use serde::Serialize;
use serde_json::{json, Value};
use std::rc::Rc;

#[derive(Serialize)]
pub struct Figure {
    pub code: CodeLines,
    pub syntax: Syntax,
    pub columns: Columns,
    pub panel: Panel,
    pub bodies: Vec<Body>,
}

/// Which inspection data to keep alongside the two SVGs.
#[derive(Default)]
pub struct Export {
    pub claims: bool,
    pub checks: bool,
}

#[derive(Serialize)]
pub struct Panels {
    pub code_panel: String,
    pub timeline_panel: String,
    pub height: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claims: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks: Option<Value>,
}

impl Figure {
    pub fn render(mut self, export: Export) -> Panels {
        for body in &mut self.bodies {
            single::positions(&mut body.graph.columns);
        }
        let (source, markup) = self.code.panels(&self.syntax);
        let mut ctx = RenderCtx {
            code: self.code,
            starts: self.syntax.starts,
            columns: self.columns.places,
            column_ids: self.columns.aliases,
            bodies: Rc::new(self.bodies),
            ..Default::default()
        };
        let mut data = VisualizationData::new(self.columns.timelines);
        let (code, timeline, height) =
            svg_generation::render_svg(&markup, &source, &mut data, &self.panel, &mut ctx);
        let texts = page_texts::Texts::from_marks(&ctx.marks);
        let written = crate::svg::pieces::Written {
            starts: &ctx.starts,
            code: &ctx.code,
            panel: &self.panel,
        };
        let mut bullets = export.checks.then(page_texts::Bullets::new);
        let timeline = page_texts::put_at(&timeline, &ctx.marks, &texts, Some(&written), bullets.as_mut());
        let claims = export.claims.then(|| texts.claims(&ctx.marks));
        let checks = export.checks.then(|| {
            json!({
                "rows":ctx.rows.as_ref().map(|r|r.printed()),
                "picture":single::inventory(&ctx.bodies),
                "strands":single::strands(&ctx.bodies),
                "passes":ctx.bodies.iter().filter_map(|b| {
                    let col=b.graph.columns.iter().find(|c|!c.lines.is_empty() || !c.strand.is_empty())?;
                    Some((b.function.body.0,&*col.drawn.paths))
                }).collect::<Vec<_>>(),
                "steps":texts.steps(&ctx.marks),
                "bullets":bullets,
                "marks":ctx.marks,
            })
        });
        // Conditions can quote source containing a control character.
        // Apply XML conversion after writing their attributes as well.
        Panels {
            code_panel: xml_chars(code),
            timeline_panel: xml_chars(timeline),
            height,
            claims,
            checks,
        }
    }
}
