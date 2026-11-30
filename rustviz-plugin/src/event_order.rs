//! Associate the visitor's drawing events with the effects in the borrowck
//! body. Compare events on one row and on compatible execution paths.
//! A source span identifies the emitting expression; its byte position is
//! never an evaluation order.
mod repoints;
pub(crate) use repoints::DrawnReferenceEffects;

use crate::expr_visitor::ExprVisitor;
use crate::facts::schema::{BodyFacts, DropRoute, Ev, Fact, LoanInfo, SegmentPoint, Row, TransientPlace};
use crate::svg_generator::data::{ExternalEvent as E, InitBy, ResourceAccessPoint, ResourceTy};
use rustc_middle::mir::{Body, Local, Location, Place, Rvalue, StatementKind, TerminatorKind};
use rustc_span::Span;
use std::collections::{BTreeMap, BTreeSet, HashMap};

// (basic-block RPO index, statement index, effect phase), as in Ev::order.
// Releasing the value in a slot precedes the write at the same location.
type Point = (usize, usize, i8, usize);
const BEFORE_STORE: i8 = -1;

fn normal_facts(row: &Row) -> impl Iterator<Item = &Ev> + Clone {
    row.facts.iter().filter(|e| e.drop_route != DropRoute::Unwind)
}

fn field_store_search_across_rows(row: &Row, straight_line: bool) -> bool {
    straight_line && normal_facts(row).next().is_none()
}

fn fact_point(f: &Ev) -> Point {
    (f.order.0, f.order.1, f.order.2 as i8, 0)
}

/// A switch dominates both arms. Its release on a particular edge can
/// be replayed before a use only if that edge dominates the use.
pub(crate) fn edge_dominates_use(blocks: &rustc_middle::mir::BasicBlocks<'_>, from: Location, to: Location, use_at: Location) -> bool {
    let dom = blocks.dominators();
    if !to.dominates(use_at, dom) { return false; }
    if from.statement_index < blocks[from.block].statements.len() { return true; }
    // Back edges from blocks dominated by the target cannot enter it first.
    to.block != from.block && blocks.predecessors()[to.block].iter()
        .all(|&p| p == from.block || dom.dominates(to.block, p))
}

fn end(e: &E) -> bool {
    matches!(e, E::StaticDie { .. } | E::MutableDie { .. } | E::RefDie { .. })
}

struct Order<'a, 'tcx> {
    body: &'a Body<'tcx>,
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    facts: &'a BodyFacts,
    activations: BTreeMap<usize, Point>,
    spans: &'a HashMap<usize, Span>,
    field_overwrite_ends: &'a BTreeSet<usize>,
    ends: &'a BTreeMap<usize, Vec<usize>>,
    issues: &'a BTreeMap<usize, usize>,
    reference_facts: &'a crate::facts::repoints::ReferenceEffects<'a, 'tcx>,
    references: &'a DrawnReferenceEffects<'a, 'tcx>,
    closure_arrivals: &'a BTreeMap<usize, Location>,
    transfers: &'a BTreeMap<usize, crate::facts::value_flow::Site>,
    shared_call_sites: &'a BTreeMap<usize, Location>,
    call_field_arrivals: &'a BTreeMap<usize, usize>,
    let_else_branches: &'a BTreeSet<usize>,
    arm_bindings: &'a BTreeMap<usize, Vec<(usize, rustc_middle::mir::Local)>>,
    raps: &'a crate::expr_visitor::BodyRaps,
}

#[derive(Debug)]
pub(crate) struct MemberBorrow {
    parent: ResourceAccessPoint,
    pub(crate) fields: Vec<ResourceAccessPoint>,
    pub(crate) mutable: bool,
    pub(crate) depth: usize,
    pub(crate) projected: bool,
}

fn place(r: &ResourceTy) -> Option<String> {
    match r {
        ResourceTy::Value(v) if v.is_fn() => Some(format!("{}()", v.name())),
        ResourceTy::Value(_) | ResourceTy::Deref(_) | ResourceTy::DerefField(..) | ResourceTy::Index(..) => {
            Some(r.name())
        }
        _ => None,
    }
}

fn names_lender(r: &ResourceTy, l: &LoanInfo) -> bool {
    let place = place(r);
    place.as_deref() == Some(&l.lender)
        || l.through.as_deref().is_some_and(|t| place.as_deref() == Some(t))
        || matches!(r, ResourceTy::Caller) && l.source == "caller"
}

