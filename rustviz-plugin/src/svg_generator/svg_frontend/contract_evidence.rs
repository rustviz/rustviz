//! Extra compiler evidence for measurement. Nothing here selects or titles a
//! drawing mark. Keep places and occurrences until a rule needs display words.
use crate::facts::draw_model::Leg;
use crate::row_space::RowOf;
use super::*;
use crate::facts::schema::{BodyFacts, Ev, Occurrence, PlaceId};
use rustc_middle::mir::{Local, Location, ProjectionElem};
use rustc_middle::ty::{TyCtxt, TyKind};

#[derive(Default)]
pub(super) struct Evidence {
    pub events: Vec<(usize, Ev)>,
    pub columns: BTreeMap<PlaceId, String>,
    pub transfers: BTreeMap<Location, Transfer>,
    pub aggregates: BTreeSet<(Location, Local)>,
    pub closures: BTreeMap<Local, (Vec<String>, usize)>,
    pub initializer_rows: BTreeMap<Local, (usize, usize)>,
    pub initializer_effects: BTreeMap<Local, BTreeSet<Location>>,
    pub continuation_names: BTreeSet<String>,
    pub iterator_loans: BTreeSet<usize>,
    pub iterator_names: BTreeMap<usize, BTreeSet<String>>,
    /// The source rows of each `for` loop whose iterator holds a loan, by
    /// loan: where the iterator is the loan's holder (it is dead outside).
    pub iterator_rows: BTreeMap<usize, Vec<(usize, usize)>>,
    pub iterator_items: BTreeSet<String>,
    pub decision_rows: BTreeMap<Location, usize>,
    pub or_pattern_bindings: BTreeSet<Local>,
    pub boolean_paths: BTreeMap<Location, Vec<(String, bool)>>,
    pub transfer_destinations: BTreeMap<Location, PlaceId>,
    pub definitions: BTreeMap<Location, PlaceId>,
    pub protocol_calls: BTreeSet<Location>,
    /// D51: the `?` operator's own call, `Try::branch` (its lang item): a
    /// Copy operand fed to it is an operator's operand, folded like `+`'s.
    pub try_branch_calls: BTreeSet<Location>,
    pub protocol_consumers: BTreeMap<(usize, Location), BTreeSet<String>>,
    pub unrun_blocks: BTreeSet<rustc_middle::mir::BasicBlock>,
    /// The blocks past a call that never returns (`blocks_after_never_returning_calls`).
    pub diverged_blocks: BTreeSet<rustc_middle::mir::BasicBlock>,
    pub synthetic_places: BTreeMap<String, PlaceId>,
    pub return_shared: bool,
    pub still_live_ends: BTreeSet<(Occurrence, usize)>,
    pub live_at_ends: BTreeMap<Occurrence, BTreeSet<usize>>,
    pub conditional_returns: BTreeSet<(Local, usize)>,
    pub parameters: BTreeSet<Local>,
    pub return_rows: BTreeSet<usize>,
    pub receipts: BTreeMap<(Local, Location), BTreeSet<String>>,
    pub unborrowed_initializers: BTreeSet<(Local, usize)>,
    /// Per row, the places borrowck's loans in scope borrow at some MIR
    /// point of that row (`Borrows`, before and after each statement).
    pub borrowed_rows: BTreeMap<usize, BTreeSet<PlaceId>>,
    /// Calls (`{at:?}`) whose return value is itself a reference.
    pub reference_results: BTreeSet<Location>,
    /// G1: the places, as the drawing names them (`o`, `p.kind`), whose
    /// type (through references and boxes) is an enum: nothing after them
    /// is a field (`o.0` for `Option<&mut String>`'s payload is E0609).
    pub enum_paths: BTreeSet<String>,
}

