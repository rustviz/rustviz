//! Adapter from owned model observations to the shared teaching sentences.
//! No replay event, history, row-layout, or source-text lookup belongs here.
use std::collections::BTreeSet;
use super::titles;
use crate::facts::draw_model::{BodyModel, ModelCell, Permission, PlaceModel};
use crate::facts::table::{Cell, Init};
use crate::svg_generator::data::{ResourceAccessPoint, State};
use crate::svg_generator::hover_messages::{self as hm, styled_name_html};

pub(super) struct StrokeInput<'a> {
    pub model: &'a BodyModel,
    pub place: &'a PlaceModel,
    pub rap: &'a ResourceAccessPoint,
    /// Column registration only: names, type properties, and compiler locals.
    pub columns: &'a [&'a ResourceAccessPoint],
    pub permission: &'a Permission,
    pub state: &'a State,
    pub leg: &'a str,
    pub row: usize,
    pub to_row: usize,
}

/// Use the last observation on this leg at the boundary. Carrying it across
/// rows with no MIR is the model's propagation rule. A synthesized permission
/// with no matching complete observation gets only the facts it does carry.
pub(super) fn line_title(input: &StrokeInput<'_>) -> String {
    let observation = input.place.observations.get(input.leg).and_then(|points|
        points.iter().rev().find(|(r, _)| *r <= input.row).and_then(|(_, p)| p.as_ref()))
        .filter(|p| *p == input.permission).and_then(|p| p.observation.as_deref())
        .or(input.permission.observation.as_deref());
    let Some(observation) = observation else { return permission_title(input.rap, input.permission) };
    // A permission can be synthesized at a join without its own cell. Never
    // use a carried cell if a later model rule changed its initialization.
    let cell_init = match observation.fact() { Ok(c) => c.init, Err(c) => c.init };
    let init = match cell_init { Init::Own => "own", Init::Partly => "partly", Init::Maybe => "maybe", Init::Moved => "moved", Init::Unassigned => "unassigned" };
    if init != input.permission.init { return permission_title(input.rap, input.permission); }
    // Permission intervals intentionally ignore carrier identities. If a
    // carrier or partial-move fact changes inside this stroke, the common
    // permission is all the entire stroke can claim without splitting it.
    let changes = input.place.observations.get(input.leg).into_iter().flatten()
        .filter(|(r, _)| input.row < *r && *r < input.to_row)
        .filter_map(|(_, p)| p.as_ref().and_then(|p| p.observation.as_deref()))
        .any(|cell| !observation.same_teaching(cell));
    if changes { return permission_title(input.rap, input.permission); }
    let ctx = Context { input, observation };
    titles::planned_segment(&titles::PlannedSegmentInput {
        rap: input.rap, state: input.state, cell: observation.fact(),
        reference: &|cell| ctx.reference(cell),
        owner: &|cell| ctx.owner(cell),
        full_title: &|| ctx.full_title(),
        fallback: &|| ctx.full_title(),
    }).map_or_else(|| permission_title(input.rap, input.permission), |(_, title)| title)
}

fn permission_title(rap: &ResourceAccessPoint, p: &Permission) -> String {
    let name = rap.name();
    if p.init == "maybe" { return hm::state_maybe(name, None); }
    if p.init == "unassigned" { return hm::state_uninitialized(name); }
    if p.init == "moved" { return hm::state_moved_out(name, rap.holds_value()); }
    if p.partial || p.init == "partly" { return hm::state_unnamed_part(name, false); }
    if p.mutable { return hm::state_resource_revoked(name); }
    if p.shared { return hm::state_partial_privilege(name, rap.holds_value()); }
    if rap.is_ref() {
        if rap.is_mutref() { hm::state_mut_ref_full_privilege(name, rap.points_to_copy()) }
        else { hm::state_static_ref_full_privilege(name, rap.points_to_copy()) }
    } else if rap.is_copy_owner() { hm::state_full_privilege_copyable(name) }
    else if rap.holds_value() { hm::state_full_privilege_value(name) }
    else { hm::state_full_privilege(name) }
}

