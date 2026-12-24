//! Model rows number the input, SVG rows include the space added for
//! headers and arrow lanes, and panel lines count only the visible source.
//! `SvgRows` relates all three after layout.

/// A line of the user's file, as rustc's source map numbers it (1-based).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub struct ModelRow(pub usize);

/// A row of the drawn figure, counting the rows the renderer adds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SvgRow(pub usize);

/// The line number the code panel prints on a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PanelLine(pub usize);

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
        self.rows[..=r]
            .iter()
            .rev()
            .find_map(|l| *l)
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
        self.rows
            .iter()
            .flatten()
            .map(|(m, p)| (m.0, p.0))
            .collect()
    }

    /// The line the code panel prints on the model row, if it is shown.
    pub fn panel_line_of(&self, model: ModelRow) -> Option<PanelLine> {
        self.rows
            .iter()
            .flatten()
            .find(|(m, _)| *m == model)
            .map(|(_, p)| *p)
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