impl<'tcx> Order<'_, 'tcx> {
    fn loan(&self, id: usize) -> Option<&LoanInfo> {
        self.facts.loans.iter().find(|l| l.loan == id)
    }

    fn describe_holder_end<'e>(&self, event: &E, row_events: impl Iterator<Item = &'e E>, layout: &mut RowLayout) {
        use crate::svg_generator::hover_messages::styled_name_html;
        let id = event.get_id();
        let (from, _) = endpoints(event);
        let Some(holder) = from.extract_rap() else { return };
        let name = styled_name_html(holder.name());
        let ends = self.references.ends.get(&id).map(Vec::as_slice).unwrap_or_default();
        let hold_end = matches!(event, E::RefDie { .. });
        let kind = |id| self.loan(id).map(|loan| loan.kind);
        if hold_end {
            if let Some(first) = ends.first().and_then(|end| kind(end.loan))
                .filter(|&first| ends.iter().all(|end| kind(end.loan) == Some(first)))
            {
                layout.holder_end_mutability.insert(id, first == "mut");
                if !ends.iter().all(|end| !end.release) && first == "unique" {
                    layout.holder_handoff_titles.entry(id).or_insert_with(||
                        format!("{name}'s unique immutable borrow ends."));
                }
            }
        }

        // Call signatures can tie one returned reference to several input
        // loans. The reference can be used (or stored) through a fresh
        // reborrow, while borrow checking still tracks those candidates.
        let ids = self.ends.get(&id).map(Vec::as_slice).unwrap_or_default();
        if let (false, [loan]) = (hold_end, ids) {
            if let (Some(local), Some(lender), Some(info)) = (holder.ref_local(), endpoints(event).1.extract_rap(), self.loan(*loan)) {
                if info.lender_local == lender.owner_local() && info.lender == *lender.name()
                    && self.references.named_release(id, *loan, holder, self.reference_facts)
                    && self.reference_facts.ends(*loan).any(|end| end.release
                        && self.reference_facts.stores.get(&crate::facts::Occurrence {
                            successor: None, ..end.fact.occurrence
                        }).is_some_and(|store| store.destination.as_local() == Some(local)
                            && store.installed == [*loan]
                            && store.incoming.is_some_and(|old| old.iter().any(|&old| old != *loan
                                && self.old_reference_ends_on_bypass(old, local, store.fact.location)))))
                {
                    layout.holder_handoff_titles.entry(id).or_insert_with(|| {
                        crate::svg_generator::hover_messages::event_dot_borrow_of_ends(
                            holder.name(), lender.name(), matches!(event, E::MutableDie { .. }))
                    });
                }
            }
        }
        for (&at, origins) in self.facts.returned_reference_loans.iter().filter(|(_, loans)| loans.len() > 1) {
            let mut places = origins.iter().filter_map(|&id| self.borrowed_place(self.loan(id)?));
            if !places.next().is_some_and(|first| places.any(|place| place != first)) { continue; }
            let TerminatorKind::Call { destination, .. } = self.body[at.block].terminator().kind else { continue };
            let ending_local = destination.as_local().filter(|&local| holder.ref_local() == Some(local));
            if !holder.is_mutref() && ending_local.is_some_and(|local| {
                let mut boundaries = ids.iter().filter(|id| origins.contains(id)).flat_map(|&id| self.reference_facts.ends(id))
                    .filter(|end| end.fact.end_places.iter().any(|p| p.local == local.index() && p.projection.is_empty()))
                    .filter(|end| ends.is_empty() || ends.iter().any(|known| known.fact.occurrence == end.fact.occurrence))
                    .peekable();
                boundaries.peek().is_some() && boundaries.all(|end| {
                    let at = end.fact.occurrence.at;
                    !end.release && self.body[at.block].statements.get(at.statement_index).is_some_and(|stmt|
                        matches!(&stmt.kind, StatementKind::Assign(assign) if matches!(assign.1,
                            Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Shared, place)
                                if place.local == local && place.projection.first() == Some(&rustc_middle::mir::ProjectionElem::Deref))))
                })
            })
            {
                layout.holder_handoff_titles.entry(id).or_insert_with(|| format!(
                    "{name}'s shared reference stops being used here. Through the reborrow, the borrow checker still restricts access to the possible lenders."));
                return;
            }
            if matches!(event, E::StaticDie { still_borrowed_by, .. } | E::MutableDie { still_borrowed_by, .. }
                    if still_borrowed_by.is_empty())
                && ids.iter().any(|&loan| self.loan(loan).is_some_and(|loan|
                loan.kind == "shared" && origins.iter().filter(|id| loan.made_through.contains(id)).take(2).count() == 2))
            {
                let subject = if holder.is_ref() { format!("{name}'s shared reborrow") }
                    else { format!("The shared reborrow stored in {name}") };
                layout.holder_handoff_titles.entry(id).or_insert_with(|| format!(
                    "{subject} ends. The borrow checker releases the restrictions tied to its possible referents."));
                return;
            }
        }

        if !hold_end || ends.is_empty() || ends.iter().any(|end| end.release)
            || holder.ref_local().is_some_and(|local| self.copied_at_repoint(id, local))
        {
            if !hold_end {
                self.describe_replaced_field_release(event, row_events, layout, ids);
            }
            return;
        }
        let title = if ends.iter().all(|end| kind(end.loan) == Some("unique")) {
            format!("{name} stops carrying its unique immutable borrow here. The borrow continues through another holder.")
        } else if !holder.is_ref() || holder.is_mutref() {
            return;
        } else if ends.iter().all(|end| kind(end.loan) == Some("mut")) {
            format!("{name}'s shared reference stops being used here. The original mutable borrow continues through another reference.")
        } else if ends.iter().all(|end| {
            kind(end.loan) == Some("shared") && end.fact.continuing_places.iter().any(|place|
                place.projection.is_empty() && self.reference_facts.stores.values().any(|store|
                    store.destination.as_local().is_some_and(|local| local.index() == place.local)
                    && store.installed.contains(&end.loan)
                    && store.incoming.is_some_and(|ids| ids.iter().any(|id| kind(*id) == Some("mut")))
                    && crate::facts::repoints::precedes(self.body, store.fact, end.fact)))
        }) {
            format!("{name}'s shared reference stops being used here. The borrow continues through another reference.")
        } else { return };
        layout.holder_handoff_titles.entry(id).or_insert(title);
    }

    /// The unused store replaces a generation whose last call is on a
    /// sibling path. Its end used to share the store's drawing row.
    fn old_reference_ends_on_bypass(&self, loan: usize, local: rustc_middle::mir::Local, store: Location) -> bool {
        let ends = || self.reference_facts.ends(loan).filter(move |end| end.release
            && end.fact.drop_route == DropRoute::Normal
            && matches!(end.fact.end_places.as_slice(), [slot] if slot.local == local.index() && slot.projection.is_empty()));
        ends().any(|end| {
            let edge = end.fact.occurrence;
            self.facts.entered(edge.at, edge.successor).is_some()
                && edge.successor.is_some_and(|next| edge_dominates_use(&self.body.basic_blocks, edge.at, next, store))
                && crate::facts::real_successor_blocks(self.body, edge.at.block).into_iter().any(|other| {
                    let other = other.start_location();
                    Some(other) != edge.successor && ends().any(|end| {
                        let release = end.fact.occurrence;
                        release.at == self.body.terminator_loc(release.at.block)
                            && matches!(self.body[release.at.block].terminator().kind, TerminatorKind::Call { target: Some(next), .. }
                                if release.successor == Some(next.start_location()))
                            && edge_dominates_use(&self.body.basic_blocks, edge.at, other, release.at)
                    })
                })
        })
    }

    /// When a historical loan ends on the same edge, the field's own
    /// release still describes the reaching reference in that field.
    fn describe_replaced_field_release<'e>(&self, event: &E, mut row_events: impl Iterator<Item = &'e E>, layout: &mut RowLayout, loans: &[usize]) {
        use crate::svg_generator::hover_messages::{loan_kind_word, styled_name_html};
        let (ResourceTy::Value(field), ResourceTy::Value(owner)) = endpoints(event) else { return };
        let [id] = loans else { return };
        if !field.is_member() || !field.is_ref() { return; }
        let Some(loan) = self.loan(*id) else { return };
        let Some(lender) = owner.owner_local() else { return };
        if self.borrowed_place(loan).and_then(|place| place.as_local()) != Some(lender) { return; }
        let mut releases = self.reference_facts.ends(*id).filter(|end| end.release);
        let Some(end) = releases.next().filter(|_| releases.next().is_none()) else { return };
        let [place] = end.fact.end_places.as_slice() else { return };
        if field.scope_local().is_none_or(|local| local.index() != place.local) || place.projection.is_empty()
            || !self.facts.direct_releases.contains_key(&end.key())
        {
            return;
        }
        let another_release = row_events.any(|other| {
            matches!(other, E::StaticDie { from: ResourceTy::Index(older, ..), .. }
                | E::MutableDie { from: ResourceTy::Index(older, ..), .. } if older == field)
                && self.references.ends.get(&other.get_id()).is_some_and(|ends| ends.iter()
                    .any(|old| old.fact.occurrence == end.fact.occurrence && old.loan != *id))
        });
        if let Some(kind) = loan_kind_word(loan).filter(|_| another_release) {
            let field = styled_name_html(field.name());
            let owner = styled_name_html(owner.name());
            layout.holder_handoff_titles.entry(event.get_id()).or_insert_with(|| format!(
                "{field}'s {kind} borrow of {owner} ends. This borrow no longer restricts access to {owner}."));
        }
    }

    fn borrowed_place(&self, loan: &LoanInfo) -> Option<Place<'tcx>> {
        let at = loan.issue?;
        let statement = self.body[at.block].statements.get(at.statement_index)?;
        let StatementKind::Assign(assignment) = &statement.kind else { return None };
        let Rvalue::Ref(_, _, place) = assignment.1 else { return None };
        Some(place)
    }

    /// A call can borrow a whole place and release it on its normal return.
    fn transient_member_borrow(&self, event: &E) -> Option<MemberBorrow> {
        use crate::facts::call_wording::operand_borrow;

        let (parent, kind) = match event {
            E::PassByStaticReference { from: ResourceTy::Value(parent @ ResourceAccessPoint::Struct(_)), stored_in, result_keeps_borrow: false, .. }
                if stored_in.0.is_none() => (parent, "shared"),
            E::PassByMutableReference { from: ResourceTy::Value(parent @ ResourceAccessPoint::Struct(_)), stored_in, result_keeps_borrow: false, .. }
                if stored_in.0.is_none() => (parent, "mut"),
            _ => return None,
        };
        let local = parent.owner_local()?;
        let span = self.spans.get(&event.get_id())?.with_parent(None);
        let overlaps_expression = |other: Span| span.contains(other) || other.contains(span);
        let mut loans = self.facts.loans.iter().filter(|loan| loan.lender_local == Some(local)
            && loan.kind == kind && loan.lender == *parent.name()).filter(|loan| {
            let Some(issue) = loan.issue else { return false };
            let issued = self.body.source_info(issue).span.with_parent(None);
            let macro_site = loan.in_macro.as_ref().map(|_| issued.source_callsite().with_parent(None));
            let mut ends = self.reference_facts.ends(loan.loan).filter(|end| end.release && end.fact.drop_route == DropRoute::Normal);
            let matches = |end: crate::facts::repoints::Boundary<'_>| {
                let at = end.fact.occurrence.at;
                let ended = self.body.source_info(at).span.with_parent(None);
                if let Some(site) = macro_site {
                    // Formatting can hold the loan across several calls in one expansion.
                    let expansion = ended.source_callsite().with_parent(None);
                    let drawing = span.source_callsite().with_parent(None);
                    if site == expansion && site == drawing
                        || overlaps_expression(site) && expansion.contains(site) && expansion.contains(drawing) {
                        return true;
                    }
                }
                if at != self.body.terminator_loc(at.block) { return false; }
                let TerminatorKind::Call { args, target: Some(target), .. } = &self.body[at.block].terminator().kind else { return false };
                end.fact.occurrence.successor == Some(target.start_location()) && overlaps_expression(ended)
                    && (overlaps_expression(issued) || args.iter().any(|arg| arg.node.place().is_some_and(|arg| {
                        operand_borrow(self.body, at, arg).is_some_and(|(origin, _)| origin == issue)
                    })))
            };
            ends.next().is_some_and(matches) && ends.all(matches)
        });
        let loan = loans.next().filter(|_| loans.next().is_none())?;
        self.member_borrow(parent, loan, self.borrowed_place(loan)?)
    }

    /// Recover the part a named reference could actually reach, even when
    /// its creation initially put the whole aggregate under a loan.
    fn named_member_release(&self, event: &E) -> Option<MemberBorrow> {
        use crate::facts::call_relationships::{Projection, member_referent, project};
        use crate::facts::schema::EndProjection;

        let (from, to) = match event {
            E::StaticDie { from, to, .. } | E::MutableDie { from, to, .. } => (from, to),
            _ => return None,
        };
        let ResourceTy::Value(parent @ ResourceAccessPoint::Struct(_)) = to else { return None };
        let holder = from.extract_rap()?;
        let local = parent.owner_local()?;
        let id = event.get_id();
        let same_holder = |slot: &crate::facts::EndPlace| self.raps
            .place(rustc_middle::mir::Local::from_usize(slot.local), &slot.name)
            .is_some_and(|rd| rd.rap.hash() == holder.hash());
        let named = |end: &crate::facts::repoints::Boundary<'_>| {
            end.release && end.fact.drop_route != DropRoute::Unwind && self.loan(end.loan).is_some_and(|loan|
                loan.lender_local == Some(local) && loan.lender == *parent.name())
                && end.fact.end_places.iter().any(same_holder)
        };
        let candidates: Vec<_> = if let Some(ends) = self.references.ends.get(&id) {
            ends.iter().filter(|end| named(end)).copied().collect()
        } else {
            self.ends.get(&id)?.iter().flat_map(|&id| self.reference_facts.ends(id)).filter(named).collect()
        };
        let [end] = candidates.as_slice() else { return None };
        let loan = self.loan(end.loan)?;
        if loan.line != end.row || loan.member_fields.is_empty() { return None; }
        let borrowed = self.borrowed_place(loan)?;
        let mut slots = end.fact.end_places.iter().filter(|slot| same_holder(slot));
        let slot = slots.next().filter(|_| slots.next().is_none())?;
        let steps: Option<Vec<_>> = slot.projection.iter().map(|step| match step {
            EndProjection::Deref => Some(Projection::Deref),
            EndProjection::Field(field) => Some(Projection::Field(*field)),
            EndProjection::Downcast(variant) => Some(Projection::Variant(*variant)),
            _ => None,
        }).collect();
        let slot = project(self.tcx, self.body, Place::from(rustc_middle::mir::Local::from_usize(slot.local)), &steps?)?;
        let fact = end.fact.occurrence;
        let at = if fact.at.statement_index < self.body[fact.at.block].statements.len() {
            fact.at.successor_within_block()
        } else {
            fact.successor?
        };
        let selected = member_referent(self.tcx, self.body, at, slot, borrowed)?;
        self.member_borrow(parent, loan, selected)
    }

    fn member_borrow(&self, parent: &ResourceAccessPoint, loan: &LoanInfo, selected: Place<'tcx>) -> Option<MemberBorrow> {
        let local = selected.local;
        let projected = selected.projection.len() > self.borrowed_place(loan)?.projection.len();
        let selected = TransientPlace::new(self.tcx, selected);
        let state = self.facts.segment_points.get(&SegmentPoint::Before(loan.issue?))?;
        let fields = loan.member_fields.iter().filter_map(|field| {
            if projected && field.projection != selected.projection { return None; }
            let name = &field.name;
            let initialized = state.locals.get(name) == Some(&Some(local)) && state.state.get(name) == Some(&"own")
                || state.initialized_private_members.contains(&(local, name.clone()));
            let member = &self.raps.place(local, name)?.rap;
            (initialized && member.is_member() && parent.hash() != member.hash()).then(|| member.clone())
        }).collect::<Vec<_>>();
        (!fields.is_empty()).then_some(MemberBorrow {
            parent: parent.clone(), fields, mutable: loan.kind == "mut", depth: selected.projection.len(), projected,
        })
    }

    fn matches(&self, ev: &E, f: &Ev) -> bool {
        let owner = match (ev, &f.fact) {
            (E::GoOutOfScope { ro, .. } | E::OwnerDropAtReassign { ro, .. }, _) => Some(ro),
            (E::Bind { to, .. } | E::Copy { to, .. } | E::Move { to, .. }, Fact::Init { .. }) => to.extract_rap(),
            (E::Move { from, .. }, Fact::Move { .. }) => from.extract_rap(),
            _ => None,
        };
        if owner.and_then(ResourceAccessPoint::owner_local).zip(f.place_local).is_some_and(|(a, b)| a != b) { return false; }
        match (ev, &f.fact) {
            (
                E::StaticDie { from, to, .. } | E::MutableDie { from, to, .. } | E::RefDie { from, to, .. },
                Fact::BorrowEnd { loan, holder, .. } | Fact::HoldEnd { loan, holder, .. },
            ) => {
                if let Some(ids) = self.ends.get(&ev.get_id()) {
                    ids.contains(loan) && (place(from).as_deref() == Some(holder) || ids.len() == 1)
                } else {
                    self.loan(*loan).is_some_and(|l| {
                        names_lender(to, l)
                            && place(from).is_some_and(|p| {
                                p == *holder || l.direct_holders.contains(&p) || l.via_call.contains(&p)
                            })
                    })
                }
            }
            (
                E::PassByStaticReference { from, to, .. } | E::PassByMutableReference { from, to, .. },
                Fact::Borrow { loan, holder, .. },
            ) => place(to).as_deref() == Some(holder) && self.loan(*loan).is_some_and(|l| names_lender(from, l)),
            (
                E::StaticBorrow { from, to, .. } | E::MutableBorrow { from, to, .. },
                Fact::Borrow { loan, holder, .. },
            ) => self.loan(*loan).is_some_and(|l| {
                names_lender(from, l) && place(to).is_some_and(|p| p == *holder || l.via_call.contains(&p))
            }),
            (E::Move { from, to, .. }, Fact::Move { path, to: dest, .. })
            | (E::Copy { from, to, .. }, Fact::Copy { path, to: dest, .. }) => {
                place(from).as_deref() == Some(path)
                    && (place(to).as_deref() == Some(dest)
                        || matches!(to, ResourceTy::Anonymous) && matches!(dest.as_str(), "<operand>" | "<temp>"))
            }
            (E::Bind { to, .. }, Fact::Init { path, .. }) => place(to).as_deref() == Some(path),
            (E::Move { from, to, .. } | E::Copy { from, to, .. }, Fact::Init { path, .. }) => {
                from.extract_rap().is_none_or(|r| r.is_fn()) && place(to).as_deref() == Some(path)
            }
            (E::GoOutOfScope { ro, .. }, Fact::ScopeEnd { path, .. } | Fact::Drop { path, at_reassign: false, .. })
            | (E::OwnerDropAtReassign { ro, .. }, Fact::Drop { path, at_reassign: true, .. }) => {
                self.storage_of(ro.name()) == path
            }
            _ => false,
        }
    }

    fn point(&self, ev: &E, row: &Row, straight_line: bool) -> Option<Point> {
        if let Some(site) = self.transfers.get(&ev.get_id()).filter(|s| s.row == row.line) {
            let rank = self.body.basic_blocks.reverse_postorder().iter().position(|b| *b == site.at.block)?;
            return Some(site.order(rank));
        }
        if let Some(at) = self.closure_arrivals.get(&ev.get_id()) {
            let rank = self.body.basic_blocks.reverse_postorder().iter().position(|b| *b == at.block)?;
            return Some((rank, at.statement_index, 1, 0));
        }
        if let Some(id) = self.issues.get(&ev.get_id()) {
            return row.facts.iter().find(|f| matches!(f.fact, Fact::Borrow { loan, .. } if loan == *id)).map(fact_point);
        }
        let source = self.spans.get(&ev.get_id());
        let blocks = self.body.basic_blocks.reverse_postorder();
        if let E::Branch { branches, .. } = ev {
            let owner = branches.first()?.source?.branch;
            let tests = self.facts.tests_of(owner);
            let switch = *tests.first().filter(|_| tests.len() == 1)?;
            let rank = blocks.iter().position(|&bb| bb == switch.block)?;
            return Some((rank, switch.statement_index, 0, 0));
        }
        let is_end = end(ev);
        // A whole-value store also replaces each field. The displayed
        // borrow/copy into a field takes effect at the destination, after
        // its RHS has run. The old field stops holding its previous value
        // at that store, even if another copy keeps the loan alive.
        let replacing = self.field_overwrite_ends.contains(&ev.get_id());
        let field = match ev {
            E::StaticBorrow { to, .. } | E::MutableBorrow { to, .. } | E::Move { to, .. } | E::Copy { to, .. } => {
                to.extract_rap()
            }
            _ if replacing => endpoints(ev).0.extract_rap(),
            _ => None,
        };
        if let Some(field) = field.filter(|r| r.is_member() && (r.is_ref() || r.holds_borrow())) {
            let root = self.storage_of(field.name());
            let search_across_rows = field_store_search_across_rows(row, straight_line);
            let mut stores = self
                .facts
                .rows
                .iter()
                .filter(|r| r.line == row.line || search_across_rows)
                .flat_map(normal_facts)
                .filter(|e| {
                    let Fact::Init { path, reassign: true, .. } = &e.fact else {
                        return false;
                    };
                    if path != root {
                        return false;
                    }
                    let loc = e.occurrence.at;
                    let hir = rustc_utils::BodyExt::location_to_hir_id(self.body, loc);
                    let rustc_hir::Node::Expr(expr) = self.tcx.hir_node(hir) else {
                        return false;
                    };
                    source.is_some_and(|s| expr.span.contains(*s) || s.contains(expr.span))
                });
            if let Some(store) = stores.next().filter(|_| stores.next().is_none()) {
                if !replacing {
                    return Some(fact_point(store));
                }
                // A user destructor may still read this field. The normal
                // successor installs the new value only after it returns.
                let drops = normal_facts(row).filter(|e| {
                    matches!(&e.fact,
                    Fact::Drop {path,at_reassign:true,..} if path==root)
                        && self.earlier(fact_point(e), fact_point(store))
                });
                if let Some(drop) = drops.clone().next().filter(|_| drops.count() == 1) {
                    let mut ends = self
                        .facts
                        .rows
                        .iter()
                        .flat_map(normal_facts)
                        .filter(|f| self.matches(ev, f) && matches!(f.fact, Fact::BorrowEnd { .. }));
                    if let Some(first) = ends
                        .next()
                        .filter(|f| self.earlier(fact_point(f), fact_point(drop)) && ends.all(|g| g.order == f.order))
                    {
                        return Some(fact_point(first));
                    }
                }
                return Some((store.order.0, store.order.1, BEFORE_STORE, 0));
            }
        }
        if matches!(ev, E::StaticBorrow { .. } | E::MutableBorrow { .. }) {
            if let Some((store, _)) = self.field_generation(ev, row) {
                return Some(fact_point(store.fact));
            }
        }
        let mut candidates: Vec<_> = normal_facts(row).filter(|e| self.matches(ev, e)).collect();
        if candidates.is_empty() && (is_end || matches!(ev, E::GoOutOfScope { .. })) {
            // Cleanup for a terminal call is displayed at that call. Its
            // drop and release still take place at their actual MIR points.
            let mut cleanup = row.facts.iter().filter(|f| {
                f.drop_route == DropRoute::Unwind && self.matches(ev, f)
                    && matches!(self.body[f.display_location.block].terminator().kind, TerminatorKind::Call { target: None, .. })
            });
            if let Some(first) = cleanup.next() {
                if cleanup.all(|f| f.display_location == first.display_location && f.order == first.order) {
                    return Some(fact_point(first));
                }
            }
        }
        // Closure captures passed to calls have a presentation-only
        // function column. Resolve the actual MIR capture by its expression
        // and its place when that identifies a single borrow.
        if candidates.is_empty() {
            if let E::PassByStaticReference { from, to, .. } | E::PassByMutableReference { from, to, .. } = ev {
                candidates.extend(normal_facts(row).filter(|f| {
                    let Fact::Borrow { loan, .. } = &f.fact else {
                        return false;
                    };
                    let Some(info) = self.loan(*loan) else { return false };
                    let loc = f.occurrence.at;
                    let site = self.body.source_info(loc).span;
                    if source.is_some_and(|span| span.contains(site)) && names_lender(from, info) {
                        return true;
                    }
                    // A macro can borrow through several dereferences of a
                    // named receiver. Look up its operand local in MIR.
                    if info.in_macro.as_ref() != to.extract_rap().map(|r| r.name()) || info.in_macro.is_none() {
                        return false;
                    }
                    let Some(statement) = self.body.basic_blocks[loc.block].statements.get(loc.statement_index) else {
                        return false;
                    };
                    let rustc_middle::mir::StatementKind::Assign(assign) = &statement.kind else {
                        return false;
                    };
                    let rustc_middle::mir::Rvalue::Ref(_, _, borrowed) = assign.1 else {
                        return false;
                    };
                    self.facts.vars.iter().any(|v| {
                        v.local == borrowed.local.as_usize() && Some(v.name.as_str()) == place(from).as_deref()
                    })
                }));
            }
        }
        if is_end {
            if self.field_generation(ev, row).is_some() {
                return self.holder_end_point(ev.get_id()).map(|(p, _)| p);
            }
            let (holder, lender) = endpoints(ev);
            // A write through a reference can leave the presentation
            // holder inside the place that the MIR end names. The same
            // MIR edge must also return the reference to that place.
            if let Some(holder) = place(holder) {
                // A slot can stop holding its old value at a store while
                // a copy keeps the old loan live. Repoint identifies both
                // generations even when there is no BorrowEnd here.
                let mut stores = normal_facts(row).filter(|f| {
                    matches!(&f.fact, Fact::Repoint {
                    holder: path, old, new, .. } if *path == holder && old.iter().any(|id|
                        !new.contains(id) && self.ends.get(&ev.get_id()).is_none_or(|ids| ids.contains(id)) && self.loan(*id).is_some_and(|l| names_lender(lender,l))))
                });
                if let Some(store) = stores.next().filter(|_| stores.next().is_none()) {
                    return Some((store.order.0, store.order.1, BEFORE_STORE, 0));
                }
                let via_holder = |f: &Ev| {
                    let Fact::BorrowEnd { loan, holder: via, .. } = &f.fact else {
                        return false;
                    };
                    self.loan(*loan).is_some_and(|l| names_lender(lender, l))
                        && normal_facts(row).any(|other| {
                            other.order == f.order
                                && matches!(&other.fact, Fact::BorrowEnd {
                            lender: root, holder: returned, .. } if root == &holder && returned == via)
                        })
                };
                if candidates.is_empty() {
                    candidates.extend(normal_facts(row).filter(|f| via_holder(f)));
                }
            }
            let gives_back = matches!(ev, E::StaticDie { still_borrowed_by, .. } | E::MutableDie { still_borrowed_by, .. }
                if still_borrowed_by.is_empty());
            let preferred: Vec<_> =
                candidates.iter().copied().filter(|e| matches!(e.fact, Fact::BorrowEnd { .. }) == gives_back).collect();
            if !preferred.is_empty() {
                candidates = preferred;
            }
        }
        if let E::StaticBorrow { to, .. } | E::MutableBorrow { to, .. } = ev {
            // A borrow carried back through a call reaches its destination
            // on return. Borrowing the argument precedes the call.
            if let Some(p) = place(to) {
                let returned: Vec<_> = candidates
                    .iter()
                    .filter_map(|e| match &e.fact {
                        Fact::Borrow { loan, holder, .. }
                            if holder == &p || self.loan(*loan)?.via_call.contains(&p) =>
                        {
                            Some(*loan)
                        }
                        _ => None,
                    })
                    .collect();
                if !returned.is_empty() {
                    let repoints: Vec<_> = normal_facts(row)
                        .filter(|e| {
                            matches!(&e.fact,
                        Fact::Repoint { holder, new, .. } if holder == &p && returned.iter().any(|l| new.contains(l)))
                        })
                        .collect();
                    if !repoints.is_empty() {
                        candidates = repoints;
                    }
                }
            }
        }
        if candidates.is_empty() && is_end {
            // Some earlier ends are drawn at a later overwrite. Use the
            // original edge only if it is unambiguous and precedes a
            // store to the same slot along this path.
            if let Some(holder) = place(endpoints(ev).0) {
                let stores: Vec<_> = normal_facts(row)
                    .filter(|e| match &e.fact {
                        Fact::Init { path, reassign: true, .. } | Fact::Repoint { holder: path, .. } => {
                            *path == holder || path == self.storage_of(&holder)
                        }
                        _ => false,
                    })
                    .collect();
                if !stores.is_empty() {
                    let mut ends = self.facts.rows.iter().flat_map(normal_facts).filter(|f| self.matches(ev, f));
                    if let Some(first) = ends.next().filter(|e| ends.all(|f| f.order == e.order)) {
                        if stores.iter().any(|store| self.earlier(fact_point(first), fact_point(store))) {
                            candidates.push(first);
                        }
                    }
                }
            }
        }
        if candidates.is_empty() {
            if let E::GoOutOfScope { ro, .. } = ev {
                let mut deaths = self.facts.rows.iter().flat_map(normal_facts).filter(|f| matches!(&f.fact,
                    Fact::ScopeEnd { path, .. } | Fact::Drop { path, at_reassign: false, .. } if path == self.storage_of(ro.name())));
                if let Some(death) = deaths.next().map(|f| f.order).filter(|d| deaths.all(|f| f.order == *d)) {
                    return Some((death.0, death.1, death.2 as i8, 0));
                }
                // At a diverging call the walk draws unwind scope exits.
                // MIR has no StorageDead on a normal return path there.
                let mut exits = normal_facts(row).filter_map(|e| {
                    let b = e.order.0;
                    let data = &self.body.basic_blocks[*blocks.get(b)?];
                    matches!(data.terminator().kind, TerminatorKind::Call { target: None, .. }).then_some((
                        b,
                        data.statements.len(),
                        3,
                        0,
                    ))
                });
                let at = exits.next()?;
                return exits.all(|e| e == at).then_some(at);
            }
            return None;
        }
        let at_site: Vec<_> = candidates
            .iter()
            .copied()
            .filter(|e| {
                source.is_some_and(|s| {
                    let mir = self.body.source_info(e.occurrence.at).span;
                    s.contains(mir) || s.source_callsite().contains(mir.source_callsite())
                })
            })
            .collect();
        let sites = if at_site.is_empty() { &candidates } else { &at_site };
        // The single displayed method event includes what the callee does and
        // its return. A two-phase receiver's reservation can precede argument
        // evaluation. Its activation is the call itself.
        if matches!(ev, E::PassByMutableReference { .. }) {
            if let [site] = sites.as_slice() {
                if let Fact::Borrow { loan, .. } = site.fact {
                    if let Some(&call) = self.activations.get(&loan) {
                        let receiver = place(endpoints(ev).0);
                        if normal_facts(row).any(|f| {
                            self.earlier(fact_point(site), fact_point(f))
                                && self.earlier(fact_point(f), call)
                                && match &f.fact {
                                    Fact::Repoint { holder, .. } => Some(holder) == receiver.as_ref(),
                                    Fact::Borrow { loan, .. } => {
                                        self.loan(*loan).is_some_and(|l| names_lender(endpoints(ev).0, l))
                                    }
                                    _ => false,
                                }
                        }) {
                            return Some(call);
                        }
                    }
                }
            }
        }
        let after_binding;
        let sites = if is_end && sites.iter().any(|e| e.order != sites[0].order) {
            // A pattern can fail before its binding ever acquires the loan.
            // The end on that edge is not an end on the binding's column.
            let holder = place(endpoints(ev).0)?;
            let mut starts = normal_facts(row).filter(|e| {
                matches!(&e.fact,
                Fact::Init { path, reassign: false, .. } if *path == holder)
            });
            let init = starts.next()?.order;
            if starts.next().is_some() {
                return None;
            }
            let dominates = |e: &&&Ev| {
                let at = e.order;
                if init.0 == at.0 {
                    return init.1 <= at.1;
                }
                self.body.basic_blocks.dominators().dominates(blocks[init.0], blocks[at.0])
            };
            after_binding = sites.iter().filter(dominates).copied().collect::<Vec<_>>();
            if after_binding.is_empty() {
                return None;
            }
            &after_binding
        } else {
            sites
        };
        let at = sites[0].order;
        sites.iter().all(|e| e.order == at).then_some((at.0, at.1, at.2 as i8, 0))
    }

    /// Ordering a selected release against a use needs the store or
    /// call that the visitor associated with that event, even when more
    /// than one loan on the row has the same displayed endpoints.
    fn use_point(&self, event: &E, row: &Row) -> Option<Point> {
        let id = event.get_id();
        if let Some(store) = self.references.installs.get(&id).filter(|s| s.row == row.line) {
            return Some(fact_point(store.fact));
        }
        if !matches!(event, E::PassByStaticReference { .. } | E::PassByMutableReference { .. }) { return None; }
        if let Some(&at) = self.shared_call_sites.get(&id) {
            let rank = self.body.basic_blocks.reverse_postorder().iter().position(|&b| b == at.block)?;
            return Some((rank, at.statement_index, 0, 0));
        }
        self.call_input_point(event)
    }

    /// The fact source of a reborrow can differ from the displayed
    /// receiver (e.g. an iterator hands an element to a reference).
    /// A parent loan given back on this path must outlast its reborrows.
    fn returned_child(&self, a: &E, b: &E) -> bool {
        if !gives_back_to(a, b)
            || !matches!(b, E::StaticDie { still_borrowed_by, .. } | E::MutableDie { still_borrowed_by, .. }
            if still_borrowed_by.is_empty())
        {
            return false;
        }
        let (from, _) = endpoints(a);
        let (parent, owner) = endpoints(b);
        let (Some(child), Some(parent)) = (place(from), place(parent)) else {
            return false;
        };
        let parent_ids = self.ends.get(&b.get_id()).filter(|ids| !ids.is_empty());
        let child_ids = self.ends.get(&a.get_id()).filter(|ids| !ids.is_empty());
        let matches_parent = |l: &LoanInfo| {
            parent_ids.map_or_else(
                || {
                    l.direct_holders.contains(&parent)
                        && (place(owner).as_deref() == Some(&l.lender)
                            || matches!(owner, ResourceTy::Caller) && l.source == "caller")
                },
                |ids| ids.contains(&l.loan),
            )
        };
        let depends = |l: &LoanInfo| {
            (matches_parent(l) && l.holders.contains(&child))
                || l.made_through.iter().any(|id| self.loan(*id).is_some_and(&matches_parent))
        };
        let mut children = self.facts.loans.iter().filter(|l| {
            child_ids.map_or_else(
                || {
                    (l.direct_holders.contains(&child) || l.via_call.contains(&child))
                        && (names_lender(endpoints(a).1, l) || depends(l))
                },
                |ids| ids.contains(&l.loan),
            )
        });
        children.next().is_some_and(depends) && children.all(depends)
    }

    fn writes_reference(&self, e: &Ev) -> bool {
        let (rank, i, _) = e.order;
        let bb = self.body.basic_blocks.reverse_postorder()[rank];
        self.body.basic_blocks[bb].statements.get(i).is_some_and(|stmt| {
            matches!(&stmt.kind,rustc_middle::mir::StatementKind::Assign(assign)
                if assign.0.ty(&self.body.local_decls,self.tcx).ty.is_ref())
        })
    }

    fn storage_of<'a>(&'a self, place: &'a str) -> &'a str {
        self.facts.columns.iter().find(|c| c.name == place).map_or(place, |c| c.root.as_str())
    }

    fn earlier(&self, x: Point, y: Point) -> bool {
        x < y
            && (x.0 == y.0 || {
                let blocks = self.body.basic_blocks.reverse_postorder();
                self.body.basic_blocks.dominators().dominates(blocks[x.0], blocks[y.0])
            })
    }

    /// A field assignment can have two sites on one drawable arrow. The
    /// source is read when building the RHS, the destination changes at
    /// the store. Use the read site against an end on the source column.
    fn on_column(&self, ev: &E, boundary: &E, point: Option<Point>, row: &Row) -> Option<Point> {
        if let Some(store) = self.loop_reassignment_store(ev, boundary, row) {
            return Some(store);
        }
        if !end(boundary) {
            return point;
        }
        let (from, to) = match ev {
            E::Copy { from, to, .. }
            | E::Move { from, to, .. }
            | E::StaticBorrow { from, to, .. }
            | E::MutableBorrow { from, to, .. } => (from, to),
            _ => return point,
        };
        let Some(src) = place(from) else { return point };
        if place(endpoints(boundary).0) != Some(src.clone()) || !to.extract_rap().is_some_and(|r| r.is_member()) {
            return point;
        }
        let dst = place(to)?;
        let source = self.spans.get(&ev.get_id())?;
        let mut reads = normal_facts(row).filter(|e| {
            let loc = e.occurrence.at;
            if !source.contains(self.body.source_info(loc).span) {
                return false;
            }
            match &e.fact {
                Fact::Borrow { loan, holder, .. } => {
                    holder == &dst
                        && self
                            .facts
                            .loans
                            .iter()
                            .any(|l| l.loan == *loan && (l.through.as_ref() == Some(&src) || l.lender == src))
                }
                Fact::Copy { path, .. } | Fact::Move { path, .. } => path == &src,
                _ => false,
            }
        });
        let first = reads.next()?;
        reads.all(|f| f.order == first.order).then_some((first.order.0, first.order.1, first.order.2 as i8, 0))
    }

    fn loop_reassignment_store(&self, ev: &E, boundary: &E, row: &Row) -> Option<Point> {
        let E::OwnerDropAtReassign { ro, maybe_init: Some(InitBy::EarlierIteration), .. } = boundary else { return None };
        let E::Move { to: ResourceTy::Value(to), .. } = ev else { return None };
        let local = ro.owner_local().filter(|&local| to.owner_local() == Some(local))?;
        let site = self.transfers.get(&ev.get_id()).filter(|site| site.result)?;
        let TerminatorKind::Call { destination, target: Some(next), .. } = &self.body[site.at.block].terminator().kind
            else { return None };
        // The call produces the replacement before the old value drops.
        // The binding acquires it at the store that consumes the result.
        let mut stores = normal_facts(row).filter(|e| {
            if e.place_local != Some(local) || !matches!(e.fact, Fact::Init { reassign: true, .. }) {
                return false;
            }
            let at = e.occurrence.at;
            self.body.basic_blocks.dominators().dominates(*next, at.block)
                && self.body[at.block].statements.get(at.statement_index).is_some_and(|stmt|
                    matches!(&stmt.kind, StatementKind::Assign(a)
                        if matches!(&a.1, Rvalue::Use(op) if op.place() == Some(*destination))))
        });
        stores.next().filter(|_| stores.next().is_none()).map(fact_point)
    }

    fn before(&self, a: &E, b: &E, x: Option<Point>, y: Option<Point>, row: &Row) -> bool {
        // Each value and each field must stop holding its loan by
        // its own storage exit, including when a loop closing row
        // summarizes multiple per-iteration MIR exits.
        if let E::GoOutOfScope { ro, .. } = b {
            if end(a)
                && endpoints(a).0.extract_rap() == Some(ro)
                && self.facts.vars.iter().any(|v| v.name == self.storage_of(ro.name()))
            {
                return true;
            }
        }
        if matches!(a,E::GoOutOfScope{ro,..} if end(b) && endpoints(b).0.extract_rap()==Some(ro)) {
            return false;
        }
        let x = self.on_column(a, b, x, row);
        let y = self.on_column(b, a, y, row);
        let (Some(x), Some(y)) = (x, y) else {
            return self.returned_child(a, b) && !self.returned_child(b, a);
        };
        if !end(a) && !end(b) {
            // A presentation-only bind or copy can have both a source
            // and destination effect. Only order ordinary events here
            // when they represent the call activation or a destructor.
            let activation = |e: &E, p| {
                matches!(e, E::PassByMutableReference { .. }) && self.activations.values().any(|&at| at == p)
            };
            let drop = |e: &E| matches!(e, E::OwnerDropAtReassign { .. });
            let install = |e: &E| matches!(e, E::Bind { .. } | E::Copy { .. } | E::Move { .. });
            // Reuse of one visual column does not merge the old local's
            // destructor and the next local's initialization into one effect.
            let sibling = |e: &E, other: &E| {
                let E::GoOutOfScope { ro, .. } = e else { return false };
                columns(other).into_iter().flatten().any(|r| ro.hash() == r.hash()
                    && ro.owner_local().zip(r.owner_local()).is_some_and(|(a, b)| a != b))
            };
            if !(sibling(a, b) || sibling(b, a) || activation(a, x) || activation(b, y) || (drop(a) && install(b)) || (drop(b) && install(a))) {
                return false;
            }
        }
        if !related(a, b) {
            return false;
        }
        if x != y {
            return self.earlier(x, y);
        }
        // At a common end, give a child back to its parent first. A
        // write through that parent instead replaces one of the values
        // reaching the point; it doesn't end the containing reference.
        if !gives_back_to(a, b) || gives_back_to(b, a) {
            return false;
        }
        let parent = place(endpoints(b).0);
        let indirect = endpoints(a).0.extract_rap().map(|r| ResourceTy::Deref(r.clone()).name());
        !normal_facts(row).any(|f| {
            let Fact::Init { path, reassign: true, .. } = &f.fact else {
                return false;
            };
            (f.order.0, f.order.1) == (x.0, x.1)
                && self.writes_reference(f)
                && (parent.as_ref() == Some(path) || indirect.as_ref() == Some(path))
        })
    }

    fn release_before_residual(&self, release: &E, drop: &E, layout: &RowLayout) -> bool {
        let E::OwnerDropIfTryReturns { ro, span, staged: false, .. } = drop else { return false; };
        let Some(&edge) = layout.arm_end_occurrences.get(&release.get_id()) else { return false; };
        if !end(release) || endpoints(release).1.extract_rap() != Some(ro) { return false; }
        let mut drops = self.facts.residual_drops.iter().filter(|fact| Some(fact.local) == ro.owner_local()
            && fact.site == *span && fact.path.as_deref() == Some(ro.name()) && fact.staged.is_none());
        drops.next().is_some_and(|first| {
            crate::facts::repoints::occurrence_precedes(self.body, edge, first.conversion)
                && drops.all(|fact| fact.conversion == first.conversion)
        })
    }

    // A variable declared in an arm has a single column. The renderer
    // projects its arm history and enclosing history onto that column.
    // Preserve proven dependencies across those lists if the two effects
    // actually land on the same dot. Sibling arms never order each other.
    fn across_arms<'e>(&self, events: &'e [(usize, E)], parents: &mut Vec<&'e [(usize, E)]>, layout: &mut RowLayout) {
        for (line, ev) in events {
            let E::Branch { branches, .. } = ev else {
                for parent in parents.iter().flat_map(|p| p.iter()).filter(|(l, e)| {
                    l == line && (end(ev) || end(e)) && related(ev, e) && !matches!(e, E::Branch { .. })
                }) {
                    let Some(row) = self.facts.rows.iter().find(|r| r.line == *line) else {
                        continue;
                    };
                    let other = &parent.1;
                    let (x, y) = (self.point(ev, row, false), self.point(other, row, false));
                    for (a, b, first, second) in [(ev, other, x, y), (other, ev, y, x)] {
                        if self.before(a, b, first, second, row) {
                            layout.projected.insert((a.get_id(), b.get_id()));
                        }
                    }
                }
                continue;
            };
            parents.push(events);
            for arm in branches {
                self.across_arms(&arm.e_data, parents, layout);
            }
            parents.pop();
        }
    }

    // A unique loan end before the test expires the reference on entry to
    // both legs, including when the exit pass has no arm copy to remove.
    fn remove_ends_before_fork(&self, events: &mut [(usize, E)], layout: &mut RowLayout) {
        for i in 0..events.len() {
            let (line, branch) = &events[i];
            let E::Branch { branches, live_vars, .. } = branch else { continue };
            let Some(row) = self.facts.rows.iter().find(|r| r.line == *line) else {
                continue;
            };
            let Some(fork) = self.point(branch, row, false) else {
                continue;
            };
            let mut duplicates = BTreeSet::new();
            for (_, e) in events.iter().filter(|(l, e)| l == line && end(e)) {
                let Some(ids) = self.ends.get(&e.get_id()) else {
                    continue;
                };
                let Some(at) = self.point(e, row, false).filter(|p| self.earlier(*p, fork)) else {
                    continue;
                };
                if ids.is_empty()
                    || !ids.iter().all(|id| {
                        let mut ends =
                            normal_facts(row).filter(|f| matches!(f.fact,Fact::BorrowEnd{loan,..} if loan==*id));
                        ends.next().is_some_and(|f| fact_point(f) == at) && ends.all(|f| fact_point(f) == at)
                    })
                {
                    continue;
                }
                if normal_facts(row).any(|f| {
                    matches!(&f.fact,Fact::Repoint{holder,..} if place(endpoints(e).0).as_ref()==Some(holder))
                        && self.earlier(at, fact_point(f))
                        && self.earlier(fact_point(f), fork)
                }) {
                    continue;
                }
                let mut duplicated = false;
                for (_, other) in branches.iter().flat_map(|arm| &arm.e_data) {
                    if end(other) && endpoints(e) == endpoints(other) && self.point(other, row, false) == Some(at) {
                        duplicates.insert(other.get_id());
                        duplicated = true;
                    }
                }
                // An early return may contain only the scope exit of a
                // reference whose end is already before the fork (#1606).
                // A new assignment in an arm needs its own join description.
                if let Some(holder) = endpoints(e).0.extract_rap() {
                    let exits = branches.iter().any(|arm| arm.diverges
                        && arm.e_data.iter().any(|(_, ev)| ev.is_gos_ev() == Some(holder)));
                    let keeps_end = branches.iter().flat_map(|arm| &arm.e_data).all(|(_, ev)|
                        ev.is_gos_ev() == Some(holder) || !crate::expr_visitor::touches(ev, holder));
                    if duplicated || holder.is_ref() && live_vars.contains(holder) && exits && keeps_end {
                        layout.ended_at_fork.insert((branch.get_id(), *holder.hash()));
                    }
                }
            }
            if let E::Branch { branches, .. } = &mut events[i].1 {
                for arm in branches {
                    arm.e_data.retain(|(_, e)| !duplicates.contains(&e.get_id()));
                    for arrows in arm.line_map.values_mut() {
                        arrows.retain(|e| !duplicates.contains(&e.get_id()));
                    }
                }
            }
        }
    }

    /// Assign a join's displayed end only when every end edge of this loan
    /// on the row belongs to a specific drawn arm. An end at the switch
    /// belongs to its successor, even though its source precedes both arms.
    fn place_arm_ends(
        &self,
        events: &mut Vec<(usize, E)>,
        map: &mut BTreeMap<usize, Vec<E>>,
        next: &mut usize,
        layout: &mut RowLayout,
    ) {
        self.remove_ends_before_fork(events, layout);
        let mut removed = BTreeSet::new();
        for i in 0..events.len() {
            let (line, branch) = &events[i];
            let E::Branch {
                id: branch_id,
                split_point,
                merge_point,
                branches,
                branch_type: crate::svg_generator::data::BranchType::If(..),
                ..
            } = branch
            else {
                continue;
            };
            if split_point != merge_point || branches.len() != 2 {
                continue;
            }
            let Some(row) = self.facts.rows.iter().find(|r| r.line == *line) else {
                continue;
            };
            let Some((rank, at, _, _)) = self.point(branch, row, false) else {
                continue;
            };
            let blocks = self.body.basic_blocks.reverse_postorder();
            let switch = Location { block: blocks[rank], statement_index: at };
            let let_else = self.let_else_branches.contains(branch_id);
            let mut edits = Vec::new();
            for (_, e) in events.iter().filter(|(l, e)| l == line && end(e)) {
                // Only a newly bound reference is absent from the failure
                // leg. Outer holders still use their own MIR end edges.
                if let_else
                    && endpoints(e).0.extract_rap().and_then(ResourceAccessPoint::ref_local)
                        .is_some_and(|local| self.arm_bindings.get(branch_id)
                            .is_some_and(|bindings| bindings.iter().any(|&(_, binding)| binding == local)))
                {
                    continue;
                }
                let Some(&[id]) = self.ends.get(&e.get_id()).map(Vec::as_slice) else {
                    continue;
                };
                let Some(info) = self.loan(id) else { continue };
                if info.end_lines != [*line]
                    || info.holders.len() != 1
                    || Some(&info.holders[0]) != place(endpoints(e).0).as_ref()
                {
                    continue;
                }
                let has_end = |arm: &crate::svg_generator::data::ExtBranchData| arm.e_data.iter()
                    .any(|(_, other)| end(other) && endpoints(other) == endpoints(e));
                if !let_else && branches.iter().any(has_end) {
                    continue;
                }
                let holder = place(endpoints(e).0);
                let lender = place(endpoints(e).1);
                let edges: Vec<_> = normal_facts(row)
                    .filter(|f| match &f.fact {
                        Fact::BorrowEnd { loan, holder: from, lender: to, .. } => {
                            *loan == id && holder.as_ref() == Some(from) && lender.as_ref() == Some(to)
                        }
                        _ => false,
                    })
                    .collect();
                let mut dests = BTreeMap::new();
                for edge in &edges {
                    let entry = edge.location == switch;
                    let source = if entry {
                        self.facts.entered(switch, edge.occurrence.successor)
                    } else {
                        edge.arm.and_then(|i| row.arms.get(i)).and_then(|a| {
                            self.facts.entered(a.edge.switch, Some(a.edge.successor.start_location()))
                        })
                    };
                    let Some(arm) = source.and_then(|s| branches.iter().position(|b| b.source == Some(s))) else { break };
                    if dests.insert(arm, (entry, *edge)).is_some() {
                        break;
                    }
                }
                if !edges.is_empty()
                    && dests.len() == edges.len()
                    && edges.len()
                        == normal_facts(row).filter(|f| matches!(f.fact, Fact::BorrowEnd{loan,..} if loan==id)).count()
                {
                    // The failure exit can already contain its copy of
                    // an outer reference's end. Place the other edge
                    // without inserting a second end in the same arm.
                    if let_else {
                        dests.retain(|&arm, (_, edge)| !branches[arm].e_data.iter().any(|(_, other)| {
                            self.references.ends.get(&other.get_id()).is_some_and(|ends| ends.iter()
                                .any(|end| end.release && end.key() == (id, edge.occurrence)))
                        }));
                        if dests.is_empty() { continue; }
                        if dests.keys().any(|&arm| has_end(&branches[arm])) { continue; }
                    }
                    edits.push((e.clone(), dests));
                }
            }
            let line = *line;
            let E::Branch { branches, .. } = &mut events[i].1 else { unreachable!() };
            for (event, dests) in edits {
                removed.insert(event.get_id());
                let listed = map.get(&line).is_some_and(|es| es.iter().any(|e| e.get_id() == event.get_id()));
                for (arm, (entry, edge)) in dests {
                    let mut ev = event.clone();
                    let (E::MutableDie { id, .. } | E::StaticDie { id, .. } | E::RefDie { id, .. }) = &mut ev else {
                        unreachable!()
                    };
                    *id = *next;
                    *next += 1;
                    layout.record_arm_point(*id, edge);
                    let arm = &mut branches[arm];
                    if listed {
                        let arrows = arm.line_map.entry(line).or_default();
                        if entry {
                            arrows.insert(0, ev.clone())
                        } else {
                            arrows.push(ev.clone())
                        }
                    }
                    if entry {
                        arm.e_data.insert(0, (line, ev));
                    } else {
                        arm.e_data.push((line, ev));
                    }
                }
            }
        }
        events.retain(|(_, e)| !removed.contains(&e.get_id()));
        for arrows in map.values_mut() {
            arrows.retain(|e| !removed.contains(&e.get_id()));
        }
        for (_, e) in events {
            if let E::Branch { branches, .. } = e {
                for arm in branches {
                    self.place_arm_ends(&mut arm.e_data, &mut arm.line_map, next, layout);
                }
            }
        }
    }

    fn distinguish_field_writes(&self, ev: &E, row: &Row, layout: &mut RowLayout) {
        if let Some((store, replaced)) = self.field_generation(ev, row) {
            let slot = FieldGeneration { block: store.fact.order.0, statement: store.fact.order.1, replaced };
            layout.field_generations.insert(ev.get_id(), slot);
            let effect = if end(ev) { self.point(ev, row, false) } else { Some(fact_point(store.fact)) };
            // An overwrite can precede the previous generation's release.
            if effect.is_some_and(|at| self.reference_facts.stores.values().any(|prior|
                prior.row == row.line && prior.destination == store.destination && self.earlier(fact_point(prior.fact), at))) {
                layout.later_field_effects.insert(ev.get_id());
            }
            return;
        }
        let Some(field) = endpoints(ev).0.extract_rap().filter(|r| end(ev) && r.is_member() && r.is_ref()) else {
            return;
        };
        // Both generations can remain live for borrowck and end at the
        // same later read. Preserve their individual lender names there.
        let ended: BTreeSet<_> = normal_facts(row)
            .filter_map(|f| match &f.fact {
                Fact::BorrowEnd { loan, .. }
                    if self.loan(*loan).is_some_and(|l| l.direct_holders.contains(field.name())) =>
                {
                    Some(*loan)
                }
                _ => None,
            })
            .collect();
        if ended.len() > 1
            && self.facts.rows.iter().flat_map(normal_facts).any(|e| {
                matches!(&e.fact,Fact::Repoint {holder,old,new,..} if holder == field.name()
                && old.iter().any(|id| ended.contains(id) && !new.contains(id))
                && new.iter().any(|id| ended.contains(id) && !old.contains(id)))
            })
        {
            layout.name_field_ends.insert(ev.get_id());
        }
    }

    fn annotate(&self, ev: &mut E, row: &Row, layout: &mut RowLayout) {
        if let E::MutableBorrow { from, to, is_partial, is_reborrow, break_alt, via, id, .. } = ev {
            if from.extract_rap().is_some_and(|r| r.is_ref() && !r.is_mutref()) {
                let candidates: Vec<_> = normal_facts(row)
                    .filter_map(|f| match &f.fact {
                        Fact::Borrow { lender, loan, .. } if Some(lender) == place(from).as_ref() => {
                            self.loan(*loan).filter(|l| place(to).is_some_and(|p| l.via_call.contains(&p)))
                        }
                        _ => None,
                    })
                    .collect();
                if !candidates.is_empty() && candidates.iter().all(|l| l.kind == "shared") {
                    *ev = E::StaticBorrow {
                        from: from.clone(),
                        to: to.clone(),
                        is_partial: *is_partial,
                        is_reborrow: *is_reborrow,
                        break_alt: break_alt.clone(),
                        via: via.clone(),
                        id: *id,
                        of_ref_var: true,
                    };
                }
            }
        }
        if let E::StaticBorrow { from, to, id, .. } | E::MutableBorrow { from, to, id, .. } = ev {
            if let (Some(lender), Some(holder)) = (
                from.extract_rap().and_then(ResourceAccessPoint::owner_local),
                to.extract_rap().and_then(ResourceAccessPoint::ref_local),
            ) {
                let bound = |f: &Ev| f.end_places.iter().any(|p| p.local == holder.index() && p.projection.is_empty());
                let on_success = normal_facts(row).any(|f| {
                    let Fact::BorrowEnd { loan, .. } = f.fact else { return false };
                    if !bound(f) || f.arm.is_none() { return false; }
                    let Some(issue) = self.loan(loan).filter(|l| l.lender_local == Some(lender)).and_then(|l| l.issue) else {
                        return false;
                    };
                    let issue_span = self.body.source_info(issue).span.source_callsite();
                    self.facts.residual_drops.iter().any(|drop| drop.local == lender && drop.site.contains(issue_span))
                        && self.reference_facts.ends(loan).any(|other| {
                            other.release && other.row == row.line && other.fact.arm != f.arm && !bound(other.fact)
                        })
                });
                if on_success {
                    layout.try_success_borrows.insert(*id);
                }
            }
        }
        if let E::MutableDie { slot, id, from, to, static_lender, still_borrowed_by, of_ref_var, exhaustion } = ev {
            // A call may keep a shared input beside a mutable input. Use
            // the returned loan's kind for the particular input slot.
            if (*of_ref_var || to.extract_rap().is_some_and(|r| r.is_ref() && !r.is_mutref()))
                && self.ends.get(id).is_some_and(|ids| {
                    !ids.is_empty()
                        && ids
                            .iter()
                            .all(|&id| self.loan(id).is_some_and(|l| l.kind == "shared" && names_lender(to, l)))
                })
            {
                *ev = E::StaticDie {
                    slot: *slot,
                    id: *id,
                    from: from.clone(),
                    to: to.clone(),
                    static_lender: static_lender.clone(),
                    still_borrowed_by: still_borrowed_by.clone(),
                    of_ref_var: true,
                    exhaustion: exhaustion.clone(),
                };
            }
        }
        if let E::RefDie { from, id, .. } = ev {
            let holder = from.extract_rap().filter(|r| !r.is_mutref()).and_then(ResourceAccessPoint::ref_local);
            if holder.is_some_and(|holder| self.copied_at_repoint(*id, holder)) {
                layout.copied_ends.insert(*id);
            }
        }
        let call = self.point(ev, row, false);
        if let (Some(at), E::PassByStaticReference { from, id, .. }) = (call, &*ev) {
            let blocks = &self.body.basic_blocks;
            let call_at = Location { block: blocks.reverse_postorder()[at.0], statement_index: at.1 };
            let mut handoffs = BTreeSet::new();
            let mut candidates: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
            for loan in &self.facts.loans {
                if names_lender(from, loan) {
                    // A reference field can have only the aggregate's
                    // column, which is what the call tooltip names.
                    for holder in loan.direct_holders.iter().chain(loan.holder_stores.iter().map(|store| &store.place.name)) {
                        candidates.entry(holder).or_default().insert(loan.loan);
                    }
                }
            }
            for (holder, ids) in candidates {
                if ids.iter().all(|id| {
                    let mut ends = self
                        .facts
                        .rows
                        .iter()
                        .flat_map(normal_facts)
                        .filter(|f| matches!(f.fact,Fact::BorrowEnd{loan,..} if loan==*id));
                    ends.next().is_some_and(|f| {
                        normal_facts(row).any(|other| other == f) && self.earlier(fact_point(f), at) && ends.next().is_none()
                    }) || self.loan(*id).is_some_and(|loan| {
                        self.reference_facts.ends(*id).any(|end| {
                            let Some(successor) = end.fact.occurrence.successor else { return false };
                            if end.release || !edge_dominates_use(blocks, end.fact.occurrence.at, successor, call_at) {
                                return false;
                            }
                            end.fact.end_places.iter().any(|place| {
                                let mut stores = loan.holder_stores.iter().filter(|store| {
                                    store.place.name == holder && store.place.local == place.local
                                });
                                let Some(store) = stores.next().filter(|s| {
                                    s.complete && s.place.projection.starts_with(&place.projection) && stores.next().is_none()
                                }) else {
                                    return false;
                                };
                                if !self.facts.definite_hold_origins.get(&(end.fact.occurrence, *id))
                                    .is_some_and(|slots| slots.iter().any(|slot|
                                        slot.local.index() == store.place.local && slot.projection == store.place.projection))
                                {
                                    return false;
                                }
                                handoffs.insert(*id);
                                true
                            })
                        })
                    })
                }) {
                    layout.ended_before_call.entry(*id).or_default().insert(holder.to_owned());
                }
            }
            // The call and the copied holder must borrow the same MIR
            // place. A reborrow through a reference can keep its referent
            // borrowed while the call borrows the reference slot itself.
            let ResourceTy::Value(lender) = from else { return };
            let returned = |loan| self.reference_facts.ends(loan).filter(|end| end.release);
            let mut call_loans = normal_facts(row).filter_map(|fact| {
                let Fact::Borrow { loan, .. } = fact.fact else { return None };
                if fact.location != call_at { return None; }
                let info = self.loan(loan)?;
                let borrowed = self.borrowed_place(info)?;
                (info.kind == "shared" && info.lender == *lender.name()
                    && Some(borrowed.local) == lender.scope_local()).then_some((loan, borrowed))
            });
            let Some((loan, borrowed)) = call_loans.next().filter(|_| call_loans.next().is_none()) else {
                return;
            };
            let call_ends: BTreeSet<_> = returned(loan).map(|end| end.fact.occurrence).collect();
            let holders: BTreeSet<_> = handoffs.into_iter().filter(|id| self.loan(*id).is_some_and(|loan|
                loan.kind == "shared" && self.borrowed_place(loan) == Some(borrowed)
            )).flat_map(returned).filter_map(|end| {
                if !call_ends.contains(&end.fact.occurrence) { return None; }
                let [place] = end.fact.end_places.as_slice() else { return None };
                (end.fact.exact_end_places.contains(place) || end.fact.transfer_paths.iter().any(|steps|
                    steps.last().is_some_and(|step| &step.place == place)))
                    .then(|| place.name.clone())
            }).collect();
            if holders.len() == 1 {
                layout.shared_through_call.insert(*id, holders.into_iter().next().unwrap());
            }
        }
        if let (Some(call_at), E::PassByMutableReference { id, from, .. }) = (call, ev) {
            if let Some((loan, at)) = normal_facts(row).find_map(|f| match f.fact {
                Fact::Borrow { loan, .. } if self.activations.get(&loan).copied().is_some_and(|p| Some(p) == call) => {
                    Some((loan, fact_point(f)))
                }
                _ => None,
            }) {
                if self.loan(loan).is_some_and(|l| l.through == place(from))
                    && normal_facts(row).any(|f| {
                        matches!(&f.fact,Fact::Repoint{holder,..} if Some(holder)==place(from).as_ref())
                            && self.earlier(at, fact_point(f))
                            && self.earlier(fact_point(f), call_at)
                    })
                {
                    layout.reassigned_receivers.insert(*id);
                }
            }
        }
    }

    /// An overwrite can stop a copy from carrying its old loan on just
    /// one path. Check the call's own return before naming that copy.
    fn note_copied_call_sharers(&self, event: &E, row: &Row, layout: &mut RowLayout) {
        if self.references.replaced_by.is_empty() { return; }
        let E::PassByStaticReference { id, from: ResourceTy::Value(lender), stored_in,
            result_keeps_borrow: false, .. } = event else { return };
        if stored_in.0.is_some() || lender.is_ref() { return; }
        let Some(lender_local) = lender.scope_local() else { return };
        let Some(point) = self.point(event, row, false) else { return };
        let mut loans = normal_facts(row).filter_map(|fact| {
            let Fact::Borrow { loan, kind: "shared", .. } = fact.fact else { return None };
            (fact_point(fact) == point
                && self.borrowed_place(self.loan(loan)?)?.as_local() == Some(lender_local)).then_some(loan)
        });
        let Some(loan) = loans.next().filter(|_| loans.next().is_none()) else { return };
        let mut releases = self.reference_facts.ends(loan).filter(|end| end.release && end.fact.drop_route == DropRoute::Normal);
        let Some(end) = releases.next().filter(|_| releases.next().is_none()).map(|end| end.fact.occurrence) else { return };
        let Some(to) = end.successor else { return };
        let Some(state) = self.facts.segment_points.get(&SegmentPoint::Edge { from: end.at, to }) else { return };
        let Some(lent) = state.lent.get(lender.name()).filter(|_| state.locals.get(lender.name()) == Some(&Some(lender_local)))
        else { return };
        for (end_id, store) in &self.references.replaced_by {
            let Some([hold]) = self.references.ends.get(end_id).map(Vec::as_slice) else { continue };
            if hold.release || !lent.iter().any(|loan| loan.loan == hold.loan)
                || !self.reference_facts.earlier_copy_end(self.tcx, self.body, *store)
                    .is_some_and(|earlier| earlier.key() == hold.key())
            {
                continue;
            }
            let Some(local) = store.destination.as_local() else { continue };
            for place in hold.fact.end_places.iter().filter(|p| p.local == local.index() && p.projection.is_empty()) {
                if state.locals.get(&place.name) == Some(&Some(local))
                    && state.holds.get(&place.name).is_some_and(|loans| loans.contains(&hold.loan))
                {
                    layout.copied_call_sharers.entry(*id).or_default().insert(place.name.clone());
                }
            }
        }
    }

    /// A field's borrowck origin can outlive the value in its slot. Use
    /// the return edge for the lender's permissions, without treating
    /// the origin as proof of what the field points to.
    fn note_field_call_return(&self, event: &E, layout: &mut RowLayout) {
        let E::PassByStaticReference { from: ResourceTy::Value(lender), id, stored_in, result_keeps_borrow: false, .. } = event else { return };
        if stored_in.0.is_some() || lender.is_ref() || !self.spans.contains_key(id) { return; }
        let Some(local) = lender.scope_local() else { return };
        let restricts = |loan: &LoanInfo| loan.lender_local == Some(local) && loan.columns.contains(lender.name());
        let body = self.body.source.def_id().index;
        if !layout.field_release_loans.range((body, 0)..=(body, usize::MAX))
            .any(|(&(_, id), _)| self.loan(id).is_some_and(restricts)) {
            return;
        }
        let returned = self.shared_call_sites.get(id).and_then(|&at| {
            let call = self.facts.call_relationships.call(at)?;
            Some((call, call.return_loans.as_ref()?))
        });
        let state = match returned {
            Some((call, loans)) if loans.iter().any(|&id| self.loan(id).is_some_and(restricts)) => {
                let holders = call.return_direct_holders.iter()
                    .filter(|(loan, _)| self.loan(**loan).and_then(|info| self.borrowed_place(info))
                        .is_some_and(|place| place.as_local() == Some(local)))
                    .flat_map(|(_, names)| names.iter().cloned()).collect();
                FieldCallReturn::Restricted { holders }
            }
            Some(_) => FieldCallReturn::Released,
            None => FieldCallReturn::Unknown,
        };
        layout.field_call_returns.insert(*id, state);
    }

    fn describe_call_field_arrival(&self, event: &E, layout: &mut RowLayout) {
        use crate::svg_generator::hover_messages::{call_constraint_borrow, styled_name_html};
        let E::StaticBorrow { from, to, via: Some(via), id, .. } = event else { return };
        let ResourceTy::Value(lender) = from else { return };
        let Some(&loan) = self.call_field_arrivals.get(id) else { return };
        let Some(holders) = layout.field_release_loans.get(&(self.body.source.def_id().index, loan)) else { return };
        let name = styled_name_html(lender.name());
        let duration = holders.first().filter(|_| holders.len() == 1)
            .map_or(String::new(), |holder| format!(" while {} is in use", styled_name_html(holder)));
        let mut title = call_constraint_borrow(via, from, to, false, None);
        title.push_str(&format!(" The borrow checker keeps {name} shared{duration}."));
        if !lender.is_ref() && !lender.may_have_interior_mut() {
            title.push_str(&format!(" {name} is read-only while the borrow is live."));
        }
        layout.aggregate_titles.insert(*id, title);
    }

    /// A shared field can carry an exclusive loan through a call
    /// result or a later reborrow. Describe the permission of the field
    /// and the restriction of the original loan separately.
    fn describe_shared_field(&self, event: &E, row: &Row, layout: &mut RowLayout) {
        use crate::svg_generator::hover_messages::{shared_field_from_mutable, styled_name_html};
        let (field, owner, id, arrives) = match event {
            E::MutableBorrow { from: ResourceTy::Value(owner), to: ResourceTy::Value(field), via: Some(_), id, .. } =>
                (field, owner, *id, true),
            E::MutableDie { from: ResourceTy::Value(field), to: ResourceTy::Value(owner), still_borrowed_by, id, .. }
                if still_borrowed_by.is_empty() => (field, owner, *id, false),
            _ => return,
        };
        if !field.is_member() || !field.is_ref() || field.is_mutref() { return; }
        let Some(local) = owner.owner_local() else { return };
        let of_owner = |loan| self.loan(loan).is_some_and(|info|
            info.kind == "mut" && self.borrowed_place(info).and_then(|place| place.as_local()) == Some(local));
        let field_end = |edge: &Ev| edge.drop_route == DropRoute::Normal && edge.end_places.iter()
            .any(|p| ExprVisitor::end_slot_matches(self.facts, p, field));
        if arrives {
            if normal_facts(row).any(|edge| matches!(edge.fact, Fact::Borrow { loan, .. }
                if self.matches(event, edge) && of_owner(loan)
                    && self.reference_facts.ends(loan).any(|end| end.release && field_end(end.fact))))
            {
                layout.result_lend_titles.entry(id)
                    .or_insert_with(|| shared_field_from_mutable(field.name(), owner.name()));
            }
            return;
        }
        let Some(ids) = self.ends.get(&id) else { return };
        // Keep the grouped caption when this field releases the
        // restrictions of several possible lenders on the same row.
        let mut parents = normal_facts(row).filter_map(|edge| {
            let Fact::BorrowEnd { loan, .. } = edge.fact else { return None };
            (field_end(edge) && self.loan(loan).is_some_and(|info| info.kind == "mut")).then_some(loan)
        });
        if let Some(first) = parents.next() {
            if parents.any(|loan| loan != first) { return; }
        }
        let ends_here = |loan| self.reference_facts.ends(loan).any(|end| end.release && end.row == row.line && field_end(end.fact));
        if ids.iter().any(|&loan| self.loan(loan).is_some_and(|child| child.kind == "shared"
            && child.made_through.iter().copied().any(of_owner)) && ends_here(loan))
        {
            let name = styled_name_html(field.name());
            layout.holder_handoff_titles.entry(id).or_insert_with(|| format!("{name}'s immutable borrow ends"));
        } else if ids.iter().copied().any(|loan| of_owner(loan) && ends_here(loan)) {
            let field = styled_name_html(field.name());
            let owner = styled_name_html(owner.name());
            layout.holder_handoff_titles.entry(id).or_insert_with(|| format!(
                "{field} stops using its shared reference. The original mutable borrow of {owner} ends."));
        }
    }

    fn destructor_before_release(
        &self,
        drop: &E,
        end: &E,
        drop_at: Option<Point>,
        end_at: Option<Point>,
    ) -> Option<String> {
        let E::OwnerDropAtReassign { ro, .. } = drop else { return None };
        let field = endpoints(end).0.extract_rap()?;
        let (drop_at, end_at) = (drop_at?, end_at?);
        if !self.field_overwrite_ends.contains(&end.get_id())
            || self.storage_of(field.name()) != ro.name()
            || end_at.2 != BEFORE_STORE
            || !self.earlier(drop_at, end_at)
        {
            return None;
        }
        let block = self.body.basic_blocks.reverse_postorder()[drop_at.0];
        let TerminatorKind::Drop { place, .. } = &self.body.basic_blocks[block].terminator().kind else {
            return None;
        };
        let adt = place.ty(&self.body.local_decls, self.tcx).ty.ty_adt_def()?;
        adt.has_dtor(self.tcx).then(|| ro.name().clone())
    }

    /// Both arrows must end on the same MIR edge, where the reborrow
    /// through this parent is released and no competing loan survives.
    fn restores_before_end(&self, child: &E, parent: &E, row: &Row, child_at: Option<Point>, parent_at: Option<Point>) -> bool {
        let (holder, through) = endpoints(child);
        let Some(r) = through.extract_rap().filter(|r| r.is_mutref()) else { return false };
        let Some(h) = place(holder) else { return false };
        let mut restored = BTreeSet::new();
        let mut child_points = BTreeSet::new();
        let mut ends = BTreeSet::new();
        for e in &row.facts {
            let Fact::BorrowEnd { loan, .. } = e.fact else { continue };
            let (Some(l), Some(succ)) = (self.loan(loan), e.occurrence.successor) else { continue };
            let at = fact_point(e);
            if child_at.is_none_or(|p| p == at) && l.through.as_ref() == Some(r.name()) && names_lender(through, l)
                && (l.direct_holders.contains(&h) || l.via_call.contains(&h) || l.holders.contains(&h))
                && self.ends.get(&child.get_id()).is_none_or(|ids| ids.contains(&loan)) {
                child_points.insert(at);
                if self.facts.restored_reborrows.contains(&(e.location, succ, loan)) {
                    restored.extend(l.made_through.iter().map(|original| (e.location, succ, *original)));
                }
            }
            if parent_at.is_none_or(|p| p == at) && l.direct_holders.contains(r.name())
                && names_lender(endpoints(parent).1, l)
                && self.ends.get(&parent.get_id()).is_none_or(|ids| ids.contains(&loan)) {
                ends.insert((e.location, succ, loan));
            }
        }
        // An event without an assigned point or loan cannot select one
        // of several distinct releases of the same displayed place.
        (child_at.is_some() || self.ends.contains_key(&child.get_id()) || child_points.len() == 1)
            && !ends.is_empty() && ends.is_subset(&restored)
    }

    fn shadowed_borrow_lender(&self, ev: &E) -> Option<String> {
        let (E::MutableBorrow { from, to, via: None, .. } | E::StaticBorrow { from, to, via: None, .. }) = ev else {
            return None;
        };
        let span = self.spans.get(&ev.get_id())?;
        let holder = place(to)?;
        let mut loans = self.facts.loans.iter().filter(|loan| loan.runs
            && loan.direct_holders.contains(&holder) && names_lender(from, loan)
            && loan.issue.is_some_and(|at| span.contains(self.body.source_info(at).span))
            && self.facts.columns.iter().any(|c| c.name == loan.lender));
        let loan = loans.next()?;
        if loans.next().is_some() { return None; }
        let at = loan.issue?;
        let stmt = self.body.basic_blocks[at.block].statements.get(at.statement_index)?;
        let rustc_middle::mir::StatementKind::Assign(assignment) = &stmt.kind else { return None };
        let rustc_middle::mir::Rvalue::Ref(_, _, borrowed) = &assignment.1 else { return None };
        // The display distinguishes shadowed bindings by giving them a
        // different label from the MIR debug name for that same local.
        let shadowed = self.facts.bindings.locals.get(&borrowed.local).is_some_and(|label| {
            self.body.var_debug_info.iter().any(|var| matches!(var.value,
                rustc_middle::mir::VarDebugInfoContents::Place(p) if p.as_local() == Some(borrowed.local))
                && var.name.as_str() != label)
        });
        shadowed.then(|| loan.lender.clone())
    }

    /// Moving an aggregate consumes its reference fields at that instruction.
    /// A field's HoldEnd belongs on the move even if other arrows on this
    /// source row cause the renderer to insert additional drawing rows.
    fn field_handoff(&self, moved: &E, end: &E, point: Option<Point>, row: &Row) -> Option<Location> {
        let E::Move { from: ResourceTy::Value(parent), .. } = moved else { return None };
        let E::RefDie { from: ResourceTy::Value(field), .. } = end else { return None };
        let local = parent.owner_local()?;
        if !field.is_member() || field.get_owner() != *parent.hash() { return None; }
        let ids = self.ends.get(&end.get_id())?;
        normal_facts(row).find(|m| matches!(&m.fact, Fact::Move { path, .. } if path == parent.name())
            && m.place_local == Some(local) && Some(fact_point(m)) == point
            && normal_facts(row).any(|e| matches!(e.fact, Fact::HoldEnd { loan, .. } if ids.contains(&loan))
                && e.occurrence.at == m.occurrence.at && e.end_places.iter().any(|p|
                    p.local == local.index() && !p.projection.is_empty() && &p.name == field.name()))).map(|e| e.location)
    }

    /// An aggregate transfer can end the source's use of the references
    /// it carries, while their loans continue past that instruction.
    fn aggregate_transfer_continuation(&self, event: &E) -> Option<String> {
        use crate::facts::schema::{Occurrence, TransientPlace};
        use crate::svg_generator::hover_messages as hover;
        use rustc_middle::mir::Operand;
        use rustc_middle::ty::TyKind;

        let (E::Move { from: ResourceTy::Value(holder), to: ResourceTy::Value(receiver), .. }
            | E::Copy { from: ResourceTy::Value(holder), to: ResourceTy::Value(receiver), .. }) = event else { return None };
        let span = *self.spans.get(&event.get_id())?;
        let exact = self.facts.value_flow.read(span).is_some_and(|read| read.exact);
        for site in self.facts.value_flow.read_sites(span) {
            let at = site.at;
            let Some(statement) = self.body[at.block].statements.get(at.statement_index) else { continue };
            let StatementKind::Assign(assign) = &statement.kind else { continue };
            let place = match (&assign.1, event) {
                (Rvalue::Use(Operand::Copy(place)), E::Copy { .. }) | (Rvalue::Use(Operand::Move(place)), E::Move { .. }) => *place,
                _ => continue,
            };
            if holder.owner_local().map_or(!holder.is_member(), |local| local != place.local)
                || holder.is_member() == place.projection.is_empty()
                || receiver.is_member()
                || exact && assign.0.as_local() != receiver.owner_local()
                || !matches!(place.ty(&self.body.local_decls, self.tcx).ty.kind(),
                    TyKind::Adt(..) | TyKind::Tuple(..) | TyKind::Array(..))
            {
                continue;
            }
            let source = TransientPlace::new(self.tcx, place);
            let edge = Occurrence { at, exit: None, successor: Some(at.successor_within_block()) };
            let loans = self.reference_facts.loans_outliving_place(self.facts, edge, source.local.index(), &source.projection);
            if !loans.possible.is_empty() {
                return Some(if exact { hover::continuing_loans(self.facts, &loans, false) }
                    else { hover::POSSIBLY_CONTINUING_LOANS.to_owned() });
            }
        }
        None
    }

    /// A call consumes the moved argument before its return initializes the
    /// result. The operand and result can have different source lines. On a
    /// single line, reserve distinct drawing rows for the two instructions.
    fn order_call_handoff(&self, events: &mut [(usize, E)], map: &mut BTreeMap<usize, Vec<E>>, layout: &mut RowLayout,
                          moved: usize, at: Location) {
        use rustc_middle::mir::{Operand, Rvalue, StatementKind};
        let bb = &self.body[at.block];
        let Some(st) = bb.statements.get(at.statement_index) else { return };
        let StatementKind::Assign(pair) = &st.kind else { return };
        let Rvalue::Use(Operand::Move(_)) = pair.1 else { return };
        let term = bb.terminator();
        let TerminatorKind::Call { args, destination, target: Some(_), .. } = &term.kind else { return };
        let Some(local) = destination.as_local() else { return };
        if at.statement_index + 1 != bb.statements.len()
            || !args.iter().any(|arg| matches!(arg.node, Operand::Move(place) if place == pair.0))
            || term.source_info.span.from_expansion() { return; }
        if self.body.basic_blocks.iter().filter(|block|
            matches!(block.terminator().kind, TerminatorKind::Call { destination, .. } if destination.as_local() == Some(local)))
            .count() != 1 { return; }
        let arrives = |e: &E| matches!(e, E::StaticBorrow { to, via: Some(_), .. } | E::MutableBorrow { to, via: Some(_), .. }
            if to.extract_rap().and_then(|r| r.ref_local()) == Some(local));
        let is_field = |e: &E| layout.field_handoffs.get(&e.get_id()) == Some(&moved);
        let mut members = events.iter().enumerate().filter(|(_, (_, e))| e.get_id() == moved || is_field(e) || arrives(e));
        let Some((start, _)) = members.next() else { return };
        let Some((last, _)) = members.last() else { return };
        let group = &mut events[start..=last];
        if !group.iter().any(|(_, e)| arrives(e)) ||
            !group.iter().all(|(_, e)| e.get_id() == moved || is_field(e) || arrives(e)) { return; }
        let &(arg_row, ref operand) = group.iter().find(|(_, e)| e.get_id() == moved).unwrap();
        let operand = operand.clone();
        let result_row = self.tcx.sess.source_map().lookup_char_pos(term.source_info.span.hi()).line;
        if arg_row == result_row && map.get(&arg_row).is_some_and(|arrows|
            arrows.iter().any(|e| e.get_id() != moved && !arrives(e))) { return; }
        for (line, e) in group.iter().filter(|(_, e)| arrives(e)) {
            if !map.get(line).is_some_and(|arrows| arrows.iter().any(|a| a.get_id() == e.get_id())) { return; }
        }
        // The MIR call consumes this whole operand. Its fields leave their
        // slots together, and the reference it returns can have several
        // possible lenders. Keep the two instructions' dots distinct.
        use crate::svg_generator::hover_messages::styled_name_html;
        let E::Move { from, to, .. } = &operand else { return };
        for (_, event) in group.iter() {
            if is_field(event) {
                let (field, _) = endpoints(event);
                layout.holder_handoff_titles.insert(event.get_id(), format!(
                    "{}'s reference moves with {} into the call to {}",
                    styled_name_html(&field.name()), styled_name_html(&from.name()), styled_name_html(&to.name())));
            }
        }
        if let Some(loans) = self.facts.returned_reference_loans.get(&self.body.terminator_loc(at.block)) {
            let candidates: Vec<_> = loans.iter().filter_map(|&id| self.loan(id))
                .filter(|loan| loan.source == "borrow" && loan.whole.contains(&loan.lender)).collect();
            let names: BTreeSet<_> = candidates.iter().map(|loan| styled_name_html(&loan.lender)).collect();
            for (_, event) in group.iter().filter(|(_, e)| arrives(e) && loans.len() > 1) {
                let (source, result) = endpoints(event);
                let Some(loan) = candidates.iter().find(|loan| names_lender(source, loan)
                    && source.extract_rap().and_then(|r| r.owner_local()) == loan.lender_local) else { continue };
                let result = styled_name_html(&result.name());
                let source = styled_name_html(&source.name());
                let known = candidates.len() == loans.len();
                let possible = if known { names.iter().cloned().collect::<Vec<_>>().join(" or ") } else { source.clone() };
                let access = if known && names.len() == 2 && candidates.iter().all(|loan| loan.kind == "mut") {
                    "both unavailable".to_owned()
                } else if loan.kind == "mut" {
                    format!("{source} unavailable")
                } else {
                    format!("{source} shared")
                };
                layout.result_lend_titles.insert(event.get_id(), format!(
                    "{result} may refer to {possible}. Rust keeps {access} until the last use of {result}"));
            }
        }
        group.sort_by_key(|(_, e)| (arrives(e), is_field(e)));
        for (line, e) in group.iter_mut().filter(|(_, e)| arrives(e)) {
            if *line != result_row {
                map.get_mut(line).unwrap().retain(|a| a.get_id() != e.get_id());
                map.entry(result_row).or_default().push(e.clone());
                *line = result_row;
            }
            if arg_row == result_row { layout.call_rows.insert(e.get_id(), (moved, 1)); }
        }
        if arg_row == result_row {
            layout.call_rows.insert(moved, (moved, 0));
            let arrows = map.entry(arg_row).or_default();
            if !arrows.iter().any(|e| e.get_id() == moved) { arrows.insert(0, operand); }
        }
    }

    /// An arm can obtain a shared reference from a call that borrowed an
    /// owner exclusively. The result carries the restriction without
    /// granting write access. Identify its binding at the MIR loan end.
    fn describe_shared_call_result(&self, events: &[(usize, E)], layout: &mut RowLayout) {
        use crate::svg_generator::hover_messages::styled_name_html;
        for (_, end) in events {
            let E::MutableDie { from: ResourceTy::Value(holder), to: ResourceTy::Value(owner),
                still_borrowed_by, .. } = end else { continue };
            let Some(local) = holder.ref_local() else { continue };
            if holder.is_mutref() || !still_borrowed_by.is_empty() { continue; }
            let mut loans = self.facts.loans.iter().filter(|l| {
                l.kind == "mut" && !l.issuance_path.is_empty() && l.lender_local == owner.owner_local()
                    && l.whole.contains(owner.name()) && l.via_call.contains(holder.name())
            });
            let Some(loan) = loans.next() else { continue };
            if loans.next().is_some() || self.ends.get(&end.get_id()).is_some_and(|ids| ids != &[loan.loan]) { continue; }
            let mut edges = self.facts.rows.iter().flat_map(normal_facts)
                .filter(|e| matches!(e.fact, Fact::BorrowEnd { loan: id, .. } if id == loan.loan));
            let Some(edge) = edges.next() else { continue };
            if edges.next().is_some() || !matches!(edge.end_places.as_slice(),
                [p] if p.local == local.index() && p.projection.is_empty()) { continue; }

            // The result may be unused. Only describe a last use when
            // the return edge belongs to a call that used the result,
            // directly or through a reborrow of that local.
            let call = self.body[edge.location.block].terminator();
            let TerminatorKind::Call { args, target: Some(target), .. } = &call.kind else { continue };
            if edge.location != self.body.terminator_loc(edge.location.block)
                || edge.occurrence.successor != Some(target.start_location()) { continue; }
            let through = self.facts.rows.iter().flat_map(normal_facts).any(|e| {
                matches!(e.fact, Fact::BorrowEnd { loan: id, .. } if e.occurrence == edge.occurrence
                    && self.loan(id).is_some_and(|l| l.lender_local == Some(local) && l.through.as_ref() == Some(holder.name())))
            });
            if !through && !args.iter().any(|arg| arg.node.place().and_then(|p| p.as_local()) == Some(local)) { continue; }

            let mut starts = events.iter().filter_map(|(_, e)| match e {
                E::MutableBorrow { from: ResourceTy::Value(source), to: ResourceTy::Value(result),
                    via: Some(_), .. } if source == owner && result == holder => Some(e.get_id()),
                _ => None,
            });
            let Some(start) = starts.next() else { continue };
            if starts.next().is_some() { continue; }
            let owner = styled_name_html(owner.name());
            let holder = styled_name_html(holder.name());
            layout.result_lend_titles.insert(start, format!(
                "{holder} provides shared access. The mutable borrow of {owner} stays live while {holder} is in use"));
            let ended = format!("The mutable borrow of {owner} ends after the last use of {holder}. This borrow no longer restricts access to {owner}");
            layout.holder_handoff_titles.insert(end.get_id(), ended.clone());
            layout.fork_arrow_titles.insert(end.get_id(), ended);
        }
    }

    /// Every matching release at this MIR point must occur on the
    /// route to the use. A switch may end the loan on just its residual edge.
    fn release_before_use(&self, release: &E, row: &Row, a: Point, b: Point) -> bool {
        if !self.earlier(a, b) { return false; }
        let blocks = &self.body.basic_blocks;
        let use_at = Location { block: blocks.reverse_postorder()[b.0], statement_index: b.1 };
        let mut edges = normal_facts(row).filter(|e| self.matches(release, e) && fact_point(e) == a).peekable();
        edges.peek().is_some() && edges.all(|e| e.occurrence.successor.is_some_and(|to| {
            edge_dominates_use(blocks, e.location, to, use_at)
        }))
    }

    /// Carry the ordering pass's compiler boundary to the visual mark.
    /// Distinct successor facts at a common location are ambiguous unless
    /// the arm end already selects one of them.
    fn segment_point(&self, event: &E, row: &Row, straight: bool, layout: &RowLayout) -> Option<SegmentPoint> {
        // A call result or a successful let-else pattern may carry a
        // loan issued before the binding exists. Use the initialization
        // of the MIR destination for the segment after the mark.
        if let E::StaticBorrow { to, via, .. } | E::MutableBorrow { to, via, .. } = event {
            if let Some(local) = to.extract_rap().and_then(ResourceAccessPoint::ref_local) {
                let matched = layout.let_else_success_events.get(&event.get_id());
                let mut stores = normal_facts(row).filter_map(|fact| {
                    let at = fact.occurrence.at;
                    let call_result = via.is_some() && at == self.body.terminator_loc(at.block)
                        && matches!(self.body[at.block].terminator().kind, TerminatorKind::Call { target: Some(_), .. });
                    let pattern_store = matched.is_some_and(|span|
                        span.contains(self.body.source_info(at).span.source_callsite()));
                    (fact.place_local == Some(local) && matches!(fact.fact, Fact::Init { .. })
                        && (call_result || pattern_store))
                        .then_some(at)
                });
                if let Some(at) = stores.next().filter(|_| stores.next().is_none()) {
                    return Some(SegmentPoint::After(at));
                }
            }
        }
        let (rank, statement_index, phase, _) = layout.arm_points.get(&event.get_id()).copied()
            .or_else(|| self.point(event, row, straight))?;
        let block = *self.body.basic_blocks.reverse_postorder().get(rank)?;
        let at = Location { block, statement_index };
        if phase == BEFORE_STORE {
            return Some(SegmentPoint::Before(at));
        }
        if let Some(&point) = layout.segment_points.get(&event.get_id()) {
            return Some(point);
        }
        if matches!(event, E::PassByMutableReference { .. } | E::MutableBorrow { via: Some(_), .. }) {
            let mut calls = normal_facts(row).filter_map(|f| {
                let Fact::Borrow { loan, .. } = f.fact else { return None };
                (f.occurrence.at == at && self.matches(event, f)).then(|| self.activations.get(&loan)).flatten()
            });
            if let Some(&(block, statement_index, _, _)) = calls.next().filter(|_| calls.next().is_none()) {
                let block = *self.body.basic_blocks.reverse_postorder().get(block)?;
                return Some(SegmentPoint::After(Location { block, statement_index }));
            }
        }
        if end(event) {
            let mut successors = normal_facts(row).filter(|f| f.occurrence.at == at && self.matches(event, f))
                .filter_map(|f| f.occurrence.successor);
            if let Some(to) = successors.next() {
                return successors.all(|s| s == to).then_some(SegmentPoint::Edge { from: at, to });
            }
        }
        Some(SegmentPoint::After(at))
    }

    /// A borrow of an aggregate's input is issued before the loan is
    /// installed in the holder. Match the store to both the MIR loan and
    /// the destination place before using its state on the holder column.
    fn holder_store_point(&self, event: &E, point: SegmentPoint) -> Option<HolderStorePoint> {
        use crate::facts::EndPlace;
        let (to, via) = match event {
            E::StaticBorrow { to, via, .. } | E::MutableBorrow { to, via, .. } => (to, via),
            _ => return None,
        };
        let holder = to.extract_rap().filter(|holder| !holder.is_ref() && holder.holds_borrow())?;
        let SegmentPoint::After(at) = point else { return None };
        let loan = self.issues.get(&event.get_id()).and_then(|&id| self.loan(id)).or_else(|| {
            let mut loans = self.facts.loans.iter().filter(|loan| loan.issue == Some(at));
            loans.next().filter(|_| loans.next().is_none())
        })?;
        let is_holder = |place: &EndPlace| ExprVisitor::end_slot_matches(self.facts, place, holder);
        let stored_by_call = via.as_ref().is_some_and(|via|
            via.carrier == crate::svg_generator::data::ViaCarrier::StoredBy);
        let calls = self.facts.call_relationships.calls.iter().filter_map(|call| {
            let effects = call.holders.as_ref()?;
            if stored_by_call {
                effects.stores.iter().any(|store| store.guaranteed && is_holder(&store.destination)
                    && store.loans.contains(&loan.loan)).then_some(call.location)
            } else {
                let result = effects.result.as_ref()?;
                (is_holder(&result.destination) && result.slots.iter().any(|slot| slot.loans.contains(&loan.loan)))
                    .then_some(result.arrival)
            }
        });
        let assignments = loan.holder_stores.iter().filter_map(|store| {
            if stored_by_call || !store.complete { return None; }
            let at = store.occurrence.at;
            let stmt = self.body[at.block].statements.get(at.statement_index)?;
            let StatementKind::Assign(pair) = &stmt.kind else { return None };
            let aggregate = holder.owner_local().filter(|_| !holder.is_member()).is_some_and(|local|
                pair.0.as_local() == Some(local) && local.index() == store.place.local);
            (is_holder(&store.place) || aggregate).then_some(at)
        });
        let mut stores = calls.chain(assignments);
        let store = stores.next()?;
        let point = SegmentPoint::After(store);
        (stores.all(|other| other == store) && self.facts.segment_points.contains_key(&point)).then(|| {
            if stored_by_call { HolderStorePoint::Call(point) } else { HolderStorePoint::Acquisition(point) }
        })
    }

    fn aggregate_move(&self, event: &E) -> Option<(SegmentPoint, usize)> {
        let E::Move { from: ResourceTy::Value(from), .. } = event else { return None };
        if !from.is_member() { return None; }
        let local = from.owner_local()?;
        let span = *self.spans.get(&event.get_id())?;
        let mut sites = self.facts.rows.iter().flat_map(|row| normal_facts(row).filter_map(move |fact| {
            let Fact::Move { path, .. } = &fact.fact else { return None };
            let at = fact.occurrence.at;
            let statement = self.body[at.block].statements.get(at.statement_index)?;
            (fact.place_local == Some(local) && path == from.name() && statement.source_info.span == span
                && matches!(&statement.kind, rustc_middle::mir::StatementKind::Assign(assign)
                    if matches!(assign.1, rustc_middle::mir::Rvalue::Aggregate(..))))
                .then_some((SegmentPoint::After(at), row.line))
        }));
        let site = sites.next()?;
        sites.all(|other| other == site).then_some(site)
    }

    fn stages_mutable_reference(&self, event: &E, row: &Row) -> bool {
        use rustc_middle::mir::{AggregateKind, Operand, ProjectionElem, Rvalue, StatementKind};
        let E::MutableBorrow { from, to, .. } = event else { return false };
        let Some(destination) = to.extract_rap().and_then(ResourceAccessPoint::ref_local) else { return false };
        let lender = from.extract_rap().and_then(ResourceAccessPoint::owner_local);
        let assignments = normal_facts(row).filter(|f| matches!(f.fact, Fact::Move { .. }))
            .filter_map(|f| self.body[f.location.block].statements.get(f.location.statement_index))
            .filter_map(|stmt| match &stmt.kind {
                StatementKind::Assign(assign) if assign.0.as_local() == Some(destination) => match &assign.1 {
                    Rvalue::Use(Operand::Move(place)) => Some(*place),
                    _ => None,
                },
                _ => None,
            }).collect::<Vec<_>>();
        if assignments.is_empty() { return false; }
        let issue = self.issues.get(&event.get_id());
        normal_facts(row).any(|fact| {
            let Fact::Borrow { loan, kind: "mut", .. } = fact.fact else { return false };
            if !self.facts.issued_operand_loans.contains(&loan) { return false; }
            let data = &self.body[fact.location.block];
            let Some(stmt) = data.statements.get(fact.location.statement_index) else { return false };
            let StatementKind::Assign(borrow) = &stmt.kind else { return false };
            let Rvalue::Ref(_, _, borrowed) = borrow.1 else { return false };
            if !issue.map_or_else(|| lender.is_some_and(|local| borrowed.as_local() == Some(local)), |id| *id == loan) {
                return false;
            }
            data.statements.iter().skip(fact.location.statement_index + 1).any(|stmt| {
                let StatementKind::Assign(assign) = &stmt.kind else { return false };
                let Rvalue::Aggregate(kind, operands) = &assign.1 else { return false };
                matches!(&**kind, AggregateKind::Tuple) && assign.0.projection.is_empty()
                    && assignments.iter().any(|place| {
                        let [ProjectionElem::Field(field, _)] = place.projection.as_slice() else { return false };
                        place.local == assign.0.local
                            && matches!(operands.get(*field), Some(Operand::Move(source)) if *source == borrow.0)
                    })
            })
        })
    }


    /// A borrow or a call can supply a reference before the binding's
    /// actual store, in particular for a pattern extracting a payload.
    fn reference_receipt(&self, event: &E) -> Option<SegmentPoint> {
        let (E::StaticBorrow { to, .. } | E::MutableBorrow { to, .. } | E::Bind { to, .. }
            | E::Copy { to, .. } | E::Move { to, .. }) = event else { return None };
        let local = to.extract_rap()?.ref_local()?;
        let sites = self.facts.rows.iter().flat_map(normal_facts).filter_map(|fact| {
            if fact.place_local != Some(local) || !matches!(fact.fact, Fact::Init { .. }) {
                return None;
            }
            let at = fact.occurrence.at;
            let data = &self.body[at.block];
            let destination = match data.statements.get(at.statement_index).map(|stmt| &stmt.kind) {
                Some(rustc_middle::mir::StatementKind::Assign(a)) => a.0.as_local(),
                None if at == self.body.terminator_loc(at.block) => match data.terminator().kind {
                    TerminatorKind::Call { destination, target: Some(_), .. } => destination.as_local(),
                    _ => None,
                },
                _ => None,
            };
            (destination == Some(local)).then_some(at)
        });
        let mut matched = sites.clone().filter(|&at| {
            let span = self.body.source_info(at).span;
            self.spans.get(&event.get_id()).is_some_and(|source| source.contains(span) || span.contains(*source))
        });
        // A pattern's projected borrow may be anchored to its scrutinee.
        // The compiler local can still identify its only installation.
        let at = if let Some(at) = matched.next() {
            matched.all(|site| site == at).then_some(at)?
        } else {
            let mut sites = sites;
            let at = sites.next()?;
            sites.all(|site| site == at).then_some(at)?
        };
        Some(SegmentPoint::After(at))
    }

    /// The input to an end that names a projected reference slot. Require
    /// the store and release of the same compiler loan and place.
    fn projected_reference_end(&self, event: &E) -> Option<(rustc_middle::mir::Local, SegmentPoint)> {
        let (E::StaticDie { from, .. } | E::MutableDie { from, .. }) = event else { return None };
        let holder = from.extract_rap().filter(|rap| rap.is_ref() && rap.is_member())?;
        let local = holder.scope_local()?;
        let id = event.get_id();
        let mut points = self.ends.get(&id)?.iter().filter_map(|&loan| self.loan(loan)).flat_map(|loan| {
            let mut slots = loan.holder_stores.iter().filter(|store| {
                store.complete && store.place.local == local.index() && store.place.name == *holder.name()
                    && !store.place.projection.is_empty()
            });
            let slot = slots.next().filter(|first| slots.all(|other| first.place == other.place));
            self.reference_facts.ends(loan.loan).filter_map(move |end| {
                let slot = &slot?.place;
                if self.references.ends.get(&id).is_some_and(|known| !known.iter().any(|e| e.key() == end.key())) {
                    return None;
                }
                end.fact.wording_end_places.iter().any(|place| {
                    place.local == slot.local && place.projection == slot.projection
                })
                    .then_some(SegmentPoint::Before(end.fact.occurrence.at))
            })
        });
        let point = points.next()?;
        (points.all(|other| other == point) && self.facts.segment_points.contains_key(&point))
            .then_some((local, point))
    }

    /// Separate dependent call returns that otherwise share one display
    /// row with the intervening use. Each return writes its own MIR local.
    fn stage_reference_results(&self, events: &[(usize, E)], indices: &[usize], row: &Row,
        arrows: &[E], layout: &mut RowLayout) {
        let point_at = |at: Location| -> Option<Point> {
            let rank = self.body.basic_blocks.reverse_postorder().iter().position(|b| *b == at.block)?;
            Some((rank, at.statement_index, 1, 0))
        };
        let results: BTreeMap<_, _> = arrows.iter().filter_map(|event| {
            let at = *layout.reference_results.get(&event.get_id())?;
            Some((point_at(at)?, at))
        }).collect();
        let Some((&first, _)) = results.first_key_value() else { return };
        let Some((&last, _)) = results.last_key_value() else { return };
        if !self.earlier(first, last)
            || !results.keys().zip(results.keys().skip(1)).all(|(&a, &b)| self.earlier(a, b)) {
            return;
        }
        let mut staged = Vec::new();
        for &i in indices {
            let event = &events[i].1;
            let id = event.get_id();
            if let Some(&at) = layout.reference_results.get(&id) {
                if let Some(point) = point_at(at).filter(|point| results.contains_key(point)) {
                    staged.push((point, id, SegmentPoint::After(at)));
                }
                continue;
            }
            if !matches!(event, E::PassByStaticReference { .. } | E::PassByMutableReference { .. } | E::Copy { .. } | E::Move { .. }) {
                continue;
            }
            let Some(point) = self.point(event, row, true) else { continue };
            let Some(from) = endpoints(event).0.extract_rap().and_then(ResourceAccessPoint::ref_local) else { continue };
            let block = self.body.basic_blocks.reverse_postorder()[point.0];
            let at = Location { block, statement_index: point.1 };
            let reads_argument = match event {
                E::PassByStaticReference { .. } | E::PassByMutableReference { .. } =>
                    self.body[block].statements.get(at.statement_index).is_some_and(|stmt|
                        matches!(&stmt.kind, rustc_middle::mir::StatementKind::Assign(a)
                            if matches!(a.1, rustc_middle::mir::Rvalue::Ref(_, _, borrowed) if borrowed.local == from))),
                _ => endpoints(event).1.extract_rap().is_some_and(ResourceAccessPoint::is_fn)
                    && self.transfers.get(&id).is_some_and(|site| site.at == at),
            };
            let earlier_result = results.iter().any(|(&returned, &at)| self.earlier(returned, point)
                && matches!(self.body[at.block].terminator().kind, TerminatorKind::Call { destination, .. } if destination.local == from));
            if reads_argument && earlier_result && self.earlier(point, last) {
                staged.push((point, id, SegmentPoint::After(at)));
            }
        }
        if !staged.iter().any(|(point, _, _)| !results.contains_key(point))
            || arrows.iter().any(|arrow| !staged.iter().any(|(_, id, _)| *id == arrow.get_id())) {
            return;
        }
        staged.sort_by_key(|&(point, _, _)| point);
        let group = staged[0].1;
        let mut previous = None;
        let mut stage = 0;
        for (point, id, boundary) in staged {
            if previous.is_some_and(|before| before != point) { stage += 1; }
            previous = Some(point);
            layout.reference_result_stages.insert(id, (group, stage));
            layout.segment_points.insert(id, boundary);
        }
    }

    /// A retained reborrow can outlive the reference overwritten in its
    /// parent slot. The old holder's end belongs before the replacement.
    fn replaces_ended_reference(&self, end: &E, receive: &E, row: &Row) -> bool {
        let (E::StaticDie { from, to, .. } | E::MutableDie { from, to, .. }) = end else { return false };
        let (E::StaticBorrow { from: lender, to: target, .. } | E::MutableBorrow { from: lender, to: target, .. }) = receive else { return false };
        let Some(local) = from.extract_rap().and_then(ResourceAccessPoint::ref_local) else { return false };
        if target.extract_rap().and_then(ResourceAccessPoint::ref_local) != Some(local) { return false; }
        let old_lender = to.extract_rap().and_then(ResourceAccessPoint::owner_local);
        let new_lender = lender.extract_rap().and_then(ResourceAccessPoint::owner_local);
        let Some((old_lender, new_lender)) = old_lender.zip(new_lender).filter(|(a, b)| a != b) else { return false };
        let mut stores = normal_facts(row).filter(|fact| {
            let Fact::Repoint { old, new, reaching: Some(reaching), .. } = &fact.fact else { return false };
            let ([prior], [replacement]) = (reaching.as_slice(), new.as_slice()) else { return false };
            let at = fact.occurrence.at;
            let Some(statement) = self.body[at.block].statements.get(at.statement_index) else { return false };
            matches!(&statement.kind, rustc_middle::mir::StatementKind::Assign(a)
                if a.0.as_local() == Some(local)) && old.is_empty()
                && self.ends.get(&end.get_id()).is_none_or(|ids| ids.as_slice() == [*prior])
                && self.loan(*prior).is_some_and(|l| l.lender_local == Some(old_lender))
                && self.loan(*replacement).is_some_and(|l| l.lender_local == Some(new_lender)
                    && l.issue.is_some_and(|at| self.spans.get(&receive.get_id())
                        .is_some_and(|span| span.contains(self.body.source_info(at).span))))
        });
        stores.next().is_some() && stores.next().is_none()
    }

    fn order_list(&self, events: &mut [(usize, E)], map: &mut BTreeMap<usize, Vec<E>>, layout: &mut RowLayout,
        dead: bool, top_level: bool, arm_source: Option<crate::facts::SourceArm>,
    ) {
        let mut let_else_forks = BTreeMap::new();
        for (_, event) in events.iter() {
            let id = event.get_id();
            if let E::Branch { join_id: Some(source), split_point, merge_point, .. } = event {
                // A separate failure block already leaves a row for
                // the success effects at its join.
                if split_point == merge_point && self.let_else_branches.contains(&id) {
                    let_else_forks.insert(self.tcx.hir_span(*source), id);
                }
            }
            let Some(&fork) = layout.let_else_success_events.get(&id).and_then(|span| let_else_forks.get(span))
                else { continue; };
            let payload = match event {
                E::Move { from: ResourceTy::Value(from), to: ResourceTy::Value(to), .. } =>
                    from.owner_local().zip(to.owner_local()).and_then(|(source, target)|
                        crate::facts::variant_pattern_move(self.tcx, self.body, &self.facts.bindings, source, target)
                            .map(|payload| (from, to, payload))),
                _ => None,
            };
            // A top-level payload move from the scrutinee column can
            // otherwise put its destination on the failure row. Field
            // transfers already have their own partial-move layout.
            if top_level && !payload.as_ref().is_some_and(|(from, _, _)| !from.is_member()) {
                continue;
            }
            layout.let_else_success_forks.insert(id, fork);
            if let Some((from, to, payload)) = payload {
                use crate::svg_generator::hover_messages::{projected_place_html, state_unnamed_part, styled_name_html};
                let payload = projected_place_html(&payload);
                let noun = if to.drops_nothing() { "the value" } else { "the resource" };
                let target = styled_name_html(to.name());
                let partial = state_unnamed_part(from.name(), false);
                layout.aggregate_titles.entry(id).or_insert_with(|| {
                    format!("The pattern moves {payload} into {target}. {target} acquires ownership of {noun}. {partial}.")
                });
            }
        }
        // An arm-entry release can be displayed on the same source row
        // as the first use of the lender and a nested fork. Use the
        // selected successor, so releases on a different arm stay put.
        for i in 1..events.len() {
            let (row, event) = &events[i];
            let Some(arm_source) = arm_source else { break; };
            if !end(event) { continue; }
            let id = event.get_id();
            let enters = |edge: &crate::facts::Occurrence| self.facts.entered(edge.at, edge.successor) == Some(arm_source);
            let is_entry = |boundary: &crate::facts::repoints::Boundary<'_>| boundary.release
                && boundary.fact.drop_route == DropRoute::Normal && enters(&boundary.fact.occurrence);
            let recorded = layout.arm_end_occurrences.get(&id).copied();
            let boundary = match self.references.ends.get(&id).map(Vec::as_slice) {
                Some([boundary]) if is_entry(boundary)
                    && recorded.is_none_or(|edge| edge == boundary.fact.occurrence) => Some(boundary.fact),
                Some(_) => continue,
                None if recorded.is_some() => None,
                None if matches!(event, E::RefDie { .. }) => continue,
                None => {
                    let Some([loan]) = self.ends.get(&id).map(Vec::as_slice) else { continue; };
                    let mut entries = self.reference_facts.ends(*loan).filter(is_entry);
                    entries.next().filter(|_| entries.next().is_none()).map(|boundary| boundary.fact)
                }
            };
            let Some(edge) = recorded.or_else(|| boundary.map(|fact| fact.occurrence)).filter(enters)
                else { continue; };
            let Some(next) = edge.successor else { continue; };
            let blocks = &self.body.basic_blocks;
            let dom = blocks.dominators();
            // A false edge from another pattern keeps borrow checking
            // conservative. It cannot execute the wildcard's first use.
            if blocks.predecessors()[next.block].iter().any(|&pred| {
                pred != edge.at.block && !dom.dominates(next.block, pred)
                    && crate::facts::real_successor_blocks(self.body, pred).contains(&next.block)
            }) { continue; }
            // The placement pass may already have put the parent at the
            // arm header. Keep that exact release with its reborrow when
            // both end on the incoming edge, so the reborrow's arrow
            // still lands on the parent's live column.
            let parent = self.references.ends.get(&id).and_then(|ends| {
                let [child] = ends.as_slice() else { return None; };
                let parent = self.facts.definite_reborrow_sources.get(&child.loan)?;
                let mut matches = events[..i].iter().enumerate().filter(|(_, (parent_row, prior))| {
                    let parent_id = prior.get_id();
                    parent_row < row && gives_back_to(event, prior)
                        && self.ends.get(&parent_id).is_some_and(|loans| loans.as_slice() == [*parent])
                        && layout.arm_end_occurrences.get(&parent_id) == Some(&edge)
                        && self.references.ends.get(&parent_id).is_some_and(|ends|
                            matches!(ends.as_slice(), [end] if end.loan == *parent && is_entry(end)
                                && end.fact.occurrence == edge))
                        && !map.get(parent_row).is_some_and(|arrows| arrows.iter().any(|arrow| arrow.get_id() == parent_id))
                });
                matches.next().filter(|_| matches.next().is_none()).map(|(j, _)| j)
            });
            let reaches = |at| next.dominates(at, dom);
            let mut before = i;
            let mut fork = None;
            for j in (0..i).rev() {
                let (prior_row, prior) = &events[j];
                if prior_row != row { break; }
                if let E::Branch { id, join_id: Some(source), .. } = prior {
                    let tests = self.facts.tests_of(*source);
                    if tests.is_empty() || !tests.into_iter().all(reaches) { break; }
                    fork = Some(*id);
                    before = j;
                } else if (related(event, prior) || parent.is_some_and(|p| related(&events[p].1, prior)))
                    && self.facts.rows.iter().find(|r| r.line == *row)
                    .and_then(|r| self.use_point(prior, r).or_else(|| self.point(prior, r, false)))
                    .is_some_and(|(rank, statement_index, ..)| {
                        reaches(Location { block: blocks.reverse_postorder()[rank], statement_index })
                    })
                {
                    before = j;
                }
            }
            if before < i && !layout.arm_end_occurrences.contains_key(&id) {
                if let Some(fact) = boundary {
                    layout.record_arm_point(id, fact);
                }
            }
            if before < i {
                layout.arm_entry_releases.insert(id);
            }
            if let Some(fork) = fork {
                layout.end_before_fork.insert(id, fork);
            }
            if let Some(parent) = parent.filter(|&p| before < i && events[p + 1..before].iter()
                .all(|(_, prior)| !related(&events[p].1, prior) && !related(event, prior))) {
                let parent_id = events[parent].1.get_id();
                if let Some(fork) = fork {
                    layout.end_before_fork.insert(parent_id, fork);
                }
                layout.arm_entry_releases.insert(parent_id);
                layout.end_order.insert((id, parent_id));
                let row = *row;
                events[parent..before].rotate_left(1);
                events[before - 1].0 = row;
                events[before - 1..=i].rotate_right(1);
            } else {
                events[before..=i].rotate_right(1);
            }
        }
        for (line, e) in events.iter() {
            if let E::GoOutOfScope { ro, early: None, .. } = e {
                if let Some(local) = ro.ref_local() {
                    if self.facts.rows.iter().any(|r| r.line == *line && normal_facts(r).any(|e|
                        e.place_local == Some(local) && matches!(e.fact, Fact::ScopeEnd { .. }))) {
                        layout.scope_end_ids.insert(e.get_id());
                    }
                }
            }
        }
        // A repoint can move the previous loan's end to an earlier
        // statement. Replay it before a subsequent use of its lender
        // when their MIR points establish that order on this leg.
        for i in 1..events.len() {
            let (end_row, release) = &events[i];
            if !end(release) || !self.ends.contains_key(&release.get_id()) { continue; }
            let Some(row) = self.facts.rows.iter().find(|r| r.line == *end_row) else { continue };
            let mut before = i;
            for j in (0..i).rev() {
                let (use_row, usage) = &events[j];
                if use_row <= end_row || matches!(usage, E::Branch { .. }) { break; }
                if !related(release, usage) { continue; }
                let Some(next) = self.facts.rows.iter().find(|r| r.line == *use_row) else { continue };
                if self.point(release, row, true).zip(self.point(usage, next, true))
                    .is_some_and(|(a, b)| self.release_before_use(release, row, a, b)) {
                    before = j;
                }
            }
            events[before..=i].rotate_right(1);
        }
        let mut lines: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, (line, ev)) in events.iter_mut().enumerate() {
            // Only a release at the binding statement needs its success
            // qualifier. A later use can share the same printed line.
            if end(ev) {
                let span = endpoints(ev).0.extract_rap().and_then(|holder| layout.let_else_span(holder));
                if let Some(span) = span.filter(|span| self.references.ends.get(&ev.get_id()).is_some_and(|ends| {
                    !ends.is_empty() && ends.iter().all(|e| {
                        span.contains(self.body.source_info(e.fact.occurrence.at).span.source_callsite())
                    })
                })) {
                    layout.let_else_success_events.insert(ev.get_id(), span);
                }
            }
            // The whole row can be unreachable even without a drawn leg
            // (for example after a loop with no executing break edge).
            // A scope dot already has its own MIR boundary occurrence.
            let dead = dead || layout.unreachable_events.contains(&ev.get_id());
            if dead || !matches!(ev, E::GoOutOfScope { .. }) && self.facts.dead_lines.contains(line) {
                layout.unreachable_events.insert(ev.get_id());
            }
            if let E::Branch { branches, id, .. } = ev {
                for (index, arm) in branches.iter_mut().enumerate() {
                    let unreachable = dead || arm.source.is_some_and(|source| {
                        self.facts.dead_arms.get(&source.branch).is_some_and(|arms| arms.contains(&source.index))
                    });
                    if unreachable { layout.unreachable_arms.insert((*id, index)); }
                    self.describe_shared_call_result(&arm.e_data, layout);
                    self.order_list(&mut arm.e_data, &mut arm.line_map, layout, unreachable, false, arm.source);
                }
            }
            if let Some(lender) = self.shadowed_borrow_lender(ev) {
                layout.shadowed_borrow_lenders.insert(ev.get_id(), lender);
            }
            if let Some(clause) = self.aggregate_transfer_continuation(ev) {
                layout.aggregate_transfer_continuations.insert(ev.get_id(), clause);
            }
            lines.entry(*line).or_default().push(i);
        }
        let mut handoffs = BTreeMap::new();
        for (line, indices) in lines {
            for &i in &indices {
                let event = &events[i].1;
                self.note_field_call_return(event, layout);
                self.describe_call_field_arrival(event, layout);
                if end(event) {
                    self.describe_holder_end(event, indices.iter().map(|&i| &events[i].1), layout);
                    if let Some(input) = self.projected_reference_end(event) {
                        layout.projected_reference_ends.insert(event.get_id(), input);
                    }
                }
                if let Some(point) = self.reference_receipt(event) {
                    layout.reference_receipts.insert(event.get_id(), point);
                }
                if let Some(call) = self.transient_member_borrow(event).or_else(|| self.named_member_release(event)) {
                    layout.member_borrows.insert(event.get_id(), call);
                }
                if let Some(site) = self.aggregate_move(event).filter(|(point, row)|
                    *row > line && self.facts.segment_points.contains_key(point))
                {
                    layout.aggregate_moves.insert(event.get_id(), site);
                }
            }
            let Some(row) = self.facts.rows.iter().find(|r| r.line == line) else {
                continue;
            };
            for &i in &indices {
                let event = &events[i].1;
                self.describe_shared_field(event, row, layout);
                self.note_copied_call_sharers(event, row, layout);
                if let Some(source) = self.multiline_call_release(event, row) {
                    layout.call_release_rows.insert(event.get_id(), source);
                }
                if self.stages_mutable_reference(event, row) {
                    layout.staged_mutable_references.insert(event.get_id());
                }
                if let E::StaticBorrow { via: Some(via), .. } = event {
                    if via.tie.tied.len() == 2 && via.tie.returns_alternatives
                        && via.carrier == crate::svg_generator::data::ViaCarrier::Reference
                    {
                        layout.alternative_reference_results.insert(event.get_id());
                    }
                }
                if let E::MutableBorrow { to, via: Some(_), .. } = event {
                    if to.extract_rap().and_then(ResourceAccessPoint::ref_local).is_some_and(|local|
                        self.body.local_decls[local].ty.ref_mutability().is_some_and(|mutability| mutability.is_not()))
                        && normal_facts(row).any(|f| matches!(f.fact, Fact::Borrow { kind: "mut", .. })
                            && self.matches(event, f))
                    {
                        layout.shared_results_from_mutable.insert(event.get_id());
                    }
                }
            }
            let straight_line = !indices.iter().any(|&i| matches!(events[i].1, E::Branch { .. }));
            if !self.facts.segment_points.is_empty() {
                for &i in &indices {
                    let event = &events[i].1;
                    if let Some(point) = self.segment_point(event, row, straight_line, layout)
                        .filter(|p| self.facts.segment_points.contains_key(p))
                    {
                        layout.segment_points.insert(event.get_id(), point);
                        if let Some(store) = self.holder_store_point(event, point) {
                            layout.holder_store_points.insert(event.get_id(), store);
                        }
                        if let SegmentPoint::Edge { from, .. } = point {
                            if matches!(event, E::StaticDie { .. }) && self.body[from.block].statements.get(from.statement_index)
                                .is_some_and(|stmt| matches!(&stmt.kind, StatementKind::Assign(assign)
                                    if matches!(assign.1, Rvalue::Use(rustc_middle::mir::Operand::Copy(place))
                                        if !place.projection.is_empty() && place.projection.iter()
                                            .all(|part| matches!(part, rustc_middle::mir::ProjectionElem::Field(..))))))
                            {
                                layout.field_release_owner.insert(event.get_id());
                            }
                        }
                    }
                }
            }
            if top_level && straight_line {
                if let Some(arrows) = map.get(&line) {
                    self.stage_reference_results(events, &indices, row, arrows, layout);
                }
            }
            if indices.len() < 2 {
                continue;
            }
            let has_boundary =
                indices.iter().any(|&i| end(&events[i].1) || matches!(events[i].1, E::OwnerDropAtReassign { .. })
                    || matches!(&events[i].1, E::GoOutOfScope { ro, .. } if self.facts.bindings.columns.get(ro.name()).is_some_and(|ls| ls.len() > 1)));
            let exact = |e: &E| self.transfers.get(&e.get_id()).is_some_and(|site| site.row == line);
            let has_repoint = normal_facts(row).any(|f| matches!(f.fact, Fact::Repoint { .. }));
            let has_activation = normal_facts(row).any(|f| matches!(f.fact, Fact::Borrow{loan,..} if self.activations.contains_key(&loan)));
            let ordinary_transfers = !has_boundary && !has_repoint && !has_activation
                && indices.iter().filter(|&&i| exact(&events[i].1)).take(2).count() == 2;
            if !has_boundary && !ordinary_transfers && !has_repoint && !has_activation
            {
                continue;
            }
            self.order_shared_releases(&indices, events, row, map, layout);
            self.order_stores(&indices, events, layout);
            // Several generations can end on distinct calls on one
            // source row. Stage them only if the whole row has a
            // compiler order on this execution path.
            if let Some(group) = indices.iter().map(|&i| events[i].1.get_id()).find(|id| layout.generation_ends.contains_key(id)) {
                self.order_generations(&indices, events, row, straight_line, group, layout);
            }
            for &i in &indices {
                self.annotate(&mut events[i].1, row, layout);
                if let Some(arrow) =
                    map.get_mut(&line).and_then(|m| m.iter_mut().find(|e| e.get_id() == events[i].1.get_id()))
                {
                    if std::mem::discriminant(arrow) != std::mem::discriminant(&events[i].1) {
                        *arrow = events[i].1.clone();
                    }
                }
            }
            // The walk's ordinary events already have evaluation order.
            // Insert each borrow boundary relative to the MIR effects on
            // its columns. An unrelated column or an unlocated event keeps
            // its position unless a proven dependency requires moving it.
            let placed_ends: Vec<_> = indices.iter().map(|&i| &events[i].1).filter(|event|
                matches!(event, E::MutableDie { still_borrowed_by, .. } if still_borrowed_by.is_empty())
                    && layout.arm_end_occurrences.contains_key(&event.get_id())).collect();
            let points: Vec<_> = indices
                .iter()
                .map(|&i| {
                    layout
                        .arm_points
                        .get(&events[i].1.get_id())
                        .copied()
                        .or_else(|| self.point(&events[i].1, row, straight_line))
                        .or_else(|| {
                            let event = &events[i].1;
                            placed_ends.iter().any(|release| related(release, event))
                                .then(|| self.use_point(event, row)).flatten()
                        })
                })
                .collect();
            let mut dependencies = BTreeSet::new();
            for (i, &idx) in indices.iter().enumerate() {
                let a = &events[idx].1;
                self.distinguish_field_writes(a, row, layout);
                for (j, &other) in indices.iter().enumerate().filter(|(j, _)| *j != i) {
                    let b = &events[other].1;
                    let ids = (a.get_id(), b.get_id());
                    if self.replaces_ended_reference(a, b, row) {
                        layout.projected.insert(ids);
                    }
                    if let Some(owner) = self.destructor_before_release(a, b, points[i], points[j]) {
                        layout.after_destructor.insert(ids.1, owner);
                    }
                    if points[i].zip(points[j]).is_some_and(|(x, y)| x.2 >= 0 && y.2 >= 0 && self.earlier(x, y)) {
                        layout.before.insert(ids);
                    }
                    if let Some(at) = self.field_handoff(a, b, points[i], row) {
                        layout.field_handoffs.insert(b.get_id(), a.get_id());
                        handoffs.insert(a.get_id(), at);
                    }
                    if gives_back_to(a, b) && self.restores_before_end(a, b, row, points[i], points[j]) {
                        layout.restored.insert(ids);
                    }
                    if end(a) && end(b) && points[i].is_some() && points[i] == points[j] && gives_back_to(a, b) {
                        layout.same_dot.entry(ids.1).or_default().push(ids.0);
                    }
                    let (from, to) = endpoints(a);
                    let (later_from, later_to) = endpoints(b);
                    let caller = matches!(to, ResourceTy::Caller) && matches!(later_to, ResourceTy::Caller);
                    let call_source = |source: &ResourceTy| source.extract_rap().is_some_and(|r| r.is_fn());
                    let same_local = match (to, later_from) {
                        (ResourceTy::Value(to), ResourceTy::Value(from)) =>
                            to.is_copy_owner() && to.owner_local().is_some() && to.owner_local() == from.owner_local(),
                        _ => false,
                    };
                    let exact_order = ordinary_transfers && exact(a) && exact(b) && (related(a, b) || caller)
                        && points[i].zip(points[j]).is_some_and(|(x, y)| self.earlier(x, y));
                    if exact_order {
                        layout.transfer_order.insert(ids);
                        if (caller && (call_source(from) || call_source(later_from)))
                            || (same_local && call_source(from) && call_source(later_to))
                        {
                            layout.transfer_stack.extend([ids.0, ids.1]);
                        }
                    }
                    if exact_order || layout.shared_release_order.contains(&ids) || layout.end_order.contains(&ids)
                        || self.release_before_residual(a, b, layout)
                        || self.before(a, b, points[i], points[j], row) {
                        dependencies.insert(ids);
                        layout.dependencies.insert(ids);
                        if end(a) && end(b) {
                            layout.end_order.insert(ids);
                        }
                    }
                }
            }
            let ordered = dependency_order(indices.len(), |i, j| {
                dependencies.contains(&(events[indices[i]].1.get_id(), events[indices[j]].1.get_id()))
            });
            if let Some(arrows) = map.get_mut(&line) {
                let order = dependency_order(arrows.len(), |i, j| {
                    !(end(&arrows[i]) && end(&arrows[j]))
                        && dependencies.contains(&(arrows[i].get_id(), arrows[j].get_id()))
                });
                if order.iter().copied().ne(0..order.len()) {
                    *arrows = order.iter().map(|&i| arrows[i].clone()).collect();
                }
            }
            if ordered.iter().copied().eq(0..ordered.len()) {
                continue;
            }
            let values: Vec<_> = ordered.iter().map(|&k| events[indices[k]].1.clone()).collect();
            for (&i, ev) in indices.iter().zip(values) {
                events[i].1 = ev;
            }
        }
        for (id, at) in handoffs { self.order_call_handoff(events, map, layout, id, at); }
    }

    /// A row can depict two releases of the same lender. Use their
    /// compiler edges to decide whether a borrow survives the first one.
    fn order_shared_releases(
        &self, indices: &[usize], events: &mut [(usize, E)], row: &Row,
        map: &mut BTreeMap<usize, Vec<E>>, layout: &mut RowLayout,
    ) {
        use crate::facts::repoints::precedes;
        let shared = |i: usize| {
            let E::StaticDie { from: ResourceTy::Value(holder), to: ResourceTy::Value(lender), id, .. } = &events[i].1
                else { return None; };
            let (local, owner) = (holder.ref_local()?, lender.owner_local()?);
            if holder.is_member() || lender.is_member() || holder == lender { return None; }
            let [loan] = self.ends.get(id)?.as_slice() else { return None; };
            let (issued, borrow) = self.body_borrow(*loan)?;
            if borrow != owner { return None; }
            let placed = layout.arm_end_occurrences.get(id);
            let ends: Vec<_> = self.reference_facts.ends(*loan).filter(|end| end.release
                && end.fact.drop_route == DropRoute::Normal
                && placed.map_or(end.row == row.line, |edge| end.fact.occurrence == *edge)
                && matches!(end.fact.end_places.as_slice(), [p] if p.local == local.index() && p.projection.is_empty()))
                .collect();
            (!ends.is_empty()).then_some((*id, *loan, issued, owner, local, ends))
        };
        let shared: Vec<_> = indices.iter().filter_map(|&i| shared(i).map(|e| (i, e))).collect();
        let remaining = |loan, end: &Ev| self.facts.shared_after_release.get(&(loan, end.occurrence));
        for (i, (early, loan, issue, owner, holder, ends)) in &shared {
            for (j, (late, other, other_issue, other_owner, next_holder, later)) in &shared {
                if loan == other || owner != other_owner || holder == next_holder { continue; }
                if let ([a], [b]) = (ends.as_slice(), later.as_slice()) {
                    if a.fact.occurrence == b.fact.occurrence {
                        // A single edge has no intermediate state. Use
                        // borrow issuance (MIR order) to order the marks.
                        if (issue, loan) < (other_issue, other) {
                            layout.end_order.insert((*early, *late));
                        }
                        if let Some(names) = remaining(*loan, a.fact) {
                            let E::StaticDie { still_borrowed_by, .. } = &mut events[*i].1 else { unreachable!() };
                            *still_borrowed_by = names.iter().map(|p| p.name.clone()).collect();
                            layout.checked_shared_ends.insert(*early);
                        }
                        continue;
                    }
                }
                // This stack has two stages. Three releases of this
                // lender would need a separate row for each live interval.
                if shared.iter().filter(|(_, (_, _, _, other, _, _))| other == owner).count() != 2 { continue; }
                let mut pairs = ends.iter().flat_map(|a| later.iter().filter_map(|b| {
                    (precedes(self.body, a.fact, b.fact) && remaining(*loan, a.fact).is_some_and(|names|
                        names.iter().any(|p| p.local == next_holder.index() && p.projection.is_empty())))
                        .then_some((a.fact, b.fact))
                }));
                let Some((first, last)) = pairs.next().filter(|_| pairs.next().is_none()) else { continue; };
                let both_placed = layout.has_arm_point(*early) && layout.has_arm_point(*late);
                let listed = |id| map.get(&row.line).is_some_and(|es| es.iter().any(|e| e.get_id() == id));
                if !(both_placed || listed(*early) && listed(*late)) { continue; }
                let names = remaining(*loan, first).unwrap();
                let E::StaticDie { still_borrowed_by, .. } = &mut events[*i].1 else { unreachable!() };
                *still_borrowed_by = names.iter().map(|p| p.name.clone()).collect();
                layout.checked_shared_ends.insert(*early);
                if let Some(names) = remaining(*other, last) {
                    let E::StaticDie { still_borrowed_by, .. } = &mut events[*j].1 else { unreachable!() };
                    *still_borrowed_by = names.iter().map(|p| p.name.clone()).collect();
                    layout.checked_shared_ends.insert(*late);
                }
                layout.shared_release_order.insert((*early, *late));
                let arrows = map.entry(row.line).or_default();
                for &k in [i, j] {
                    let event = &events[k].1;
                    if let Some(arrow) = arrows.iter_mut().find(|e| e.get_id() == event.get_id()) {
                        *arrow = event.clone();
                    } else {
                        arrows.push(event.clone());
                    }
                }
            }
        }
    }

    fn body_borrow(&self, loan: usize) -> Option<(Point, rustc_middle::mir::Local)> {
        let info = self.loan(loan)?;
        let at = info.issue?;
        let rank = self.body.basic_blocks.reverse_postorder().iter().position(|&block| block == at.block)?;
        Some(((rank, at.statement_index, 0, 0), self.borrowed_place(info)?.as_local()?))
    }

    /// A temporary call or capture loan released on a normal call return.
    /// Match the displayed lend to a single MIR borrow of its local.
    fn multiline_call_release(&self, event: &E, row: &Row) -> Option<CallRelease> {
        let (from, mutable) = match event {
            E::PassByStaticReference { from, stored_in, result_keeps_borrow: false, .. } if stored_in.0.is_none() => (from, false),
            E::PassByMutableReference { from, stored_in, result_keeps_borrow: false, .. } if stored_in.0.is_none() => (from, true),
            _ => return None,
        };
        let local = from.extract_rap()?.scope_local()?;
        let point = self.point(event, row, false)?;
        let mut loans = normal_facts(row).filter_map(|fact| {
            let Fact::Borrow { loan, kind, .. } = fact.fact else { return None };
            if matches!(kind, "mut" | "unique") != mutable
                || (point != fact_point(fact) && self.activations.get(&loan) != Some(&point))
                || self.borrowed_place(self.loan(loan)?)?.as_local() != Some(local)
            {
                return None;
            }
            Some(loan)
        });
        let loan = loans.next().filter(|_| loans.next().is_none())?;
        let mut releases = self.facts.rows.iter().flat_map(|r| {
            normal_facts(r).filter_map(move |fact| {
                if !matches!(fact.fact, Fact::BorrowEnd { loan: id, .. } if id == loan) {
                    return None;
                }
                Some((r.line, fact.occurrence))
            })
        });
        let (source, end) = releases.next().filter(|_| releases.next().is_none())?;
        let call = self.body[end.at.block].terminator();
        let issue = self.body.source_info(self.loan(loan)?.issue?).span;
        match call.kind {
            TerminatorKind::Call { target: Some(next), .. }
                if end.at == self.body.terminator_loc(end.at.block)
                    && end.successor == Some(next.start_location())
                    && call.source_info.span.contains(issue) && source > row.line => Some(CallRelease {
                        source,
                        reserved: self.activations.contains_key(&loan),
                    }),
            _ => None,
        }
    }
}

