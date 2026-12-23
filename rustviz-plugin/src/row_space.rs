//! Row spaces (CR59, CR60). A figure numbers its rows in three ways, and
//! mixing them up puts a mark or a line number on the wrong row, so each
//! has its own type:
//!
//! - [`ModelRow`]: a line of the user's file as rustc's source map numbers
//!   it (1-based). Spans, MIR locations and the fact model (the row model,
//!   the state table, the draw model) all use it. [`RowOf`] is the one way
//!   to get one from a span or a byte position.
//! - [`SvgRow`]: a row of the drawn figure. The renderer adds rows the
//!   source doesn't have (blank rows before a function or around a
//!   conditional, rows arrows are stacked on), so SVG rows run ahead of
//!   model rows. Row 0 is unused.
//! - [`PanelLine`]: the line number the code panel prints on a row, which
//!   the figure's `data-rv-*` ids and the contract checker record. It
//!   differs from the model row when `// rustviz: hide` hides lines.
//!
//! [`SvgRows`] converts between them once the code panel is laid out.

use rustc_span::source_map::SourceMap;
use rustc_span::{BytePos, Span};

/// A line of the user's file, as rustc's source map numbers it (1-based).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub struct ModelRow(pub usize);

/// A row of the drawn figure, counting the rows the renderer adds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SvgRow(pub usize);

/// The line number the code panel prints on a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PanelLine(pub usize);

/// Rows of spans: the only place a span's line is looked up.
pub trait RowOf {
    fn source_map(&self) -> &SourceMap;

    /// The row the byte position is on, and its 0-based column (in chars).
    fn row_col_at(&self, pos: BytePos) -> (ModelRow, usize) {
        let loc = self.source_map().lookup_char_pos(pos);
        (ModelRow(loc.line), loc.col.0)
    }

    /// The row the byte position is on.
    fn row_at(&self, pos: BytePos) -> ModelRow {
        self.row_col_at(pos).0
    }

    /// The row a span starts on. (A macro's span is the macro's own: pass
    /// `span.source_callsite()` for the row of the code that invokes it.)
    fn row_of(&self, span: Span) -> ModelRow {
        self.row_at(span.lo())
    }

    /// The row a span ends on.
    fn end_row_of(&self, span: Span) -> ModelRow {
        self.row_at(span.hi())
    }

    /// Where a span starts as the editor shows it: its row and its 1-based
    /// column (`L3:C9`).
    fn start_of(&self, span: Span) -> (ModelRow, usize) {
        let (row, col) = self.row_col_at(span.lo());
        (row, col + 1)
    }
}

impl RowOf for SourceMap {
    fn source_map(&self) -> &SourceMap {
        self
    }
}

impl RowOf for rustc_middle::ty::TyCtxt<'_> {
    fn source_map(&self) -> &SourceMap {
        self.sess.source_map()
    }
}

/// The model row and the panel line of each SVG row, once the code panel
/// is laid out (`code_panel::render_code_panel`). It always numbers at
/// least one row, so every SVG row has a nearest numbered row: no lookup
/// below needs a fallback.
#[derive(Clone, Debug)]
pub struct SvgRows {
    /// Per SVG row: the model row it shows and the line the panel prints
    /// on it, `None` for a row the renderer adds.
    rows: Vec<Option<(ModelRow, PanelLine)>>,
}

impl SvgRows {
    /// `None` when no row shows a line of the source (a figure with no
    /// code to draw).
    pub fn new(rows: Vec<Option<(ModelRow, PanelLine)>>) -> Option<Self> {
        rows.iter().any(Option::is_some).then_some(SvgRows { rows })
    }

    /// The numbered row nearest `r`: `r` itself, else the nearest one
    /// above it (below it, above the first numbered row).
    fn nearest(&self, r: SvgRow) -> (ModelRow, PanelLine) {
        let r = r.0.min(self.rows.len() - 1);
        self.rows[..=r].iter().rev().find_map(|l| *l)
            .or_else(|| self.rows[r..].iter().find_map(|l| *l))
            .expect("`SvgRows::new` keeps only tables with a numbered row")
    }

