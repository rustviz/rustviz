//! Teaching sentences shared by the replay and model renderers.
//!
//! Inputs are explicit snapshots and compiler loan identities. This module
//! cannot query walk events, row layout, histories, or visualization state.
use std::collections::{BTreeMap, BTreeSet};
use crate::facts::schema::{Lent, LoanInfo};
use crate::facts::table::{Cell, Init};
use crate::svg_generator::data::{BreakAlt, LineState, MutRef, ResourceAccessPoint, ResourceTy, State, StaticRef, Struct};
use crate::svg_generator::hover_messages::{self, styled_name_html};

pub(super) type LoanLookup<'a> = &'a dyn Fn(usize) -> Option<&'a LoanInfo>;
pub(super) type HolderLookup<'a> = &'a dyn Fn(&str) -> Option<&'a ResourceAccessPoint>;
pub(super) type ReferenceHolderLookup<'a> = &'a dyn Fn(&str, Option<u64>) -> Option<&'a ResourceAccessPoint>;
pub(super) type BreakLookup<'a> = &'a dyn Fn(usize) -> Option<(&'a BreakAlt, Option<&'a ResourceAccessPoint>)>;
pub(super) type HandoffLookup<'a> = &'a dyn Fn(&Lent) -> Option<(rustc_middle::mir::Local, bool)>;

/// All facts and optional annotations used by a reference stroke.
/// The cell and carrier information must describe the same MIR boundary.
pub(super) struct ReferenceSegmentInput<'a> {
    pub layout: &'a State,
    pub rap: &'a ResourceAccessPoint,
    pub cell: Option<&'a Cell>,
    pub loans: LoanLookup<'a>,
    pub holders: ReferenceHolderLookup<'a>,
    pub break_alternatives: BreakLookup<'a>,
    pub collection_handoffs: HandoffLookup<'a>,
}