pub(crate) fn order_body(visitor: &mut ExprVisitor<'_, '_>, facts: &BodyFacts) {
    let layout = &mut visitor.row_layout;
    let stored: BTreeSet<_> = layout.stored_lender_loans.values().flatten().copied().collect();
    layout.projected_loan_places.retain(|_, (loan, _)| stored.contains(loan));
    let order = Order {
        activations: visitor
            .bwf
            .borrow_set
            .location_map()
            .values()
            .enumerate()
            .filter_map(|(index, data)| {
                let rustc_borrowck::consumers::TwoPhaseActivation::ActivatedAt(at) = data.activation_location() else {
                    return None;
                };
                let rank = visitor.mir_body.basic_blocks.reverse_postorder().iter().position(|b| *b == at.block)?;
                Some((index, (rank, at.statement_index, 0, 0)))
            })
            .collect(),
        tcx: visitor.tcx,
        body: visitor.mir_body,
        facts,
        spans: &visitor.event_spans,
        transfers: &visitor.transfer_sites,
        shared_call_sites: &visitor.shared_call_sites,
        call_field_arrivals: &visitor.call_field_arrivals,
        field_overwrite_ends: &visitor.field_overwrite_ends,
        ends: &visitor.end_loans,
        issues: &visitor.aggregate_issues,
        references: &visitor.drawn_references,
        reference_facts: &visitor.reference_effects,
        closure_arrivals: &visitor.closure_result_arrivals,
        let_else_branches: &visitor.let_else_branches,
        arm_bindings: &visitor.arm_bindings,
        raps: &visitor.raps,
    };
    order.place_arm_ends(
        visitor.preprocessed_events,
        visitor.event_line_map,
        visitor.unique_id,
        &mut visitor.row_layout,
    );
    order.across_arms(visitor.preprocessed_events, &mut Vec::new(), &mut visitor.row_layout);
    order.order_list(visitor.preprocessed_events, visitor.event_line_map, &mut visitor.row_layout, false, true, None);
    member_borrow_branches(visitor.preprocessed_events, &visitor.row_layout);
}