pub(super) fn stroke(state: &ContractState, ctx: &Ctx<'_>, mark: &mut Mark, cell: Option<&Cell>, leg: &Leg, row: usize, length: usize) {
    use crate::facts::semantics::Occupancy;
    let kind = mark.kinds[0];
    let var = mark.var.clone();
    // (What a reference holds, REF.R2, is the typed reference-contents
    // model's alone: `stroke`. Contents and restrictions are separate.)
    if let Some(cell) = cell {
        if matches!(cell.occupancy, Occupancy::Alternatives(_) | Occupancy::RegionRestrictionOnly(_) | Occupancy::Empty) {
            let mode = if matches!(cell.occupancy, Occupancy::Alternatives(_)) { "alternatives" } else { "unproved" };
            mark.forbidden.push(req("G5.F1", kind, "definite_contents", &[&var, mode]));
        }
    }
    // (G6.F1 is a claim about the interval: borrowck's loans in scope on
    // the stroke's rows decide it, not the first cell alone. An iterator
    // or a holder carried across a loop restricts the lender on rows its
    // own cell doesn't list: F008/F009/F030/F034/F036.)
    let restricted = state.with_index(ctx.body.function.body, |ix| (row..row + length.max(1))
        .any(|r| ix.evidence.borrowed_rows.get(&r).is_some_and(|places| places.iter().any(|p| ix.evidence.overlaps_column(ctx, p)))))
        .unwrap_or(false);
    // (fx7: a stroke leaving an entry join starts in the join's merged state,
    // the union of every edge that enters it: borrowed if any of them is. Its
    // first row's cell is one incoming edge's alone, E0502 at a let-chain
    // `else`'s first line when only another test's edge holds the loan.)
    let entering = ctx.place.boundaries.iter().find(|b| b.entry && b.row == row && b.leg == *leg)
        .map(|b| b.entering.as_slice()).filter(|points| !points.is_empty());
    let unborrowed = |c: &Cell| c.lent.is_empty() && !c.may_lend;
    let first_unborrowed = match entering {
        Some(points) => points.iter().all(|&pt| ctx.table.row_plan_cell(ctx.body.function, ctx.column_key(), pt)
            .and_then(|o| o.cell.ok()).is_some_and(unborrowed)),
        None => ctx.place.cell_after.get(&(leg.to_owned(), row)).and_then(|&site|
            super::resolve_cell(ctx.table, ctx.body.function, ctx.column_key(), site))
            .and_then(|o| o.cell.ok()).is_some_and(unborrowed),
    };
    if kind == "stroke:own" && length > 0 && !restricted && first_unborrowed {
        mark.forbidden.push(req("G6.F1", kind, "borrowed_state", &[&var]));
    }
    // Every cell under the stroke contributes its holder requirement; the
    // first cell cannot name a dead holder for the remainder of a stroke.
    let mut hs = BTreeSet::new();
    let mut held = BTreeSet::new();
    for r in row..row + length.max(1) {
        if let Some(c) = ctx.place.cell_after.get(&(leg.to_owned(), r))
            .and_then(|&site| super::resolve_cell(ctx.table, ctx.body.function, ctx.column_key(), site))
            .and_then(|o| o.cell.ok()) {
            hs.extend(state.holders(ctx, c, r, leg).into_iter().filter(|name| state.with_index(ctx.body.function.body,
                |ix| ix.evidence.holder_in_scope(name, r)).unwrap_or(false)));
            held.extend(c.holds.iter().copied());
        }
    }
    held.extend(cell.into_iter().flat_map(|c| c.holds.iter().copied()));
    // (Every cell under an owner's stroke contributes the lenders its value
    // keeps borrowed, as for its holders: a stroke crossing a store of new
    // references owes them, C007.)
    if kind == "stroke:own" && mark.required.iter().any(|q| q.rule == "OWN.R1" || q.rule == "OWN.R2") {
        let ls = lenders(ctx, &held.iter().copied().collect::<Vec<_>>());
        mark.required.retain(|q| q.rule != "OWN.C4");
        if !ls.is_empty() {
            mark.required.push(req("OWN.C4", kind, "names_all", &ls.iter().map(String::as_str).collect::<Vec<_>>()));
        }
    }
    static_claims(ctx, mark, kind, held);
    // (lv2: an owner's stroke drawn in the owner's own state, the slant into
    // an arm whose cells' loans rustc ends on the way in (`slant_permission`),
    // owes no holder: as for one holder, `ContractState::stroke`, only a
    // stroke drawn borrowed, with OWN.R2, names them.)
    if hs.len() > 1 && kind == "stroke:own" && mark.required.iter().any(|q| q.rule == "OWN.R2") {
        mark.required.retain(|q| q.rule != "OWN.C1");
        let by_construct: BTreeMap<String, &'static str> = (row..row + length.max(1)).filter_map(|r| ctx.place.cell_after.get(&(leg.to_owned(), r))
            .and_then(|&site| super::resolve_cell(ctx.table, ctx.body.function, ctx.column_key(), site))
            .and_then(|o| o.cell.ok()).map(|c| construct_holders(ctx, c))).flatten().collect();
        for h in hs {
            mark.required.push(match by_construct.get(&h) {
                Some(w) => req("OWN.C1", kind, "holder_name", &[&h, w]),
                None => req("OWN.C1", kind, "name", &[&h]),
            });
        }
    }
    state.with_index(ctx.body.function.body, |ix| {
        // D1 includes field strokes. Require a compiler point inside this
        // binding's initializer and a row before its lexical end; a call's
        // internal point can also back the stroke after the binding exists.
        if let Some(crate::facts::draw_model::CellRef::Point(point)) = ctx.place.cell_after.get(&(leg.to_owned(), row)) {
            let at = match point {
                crate::facts::SegmentPoint::Before(at) | crate::facts::SegmentPoint::After(at) => at,
                crate::facts::SegmentPoint::Edge { from, .. } => from,
            };
            if ctx.place.locals.iter().any(|local|
                ix.evidence.initializer_rows.get(local).is_some_and(|&(first, end)| first <= row && row < end)
                && ix.evidence.initializer_effects.get(local).is_some_and(|sites| sites.contains(at))) {
                mark.forbidden.push(req("INIT.F1", kind, "premature_binding", &[&var]));
            }
        }
        if kind == "stroke:own" && length > 0 && !restricted && ctx.place.locals.iter()
            .any(|local| ix.evidence.unborrowed_initializers.contains(&(*local, row))) {
            mark.forbidden.push(req("G6.F1", kind, "borrowed_state", &[&var]));
            let later_borrow = ix.evidence.events.iter().any(|(r, ev)| row < *r && *r < row + length
                && matches!(&ev.fact, Fact::Borrow { loan, .. } if ctx.table.loan(ctx.body.function, *loan)
                    .is_some_and(|l| l.lender_local.is_some_and(|local| ctx.place.locals.contains(&local)))));
            if !later_borrow {
                // Do not demand the same future borrow that G6 forbids.
                mark.required.retain(|q| q.rule != "OWN.C1");
                // (Only a borrowed state: a possibly missing value stays one.)
                for q in mark.required.iter_mut().filter(|q| q.rule == "OWN.R2" && matches!(q.args.first().map(String::as_str), Some("readonly" | "unusable"))) {
                    q.args = vec!["full".into()];
                }
            }
        }
        for local in &ctx.place.locals {
            if let Some((captures, count)) = ix.evidence.closures.get(local)
                .filter(|_| cell.is_some_and(|c| c.init == crate::facts::table::Init::Own)) {
                mark.required.push(req("OWN.C5", kind, "names_all", &captures.iter().map(String::as_str).collect::<Vec<_>>()));
                mark.forbidden.push(req("OWN.F2", kind, "capture_count", &[&count.to_string()]));
            }
        }
    });
    mark.forbidden.sort(); mark.forbidden.dedup();
}

/// A constant a reference keeps (`"hi"`, a promoted `&5`) is no borrowed
/// place: borrowck issues no loan for it (its record is synthetic,
/// `LoanInfo.source` "static"). A clause naming it as borrowed, lent or
/// a loan is false (cal1o: c6_10's "keeps \"negative\" … borrowed").
fn static_claims(ctx: &Ctx<'_>, mark: &mut Mark, kind: &'static str, loans: impl IntoIterator<Item = usize>) {
    let constants: BTreeSet<String> = loans.into_iter().filter_map(|l| ctx.table.loan(ctx.body.function, l))
        .filter(|info| info.is_constant()).map(|info| crate::expr_visitor_utils::display_text(&info.lender))
        .filter(|c| !c.is_empty()).collect();
    if !constants.is_empty() {
        mark.forbidden.push(req("STATIC.F1", kind, "constant_loan", &constants.iter().map(String::as_str).collect::<Vec<_>>()));
    }
}

