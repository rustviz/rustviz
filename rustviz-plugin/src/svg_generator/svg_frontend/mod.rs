pub mod svg_generation;
pub mod timeline_panel;
pub mod arrow_cost;
mod arrow_layout;
pub mod code_panel;
pub mod line_styles;
pub mod templates;
pub mod themes;
pub mod syntax;
pub mod rv_attrs;
pub(crate) mod titles;
pub(crate) mod layout;
pub(crate) mod statement;
pub(crate) mod tooltip_merge;
pub(crate) mod render_ctx;
pub(crate) use render_ctx::RenderCtx;

pub(crate) mod text_claims;
pub(crate) mod page_texts;