/// Give a member with an arm-specific note a leg of its own. The
/// enclosing borrow's column already establishes which fork to use.
fn member_borrow_branches(events: &mut [(usize, E)], layout: &RowLayout) -> Vec<usize> {
    let mut notes = Vec::new();
    for (_, event) in events {
        if let E::Branch { live_vars, branches, .. } = event {
            let calls: BTreeSet<_> = branches.iter_mut().flat_map(|arm| member_borrow_branches(&mut arm.e_data, layout))
                .collect();
            for id in calls {
                let call = &layout.member_borrows[&id];
                if live_vars.contains(&call.parent) {
                    live_vars.extend(call.fields.iter().cloned());
                    notes.push(id);
                }
            }
        } else if layout.member_borrows.contains_key(&event.get_id()) {
            notes.push(event.get_id());
        }
    }
    notes
}

/// Read the independent columns in their existing order, emitting any
/// predecessor before its dependent. All dependencies are strict MIR (or
/// replay) order, so this graph is acyclic.
fn dependency_order(n: usize, before: impl Fn(usize, usize) -> bool) -> Vec<usize> {
    fn visit(i: usize, seen: &mut [bool], out: &mut Vec<usize>, before: &impl Fn(usize, usize) -> bool) {
        if seen[i] {
            return;
        }
        seen[i] = true;
        for j in 0..seen.len() {
            if !seen[j] && before(j, i) {
                visit(j, seen, out, before);
            }
        }
        out.push(i);
    }
    let mut seen = vec![false; n];
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        visit(i, &mut seen, &mut out, &before);
    }
    out
}

