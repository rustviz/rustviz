use rustc_span::source_map::SourceMap;
use rustc_span::{BytePos, Span};
use rustviz_page::rows::ModelRow;

/// Rows of spans: the only place a span's line is looked up.
pub(crate) trait RowOf {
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