    /// The line the code panel prints on SVG row `r`, or for a row the
    /// renderer added, the nearest numbered row's.
    pub fn panel_line(&self, r: SvgRow) -> PanelLine {
        self.nearest(r).1
    }

    /// The model row SVG row `r` shows, or for a row the renderer added,
    /// the nearest numbered row's.
    pub fn model_row(&self, r: SvgRow) -> ModelRow {
        self.nearest(r).0
    }

    /// Whether any of SVG rows `rows` shows a line of the source.
    pub fn any_numbered(&self, rows: std::ops::RangeInclusive<usize>) -> bool {
        self.rows.get(rows).is_some_and(|rows| rows.iter().any(Option::is_some))
    }

    /// Each model row's first SVG row, in order.
    pub fn first_svg_rows(&self) -> std::collections::BTreeMap<ModelRow, SvgRow> {
        let mut first = std::collections::BTreeMap::new();
        for (r, row) in self.rows.iter().enumerate() {
            if let Some((model, _)) = row {
                first.entry(*model).or_insert(SvgRow(r));
            }
        }
        first
    }

    /// The line the code panel prints for each model row it shows.
    pub fn printed(&self) -> std::collections::BTreeMap<usize, usize> {
        self.rows.iter().flatten().map(|(m, p)| (m.0, p.0)).collect()
    }

    /// The line the code panel prints on the model row, if it is shown.
    pub fn panel_line_of(&self, model: ModelRow) -> Option<PanelLine> {
        self.rows.iter().flatten().find(|(m, _)| *m == model).map(|(_, p)| *p)
    }

    /// The first SVG row strictly after `r` that displays a later source line.
    pub fn next_numbered_after(&self, r: SvgRow) -> Option<SvgRow> {
        let cur = self.panel_line(r);
        self.rows
            .iter()
            .enumerate()
            .skip(r.0.saturating_add(1))
            .find_map(|(i, row)| row.filter(|(_, p)| *p > cur).map(|_| SvgRow(i)))
    }
}

thread_local! {
    /// The figure being rendered: each shown model row's panel line.
    static SHOWN_LINES: std::cell::RefCell<std::collections::BTreeMap<usize, usize>> = Default::default();
}

/// Sets the panel line of each shown model row for the figure about to be
/// traced and rendered (`plugin.rs`, once the hidden lines are known),
/// for [`shown_line`].
pub fn set_shown_lines(lines: std::collections::BTreeMap<usize, usize>) {
    SHOWN_LINES.with(|s| *s.borrow_mut() = lines);
}

/// txfix27 C059: the line number a tooltip prints for model row `row`
/// ("last used at L11"), which is the line the code panel prints there.
/// It differs from the model row below lines `// rustviz: hide` removes
/// from the panel (a hidden `fn pick` above `main`: "L13" named the third
/// line *after* the one meant). A row the panel doesn't show, or one
/// before any figure is laid out, keeps its own number.
pub fn shown_line(row: impl std::borrow::Borrow<usize>) -> usize {
    let row = *row.borrow();
    SHOWN_LINES.with(|s| s.borrow().get(&row).copied().unwrap_or(row))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn added_rows_take_the_nearest_numbered_row() {
        let line = |n| Some((ModelRow(n + 10), PanelLine(n)));
        let rows = SvgRows::new(vec![None, None, line(1), None, line(2)]).unwrap();
        assert_eq!(rows.panel_line(SvgRow(0)), PanelLine(1));
        assert_eq!(rows.panel_line(SvgRow(3)), PanelLine(1));
        assert_eq!(rows.model_row(SvgRow(4)), ModelRow(12));
        assert_eq!(rows.panel_line(SvgRow(99)), PanelLine(2));
        assert_eq!(rows.panel_line_of(ModelRow(12)), Some(PanelLine(2)));
        assert_eq!(rows.first_svg_rows().get(&ModelRow(11)), Some(&SvgRow(2)));
        assert!(SvgRows::new(vec![None, None]).is_none());
    }
}
