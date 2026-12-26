//! Explicit per-render context passed through analysis and SVG generation,
//! replacing all former thread-local channels and per-render `Box::leak`s.

use std::collections::BTreeMap;
use std::rc::Rc;

use super::timeline_panel::{
    single::SingleBody,
    ArrowPass,
};

#[derive(Default)]
pub(crate) struct RenderCtx {
    /// The code panel's lines and the words in them.
    pub(crate) code: crate::code::CodeLines,
    /// Start byte of each source line before hiding any rows.
    pub(crate) starts: Vec<usize>,
    /// The figure's rows, once the code panel is laid out.
    pub(crate) rows: Option<crate::rows::SvgRows>,
    /// Single-source body models for the crate (replaces `single::BODIES`).
    pub(crate) bodies: Rc<Vec<SingleBody>>,
    /// Figure-local column serialization aliases (replaces `rv_attrs::COLUMN_IDS`).
    pub(crate) column_ids: BTreeMap<u64, String>,
    /// The elements described so far (`rv_attrs::Drawing::slot`).
    pub(crate) drawing: super::rv_attrs::Drawing,
    /// The page's columns: each one's body and places.
    pub(crate) columns: BTreeMap<u64, (crate::data::BodyId, Vec<rustviz_words::Place>)>,
    /// The finished page's marks (`rv_attrs::finalize`).
    pub(crate) marks: super::rv_attrs::Marks,
    /// Horizontal gap widenings requested by pass-1 routing when no corridor was free.
    pub(crate) extra_col_gaps: BTreeMap<i64, i64>,
    /// Active arrow-pass state (replaces `timeline_panel::ARROW_*` and the `Box::leak`s).
    pub(crate) arrows: ArrowPass,
    /// Each inline body's horizontal space, including its result arrows.
    pub(crate) bands: super::timeline_panel::single::closure_inline::Bands,
}