fn end_qualifiers(mark: &Mark, var: &str) -> Vec<String> {
    if mark.end_args.is_empty() { vec![var.to_owned()] } else { mark.end_args.clone() }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn dot(state: &ContractState, ctx: &Ctx<'_>, mark: &mut Mark, _leg: &Leg, row: usize, members: &[&ModelBoundary], before: Option<&Cell>, after: Option<&Cell>) {
    let kind = mark.kinds[0];
    let var = mark.var.clone();
    // (Every leg's cell on the row: a branch's arms each store a constant
    // into a value the dot's own leg resolves no cell for.)
    let legs: Vec<&Cell> = ctx.place.cell_after.iter().filter(|((_, r), _)| *r == row)
        .filter_map(|(_, &site)| super::resolve_cell(ctx.table, ctx.body.function, ctx.column_key(), site))
        .filter_map(|o| o.cell.ok()).collect();
    static_claims(ctx, mark, kind, before.into_iter().chain(after).chain(legs).flat_map(|c| c.holds.iter().copied())
        .chain(members.iter().flat_map(|b| b.ends.iter().map(|&i| ctx.body.model.ends[i].loan))));
    state.with_index(ctx.body.function.body, |ix| {
        let e = &ix.evidence;
        for local in &ctx.place.locals {
            for source in members.iter().filter_map(|b| b.at)
                .filter_map(|at| e.receipts.get(&(*local, at))).flatten() {
                let rule = if mark.kinds.contains(&"dot:move_in") { "MOVEIN.R2" } else { "INIT.R2" };
                mark.required.push(req(rule, kind, "name", &[source]));
            }
            if e.initializer_rows.get(local).is_some_and(|&(first, end)| first <= row && row < end)
                && e.initializer_effects.get(local).is_some_and(|sites| members.iter().any(|b| b.at.is_some_and(|at| sites.contains(&at)))) {
                mark.forbidden.push(req("INIT.F1", kind, "premature_binding", &[&var]));
            }
        }
        for b in members {
            if b.at.and_then(|at| e.transfers.get(&at)).is_some_and(|t| e.is_whole_column(ctx, t)) {
                mark.forbidden.push(req("PART.F2", kind, "inside_whole", &[&var]));
            }
            // (Only a drop of this place, a part of it or a whole it is part
            // of: a sibling field's moved-out payload leaves this one's
            // drop unconditional, F002/F006.)
            if b.drops.iter().any(|d| d.how == crate::facts::schema::DropHow::NothingToDrop && d.place.as_ref().is_none_or(|p| e.overlaps_column(ctx, p))) {
                mark.forbidden.push(req("DROP.F4", kind, "unconditional_drop", &[&var]));
            }
        }
        // Drop alternatives of this place on one dot, one per exit edge,
        // that leave different parts to drop (`return if d { e.name } else
        // { e.bio }`, C036): each clause owes the named boolean condition
        // that selects its edge, from the SwitchInt's reachability.
        let mut alternatives: BTreeMap<Location, BTreeSet<(Vec<crate::facts::schema::EndProjection>, &'static str)>> = BTreeMap::new();
        // (The row's facts, as `row_facts` reads them for a dot whose
        // boundaries are structural: a function exit's.)
        // (cn2 F7: not a branch's fork dot, which states no drop: the exits'
        // own dots on the row state theirs.)
        let fork_only = members.iter().any(|b| b.structure == "fork") && members.iter().all(|b| b.effects.is_empty() && b.drops.is_empty());
        let drops_here: Vec<&Ev> = if members.iter().all(|b| b.effects.is_empty() && b.drops.is_empty()) {
            e.events.iter().filter(|(r, _)| *r == row).map(|(_, ev)| ev).collect()
        } else { e.events_at(members).collect() };
        for ev in drops_here {
            if let (Fact::Drop { how, at_reassign: false, .. }, Some(exit), Some(place)) = (&ev.fact, ev.occurrence.exit, ev.place.as_ref()) {
                if e.overlaps_column(ctx, place) { alternatives.entry(exit).or_default().insert((place.projection.clone(), how.as_str())); }
            }
        }
        if !fork_only && alternatives.len() > 1 && alternatives.values().collect::<BTreeSet<_>>().len() > 1 {
            let conditions: Vec<(Location, &Vec<(String, bool)>)> = alternatives.keys()
                .filter_map(|at| e.boolean_paths.get(at).map(|c| (*at, c))).collect();
            for (at, paths) in &conditions {
                for (name, value) in paths.iter().filter(|(n, v)| conditions.iter().any(|(other, ps)| other != at && ps.contains(&(n.clone(), !v)))) {
                    mark.required.push(req("DROP.C1", "dot:drop", "boolean_path", &[name, if *value { "true" } else { "false" }]));
                }
            }
        }
        let mut borrowed = Vec::new();
        for ev in e.events_at(members) {
            match &ev.fact {
                Fact::Borrow { loan, .. } => if let Some(loan) = ctx.table.loan(ctx.body.function, *loan) { borrowed.push(loan); },
                Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } => {
                    // (A reference to a constant holds no loan: none ends.)
                    // (D34: nor a reborrow of static data, which no clause
                    // names as kept borrowed.)
                    if let Some(info) = ctx.table.loan(ctx.body.function, *loan).filter(|_| !ctx.table.static_data(ctx.body.function, *loan)) {
                        let holder = ev.end_places.iter().any(|p| ctx.place.locals.iter().any(|l| l.index() == p.local) && p.name == *ctx.rap.name());
                        // Every continuing-loan rule shares the resolved
                        // end qualifiers. A caller loan can continue on the
                        // same dot where a separately named reborrow ends.
                        // (F005: a local child loan that really ends here
                        // qualifies its own end, beside the caller's.)
                        let args = mark.forbidden.iter().find(|q| q.rule == "REL.F2" && q.fact == "borrow_ends")
                            .map_or_else(|| end_qualifiers(mark, &var), |q| q.args.clone());
                        if holder && info.source == crate::facts::schema::LoanSource::Caller {
                            mark.forbidden.push(req("REL.F4", kind, "borrow_ends", &args.iter().map(String::as_str).collect::<Vec<_>>()));
                            // R1 already assigns the caller end its semantic
                            // reason. Keep any true release requirement for
                            // another occurrence sharing this mark.
                            mark.required.push(req("REL.H1", kind, "holder_last_use", &[]));
                        }
                        // (A constant's "static" loan goes on as no borrow.)
                        if holder && matches!(ev.fact, Fact::HoldEnd { .. }) && !info.is_constant() {
                            mark.forbidden.push(req("REL.F3", kind, "borrow_ends", &args.iter().map(String::as_str).collect::<Vec<_>>()));
                            for p in &ev.continuing_places {
                                mark.required.push(req("REL.C2", kind, "name", &[&p.name]));
                            }
                            if let Some(local) = ev.continuing_iterator {
                                let name = ix.vars.iter().find(|v| v.local == local.index()).map_or("<iterator>", |v| v.name.as_str());
                                mark.required.push(req("REL.C2", kind, "name", &[name]));
                            }
                        }
                    }
                }
                Fact::Init { maybe_had: true, .. } if ev.changed_local().is_some_and(|l| ctx.place.locals.contains(&l)) =>
                    mark.forbidden.push(req("DROP.F5", kind, "unguarded_old_drop", &[])),
                _ => {}
            }
        }
        if ctx.rap.is_ref() && after.is_some_and(|c| c.lent.is_empty()) {
            let mut holders = BTreeSet::new();
            for loan in borrowed.iter().filter(|l| ctx.place.locals.iter().any(|local|
                l.lender_local == Some(*local)
                    && l.target_for(ctx.column_key().places) == crate::facts::semantics::BorrowTarget::Referent)) {
                holders.extend(loan.holders.iter().filter_map(|p| loan.place_wording(p).map(str::to_owned)));
                holders.extend(loan.to_call.iter().cloned());
            }
            if !holders.is_empty() {
                let mut args = vec![var.as_str()];
                args.extend(holders.iter().map(String::as_str));
                mark.forbidden.push(req("LEND.F1", kind, "slot_borrow", &args));
            }
        }
        if !borrowed.is_empty() && borrowed.iter().all(|l| crate::facts::semantics::LoanKind::from(l.kind).exclusive()) {
            mark.forbidden.push(req("LEND.F2", kind, "shared_lend", &[&var]));
        }
        // "x borrows a resource" is x's claim as a holder: a loan x lends
        // on this dot (`println!` borrowing the reference itself) is not
        // what x borrows. A formatting borrow of the reference slot does
        // not decide the type of the payload the reference already points
        // to (e.g. &String).
        let held: Vec<_> = borrowed.iter().filter(|l| !ctx.place.locals.iter().any(|local| l.lender_local == Some(*local))).collect();
        if !held.is_empty() && held.iter().all(|l| l.borrowed_type.is_some_and(|t| !t.resource))
            && (!ctx.rap.is_ref() || before.or(after).is_some_and(|c|
                c.value_type.is_some_and(|t| t.referent_resource == Some(false)))) {
            mark.forbidden.push(req("G2", kind, "borrowed_resource", &[]));
        }
        if after.is_some_and(|c| e.events_at(members).any(|ev| e.live_at_ends.get(&ev.occurrence)
            .is_some_and(|live| c.lent.iter().any(|l| live.contains(&l.loan))))) {
            mark.forbidden.push(req("REL.F3", kind, "unrestricted", &[&var]));
        }
        if e.events_at(members).any(|ev| matches!(&ev.fact, Fact::BorrowEnd { loan, .. }
            if e.still_live_ends.contains(&(ev.occurrence, *loan)))) {
            mark.forbidden.push(req("REL.F3", kind, "unrestricted", &[&var]));
            let args = mark.forbidden.iter().find(|q| q.rule == "REL.F2" && q.fact == "borrow_ends")
                                .map_or_else(|| vec![var.clone()], |q| q.args.clone());
                            mark.forbidden.push(req("REL.F3", kind, "borrow_ends", &args.iter().map(String::as_str).collect::<Vec<_>>()));
        }
        // A parameter's frame ends at a return, not its last read. MIR's
        // Return spans and typed explicit exit locations supply those rows.
        let written_exit = ctx.body.exits.get(&row).is_some_and(|exits| exits.iter().any(|e| matches!(e, super::Exit::Return | super::Exit::Try)));
        if ctx.place.locals.iter().any(|l| e.parameters.contains(l))
            && !written_exit && !e.return_rows.contains(&row)
            && !members.iter().any(|b| b.drops.iter().any(|d| d.how != crate::facts::schema::DropHow::NothingToDrop)) {
            mark.forbidden.push(req("DROP.F6", kind, "unconditional_scope", &[&var]));
        }
        if ctx.place.locals.iter().any(|l| e.conditional_returns.contains(&(*l, row))) {
            mark.forbidden.push(req("G3.F1", kind, "unconditional_return", &[&var]));
        }
        // Eliminate synthetic Continue bindings from required prose. A
        // resolved transfer already names the successful payload's producer.
        let synthetic_origin = mark.required.iter().any(|q| q.args.iter().any(|a| e.continuation_names.contains(a)));
        mark.required.retain(|q| !q.args.iter().any(|a| e.continuation_names.contains(a)));
        if synthetic_origin {
            // The original obligation is still a produced value, even where
            // value flow has not resolved the producer's public name yet.
            mark.required.push(req("INIT.R2", kind, "successful_result", &[]));
        }
        for q in &mut mark.required {
            if matches!(q.rule, "OWN.C1" | "LEND.R2" | "REL.R2") {
                let loans: BTreeSet<_> = members.iter().flat_map(|b| b.loans.iter().copied()).collect();
                // (Only inside the loop: before it, or after it ends, the
                // iterator holds nothing, `shared` of `vec![&c, &d]`.)
                if !loans.is_empty() && loans.iter().all(|l| e.iterator_loans.contains(l) && e.in_iterator_rows(*l, row)) {
                    q.fact = "names_any";
                    q.args = loans.iter().filter_map(|l| e.iterator_names.get(l)).flatten().cloned().collect();
                }
            }
        }
    });
    if ctx.body.model.transfers.iter().any(|t| t.column == *ctx.rap.name() && ctx.place.locals.contains(&t.local)
        && t.returned && t.alternative && members.iter().any(|b| b.at == Some(t.at))) {
        mark.forbidden.push(req("G3.F1", kind, "unconditional_return", &[&var]));
    }
    if state.with_index(ctx.body.function.body, |ix| ix.evidence.aggregates.iter().any(|(at, local)|
        ctx.place.locals.contains(local) && members.iter().any(|b| b.occurrences.iter().any(|o| o.id.occurrence.at == *at)))).unwrap_or(false) {
        mark.forbidden.push(req("INIT.F2", kind, "aggregate_copy", &[&var]));
    }
    if mark.kinds.contains(&"dot:join") && after.is_some_and(|c| c.init == crate::facts::table::Init::Maybe) {
        mark.forbidden.push(req("JOIN.F2", kind, "definite_join", &[&var]));
    }
    // A drop at a terminal join has no subsequent usability requirement.
    if members.iter().any(|b| b.effects.contains(&Fx::TempDrop))
        || members.iter().any(|b| !b.drops.is_empty()) && after.is_none_or(|c| !matches!(c.init, crate::facts::table::Init::Own | crate::facts::table::Init::Partly)) {
        mark.required.retain(|q| q.rule != "JOIN.R1");
    }
    if before.or(after).is_some_and(|c| c.value_type.is_some_and(|t| t.referent_resource == Some(false))) {
        mark.forbidden.push(req("G2", kind, "referent_resource", &[&var]));
    }
    mark.required.sort(); mark.required.dedup();
    mark.forbidden.sort(); mark.forbidden.dedup();
}

pub(super) fn arrow(state: &ContractState, body: &SingleBody, _arrow: &Arrow, rec: Option<&ArrowRecord>, _table: &crate::facts::table::StateTable, mark: &mut Mark) {
    let kind = mark.kinds[0];
    let mut continuing = false;
    state.with_index(body.function.body, |ix| {
        if let Some(r) = rec {
            if let Some(id) = &r.effect {
                let at = id.occurrence.at;
                if let Some(dest) = ix.evidence.transfer_destinations.get(&at)
                    .filter(|d| ix.evidence.or_pattern_bindings.contains(&d.local)) {
                    for (name, value) in ix.evidence.boolean_paths.get(&at).into_iter().flatten() {
                        let alternative = ix.evidence.transfer_destinations.iter().any(|(other, d)| d == dest && *other != at
                            && ix.evidence.boolean_paths.get(other).is_some_and(|ps| ps.contains(&(name.clone(), !value))));
                        if alternative {
                            mark.required.push(req("G3", kind, "boolean_path", &[name, if *value { "true" } else { "false" }]));
                        }
                    }
                }
            }
            continuing = ix.evidence.live_at_ends.iter().any(|(occ, live)|
                r.at == Some(occ.at)
                    && r.edge == occ.successor.map(|to| crate::facts::draw_model::MirEdge { from: occ.at, to })
                    && r.release_remaining.iter().any(|loan| live.contains(loan)));
        }
        if let Some(r) = rec.filter(|r| matches!(r.arrow, Arrow::Release { .. })) {
            if ix.evidence.still_live_ends.iter().any(|(occ, loan)| r.loan == Some(*loan)
                && r.at == Some(occ.at)
                && r.edge == occ.successor.map(|to| crate::facts::draw_model::MirEdge { from: occ.at, to })) {
                mark.forbidden.push(req("REL.F3", kind, "released_as_fact", &[]));
            }
        }
        if let Some(t) = rec.and_then(|r| r.at.as_ref()).and_then(|at| ix.evidence.transfers.get(at))
            .filter(|t| rec.and_then(|r| r.place.as_ref()) == Some(&t.compiler_place)) {
            if let Some(payload) = &t.payload {
                mark.forbidden.push(req("ARROW.F2", kind, "invented_payload_field", &[payload]));
            }
        }
        if ix.evidence.return_shared && kind == "arrow:return" {
            mark.forbidden.push(req("ARROW.F4", kind, "moved_reference_result", &[]));
        }
    });
    if let Some(rec) = rec {
        // (A reborrow of the referent of a call's whole reference result
        // is that same reference, F001/F016/F023/F028: no projected part.)
        let whole_reference = |o: &crate::facts::draw_model::CallResultOrigin| o.borrow.is_some()
            && o.projection == [crate::facts::draw_model::ResultProjection::Deref]
            && state.with_index(body.function.body, |ix| ix.evidence.reference_results.contains(&o.at)).unwrap_or(false);
        if rec.call_result.as_ref().is_some_and(|o| !o.projection.is_empty() && !whole_reference(o)) {
            mark.forbidden.push(req("ARROW.F3", kind, "whole_call_result", &[]));
        }
        let hold_end = rec.ends.iter().any(|&i| body.model.ends[i].reason != EndReason::LoanEnds);
        if hold_end || continuing {
            mark.forbidden.push(req("REL.F3", kind, "unrestricted", &[mark.to.as_deref().unwrap_or("")]));
            if hold_end { mark.forbidden.push(req("REL.F3", kind, "borrow_ends", &[&mark.var])); }
        }
    }
}

/// The place `path` of type `ty` and its struct/tuple fields (the
/// program's own types, three levels): whether each is an enum.
fn enum_places<'tcx>(tcx: TyCtxt<'tcx>, ty: rustc_middle::ty::Ty<'tcx>, path: String, depth: usize, out: &mut BTreeMap<String, bool>) {
    let mut ty = ty;
    loop {
        ty = ty.peel_refs();
        if ty.is_box() { ty = ty.expect_boxed_ty(); } else { break; }
    }
    match ty.kind() {
        TyKind::Adt(def, _) if def.is_enum() => { out.insert(path, true); }
        TyKind::Adt(def, args) if def.is_struct() && def.did().is_local() && depth < 3 => {
            out.insert(path.clone(), false);
            for field in def.non_enum_variant().fields.iter() {
                enum_places(tcx, field.ty(tcx, args), format!("{path}.{}", field.name), depth + 1, out);
            }
        }
        TyKind::Tuple(fields) if depth < 3 => {
            out.insert(path.clone(), false);
            for (i, field) in fields.iter().enumerate() { enum_places(tcx, field, format!("{path}.{i}"), depth + 1, out); }
        }
        _ => { out.insert(path, false); }
    }
}