pub(super) fn reference_segment(input: &ReferenceSegmentInput<'_>) -> (State, String) {
    let ReferenceSegmentInput { layout, rap, cell, loans: loan_info, holders, break_alternatives, collection_handoffs } = input;
    let layout = *layout;
    let rap = *rap;
    use crate::facts::schema::{Lent, ReferenceTarget::*};
    use crate::facts::table::Init;
    use hover_messages::{LentPlace, LentTo};
    let name = rap.name();
    let muted = matches!(layout, State::FullPrivilege { s: LineState::Gray | LineState::Uninit }
        | State::PartialPrivilege { s: LineState::Gray }
        | State::ResourceMoved { .. } | State::OutOfScope);
    let facts = cell.as_ref().copied().filter(|cell| rap.ref_local().is_none_or(|local| cell.local == Some(local)));
    let kind = facts.and_then(|cell| cell.reference_type);
    let mutable = kind.map_or_else(|| rap.is_mutref(), |typ| typ.mutable);
    let styled = styled_name_html(name);
    let held = if mutable {
        hover_messages::ref_line_holds_reference(&styled, true)
    } else {
        hover_messages::ref_line_holds_immutable_reference(&styled)
    };
    let moved = || {
        // Shared references are Copy. A field can be unavailable after
        // its containing value moves without moving the reference out.
        if let Some(parent) = facts.and_then(|cell| cell.reference_moved_with.as_deref()) {
            format!("{styled} is unavailable because {} was moved", styled_name_html(parent))
        } else if matches!(rap, ResourceAccessPoint::StaticRef(StaticRef { member_of: Some(_), .. })
            | ResourceAccessPoint::MutRef(MutRef { member_of: Some(_), .. })) {
            format!("{styled} is unavailable after a move")
        } else {
            hover_messages::state_ref_moved(name, mutable)
        }
    };
    let readable = || {
        let value = kind.map_or_else(|| rap.points_to_copy(), |typ| !typ.referent_needs_drop);
        if mutable {
            hover_messages::state_mut_ref_full_privilege(name, value)
        } else {
            hover_messages::state_static_ref_full_privilege(name, value)
        }
    };
    let fallback = || (layout.clone(), match layout {
        State::FullPrivilege { s: LineState::Uninit } => hover_messages::state_uninitialized(name),
        State::ResourceMoved { .. } => moved(),
        // No fact says otherwise, and the layout draws an unrestricted line.
        State::FullPrivilege { s: LineState::Full } if mutable => readable(),
        State::PartialPrivilege { s: LineState::Full } if !mutable => readable(),
        _ => held.clone(),
    });
    if muted { return fallback(); }
    let Some(cell) = facts else { return fallback() };
    let Some(kind) = kind else { return fallback() };
    if !matches!(cell.init, Init::Own | Init::Partly) {
        // Synthesized coordinates and padding can extend past a binding's
        // last use. Keep their shape while making only the known claim.
        return (layout.clone(), match cell.init {
            Init::Moved => moved(),
            Init::Maybe => hover_messages::state_maybe_init(name, cell),
            _ => hover_messages::state_uninitialized(name),
        });
    }
    let full = State::FullPrivilege { s: LineState::Full };
    let partial = State::PartialPrivilege { s: LineState::Full };
    let revoked = || State::RevokedPrivilege {
        to: ResourceTy::Anonymous, borrow_to: ResourceTy::Anonymous, prev_state: Box::new(full.clone()),
    };
    let unrestricted = readable();
    let loans: Vec<_> = cell.lent.iter().filter_map(|l| {
        let target = loan_info(l.loan)?.reference_targets.get(&(cell.local?, name.to_owned())).copied()?;
        (!cell.replaced_references.contains(&l.loan) && (mutable || matches!(target, Binding | Ancestor)))
            .then_some((l, target))
    }).collect();
    let may_lend = cell.may_lend || loans.iter().any(|(l, _)| cell.maybe_replaced_references.contains(&l.loan));
    let nested = loans.iter().any(|(l, target)| *target == NestedReferent && matches!(l.kind, "mut" | "unique"));
    let place_label = |loan| loan_info(loan).map(|info|
        info.reference_label.as_ref().unwrap_or(&info.lender));
    // Lent::holder is a display preference. Only a single current carrier
    // with matching direct-reference provenance can be named as borrower.
    let holder = |l: &Lent| -> Option<&ResourceAccessPoint> {
        let mut carriers = cell.reference_carriers.get(&l.loan)?.iter().filter(|carrier| *carrier != name);
        let current = carriers.next().filter(|_| carriers.next().is_none())?;
        holders(current, Some(*rap.hash()))
    };
    let direct = |loan: &Lent, h: &ResourceAccessPoint| loan_info(loan.loan)
        .is_some_and(|info| info.direct_holders.contains(h.name())
            || h.is_closure() && info.direct_holder.as_ref() == Some(h.name()));
    if let Some(&(loan, _)) = loans.iter().find(|(_, target)| *target == Ancestor) {
        let Some(place) = place_label(loan.loan) else { return fallback() };
        let place = styled_name_html(place);
        if matches!(loan.kind, "mut" | "unique") {
            let subject = if may_lend {
                format!("The borrow checker treats {place} as exclusively borrowed here")
            } else if let Some(h) = holder(loan).filter(|h| direct(loan, h)) {
                format!("{place} is mutably borrowed by {}", styled_name_html(h.name()))
            } else {
                format!("{place} is exclusively borrowed")
            };
            return (revoked(), format!("{held}. {subject}, so {styled} can't be used directly while the borrow is live"));
        }
        if loan.kind == "shared" && !nested {
            return (partial, format!("{held}. The borrow of {place} makes {styled} read-only while the borrow is live"));
        }
    }
    let exclusive: Vec<_> = loans.iter().filter(|(l, target)|
        matches!(l.kind, "mut" | "unique") && !matches!(target, Part | NestedReferent | VariantPayload)).collect();
    let binding_shared = loans.iter().any(|(l, target)| l.kind == "shared" && matches!(target, Binding | Coerced));
    if let Some(&&(first, first_target)) = exclusive.first() {
        let is_binding = first_target == Binding;
        let same_target = exclusive.iter().all(|(_, target)| (*target == Binding) == is_binding);
        let named = holder(first).filter(|h| exclusive.iter().all(|(l, _)| holder(l) == Some(*h)));
        let direct_holder = named.filter(|h| exclusive.iter().all(|(l, _)| direct(l, h)));
        // Loan IDs are local to their MIR body. A matching break
        // operand can lend either to a binding or to a call.
        let alt = exclusive.iter().all(|(l, _)| l.loan == first.loan
            && !cell.maybe_replaced_references.contains(&l.loan)).then(|| {
            break_alternatives(first.loan)
        }).flatten();
        // A `for` loop over a collection reached through this reference:
        // the iterator holds the borrow, or the borrow lasts while it yields.
        let collection_handoff = (mutable && !may_lend && !is_binding && direct_holder.is_none()).then(|| {
            let mut storage = exclusive.iter().map(|(l, _)| collection_handoffs(l));
            let first = storage.next()??;
            storage.all(|other| other == Some(first)).then_some(first.1)
        }).flatten();
        let to = match (direct_holder, alt) {
            (_, Some((_, Some(h)))) => LentTo::Var(h.name()),
            (Some(h), _) if h.is_closure() => LentTo::Closure(h.name()),
            (Some(h), _) if h.is_mutref() && first.kind != "unique" => LentTo::Var(h.name()),
            _ if collection_handoff.is_some() => LentTo::Unknown,
            _ if exclusive.iter().all(|(l, _)| l.iterator.is_some()) => LentTo::LoopIterator,
            _ => LentTo::Unknown,
        };
        let names_borrower = !matches!(to, LentTo::Unknown) && (!may_lend || alt.is_some());
        let extra_binding = binding_shared || exclusive.iter().any(|(_, target)| *target == Coerced);
        let place = if is_binding { LentPlace::RefBinding } else {
            LentPlace::ThroughRef { pointee_copy: !kind.referent_needs_drop, binding_borrowed: extra_binding }
        };
        let mut title = if exclusive.iter().all(|(l, _)| l.kind == "unique") {
            hover_messages::state_unique_lent(name, to)
        } else if !same_target {
            format!("{held}. A live mutable borrow restricts access to the binding or through it")
        } else if may_lend && alt.is_none() && !names_borrower {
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
            hover_messages::state_lent_out(name, to, place, alt.map(|(a, _)| a))
        };
        let original = loan_info(first.loan).and_then(|l| l.direct_holders.first()).filter(|h|
            exclusive.iter().all(|(l, _)| loan_info(l.loan)
                .is_some_and(|i| i.runs && i.direct_holders.first() == Some(*h))));
        if let Some(h) = original.filter(|h| !may_lend && direct_holder.is_none_or(|cur| cur.name() != *h)) {
            let label = styled_name_html(h);
            let is_ref = holders(h, None).is_some_and(|r| r.is_mutref());
            if is_ref && exclusive.iter().all(|(l, _)| loan_info(l.loan)
                .is_some_and(|i| i.direct_holder.as_ref() == Some(h) && i.through.is_some())) {
                title.push_str(&format!(". {label} took the original mutable reborrow"));
            } else if is_ref {
                title.push_str(&format!(". This borrow supplies the reference for {label}"));
            }
        }
        if let Some(h) = named.filter(|_| !names_borrower) {
            title.push_str(&format!(". The borrow checker tracks this borrow through {}", styled_name_html(h.name())));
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
    if let Some(&(l, target)) = loans.iter().find(|(l, _)| !nested && l.kind == "reserved") {
        let call = loan_info(l.loan).and_then(|i| i.to_call.as_deref());
        if matches!(target, Part | Ancestor | NestedReferent) {
            let place = place_label(l.loan).map_or_else(|| "a place reached through the reference".into(), |p| styled_name_html(p));
            let (by, activate) = call.map_or(("".into(), "the mutable borrow activates"),
                |call| (format!(" by the call to {}", styled_name_html(call)), "the call starts"));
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
        return (partial, hover_messages::state_ref_reserved(name, mutable, call, target == Binding, binding_shared));
    }
    if binding_shared && !nested {
        if !mutable && !rap.is_mut() {
            return (partial, unrestricted);
        }
        if let [(l, Binding)] = loans.as_slice() {
            if let Some(h) = holder(l).filter(|h| direct(l, h) && !may_lend) {
                return (partial, format!("{held}. {}", hover_messages::event_dot_static_lend_ref_var(name, h.name())));
            }
        }
        let mut title = format!("{held}. {styled} is immutably borrowed and is read-only while the borrow is live");
        if let [(loan, Binding)] = loans.as_slice() {
            if let Some([destination]) = loan_info(loan.loan).map(|info| info.direct_holders.as_slice()) {
                let destination = styled_name_html(destination);
                title.push_str(&format!(". This borrow supplies the reference for {destination}"));
            }
        }
        return (partial, title);
    }
    if !nested && loans.iter().any(|(l, target)| l.kind == "shared" && *target == Referent) {
        let title = if may_lend {
            format!("{held}. The borrow checker allows only shared access through {styled} while the borrow may be live")
        } else {
            hover_messages::state_mut_ref_partial_privilege(name, !kind.referent_needs_drop)
        };
        return (partial, title);
    }
    if !loans.is_empty() {
        let parts: Vec<_> = loans.iter().filter_map(|(l, _)| {
            Some((place_label(l.loan)?.clone(), matches!(l.kind, "mut" | "unique")))
        }).collect();
        let kinds = |kind| parts.iter().filter(|(_, mutable)| *mutable == kind)
            .map(|(p, _)| styled_name_html(p)).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(" and ");
        let named = holder(loans[0].0).filter(|h| loans.iter().all(|(l, _)| holder(l) == Some(*h)));
        // A bare reference can carry different loans on alternative
        // paths. Several distinct loan IDs do not prove several referents.
        let direct_borrower = named.filter(|h| !may_lend && (!h.is_ref() || loans.len() == 1)
            && loans.iter().all(|(l, _)| direct(l, h)));
        let title = if !may_lend && loans.iter().all(|(l, _)| l.iterator.is_some()) {
            hover_messages::state_mut_ref_fields_borrowed_by_loop_iterator(name, &parts)
        } else if let Some(h) = direct_borrower {
            hover_messages::state_mut_ref_fields_borrowed_by(name, &parts, h.name())
        } else {
            let mut title = held;
            for (exclusive, kind) in [(true, "exclusively"), (false, "immutably")] {
                let places = kinds(exclusive);
                if !places.is_empty() {
                    title.push_str(&format!(". The borrow checker treats {places} as {kind} borrowed here"));
                    if exclusive {
                        title.push_str(&format!(", so {places} can't be used directly while the borrow is live"));
                    }
                }
            }
            if let Some(h) = named {
                let label = styled_name_html(h.name());
                if may_lend {
                    title.push_str(&format!(". The borrow checker tracks the possible borrow through {label}"));
                } else {
                    title.push_str(&format!(". These places stay borrowed while {label} is in use"));
                    if loans.iter().any(|(l, _)| loan_info(l.loan)
                        .is_some_and(|loan| loan.reference_drop_holders.contains(h.name()))) {
                        title.push_str(&format!(". Dropping {label} can also use the borrow, keeping it live until then"));
                    }
                }
            }
            title
        };
        let payload = loans.iter().any(|(loan, target)| *target == VariantPayload && matches!(loan.kind, "mut" | "unique"));
        return if payload {
            (revoked(), format!("{title}. The exclusive borrow of the payload also prevents access to the whole enum through {styled}"))
        } else if nested {
            (revoked(), format!("{title}. The original referent cannot be accessed through {styled} while it is exclusively borrowed. An unborrowed intermediate reference can still be replaced"))
        } else {
            (full, title)
        };
    }
    (if mutable { full } else { partial }, unrestricted)
}


/// A partial move is described from this snapshot's parts and related fields.
/// Field completeness and array length come from the MIR place's type.
pub(super) struct PartsInput<'a, 'cell> {
    pub rap: &'a ResourceAccessPoint,
    pub cell: &'a Cell,
    pub related: &'a dyn Fn(&str) -> Option<&'cell Cell>,
    pub array_len: Option<usize>,
    pub fields: &'a [String],
    pub fields_complete: bool,
    pub drops_rest_at_exit: bool,
}

pub(super) fn partly_moved_cell_title(input: &PartsInput<'_, '_>) -> Option<String> {
    let (rap, cell, cell_for) = (input.rap, input.cell, input.related);
    use crate::facts::table::Init;
    let mut parts = cell.parts.as_ref().cloned().unwrap_or_default();
    let imaginary: Vec<_> = parts.maybe.iter().filter(|p| cell_for(p)
        .is_some_and(|c| c.cause == Some("imaginary"))).cloned().collect();
    if !imaginary.is_empty() {
        parts.maybe.retain(|p| !imaginary.contains(p));
        return Some(hover_messages::state_parts_imaginary(rap.name(), &parts, &imaginary));
    }
    if let Some(n) = input.array_len {
        if n <= crate::facts::schema::MAX_NAMED_ARRAY_LEN && (!parts.moved.is_empty() || !parts.maybe.is_empty()) {
            let left = (0..n).map(|i| format!("{}[{i}]", rap.name()))
                .filter(|p| !parts.moved.contains(p) && !parts.maybe.contains(p)).collect::<Vec<_>>();
            if parts.maybe.is_empty() || parts.moved.is_empty() {
                let list = if cell.may { &parts.maybe } else { &parts.moved };
                return Some(hover_messages::state_elems_moved(rap.name(), list, &left, cell.may));
            }
        }
    }
    // A Box whose contents were moved out (`let s = *b;`): the Box itself
    // wasn't, and still owns its heap allocation.
    // (Moved on some paths only: a Box struct's fields say which were for
    // sure.)
    let contents = format!("*{}", rap.name());
    let is_struct = matches!(rap, ResourceAccessPoint::Struct(_));
    if parts.moved.contains(&contents) || (!is_struct && parts.maybe.contains(&contents)) {
        return Some(hover_messages::state_box_contents_moved(rap.name(), !parts.moved.contains(&contents)));
    }
    // A move from deeper inside it (`**boxed` of a `Box<Box<String>>`: the
    // inner Box stays): name the places moved out.
    if !is_struct {
        let surely: Vec<String> = parts.moved.clone();
        let maybe: Vec<String> = parts.maybe.iter().filter(|m| !surely.contains(m)).cloned().collect();
        return (!surely.is_empty() || !maybe.is_empty())
            .then(|| hover_messages::state_table_partly_moved(rap.name(), &surely, &maybe, &[], false));
    }
    let ResourceAccessPoint::Struct(Struct { is_box, .. }) = rap else { return None };
    // Its field columns are all of its fields (none is private to another
    // module): only then can it say every field is gone, or that the
    // others can be used.
    let fields = input.fields;
    let is_box = *is_box;
    // Each direct field: what the moved places say of it, else its own
    // column's state (a part of it moved out may have no column: an array
    // element).
    let covers = |f: &str, n: &str| {
        let n = n.trim_start_matches('*');
        n.starts_with(&format!("{f}.")) || n.starts_with(&format!("{f}["))
    };
    let field_init: Vec<(String, Init)> = fields.iter().cloned()
        .filter_map(|f| {
            let init = if parts.moved.contains(&f) {
                Init::Moved
            } else if parts.maybe.contains(&f) {
                Init::Maybe
            } else if parts.moved.iter().chain(parts.maybe.iter()).any(|n| covers(&f, n)) {
                Init::Partly
            } else {
                cell_for(&f)?.init
            };
            Some((f, init))
        })
        .collect();
    let complete = input.fields_complete && field_init.len() == fields.len();
    // Every field gone, surely or on some paths: none of it can be used.
    if complete && !field_init.is_empty() && field_init.iter().all(|(_, i)| matches!(i, Init::Moved | Init::Maybe)) {
        let surely: Vec<String> = field_init.iter().filter(|(_, i)| *i == Init::Moved).map(|(f, _)| f.clone()).collect();
        let maybe: Vec<String> = field_init.iter().filter(|(_, i)| *i == Init::Maybe).map(|(f, _)| f.clone()).collect();
        // Every field of a Box's payload: its contents (surely, or some
        // fields on some paths only).
        if is_box {
            return Some(if maybe.is_empty() {
                hover_messages::state_box_contents_moved(rap.name(), false)
            } else {
                hover_messages::state_box_fields_maybe_gone(rap.name(), &surely, &maybe)
            });
        }
        if maybe.is_empty() {
            return Some(hover_messages::state_fields_all_moved(rap.name(), &surely));
        }
        let mut title = hover_messages::state_table_fields_maybe_gone(rap.name(), &surely, &maybe);
        if input.drops_rest_at_exit {
            title.push_str(&format!("; what is left in {} is dropped when it goes out of scope", styled_name_html(rap.name())));
        }
        return Some(title);
    }
    // The moved-out places, outermost only (`o.inner` when it moved out
    // whole, not also `o.inner.x`).
    let outermost = |list: &[String], also: &[String]| -> Vec<String> {
        list.iter()
            .filter(|m| !list.iter().chain(also.iter()).any(|o| m.starts_with(&format!("{}.", o))))
            .cloned()
            .collect()
    };
    let mut surely = outermost(&parts.moved, &[]);
    let mut maybe: Vec<String> = outermost(&parts.maybe, &surely).into_iter().filter(|m| !surely.contains(m)).collect();
    // A field that isn't whole though nothing in it is named: on every
    // path, or (its own cell says so) on some only.
    let mut partly = Vec::new();
    let mut partly_maybe = Vec::new();
    for (f, init) in &field_init {
        if surely.iter().chain(maybe.iter()).any(|n| n.trim_start_matches('*') == f || covers(f, n)) {
            continue;
        }
        match init {
            Init::Moved => surely.push(f.clone()),
            Init::Maybe => maybe.push(f.clone()),
            // (Its own cell knows whether what is gone from it is gone on
            // every path: `p.a[0]` of an array field, an enum payload.)
            Init::Partly if cell_for(f).is_none_or(|c| c.unnamed_maybe || c.may) => partly_maybe.push(f.clone()),
            Init::Partly => partly.push(f.clone()),
            _ => {}
        }
    }
    if surely.is_empty() && maybe.is_empty() && partly.is_empty() && partly_maybe.is_empty() {
        return None;
    }
    // "Its other fields still can" (be used), where the facts show it:
    // every place named was surely moved out (none may have been, no part
    // unnamed), and every other field holds its whole value on every path
    // here, lent at most shared.
    let retained: Vec<_> = field_init.iter().filter_map(|(field, init)| {
        let cell = cell_for(field)?;
        (*init == Init::Own && cell.parts.as_ref().is_none_or(|p| p.moved.is_empty() && p.maybe.is_empty())).then_some((field, cell))
    }).collect();
    let others_usable = complete && maybe.is_empty() && partly.is_empty() && partly_maybe.is_empty()
        && !retained.is_empty() && fields.iter().all(|field| {
            surely.iter().any(|moved| moved.trim_start_matches('*') == field || covers(field, moved))
                || retained.iter().any(|(name, cell)| *name == field
                    && cell.lent.iter().all(|l| matches!(l.kind, "shared" | "reserved")))
        });
    let mut title = hover_messages::state_table_partly_moved_hedged(
        rap.name(), &surely, &maybe, &partly, &partly_maybe, others_usable,
    );
    let names: Vec<_> = retained.iter().map(|(field, _)| styled_name_html(field)).collect();
    if let Some((last, first)) = names.split_last().filter(|_| cell.lent.is_empty()) {
        let names = if first.is_empty() { last.clone() } else { format!("{} and {last}", first.join(", ")) };
        title.push_str(&format!("&lt;br&gt;{} still owns {names}", styled_name_html(rap.name())));
    }
    Some(title)
}


/// Whole-value teaching plus optional syntax annotations from the adapter.
pub(super) struct OwnerValueInput<'a> {
    pub rap: &'a ResourceAccessPoint,
    pub cell: &'a Cell,
    pub loans: LoanLookup<'a>,
    pub sources: &'a dyn Fn(&BTreeSet<usize>) -> Vec<Option<String>>,
    pub holds_value: bool,
    pub unreached_value: bool,
    pub closure_result_holder: bool,
    pub uncertain_projected_store: bool,
    pub constraint_loans: &'a BTreeSet<usize>,
    pub enum_reference_holder: Option<bool>,
    pub fallback: &'a dyn Fn() -> String,
}

pub(super) fn owner_value_title(input: &OwnerValueInput<'_>) -> String {
    let (rap, cell) = (input.rap, input.cell);
    let name = rap.name();
    // Its initializer never completes (a closure call in it never returns):
    // the column's stroke holds no value, as its dots already say.
    if input.unreached_value {
        return format!("A preceding closure call never returns, so {} is never initialized and holds no value", styled_name_html(name));
    }
    let holds_value = || input.holds_value;
    if let Some(copy) = cell.option_ref_copy()
        .or_else(|| input.closure_result_holder.then_some(rap.is_copy_owner()))
    {
        let mut lenders = BTreeSet::new();
        let mut temporary = false;
        for loan in cell.holds.iter().chain(&cell.option_holds)
            .filter_map(|&id| (input.loans)(id))
        {
            match loan.source {
                "borrow" => { lenders.insert(Some(loan.projected.as_ref().map_or_else(|| styled_name_html(&loan.lender), hover_messages::projected_place_html))); }
                "temporary" => temporary = true,
                _ => {}
            }
        }
        return hover_messages::state_value_holds_loans(name, copy, &lenders.into_iter().collect::<Vec<_>>(), temporary, holds_value());
    } else if cell.holder_type == Some(crate::facts::schema::HolderType::Primitive) {
        return hover_messages::state_full_privilege_copyable(name);
    } else if rap.holds_borrow() && !cell.borrowed_from.is_empty() {
        let holds_value = holds_value();
        // An iterator can borrow data through raw pointers.
        let from = (input.sources)(&cell.borrowed_from);
        if input.uncertain_projected_store {
            let mut title = hover_messages::state_holder_starts_empty(name, holds_value);
            title.push_str(&hover_messages::state_holder_tracks(name, &from));
            return title;
        }
        let constraints: BTreeSet<_> = input.constraint_loans.iter().copied()
            .filter(|id| cell.holds.is_empty() || cell.holds.contains(id))
            .filter(|id| cell.borrowed_from.contains(id)).collect();
        if !constraints.is_empty() {
            let actual = (input.sources)(&cell.borrowed_from.difference(&constraints).copied().collect());
            let mut title = if actual.is_empty() && input.enum_reference_holder == Some(true) {
                hover_messages::state_holder_full_privilege(name, holds_value)
            } else if actual.is_empty() {
                hover_messages::state_holder_starts_empty(name, holds_value)
            } else {
                hover_messages::state_holder_borrows_from(name, &actual, holds_value)
            };
            title.push_str(&hover_messages::state_holder_tracks(name, &(input.sources)(&constraints)));
            return title;
        }
        return hover_messages::state_holder_borrows_from(name, &from, holds_value);
    } else if input.enum_reference_holder == Some(false) {
        return hover_messages::state_holder_starts_empty(name, holds_value());
    }
    (input.fallback)()
}


/// Loan identities, same-boundary carrier facts, and optional presentation
/// annotations for an owner stroke. Callbacks are lookups in those inputs;
/// neither renderer's event stream is available to the sentence code.
pub(super) struct OwnerLoanInput<'a> {
    pub rap: &'a ResourceAccessPoint,
    pub cell: &'a Cell,
    pub layout: &'a State,
    pub frozen: bool,
    pub arm: bool,
    pub loans: LoanLookup<'a>,
    pub holders: HolderLookup<'a>,
    pub display_place: &'a dyn Fn(&str) -> Option<String>,
    pub display_parts: &'a dyn Fn(&[String]) -> Vec<Option<String>>,
    pub sources: &'a dyn Fn(&BTreeSet<usize>) -> Vec<Option<String>>,
    pub kept_through_drop: &'a dyn Fn(usize, &str) -> bool,
    pub drop_holder: Option<&'a crate::facts::schema::DropLoanHolder>,
    pub iterator_restricts: &'a dyn Fn(&Lent) -> bool,
    pub or_alternative: bool,
    pub legacy: &'a dyn Fn() -> String,
    pub loop_iterator: &'a dyn Fn(&State) -> Option<String>,
    pub indexed_copy_holder: &'a dyn Fn(&ResourceAccessPoint, usize) -> bool,
}

pub(super) fn owner_loan_title(input: &OwnerLoanInput<'_>) -> (State, String, bool, bool) {
    let (rap, cell, layout, frozen, arm) = (input.rap, input.cell, input.layout, input.frozen, input.arm);
    let name = rap.name();
    let full = State::FullPrivilege { s: LineState::Full };
    let exclusive = cell.lent.iter().any(|l| matches!(l.kind, "mut" | "unique"));
    let mut state = if exclusive {
        State::RevokedPrivilege { to: ResourceTy::Anonymous, borrow_to: ResourceTy::Anonymous, prev_state: Box::new(full) }
    } else {
        State::PartialPrivilege { s: LineState::Full }
    };
    let loans: Vec<_> = cell.lent.iter().filter(|l| matches!(l.kind, "mut" | "unique") == exclusive).collect();
    let borrowed: BTreeSet<_> =
        loans.iter().filter_map(|l| (input.loans)(l.loan).map(|info| info.lender.as_str())).collect();
    let by: BTreeSet<_> = loans.iter().flat_map(|l| l.current.iter().map(String::as_str)).collect();
    let iterator = loans.first().and_then(|l| l.iterator)
        .is_some_and(|local| loans.iter().all(|l| l.iterator == Some(local)));
    let direct: BTreeSet<_> = loans
        .iter()
        .filter_map(|l| (input.loans)(l.loan)?.direct_holder.as_deref())
        .filter(|h| by.contains(h))
        .collect();
    let candidate = if direct.len() == 1 { direct.first() } else { by.first().filter(|_| by.len() == 1) };
    let holder = candidate.copied().filter(|h| loans.iter().all(|l| l.current.contains(*h)));
    let shown_holder = holder.and_then(|h| (input.display_place)(h));
    let holder = holder.filter(|_| shown_holder.is_some());
    let holder_rap = input.holders;
    let subject = borrowed.first().copied().filter(|_| borrowed.len() == 1);
    let inherited = subject.is_some_and(|p| p != name && rap.is_member());
    // Named as the one holding the borrow only where the facts prove it:
    // what the holder borrows is this place only (`result` of `longest(a,
    // b)` may point into either), and a `&T` can't hold a mutable borrow
    // (`let r2 = id(r)` downgrades it). Otherwise the title says only that
    // the place stays borrowed while the holder is in use.
    // It holds it where the borrow was assigned to it directly (`let r =
    // &s;`, `&mut s` into a field), not through a call's result (`longest(a,
    // b)` may return either; `id(r)` downgrades a `&mut`).
    let exact = holder.is_some_and(|h| {
        // (A closure's capture is its own: it holds what it captured.)
        if holder_rap(h).is_some_and(|r| r.is_closure()) {
            return true;
        }
        let sources = cell.holder_sources.get(h);
        borrowed.len() == 1 && loans.iter().all(|l| !(input.kept_through_drop)(l.loan, h)
            && (input.loans)(l.loan).is_some_and(|i|
            (i.direct_holders.iter().any(|d| d == h) || l.forwarded_to.contains(h))
                // A holder of a reborrow of one field can keep the
                // original loan of the whole aggregate live.
                && (!inherited || i.holder_stores.iter().any(|store| store.complete && store.place.name == h))
                && sources.is_some_and(|s| s.len() == 1 && s.iter().all(|&id| (input.loans)(id).is_some_and(|l| borrowed.contains(l.lender.as_str()))))))
            // (A `&T` downgraded from a `&mut` keeps a mutable loan live
            // but can't write: it isn't said to hold it.)
            && !(exclusive && holder_rap(h).is_some_and(|r| r.is_ref() && !r.is_mutref()))
    }) && !iterator;
    let exact_holder = shown_holder.as_deref().filter(|_| exact);
    let kept_by = shown_holder.as_deref().filter(|_| !exact && !iterator);
    let to = match exact_holder {
        _ if iterator => hover_messages::LentTo::LoopIterator,
        Some(h) if holder_rap(h).is_some_and(|r| r.is_closure()) => hover_messages::LentTo::Closure(h),
        Some(h) => hover_messages::LentTo::Var(h),
        None => hover_messages::LentTo::Unknown,
    };
    let whole = loans.iter().all(|l| (input.loans)(l.loan).is_some_and(|i| i.whole.contains(name)
        || i.lender_local == rap.owner_local() && i.private_fields.contains(name)));
    if !whole && !frozen && !matches!(layout, State::ResourceMoved { .. }) {
        state = layout.clone();
    }
    if cell.manually_taken.is_some() {
        let kind = if exclusive { "an exclusive" } else { "a shared" };
        let mut title = match exact_holder {
            Some(h) if !cell.may_lend => format!("{} holds {kind} borrow of the wrapper.", styled_name_html(h)),
            _ if cell.may_lend => format!("The wrapper may have {kind} borrow."),
            _ => format!("The wrapper has {kind} borrow."),
        };
        if let Some(h) = kept_by.filter(|_| !cell.may_lend) {
            title.push_str(&hover_messages::state_kept_borrowed_by(name, h));
        }
        return (state, title, whole, false);
    }
    let possible_sources = holder.and_then(|h| cell.holder_sources.get(h));
    let read_only = whole && !rap.may_have_interior_mut();
    let drop_holder = input.drop_holder;
    // A holder can keep a loan live for borrow checking while it holds
    // no reference (first() returns None) or points somewhere else.
    let checked_carrier = arm && !exclusive && kept_by.is_some() && drop_holder.is_none();
    let checker_shared = |checker: &str| {
        let place = if rap.holds_value() { "value" } else { "resource" };
        let name = styled_name_html(name);
        let mut text = format!("{checker} treats {name}'s {place} as shared here");
        if read_only {
            text.push_str(&format!(", so {name} is read-only while the borrow is live"));
        }
        text
    };
    // 2.x's title where its replay drew the same kind of loan and explains
    // the paths itself: a place an or-pattern's reference may borrow
    // (#565), "borrowed by r if the alternative that binds it matched".
    let imaginary = loans.iter().all(|l| (input.loans)(l.loan).is_some_and(|i| !i.runs));
    let same_kind = std::mem::discriminant(layout) == std::mem::discriminant(&state);
    let legacy = input.legacy;
    if same_kind && !imaginary && !frozen && !matches!(layout, State::ResourceMoved { .. }) && input.or_alternative {
        return (layout.clone(), legacy(), true, false);
    }
    // The places lent, as 2.x names them; a part named as the column itself
    // (`(t.0 as Some).0` is shown as `t.0`) is a loan of it.
    let parts: BTreeSet<String> = borrowed.iter().filter_map(|p| (input.display_place)(p)).collect();
    let whole = whole || (!parts.is_empty() && parts.iter().all(|p| p == name));
    let reserved = loans.iter().any(|l| l.kind == "reserved") && !exclusive;
    let unique = loans.iter().any(|l| l.kind == "unique");
    let mut title = if imaginary {
        hover_messages::state_imaginary_borrow(name, exclusive)
    } else if !whole {
        // Only a part of it (a field, an element) is borrowed: the part is
        // named, whatever the loan's kind (`p.a` reserved by `p.a.insert(..)`
        // leaves `p.b` usable).
        let kind = if unique { "unique" } else if exclusive { "mutable" } else if reserved { "reserved" } else { "shared" };
        let parts = (input.display_parts)(&borrowed.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>());
        let parts: Vec<_> = parts.into_iter().flatten().collect();
        hover_messages::state_lent_parts(name, &parts, exact_holder, kind, cell.may_lend)
    } else if reserved {
        let call =
            loans.iter().find(|l| l.kind == "reserved").and_then(|l| (input.loans)(l.loan)?.to_call.as_deref());
        if cell.may_lend || !loans.iter().all(|l| l.kind == "reserved") {
            format!("The borrow checker restricts changes to {} here. A two-phase mutable borrow can still allow reads before the call starts", styled_name_html(name))
        } else {
            hover_messages::state_reserved(name, call)
        }
    } else if cell.may_lend && exclusive {
        if loans.iter().all(|l| l.kind == "mut") {
            hover_messages::state_maybe_lent_out(name, false)
        } else {
            hover_messages::state_maybe_exclusive(name, false)
        }
    } else if drop_holder.is_some_and(|holder| holder.some_paths) {
        format!("The borrow checker counts a shared borrow of {} here", styled_name_html(name))
    } else if cell.may_lend {
        hover_messages::state_maybe_shared(name, exact_holder, rap.holds_value(), read_only, false)
    } else if loans.iter().all(|l| l.kind == "unique") {
        hover_messages::state_unique_lent(name, to)
    } else if exclusive && unique {
        format!("The borrow checker requires exclusive access to {} until the borrow ends", styled_name_html(name))
    } else if let Some(parent) = subject.filter(|p| *p != name && rap.is_member()).and_then(|p| (input.display_place)(p)) {
        hover_messages::state_lent_with_parent(name, &parent, exact_holder, exclusive, read_only)
    } else if iterator && loans.iter().any(|l| (input.iterator_restricts)(l)) {
        let me = styled_name_html(name);
        if exclusive {
            if loans.iter().all(|loan| loan.iterator_handoff.is_some()) {
                format!("The borrow checker keeps {me} exclusively borrowed during iteration. {me} can't be used until the borrow ends.")
            } else {
                hover_messages::state_borrowed_by_loop_iterator_holder(name, rap.holds_value(), true)
            }
        } else {
            format!("The borrow checker keeps {me} shared during iteration.")
        }
    } else if iterator {
        (!frozen && !exclusive).then(|| (input.loop_iterator)(&state)).flatten()
            .unwrap_or_else(|| hover_messages::state_borrowed_by_loop_iterator_holder(name, rap.holds_value(), exclusive))
    } else if let Some(h) = kept_by.filter(|h| exclusive && whole && possible_sources.is_some_and(|s| s.len() > 1)
        && holder_rap(h).is_some_and(|r| r.is_mutref())
        && loans.iter().all(|l| (input.loans)(l.loan).is_some_and(|i| i.direct_holder.as_deref() == Some(*h))))
    {
        return (state, hover_messages::state_repointed_lender(name, h, rap.holds_value()), true, false);
    } else if exclusive {
        hover_messages::state_lent_out(name, to, hover_messages::LentPlace::Owned { holds_value: rap.holds_value() }, None)
    } else if checked_carrier {
        checker_shared("The borrow checker")
    } else {
        hover_messages::state_shared_by(name, exact_holder, rap.holds_value())
    };
    let ambiguous = !exclusive && possible_sources.is_some_and(|sources| sources.len() > 1)
        && holder.is_some_and(|h| holder_rap(h).is_some_and(|r| r.is_ref())
            && loans.iter().all(|loan| (input.loans)(loan.loan).is_some_and(|info| info.via_call.iter().any(|p| p == h))));
    let duration_holder = kept_by.or_else(|| exact_holder.filter(|_| holder.is_some_and(|h|
        loans.iter().all(|loan| loan.forwarded_to.contains(h)))));
    let duration = duration_holder.filter(|_| whole && !imaginary && !cell.may_lend && drop_holder.is_none())
        .map(|h| {
            if ambiguous {
                let name = styled_name_html(name);
                let holder = styled_name_html(h);
                format!(". The borrow checker keeps {name} borrowed while {holder} is in use because {holder} could refer to more than one place")
            } else {
                let mut text = hover_messages::state_kept_borrowed_by(name, h);
                if !exclusive && read_only && holder_rap(h).is_some_and(|holder| loans.iter().any(|loan| (input.indexed_copy_holder)(holder, loan.loan))) {
                    text.push_str(&format!(". {} is read-only while the borrow is live", styled_name_html(name)));
                }
                text
            }
        });
    if let Some(duration) = &duration {
        if ambiguous {
            title = format!("{}. {}", duration.trim_start_matches(". "), checker_shared("It"));
        } else {
            title.push_str(duration);
        }
    }
    if let Some((h, sources)) = shown_holder.as_deref().zip(possible_sources).filter(|(_, s)| cell.may_lend && s.len() > 1) {
        let sources = (input.sources)(sources);
        if sources.len() > 1 {
            title.push_str(&hover_messages::state_loan_sources(h, &sources));
        }
    }
    let through: BTreeSet<_> = loans.iter().filter_map(|l| (input.loans)(l.loan)?.through.as_deref()).collect();
    if let Some(r) = through.first().filter(|_| {
        through.len() == 1 && loans.iter().all(|l| (input.loans)(l.loan).is_some_and(|i| i.through.is_some()))
    }).and_then(|r| (input.display_place)(r)) {
        title.push_str(&hover_messages::state_through(&r));
    }
    let keep_ownership = ambiguous && duration.is_some()
        || arm && !exclusive && !reserved && !imaginary && !iterator && !cell.may_lend
            && exact_holder.is_none() && drop_holder.is_none();
    (state, title, whole, keep_ownership)
}


pub(super) struct PartLoanInput<'a, 'cell> {
    pub rap: &'a ResourceAccessPoint,
    pub cell: &'a Cell,
    pub state: &'a State,
    pub related: &'a dyn Fn(&str) -> Option<&'cell Cell>,
    pub loans: LoanLookup<'a>,
    pub display_place: &'a dyn Fn(&str) -> Option<String>,
    pub part_name: &'a dyn Fn(&str) -> String,
    pub sources: &'a dyn Fn(&BTreeSet<usize>) -> Vec<Option<String>>,
    pub parts: &'a dyn Fn() -> Option<String>,
    pub value: &'a dyn Fn() -> String,
}

pub(super) fn part_loan_state(input: &PartLoanInput<'_, '_>) -> Option<(State, Option<String>)> {
    let (rap, cell, state, cell_for) = (input.rap, input.cell, input.state, input.related);
    use crate::facts::table::Init;
    if rap.is_ref() || rap.is_fn() || rap.is_closure() || !matches!(cell.init, Init::Own | Init::Partly) {
        return None;
    }
    let s = match state {
        State::FullPrivilege { s: LineState::Full } | State::PartialPrivilege { s: LineState::Full } |
        State::RevokedPrivilege { .. } => LineState::Full,
        _ => return None,
    };
    let col = rap.name();
    let rank = |kind: &str| match kind {
        "mut" | "unique" => 2,
        "reserved" => 1,
        _ => 0,
    };
    let strongest = cell.lent.iter().map(|l| rank(l.kind)).max()?;
    let strongest_loans = || cell.lent.iter().filter(|l| rank(l.kind) == strongest);
    if !strongest_loans().any(|l| (input.loans)(l.loan).is_some_and(|loan| loan.part_of.contains(col))) {
        return None;
    }
    // The loans, as the title says them: every part loan of the column
    // live here (the strongest sets the line's style; a weaker one, `y`
    // keeping `e.0` shared beside `e.1` mutable, is said too), each part
    // named as 2.x's columns name it (`(t.0 as Some).0` is `t.0`), never as
    // a MIR place.
    let mut parts: Vec<(String, &str, Option<String>, bool)> = Vec::new();
    let lenders: BTreeSet<&str> = cell.lent.iter().filter_map(|l| Some((input.loans)(l.loan)?.lender.as_str())).collect();
    for lent in &cell.lent {
        let loan = (input.loans)(lent.loan)?;
        // The eventual result of a call doesn't exist during reservation.
        // Name a holder only when its value keeps this loan on this path.
        let holder = (lent.kind != "reserved" && lent.holder != *col
            && cell_for(&lent.holder).is_some_and(|h| h.holds.contains(&lent.loan)))
            .then_some(lent.holder.as_str());
        // Said to hold the borrow itself ("p.a is borrowed by r") only where
        // the facts prove it, as `owner_loan_title` does: r took this loan
        // itself, it runs, and r can point to nothing else here (not after
        // `r = &other` on some path, not a `&T` keeping a `&mut` live).
        let exact = holder.is_some_and(|h| {
            loan.runs && loan.direct_holders.iter().any(|d| d == h)
                && cell.holder_sources.get(h).is_some_and(|src| !src.is_empty() && src.iter().all(|&id| (input.loans)(id).is_some_and(|l| lenders.contains(l.lender.as_str()))))
                && !(rank(lent.kind) == 2 && cell_for(h).and_then(|cell| cell.reference_type)
                    .is_some_and(|kind| !kind.mutable))
        });
        let shown = holder.and_then(|h| (input.display_place)(h));
        let place = loan.projected.as_ref().map_or_else(
            || hover_messages::part_name_html(&(input.part_name)(&loan.lender)),
            hover_messages::projected_place_html,
        );
        parts.push((place, lent.kind, shown, exact && loan.runs));
    }
    // A loan of a part 2.x's columns don't name (an enum's payload, shown
    // as the owner itself): the owner's own loan title says it.
    let whole_named = parts.iter().all(|(p, ..)| *p == styled_name_html(col));
    let behind_ref = strongest_loans().all(|l| (input.loans)(l.loan).is_some_and(|i| i.through.is_some()));
    // One loan held by a variable the facts prove holds it: who holds it.
    // Otherwise (several loans, which need not all be taken on one path: an
    // or-pattern's alternatives, arms lending different fields; a holder
    // that may hold something else; a loan on some paths only or on none
    // that runs): what the borrow checker counts, and while what is in use.
    let holders: BTreeSet<Option<&str>> = parts.iter().map(|(_, _, h, _)| h.as_deref()).collect();
    let holder = holders.first().copied().flatten().filter(|_| holders.len() == 1);
    let runs = cell.lent.iter().all(|l| (input.loans)(l.loan).is_some_and(|i| i.runs));
    let reason = match parts.as_slice() {
        [(place, kind, Some(h), true)] if !cell.may_lend => hover_messages::part_loan(place, kind, Some(h)),
        [(place, kind, None, _)] if !cell.may_lend && runs => hover_messages::part_loan(place, kind, None),
        [(place, kind, ..)] if cell.may_lend && runs => hover_messages::part_loan_maybe(place, kind, holder),
        _ => {
            let mut by_kind: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
            for (place, kind, ..) in &parts {
                by_kind.entry(*kind).or_default().insert(place.clone());
            }
            // (Strongest first: "e.1 as mutably borrowed and e.0 as immutably borrowed".)
            let mut groups: Vec<(&str, Vec<String>)> = by_kind.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect();
            groups.sort_by_key(|(k, _)| std::cmp::Reverse(rank(k)));
            hover_messages::part_loans_counted(&groups, holder)
        }
    };
    // The owner's own clause first, as where nothing is lent: what was
    // moved out of it, or that it owns its value (holds a copyable value,
    // borrows from ..).
    let partly = (input.parts)();
    let moved = partly.is_some() || cell.init == Init::Partly;
    let teaching = partly.unwrap_or_else(|| {
        if cell.init == Init::Partly {
            hover_messages::state_unnamed_part(col, cell.unnamed_maybe || cell.may)
        } else {
            (input.value)()
        }
    });
    let mut title = hover_messages::state_part_lent(&teaching, col, &reason, strongest == 2, behind_ref, moved);
    if let Some((h, sources)) = cell.may_lend.then(|| {
        let h = cell.lent.first()?.holder.as_str();
        let sources = cell.holder_sources.get(h)?;
        (sources.len() > 1 && cell.lent.iter().all(|loan| loan.holder == h))
            .then_some((h, sources))
    }).flatten() {
        let sources = (input.sources)(sources);
        if sources.len() > 1 {
            title.push_str(&hover_messages::state_loan_sources(h, &sources));
        }
    }
    // Keep the teaching clause where every restricting loan is a reborrow
    // through one reference (`*h.r`, taken through `h.r`).
    let through: BTreeSet<_> = strongest_loans().filter_map(|l| (input.loans)(l.loan)?.through.as_deref()).collect();
    if let Some(r) = through.first().filter(|_| through.len() == 1 && behind_ref).and_then(|r| (input.display_place)(r)) {
        title.push_str(&hover_messages::state_through(&r));
    }
    let st = if strongest == 2 {
        State::RevokedPrivilege { to: ResourceTy::Anonymous, borrow_to: ResourceTy::Anonymous,
            prev_state: Box::new(State::FullPrivilege { s }) }
    } else {
        State::PartialPrivilege { s }
    };
    Some((st, (!whole_named).then_some(title)))
}


pub(super) struct OwnerSegmentInput<'a> {
    pub rap: &'a ResourceAccessPoint,
    pub cell: &'a Cell,
    pub layout: &'a State,
    pub imaginary: bool,
    pub arm: bool,
    pub stacked: bool,
    pub trunk_ends_at_fields: bool,
    pub full_title: &'a dyn Fn() -> String,
    pub value: &'a dyn Fn() -> String,
    pub parts: &'a dyn Fn() -> Option<String>,
    pub part_loan: &'a dyn Fn() -> Option<(State, Option<String>)>,
    pub loan: &'a dyn Fn(bool) -> (State, String, bool, bool),
    pub drop_holder: Option<&'a crate::facts::schema::DropLoanHolder>,
}

