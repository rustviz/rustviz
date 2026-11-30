//! Project a proved compiler continuation into the rows of one display leg.

use crate::facts::SourceArm;
use crate::facts::table::{Cell, FunctionStart, Init, StateTable};
use rustc_middle::mir::Local;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The branch event id and arm index identify a display leg. The trunk
/// has no branch id.
pub(super) type DisplayLeg = Option<(usize, usize)>;
pub(super) type PropagatedRows = BTreeMap<(u64, DisplayLeg, usize), Cell>;

pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("RV3_ROW_PROPAGATION").is_some_and(|v| v == "1"))
}

#[derive(Default)]
pub(super) struct RowPropagation<'a> {
    window: Option<(usize, &'a Cell)>,
}

impl<'a> RowPropagation<'a> {
    pub(super) fn clear(&mut self) {
        self.window = None;
    }

    pub(super) fn cell(&mut self, table: &'a StateTable, function: FunctionStart,
        (column, local): (&str, Local), path: &[SourceArm], rows: &[Option<usize>], row: usize,
    ) -> Option<&'a Cell> {
        if self.window.is_some_and(|(end, _)| row >= end) {
            self.clear();
        }
        if let Some(&Some(source)) = rows.get(row) {
            if let Some((next, cell)) = table.row_continuation(function, column, source, path) {
                self.clear();
                // The edge provides the destination. Source numbers only
                // project it into the code panel.
                let target = rows[row + 1..].iter().position(|line| *line == Some(next));
                if let Some(offset) = target.filter(|_| cell.local == Some(local)
                    && (cell.is_unrestricted_owner()
                        || cell.init == Init::Unassigned && !cell.may && !cell.borrowck_maybe && !cell.always_assigned))
                {
                    self.window = Some((row + 1 + offset, cell));
                }
            }
        }
        self.window.filter(|(end, _)| row < *end).map(|(_, cell)| cell)
    }
}