pub(super) struct Transfer {
    pub place: PlaceId,
    pub compiler_place: String,
    /// A single-field variant's payload was selected, without selecting a
    /// field *inside* that payload. The enum field is not a tuple field.
    pub payload: Option<String>,
}

impl Evidence {
    /// Whether `row` is inside a `for` loop whose iterator holds `loan`.
    pub fn in_iterator_rows(&self, loan: usize, row: usize) -> bool {
        self.iterator_rows.get(&loan).is_some_and(|rows| rows.iter().any(|&(a, b)| a <= row && row <= b))
    }

    pub fn new(tcx: TyCtxt<'_>, facts: &BodyFacts, bindings: &crate::expr_visitor_utils::BindingNameCache) -> Self {
        let Some(def) = facts.def_id.as_local() else { return Self::default() };
        let bwf = crate::portable::get_body_with_borrowck_facts(tcx, def);
        let body = &bwf.body;
        let running = crate::facts::draw_model::running_blocks(tcx, body);
        let mut out = Self {
            diverged_blocks: crate::facts::draw_model::blocks_after_never_returning_calls(tcx, body),
            unrun_blocks: body.basic_blocks.indices().filter(|bb| !running.contains(bb)
                || facts.skipped_closure_returns.contains_key(bb)).collect(),
            events: facts.rows.iter().flat_map(|r| r.facts.iter()
                .filter(|e| e.drop_route != crate::facts::schema::DropRoute::Unwind)
                .map(move |e| (r.line, e.clone()))).collect(),
            columns: facts.projected_columns.clone(),
            return_shared: body.local_decls[rustc_middle::mir::RETURN_PLACE].ty.ref_mutability().is_some_and(|m| !m.is_mut()),
            parameters: body.args_iter().collect(),
            return_rows: BTreeSet::from([tcx.end_row_of(body.span.source_callsite()).0]),
            ..Self::default()
        };
        for place in facts.temps.iter().map(|t| PlaceId { local: t.local, projection: Vec::new() })
            .chain(out.events.iter().filter_map(|(_, ev)| match &ev.fact { Fact::TempDrop { place, .. } => Some(place.clone()), _ => None })) {
            out.synthetic_places.insert(crate::facts::draw_model::synthetic_name(&place), place);
        }
        for v in &facts.vars {
            let local = Local::from_usize(v.local);
            out.columns.insert(PlaceId::local(local), v.name.clone());
            if facts.value_flow.continuation_bindings.contains(&local) {
                out.continuation_names.insert(v.name.clone());
            }
            if let TyKind::Closure(id, _) = body.local_decls[local].ty.kind() {
                let Some(id) = id.as_local() else { continue };
                let captures = tcx.closure_captures(id);
                let names = captures.iter().map(|c| bindings.binding_name(&tcx, c.get_root_variable())).collect();
                let by_value = captures.iter().filter(|c| matches!(c.info.capture_kind, rustc_middle::ty::UpvarCapture::ByValue)).count();
                out.closures.insert(local, (names, by_value));
            }
        }
        // G1, by MIR type: every binding of a name agrees, or the path is
        // left out (a shadowed name of another type).
        let mut enums: BTreeMap<String, bool> = BTreeMap::new();
        for v in &facts.vars {
            let mut paths = BTreeMap::new();
            enum_places(tcx, body.local_decls[Local::from_usize(v.local)].ty, crate::expr_visitor_utils::display_text(&v.name), 0, &mut paths);
            for (path, is_enum) in paths { *enums.entry(path).or_insert(true) &= is_enum; }
        }
        out.enum_paths = enums.into_iter().filter(|(_, e)| *e).map(|(p, _)| p).collect();
        // These are rustc's binding -> MIR-local identities and the lexical
        // initializer's actual span, not a search for names or `let` text.
        // A destination store can run inside an initializer before the Rust
        // binding is in scope (D1); MIR storage alone cannot answer that.
        for (&local, _) in &facts.bindings.locals {
            let Some(hir) = body.local_decls[local].source_info.scope.lint_root(&body.source_scopes) else { continue };
            if facts.bindings.declarations.get(&hir) != Some(&local) { continue; }
            if tcx.hir_parent_iter(hir).take_while(|(_, node)| !matches!(node, rustc_hir::Node::Expr(_) | rustc_hir::Node::LetStmt(_)))
                .any(|(_, node)| matches!(node, rustc_hir::Node::Pat(pat) if matches!(pat.kind, rustc_hir::PatKind::Or(_)))) {
                out.or_pattern_bindings.insert(local);
            }
            for (_, node) in tcx.hir_parent_iter(hir) {
                if let rustc_hir::Node::LetStmt(stmt) = node {
                    let mut binds_this = false;
                    stmt.pat.each_binding(|_, id, _, _| binds_this |= id == hir);
                    if let Some(init) = stmt.init.filter(|_| binds_this) {
                        let span = init.span.source_callsite();
                        let sm = tcx.sess.source_map();
                        out.initializer_rows.insert(local, (sm.row_of(span).0, sm.end_row_of(span).0));
                        let sites = out.initializer_effects.entry(local).or_default();
                        for (bb, data) in body.basic_blocks.iter_enumerated() {
                            for i in 0..=data.statements.len() {
                                let at = Location { block: bb, statement_index: i };
                                let effect = body.source_info(at).span.source_callsite();
                                if span.contains(effect) && !span.source_equal(effect) { sites.insert(at); }
                            }
                        }
                    }
                    break;
                }
                if matches!(node, rustc_hir::Node::Item(_) | rustc_hir::Node::Param(_)) { break; }
            }
        }
        out.iterator_loans.extend(facts.iterators.iter().flat_map(|i| i.loans.iter().copied()));
        for iterator in &facts.iterators {
            out.iterator_items.extend(iterator.bindings.iter().filter_map(|b| facts.bindings.locals.get(&b.local)).cloned());
            let name = facts.bindings.locals.get(&iterator.storage)
                .map(|n| crate::expr_visitor_utils::display_text(n)).unwrap_or_else(|| "<iterator>".to_owned());
            for loan in &iterator.loans { out.iterator_names.entry(*loan).or_default().insert(name.clone()); }
            let sm = tcx.sess.source_map();
            let site = iterator.site.source_callsite();
            let rows = (sm.row_of(site).0, sm.end_row_of(site).0);
            for loan in &iterator.loans { out.iterator_rows.entry(*loan).or_default().push(rows); }
            // A written iterator moved into the for-loop's hidden storage
            // is still its named holder before that move. A collection
            // converted into an iterator is not: require equal MIR types.
            if let Some(head) = &iterator.head {
                let local = Local::from_usize(head.place.local);
                if head.place.projection.is_empty() && facts.bindings.locals.contains_key(&local)
                    && body.local_decls[local].ty == body.local_decls[iterator.storage].ty {
                    for loan in &iterator.loans {
                        out.iterator_names.entry(*loan).or_default().insert(crate::expr_visitor_utils::display_text(&head.place.name));
                    }
                }
            }
        }
        // Named boolean SwitchInt operands retain exact path conditions
        // even when several or-pattern alternatives share one source arm.
        // Reachability stops at a loop backedge to this switch; a block
        // reachable from both outcomes has no definite condition.
        use rustc_middle::mir::TerminatorKind;
        let flow = crate::facts::flow::Flow::new(tcx, body);
        let source_bindings: BTreeSet<_> = facts.bindings.locals.keys().copied().collect();
        let mut protocol_loans = BTreeSet::new();
        let mut consumers: BTreeMap<usize, Vec<(Location, String)>> = BTreeMap::new();
        for (switch, data) in body.basic_blocks.iter_enumerated() {
            if let TerminatorKind::Call { func, args, fn_span, call_source, .. } = &data.terminator().kind {
                let at = body.terminator_loc(switch);
                // (CR16: and a string literal pattern's comparison, D13.)
                let protocol = crate::facts::draw_model::call_protocol(tcx, func).is_some()
                    || *call_source == rustc_middle::mir::CallSource::MatchCmp;
                if protocol { out.protocol_calls.insert(at); }
                if func.const_fn_def().is_some_and(|(def_id, _)| tcx.is_lang_item(tcx.trait_item_of(def_id).unwrap_or(def_id), rustc_hir::LangItem::TryTraitBranch)) {
                    out.try_branch_calls.insert(at);
                    // (And the statement that copies the operand into the
                    // argument's temporary, `_6 = copy _1; branch(move _6)`.)
                    for arg in args.iter().filter_map(|a| a.node.place()).filter(|p| p.projection.is_empty()) {
                        for (i, st) in data.statements.iter().enumerate() {
                            if let rustc_middle::mir::StatementKind::Assign(a) = &st.kind {
                                if a.0.local == arg.local && a.0.projection.is_empty() { out.try_branch_calls.insert(Location { block: switch, statement_index: i }); }
                            }
                        }
                    }
                }
                // The shared MIR value-flow service follows copies and
                // reborrows through coercions; names never identify loans.
                for (loan, (definition, _)) in bwf.borrow_set.location_map().iter().enumerate() {
                    if !args.iter().filter_map(|a| a.node.place()).any(|p|
                        flow.carries(p, at, *definition, crate::facts::flow::Stop::At(&source_bindings))) { continue; }
                    if protocol { protocol_loans.insert(loan); }
                    else if let Some(name) = crate::facts::draw_model::callee_name(tcx, func, *fn_span) {
                        consumers.entry(loan).or_default().push((at, name));
                    }
                }
            }
            let TerminatorKind::SwitchInt { discr, targets } = &data.terminator().kind else { continue };
            out.decision_rows.insert(body.terminator_loc(switch), tcx.row_of(data.terminator().source_info.span.source_callsite()).0);
            let Some(place) = discr.place().filter(|p| p.ty(body, tcx).ty.is_bool()) else { continue };
            // (`if d` tests a temporary copy of `d`, assigned in the
            // switch's own block: the condition is the copied place.)
            let place = data.statements.iter().rev().find_map(|st| match &st.kind {
                rustc_middle::mir::StatementKind::Assign(a) if a.0 == place => match &a.1 {
                    rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Copy(p) | rustc_middle::mir::Operand::Move(p))
                        if place.projection.is_empty() && !facts.bindings.locals.contains_key(&place.local) => Some(*p),
                    _ => None,
                },
                _ => None,
            }).unwrap_or(place);
            let Some((name, _)) = crate::facts::draw_model::resolved_place_label(tcx, body, facts, place) else { continue };
            let reach = |start| {
                let mut seen = BTreeSet::new();
                let mut work = vec![start];
                while let Some(bb) = work.pop() {
                    if bb == switch || !seen.insert(bb) { continue; }
                    match &body[bb].terminator().kind {
                        TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => work.push(*real_target),
                        term => work.extend(term.successors().filter(|bb| !body[*bb].is_cleanup)),
                    }
                }
                seen
            };
            let yes = reach(targets.target_for_value(1));
            let no = reach(targets.target_for_value(0));
            for (bb, data) in body.basic_blocks.iter_enumerated() {
                if yes.contains(&bb) == no.contains(&bb) { continue; }
                for statement_index in 0..=data.statements.len() {
                    out.boolean_paths.entry(Location { block: bb, statement_index }).or_default().push((name.clone(), yes.contains(&bb)));
                }
            }
        }
        let dominators = body.basic_blocks.dominators();
        for (_, ev) in &out.events {
            let Fact::BorrowEnd { loan, .. } = ev.fact else { continue };
            if !protocol_loans.contains(&loan) { continue; }
            let at = ev.occurrence.at;
            let names = out.protocol_consumers.entry((loan, at)).or_default();
            for (call, name) in consumers.get(&loan).into_iter().flatten() {
                // A sibling-path call cannot explain this end. Only a
                // consumer that ran before this occurrence is required.
                if dominators.is_reachable(at.block) && dominators.is_reachable(call.block)
                    && dominators.dominates(call.block, at.block)
                    && (call.block != at.block || call.statement_index <= at.statement_index) {
                    names.insert(name.clone());
                }
            }
        }
        // Value flow follows each operand through staging aggregates to its
        // eventual binding store. Different branch sources remain separate
        // obligations; the G4 reader can satisfy them on touching arrows.
        use crate::facts::value_flow::{OperandEffect, ResultDestination};
        for (read, destinations) in &facts.value_flow.transfers {
            let source = match &read.effect {
                OperandEffect::Copy(s) | OperandEffect::Move(s) => s,
                _ => continue,
            };
            if !read.exact || !facts.bindings.locals.contains_key(&source.local)
                || facts.value_flow.continuation_bindings.contains(&source.local)
                || source.label != source.column { continue; }
            for dest in destinations {
                if let ResultDestination::Binding(local, path, at) = dest {
                    if path.is_empty() && *local != source.local {
                        out.receipts.entry((*local, *at)).or_default().insert(source.label.clone());
                    }
                }
            }
        }
        let mut returns: BTreeMap<usize, Vec<(Location, Local)>> = BTreeMap::new();
        for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) {
            if matches!(data.terminator().kind, rustc_middle::mir::TerminatorKind::Return
                | rustc_middle::mir::TerminatorKind::Call { target: None, .. }) {
                out.return_rows.insert(tcx.end_row_of(data.terminator().source_info.span.source_callsite()).0);
            }
            for (i, stmt) in data.statements.iter().enumerate() {
                if let rustc_middle::mir::StatementKind::Assign(a) = &stmt.kind {
                    if a.0.as_local() != Some(rustc_middle::mir::RETURN_PLACE) { continue; }
                    if let rustc_middle::mir::Rvalue::Use(op) = &a.1 {
                        if let Some(p) = op.place() {
                            let row = tcx.row_of(stmt.source_info.span.source_callsite()).0;
                            returns.entry(row).or_default().push((Location { block: bb, statement_index: i }, p.local));
                        }
                    }
                }
            }
        }
        let dom = body.basic_blocks.dominators();
        for (row, stores) in returns {
            for &(at, local) in &stores {
                if stores.iter().any(|&(other, source)| source != local && dom.is_reachable(at.block) && dom.is_reachable(other.block)
                    && !dom.dominates(at.block, other.block) && !dom.dominates(other.block, at.block)) {
                    out.conditional_returns.insert((local, row));
                }
            }
        }
        // Compare reported ends with borrowck's unmodified loan-in-scope
        // dataflow at the exact successor. Region/carrier restrictions can
        // outlive a fieldless value or a holder's final read (D2/D3).
        use rustc_mir_dataflow::Analysis;
        let mut loans = rustc_borrowck::consumers::Borrows::new(tcx, body, &bwf.region_inference_context, &bwf.borrow_set)
            .iterate_to_fixpoint(tcx, body, None).into_results_cursor(body);
        for (row, ev) in &out.events {
            if !matches!(ev.fact, Fact::Init { reassign: false, .. }) { continue; }
            let at = ev.occurrence.at;
            let data = &body[at.block];
            let local = ev.changed_local().or_else(|| match data.statements.get(at.statement_index) {
                Some(st) => match &st.kind {
                    rustc_middle::mir::StatementKind::Assign(a) => a.0.as_local(),
                    _ => None,
                },
                None => match &data.terminator().kind {
                    rustc_middle::mir::TerminatorKind::Call { destination, .. } => destination.as_local(),
                    _ => None,
                },
            });
            let Some(local) = local else { continue };
            // Front-loaded drawn intervals can point at a later cell. Use
            // borrowck at the initializer's occurrences, including every
            // other effect on that row, before forbidding a present borrow.
            let borrowed = out.events.iter().filter(|(r, _)| r == row).any(|(_, event)| {
                loans.seek_after_primary_effect(event.occurrence.at);
                loans.get().iter().any(|loan| bwf.borrow_set[loan].borrowed_place().local == local)
            });
            if !borrowed { out.unborrowed_initializers.insert((local, *row)); }
        }
        for (_, ev) in &out.events {
            if let Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } = &ev.fact {
                if let Some(to) = ev.occurrence.successor {
                    loans.seek_before_primary_effect(to);
                } else {
                    loans.seek_after_primary_effect(ev.occurrence.at);
                }
                let live: BTreeSet<_> = loans.get().iter().map(|id| id.index()).collect();
                if matches!(ev.fact, Fact::BorrowEnd { .. }) && live.contains(loan) { out.still_live_ends.insert((ev.occurrence, *loan)); }
                out.live_at_ends.insert(ev.occurrence, live);
            }
        }
        // Borrowck's loans in scope at every point of each row (G6.F1).
        let sm = tcx.sess.source_map();
        for (bb, data) in body.basic_blocks.iter_enumerated() {
            if !running.contains(&bb) { continue; }
            for statement_index in 0..=data.statements.len() {
                let at = Location { block: bb, statement_index };
                let row = sm.row_of(body.source_info(at).span.source_callsite()).0;
                let places = out.borrowed_rows.entry(row).or_default();
                loans.seek_before_primary_effect(at);
                places.extend(loans.get().iter().map(|l| PlaceId::new(tcx, bwf.borrow_set[l].borrowed_place())));
                loans.seek_after_primary_effect(at);
                places.extend(loans.get().iter().map(|l| PlaceId::new(tcx, bwf.borrow_set[l].borrowed_place())));
            }
            if let rustc_middle::mir::TerminatorKind::Call { destination, .. } = &data.terminator().kind {
                if destination.ty(body, tcx).ty.is_ref() { out.reference_results.insert(body.terminator_loc(bb)); }
            }
        }
        for (bb, data) in body.basic_blocks.iter_enumerated() {
            for i in 0..=data.statements.len() {
                let at = Location { block: bb, statement_index: i };
                // M0 may move a staged reference into this aggregate. The
                // aggregate is still a new value, never a copy of one input.
                if let Some(st) = data.statements.get(i) {
                    if let rustc_middle::mir::StatementKind::Assign(a) = &st.kind {
                        out.definitions.insert(at, PlaceId::new(tcx, a.0));
                        if matches!(a.1, rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Move(_) | rustc_middle::mir::Operand::Copy(_))) {
                            out.transfer_destinations.insert(at, PlaceId::new(tcx, a.0));
                        }
                        if matches!(a.1, rustc_middle::mir::Rvalue::Aggregate(..)) {
                            out.aggregates.insert((at, a.0.local));
                        }
                    }
                }
                let Some((p, _)) = crate::facts::draw_model::transfer_at(body, at) else { continue };
                let mut payload = None;
                for (base, step) in p.iter_projections() {
                    if let ProjectionElem::Field(_, _) = step {
                        let ty = base.ty(body, tcx);
                        payload = ty.variant_index.and_then(|v| ty.ty.ty_adt_def().map(|d| d.variant(v)))
                            .filter(|v| v.fields.len() == 1).map(|v| v.name.to_string());
                    } else if !matches!(step, ProjectionElem::Downcast(..)) { payload = None; }
                }
                out.transfers.insert(at, Transfer { place: PlaceId::new(tcx, p), compiler_place: format!("{p:?}"), payload });
            }
        }
        // The exact projection at a Copy/Move operand is retained above.
        // Assignment/call sources with several operands remain unknown.
        out
    }

    pub fn is_whole_column(&self, ctx: &Ctx<'_>, transfer: &Transfer) -> bool {
        ctx.body.model.sites.places[ctx.place.place_ix.0 as usize].typed.contains(&transfer.place)
    }

    /// `p` and the column's compiler place overlap: the same place, a part
    /// of it, or a whole it is part of (not a sibling).
    pub fn overlaps_column(&self, ctx: &Ctx<'_>, p: &PlaceId) -> bool {
        ctx.body.model.sites.places[ctx.place.place_ix.0 as usize].typed.iter().any(|c| c.contains(p) || p.contains(c))
    }

    fn holder_in_scope(&self, name: &str, row: usize) -> bool {
        // Join canonical column labels back to their compiler locals. An
        // ambiguous shadowed label cannot justify a new holder obligation.
        let locals: BTreeSet<_> = self.columns.iter().filter(|(_, column)| *column == name).map(|(place, _)| place.local).collect();
        if locals.len() > 1 { return false; }
        !locals.iter().any(|local| self.initializer_rows.get(local).is_some_and(|&(first, end)| first <= row && row < end))
    }

    pub fn events_at<'a>(&'a self, members: &'a [&ModelBoundary]) -> impl Iterator<Item = &'a Ev> {
        self.events.iter().map(|(_, e)| e).filter(|e| members.iter().any(|b|
            b.occurrences.iter().any(|o| o.id.occurrence == e.occurrence)
                || b.drops.iter().any(|d| d.occurrence == e.occurrence)))
    }
}