pub(super) fn owner_segment_of(input: &OwnerSegmentInput<'_>) -> Option<(State, String)> {
    let (rap, cell, layout, imaginary, arm, stacked) = (input.rap, input.cell, input.layout, input.imaginary, input.arm, input.stacked);
    let name = rap.name();
    let full = State::FullPrivilege { s: LineState::Full };
    if !imaginary && !arm && cell.init == Init::Partly
        && matches!(rap, ResourceAccessPoint::Struct(Struct { is_box: false, .. }))
        && input.trunk_ends_at_fields
    {
        return None;
    }
    match cell.init {
        // Borrow checking still counts a checked-only path that keeps a
        // value: a use is E0382 and the scope end tests a drop flag.
        Init::Moved if cell.borrowck_maybe && !arm =>
            return Some((State::FullPrivilege { s: LineState::Uninit }, hover_messages::state_moved_out(name, rap.holds_value()))),
        Init::Moved => return None,
        Init::Unassigned => return Some((State::FullPrivilege { s: LineState::Uninit }, hover_messages::state_uninitialized(name))),
        Init::Maybe => {
            let title = if cell.mixed_init.is_some() {
                hover_messages::state_maybe_init(name, cell)
            } else if cell.cause == Some("imaginary") && !rap.holds_value() && !rap.is_ref() {
                format!("{}. {}", (input.full_title)(), hover_messages::state_maybe(name, cell.cause))
            } else if cell.always_assigned && cell.cause == Some("unassigned") {
                hover_messages::state_imaginary_unassigned(name)
            } else {
                hover_messages::state_maybe(name, cell.cause)
            };
            return Some((layout.clone(), title));
        }
        Init::Own | Init::Partly => {}
    }
    if let Some(taken) = &cell.manually_taken {
        let mut title = hover_messages::state_manually_taken(name, &taken.inner, taken.maybe, rap.is_copy_owner());
        let wrapper = if cell.lent.is_empty() {
            full
        } else {
            let (state, borrow, ..) = (input.loan)(false);
            title.push(' ');
            title.push_str(&borrow);
            state
        };
        return Some((State::ManuallyTaken { wrapper: Box::new(wrapper) }, title));
    }
    // A live loan of a part (a field, an element, a capture of one) restricts
    // the whole owner column, worded by the part (P1-3b).
    let part_loan = (!imaginary).then(|| (input.part_loan)()).flatten();
    let part_loan_style = match part_loan {
        Some((st, Some(title))) => return Some((st, title)),
        Some((st, None)) => Some(st),
        None => None,
    };
    let parts = (input.parts)();
    let whole_title = parts.is_none() && cell.init == Init::Own;
    let mut title = parts.unwrap_or_else(|| {
        if cell.init == Init::Partly {
            hover_messages::state_unnamed_part(name, cell.unnamed_maybe || cell.may)
        } else {
            (input.value)()
        }
    });
    if cell.lent.is_empty() {
        return Some((part_loan_style.unwrap_or(full), title));
    }
    let (state, mut loan_title, whole, keep_ownership) = (input.loan)(imaginary);
    if !imaginary {
        if let Some(holder) = input.drop_holder {
            append_drop_holder(&mut loan_title, name, holder);
        }
    }
    if !whole_title || !whole || cell.option_ref_copy().is_some() || stacked
        || keep_ownership
    {
        // The value's own loans and a borrow of the value can coexist.
        title.push_str(". ");
        title.push_str(&loan_title);
    } else {
        title = loan_title;
    }
    // (A loan of an enum's payload restricts the owner's line, P1-3b.)
    Some((part_loan_style.unwrap_or(state), title))
}

