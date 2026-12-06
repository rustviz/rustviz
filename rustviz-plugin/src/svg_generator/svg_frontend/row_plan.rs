//! Project the state table onto each drawn compiler leg.

use super::timeline_panel::{get_y_axis_pos};
use crate::facts::table::{Init, ObservedCell, RowCell, RowPlanColumn};
use crate::svg_generator::data::{BranchData, ResourceAccessPoint, VisualizationData};

/// Where an event's dot sits: its row, and an offset off the row's line.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Boundary {
    pub row: usize,
    offset: i64,
}

impl Boundary {
    pub(crate) fn at(row: usize, offset: i64) -> Self {
        Self { row, offset }
    }
}

pub(crate) fn boundary_y(boundary: Boundary) -> i64 {
    get_y_axis_pos(boundary.row) + boundary.offset
}


#[derive(Clone, Copy)]
pub(crate) struct DrawCell<'a>(ObservedCell<'a>);

impl<'a> DrawCell<'a> {
    pub(crate) fn fact(&self) -> RowCell<'a> {
        self.0.cell
    }

    pub(crate) fn state(&self) -> crate::svg_generator::data::State {
        match self.fact() {
            Ok(cell) => crate::svg_generator::data::display_cell(cell),
            // The storage MIR reserves to receive a temporary is not a
            // source-level binding. Its lifeline starts when it has a value.
            Err(cell) if cell.init == Init::Unassigned => crate::svg_generator::data::State::OutOfScope,
            Err(cell) => crate::svg_generator::data::display_synthetic_cell(cell),
        }
    }
}

/// These cells describe the selected successor and its own normal join
/// edges. The join's common continuation (including any later store of
/// the branch result) is a separate boundary on the parent leg.
pub(crate) fn arm_cell<'a>(
    vd: &'a VisualizationData, rap: &ResourceAccessPoint, arm: &BranchData, joining: bool,
) -> Option<DrawCell<'a>> {
    if arm.imaginary.is_some() || joining && arm.diverges {
        return None;
    }
    let function = *vd.fn_source_lines.get(rap.hash())?;
    let place = drawing_column(vd, rap);
    vd.state_table.row_plan_arm(function, place, arm.source?, joining).map(DrawCell)
}

fn drawing_column<'a>(vd: &'a VisualizationData, rap: &'a ResourceAccessPoint) -> RowPlanColumn<'a> {
    RowPlanColumn {
        name: rap.name(),
        local: rap.scope_local(),
        locals: vd.row_layout.column_locals.get(rap.hash()),
        synthetic: vd.row_layout.synthetic_places.get(rap.hash()),
    }
}