struct Context<'a, 'b> { input: &'a StrokeInput<'b>, observation: &'a ModelCell }
impl Context<'_, '_> {
    fn holder(&self, name: &str, except: Option<u64>) -> Option<&ResourceAccessPoint> {
        // Multiple shadowed columns cannot be disambiguated by a display name.
        let mut matches = self.input.columns.iter().copied().filter(|r| r.name() == name && Some(*r.hash()) != except);
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }
    fn display_place(&self, name: &str) -> Option<String> {
        self.input.model.places.contains_key(name).then(|| name.to_owned())
    }
    fn source(&self, id: usize) -> Option<String> {
        let loan = self.input.model.loans.get(&id)?;
        loan.projected.as_ref().map(hm::projected_place_html).or_else(||
            self.display_place(&loan.lender).map(|p| styled_name_html(&p)))
    }
    fn sources(&self, ids: &BTreeSet<usize>) -> Vec<Option<String>> {
        ids.iter().map(|&id| self.source(id)).collect::<BTreeSet<_>>().into_iter().collect()
    }
    fn display_parts(&self, names: &[String]) -> Vec<Option<String>> {
        names.iter().map(|name| {
            self.input.model.loans.values().find(|l| l.lender == *name)
                .and_then(|l| l.projected.as_ref()).map(hm::projected_place_html)
                .or_else(|| self.display_place(name).map(|p| styled_name_html(&p)))
        }).collect::<BTreeSet<_>>().into_iter().collect()
    }
    fn full_title(&self) -> String {
        let rap = self.input.rap;
        if rap.is_closure() { return format!("{} owns a closure value", styled_name_html(rap.name())); }
        if rap.is_copy_owner() { hm::state_full_privilege_copyable(rap.name()) }
        else if rap.holds_borrow() { hm::state_holder_starts_empty(rap.name(), self.observation.needs_drop == Some(false)) }
        else if self.observation.needs_drop == Some(false) { hm::state_full_privilege_value(rap.name()) }
        else { hm::state_full_privilege(rap.name()) }
    }
    fn reference(&self, cell: &Cell) -> (State, String) {
        titles::reference_segment(&titles::ReferenceSegmentInput {
            rap: self.input.rap, layout: self.input.state, cell: Some(cell),
            loans: &|id| self.input.model.loans.get(&id),
            holders: &|name, except| self.holder(name, except),
            break_alternatives: &|_| None,
            collection_handoffs: &|l| self.observation.collection_handoffs.get(&l.loan).copied(),
        })
    }
    fn value(&self, cell: &Cell) -> String {
        titles::owner_value_title(&titles::OwnerValueInput {
            rap: self.input.rap, cell, loans: &|id| self.input.model.loans.get(&id),
            sources: &|ids| self.sources(ids),
            holds_value: self.observation.needs_drop.map_or_else(|| self.input.rap.holds_value(), |d| !d),
            unreached_value: false, closure_result_holder: false,
            // Origins prove borrow-checker constraints, not which runtime
            // references a carrier contains (a call can return None).
            uncertain_projected_store: !cell.borrowed_from.is_empty(),
            constraint_loans: &BTreeSet::new(), enum_reference_holder: None,
            fallback: &|| self.full_title(),
        })
    }
    fn parts(&self, cell: &Cell) -> Option<String> {
        titles::partly_moved_cell_title(&titles::PartsInput {
            rap: self.input.rap, cell, related: &|n| self.observation.related.get(n),
            array_len: self.observation.array_len, fields: &self.observation.fields,
            fields_complete: self.observation.fields_complete,
            drops_rest_at_exit: self.observation.drops_rest_at_exit,
        })
    }
    fn drop_holder<'a>(&self, cell: &'a Cell) -> Option<&'a crate::facts::schema::DropLoanHolder> {
        let [loan] = cell.lent.as_slice() else { return None };
        (loan.kind == "shared" && self.input.model.loans.get(&loan.loan)?.whole.contains(self.input.rap.name()))
            .then_some(loan.drop_holder.as_ref()).flatten()
    }
    fn loan(&self, cell: &Cell, frozen: bool) -> (State, String, bool, bool) {
        titles::owner_loan_title(&titles::OwnerLoanInput {
            rap: self.input.rap, cell, layout: self.input.state, frozen, arm: !self.input.leg.is_empty(),
            loans: &|id| self.input.model.loans.get(&id), holders: &|n| self.holder(n, None),
            display_place: &|n| self.display_place(n), display_parts: &|ns| self.display_parts(ns),
            sources: &|ids| self.sources(ids),
            kept_through_drop: &|id, h| self.input.model.drop_holders.get(&id).is_some_and(|hs| hs.contains(h)),
            drop_holder: self.drop_holder(cell),
            iterator_restricts: &|l| self.observation.iterator_restrictions.contains(&l.loan),
            or_alternative: false, legacy: &|| self.full_title(), loop_iterator: &|_| None,
            indexed_copy_holder: &|_, _| false,
        })
    }
    fn part_loan(&self, cell: &Cell) -> Option<(State, Option<String>)> {
        titles::part_loan_state(&titles::PartLoanInput {
            rap: self.input.rap, cell, state: self.input.state, related: &|n| self.observation.related.get(n),
            loans: &|id| self.input.model.loans.get(&id), display_place: &|n| self.display_place(n),
            part_name: &|n| self.display_place(n).unwrap_or_else(|| format!("a part of {}", self.input.rap.name())),
            sources: &|ids| self.sources(ids), parts: &|| self.parts(cell), value: &|| self.value(cell),
        })
    }
    fn owner(&self, cell: &Cell) -> Option<(State, String)> {
        titles::owner_segment_of(&titles::OwnerSegmentInput {
            rap: self.input.rap, cell, layout: self.input.state, imaginary: false, arm: !self.input.leg.is_empty(),
            stacked: false, trunk_ends_at_fields: false, full_title: &|| self.full_title(),
            value: &|| self.value(cell), parts: &|| self.parts(cell), part_loan: &|| self.part_loan(cell),
            loan: &|frozen| self.loan(cell, frozen), drop_holder: self.drop_holder(cell),
        })
    }
}
