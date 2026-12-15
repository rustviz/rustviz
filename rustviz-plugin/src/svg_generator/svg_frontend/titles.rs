//! Stroke and cell titles from the drawing model and MIR state table.

use std::collections::{BTreeMap, BTreeSet};

use rustc_hir::def_id::DefId;
use rustc_middle::mir::Local;

use crate::facts::schema::{DropLoanHolder, HolderType, Lent};
use crate::facts::table::{Cell, FunctionStart, Init, RowCell, StateTable};
use crate::svg_generator::data::{
    ApproxNote, LineState, MutRef, NoteEvent, ResourceAccessPoint, State,
    StaticRef, Struct,
};
use crate::svg_generator::hover_messages::{self, styled_name_html};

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
    fn unique_temp_root(&self, body: DefId, local: Local) -> Option<&ResourceAccessPoint>;
}

/// Model inputs for stroke and cell titles.
pub(crate) struct SideFacts<'a> {
    pub unreached_value: bool,
    pub in_arm: bool,
    pub installing: bool,
    pub pending: Option<&'a dyn Fn(&crate::facts::PlaceId) -> bool>,
    /// Fallback owner/closure title for a given `State` and whether to use the row.
    pub fallback_owner_title: &'a dyn Fn(&State, bool) -> String,
    /// RV3: the calls the compiler's desugaring makes in the body (`index`,
    /// `deref`, `next`, …), by callee name: never named as a holder (D13).
    pub protocol_calls: Option<&'a BTreeSet<String>>,
    /// CR26: for a loan passed to a call whose result keeps it after the
    /// call returns (`v.iter()` feeding `.map(..).sum()`), that result by
    /// its callee (D46.4, "the `Iter` returned by `v.iter`"), already styled:
    /// it holds the borrow, not the call.
    pub call_result_holder: Option<&'a dyn Fn(usize) -> Option<String>>,
    /// True when MIR value-flow proves the given reference holder definitely
    /// no longer points to this lender on any path at this point (e.g.
    /// `*r2 = &mut b` unconditionally repointing `r1` away from `a`).
    pub holder_repointed_away: Option<&'a dyn Fn(&[crate::facts::PlaceId], &[usize]) -> bool>,
    /// Trunk observations diverge, but do not prove a repoint on this arm.
    pub uncertain_repoint: Option<&'a dyn Fn(&[crate::facts::PlaceId], &[usize]) -> bool>,
    /// A reference can select another field instead of this one.
    pub alternative_field: Option<&'a dyn Fn(&crate::facts::PlaceId) -> bool>,
    /// hfix1 C4: for a loan and the holder a title would name, the
    /// variables that keep the loan instead, where rustc's facts don't
    /// count that holder as used after the stroke's row (maybe none).
    pub stale_holder: Option<&'a dyn Fn(usize, &crate::facts::PlaceId) -> Option<Vec<crate::facts::PlaceId>>>,
    /// txfix28 C087: for a loan and a holder, whether the holder is given
    /// another reference on a later row of the stroke: it doesn't hold the
    /// loan on every row (never "r holds a shared borrow" there).
    pub repointed_in_stroke: Option<&'a dyn Fn(usize, &crate::facts::PlaceId) -> bool>,
}

impl<'a> SideFacts<'a> {
    /// Side facts for the single-source renderer: no walk side tables.
    pub(crate) fn for_model(
        unreached_value: bool,
        fallback_owner_title: &'a dyn Fn(&State, bool) -> String,
    ) -> Self {
        Self {
            unreached_value,
            in_arm: false,
            installing: false,
            pending: None,
            fallback_owner_title,
            protocol_calls: None,
            call_result_holder: None,
            holder_repointed_away: None,
            stale_holder: None,
            repointed_in_stroke: None,
            alternative_field: None,
            uncertain_repoint: None,
        }
    }
}