fn endpoints(e: &E) -> (&ResourceTy, &ResourceTy) {
    match e {
        E::RefDie { from, to, .. } => (from, to),
        _ => crate::svg_generator::data::ResourceAccessPoint_extract(e),
    }
}

fn gives_back_to(a: &E, b: &E) -> bool {
    matches!(a, E::StaticDie { .. } | E::MutableDie { .. })
        && end(b)
        && endpoints(a).1.extract_rap().is_some_and(|r| Some(r) == endpoints(b).0.extract_rap())
}

fn columns(e: &E) -> [Option<&crate::svg_generator::data::ResourceAccessPoint>; 2] {
    match e {
        E::GoOutOfScope { ro, .. } | E::OwnerDropAtReassign { ro, .. } => [Some(ro), None],
        _ => {
            let (from, to) = endpoints(e);
            [from.extract_rap(), to.extract_rap()]
        }
    }
}

fn related(a: &E, b: &E) -> bool {
    if matches!(a, E::Branch { .. }) || matches!(b, E::Branch { .. }) {
        return true;
    }
    let other = columns(b);
    columns(a).into_iter().flatten().any(|p| other.contains(&Some(p)))
}

/// One side of a field store in its borrowck body. Several call-input
/// loans can describe the same reference reaching this store.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FieldGeneration {
    block: usize,
    statement: usize,
    pub(crate) replaced: bool,
}

