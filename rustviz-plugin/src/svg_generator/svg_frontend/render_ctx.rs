//! Explicit per-render context passed through analysis and SVG generation,
//! replacing all former thread-local channels and per-render `Box::leak`s.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::expr_visitor_utils::BindingNameCache;
use super::timeline_panel::{
    single::SingleBody,
    ArrowPass,
};

#[derive(Default)]
pub(crate) struct RenderCtx {
    /// The code panel's lines and the words in them.
    pub(crate) code: crate::annotated_source_gen::words::CodeLines,
    /// The functions with a word in the code panel.
    pub(crate) source_functions: std::collections::HashSet<u64>,
    /// The figure's rows, once the code panel is laid out.
    pub(crate) rows: Option<crate::row_space::SvgRows>,
    /// Per-compilation binding-name cache (replaces `expr_visitor_utils::BINDING_NAMES`).
    pub(crate) bindings: BindingNameCache,
    /// Single-source body models for the crate (replaces `single::BODIES`).
    pub(crate) bodies: Rc<Vec<SingleBody>>,
    /// Notes for column headers produced by `single::render` (replaces `single::HEADER_NOTES`),
    /// each with its S5 statement tokens.
    pub(crate) header_notes: BTreeMap<u64, Vec<(String, Vec<String>)>>,
    /// Figure-local column serialization aliases (replaces `rv_attrs::COLUMN_IDS`).
    pub(crate) column_ids: BTreeMap<u64, String>,
    /// The elements described so far (`rv_attrs::Drawing::slot`).
    pub(crate) drawing: super::rv_attrs::Drawing,
    /// The page's columns: each one's body (`DefIndex`) and places.
    pub(crate) columns: BTreeMap<u64, (u32, Vec<crate::facts::PlaceId>)>,
    /// The finished page's marks (`rv_attrs::finalize`).
    pub(crate) marks: crate::facts::marks::Marks,
    /// The way each arrow took when the rows were planned (`arrow_layout`).
    pub(crate) arrow_ways: BTreeMap<usize, usize>,
    /// Active arrow-pass state (replaces `timeline_panel::ARROW_*` and the `Box::leak`s).
    pub(crate) arrows: ArrowPass,
}

impl RenderCtx {
    pub(crate) fn new() -> Self {
        Self::default()
    }

}