/// Model-driven fallback owner title (no walk history or `row_layout` reads).
pub(crate) fn model_owner_fallback_title(
    rap: &ResourceAccessPoint,
    state: &State,
    closure_move_captures: usize,
    cell: Option<&Cell>,
) -> String {
    if let State::FullPrivilege { s: LineState::Uninit } = state {
        return state.print_message_with_name(rap.name());
    }
    if matches!(state, State::RevokedPrivilege) && !rap.is_ref() {
        return hover_messages::state_lent_out(
            rap.name(),
            hover_messages::LentTo::Unknown,
            hover_messages::LentPlace::Owned { holds_value: rap.holds_value() },
            None,
        );
    }
    if rap.is_closure() {
        if let State::FullPrivilege { .. } = state {
            if closure_move_captures > 0 {
                // (The count is of the captures the closure owns and drops,
                // `BodyFacts::closure_captures`; a Copy value it captures by
                // value, a `bool`, isn't one, F040.)
                let n = styled_name_html(rap.name());
                let what = if rap.holds_value() { "value" } else { "resource" };
                return format!("{n} holds a closure {what} that owns {closure_move_captures} captured resource{}",
                    if closure_move_captures == 1 { "" } else { "s" });
            }
            return hover_messages::state_closure_full_privilege_no_resource(rap.name());
        }
    }
    // (txfix29 C081: a reference column lent out shared, the guard's `&s`
    // of `match s { t if t.len() > 1 => .. }`: its own value is the
    // reference, which needs no drop: "s's value", never "s's resource".)
    if rap.is_ref() {
        if let State::PartialPrivilege { .. } = state {
            return hover_messages::state_partial_privilege(rap.name(), true);
        }
    }
    if rap.holds_borrow() {
        if let State::FullPrivilege { .. } = state {
            let holds_value = rap.holds_value();
            if let Some(copy) = cell.and_then(Cell::option_ref_copy) {
                return hover_messages::state_value_holds_loans(rap.name(), copy, &[], false, holds_value);
            }
            return hover_messages::state_holder_full_privilege(rap.name(), holds_value);
        }
    }
    if rap.is_copy_owner() {
        match state {
            State::FullPrivilege { .. } => return hover_messages::state_full_privilege_copyable(rap.name()),
            State::PartialPrivilege { .. } => return hover_messages::state_partial_privilege(rap.name(), true),
            _ => {}
        }
    }
    if rap.holds_value() {
        match state {
            State::FullPrivilege { .. } => return hover_messages::state_full_privilege_value(rap.name()),
            State::PartialPrivilege { .. } => return hover_messages::state_partial_privilege(rap.name(), true),
            State::RevokedPrivilege => return hover_messages::state_value_revoked(rap.name()),
            _ => {}
        }
    }
    state.print_message_with_name(rap.name())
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

pub(crate) fn reference_lender_title(rap: &ResourceAccessPoint, lenders: &BTreeSet<String>) -> String {
    let name = styled_name_html(rap.name());
    if lenders.len() == 1 {
        let kind = if rap.is_mutref() { "mutable" } else { "shared" };
        format!("{name} is a {kind} reference to {}", lenders.first().unwrap())
    } else {
        format!("{name} can refer to {}", lenders.iter().cloned().collect::<Vec<_>>().join(" or "))
    }
}

/// Render a snapshot cell into its `(State, title)` pair.
#[allow(clippy::too_many_arguments)]
pub(crate) fn planned_segment<'a>(
    rap: &ResourceAccessPoint,
    table: &StateTable,
    function: Option<FunctionStart>,
    src_row: Option<usize>,
    state: State,
    cell: RowCell<'a>,
    arm: bool,
    stacked: bool,
    columns: &impl ColumnIndex,
    side: &SideFacts<'_>,
    cell_for: &impl Fn(&crate::facts::PlaceId) -> Option<&'a Cell>,
) -> Option<(State, String)> {
    match cell {
        Ok(cell) if rap.is_ref() && cell.init == Init::Maybe => {
            Some((state, hover_messages::state_maybe_init(rap.name(), cell)))
        }
        Ok(cell) if rap.is_ref() => {
            Some(reference_segment(&state, rap, table, function, Some(cell), columns, side))
        }
        // A closure moved on some paths only (an FnOnce call in one branch):
        // say so, and what it owns on the paths that keep it.
        Ok(owner) if rap.is_closure() && owner.init == Init::Maybe => {
            let holds = (side.fallback_owner_title)(&State::FullPrivilege { s: LineState::Full }, true);
            let title = match owner.cause {
                Some("moved") => format!(
                    "{}. On a path where it still holds the closure, {holds}",
                    hover_messages::state_maybe(rap.name(), owner.cause)
                ),
                _ => hover_messages::state_maybe(rap.name(), owner.cause),
            };
            Some((state, title))
        }
        Ok(owner) if !rap.is_closure() => owner_segment_of(
            rap, table, function?, src_row?, &state, owner, false, arm, stacked, columns, side, cell_for,
        ),
        // A temporary enum a pattern took fields out of: what each variant
        // it may hold has left to drop.
        Err(temp) if temp.variant_rest.is_some() => {
            let rest = temp.variant_rest.unwrap();
            let name = styled_name_html(rap.name());
            let title = match (rest.emptied, rest.kept) {
                (true, true) => format!("Depending on which alternative matched, {name} either has nothing left to drop or still owns part of its value, which is dropped with it"),
                (true, false) => format!("The pattern moved {name}'s payload out; nothing is left in {name} to drop"),
                _ => format!("Part of {name}'s payload was moved out; {name} still owns the rest, which is dropped with it"),
            };
            Some((state, title))
        }
        _ => {
            let title = (side.fallback_owner_title)(&state, true);
            Some((state, title))
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn owner_segment_of<'a>(
    rap: &ResourceAccessPoint,
    table: &StateTable,
    fn_line: FunctionStart,
    src: usize,
    layout: &State,
    cell: &Cell,
    imaginary: bool,
    arm: bool,
    stacked: bool,
    columns: &impl ColumnIndex,
    side: &SideFacts<'_>,
    cell_for: &impl Fn(&crate::facts::PlaceId) -> Option<&'a Cell>,
) -> Option<(State, String)> {
    let name = rap.name();
    let full = State::FullPrivilege { s: LineState::Full };
    if !imaginary
        && !arm
        && cell.init == Init::Partly
        && matches!(rap, ResourceAccessPoint::Struct(Struct { is_box: false, .. }))
        && trunk_ends_at_fields(table, fn_line, &cell.place, cell_for)
    {
        return None;
    }
    match cell.init {
        // Borrow checking still counts a checked-only path that keeps a
        // value: a use is E0382 and the scope end tests a drop flag.
        Init::Moved if cell.borrowck_maybe && !arm => {
            return Some((
                State::FullPrivilege { s: LineState::Uninit },
                hover_messages::state_moved_out(name, rap.holds_value()),
            ));
        }
        Init::Moved => return None,
        Init::Unassigned => {
            return Some((
                State::FullPrivilege { s: LineState::Uninit },
                hover_messages::state_uninitialized(name),
            ));
        }
        Init::Maybe => {
            let title = if cell.mixed_init.is_some() {
                hover_messages::state_maybe_init(name, cell)
            } else if cell.cause == Some("imaginary") && !rap.holds_value() && !rap.is_ref() {
                format!(
                    "{}. {}",
                    (side.fallback_owner_title)(&full, true),
                    hover_messages::state_maybe(name, cell.cause)
                )
            } else if (cell.always_assigned || cell.assigned_on_running_paths) && cell.cause == Some("unassigned") {
                hover_messages::state_imaginary_unassigned(name)
            } else if cell.borrowck_maybe && cell.cause != Some("unassigned") {
                // Every path that runs moved it out, so the plain reason it
                // can't be used is the move (mentioning the borrow checker's
                // unreachable path that kept it would not change the outcome).
                let me = hover_messages::styled_name_html(name);
                format!("{me} was moved out, so it can't be used here")
            } else {
                hover_messages::state_maybe(name, cell.cause)
            };
            return Some((layout.clone(), title));
        }
        Init::Own | Init::Partly => {}
    }
    if let Some(taken) = &cell.manually_taken {
        let mut title =
            hover_messages::state_manually_taken(name, &taken.inner, taken.maybe, rap.is_copy_owner());
        let wrapper = if cell.lent.is_empty() {
            full
        } else {
            let (state, borrow, ..) =
                owner_loan_title(rap, table, fn_line, cell, layout, false, arm, columns, side);
            title.push(' ');
            title.push_str(&borrow);
            state
        };
        return Some((State::ManuallyTaken { wrapper: Box::new(wrapper) }, title));
    }
    // A live loan of a part (a field, an element, a capture of one) restricts
    // the whole owner column, worded by the part (P1-3b).
    let part_loan = (!imaginary)
        .then(|| part_loan_state(layout, rap, table, fn_line, cell, columns, side, cell_for))
        .flatten();
    let part_loan_style = match part_loan {
        Some((st, Some(title))) => return Some((st, title)),
        Some((st, None)) => Some(st),
        None => None,
    };
    let parts = partly_moved_cell_title(rap, table, fn_line, src, cell, cell_for);
    let whole_title = parts.is_none() && cell.init == Init::Own;
    let mut title = parts.unwrap_or_else(|| {
        if cell.init == Init::Partly {
            hover_messages::state_unnamed_part(name, cell.unnamed_maybe || cell.may)
        } else {
            owner_value_title(rap, table, fn_line, cell, true, columns, side)
        }
    });
    if cell.lent.is_empty() {
        return Some((part_loan_style.unwrap_or(full), title));
    }
    let (state, mut loan_title, whole, keep_ownership) =
        owner_loan_title(rap, table, fn_line, cell, layout, imaginary, arm, columns, side);
    if !imaginary {
        if let Some(holder) = table.shared_drop_holder(fn_line, cell) {
            append_drop_holder(&mut loan_title, name, holder);
        }
    }
    if !whole_title || !whole || cell.option_ref_copy().is_some() || stacked || keep_ownership {
        // The value's own loans and a borrow of the value can coexist.
        title.push_str(". ");
        title.push_str(&loan_title);
    } else {
        title = loan_title;
    }
    // (A loan of an enum's payload restricts the owner's line, P1-3b.)
    Some((part_loan_style.unwrap_or(state), title))
}

/// Keep the sharing explanation and explain the drop obligation.
pub(crate) fn append_drop_holder(title: &mut String, name: &str, holder: &DropLoanHolder) {
    let start = if holder.some_paths { ". On some paths, the" } else { ". The" };
    let clause = format!(
        "{start} borrow checker keeps {} borrowed until the old value of {} is dropped",
        styled_name_html(name),
        styled_name_html(&holder.name)
    );
    if !title.contains(&clause) {
        title.push_str(&clause);
    }
}

/// The ownership clause for a cell with its whole value.
pub(crate) fn owner_value_title(
    rap: &ResourceAccessPoint,
    table: &StateTable,
    fn_line: FunctionStart,
    cell: &Cell,
    with_row: bool,
    columns: &impl ColumnIndex,
    side: &SideFacts<'_>,
) -> String {
    let name = rap.name();
    // Its initializer never completes (a closure call in it never returns):
    // the column's stroke holds no value, as its dots already say.
    if side.unreached_value {
        return format!(
            "A preceding closure call never returns, so {} is never initialized and holds no value",
            styled_name_html(name)
        );
    }
    // `typed_rap` supplies the MIR value type before titles are rendered.
    let holds_value = || rap.holds_value();
    if cell.holder_type != Some(HolderType::Primitive)
        && (rap.holds_borrow() || cell.option_ref_copy().is_some()) {
        return model_holder_title(rap, table, fn_line, cell, columns, side.installing);
    }
    if let Some(copy) = cell.option_ref_copy() {
        let mut lenders = BTreeSet::new();
        let mut temporary = false;
        for loan in cell
            .holds
            .iter()
            .chain(&cell.option_holds)
            .filter_map(|&id| table.loan(fn_line, id))
        {
            match loan.source {
                crate::facts::schema::LoanSource::Borrow => {
                    lenders.insert(Some(loan.projected.as_ref().map_or_else(
                        || styled_name_html(&loan.lender),
                        hover_messages::projected_place_html,
                    )));
                }
                crate::facts::schema::LoanSource::Temporary => temporary = true,
                _ => {}
            }
        }
        return hover_messages::state_value_holds_loans(
            name,
            copy,
            &lenders.into_iter().collect::<Vec<_>>(),
            temporary,
            holds_value(),
        );
    } else if cell.holder_type == Some(HolderType::Primitive) {
        return hover_messages::state_full_privilege_copyable(name);
    } else if rap.holds_borrow() && !cell.borrowed_from.is_empty() {
        let holds_value = holds_value();
        // An iterator can borrow data through raw pointers.
        let from = display_loan_sources(table, fn_line, name, &cell.borrowed_from, columns);
        // (Only constants' "static" loans: no place it borrows from.)
        if from.is_empty() { return hover_messages::state_holder_starts_empty(name, holds_value); }
        return hover_messages::state_holder_borrows_from(name, &from, holds_value);
    }
    (side.fallback_owner_title)(&State::FullPrivilege { s: LineState::Full }, with_row)
}

/// The region-only clause's hedge on what a holder's value contains. A
/// title that also names the contents (`stored_reference_title`: "`v1_iter`
/// is an iterator over data within `v1`") drops it (bkfix 9).
pub(crate) const REFERENCES_UNKNOWN: &str = "; this does not establish which references it contains";

/// Contents and lifetime restrictions have separate evidence in the cell.
/// Use the same clause at initialization and on the following stroke.
pub(crate) fn model_holder_title(
    rap: &ResourceAccessPoint,
    table: &StateTable,
    function: FunctionStart,
    cell: &Cell,
    columns: &impl ColumnIndex,
    installing: bool,
) -> String {
    use crate::facts::semantics::Occupancy;
    let name = rap.name();
    let n = styled_name_html(name);
    let mut title = match table.column_value_type(function, &cell.place) {
        Some(ty) => hover_messages::state_holder_starts_empty(name, !ty.resource),
        None => format!("{n} can hold references ({n} isn't a reference itself)"),
    };
    let ids = match &cell.occupancy {
        Occupancy::Empty => {
            // Empty at an observation need not mean empty throughout
            // this stroke. In particular a branch can install Some.
            if installing && cell.option_ref_copy().is_some() {
                title.push_str(". Only the Some variant contains a reference");
            } else {
                title.push_str(". It holds no reference here");
            }
            None
        }
        Occupancy::Definite(ids) | Occupancy::Alternatives(ids) | Occupancy::RegionRestrictionOnly(ids) => Some(ids),
        Occupancy::Unknown => None,
    };
    // (The lenders a "keeps … borrowed" clause has named: the optional
    // reference's usability clause below names only the others.)
    let mut kept: BTreeSet<String> = BTreeSet::new();
    let live_restrictions: BTreeSet<usize> = cell.holds.iter().chain(&cell.borrowed_from).chain(&cell.option_holds).copied().collect();
    if let Some(ids) = ids {
        let active: BTreeSet<usize> = if matches!(cell.occupancy, Occupancy::RegionRestrictionOnly(_))
            || !cell.place.projection.is_empty()
        {
            ids.clone()
        } else {
            ids.iter().copied().filter(|id| live_restrictions.contains(id)).collect()
        };
        let sources = display_loan_sources(table, function, name, &active, columns);
        // An unresolved member must not turn a subset into the whole value.
        if sources.iter().all(Option::is_some) && !sources.is_empty() {
            let names: Vec<_> = sources.into_iter().flatten().collect();
            if matches!(cell.occupancy, Occupancy::RegionRestrictionOnly(_)) {
                title.push_str(&format!(". The borrow checker tracks borrowed data from {} through {n}{REFERENCES_UNKNOWN}", names.join(" and ")));
            } else {
                title.push_str(&format!(". The borrow checker keeps {} borrowed while {n} is in use", names.join(" and ")));
                kept.extend(names);
            }
        }
    }
    if !matches!(cell.occupancy, Occupancy::RegionRestrictionOnly(_)) {
        let mut restrictions: BTreeSet<_> = cell.holds.iter().chain(&cell.borrowed_from).chain(&cell.option_holds).copied().collect();
        if let Some(actual) = ids { restrictions.retain(|id| !actual.contains(id)); }
        if !restrictions.is_empty() {
            title.push_str(&hover_messages::state_holder_tracks(name,
                &display_loan_sources(table, function, name, &restrictions, columns)));
        }
    }
    // Preserve the usability clause for optional references even when their
    // actual variant/payload is unknown. This is a restriction, not contents.
    if cell.option_ref_copy().is_some() {
        let restrictions = cell.holds.iter().chain(&cell.borrowed_from).chain(&cell.option_holds).copied().collect();
        let sources = display_loan_sources(table, function, name, &restrictions, columns);
        if !sources.is_empty() && sources.iter().all(Option::is_some) {
            let names: Vec<_> = sources.into_iter().flatten().filter(|s| !kept.contains(s)).collect();
            if !names.is_empty() {
                title.push_str(&format!(". The borrow checker keeps {} borrowed while {n} is in use", names.join(" and ")));
            }
        }
    }
    if cell.value_type.is_some_and(|t| t.copy) {
        title.push_str(". ");
        title.push_str(&hover_messages::state_full_privilege_copyable(name));
    }
    title
}

pub(crate) fn display_place(
    fn_line: FunctionStart,
    place: &str,
    id: Option<&crate::facts::PlaceId>,
    columns: &impl ColumnIndex,
) -> Option<String> {
    if !place.starts_with('(') {
        return Some(place.to_owned());
    }
    if id.and_then(|id| columns.column_for_place(fn_line.body, id)).is_some() {
        return Some(place.to_owned());
    }
    let mut depth = 0usize;
    let close = place.char_indices().find_map(|(i, c)| {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        None
    })?;
    let inner = &place[1..close];
    if let Some((base, _variant)) = inner.rsplit_once(" as ") {
        return display_place(fn_line, base, None, columns);
    }
    None
}

/// Keep loan identities until the column lookup. Two borrows of the
/// same source expression on one row can belong to different places.
pub(crate) fn display_loan_sources(
    table: &StateTable,
    function: FunctionStart,
    _column: &str,
    ids: &BTreeSet<usize>,
    columns: &impl ColumnIndex,
) -> Vec<Option<String>> {
    // (A constant's "static" loan is the fact layer's record of a reference
    // to a constant, `"b"`: the borrow checker lends no place there, so it
    // names no lender.)
    // Drop whole-deref reborrows (`*d2`) whose underlying non-caller, non-static
    // borrow (`s2`) is already in `ids`, so `*d2` and `s2` are not double-named.
    let redundant_reborrow = |id: usize| -> bool {
        let Some(loan) = table.loan(function, id) else { return false };
        if loan.payload.is_some() { return false; }
        let Some(through) = loan.through.as_deref() else { return false };
        loan.lender == format!("*{through}")
            && !loan.made_through.is_empty()
            && loan.made_through.iter().all(|&p| {
                table.loan(function, p).is_some_and(|pi| {
                    pi.source == crate::facts::schema::LoanSource::Borrow
                        && !table.static_data(function, p)
                        && (ids.contains(&p)
                            || pi.lender_place.is_some()
                                && ids.iter().any(|&other| {
                                    other != id
                                        && table.loan(function, other).is_some_and(|oi| {
                                            oi.source == crate::facts::schema::LoanSource::Borrow
                                                && oi.lender_place == pi.lender_place
                                        })
                                }))
                })
            })
    };
    ids.iter()
        .filter(|&&id| table.loan(function, id).is_none_or(|loan| !loan.is_constant()))
        .filter(|&&id| !redundant_reborrow(id))
        .map(|&id| {
            let loan = table.loan(function, id)?;
            if loan.source == crate::facts::schema::LoanSource::Temporary {
                let local = loan.lender_local?;
                let suffix = loan.temp_fields.as_deref()?;
                let root = columns.unique_temp_root(function.body, local)?;
                return Some(styled_name_html(&format!("{}{suffix}", root.name())));
            }
            loan.projected
                .as_ref()
                .map(hover_messages::projected_place_html)
                .or_else(|| {
                    // (txfix23 C014: a coercion through a reference the
                    // student wrote, `holder(r3)` with `r3: &Box<String>`
                    // (MIR `&**r3`), borrows the data behind it: rustc
                    // accepts `r3 = &other;` while the loan is live.)
                    loan.reference_phrase.as_ref().filter(|_| loan.deref_coercion)
                        .map(|written| if loan.through.as_deref() == Some(written.to_plain().as_str()) {
                            crate::facts::place_wording::data_behind(&written.to_html())
                        } else { written.to_html() })
                        .or_else(|| display_place(function, &loan.lender, loan.lender_place.as_ref(), columns)
                            .map(|p| styled_name_html(&p)))
                })
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}



/// The style and title of an owner column's line while loans restrict it
/// (the cell's `lent`), and whether those loans borrow all of it (not a
/// field or an element only).
#[allow(clippy::too_many_arguments)]
pub(crate) fn owner_loan_title(
    rap: &ResourceAccessPoint,
    table: &StateTable,
    fn_line: FunctionStart,
    cell: &Cell,
    layout: &State,
    frozen: bool,
    arm: bool,
    columns: &impl ColumnIndex,
    side: &SideFacts<'_>,
) -> (State, String, bool, bool) {
    let name = rap.name();
    // (txfix29 C081: a reference column's own value, the reference, needs
    // no drop: "s's value", never "s's resource", whatever it points to.)
    let value_noun = rap.holds_value() || rap.is_ref();
    let exclusive = cell.lent.iter().any(|l| l.kind.is_exclusive());
    let mut state = if exclusive {
        State::RevokedPrivilege
    } else {
        State::PartialPrivilege { s: LineState::Full }
    };
    let loans: Vec<_> = cell
        .lent
        .iter()
        .filter(|l| l.kind.is_exclusive() == exclusive)
        .collect();
    let borrowed: BTreeSet<_> = loans
        .iter()
        .filter_map(|l| table.loan(fn_line, l.loan).map(|info| info.lender.as_str()))
        .collect();
    let by: BTreeSet<_> = loans.iter().flat_map(|l| l.current_places.iter()).collect();
    let iterator = loans.first().and_then(|l| l.iterator)
        .is_some_and(|local| loans.iter().all(|l| l.iterator == Some(local)));
    let direct: BTreeSet<_> = loans.iter().filter_map(|l| table.loan(fn_line, l.loan)?.direct_holder.as_ref())
        .filter(|p| by.contains(p)).collect();
    let candidate = if direct.len() == 1 { direct.first() } else { by.first().filter(|_| by.len() == 1) };
    let holder_id = candidate.copied().filter(|p| loans.iter().all(|l| l.current_places.contains(*p)));
    // (hfix1 C4: a holder rustc doesn't count as used after this stroke's
    // row keeps nothing there; the one variable keeping every loan
    // instead is named, else none.)
    let replacement: Option<Option<crate::facts::PlaceId>> = holder_id.and_then(|p| {
        let f = side.stale_holder?;
        let reps: Vec<Vec<crate::facts::PlaceId>> = loans.iter().map(|l| f(l.loan, p)).collect::<Option<_>>()?;
        let first = reps.first()?.clone();
        Some((first.len() == 1 && reps.iter().all(|r| *r == first)).then(|| first[0].clone()))
    });
    let holder_id = match &replacement { Some(r) => r.as_ref(), None => holder_id };
    let holder_phrase = holder_id.and_then(|p| {
        table.column_name(fn_line, p).map(crate::facts::place_wording::PlacePhrase::code)
            .or_else(|| loans.iter().find_map(|l| table.loan(fn_line, l.loan)?.place_phrase(p)).cloned())
    });
    let holder = holder_id.and_then(|p| table.column_name(fn_line, p).or_else(|| loans.iter().find_map(|l| table.loan(fn_line, l.loan)?.place_wording(p))));
    let shown_holder = holder.and_then(|h| display_place(fn_line, h, holder_id, columns));
    let shown_holder_phrase = shown_holder.as_ref().map(|h| {
        holder_phrase.as_ref().filter(|ph| ph.to_plain() == *h).cloned()
            .unwrap_or_else(|| crate::facts::place_wording::PlacePhrase::code(h.clone()))
    });
    let holder = holder.filter(|_| shown_holder.is_some());
    let holder_rap = |_h: &str| holder_id.and_then(|p| columns.column_for_place(fn_line.body, p));
    let subject = borrowed.first().copied().filter(|_| borrowed.len() == 1);
    // Whether `h` holds every loan in `ls`, each of one lender (`borrowed`
    // of `ls`), as its direct holder or the reference it was forwarded to.
    let exact_for = |place: &crate::facts::PlaceId, ls: &[&Lent]| {
        if columns.column_for_place(fn_line.body, place).is_some_and(|r| r.is_closure()) {
            return true;
        }
        let borrowed: BTreeSet<_> = ls
            .iter()
            .filter_map(|l| table.loan(fn_line, l.loan).map(|info| info.lender.as_str()))
            .collect();
        let inherited = borrowed.first().is_some_and(|p| *p != name && rap.is_member());
        let sources = cell.holder_sources.get(place);
        borrowed.len() == 1
            && !side.alternative_field.is_some_and(|alternative| alternative(place))
            && !ls.iter().any(|l| side.repointed_in_stroke.is_some_and(|f| f(l.loan, place)))
            && ls.iter().all(|l| {
                !table.kept_through_drop(fn_line, l.loan, place)
                    && table.loan(fn_line, l.loan).is_some_and(|i| {
                        (i.direct_holders.contains(place) || l.forwarded_to.contains(place))
                            && (!inherited
                                || i.holder_stores
                                    .iter()
                                    .any(|store| store.complete && store.place.id() == *place))
                            && sources.is_some_and(|s| {
                                s.len() == 1
                                    && s.iter().all(|&id| {
                                        table
                                            .loan(fn_line, id)
                                            .is_some_and(|l| borrowed.contains(l.lender.as_str()))
                                    })
                            })
                    })
            })
            && !(exclusive && columns.column_for_place(fn_line.body, place).is_some_and(|r| r.is_ref() && !r.is_mutref()))
    };
    let exact = holder_id.is_some_and(|p| exact_for(p, &loans)) && !iterator;
    let exact_holder = shown_holder.as_deref().filter(|_| exact);
    // RV3: several shared loans live at once, each carried by one variable
    // (`r1` and `r2`, both `&s`): name them all. Whether every one is the
    // loan's proven holder decides the wording, as for one holder.
    let several_holders: Option<(Vec<String>, bool)> = (!exclusive && !iterator
        && holder.is_none() && !cell.may_lend && table.shared_drop_holder(fn_line, cell).is_none() && loans.len() > 1)
        .then(|| loans.iter().map(|l| {
            let p = l.current_places.first().filter(|_| l.current_places.len() == 1)?;
            if side.stale_holder.is_some_and(|f| f(l.loan, p).is_some()) { return None; }
            let h = table.column_name(fn_line, p).or_else(|| table.loan(fn_line, l.loan)?.place_wording(p))?;
            Some((display_place(fn_line, h, Some(p), columns)?, exact_for(p, &[*l])))
        }).collect::<Option<Vec<(String, bool)>>>())
        .flatten()
        .map(|hs| (hs.iter().map(|(h, _)| h.clone()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>(), hs.iter().all(|(_, e)| *e)))
        .filter(|(hs, _)| hs.len() > 1);
    // RV3: a loan held by the call it was passed to (`list.sort_by_key(..)`,
    // the autoref of `list`), or by a closure literal passed to a call (its
    // capture), while that call runs: no variable holds it.
    let call_holder: Option<String> = (!iterator && exact_holder.is_none() && !loans.is_empty())
        .then(|| loans.first().map(|l| l.holder.clone()))
        .flatten()
        .filter(|h| loans.iter().all(|l| l.current.is_empty() && l.holder == *h))
        .and_then(|h| {
            let (closure, call) = match h.strip_prefix("closure ") { Some(c) => (true, c), None => (false, h.as_str()) };
            let callee = call.strip_suffix("()").filter(|c| !c.is_empty() && !c.starts_with('<'))?;
            if side.protocol_calls.is_some_and(|p| p.contains(callee.rsplit("::").next().unwrap_or(callee))) { return None; }
            // (CR26: once the call has returned, its result holds the loan.)
            let results: BTreeSet<Option<String>> = loans.iter().map(|l| side.call_result_holder.and_then(|f| f(l.loan))).collect();
            if let (false, [Some(result)]) = (closure, results.iter().collect::<Vec<_>>().as_slice()) { return Some(result.clone()); }
            let callee = styled_name_html(callee);
            Some(if closure { format!("the closure passed to {callee}") } else { callee })
        });
    let kept_by = shown_holder.as_deref().filter(|_| !exact && !iterator);
    let to = match exact_holder {
        _ if iterator => hover_messages::LentTo::LoopIterator,
        Some(h) if holder_rap(h).is_some_and(|r| r.is_closure()) => {
            hover_messages::LentTo::Closure(h)
        }
        Some(h) => hover_messages::LentTo::Var(h),
        None => match &call_holder {
            Some(phrase) => hover_messages::LentTo::Phrase(phrase),
            None => hover_messages::LentTo::Unknown,
        },
    };
    let whole = loans.iter().all(|l| {
        table.loan(fn_line, l.loan).is_some_and(|i| {
            columns.places(fn_line.body, rap).iter().any(|p| i.whole.contains(p))
                || i.lender_local == rap.owner_local() && columns.places(fn_line.body, rap).iter().any(|p| i.private_fields.contains(p))
        })
    });
    if !whole && !frozen {
        state = layout.clone();
    }
    if cell.manually_taken.is_some() {
        let kind = if exclusive { "an exclusive" } else { "a shared" };
        let mut title = match exact_holder {
            Some(h) if !cell.may_lend => {
                format!("{} holds {kind} borrow of the wrapper.", styled_name_html(h))
            }
            _ if cell.may_lend => format!("The wrapper may have {kind} borrow."),
            _ => format!("The wrapper has {kind} borrow."),
        };
        if let Some(h) = kept_by.filter(|_| !cell.may_lend) {
            let h_b = shown_holder_phrase.as_ref().filter(|_| kept_by.is_some()).map_or(hover_messages::Borrower::Code(h), hover_messages::Borrower::Phrase);
            title.push_str(&hover_messages::state_kept_borrowed_by(name, h_b));
        }
        return (state, title, whole, false);
    }
    let possible_sources = holder_id.and_then(|p| cell.holder_sources.get(p));
    let read_only = whole && !rap.may_have_interior_mut();
    let drop_holder = table.shared_drop_holder(fn_line, cell);
    let checked_carrier = arm && !exclusive && kept_by.is_some() && drop_holder.is_none();
    let checker_shared = |checker: &str| {
        let place = if value_noun { "value" } else { "resource" };
        let name = styled_name_html(name);
        let mut text = format!("{checker} treats {name}'s {place} as shared here");
        if read_only {
            text.push_str(&format!(", so {name} is read-only while the borrow is live"));
        }
        text
    };
    let imaginary = loans
        .iter()
        .all(|l| table.loan(fn_line, l.loan).is_some_and(|i| !i.runs));
    let parts: BTreeSet<String> = borrowed
        .iter()
        .filter_map(|p| display_place(fn_line, p, None, columns))
        .collect();
    let whole = whole || (!parts.is_empty() && parts.iter().all(|p| p == name));
    let reserved = loans.iter().any(|l| l.kind == crate::facts::schema::LentKind::Reserved) && !exclusive;
    let unique = loans.iter().any(|l| l.kind == crate::facts::schema::LentKind::Unique);
    let mut title = if imaginary {
        hover_messages::state_imaginary_borrow(name, exclusive)
    } else if !whole {
        let kind = if unique {
            "unique"
        } else if exclusive {
            "mutable"
        } else if reserved {
            "reserved"
        } else {
            "shared"
        };
        let parts: Vec<_> = loans.iter().filter_map(|l| table.loan(fn_line, l.loan)).map(|info|
            info.projected.as_ref().map(hover_messages::projected_place_html)
                .or_else(|| display_place(fn_line, &info.lender, info.lender_place.as_ref(), columns).map(|p| styled_name_html(&p))))
            .collect::<BTreeSet<_>>().into_iter().collect();
        let parts: Vec<_> = parts.into_iter().flatten().collect();
        hover_messages::state_lent_parts(name, &parts, exact_holder, kind, cell.may_lend)
    } else if reserved {
        let call = loans
            .iter()
            .find(|l| l.kind == crate::facts::schema::LentKind::Reserved)
            .and_then(|l| table.loan(fn_line, l.loan)?.to_call.as_deref());
        if cell.may_lend || !loans.iter().all(|l| l.kind == crate::facts::schema::LentKind::Reserved) {
            format!("The borrow checker restricts changes to {} here. A two-phase mutable borrow can still allow reads before the call starts", styled_name_html(name))
        } else {
            hover_messages::state_reserved(name, call)
        }
    } else if cell.may_lend && exclusive {
        if loans.iter().all(|l| l.kind == crate::facts::schema::LentKind::Mut) {
            hover_messages::state_maybe_lent_out(name, false)
        } else {
            hover_messages::state_maybe_exclusive(name, false)
        }
    } else if drop_holder.is_some_and(|holder| holder.some_paths) {
        format!(
            "The borrow checker counts a shared borrow of {} here",
            styled_name_html(name)
        )
    } else if cell.may_lend {
        hover_messages::state_maybe_shared(name, exact_holder, value_noun, read_only, false)
    } else if loans.iter().all(|l| l.kind == crate::facts::schema::LentKind::Unique) {
        hover_messages::state_unique_lent(name, to)
    } else if exclusive && unique {
        format!(
            "The borrow checker requires exclusive access to {} until the borrow ends",
            styled_name_html(name)
        )
    } else if let Some(parent) = subject
        .filter(|p| *p != name && rap.is_member())
        .and_then(|p| display_place(fn_line, p, None, columns))
        // (t5b: a loan of something inside the column, an or-pattern
        // alternative's `Some` payload of t.1, displays as the column
        // itself: it is not a parent the column is borrowed along with.)
        .filter(|parent| parent != name)
    {
        hover_messages::state_lent_with_parent(name, &parent, exact_holder, exclusive, read_only)
    } else if iterator && exclusive && loans.iter().all(|l| table.loan(fn_line, l.loan).is_some_and(|i|
        i.direct_holders.iter().any(|p| columns.column_for_place(fn_line.body, p).is_some_and(|r| r.is_mutref())))) {
        let me = styled_name_html(name);
        format!("{me}'s resource stays mutably borrowed during iteration. While the iterator or a reference it yielded keeps the borrow live, {me} can't be used")
    } else if iterator && loans.iter().any(|l| table.iterator_restricts(fn_line, l)) {
        let me = styled_name_html(name);
        if exclusive {
            if loans.iter().all(|loan| loan.iterator_handoff.is_some()) {
                format!("The borrow checker keeps {me} exclusively borrowed during iteration. {me} can't be used until the borrow ends.")
            } else {
                hover_messages::state_borrowed_by_loop_iterator_holder(name, value_noun, true)
            }
        } else {
            format!("The borrow checker keeps {me} shared while the loop's iterator is in use.")
        }
    } else if iterator {
        hover_messages::state_borrowed_by_loop_iterator_holder(name, value_noun, exclusive)
    } else if let Some(h) = kept_by.filter(|h| {
        exclusive
            && whole
            && possible_sources.is_some_and(|s| s.len() > 1)
            && holder_rap(h).is_some_and(|r| r.is_mutref())
            && loans
                .iter()
                .all(|l| table.loan(fn_line, l.loan).is_some_and(|i| holder_rap(h).is_some_and(|r| i.direct_holder.as_ref().is_some_and(|p| columns.places(fn_line.body, r).contains(p)))))
    }) {
        let repointed_away = side.holder_repointed_away.is_some_and(|f| {
            holder_rap(h).is_some_and(|r| f(&columns.places(fn_line.body, r), &loans.iter().map(|l| l.loan).collect::<Vec<_>>()))
        });
        return (
            state,
            if repointed_away {
                hover_messages::state_repointed_away_lender(name, h, value_noun)
            } else {
                hover_messages::state_repointed_lender(name, h, value_noun)
            },
            true,
            false,
        );
    } else if exclusive && exact_holder.is_some_and(|h| holder_rap(h).is_some_and(|r| r.is_closure()))
        && holder_id.is_some_and(|p| loans.iter().any(|parent| table.loans(fn_line).any(|(_, child)|
            child.kind == crate::facts::schema::FactBorrowKind::Shared && child.direct_holders.contains(p)
                && child.made_through.contains(&parent.loan)))) {
        let me = styled_name_html(name);
        let closure = styled_name_html(exact_holder.unwrap_or_default());
        let noun = if value_noun { "value" } else { "resource" };
        format!("{me}'s {noun} stays mutably borrowed while closure {closure} holds a shared reborrow. {me} can't be used until the mutable borrow ends")
    } else if exclusive {
        hover_messages::state_lent_out(
            name,
            to,
            hover_messages::LentPlace::Owned { holds_value: value_noun },
            None,
        )
    } else if checked_carrier {
        checker_shared("The borrow checker")
    } else if cell.lend_ended {
        // A path can end a loan after taking it. Keep the checker-only
        // explanations and the duration clause, but don't assert sharing.
        hover_messages::state_maybe_shared(name, exact_holder, value_noun, read_only, true)
    } else if let Some((holders, exact)) = &several_holders {
        if !exact && loans.iter().any(|l| table.loan(fn_line, l.loan).is_some_and(|i|
            !i.issuance_path.is_empty() || i.via_call.iter().any(|p| !p.projection.is_empty()))) {
            let names = holders.iter().map(|h| Some(styled_name_html(h))).collect::<Vec<_>>();
            format!("{}. {} stays borrowed while any of these holders still uses a borrow of it: {}",
                hover_messages::state_partial_privilege(name, value_noun), styled_name_html(name),
                hover_messages::place_list(&names, "and"))
        } else {
            hover_messages::state_shared_by_several(name, holders, *exact, value_noun)
        }
    } else if let Some(phrase) = call_holder.as_deref().filter(|_| exact_holder.is_none()) {
        // (A sentence's start: "The `Iter` returned by …", CR26.)
        let phrase = phrase.strip_prefix("the ").map_or_else(|| phrase.to_owned(), |rest| format!("The {rest}"));
        format!("{}. {phrase} holds a shared borrow", hover_messages::state_partial_privilege(name, value_noun))
    } else {
        hover_messages::state_shared_by(name, exact_holder, value_noun)
    };
    let ambiguous = !exclusive
        && possible_sources.is_some_and(|sources| sources.len() > 1)
        && holder.is_some_and(|h| {
            holder_rap(h).is_some_and(|r| r.is_ref())
                && loans
                    .iter()
                    .all(|loan| table.loan(fn_line, loan.loan).is_some_and(|info| holder_rap(h).is_some_and(|r| columns.places(fn_line.body, r).iter().any(|p| info.via_call.contains(p)))))
        });
    let duration_holder = kept_by.or_else(|| {
        exact_holder.filter(|_| {
            holder_id.is_some_and(|p| loans.iter().all(|loan| loan.forwarded_to.contains(p)))
        })
    });
    let duration = duration_holder
        .filter(|_| whole && !imaginary && !cell.may_lend && drop_holder.is_none())
        .map(|h| {
            let h_b = shown_holder_phrase.as_ref().filter(|ph| ph.to_plain() == h)
                .map_or(hover_messages::Borrower::Code(h), hover_messages::Borrower::Phrase);
            if ambiguous {
                let name = styled_name_html(name);
                let holder = hover_messages::borrower_html(h_b);
                // A single input can itself carry several loans (e.g.
                // Cell::get after set). The tracked origins count loans, not arguments.
                format!(". The borrow checker keeps {name} borrowed while {holder} is in use because it tracks several loans through {holder}")
            } else {
                hover_messages::state_kept_borrowed_by(name, h_b)
            }
        });
    if let Some(duration) = &duration {
        if ambiguous {
            title = format!("{}. {}", duration.trim_start_matches(". "), checker_shared("It"));
        } else {
            title.push_str(duration);
        }
    }
    // (txfix14: the one holder of a shared loan of all of the place now
    // points elsewhere, `*w = &t` repointing `o` from `s`: no variable
    // shares s; the borrow checker keeps it borrowed for o's single
    // lifetime, as the end's mark says.)
    if !exclusive && whole && !imaginary && !reserved && !iterator && !cell.may_lend && drop_holder.is_none() {
        if let Some((h, r)) = shown_holder.as_deref().and_then(|h| Some((h, holder_rap(h)?))) {
            let places = columns.places(fn_line.body, r);
            let ids = loans.iter().map(|l| l.loan).collect::<Vec<_>>();
            if side.holder_repointed_away.is_some_and(|f| f(&places, &ids)) {
                title = hover_messages::state_repointed_away_shared_lender(name, h, value_noun);
            } else if side.uncertain_repoint.is_some_and(|f| f(&places, &ids)) {
                let me = styled_name_html(name);
                let what = if value_noun { "value" } else { "resource" };
                title = format!("The borrow checker keeps {me}'s {what} immutably borrowed while {} is in use; {me} is read-only until the borrow ends", styled_name_html(h));
            }
        }
    }
    if let Some((h, sources)) = shown_holder
        .as_deref()
        .zip(possible_sources)
        .filter(|(_, s)| cell.may_lend && s.len() > 1)
    {
        let sources = display_loan_sources(table, fn_line, name, sources, columns);
        if sources.len() > 1 {
            title.push_str(&hover_messages::state_loan_sources(h, &sources));
        }
    }
    let through: BTreeSet<_> = loans
        .iter()
        .filter_map(|l| table.loan(fn_line, l.loan)?.through.as_deref())
        .collect();
    if let Some(r) = through
        .first()
        .filter(|_| {
            through.len() == 1
                && loans
                    .iter()
                    .all(|l| table.loan(fn_line, l.loan).is_some_and(|i| i.through.is_some()))
        })
        .and_then(|r| display_place(fn_line, r, None, columns))
    {
        title.push_str(&hover_messages::state_through(&r));
    }
    // These loan clauses describe restrictions alone. The model has
    // already established Init::Own (or the separate partial-value text),
    // so retain its typed value clause as well. Loan liveness never proves
    // that a value moved, nor does a borrow transfer its ownership.
    let keep_ownership = (imaginary || reserved || unique
            || subject.is_some_and(|p| p != name && rap.is_member())
            || cell.may_lend && exclusive || drop_holder.is_some_and(|h| h.some_paths)
            || iterator && loans.iter().any(|l| table.iterator_restricts(fn_line, l)))
        || ambiguous && duration.is_some()
        || arm
            && !exclusive
            && !reserved
            && !imaginary
            && !iterator
            && !cell.may_lend
            && exact_holder.is_none()
            && drop_holder.is_none();
    (state, title, whole, keep_ownership)
}

/// A field or element loan restricts access to its enclosing owner.
#[allow(clippy::too_many_arguments)]
pub(crate) fn part_loan_state<'a>(
    state: &State,
    rap: &ResourceAccessPoint,
    table: &StateTable,
    fn_line: FunctionStart,
    cell: &Cell,
    columns: &impl ColumnIndex,
    side: &SideFacts<'_>,
    cell_for: &impl Fn(&crate::facts::PlaceId) -> Option<&'a Cell>,
) -> Option<(State, Option<String>)> {
    if rap.is_ref() || rap.is_fn() || rap.is_closure() || !matches!(cell.init, Init::Own | Init::Partly) {
        return None;
    }
    let s = match state {
        State::FullPrivilege { s: LineState::Full }
        | State::PartialPrivilege { s: LineState::Full }
        | State::RevokedPrivilege => LineState::Full,
        _ => return None,
    };
    let col = rap.name();
    let rank = |kind: crate::facts::schema::LentKind| match kind {
        crate::facts::schema::LentKind::Mut | crate::facts::schema::LentKind::Unique => 2,
        crate::facts::schema::LentKind::Reserved => 1,
        crate::facts::schema::LentKind::Shared => 0,
    };
    let strongest = cell.lent.iter().map(|l| rank(l.kind)).max()?;
    let strongest_loans = || cell.lent.iter().filter(|l| rank(l.kind) == strongest);
    if !strongest_loans().any(|l| table.loan(fn_line, l.loan).is_some_and(|loan| columns.places(fn_line.body, rap).iter().any(|p| loan.part_of.contains(p)))) {
        return None;
    }
    let mut parts: Vec<(String, crate::facts::schema::LentKind, Option<String>, bool)> = Vec::new();
    let lenders: BTreeSet<&str> = cell
        .lent
        .iter()
        .filter_map(|l| Some(table.loan(fn_line, l.loan)?.lender.as_str()))
        .collect();
    for lent in &cell.lent {
        let loan = table.loan(fn_line, lent.loan)?;
        let holder = (lent.kind != crate::facts::schema::LentKind::Reserved
            && lent.holder != *col
            && lent.holder_place.as_ref().and_then(cell_for).is_some_and(|h| h.holds.contains(&lent.loan)))
        .then_some(lent.holder.as_str());
        let exact = holder.is_some_and(|_| {
            loan.runs
                && lent.holder_place.as_ref().is_some_and(|p| loan.direct_holders.contains(p))
                && lent.holder_place.as_ref().and_then(|p| cell.holder_sources.get(p)).is_some_and(|src| {
                    !src.is_empty()
                        && src.iter().all(|&id| {
                            table
                                .loan(fn_line, id)
                                .is_some_and(|l| lenders.contains(l.lender.as_str()))
                        })
                })
                && !(rank(lent.kind) == 2
                    && lent.holder_place.as_ref().and_then(cell_for)
                        .and_then(|cell| cell.reference_type)
                        .is_some_and(|kind| !kind.mutable))
        });
        let shown = holder.and_then(|h| display_place(fn_line, h, lent.holder_place.as_ref(), columns))
            .filter(|_| !lent.holder_place.as_ref().is_some_and(|p| side.pending.is_some_and(|f| f(p))));
        let place = loan.projected.as_ref().map_or_else(
            || hover_messages::part_name_html(&part_display_name(fn_line, col, &loan.lender, columns)),
            hover_messages::projected_place_html,
        );
        parts.push((place, lent.kind, shown, exact && loan.runs));
    }
    let whole_named = parts.iter().all(|(p, ..)| *p == styled_name_html(col));
    let behind_ref = strongest_loans().all(|l| table.loan(fn_line, l.loan).is_some_and(|i| i.through.is_some()));
    let holders: BTreeSet<Option<&str>> = parts.iter().map(|(_, _, h, _)| h.as_deref()).collect();
    let holder = holders.first().copied().flatten().filter(|_| holders.len() == 1);
    let runs = cell
        .lent
        .iter()
        .all(|l| table.loan(fn_line, l.loan).is_some_and(|i| i.runs));
    let reason = match parts.as_slice() {
        [(place, kind, Some(h), true)] if !cell.may_lend => hover_messages::part_loan(place, kind.as_str(), Some(h)),
        [(place, kind, None, _)] if !cell.may_lend && runs => hover_messages::part_loan(place, kind.as_str(), None),
        [(place, kind, ..)] if cell.may_lend && runs => hover_messages::part_loan_maybe(place, kind.as_str(), holder),
        _ => {
            let mut by_kind: BTreeMap<crate::facts::schema::LentKind, BTreeSet<String>> = BTreeMap::new();
            for (place, kind, ..) in &parts {
                by_kind.entry(*kind).or_default().insert(place.clone());
            }
            let mut groups: Vec<(crate::facts::schema::LentKind, Vec<String>)> = by_kind
                .into_iter()
                .map(|(k, v)| (k, v.into_iter().collect()))
                .collect();
            groups.sort_by_key(|(k, _)| std::cmp::Reverse(rank(*k)));
            let groups: Vec<(&str, Vec<String>)> = groups.into_iter().map(|(k, v)| (k.as_str(), v)).collect();
            hover_messages::part_loans_counted(&groups, holder)
        }
    };
    let partly = partly_moved_cell_title(rap, table, fn_line, cell.from_row, cell, cell_for);
    let moved = partly.is_some() || cell.init == Init::Partly;
    let teaching = partly.unwrap_or_else(|| {
        if cell.init == Init::Partly {
            hover_messages::state_unnamed_part(col, cell.unnamed_maybe || cell.may)
        } else {
            owner_value_title(rap, table, fn_line, cell, false, columns, side)
        }
    });
    let mut title =
        hover_messages::state_part_lent(&teaching, col, &reason, strongest == 2, behind_ref, moved,
            table.column_value_type(fn_line, &cell.place).is_some_and(|ty| ty.copy), rap.conditional_payload());
    if let Some((h, sources)) = cell
        .may_lend
        .then(|| {
            let h = cell.lent.first()?.holder.as_str();
            let id = cell.lent.first()?.holder_place.as_ref()?;
            let sources = cell.holder_sources.get(id)?;
            (sources.len() > 1 && cell.lent.iter().all(|loan| loan.holder == h)).then_some((h, sources))
        })
        .flatten()
    {
        let sources = display_loan_sources(table, fn_line, col, sources, columns);
        if sources.len() > 1 {
            title.push_str(&hover_messages::state_loan_sources(h, &sources));
        }
    }
    let through: BTreeSet<_> = strongest_loans()
        .filter_map(|l| table.loan(fn_line, l.loan)?.through.as_deref())
        .collect();
    if let Some(r) = through
        .first()
        .filter(|_| through.len() == 1 && behind_ref)
        .and_then(|r| display_place(fn_line, r, None, columns))
    {
        title.push_str(&hover_messages::state_through(&r));
    }
    let st = if strongest == 2 {
        State::RevokedPrivilege
    } else {
        State::PartialPrivilege { s }
    };
    Some((st, (!whole_named).then_some(title)))
}

pub(crate) fn part_display_name(
    fn_line: FunctionStart,
    column: &str,
    lender: &str,
    columns: &impl ColumnIndex,
) -> String {
    if let Some(inner) = lender.strip_prefix('*').filter(|i| i.starts_with('(')) {
        if let Some(shown) = display_place(fn_line, inner, None, columns).filter(|d| d != inner) {
            return format!("what the reference in {shown} points to");
        }
    }
    display_place(fn_line, lender, None, columns)
        .filter(|d| !d.contains(" as "))
        .unwrap_or_else(|| format!("a part of {column}"))
}

pub(crate) fn reference_segment(
    layout: &State,
    rap: &ResourceAccessPoint,
    table: &StateTable,
    function: Option<FunctionStart>,
    cell: Option<&Cell>,
    columns: &impl ColumnIndex,
    side: &SideFacts<'_>,
) -> (State, String) {
    use crate::facts::schema::{Lent, ReferenceTarget::*};
    use hover_messages::{LentPlace, LentTo};
    let name = rap.name();
    let muted = matches!(
        layout,
        State::FullPrivilege { s: LineState::Gray | LineState::Uninit }
            | State::PartialPrivilege { s: LineState::Gray }
    );
    let facts = function
        .zip(cell)
        .filter(|(_, cell)| rap.ref_local().is_none_or(|local| cell.local == Some(local)));
    let kind = facts.and_then(|(_, cell)| cell.reference_type);
    let mutable = kind.map_or_else(|| rap.is_mutref(), |typ| typ.mutable);
    let styled = styled_name_html(name);
    let held = if mutable {
        hover_messages::ref_line_holds_reference(&styled, true)
    } else {
        hover_messages::ref_line_holds_immutable_reference(&styled)
    };
    let moved = || {
        if let Some(parent) = facts.and_then(|(_, cell)| cell.reference_moved_with.as_deref()) {
            format!("{styled} is unavailable because {} was moved", styled_name_html(parent))
        } else if matches!(
            rap,
            ResourceAccessPoint::StaticRef(StaticRef { member_of: Some(_), .. })
                | ResourceAccessPoint::MutRef(MutRef { member_of: Some(_), .. })
        ) {
            format!("{styled} is unavailable after a move")
        } else {
            hover_messages::state_ref_moved(name, mutable)
        }
    };
    let readable = || {
        let value = rap.points_to_copy();
        if mutable {
            hover_messages::state_mut_ref_full_privilege(name, value)
        } else {
            hover_messages::state_static_ref_full_privilege(name, value)
        }
    };
    let fallback = || {
        (
            layout.clone(),
            match layout {
                State::FullPrivilege { s: LineState::Uninit } => hover_messages::state_uninitialized(name),
                State::FullPrivilege { s: LineState::Full } if mutable => readable(),
                State::PartialPrivilege { s: LineState::Full } if !mutable => readable(),
                _ => held.clone(),
            },
        )
    };
    if muted {
        return fallback();
    }
    let Some((function, cell)) = facts else { return fallback() };
    if kind.is_none() { return fallback(); }
    if !matches!(cell.init, Init::Own | Init::Partly) {
        return (
            layout.clone(),
            match cell.init {
                Init::Moved => moved(),
                Init::Maybe => hover_messages::state_maybe_init(name, cell),
                _ => hover_messages::state_uninitialized(name),
            },
        );
    }
    let full = State::FullPrivilege { s: LineState::Full };
    let partial = State::PartialPrivilege { s: LineState::Full };
    let revoked = || State::RevokedPrivilege;
    let unrestricted = readable();
    let loans: Vec<_> = cell
        .lent
        .iter()
        .filter_map(|l| {
            let target = table.reference_target(function, cell, l.loan)?;
            (!cell.replaced_references.contains(&l.loan)
                && (mutable || matches!(target, Binding | Ancestor)))
            .then_some((l, target))
        })
        .collect();
    let may_lend = cell.may_lend
        || loans
            .iter()
            .any(|(l, _)| cell.maybe_replaced_references.contains(&l.loan));
    let nested = loans
        .iter()
        .any(|(l, target)| *target == NestedReferent && l.kind.is_exclusive());
    let place_phrase = |loan| {
        table.loan(function, loan).map(|info| {
            info.reference_phrase.clone()
                .unwrap_or_else(|| crate::facts::place_wording::PlacePhrase::code(info.lender.clone()))
        })
    };
    let place_html = |loan| place_phrase(loan).map(|p| p.to_html());
    let holder = |l: &Lent| -> Option<&ResourceAccessPoint> {
        let mut carriers = cell
            .reference_carriers
            .get(&l.loan)?
            .iter()
            .filter(|carrier| **carrier != cell.place);
        let current = carriers.next().filter(|_| carriers.next().is_none())?;
        columns.column_for_place(function.body, current).filter(|r| r.hash() != rap.hash())
    };
    let direct = |loan: &Lent, h: &ResourceAccessPoint| {
        table.loan(function, loan.loan).is_some_and(|info| {
            columns.places(function.body, h).iter().any(|p| info.direct_holders.contains(p)
                || h.is_closure() && info.direct_holder.as_ref() == Some(p))
        })
    };
    if let Some(&(loan, _)) = loans.iter().find(|(_, target)| *target == Ancestor) {
        let Some(place) = place_html(loan.loan) else { return fallback() };
        if loan.kind.is_exclusive() {
            let subject = if may_lend {
                format!("The borrow checker treats {place} as exclusively borrowed here")
            } else if let Some(h) = holder(loan).filter(|h| direct(loan, h)) {
                format!("{place} is mutably borrowed by {}", styled_name_html(h.name()))
            } else {
                format!("{place} is exclusively borrowed")
            };
            return (
                revoked(),
                format!("{held}. {subject}, so {styled} can't be used directly while the borrow is live"),
            );
        }
        if loan.kind == crate::facts::schema::LentKind::Shared && !nested {
            return (
                partial,
                format!("{held}. The borrow of {place} makes {styled} read-only while the borrow is live"),
            );
        }
    }
    let exclusive: Vec<_> = loans
        .iter()
        .filter(|(l, target)| {
            l.kind.is_exclusive()
                && !matches!(target, Part | NestedReferent | VariantPayload)
        })
        .collect();
    let binding_shared = loans
        .iter()
        .any(|(l, target)| l.kind == crate::facts::schema::LentKind::Shared && matches!(target, Binding | Coerced));
    if let Some(&&(first, first_target)) = exclusive.first() {
        let is_binding = first_target == Binding;
        let same_target = exclusive.iter().all(|(_, target)| (*target == Binding) == is_binding);
        let named = holder(first).filter(|h| exclusive.iter().all(|(l, _)| holder(l) == Some(*h)));
        let direct_holder = named.filter(|h| exclusive.iter().all(|(l, _)| direct(l, h)));
        let collection_handoff = (mutable && !may_lend && !is_binding && direct_holder.is_none())
            .then(|| {
                let mut storage = exclusive.iter().map(|(l, _)| table.collection_handoff(function, l));
                let first = storage.next()??;
                storage.all(|other| other == Some(first)).then_some(first.1)
            })
            .flatten();
        let to = match direct_holder {
            Some(h) if h.is_closure() => LentTo::Closure(h.name()),
            Some(h) if h.is_mutref() && first.kind != crate::facts::schema::LentKind::Unique => LentTo::Var(h.name()),
            _ if collection_handoff.is_some() => LentTo::Unknown,
            _ if exclusive.iter().all(|(l, _)| l.iterator.is_some()) => LentTo::LoopIterator,
            _ => LentTo::Unknown,
        };
        let names_borrower = !matches!(to, LentTo::Unknown) && !may_lend;
        let extra_binding = binding_shared || exclusive.iter().any(|(_, target)| *target == Coerced);
        let place = if is_binding {
            LentPlace::RefBinding
        } else {
            LentPlace::ThroughRef {
                pointee_copy: rap.points_to_copy(),
                binding_borrowed: extra_binding,
            }
        };
        let mut title = if exclusive.iter().all(|(l, _)| l.kind == crate::facts::schema::LentKind::Unique) {
            hover_messages::state_unique_lent(name, to)
        } else if !same_target {
            format!("{held}. A live mutable borrow restricts access to the binding or through it")
        } else if may_lend && !names_borrower {
            if is_binding {
                format!("{held}. The binding may be mutably borrowed, so the borrow checker restricts its use")
            } else {
                format!("{held}. A mutable reborrow may still be live here. The reference in {styled} can't be read, moved, or used to access the borrowed data until that borrow ends")
            }
        } else if is_binding && !may_lend {
            match to {
                LentTo::Var(h) => hover_messages::event_dot_mut_lend_ref_var(name, &h.to_owned()),
                _ => hover_messages::state_lent_out(name, to, place, None),
            }
        } else {
            hover_messages::state_lent_out(name, to, place, None)
        };
        let original = table
            .loan(function, first.loan)
            .and_then(|l| l.first_direct_holder())
            .filter(|h| {
                exclusive.iter().all(|(l, _)| {
                    table
                        .loan(function, l.loan)
                        .is_some_and(|i| i.runs && i.first_direct_holder() == Some(*h))
                })
            });
        if let Some((h, label)) = original.filter(|h| !may_lend && direct_holder.is_none_or(|cur| !columns.places(function.body, cur).contains(h)))
            .and_then(|h| Some((h, table.loan(function, first.loan)?.place_phrase(h)?.to_html()))) {
            let is_ref = columns.column_for_place(function.body, h).is_some_and(|r| r.is_mutref());
            if is_ref
                && exclusive.iter().all(|(l, _)| {
                    table
                        .loan(function, l.loan)
                        .is_some_and(|i| i.direct_holder.as_ref() == Some(h) && i.through.is_some())
                })
            {
                title.push_str(&format!(". {label} took the original mutable reborrow"));
            } else if is_ref {
                title.push_str(&format!(". This borrow supplies the reference for {label}"));
            }
        }
        if let Some(h) = named.filter(|_| !names_borrower) {
            let pending = columns.places(function.body, h).iter().any(|p| side.pending.is_some_and(|f| f(p)));
            let through = if pending { "the value being prepared for " } else { "" };
            title.push_str(&format!(
                ". The borrow checker tracks this borrow through {through}{}",
                styled_name_html(h.name())
            ));
            if h.is_ref() && !h.is_mutref() {
                title.push_str(", which holds a shared reference");
            }
        }
        if let Some(after_move) = collection_handoff {
            if after_move {
                title.push_str(". The `for` loop's iterator holds this borrow");
            } else {
                title.push_str(". The `for` loop's iterator borrows the collection while yielding an element");
            }
        }
        return (revoked(), title);
    }
    if let Some(&(l, target)) = loans.iter().find(|(l, _)| !nested && l.kind == crate::facts::schema::LentKind::Reserved) {
        let call = table.loan(function, l.loan).and_then(|i| i.to_call.as_deref());
        if matches!(target, Part | Ancestor | NestedReferent) {
            let place = place_html(l.loan).unwrap_or_else(|| "a place reached through the reference".into());
            let (by, activate) = call.map_or(
                ("".into(), "the mutable borrow activates"),
                |call| (format!(" by the call to {}", styled_name_html(call)), "the call starts"),
            );
            let state = if matches!(target, Ancestor | NestedReferent) { partial } else { full };
            let mut title = format!("{held}. A mutable borrow of {place} is reserved{by}. Shared reads of {place} are allowed until {activate}. The reservation blocks another mutable borrow of {place}");
            if target == NestedReferent {
                title.push_str(&format!(" and prevents writes to {place}"));
            }
            if binding_shared {
                title.push_str(&format!(". The binding {styled} is also shared and cannot be replaced while that shared borrow is live"));
            }
            return (state, title);
        }
        return (
            partial,
            hover_messages::state_ref_reserved(name, mutable, call, target == Binding, binding_shared),
        );
    }
    if binding_shared && !nested {
        if !mutable && !rap.is_mut() {
            return (partial, unrestricted);
        }
        if let [(l, Binding)] = loans.as_slice() {
            if let Some(h) = holder(l).filter(|h| direct(l, h) && !may_lend) {
                return (
                    partial,
                    format!("{held}. {}", hover_messages::event_dot_static_lend_ref_var(name, h.name())),
                );
            }
        }
        let mut title = format!("{held}. {styled} is immutably borrowed and is read-only while the borrow is live");
        if let [(loan, Binding)] = loans.as_slice() {
            if let Some(destination) = table.loan(function, loan.loan).and_then(|info|
                info.first_direct_holder().filter(|_| info.direct_holders.len() == 1).and_then(|p| info.place_phrase(p)).map(crate::facts::place_wording::PlacePhrase::to_html)) {
                title.push_str(&format!(". This borrow supplies the reference for {destination}"));
            }
        }
        return (partial, title);
    }
    if !nested && loans.iter().any(|(l, target)| l.kind == crate::facts::schema::LentKind::Shared && *target == Referent) {
        let title = if may_lend {
            format!("{held}. The borrow checker allows only shared access through {styled} while the borrow may be live")
        } else if side.in_arm
            && loans.iter().any(|(l, _)| {
                table
                    .loan(function, l.loan)
                    .is_some_and(|info| info.issuance_path.is_empty())
            })
        {
            format!("{held}. While the data behind {styled} is shared, you can only use it the way a shared reference can")
        } else {
            hover_messages::state_mut_ref_partial_privilege(name, rap.points_to_copy())
        };
        return (partial, title);
    }
    if !loans.is_empty() {
        let parts: Vec<_> = loans
            .iter()
            .filter_map(|(l, _)| Some((place_phrase(l.loan)?, l.kind.is_exclusive())))
            .collect();
        let kinds = |kind| {
            parts
                .iter()
                .filter(|(_, mutable)| *mutable == kind)
                .map(|(p, _)| p.to_html())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(" and ")
        };
        let named = holder(loans[0].0).filter(|h| loans.iter().all(|(l, _)| holder(l) == Some(*h)));
        let direct_borrower = named.filter(|h| {
            !may_lend && (!h.is_ref() || loans.len() == 1) && loans.iter().all(|(l, _)| direct(l, h))
        });
        let title = if !may_lend && loans.iter().all(|(l, _)| l.iterator.is_some()) {
            hover_messages::state_mut_ref_fields_borrowed_by_loop_iterator(name, &parts)
        } else if let Some(h) = direct_borrower {
            hover_messages::state_mut_ref_fields_borrowed_by(name, &parts, h.name())
        } else {
            let mut title = held;
            for (exclusive, kind) in [(true, "exclusively"), (false, "immutably")] {
                let places = kinds(exclusive);
                if !places.is_empty() {
                    title.push_str(&format!(
                        ". The borrow checker treats {places} as {kind} borrowed here"
                    ));
                    if exclusive {
                        title.push_str(&format!(
                            ", so {places} can't be used directly while the borrow is live"
                        ));
                    }
                }
            }
            if let Some(h) = named {
                let label = styled_name_html(h.name());
                if may_lend {
                    title.push_str(&format!(
                        ". The borrow checker tracks the possible borrow through {label}"
                    ));
                } else {
                    title.push_str(&format!(". These places stay borrowed while {label} is in use"));
                    if loans.iter().any(|(l, _)| {
                        table
                            .loan(function, l.loan)
                            .is_some_and(|loan| h.scope_local().is_some_and(|local| loan.reference_drop_holders.contains(&crate::facts::PlaceId::local(local))))
                    }) {
                        title.push_str(&format!(
                            ". Dropping {label} can also use the borrow, keeping it live until then"
                        ));
                    }
                }
            }
            title
        };
        let payload = loans
            .iter()
            .any(|(loan, target)| *target == VariantPayload && loan.kind.is_exclusive());
        return if payload {
            (
                revoked(),
                format!("{title}. The exclusive borrow of the payload also prevents access to the whole enum through {styled}"),
            )
        } else if nested {
            (
                revoked(),
                format!("{title}. The original referent cannot be accessed through {styled} while it is exclusively borrowed. An unborrowed intermediate reference can still be replaced"),
            )
        } else {
            (full, title)
        };
    }
    (if mutable { full } else { partial }, unrestricted)
}

/// Once every field has been moved, field columns can show their own ends.
pub(crate) fn trunk_ends_at_fields<'a>(
    table: &StateTable,
    function: FunctionStart,
    place: &crate::facts::PlaceId,
    cell_for: &impl Fn(&crate::facts::PlaceId) -> Option<&'a Cell>,
) -> bool {
    let fields = table.fields_of(function, place);
    !fields.is_empty()
        && table.fields_complete(function, place)
        && fields.iter().all(|field| {
            cell_for(field)
                .is_some_and(|cell| cell.init == Init::Moved && table.has_move(function, field, cell))
                || trunk_ends_at_fields(table, function, field, cell_for)
        })
}

/// Describe moved fields using their states at this segment's boundary.
pub(crate) fn partly_moved_cell_title<'a>(
    rap: &ResourceAccessPoint,
    table: &StateTable,
    fn_line: FunctionStart,
    r: usize,
    cell: &Cell,
    cell_for: &impl Fn(&crate::facts::PlaceId) -> Option<&'a Cell>,
) -> Option<String> {
    let mut parts = cell.parts.as_ref().cloned().unwrap_or_default();
    let imaginary: Vec<_> = parts
        .maybe
        .iter()
        .filter(|p| table.descendants_of(fn_line, &cell.place).iter().filter_map(cell_for).any(|c| c.name == **p && c.cause == Some("imaginary")))
        .cloned()
        .collect();
    if !imaginary.is_empty() {
        parts.maybe.retain(|p| !imaginary.contains(p));
        return Some(hover_messages::state_parts_imaginary(rap.name(), &parts, &imaginary));
    }
    if let Some(n) = table.array_len(fn_line, cell) {
        if n <= crate::facts::schema::MAX_NAMED_ARRAY_LEN
            && (!parts.moved.is_empty() || !parts.maybe.is_empty())
        {
            let left = (0..n)
                .map(|i| format!("{}[{i}]", rap.name()))
                .filter(|p| !parts.moved.contains(p) && !parts.maybe.contains(p))
                .collect::<Vec<_>>();
            if parts.maybe.is_empty() || parts.moved.is_empty() {
                let list = if cell.may { &parts.maybe } else { &parts.moved };
                return Some(hover_messages::state_elems_moved(rap.name(), list, &left, cell.may));
            }
        }
    }
    let contents = format!("*{}", rap.name());
    let is_struct = matches!(rap, ResourceAccessPoint::Struct(_));
    if parts.moved.contains(&contents) || (!is_struct && parts.maybe.contains(&contents)) {
        return Some(hover_messages::state_box_contents_moved(
            rap.name(),
            !parts.moved.contains(&contents),
            table.box_allocates(fn_line, std::slice::from_ref(&cell.place)),
        ));
    }
    if !is_struct {
        let surely: Vec<String> = parts.moved.clone();
        let maybe: Vec<String> = parts
            .maybe
            .iter()
            .filter(|m| !surely.contains(m))
            .cloned()
            .collect();
        return (!surely.is_empty() || !maybe.is_empty())
            .then(|| hover_messages::state_table_partly_moved(rap.name(), &surely, &maybe, &[], false));
    }
    let ResourceAccessPoint::Struct(Struct { is_box, .. }) = rap else { return None };
    let fields = table.fields_of(fn_line, &cell.place);
    let is_box = *is_box;
    let covers = |f: &str, n: &str| {
        let n = n.trim_start_matches('*');
        n.starts_with(&format!("{f}.")) || n.starts_with(&format!("{f}["))
    };
    let field_init: Vec<(crate::facts::PlaceId, String, Init)> = fields
        .iter()
        .cloned()
        .filter_map(|place| {
            let f = table.column_name(fn_line, &place)?.to_owned();
            let init = if parts.moved.contains(&f) {
                Init::Moved
            } else if parts.maybe.contains(&f) {
                Init::Maybe
            } else if parts.moved.iter().chain(parts.maybe.iter()).any(|n| covers(&f, n)) {
                Init::Partly
            } else {
                cell_for(&place)?.init
            };
            Some((place, f, init))
        })
        .collect();
    let complete = table.fields_complete(fn_line, &cell.place) && field_init.len() == fields.len();
    if complete
        && !field_init.is_empty()
        && field_init.iter().all(|(_, _, i)| matches!(i, Init::Moved | Init::Maybe))
    {
        let surely: Vec<String> = field_init
            .iter()
            .filter(|(_, _, i)| *i == Init::Moved)
            .map(|(_, f, _)| f.clone())
            .collect();
        let maybe: Vec<String> = field_init
            .iter()
            .filter(|(_, _, i)| *i == Init::Maybe)
            .map(|(_, f, _)| f.clone())
            .collect();
        if is_box {
            return Some(if maybe.is_empty() {
                // (The single renderer names the parts, OWN.C2; the default
                // keeps its words until it is deleted, D38.)
                hover_messages::state_box_parts_moved(rap.name(), &surely, table.box_allocates(fn_line, std::slice::from_ref(&cell.place)))
            } else {
                hover_messages::state_box_fields_maybe_gone(rap.name(), &surely, &maybe, table.box_allocates(fn_line, std::slice::from_ref(&cell.place)))
            });
        }
        if maybe.is_empty() {
            return Some(hover_messages::state_fields_all_moved(rap.name(), &surely));
        }
        let mut title = hover_messages::state_table_fields_maybe_gone(rap.name(), &surely, &maybe);
        if table.drops_rest_at_exit(fn_line, &cell.place, r) {
            title.push_str(&format!(
                "; what is left in {} is dropped when it goes out of scope",
                styled_name_html(rap.name())
            ));
        }
        return Some(title);
    }
    let outermost = |list: &[String], also: &[String]| -> Vec<String> {
        list.iter()
            .filter(|m| !list.iter().chain(also.iter()).any(|o| m.starts_with(&format!("{}.", o))))
            .cloned()
            .collect()
    };
    let mut surely = outermost(&parts.moved, &[]);
    let mut maybe: Vec<String> = outermost(&parts.maybe, &surely)
        .into_iter()
        .filter(|m| !surely.contains(m))
        .collect();
    let mut partly = Vec::new();
    let mut partly_maybe = Vec::new();
    for (id, f, init) in &field_init {
        if surely
            .iter()
            .chain(maybe.iter())
            .any(|n| n.trim_start_matches('*') == f || covers(f, n))
        {
            continue;
        }
        match init {
            Init::Moved => surely.push(f.clone()),
            Init::Maybe => maybe.push(f.clone()),
            Init::Partly if cell_for(id).is_none_or(|c| c.unnamed_maybe || c.may) => {
                partly_maybe.push(f.clone())
            }
            Init::Partly => partly.push(f.clone()),
            _ => {}
        }
    }
    if surely.is_empty() && maybe.is_empty() && partly.is_empty() && partly_maybe.is_empty() {
        return None;
    }
    let retained: Vec<_> = field_init
        .iter()
        .filter_map(|(id, field, init)| {
            let cell = cell_for(id)?;
            (*init == Init::Own && !has_partial_move(cell)).then_some((field, cell))
        })
        .collect();
    // A field can remain initialized after the reference it
    // contains has ceased to be usable. The move fact establishes
    // which fields remain, not a new loan on their referents.
    let others_usable = retained.iter().all(|(_, c)| {
        c.reference_live().is_none() && c.borrowed_from.is_empty() && c.holds.is_empty()
    }) && complete
        && maybe.is_empty()
        && partly.is_empty()
        && partly_maybe.is_empty()
        && !retained.is_empty()
        && fields.iter().all(|id| {
            let Some(field) = cell_for(id).map(|c| c.name.as_str()) else { return false };
            surely
                .iter()
                .any(|moved| moved.trim_start_matches('*') == field || covers(field, moved))
                || retained.iter().any(|(name, cell)| {
                    name.as_str() == field && cell.lent.iter().all(|l| matches!(l.kind, crate::facts::schema::LentKind::Shared | crate::facts::schema::LentKind::Reserved))
                })
        });
    let mut title = hover_messages::state_table_partly_moved_hedged(
        rap.name(),
        &surely,
        &maybe,
        &partly,
        &partly_maybe,
        others_usable,
    );
    let names: Vec<_> = retained
        .iter()
        .map(|(field, _)| styled_name_html(field))
        .collect();
    if let Some((last, first)) = names.split_last().filter(|_| cell.lent.is_empty()) {
        let names = if first.is_empty() {
            last.clone()
        } else {
            format!("{} and {last}", first.join(", "))
        };
        title.push_str(&format!("&lt;br&gt;{} still owns {names}", styled_name_html(rap.name())));
    }
    Some(title)
}

/// An approximation note attached to a dot.
#[derive(Clone, PartialEq)]
pub(crate) enum DotNote {
    Loop(String),
    Other(String),
    UnreachedScopeExit,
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
            DotNote::UnreachedScopeExit if !super::timeline_panel::single::unwind_notes() =>
                "This dot describes normal scope exit. A preceding closure call never returns, so this exit never runs.".to_owned(),
            DotNote::UnreachedScopeExit => "This dot describes normal scope exit. A preceding closure call never returns, so this exit never runs. If the call panics, values still owned at the call are dropped if unwinding reaches their cleanup.".to_owned(),
            DotNote::LetElseSuccess(None) => LET_ELSE_SUCCESS_TOOLTIP.trim_end().to_owned(),
            DotNote::LetElseSuccess(Some(line)) => format!("{}The pattern is matched at L{line}; this is drawn here, where the `let … else` statement ends.", LET_ELSE_SUCCESS_TOOLTIP),
        }
    }
}