/// What the receiver holds when an input and the loan it carries have different access rights.
#[derive(Debug, Clone, Copy)]
pub(crate) enum StoredLoan {
    SharedInput { mutable: bool, binding: bool },
    Carrier { mutable: bool, binding: bool },
    UniqueCapture,
}

/// The normal return of a call that releases a temporary loan.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CallRelease {
    pub source: usize,
    pub reserved: bool,
}

#[derive(Default, Debug)]
pub struct RowLayout {
    pub(crate) temp_drop_flags: BTreeSet<usize>,
    pub(crate) temp_scope_ends: BTreeMap<usize, crate::facts::TempValue>,
    pub(crate) loop_scope_owns: BTreeSet<usize>,
    pub(crate) terminal_scope_points: BTreeMap<usize, SegmentPoint>,
    pub(crate) temp_moves: BTreeMap<usize, crate::svg_generator::data::TempMoveDisplay>,
    /// The scope-ending MIR occurrence selected before rows are shifted or
    /// stacked. Two exits on the same printed line can have different drops.
    pub(crate) scope_ends: BTreeMap<usize, crate::facts::ScopeEnd>,
    /// Explicit exits that bypass the final expression of a labeled block.
    pub(crate) block_tail_bypass_drops: BTreeMap<usize, crate::facts::ScopeDrop>,
    /// Parameter columns whose original argument is moved into the returned future.
    pub(crate) future_parameters: BTreeSet<u64>,
    /// Destructor effects for synthetic parameter columns, keyed by exit.
    pub(crate) parameter_drops: BTreeMap<u64, crate::facts::schema::ArgumentDrops>,
    /// Lexical boundaries for locals whose storage never becomes live.
    pub(crate) unreachable_scope_ends: BTreeMap<usize, bool>,
    /// Whether non-executing storage is still present in borrowck MIR.
    pub(crate) unreachable_bindings: BTreeMap<(u64, rustc_middle::mir::Local), bool>,
    pub(crate) unreachable_arms: BTreeSet<(usize, usize)>,
    pub(crate) unreachable_events: BTreeSet<usize>,
    /// Statement span of a MIR local initialized only on a let-else's success edge.
    pub(crate) let_else_bindings: BTreeMap<(u64, rustc_middle::mir::Local), Span>,
    /// Initialization and same-statement releases, keyed by event so inserted
    /// drawing rows and later statements sharing a source line stay distinct.
    pub(crate) let_else_success_events: BTreeMap<usize, Span>,
    /// Transfers into a let-else binding drawn at their own fork's join.
    pub(crate) let_else_success_forks: BTreeMap<usize, usize>,
    pub(crate) try_success_borrows: BTreeSet<usize>,
    /// The MIR store each arrival and replacement dot depicts.
    pub(crate) assignment_stores: BTreeMap<usize, AssignmentOccurrence>,
    pub(crate) staged_replacements: BTreeSet<usize>,
    /// Successive stores to one place, ranked in MIR order within a row group.
    pub(crate) assignment_order: BTreeMap<usize, (usize, usize)>,
    /// The call ends the pictured control flow without a normal storage boundary.
    pub(crate) terminal_calls: BTreeSet<usize>,
    /// A lifetime-extended temporary at a terminal call, and whether it
    /// has a whole-value drop on the call's unwind edge.
    pub(crate) terminal_temp_scopes: BTreeMap<usize, (bool, Option<crate::facts::TempValue>)>,
    /// Both column dots and the connecting arrow describe the same aggregate operand.
    pub(crate) pattern_payloads: BTreeMap<usize, (String, &'static str)>,
    pub(crate) aggregate_titles: BTreeMap<usize, String>,
    pub(crate) aggregate_transfer_continuations: BTreeMap<usize, String>,
    pub(crate) temporary_staged_moves: BTreeMap<u64, BTreeSet<String>>,
    pub(crate) collection_reborrow_ends: BTreeSet<usize>,
    pub(crate) yielded_reference_ends: BTreeSet<usize>,
    pub(crate) iterator_next_ends: BTreeSet<usize>,
    pub(crate) indexed_copy_holders: BTreeMap<u64, BTreeSet<usize>>,
    pub(crate) iterator_end_notes: BTreeMap<usize, String>,
    pub(crate) iterator_item_stops: BTreeSet<usize>,
    pub(crate) shadowed_borrow_lenders: BTreeMap<usize, String>,
    pub(crate) returned_call_titles: BTreeMap<usize, String>,
    /// Wording from the MIR operands and stores drawn on Box columns.
    pub(crate) box_moves: BTreeMap<usize, crate::facts::value_flow::BoxMove>,
    pub(crate) box_write_places: BTreeMap<usize, String>,
    pub(crate) box_try_block_exits: BTreeSet<usize>,
    /// Projected moves into `?` whose residual edge drops the remaining Box.
    pub(crate) try_box_drops: BTreeMap<usize, TryBoxCleanup>,
    pub(crate) call_store_notes: BTreeMap<usize, String>,
    pub(crate) reference_arguments: BTreeMap<usize, crate::facts::call_wording::ReferenceArgument>,
    pub(crate) mem_transfers: BTreeMap<usize, String>,
    pub(crate) checked_index_stores: BTreeSet<usize>,
    /// A proved holder, or a possibly different reaching value of a
    /// holder that previously carried the loan.
    pub(crate) named_loan_ends: BTreeMap<usize, bool>,
    pub(crate) argument_results: BTreeSet<usize>,
    pub(crate) transfer_stack: BTreeSet<usize>,
    transfer_order: BTreeSet<(usize, usize)>,
    pub(crate) closure_result_holders: BTreeSet<u64>,
    pub(crate) stored_lender_loans: BTreeMap<u64, BTreeSet<usize>>,
    /// Borrowck follows these loans through a holder without a proven
    /// reference to their lender in the holder's runtime value.
    pub(crate) holder_constraint_loans: BTreeSet<(u64, usize)>,
    pub(crate) enum_reference_holders: BTreeMap<u64, bool>,
    pub(crate) proved_field_stores: BTreeSet<usize>,
    pub(crate) call_slot_ends: BTreeMap<usize, String>,
    pub(crate) stored_loans: BTreeMap<usize, StoredLoan>,
    /// Borrow events drawn on an ancestor column, with the actual MIR loan and place.
    pub(crate) projected_loan_places: BTreeMap<usize, (usize, crate::facts::ProjectedPlace)>,
    pub(crate) stored_field_ends: BTreeSet<usize>,
    pub(crate) uncertain_projected_stores: BTreeSet<(u64, usize)>,
    pub(crate) shared_projected_stores: BTreeSet<(u64, usize)>,
    pub(crate) shared_projected_calls: BTreeSet<usize>,
    pub(crate) restored: BTreeSet<(usize, usize)>,
    pub(crate) ended_before_call: BTreeMap<usize, BTreeSet<String>>,
    pub(crate) copied_call_sharers: BTreeMap<usize, BTreeSet<String>>,
    /// Call marks on a column with an independently released field loan.
    pub(crate) field_call_returns: BTreeMap<usize, FieldCallReturn>,
    /// The borrowck loans released independently of their projected slots.
    /// The carriers describe lifetime dependencies, not value provenance.
    pub(crate) field_release_loans: BTreeMap<(rustc_hir::def_id::DefIndex, usize), BTreeSet<String>>,
    pub(crate) released_reference_fields: BTreeSet<u64>,
    pub(crate) shared_through_call: BTreeMap<usize, String>,
    pub(crate) ended_at_fork: BTreeSet<(usize, u64)>,
    pub(crate) after_destructor: BTreeMap<usize, String>,
    pub(crate) dropped_field_loans: BTreeMap<usize, DroppedFieldLoan>,
    pub(crate) short_circuit_forks: BTreeSet<usize>,
    pub(crate) copied_ends: BTreeSet<usize>,
    /// Write event to the proven reference slot and its referent (`**s += 1`).
    pub(crate) retained_references: BTreeMap<usize, (String, String)>,
    pub(crate) reassigned_receivers: BTreeSet<usize>,
    arm_points: BTreeMap<usize, Point>,
    pub(crate) arm_end_occurrences: BTreeMap<usize, crate::facts::Occurrence>,
    /// Write notes whose earlier release is already drawn on the proven edge.
    pub(crate) fork_write_notes: BTreeSet<usize>,
    /// An end that precedes all tests of this drawn fork.
    pub(crate) end_before_fork: BTreeMap<usize, usize>,
    /// Releases displayed within an arm that already occurred on its incoming edge.
    pub(crate) arm_entry_releases: BTreeSet<usize>,
    /// Proven shared-reference holder stops around a decision.
    pub(crate) condition_holder_stops: BTreeSet<usize>,
    /// A condition call releases its loan before the remaining tests.
    /// Give this release room above the fork, even at the top level.
    pub(crate) pre_chain_releases: BTreeSet<usize>,
    pub(crate) fork_arrow_titles: BTreeMap<usize, String>,
    /// Call-return arrows that cross from the receiver leg to a caller slot.
    pub(crate) stored_caller_releases: BTreeSet<usize>,
    /// Normal call returns that leave the incoming reference in its slot.
    pub(crate) retained_caller_slots: BTreeSet<usize>,
    /// Incoming references still in their slot at the end of an arm's reborrow.
    pub(crate) caller_reborrow_returns: BTreeSet<usize>,
    /// Movement clause for release arrows matched to the normal end of a copied loan.
    pub(crate) copy_release_movement: BTreeMap<usize, String>,
    /// A path stops using this slot at a copy of its reference.
    /// Whether the borrow itself ends on the statement that copies the reference.
    pub(crate) fork_copy_stops: BTreeMap<usize, bool>,
    pub(crate) fork_end_cases: BTreeMap<usize, String>,
    pub(crate) fork_end_approach: BTreeMap<usize, String>,
    pub(crate) qualified_entry_ends: BTreeSet<usize>,
    /// Continuing shared loans read from the release edge.
    pub(crate) checked_shared_ends: BTreeSet<usize>,
    pub(crate) shared_release_order: BTreeSet<(usize, usize)>,
    /// Return-edge wording and the lender-only conclusion, when unrestricted.
    pub(crate) joined_end_titles: BTreeMap<usize, (String, Option<String>)>,
    /// Owned columns on the continuation of a replacement arm.
    pub(crate) fork_write_owners: BTreeSet<(usize, usize, u64)>,
    /// Owner columns whose incoming loan cannot be present in the selected enum variant.
    pub(crate) fieldless_lenders: BTreeMap<(usize, usize, u64), u64>,
    pub(crate) scope_end_ids: BTreeSet<usize>,
    /// The kind of loan a MIR holder-end mark stops carrying.
    pub(crate) holder_end_mutability: BTreeMap<usize, bool>,
    pub(crate) holder_handoff_titles: BTreeMap<usize, String>,
    pub(crate) result_lend_titles: BTreeMap<usize, String>,
    /// A shared reborrow arriving in a field while its parent keeps the lender restricted.
    pub(crate) shared_call_field_arrivals: BTreeSet<usize>,
    pub(crate) alternative_reference_results: BTreeSet<usize>,
    pub(crate) shared_results_from_mutable: BTreeSet<usize>,
    pub(crate) staged_mutable_references: BTreeSet<usize>,
    pub(crate) segment_points: BTreeMap<usize, SegmentPoint>,
    /// Where the holder receives the loan, distinct from its issuance.
    pub(crate) holder_store_points: BTreeMap<usize, HolderStorePoint>,
    /// MIR-backed affected fields for whole-place borrows.
    pub(crate) member_borrows: BTreeMap<usize, MemberBorrow>,
    /// A release on the outgoing edge of a copy from a MIR projection.
    pub(crate) projected_copy_releases: BTreeSet<usize>,
    /// Field-related releases whose lender dot can teach ownership when
    /// the selected MIR edge restores unrestricted access.
    pub(crate) field_release_owner: BTreeSet<usize>,
    /// A previous field loan ending after the reference in the field changed.
    pub(crate) lender_only_field_releases: BTreeSet<usize>,
    pub(crate) reference_receipts: BTreeMap<usize, SegmentPoint>,
    pub(crate) projected_reference_ends: BTreeMap<usize, (rustc_middle::mir::Local, SegmentPoint)>,
    pub(crate) reference_results: BTreeMap<usize, Location>,
    pub(crate) reference_result_stages: BTreeMap<usize, (usize, usize)>,
    pub(crate) aggregate_moves: BTreeMap<usize, (SegmentPoint, usize)>,
    pub(crate) closure_receivers: BTreeMap<usize, String>,
    /// Bindings whose callable representation is unknown in this body.
    pub(crate) opaque_callable_columns: BTreeSet<u64>,
    pub(crate) unique_closure_captures: BTreeSet<usize>,
    pub(crate) closure_captures: BTreeMap<usize, Vec<usize>>,
    pub(crate) stack_points: BTreeMap<usize, (usize, Point)>,
    pub(crate) generation_ends: BTreeMap<usize, (Local, String)>,
    pub(crate) uncertain_store_ends: BTreeSet<usize>,
    pub(crate) available_after_store_end: BTreeMap<usize, usize>,
    pub(crate) field_generations: BTreeMap<usize, FieldGeneration>,
    pub(crate) later_field_effects: BTreeSet<usize>,
    name_field_ends: BTreeSet<usize>,
    projected: BTreeSet<(usize, usize)>,
    dependencies: BTreeSet<(usize, usize)>,
    end_order: BTreeSet<(usize, usize)>,
    before: BTreeSet<(usize, usize)>,
    field_handoffs: BTreeMap<usize, usize>,
    pub(crate) call_rows: BTreeMap<usize, (usize, usize)>,
    /// Temporary loans returned by calls spanning multiple source rows.
    pub(crate) call_release_rows: BTreeMap<usize, CallRelease>,
    pub(crate) guard_break_forks: BTreeSet<usize>,
    same_dot: BTreeMap<usize, Vec<usize>>,
}

#[derive(Clone, Debug)]
pub(crate) struct TryBoxCleanup {
    pub parts: crate::facts::schema::BoxRemainder,
    pub moved_place: Option<String>,
    pub in_block: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AssignmentOccurrence {
    pub body: rustc_hir::def_id::DefId,
    pub store: rustc_middle::mir::Location,
    pub drop: Option<rustc_middle::mir::Location>,
}

#[derive(Debug)]
pub(crate) enum HolderStorePoint {
    Acquisition(SegmentPoint),
    Call(SegmentPoint),
}

#[derive(Debug)]
pub(crate) enum FieldCallReturn {
    Unknown,
    Released,
    Restricted { holders: BTreeSet<String> },
}

#[derive(Debug)]
pub(crate) struct DroppedFieldLoan {
    pub(crate) field: String,
    pub(crate) holder: String,
    /// Whether this is a replacement drop, and whether it is conditional.
    pub(crate) replacement: Option<bool>,
}

impl RowLayout {
    pub(crate) fn let_else_span(&self, rap: &crate::svg_generator::data::ResourceAccessPoint) -> Option<Span> {
        self.let_else_bindings.get(&(rap.get_owner(), rap.scope_local()?)).copied()
    }

