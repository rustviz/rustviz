//! Stroke and cell titles from the drawing model and MIR state table.

use std::collections::{BTreeMap, BTreeSet};
use rustc_hir::def_id::DefId;
use crate::facts::table::{Cell, Init, };
use crate::svg_generator::data::{
    ApproxNote, NoteEvent, ResourceAccessPoint, 
    
};

pub(crate) const CHECKED_PATH_TOOLTIP: &str = "This path never runs. Rust's borrow checker still checks it. The following describes the checked path only.&lt;br&gt;";
pub(crate) const UNREACHED_CODE_TOOLTIP: &str = "This code never runs. If execution reached it, the following would apply. ";
pub(crate) const LET_ELSE_SUCCESS_TOOLTIP: &str = "The following applies only if the pattern matches. ";

pub(crate) fn unreachable_title(checked: bool, title: &str) -> String {
    let prefix = if checked { CHECKED_PATH_TOOLTIP } else { UNREACHED_CODE_TOOLTIP };
    format!("{prefix}{title}")
}

/// Column metadata lookup within a compiler body (no timeline history).
pub(crate) trait ColumnIndex {
    fn places(&self, body: DefId, rap: &ResourceAccessPoint) -> Vec<crate::facts::PlaceId>;
    fn column_for_place(&self, body: DefId, place: &crate::facts::PlaceId) -> Option<&ResourceAccessPoint>;
}

pub(crate) fn has_partial_move(cell: &Cell) -> bool {
    cell.init == Init::Partly
        || cell.parts.as_ref().is_some_and(|p| !p.moved.is_empty() || !p.maybe.is_empty())
}

/// Labels are presentation of the model's complete typed target set. Region
/// occupancy never supplies a missing target, including for call results.
pub(crate) fn reference_target_labels(targets: &[crate::facts::draw_model::ReferenceTarget]) -> BTreeSet<String> {
    // Two routes to one MIR place do not imply two referents.
    // Prefer a common reborrow description only when every route agrees.
    targets.iter().map(|target| {
        let name = target.place.to_html();
        let name = if target.caller { format!("the caller's value (initially {name})") } else { name };
        let name = if target.element { format!("an element of {name}") }
            else if target.within { format!("data within {name}") } else { name };
        let same = |other: &crate::facts::draw_model::ReferenceTarget|
            other.place.id() == target.place.id() && other.caller == target.caller
            && other.within == target.within && other.element == target.element && other.constant == target.constant;
        match &target.reborrow {
            Some(via) if targets.iter().all(|other| !same(other) || other.reborrow == target.reborrow) =>
                format!("{name} (reborrowed through {})", via.to_html()),
            _ => name,
        }
    }).collect()
}

/// An approximation note attached to a dot.
#[derive(Clone, PartialEq)]
pub(crate) enum DotNote {
    Loop(String),
    Other(String),
    /// A `let … else` binding's store, which runs only on the path where
    /// the pattern matched (N2). With the line of its pattern, as the code
    /// panel numbers it, where that isn't the row it is drawn on (c6_08:
    /// rule 4 draws it past the `else` block).
    LetElseSuccess(Option<usize>),
}

impl DotNote {
    pub(crate) fn text(&self) -> String {
        match self {
            DotNote::Loop(t) => t.clone(),
            DotNote::Other(t) => t.clone(),
            // (D41: in the single renderer, the unwind sentence is an
            // option, `RV_UNWIND_NOTES=1`.)
            DotNote::LetElseSuccess(None) => LET_ELSE_SUCCESS_TOOLTIP.trim_end().to_owned(),
            DotNote::LetElseSuccess(Some(line)) => format!("{}The pattern is matched at L{line}; this is drawn here, where the `let … else` statement ends.", LET_ELSE_SUCCESS_TOOLTIP),
        }
    }
}

/// A dot's tooltip with its approximation notes, each on a line of its
/// own after the events' text (which stays as it was).
pub(crate) fn with_approx_notes(title: String, notes: &[DotNote]) -> String {
    let qualifies = |note: &DotNote| matches!(note, DotNote::LetElseSuccess(_));
    let mut lines: Vec<_> = notes.iter().filter(|n| qualifies(n)).map(DotNote::text).collect();
    if !title.is_empty() {
        lines.push(title);
    }
    lines.extend(notes.iter().filter(|n| !qualifies(n)).map(DotNote::text));
    lines.join("&lt;br&gt;")
}

/// Mutable view of one pending dot for [`apply_approx_notes`].
pub(crate) trait ApproxDot {
    fn hash(&self) -> u64;
    fn row(&self) -> usize;
    fn is_event(&self) -> bool;
    fn events(&self) -> &[&'static str];
    fn projected_access(&self) -> bool;
    fn push_note(&mut self, note: DotNote);
}

/// Puts each approximation note on the event dots it belongs to
/// (see `ApproxNote`). `rows` gives a dot's SVG row's model row.
pub(crate) fn apply_approx_notes<D: ApproxDot>(
    dots: &mut [D],
    notes: &[ApproxNote],
    rows: &crate::row_space::SvgRows,
) {
    let mut by_col: BTreeMap<u64, Vec<(usize, usize)>> = BTreeMap::new();
    for (i, dot) in dots.iter().enumerate() {
        if !dot.is_event() {
            continue;
        }
        let line = rows.model_row(crate::row_space::SvgRow(dot.row())).0;
        by_col.entry(dot.hash()).or_default().push((line, i));
    }
    let add = |dots: &mut [D], at: Vec<usize>, note: DotNote| {
        for i in at {
            dots[i].push_note(note.clone());
        }
    };
    for note in notes {
        if let ApproxNote::SourceRow { hash, line, event, text } = note {
            let mut anchors = by_col.get(hash).into_iter().flatten().filter(|(row, i)| {
                row == line
                    && dots[*i].events().iter().any(|drawn| match event {
                        NoteEvent::Access => {
                            matches!(*drawn, "duplicate" | "move" | "static_lend" | "mutable_lend")
                                || dots[*i].projected_access()
                        }
                        NoteEvent::Parameter => matches!(*drawn, "init_ref_param" | "acquire"),
                        NoteEvent::Initialize => {
                            matches!(*drawn, "acquire" | "static_borrow" | "mutable_borrow")
                        }
                        NoteEvent::Acquire => *drawn == "acquire",
                        NoteEvent::Borrow => matches!(*drawn, "static_borrow" | "mutable_borrow"),
                        NoteEvent::ScopeEnd => {
                            matches!(*drawn, "ref_go_out_of_scope" | "owner_go_out_of_scope")
                        }
                    })
            });
            if let Some(&(_, i)) = anchors.next() {
                if anchors.next().is_none() {
                    add(dots, vec![i], DotNote::Other(text.clone()));
                }
            }
        }
    }
}