fn append_drop_holder(title: &mut String, name: &str, holder: &crate::facts::schema::DropLoanHolder) {
    let start = if holder.some_paths { ". On some paths, the" } else { ". The" };
    let clause = format!("{start} borrow checker keeps {} borrowed until the old value of {} is dropped",
        styled_name_html(name), styled_name_html(&holder.name));
    if !title.contains(&clause) {
        title.push_str(&clause);
    }
}


pub(super) struct PlannedSegmentInput<'a> {
    pub rap: &'a ResourceAccessPoint,
    pub state: &'a State,
    pub cell: crate::facts::table::RowCell<'a>,
    pub reference: &'a dyn Fn(&Cell) -> (State, String),
    pub owner: &'a dyn Fn(&Cell) -> Option<(State, String)>,
    pub full_title: &'a dyn Fn() -> String,
    pub fallback: &'a dyn Fn() -> String,
}

pub(super) fn planned_segment(input: &PlannedSegmentInput<'_>) -> Option<(State, String)> {
    let (rap, state) = (input.rap, input.state);
    if matches!(state, State::FullPrivilege { s: LineState::ReferenceEnded }) {
        let title = state.print_message_with_name(rap.name());
        return Some((state.clone(), title));
    }
    match input.cell {
        Ok(cell) if rap.is_ref() && cell.init == Init::Maybe =>
            Some((state.clone(), hover_messages::state_maybe_init(rap.name(), cell))),
        Ok(cell) if rap.is_ref() => Some((input.reference)(cell)),
        // A closure moved on some paths only (an FnOnce call in one branch):
        // say so, and what it owns on the paths that keep it.
        Ok(owner) if rap.is_closure() && owner.init == Init::Maybe => {
            let holds = (input.full_title)();
            let title = match owner.cause {
                Some("moved") => format!("{}. On a path where it still holds the closure, {holds}",
                    hover_messages::state_maybe(rap.name(), owner.cause)),
                _ => hover_messages::state_maybe(rap.name(), owner.cause),
            };
            Some((state.clone(), title))
        }
        Ok(owner) if !rap.is_closure() => (input.owner)(owner),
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
            Some((state.clone(), title))
        }
        _ => {
            let title = (input.fallback)();
            Some((state.clone(), title))
        }
    }
}


/// The model identified a moved MIR operand projected from this column's
/// local. It need not expose a student-facing name for the projection.
pub(super) struct ProjectedMoveInput<'a> { pub name: &'a str }

pub(super) fn projected_move_title(input: &ProjectedMoveInput<'_>) -> String {
    format!("A value is moved out of {}", styled_name_html(input.name))
}