    pub fn append(&mut self, other: &mut Self) {
        self.stack_points.append(&mut other.stack_points);
        self.generation_ends.append(&mut other.generation_ends);
        self.uncertain_store_ends.append(&mut other.uncertain_store_ends);
        self.available_after_store_end.append(&mut other.available_after_store_end);
        self.arm_points.append(&mut other.arm_points);
        self.fork_write_notes.append(&mut other.fork_write_notes);
        self.holder_end_mutability.append(&mut other.holder_end_mutability);
        self.end_before_fork.append(&mut other.end_before_fork);
        self.arm_entry_releases.append(&mut other.arm_entry_releases);
        self.condition_holder_stops.append(&mut other.condition_holder_stops);
        self.pre_chain_releases.append(&mut other.pre_chain_releases);
        self.segment_points.append(&mut other.segment_points);
        self.holder_store_points.append(&mut other.holder_store_points);
        self.member_borrows.append(&mut other.member_borrows);
        self.projected_copy_releases.append(&mut other.projected_copy_releases);
        self.field_release_owner.append(&mut other.field_release_owner);
        self.lender_only_field_releases.append(&mut other.lender_only_field_releases);
        self.alternative_reference_results.append(&mut other.alternative_reference_results);
        self.shared_results_from_mutable.append(&mut other.shared_results_from_mutable);
        self.staged_mutable_references.append(&mut other.staged_mutable_references);
        self.reference_receipts.append(&mut other.reference_receipts);
        self.projected_reference_ends.append(&mut other.projected_reference_ends);
        self.reference_results.append(&mut other.reference_results);
        self.reference_result_stages.append(&mut other.reference_result_stages);
        self.aggregate_moves.append(&mut other.aggregate_moves);
        self.pattern_payloads.append(&mut other.pattern_payloads);
        self.terminal_calls.append(&mut other.terminal_calls);
        self.terminal_temp_scopes.append(&mut other.terminal_temp_scopes);
        self.scope_ends.append(&mut other.scope_ends);
        self.block_tail_bypass_drops.append(&mut other.block_tail_bypass_drops);
        self.future_parameters.append(&mut other.future_parameters);
        self.parameter_drops.append(&mut other.parameter_drops);
        self.assignment_stores.append(&mut other.assignment_stores);
        self.staged_replacements.append(&mut other.staged_replacements);
        self.assignment_order.append(&mut other.assignment_order);
        self.fork_arrow_titles.append(&mut other.fork_arrow_titles);
        self.stored_caller_releases.append(&mut other.stored_caller_releases);
        self.retained_caller_slots.append(&mut other.retained_caller_slots);
        self.caller_reborrow_returns.append(&mut other.caller_reborrow_returns);
        self.copy_release_movement.append(&mut other.copy_release_movement);
        self.fork_copy_stops.append(&mut other.fork_copy_stops);
        self.fork_end_cases.append(&mut other.fork_end_cases);
        self.fork_end_approach.append(&mut other.fork_end_approach);
        self.qualified_entry_ends.append(&mut other.qualified_entry_ends);
        self.checked_shared_ends.append(&mut other.checked_shared_ends);
        self.shared_release_order.append(&mut other.shared_release_order);
        self.joined_end_titles.append(&mut other.joined_end_titles);
        self.fork_write_owners.append(&mut other.fork_write_owners);
        self.fieldless_lenders.append(&mut other.fieldless_lenders);
        self.scope_end_ids.append(&mut other.scope_end_ids);
        self.holder_handoff_titles.append(&mut other.holder_handoff_titles);
        self.field_call_returns.append(&mut other.field_call_returns);
        self.field_release_loans.append(&mut other.field_release_loans);
        self.released_reference_fields.append(&mut other.released_reference_fields);
        self.shared_through_call.append(&mut other.shared_through_call);
        self.result_lend_titles.append(&mut other.result_lend_titles);
        self.shared_call_field_arrivals.append(&mut other.shared_call_field_arrivals);
        self.temp_drop_flags.append(&mut other.temp_drop_flags);
        self.temp_scope_ends.append(&mut other.temp_scope_ends);
        self.loop_scope_owns.append(&mut other.loop_scope_owns);
        self.terminal_scope_points.append(&mut other.terminal_scope_points);
        self.temp_moves.append(&mut other.temp_moves);
        self.unreachable_scope_ends.append(&mut other.unreachable_scope_ends);
        self.unreachable_bindings.append(&mut other.unreachable_bindings);
        self.unreachable_arms.append(&mut other.unreachable_arms);
        self.unreachable_events.append(&mut other.unreachable_events);
        self.let_else_bindings.append(&mut other.let_else_bindings);
        self.let_else_success_events.append(&mut other.let_else_success_events);
        self.let_else_success_forks.append(&mut other.let_else_success_forks);
        self.try_success_borrows.append(&mut other.try_success_borrows);
        self.aggregate_titles.append(&mut other.aggregate_titles);
        self.aggregate_transfer_continuations.append(&mut other.aggregate_transfer_continuations);
        self.temporary_staged_moves.append(&mut other.temporary_staged_moves);
        self.collection_reborrow_ends.append(&mut other.collection_reborrow_ends);
        self.yielded_reference_ends.append(&mut other.yielded_reference_ends);
        self.iterator_next_ends.append(&mut other.iterator_next_ends);
        self.indexed_copy_holders.append(&mut other.indexed_copy_holders);
        self.iterator_end_notes.append(&mut other.iterator_end_notes);
        self.iterator_item_stops.append(&mut other.iterator_item_stops);
        self.shadowed_borrow_lenders.append(&mut other.shadowed_borrow_lenders);
        self.returned_call_titles.append(&mut other.returned_call_titles);
        self.box_moves.append(&mut other.box_moves);
        self.box_write_places.append(&mut other.box_write_places);
        self.box_try_block_exits.append(&mut other.box_try_block_exits);
        self.try_box_drops.append(&mut other.try_box_drops);
        self.call_store_notes.append(&mut other.call_store_notes);
        self.reference_arguments.append(&mut other.reference_arguments);
        self.mem_transfers.append(&mut other.mem_transfers);
        self.checked_index_stores.append(&mut other.checked_index_stores);
        self.named_loan_ends.append(&mut other.named_loan_ends);
        self.argument_results.append(&mut other.argument_results);
        self.transfer_stack.append(&mut other.transfer_stack);
        self.transfer_order.append(&mut other.transfer_order);
        self.closure_result_holders.append(&mut other.closure_result_holders);
        self.stored_lender_loans.append(&mut other.stored_lender_loans);
        self.holder_constraint_loans.append(&mut other.holder_constraint_loans);
        self.enum_reference_holders.append(&mut other.enum_reference_holders);
        self.proved_field_stores.append(&mut other.proved_field_stores);
        self.call_slot_ends.append(&mut other.call_slot_ends);
        self.restored.append(&mut other.restored);
        self.stored_loans.append(&mut other.stored_loans);
        self.projected_loan_places.append(&mut other.projected_loan_places);
        self.stored_field_ends.append(&mut other.stored_field_ends);
        self.uncertain_projected_stores.append(&mut other.uncertain_projected_stores);
        self.shared_projected_stores.append(&mut other.shared_projected_stores);
        self.shared_projected_calls.append(&mut other.shared_projected_calls);
        self.ended_at_fork.append(&mut other.ended_at_fork);
        self.after_destructor.append(&mut other.after_destructor);
        self.dropped_field_loans.append(&mut other.dropped_field_loans);
        self.short_circuit_forks.append(&mut other.short_circuit_forks);
        self.copied_ends.append(&mut other.copied_ends);
        self.retained_references.append(&mut other.retained_references);
        self.reassigned_receivers.append(&mut other.reassigned_receivers);
        self.closure_receivers.append(&mut other.closure_receivers);
        self.opaque_callable_columns.append(&mut other.opaque_callable_columns);
        self.unique_closure_captures.append(&mut other.unique_closure_captures);
        self.closure_captures.append(&mut other.closure_captures);
        self.field_generations.append(&mut other.field_generations);
        self.later_field_effects.append(&mut other.later_field_effects);
        self.name_field_ends.append(&mut other.name_field_ends);
        self.call_rows.append(&mut other.call_rows);
        self.call_release_rows.append(&mut other.call_release_rows);
        self.guard_break_forks.append(&mut other.guard_break_forks);
        self.field_handoffs.append(&mut other.field_handoffs);
        self.same_dot.append(&mut other.same_dot);
        self.before.append(&mut other.before);
        self.dependencies.append(&mut other.dependencies);
        self.end_order.append(&mut other.end_order);
        self.projected.append(&mut other.projected);
    }