/// A dot's tooltip with its approximation notes, each on a line of its
/// own after the events' text (which stays as it was).
pub(crate) fn with_approx_notes(title: String, notes: &[DotNote]) -> String {
    let qualifies = |note: &DotNote| matches!(note, DotNote::UnreachedScopeExit | DotNote::LetElseSuccess(_));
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
    fn mark_never_initialized(&mut self);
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
    let first_in = |col: &[(usize, usize)], lo: usize, hi: usize| -> Vec<usize> {
        let Some(first) = col.iter().map(|(l, _)| *l).filter(|l| (lo..=hi).contains(l)).min() else {
            return Vec::new();
        };
        col.iter().filter(|(l, _)| *l == first).map(|(_, i)| *i).collect()
    };
    let add = |dots: &mut [D], at: Vec<usize>, note: DotNote| {
        for i in at {
            dots[i].push_note(note.clone());
        }
    };
    for note in notes {
        if let ApproxNote::UnreachedValue { hash } = note {
            for dot in dots.iter_mut() {
                if dot.hash() == *hash {
                    dot.mark_never_initialized();
                }
            }
        }
        if let ApproxNote::UnreachedTransfer { scope_ends } = note {
            for (hash, end) in scope_ends {
                if let Some(col) = by_col.get(hash) {
                    add(dots, first_in(col, *end, *end), DotNote::UnreachedScopeExit);
                }
            }
        }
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
