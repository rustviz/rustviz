//! Specific events for strokes whose conservative loan set alone would
//! suggest a stale reference. The title selects a template, never an
//! identity. Only compiler sites and table loans select the event.
use super::*;
use crate::facts::draw_model::{LaneSpan, PlaceModel};
use crate::facts::selection::Change;
use rustc_middle::mir::Local;

pub(super) fn name(body: &SingleBody, local: Local) -> Option<String> {
    let s = body.model.place_wording(&PlaceId::local(local))?;
    (!s.is_empty() && !s.starts_with('(')).then(|| styled_name_html(s))
}

fn location(p: SegmentPoint) -> Location {
    match p {
        SegmentPoint::Before(at) | SegmentPoint::After(at) | SegmentPoint::Edge { from: at, .. } => at,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn stroke(
    body: &SingleBody,
    table: &StateTable,
    place: &PlaceModel,
    lane: &Leg,
    span: &LaneSpan,
    rows: std::ops::Range<usize>,
    state: &Permission,
    entering: bool,
    returns: bool,
    what: &str,
    title: &str,
) -> Option<String> {
    let sel = &body.selection;
    if place.locals.len() != 1 {
        return None;
    }
    let local = *place.locals.first()?;
    let label = |l| name(body, l);
    let me = label(local)?;
    let point = |s| body.model.sites.resolved_point(s).map(location);
    let start = point(span.sites.from?)?;
    let end = point(span.sites.to?)?;
    let order = &body.model.exec_order;
    let touches = |at| at == start || at == end || span.sites.through.iter().any(|&s| point(s) == Some(at));
    let contains =
        |at| touches(at) || (order.strictly_acyclic_reaches(start, at) && order.strictly_acyclic_reaches(at, end));
    let cells = || stroke_cells(body, table, place, lane, rows.clone(), state, entering);
    if returns && start == end && title.contains(" is reserved for a mutable borrow by the call to ") {
        for l in cells().cells.iter().flat_map(|(_, c)| &c.lent) {
            let info = table.loan(body.function, l.loan)?;
            if !order.dominates(start, info.activation?) || !order.dominates(info.issue?, start) {
                continue;
            }
            let call = info.to_call.as_deref()?;
            let old = crate::svg_generator::hover_messages::state_reserved(&place.name, Some(call));
            let before = title.strip_suffix(&old)?;
            let call = styled_name_html(call);
            return Some(format!("{before}Returning skips {call} and ends its reservation of {me}"));
        }
    }

    // A branch-local final read, a reborrow carried into a call, or a
    // reference moved into the result of a loop. Never extend a claim to
    // the caller or to uses of some other copy.
    if title.starts_with(&format!("{me} holds ")) && title.contains(" reference to ") {
        if let Some((_, call)) = sel.last_call.get(&local).filter(|(at, _)| {
            touches(*at) && title.contains("shared reference to the caller's value") && cells().cells.is_empty()
        }) {
            return Some(format!(
                "After {}, this path no longer uses {me}, a shared reference to the caller's value",
                styled_name_html(call)
            ));
        }
        if let Some((_, call)) = sel.through_call.get(&local).filter(|(at, _)| {
            sel.switches.iter().any(|s| s.block == end.block && sel.order[at] > sel.order[s])
                && sel.last_call.get(&local).is_some_and(|(last, _)| last.block == at.block)
        }) {
            let w = sel
                .writes
                .iter()
                .find(|w| w.holder == local && w.at == start && w.mutable && !w.some && w.suffix.is_empty())?;
            return Some(format!(
                "{me} holds a mutable reference to {}. {} reborrows through {me} until it returns",
                label(w.target)?,
                styled_name_html(call)
            ));
        }
        if let Some(&(target, false)) = sel.skipped.get(&end).filter(|_| sel.unused_reads.contains(&(end, local))) {
            let w = sel.writes.iter().find(|w| {
                w.at == start && w.holder == local && w.target == target && !w.mutable && !w.some && w.suffix.is_empty()
            })?;
            let t = label(w.target)?;
            return Some(format!(
                "The shared reference {me} points to {t}. Here {t} is nonempty, so Rust skips the read"
            ));
        }
        if let Some([.., (a, x), (b, y)]) =
            sel.reborrows.get(&local).filter(|_| sel.pair.contains(&local)).map(Vec::as_slice)
        {
            if title.contains("the caller's value")
                && x == y
                && touches(*a)
                && touches(*b)
                && !order.can_reach(*a, *b)
                && !order.can_reach(*b, *a)
            {
                return Some(format!(
                    "Both arms reborrow the caller's value through {}. {me} holds that mutable reference",
                    label(*x)?
                ));
            }
        }
        if let Some(swap) = sel
            .writes
            .iter()
            .find(|w| w.holder == local && matches!(w.change, Change::Swap) && w.suffix.is_empty() && contains(w.at))
        {
            let d = sel.writes.iter().rev().find(|w| {
                matches!(w.change, Change::Destructor)
                    && w.suffix.is_empty()
                    && w.target == swap.target
                    && sel.order[&w.at] < sel.order[&swap.at]
                    && contains(w.at)
            })?;
            if swap.mutable
                || d.mutable
                || !sel.writes.iter().any(|a| a.at == swap.at && a.holder == d.holder && a.previous == Some(d.target))
            {
                return None;
            }
            return Some(format!(
                "Drop changes {} from &amp;{} to &amp;{}. The swap replaces {me}'s shared reference to {} with &amp;{}",
                label(d.holder)?,
                label(d.previous?)?,
                label(d.target)?,
                label(swap.previous?)?,
                label(swap.target)?
            ));
        }
    }
    if title.contains(" is mutably borrowed by ") && title.contains("can't be used until the borrow ends") {
        for &(at, k, r) in &sel.handoff {
            if contains(at)
                && cells()
                    .cells
                    .iter()
                    .flat_map(|(_, c)| &c.lent)
                    .any(|l| l.holder_place.as_ref().is_some_and(|h| h.local == k))
            {
                return Some(format!(
                    "{} takes over {}'s borrow. {me}'s {what} can't be used until that borrow ends",
                    label(r)?,
                    label(k)?
                ));
            }
        }
    }

    if title.contains("A write through a mutable reference can change whether")
        || title.contains("A write through an alias can change")
    {
        for w in sel.writes.iter().filter(|w| w.holder == local) {
            match w.change {
                Change::Swap if contains(w.at) && !w.some && !w.mutable && w.via.is_some() && w.previous.is_some() => {
                    let via = label(w.via?)?;
                    return Some(format!(
                        "A reference slot in {me} is mutably borrowed by {via}. The swap replaces &amp;{} with &amp;{}",
                        label(w.previous?)?,
                        label(w.target)?
                    ));
                }
                Change::Via(l) if w.at == start && !w.some && !w.suffix.is_empty() => {
                    let (prefix, _) = title.split_once("A write through an alias can change")?;
                    let prefix = prefix
                        .strip_prefix(&format!(
                            "{me} owns a value that can hold references ({me} isn't a reference itself). "
                        ))
                        .unwrap_or(prefix);
                    return Some(format!(
                        "{prefix}Writing through {} sets {me}{} to &amp;{}",
                        label(l)?,
                        w.suffix,
                        label(w.target)?
                    ));
                }
                Change::Assign
                    if w.some
                        && w.mutable
                        && w.suffix.is_empty()
                        && sel.order.get(&start).is_some_and(|i| sel.order[&w.at] <= *i) =>
                {
                    if sel
                        .pushes
                        .iter()
                        .any(|(a, t)| *t == w.target && sel.order[a] > sel.order[&start] && sel.order[a] < w.until)
                    {
                        return Some(format!(
                            "{me} holds Some(&amp;mut {0}). push changes {0}, leaving the reference in place",
                            label(w.target)?
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    if title.starts_with(&me)
        && title.contains(" is being shared by one or more variables. ")
        && title.ends_with(" holds a shared borrow")
    {
        for w in sel.writes.iter().filter(|w| w.target != local && !w.some && contains(w.at)) {
            let holder = label(w.holder)?;
            let t = label(w.target)?;
            if w.previous == Some(local) && sel.guards.contains(&w.at) && w.suffix.is_empty() {
                return Some(format!("The guard switches {holder} from {me} to {t}, even on failure. Rust treats {me}'s {what} as read-only during the borrow"));
            }
            if !cells()
                .cells
                .iter()
                .flat_map(|(_, c)| &c.lent)
                .any(|l| l.holder_place.as_ref().is_some_and(|h| h.local == w.holder))
            {
                continue;
            }
            let action = match &w.change {
                Change::Call(call) => styled_name_html(call),
                Change::Via(_) => "The write".into(),
                _ => continue,
            };
            return Some(format!(
                "{action} redirects {holder}{} to {t}. Rust keeps {me}'s {what} read-only during the borrow",
                w.suffix
            ));
        }
    }
    if title.contains("the borrow checker considers loans from different paths") && title.contains(" borrowed here ") {
        let from = *sel.order.get(&start)?;
        let loans = cells();
        let holders = loans
            .cells
            .iter()
            .flat_map(|(_, c)| &c.lent)
            .filter_map(|l| l.holder_place.as_ref().map(|p| p.local))
            .collect::<BTreeSet<_>>();
        let w = sel.writes.iter().rev().find(|w| {
            sel.order[&w.at] <= from
                && from < w.until
                && (holders.contains(&w.holder) || holders.is_empty() && w.at == start)
        })?;
        if !sel.switches.iter().any(|at| sel.order[at] < sel.order[&w.at]) || holders.len() > 1 {
            return None;
        }
        let h = label(w.holder)?;
        let t = label(w.target)?;
        let relation = if w.some {
            let m = if w.mutable { "mut " } else { "" };
            format!("{h}{} holds Some(&amp;{m}{t})", w.suffix)
        } else if w.mutable {
            format!("{h}{} mutably borrows {t}", w.suffix)
        } else {
            format!("{h}{} points to {t}", w.suffix)
        };
        let owner = crate::svg_generator::hover_messages::state_full_privilege(&place.name);
        let prefix = if title.starts_with(&owner) { format!("{owner}. ") } else { String::new() };
        let restriction = if title.contains("may be mutably borrowed here") {
            format!("{me} can't be used until the borrow ends")
        } else if title.contains("is read-only") {
            format!("{me}'s {what} stays read-only until the borrow ends")
        } else {
            return None;
        };
        return Some(format!("{prefix}{relation}. Rust checks every path, so {restriction}"));
    }
    None
}

// An unlabeled gray connector has no executable site. Only describe
// the enclosing run, using the sole compiler holder of this lender.
pub(super) fn gray(
    body: &SingleBody,
    table: &StateTable,
    place: &PlaceModel,
    what: &str,
    title: &str,
) -> Option<String> {
    if !title.contains("the borrow checker considers loans from different paths")
        || !title.contains("may be immutably borrowed here")
        || !title.contains("On some paths, ")
    {
        return None;
    }
    let [p] = body.model.sites.places[place.place_ix.0 as usize].typed.as_slice() else {
        return None;
    };
    let holders = table
        .loans(body.function)
        .filter(|(_, l)| l.lender_place.as_ref() == Some(p))
        .flat_map(|(_, l)| l.holders.iter().map(|h| h.local))
        .collect::<BTreeSet<_>>();
    let mut events = body.selection.writes.iter().filter(|w| holders.contains(&w.holder));
    let w = events.next()?;
    if !w.suffix.is_empty() || w.some || w.mutable || w.target == p.local || events.next().is_some() {
        return None;
    }
    Some(format!(
        "In this run, {} points to {}. Rust also keeps {}'s {what} read-only while the borrow is live",
        name(body, w.holder)?,
        name(body, w.target)?,
        name(body, p.local)?
    ))
}

pub(super) fn chain(body: &SingleBody, table: &StateTable, place: &PlaceModel, note: &BodyNote) -> Option<String> {
    let BodyNote::ChainFailUse { loans, uses, path: crate::svg_generator::data::FailPath::NoElse, .. } = note else {
        return None;
    };
    let [_, _] = uses.as_slice() else { return None };
    if !uses.iter().any(|u| u.binding) || uses.iter().any(|u| u.mutable) {
        return None;
    }
    let &(l, _, x, n) = body.selection.length_tests.iter().find(|&&(l, at, _, _)| {
        place.locals.contains(&l)
            && loans.iter().any(|&k| table.loan(body.function, k).is_some_and(|info| info.issue == Some(at)))
    })?;
    let length = if n == 1 { "one byte".to_owned() } else { format!("{n} bytes") };
    Some(format!("Rust borrows {} for the pattern. Only strings longer than {length} reach is_some. Failure skips the body. If {} was bound, it goes out of scope",name(body,l)?,name(body,x)?))
}