    pub(crate) fn record_arm_point(&mut self, id: usize, edge: &Ev) {
        self.arm_points.insert(id, fact_point(edge));
        self.arm_end_occurrences.insert(id, edge.occurrence);
        if let Some(to) = edge.occurrence.successor {
            self.segment_points.insert(id, SegmentPoint::Edge { from: edge.occurrence.at, to });
        }
    }

    pub(crate) fn stack_arm_ends(&mut self, group: usize, ends: &[(usize, &Ev)]) {
        self.stack_points.extend(ends.iter().map(|&(id, edge)| (id, (group, fact_point(edge)))));
    }

    pub(crate) fn has_arm_point(&self, id: usize) -> bool {
        self.arm_points.contains_key(&id)
    }

    pub(crate) fn name_lender(&self, id: usize) -> bool {
        self.field_generations.contains_key(&id) || self.name_field_ends.contains(&id) || self.stored_field_ends.contains(&id)
    }

    pub(crate) fn project(&self, history: &mut [(usize, crate::svg_generator::data::Event)]) {
        if self.projected.is_empty() {
            return;
        }
        let mut by_row: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, (row, _)) in history.iter().enumerate() {
            by_row.entry(*row).or_default().push(i);
        }
        for indices in by_row.values().filter(|indices| indices.len() > 1) {
            let ids: Vec<_> = indices.iter().map(|&i| history[i].1.get_id()).collect();
            let order = dependency_order(indices.len(), |i, j| self.projected.contains(&(ids[i], ids[j])));
            if order.iter().copied().ne(0..order.len()) {
                let values: Vec<_> = order.iter().map(|&i| history[indices[i]].1.clone()).collect();
                for (&i, event) in indices.iter().zip(values) {
                    history[i].1 = event;
                }
            }
        }
    }

    pub(crate) fn order_transfers(&self, events: &mut Vec<E>) {
        if self.transfer_order.is_empty() {
            return;
        }
        let order = dependency_order(events.len(), |i, j|
            self.transfer_order.contains(&(events[i].get_id(), events[j].get_id())));
        if order.iter().copied().ne(0..order.len()) {
            *events = order.iter().map(|&i| events[i].clone()).collect();
        }
    }

    pub(crate) fn precedes(&self, first: usize, second: usize) -> bool {
        self.before.contains(&(first, second))
    }

    pub(crate) fn between(&self, first: usize, middle: usize, last: usize) -> bool {
        self.before.contains(&(first, middle)) && self.before.contains(&(middle, last))
    }

    pub(crate) fn align_field_handoffs(&self, placed: &mut [(usize, E)]) {
        if self.field_handoffs.is_empty() { return; }
        let rows: HashMap<_, _> = placed.iter().map(|(row, e)| (e.get_id(), *row)).collect();
        for (row, e) in placed {
            if let Some(anchor) = self.field_handoffs.get(&e.get_id()).and_then(|id| rows.get(id)) {
                *row = *anchor;
            }
        }
    }

    /// Project the complete MIR sequence onto the rows reserved by its
    /// arrows. A read that ends a loan joins the return dot, while writes
    /// between two generations follow the preceding return.
    pub(crate) fn align_store_events(&self, placed: &mut [(usize, E)], stacked: &BTreeSet<usize>) {
        let mut groups = BTreeMap::<usize, Vec<_>>::new();
        let mut anchors = BTreeMap::<usize, BTreeMap<Point, (usize, bool)>>::new();
        for (index, (row, event)) in placed.iter().enumerate() {
            let id = event.get_id();
            let Some(&(group, point)) = self.stack_points.get(&id) else { continue };
            groups.entry(group).or_default().push((index, point));
            if stacked.contains(&id) {
                anchors.entry(group).or_default().insert(point, (*row, end(event)));
            }
        }
        for (group, indices) in groups {
            let Some(rows) = anchors.get(&group) else { continue };
            let mut events: Vec<_> = indices.iter().map(|&(index, point)| {
                let next = rows.range(point..).next();
                let row = match next {
                    Some((&p, &(r, is_end))) if p == point || is_end => r,
                    _ => rows.range(..point).next_back().or(next).unwrap().1.0,
                };
                (point, row, placed[index].1.clone())
            }).collect();
            events.sort_by_key(|(point, ..)| *point);
            for ((index, _), (_, row, event)) in indices.into_iter().zip(events) {
                placed[index] = (row, event);
            }
        }
    }

    pub(crate) fn align(&self, placed: &mut [(usize, E)], map: &BTreeMap<usize, Vec<E>>) {
        let anchors: HashMap<_, _> =
            map.iter().flat_map(|(&row, es)| es.iter().map(move |e| (e.get_id(), row))).collect();
        for (row, e) in placed {
            if anchors.contains_key(&e.get_id()) {
                continue;
            }
            if let Some(other) = self.same_dot.get(&e.get_id()) {
                let mut rows = other.iter().filter_map(|id| anchors.get(id));
                if let Some(anchor) = rows.next().filter(|a| rows.all(|r| r == *a)) {
                    *row = *anchor;
                }
            }
        }
    }
}

/// Stacking decides geometry before the renderer expands an event into
/// column histories. Preserve the layout of unrelated arrows and use the
/// semantic sequence for a borrow and its uses on the same dot.
pub(crate) fn replay(placed: &mut [(usize, E)], sequence: &HashMap<usize, usize>, layout: &RowLayout) {
    let mut rows: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, (row, _)) in placed.iter().enumerate() {
        rows.entry(*row).or_default().push(i);
    }
    for indices in rows.values() {
        let ordinary = |e: &E| !end(e) && !matches!(e, E::StaticBorrow { .. } | E::MutableBorrow { .. });
        let order = dependency_order(indices.len(), |i, j| {
            let (a, b) = (&placed[indices[i]].1, &placed[indices[j]].1);
            (layout.dependencies.contains(&(a.get_id(), b.get_id())) || !(ordinary(a) && ordinary(b)))
                && related(a, b)
                && (!(end(a) && end(b)) || layout.end_order.contains(&(a.get_id(), b.get_id())))
                && sequence.get(&a.get_id()).zip(sequence.get(&b.get_id())).is_some_and(|(i, j)| i < j)
        });
        let vals: Vec<_> = order.iter().map(|&j| placed[indices[j]].1.clone()).collect();
        for (&i, ev) in indices.iter().zip(vals) {
            placed[i].1 = ev;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn try_residual_release_does_not_precede_success_path_use() {
        use rustc_middle::mir::{BasicBlock, BasicBlockData, BasicBlocks, Operand, Place, SourceInfo, SwitchTargets, Terminator, RETURN_PLACE};
        let at = |n| Location { block: BasicBlock::from_usize(n), statement_index: 0 };
        let (switch, success, residual) = (at(0), at(1), at(2));
        // The switch and the two successors of ready? in progen_1906_edge_holders.
        let kinds = [TerminatorKind::SwitchInt {
            discr: Operand::Copy(Place::from(RETURN_PLACE)),
            targets: SwitchTargets::static_if(0, success.block, residual.block),
        }, TerminatorKind::Return, TerminatorKind::Return];
        let blocks = BasicBlocks::new(kinds.into_iter().map(|kind| BasicBlockData::new(Some(Terminator {
            source_info: SourceInfo::outermost(rustc_span::DUMMY_SP), kind,
        }), false)).collect());
        assert!(switch.dominates(success, blocks.dominators()));
        assert!(!edge_dominates_use(&blocks, switch, residual, success));
        assert!(edge_dominates_use(&blocks, switch, residual, residual));
    }

    #[test]
    fn unwind_only_row_allows_the_normal_field_store_lookup() {
        let mut row = Row {
            facts: vec![Ev {
                location: Location::START,
                display_location: Location::START,
                caller_slot: None,
                transfer_paths: Vec::new(),
                holder_transfers: Default::default(),
                end_places: Vec::new(),
                exact_end_places: Vec::new(),
                wording_end_places: Vec::new(),
                lender_writable: false,
                continuing_places: Vec::new(),
                continuing_iterator: None,
                collection_released: false,
                collection_shared_holder: None,
                fieldless_operand: None,
                drop_route: DropRoute::Unwind,
                place_local: None,
                occurrence: crate::facts::Occurrence::at(Location::START),
                col: 1,
                arm: None,
                fact: Fact::Drop {
                    path: "call_s".into(), how: "drops", at_reassign: false, early_exit: None, also_on_exits: Vec::new(),
                },
                order: (0, 0, 0),
            }],
            ..Row::default()
        };
        assert!(field_store_search_across_rows(&row, true));
        assert!(!field_store_search_across_rows(&row, false));
        row.facts[0].drop_route = DropRoute::Normal;
        assert!(!field_store_search_across_rows(&row, true));
    }
}
