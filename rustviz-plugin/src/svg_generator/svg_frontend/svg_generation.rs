extern crate handlebars;

use crate::svg_generator::data::{branch_is_collapsed, is_param_value_line, note_member_borrows, returned_closure, ExtBranchData, ExternalEvent, ResourceAccessPoint, ResourceAccessPoint_extract, ResourceTy, StaticLender, Visualizable, VisualizationData, FIRST_ROW_Y, OLD_FIRST_ROW_Y, LINE_SPACE};
use crate::svg_generator::svg_frontend::{code_panel, rv_attrs, timeline_panel};
use handlebars::Handlebars;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write;
use crate::svg_generator::svg_frontend::templates::*;
use crate::svg_generator::svg_frontend::themes::theme_css;
use log::info;
use crate::svg_generator::hover_messages::escape_tooltip_attrs;

#[derive(Serialize)]
struct SvgData {
    visualization_name: String,
    css: String,
    code: String,
    fact_failure_note: String,
    diagram: String,
    tl_id: String,
    tl_width: i32,
    height: i32,
    /// Attributes for the timeline's root `<svg>` that draw nothing
    /// (`rv_attrs::invalid_states_attr`).
    tl_rv: String,
}

/// Empty space kept below the last code line's text baseline, in px.
const BOTTOM_MARGIN: i32 = 25;

fn sort_branch_external_events(b_data: & mut ExtBranchData) {
    // sort first,
    for (_, event_vec) in b_data.line_map.iter_mut() {
        event_vec.sort_by(by_rap_hashes);
    }
    
    // then recurse
    for (_, ev) in b_data.e_data.iter_mut() {
        match ev {
            ExternalEvent::Branch { branches, ..} => {
                for branch in branches {
                    sort_branch_external_events(branch);
                }
            }
            _ => {}
        }
    }
}

/// The order `sort_line_map_events` / `sort_branch_external_events` draw
/// one line's stacked arrows in: by the hashes of their target, then their
/// source.
fn by_rap_hashes(a: &ExternalEvent, b: &ExternalEvent) -> std::cmp::Ordering {
    let (af, at) = ResourceAccessPoint_extract(a);
    let (bf, bt) = ResourceAccessPoint_extract(b);
    at.hash().cmp(&bt.hash()).then(af.hash().cmp(&bf.hash()))
}

/// A move or copy into a call: drawn first among the top-level line's
/// arrows (#200).
fn moves_into_fn(e: &ExternalEvent) -> bool {
    matches!(e, ExternalEvent::Move { .. } | ExternalEvent::Copy { .. })
        && ResourceAccessPoint_extract(e).1.extract_rap().map_or(false, |rap| rap.is_fn())
}

/// Puts each borrow end in a line's stacked arrows right after the borrow
/// of the same reference from the same lender that the line also draws
/// (`let a = &mut s; let b = &mut s;`: a's end comes between the two
/// borrows, #1529). Sorted by column, the end (into s) was drawn first,
/// level on the row, above the borrow it ends.
fn ends_after_own_borrows(evs: &mut Vec<ExternalEvent>) {
    let pair = |e: &ExternalEvent| {
        let (f, t) = ResourceAccessPoint_extract(e);
        Some((*f.extract_rap()?.hash(), *t.extract_rap()?.hash()))
    };
    let mut k = 0;
    while k < evs.len() {
        let is_end = matches!(evs[k], ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. });
        let borrow = |b: &ExternalEvent| matches!(b, ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. });
        // (Only with another reference's borrow of the lender in the stack:
        // a reference re-borrowing its own lender gives the old loan back
        // first.)
        let at = pair(&evs[k]).filter(|(h, l)| is_end && h != l
            && evs.iter().any(|b| borrow(b) && pair(b).is_some_and(|(bl, bh)| bl == *l && bh != *h)))
            .and_then(|(h, l)| evs.iter().rposition(|b| borrow(b) && pair(b) == Some((l, h))));
        match at {
            Some(b) if b > k => {
                let e = evs.remove(k);
                evs.insert(b, e);
            }
            _ => k += 1,
        }
    }
}

/// The rows a line's stacked arrows (`evs`, one line map entry) reach
/// below the line's own row. Each arrow dips a row per arrow drawn before
/// it (`timeline_panel::arrow_order_of`), except the end of a borrow whose
/// lender has no column (`let r = &compute();`: an arrow from r to r
/// pointing into empty space), which is always drawn level on the row. So
/// the rows needed run down to the last arrow in drawing order that isn't
/// such an end: n of those ends on one line need none, where they used to
/// get n - 1 empty rows (#1364). `top_level`: the line map is the
/// function's own, which `sort_line_map_events` sorts after placement;
/// an arm's is drawn in the order `mutate_branch_lines` leaves it (the
/// timeline draws the copies of the arms made during placement, so
/// `sort_branch_external_events` doesn't reach them).
fn stacked_arrow_rows(evs: &[ExternalEvent], top_level: bool) -> usize {
    let mut drawn = evs.to_vec();
    if top_level {
        drawn.sort_by(by_rap_hashes);
        drawn.sort_by_key(|e| !moves_into_fn(e));
        ends_after_own_borrows(&mut drawn);
    }
    drawn.iter()
        .rposition(|e| !matches!(e,
            ExternalEvent::StaticDie { from, to, .. } | ExternalEvent::MutableDie { from, to, .. }
                if from.is_same_underlying(to)))
        .unwrap_or(0)
}

/// Splits the arrows that share one source line (and so get stacked
/// rows: the first straight on the line's row, the others as
/// trapezoids dipping into extra rows below) into the ones that stay
/// stacked from the line's first row and the ends of borrows that
/// *start* on this same line. Those ends move to a row of their own
/// below the stack, together with the line's events that come after
/// the borrow (#371). Without that, a match arm `Some(s) =>
/// println!("{}", s),` on `&opt` drew `s`'s borrow ending on the
/// first row, above the row where `println!` reads through `s`.
/// `in_arm`: the group is an arm's line map.
fn split_same_line_borrow_ends(
    group: &[ExternalEvent],
    arm: Option<&ExtBranchData>,
    layout: &crate::event_order::RowLayout,
) -> (Vec<ExternalEvent>, Vec<ExternalEvent>) {
    let in_arm = arm.is_some();
    let rap_hash = |r: &ResourceTy| r.extract_rap().map(|r| *r.hash());
    let ends = |e: &ExternalEvent| -> Option<(u64, u64)> {
        let (from, to) = ResourceAccessPoint_extract(e);
        Some((rap_hash(from)?, rap_hash(to)?))
    };
    let borrows: Vec<(u64, u64)> = group.iter()
        .filter(|e| matches!(e, ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. }))
        .filter_map(|e| ends(e))
        .collect();
    let is_end = |e: &ExternalEvent| matches!(e, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. });
    // An end that comes before a later borrow of the same lender on the
    // line that its loan can't overlap (`let a = &mut s; let b = &mut s;`,
    // `let r = &s; let m = &mut s;`) stays between the two, in the first rows. Moved below the
    // stack, s was borrowed by both at once (#1529).
    let before_conflicting_borrow = |k: usize| {
        let e = &group[k];
        let Some((h, l)) = ends(e).filter(|_| is_end(e)) else { return false };
        let mutable = matches!(e, ExternalEvent::MutableDie { .. });
        group[k + 1..].iter().any(|b| matches!(b, ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. })
            && (mutable || matches!(b, ExternalEvent::MutableBorrow { .. }) || layout.precedes(e.get_id(), b.get_id()))
            && ends(b).is_some_and(|(bf, bt)| bf == l && bt != h))
    };
    let ends_a_borrow_here = |e: &ExternalEvent| is_end(e) && ends(e).map_or(false, |(f, t)| {
        f != t && borrows.iter().any(|&(bf, bt)| (bf, bt) == (f, t) || (bf, bt) == (t, f))
    });
    // When the stack does split, the end of a reference the line gives
    // that borrow to (`let r = x;` after `Some(x) = v.first()` on one
    // line) goes below it too: drawn on the first rows, it came before r
    // got its value (#1426).
    let split = group.iter().any(ends_a_borrow_here);
    let received: Vec<u64> = group.iter()
        .filter(|e| matches!(e, ExternalEvent::Copy { .. } | ExternalEvent::Move { .. }))
        .filter_map(|e| ResourceAccessPoint_extract(e).1.extract_rap().filter(|r| r.is_ref()).map(|r| *r.hash()))
        .collect();
    let ends_a_received_borrow = |e: &ExternalEvent| {
        // Splitting an arm-local handoff makes the new reference’s live
        // interval visible. A move across the arm boundary can have its
        // scope exit in another drawing list. Keep that handoff together.
        let moved_in = || arm.is_some_and(|arm| group.iter().any(|g| {
            let ExternalEvent::Move { from, to, .. } = g else { return false };
            to == ResourceAccessPoint_extract(e).0 && layout.precedes(g.get_id(), e.get_id())
                && [from, to].iter().all(|p| p.extract_rap().is_some_and(|r| arm.decl_vars.contains(r)))
        }));
        is_end(e) && ends(e).is_some_and(|(f, t)| f != t && received.contains(&f)) && (split || moved_in())
    };
    let mut moved: Vec<bool> = group.iter().enumerate()
        .map(|(k, e)| layout.later_field_effects.contains(&e.get_id())
            || (ends_a_borrow_here(e) || ends_a_received_borrow(e)) && !before_conflicting_borrow(k))
        .collect();
    // The end of a reference that one of those ends gives its loan back
    // to (`let m2 = &mut *m; let r2 = &*m2;`, both ending on that line):
    // it comes after r2's end, on the same row, not on the line's first
    // row, above the end that gives it its loan back (#1415).
    loop {
        let lenders: Vec<u64> = group.iter().zip(&moved).filter(|(_, m)| **m)
            .filter_map(|(e, _)| ends(e)).map(|(_, t)| t).collect();
        let mut changed = false;
        for (e, m) in group.iter().zip(moved.iter_mut()) {
            // (In an arm, also a reference parameter's end, its loan the
            // caller's, `vr.push(r)` with vr holding a loan of s too,
            // #1512.)
            let (from, to) = ResourceAccessPoint_extract(e);
            let caller_end = in_arm && rap_hash(to).is_none();
            if !*m && is_end(e) && rap_hash(from).is_some_and(|f| (caller_end || rap_hash(to).is_some_and(|t| t != f)) && lenders.contains(&f)) {
                *m = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // An arrow out of a lender listed after the end that gives it back
    // (`drop(arr)` in `let r = &arr; drop(arr);`, or a one-line arm
    // `[x, ..] => drop(arr)` on `match &arr` whose x is never used, #1503)
    // happens after the borrow is over: it goes below with the end. Drawn
    // on the first row, it moved arr on the dot that lends it, and the
    // borrow came back to it after the move.
    if split {
        for j in 0..group.len() {
            if moved[j] || is_end(&group[j]) || layout.field_generations.contains_key(&group[j].get_id()) {
                continue;
            }
            let Some(src) = rap_hash(ResourceAccessPoint_extract(&group[j]).0) else { continue };
            if (0..j).any(|i| moved[i] && is_end(&group[i]) && ends(&group[i]).is_some_and(|(_, t)| t == src)) {
                moved[j] = true;
            }
        }
    }
    // The usual split puts the end of a borrow made here below the
    // stack. A compiler-proved earlier release belongs above the later
    // release, even when it was made on this line.
    for (i, early) in group.iter().enumerate() {
        for (j, late) in group.iter().enumerate() {
            if layout.shared_release_order.contains(&(early.get_id(), late.get_id())) {
                moved[i] = false;
                moved[j] = true;
            }
        }
    }
    let mut front = Vec::new();
    let mut back = Vec::new();
    for (e, m) in group.iter().zip(moved) {
        if m { back.push(e.clone()) } else { front.push(e.clone()) }
    }
    note_still_borrowed_below(&mut front, &back, &layout.checked_shared_ends);
    (front, back)
}

/// A borrow end in a split stack's first rows (`front`) that gives its
/// lender back while another reference's borrow of it ends only on the
/// row below the stack (`back`): the lender stays borrowed by that one in
/// between. In `if let Some(_y) = v.first() && x.is_empty() {}`, x's end
/// said "v's resource is no longer immutably borrowed" a row above _y's
/// (#1440). Only ends of the same kind (two shared loans; two mutable
/// ones can't overlap), each from another reference.
fn note_still_borrowed_below(front: &mut [ExternalEvent], back: &[ExternalEvent], checked: &BTreeSet<usize>) {
    let end_of = |e: &ExternalEvent| match e {
        ExternalEvent::StaticDie { from: ResourceTy::Value(r), to: ResourceTy::Value(l), .. } => Some((false, r.clone(), *l.hash())),
        ExternalEvent::MutableDie { from: ResourceTy::Value(r), to: ResourceTy::Value(l), .. } => Some((true, r.clone(), *l.hash())),
        _ => None,
    };
    // (Not a holder whose borrow of the lender the first rows draw after
    // the end: `let r = &s; let m = &mut s;` on one line gives r's loan
    // back before m borrows s, #1529.)
    let borrows_after = |later: &[ExternalEvent], o: &ResourceAccessPoint, lender: u64| later.iter().any(|b| matches!(b,
        ExternalEvent::StaticBorrow { from: ResourceTy::Value(l), to: ResourceTy::Value(t), .. }
        | ExternalEvent::MutableBorrow { from: ResourceTy::Value(l), to: ResourceTy::Value(t), .. }
            if *l.hash() == lender && t.hash() == o.hash()));
    for k in 0..front.len() {
        if checked.contains(&front[k].get_id()) { continue; }
        let Some((mutable, r, lender)) = end_of(&front[k]) else { continue };
        let later = &front[k + 1..];
        let sources = copy_sources(front.iter().chain(back.iter()), *r.hash());
        let holders: Vec<String> = back.iter()
            .filter_map(end_of)
            .filter(|(m, o, l)| *m == mutable && *l == lender && o.hash() != r.hash() && !borrows_after(later, o, lender)
                && !sources.contains(o.hash()))
            .map(|(_, o, _)| o.name().to_owned())
            .collect();
        let e = &mut front[k];
        if let ExternalEvent::StaticDie { still_borrowed_by, .. } | ExternalEvent::MutableDie { still_borrowed_by, .. } = e {
            for name in holders {
                if !still_borrowed_by.contains(&name) {
                    still_borrowed_by.push(name);
                }
            }
        }
    }
}

/// The references `r` (a hash) is a copy of, through the copies among
/// `events` (`let _r2 = r;`): they share one loan, which the copy gives
/// back as its last holder on that path, so the one it copies isn't
/// "still borrowing" the lender after the copy's end there (it isn't used
/// on that path after it; rustc accepts a write to the lender there).
fn copy_sources<'a>(events: impl Iterator<Item = &'a ExternalEvent>, r: u64) -> Vec<u64> {
    let copies: Vec<(u64, u64)> = events.filter_map(|e| match e {
        ExternalEvent::Copy { from: ResourceTy::Value(f), to: ResourceTy::Value(t), .. } => Some((*f.hash(), *t.hash())),
        _ => None,
    }).collect();
    let mut out: Vec<u64> = Vec::new();
    let mut work = vec![r];
    while let Some(n) = work.pop() {
        for (f, t) in &copies {
            if *t == n && !out.contains(f) {
                out.push(*f);
                work.push(*f);
            }
        }
    }
    out
}

/// Sorts each run of consecutive borrow ends (`StaticDie` / `MutableDie`)
/// of one source line (`src_line`, by event id) in `e_data` by row.
fn sort_line_ends_by_row(e_data: &mut [(usize, ExternalEvent)], src_line: &HashMap<usize, usize>) {
    let is_end = |e: &ExternalEvent| matches!(e, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. });
    let line_of = |e: &ExternalEvent| src_line.get(&e.get_id()).copied();
    let mut i = 0;
    while i < e_data.len() {
        if !is_end(&e_data[i].1) || line_of(&e_data[i].1).is_none() {
            i += 1;
            continue;
        }
        let line = line_of(&e_data[i].1);
        let mut j = i + 1;
        while j < e_data.len() && is_end(&e_data[j].1) && line_of(&e_data[j].1) == line {
            j += 1;
        }
        e_data[i..j].sort_by_key(|(row, _)| *row);
        i = j;
    }
}

/// An arm's borrow end that gives its lender back while another
/// reference's borrow of it, ended on the same source line, is drawn on a
/// row below (`end_outer_borrows_in_arms` puts the end of a reference
/// declared before the conditional on a row of its own): the lender
/// stays borrowed by that one in between, as `note_still_borrowed_below`
/// says for a split stack. `let r2 = r;` in a `match` arm, r = &*m, both
/// last used there: r2's end said nothing about r, and m's column read
/// "can read and write" down to r's end (#1527). `src_line` is each
/// event's source line by id, before the arm's rows were laid out.
fn note_still_borrowed_on_later_rows(e_data: &mut [(usize, ExternalEvent)], src_line: &HashMap<usize, usize>, checked: &BTreeSet<usize>) {
    let lender_of = |l: &ResourceTy| match l {
        ResourceTy::Value(l) => Some((false, *l.hash())),
        ResourceTy::Deref(l) => Some((true, *l.hash())),
        _ => None,
    };
    let end_of = |e: &ExternalEvent| match e {
        ExternalEvent::StaticDie { from: ResourceTy::Value(r), to, .. } => Some((false, r.clone(), lender_of(to)?)),
        ExternalEvent::MutableDie { from: ResourceTy::Value(r), to, .. } => Some((true, r.clone(), lender_of(to)?)),
        _ => None,
    };
    for i in 0..e_data.len() {
        if checked.contains(&e_data[i].1.get_id()) { continue; }
        let Some((mutable, r, lender)) = end_of(&e_data[i].1) else { continue };
        let (row, line) = (e_data[i].0, src_line.get(&e_data[i].1.get_id()).copied());
        let sources = copy_sources(e_data.iter().map(|(_, e)| e), *r.hash());
        let holders: Vec<String> = e_data.iter()
            .filter(|(l, e)| *l > row && line.is_some() && src_line.get(&e.get_id()).copied() == line)
            .filter_map(|(_, e)| end_of(e))
            .filter(|(m, o, l)| *m == mutable && *l == lender && o.hash() != r.hash() && !sources.contains(o.hash()))
            .map(|(_, o, _)| o.name().to_owned())
            .collect();
        if let ExternalEvent::StaticDie { still_borrowed_by, .. } | ExternalEvent::MutableDie { still_borrowed_by, .. } = &mut e_data[i].1 {
            for name in holders {
                if !still_borrowed_by.contains(&name) {
                    still_borrowed_by.push(name);
                }
            }
        }
    }
}

/// `split_same_line_borrow_ends` names, on a copy of `e`, what keeps the
/// lender borrowed after its end (`note_still_borrowed_below`): the same
/// on the event itself, which an arm's layout moves by id.
fn copy_still_borrowed(e: &mut ExternalEvent, from: &ExternalEvent) {
    if let (ExternalEvent::StaticDie { still_borrowed_by, .. } | ExternalEvent::MutableDie { still_borrowed_by, .. },
            ExternalEvent::StaticDie { still_borrowed_by: names, .. } | ExternalEvent::MutableDie { still_borrowed_by: names, .. }) = (e, from) {
        for n in names {
            if !still_borrowed_by.contains(n) {
                still_borrowed_by.push(n.clone());
            }
        }
    }
}

/// Whether `o`, an event of a line after its stacked arrows' first one,
/// is a use (a call reading or writing through it) of a reference whose
/// borrow an arrow of the stack's first rows (`front`) ends, while the
/// stack also has ends below it (`back`): the line's later events go on
/// the row below the stack, but this one belongs on the line's own row,
/// before the end (#587). In `if let Some(_y) = v.first() && x.is_empty()
/// {}` the read through x was drawn two rows below x's end (#1424).
fn uses_ref_ended_in_front(o: &ExternalEvent, front: &[ExternalEvent], back: &[ExternalEvent]) -> bool {
    if back.is_empty() || matches!(o, ExternalEvent::GoOutOfScope { .. }) {
        return false;
    }
    let (from, to) = ResourceAccessPoint_extract(o);
    let other_is_fn = |r: u64| [from, to].iter().all(|x| x.extract_rap().is_none_or(|p| *p.hash() == r || p.is_fn()));
    front.iter().any(|e| ended_ref(e).is_some_and(|r| uses_rap(o, r) && other_is_fn(r) && !new_borrow_into(o, r, e.get_id())))
}

/// Whether `p` is a call lending (`PassByStaticReference` /
/// `PassByMutableReference`) the variable that the borrow `b` borrows
/// from, recorded before it: the call whose result b's reference gets.
fn lends_for_borrow(p: &ExternalEvent, b: &ExternalEvent) -> bool {
    let (ExternalEvent::StaticBorrow { from: ResourceTy::Value(l), .. } | ExternalEvent::MutableBorrow { from: ResourceTy::Value(l), .. }) = b else { return false };
    matches!(p, ExternalEvent::PassByStaticReference { from: ResourceTy::Value(f), to: ResourceTy::Value(t), .. }
        | ExternalEvent::PassByMutableReference { from: ResourceTy::Value(f), to: ResourceTy::Value(t), .. }
        if f.hash() == l.hash() && t.is_fn())
        && p.get_id() < b.get_id()
}

/// Whether `o` is a borrow into the column `r` recorded after the event
/// with id `after`.
fn new_borrow_into(o: &ExternalEvent, r: u64, after: usize) -> bool {
    matches!(o, ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. })
        && o.get_id() > after
        && ResourceAccessPoint_extract(o).1.extract_rap().is_some_and(|t| *t.hash() == r)
}

/// Whether `drop` is the drop of `holder`'s old value at a reassignment
/// (`o = vec![&w];`), recorded before `borrow`, the borrow the new value
/// gives `holder`: the drop comes first on the dot, as it does in the
/// source of the events (#1097).
fn drop_before_new_borrow(drop: &ExternalEvent, borrow: &ExternalEvent) -> bool {
    let ExternalEvent::OwnerDropAtReassign { ro, id, .. } = drop else { return false };
    new_borrow_into(borrow, *ro.hash(), *id)
}

/// Whether `drop` is the drop of the old value of `lender` (or of one of
/// its fields) at a write through the reference whose borrow of `lender`
/// `die` ends on the same line (`*r = t;` with `r = &mut p`): the drop
/// goes on the end's row, so `p` gets one dot for both. Left in the
/// line's sequence, it was appended on the row the line's later arrow
/// (the move of `t`) added, as a second dot (#1192).
fn drop_with_lender_return(drop: &ExternalEvent, die: &ExternalEvent) -> bool {
    let ExternalEvent::OwnerDropAtReassign { ro, .. } = drop else { return false };
    if !matches!(die, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. }) {
        return false;
    }
    let (from, to) = ResourceAccessPoint_extract(die);
    let (Some(r), Some(lender)) = (from.extract_rap(), to.extract_rap()) else { return false };
    r.is_ref() && (ro.hash() == lender.hash() || ro.name().starts_with(&format!("{}.", lender.name())))
}

/// Whether `drop` is the drop of the old value of the place the arrow
/// `arrow` moves or copies a new value into (`*b = o;` with b a Box
/// drawn as its payload's parts, whose fields get arrows of their own):
/// the drop goes with the arrival, on its row and dot. Left in the
/// line's sequence, it was appended on the last row the line's other
/// arrows added, as a second dot for the one write (#1345).
fn drop_at_arrival(drop: &ExternalEvent, arrow: &ExternalEvent, layout: &crate::event_order::RowLayout) -> bool {
    let ExternalEvent::OwnerDropAtReassign { ro, .. } = drop else { return false };
    let stores = &layout.assignment_stores;
    if stores.get(&drop.get_id()).is_some_and(|store| stores.get(&arrow.get_id()) != Some(store)) {
        return false;
    }
    matches!(arrow, ExternalEvent::Move { .. } | ExternalEvent::Copy { .. })
        && ResourceAccessPoint_extract(arrow).1.extract_rap().is_some_and(|t| t.hash() == ro.hash())
}

/// Whether `die` is the end (`RefDie`) of the borrow of the reference
/// that the arrow `arrow` copies or moves a new value into.
/// `first_lines`: the first line each column has an event on. A
/// reference given its first value by the arrow (`j.p` in `let j =
/// Excerpt { p: i.p };`) has no old value: an end of its borrow on that
/// line is of the new one, after the arrow (#1310).
fn ref_die_before_arrow(die: &ExternalEvent, arrow: &ExternalEvent, line: usize, first_lines: &HashMap<u64, usize>) -> bool {
    let ExternalEvent::RefDie { from, .. } = die else { return false };
    if !matches!(arrow, ExternalEvent::Copy { .. } | ExternalEvent::Move { .. }) {
        return false;
    }
    let (Some(r), Some(dest)) = (from.extract_rap(), ResourceAccessPoint_extract(arrow).1.extract_rap()) else { return false };
    r.hash() == dest.hash() && first_lines.get(dest.hash()) != Some(&line)
}

/// The first line each column (by RAP hash) has an event on, in
/// `events` and the branches in them.
fn first_event_lines(events: &[(usize, ExternalEvent)], out: &mut HashMap<u64, usize>) {
    for (line, e) in events {
        if let ExternalEvent::Branch { branches, .. } = e {
            for b in branches {
                first_event_lines(&b.e_data, out);
            }
            continue;
        }
        let (from, to) = ResourceAccessPoint_extract(e);
        for r in [from, to].into_iter().filter_map(|r| r.extract_rap()) {
            let first = out.entry(*r.hash()).or_insert(*line);
            *first = (*first).min(*line);
        }
    }
}

/// The hash of the reference whose borrow `e` ends, if it is a
/// StaticDie / MutableDie.
fn ended_ref(e: &ExternalEvent) -> Option<u64> {
    if !matches!(e, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. }) {
        return None;
    }
    ResourceAccessPoint_extract(e).0.extract_rap().map(|r| *r.hash())
}

fn uses_rap(e: &ExternalEvent, r: u64) -> bool {
    let (from, to) = ResourceAccessPoint_extract(e);
    from.extract_rap().is_some_and(|f| *f.hash() == r) || to.extract_rap().is_some_and(|t| *t.hash() == r)
}

/// Whether `name` is a field (at any depth) of the place `of`.
fn field_of(name: &str, of: &str) -> bool {
    name.strip_prefix(of).is_some_and(|rest| rest.starts_with('.'))
}

/// Whether `e` ends the borrow of a struct's reference field whose struct
/// one of the line's stacked arrows (`group`) moves away (`w.a`'s on `let
/// c = Some(w);`, #1547): the field goes with the struct, so the end is on
/// the struct's row, not on a row inserted below for the stack.
fn field_end_with_struct_move(e: &ExternalEvent, group: &[ExternalEvent]) -> bool {
    let (ExternalEvent::RefDie { from: ResourceTy::Value(f), .. }
        | ExternalEvent::StaticDie { from: ResourceTy::Value(f), .. }
        | ExternalEvent::MutableDie { from: ResourceTy::Value(f), .. }) = e else { return false };
    group.iter().any(|g| matches!(g, ExternalEvent::Move { from: ResourceTy::Value(x), .. } if field_of(f.name(), x.name())))
}

/// Whether `e` gives a field of a struct its part of a new value on a line
/// one of whose stacked arrows (`group`) moves that whole struct into a
/// call (`x = Pair { a: s2, b: x.into_a() }`, #1546): the right-hand side
/// runs first, so the new value arrives after the move. (Not a
/// destructuring swap, `(p, q) = (q, p)`, drawn on one row, #1343.)
fn arrives_after_whole_move(e: &ExternalEvent, group: &[ExternalEvent]) -> bool {
    let (ExternalEvent::Move { to: ResourceTy::Value(t), .. } | ExternalEvent::Copy { to: ResourceTy::Value(t), .. }) = e else { return false };
    group.iter().any(|g| matches!(g, ExternalEvent::Move { from: ResourceTy::Value(x), to: ResourceTy::Value(f), .. }
        if field_of(t.name(), x.name()) && f.is_fn()))
}

/// Whether `e` is a reference's own borrow end (`RefDie`, no arrow) and
/// one of the line's stacked arrows (`group`) copies or moves that
/// reference out, its last use (`let z = w;` in `else { let w = rd; let
/// z = w; .. }`): the end goes on that arrow's dot, not on the stack's
/// last row with the reference's scope end (#1868).
fn ref_die_with_departure(e: &ExternalEvent, group: &[ExternalEvent]) -> bool {
    let ExternalEvent::RefDie { from: ResourceTy::Value(r), .. } = e else { return false };
    group.iter().any(|g| matches!(g, ExternalEvent::Copy { from: ResourceTy::Value(f), .. }
        | ExternalEvent::Move { from: ResourceTy::Value(f), .. } if f.hash() == r.hash()))
}

/// Whether `e`, an event of a line that draws no arrow (the write in
/// `*x += 1;`), uses a reference whose borrow one of the line's
/// stacked arrows (`group`) ends. Its dot belongs on the line's own
/// row with the end's, not on a row inserted below for the stack
/// (#587).
fn uses_ref_ended_on_line(e: &ExternalEvent, group: &[ExternalEvent]) -> bool {
    group.iter().filter_map(ended_ref).any(|r| uses_rap(e, r))
        || writes_part_of_lender_ended_on_line(e, group)
}

/// Whether `e` is the write `*x += 1;` drawn on the column of x's lender
/// (`v`, x from `v.get_mut(0)`, #861) on the line where one of the line's
/// stacked arrows (`group`) ends a borrow of v: like the write on x's own
/// column, it happens before x's borrow ends, on the line's own row.
fn writes_part_of_lender_ended_on_line(e: &ExternalEvent, group: &[ExternalEvent]) -> bool {
    let ExternalEvent::Bind { to: ResourceTy::Index(owner, ..), .. } = e else { return false };
    group.iter()
        .filter(|g| ended_ref(g).is_some())
        .any(|g| ResourceAccessPoint_extract(g).1.extract_rap().is_some_and(|l| l.hash() == owner.hash()))
}

/// Whether `d`, a move (or copy) of a struct's field that names no
/// destination column (`propagate_struct_transfer`), goes with the move
/// of the whole struct that the line's arrow `e` draws: `*r = t;` moves
/// `t.name` with `t`. It belongs on the row of that arrow. Appended in
/// the line's order, after its stacked arrows, it landed on the row
/// below (where `r`'s borrow ends), so `t.name` was still drawn owned
/// after `t` was moved as a whole (#1283).
fn part_moves_with_whole(d: &ExternalEvent, e: &ExternalEvent) -> bool {
    let transfer = |x: &ExternalEvent| matches!(x, ExternalEvent::Move { is_partial: false, .. } | ExternalEvent::Copy { is_partial: false, .. });
    if !transfer(d) || !transfer(e) || matches!(d, ExternalEvent::Move { .. }) != matches!(e, ExternalEvent::Move { .. }) {
        return false;
    }
    let (ResourceTy::Value(part), to) = ResourceAccessPoint_extract(d) else { return false };
    if !matches!(to, ResourceTy::Anonymous | ResourceTy::Caller) {
        return false;
    }
    let ResourceTy::Value(whole @ ResourceAccessPoint::Struct(_)) = ResourceAccessPoint_extract(e).0 else { return false };
    part.is_member()
        && part.name().starts_with(&format!("{}.", whole.name()))
        && (part.get_owner() == *whole.hash() || (whole.is_member() && part.get_owner() == whole.get_owner()))
}

/// Whether `e`, an event of a line that draws no arrow, binds a variable
/// that one of the borrows the line's stacked arrows draw first (`front`)
/// lends to: a closure's captures, `let c = || v.len();` on a line with
/// other arrows (`if let Some(x) = v.first() { let c = || v.len(); }`).
/// The binding goes on the row the capture's arrow ends on; on the row
/// below the stack, with c's scope end, the arrow pointed at no dot of c
/// and c's column started there in mid-air (#1420). Also a `move`
/// closure's captures, moved or copied into it (`let f = move || s;`
/// beside two pattern bindings' borrows, #1536). And a binding given its
/// value out of a call's result, which draws no arrow between two columns,
/// before the borrow that value holds is drawn into it: `if let Some(n) =
/// Some(id(r))`'s n, whose dot said it borrows s a row above the one that
/// gave it its value (#1548).
fn binds_borrower_of_line(e: &ExternalEvent, front: &[ExternalEvent]) -> bool {
    let t = match e {
        ExternalEvent::Bind { to: ResourceTy::Value(t), .. } => t,
        ExternalEvent::Move { to: ResourceTy::Value(t), .. }
        | ExternalEvent::Copy { to: ResourceTy::Value(t), .. } if !e.is_var_arrow_ev() && !t.is_closure() => t,
        _ => return false,
    };
    front.iter().any(|o| o.get_id() > e.get_id()
        && match o {
            ExternalEvent::StaticBorrow { to: ResourceTy::Value(b), .. }
            | ExternalEvent::MutableBorrow { to: ResourceTy::Value(b), .. } => b.hash() == t.hash(),
            ExternalEvent::Move { to: ResourceTy::Value(b), .. }
            | ExternalEvent::Copy { to: ResourceTy::Value(b), .. } => b.hash() == t.hash() && t.is_closure(),
            _ => false,
        })
}

/// Whether `e`, an event of a line that draws no arrow, binds a variable
/// that one of the line's stacked arrows (`group`) copies or moves out
/// of: `let k = { let t = m * 2; t };` binds `t` and copies it into `k`
/// on one line. The binding comes first, so its dot belongs on the line's
/// own row, before the arrow's dot, not on a row inserted below for the
/// stack (#731). So does a value moved or copied in from a call, which
/// draws no arrow between two columns, before an arrow moves, copies or
/// borrows it on: `Some(n) if n > 0 => { let y = String::from("y"); y }`
/// (the line's arrows are `o -> n` and `y -> r`) and `Some(n) if n > 0
/// => &String::from("pos"),` (a temporary `r` borrows, #1397). Left on
/// the row below the stack, y got its value after it was moved (#1441).
fn binds_source_of_line(e: &ExternalEvent, group: &[ExternalEvent]) -> bool {
    let arrival = match e {
        ExternalEvent::Bind { .. } => true,
        ExternalEvent::Move { .. } | ExternalEvent::Copy { .. } => !e.is_var_arrow_ev(),
        _ => false,
    };
    if !arrival {
        return false;
    }
    let ResourceTy::Value(t) = ResourceAccessPoint_extract(e).1 else { return false };
    // A field of a struct or tuple that one of the line's arrows moves
    // or copies into gets its part with the whole, on the row the whole
    // is bound on: `(r, z)` on `(g, (h, k))` moves `h` and `k` into `z`,
    // and `z.0`'s dot sat on the row below them, after all of its
    // events, so its column was a single dot (#781).
    // (Not when the line also moves the whole or the field away, as in
    // `(p, q) = (q, p)`: the new value arrives after the old one left.)
    let owner = t.get_owner() as u64;
    let arrow_to_owner = |o: &ExternalEvent| matches!(o, ExternalEvent::Copy { .. } | ExternalEvent::Move { .. })
        && matches!(ResourceAccessPoint_extract(o).1, ResourceTy::Value(p) if *p.hash() == owner);
    let arrow_from_whole = |o: &ExternalEvent| matches!(o, ExternalEvent::Copy { .. } | ExternalEvent::Move { .. })
        && matches!(ResourceAccessPoint_extract(o).0, ResourceTy::Value(p) if *p.hash() == owner || p.hash() == t.hash());
    if t.is_member() && group.iter().any(arrow_to_owner) && !group.iter().any(arrow_from_whole) {
        return true;
    }
    let t = *t.hash();
    // Only an arrow that comes after the binding: `n = n + 1;` copies `n`
    // first and is assigned after.
    group.iter().any(|o| o.get_id() > e.get_id()
        && matches!(o, ExternalEvent::Copy { .. } | ExternalEvent::Move { .. }
            | ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. })
        && matches!(ResourceAccessPoint_extract(o).0, ResourceTy::Value(f) if *f.hash() == t))
}

/// The column a use (`println!("{}", a)` lending `a`) or a scope end
/// is on.
fn use_or_end_column(e: &ExternalEvent) -> Option<u64> {
    match e {
        ExternalEvent::GoOutOfScope { ro, .. } => Some(*ro.hash()),
        // A reference's borrow end with no arrow (#1277).
        ExternalEvent::RefDie { from: ResourceTy::Value(r), .. } => Some(*r.hash()),
        ExternalEvent::PassByStaticReference { from: ResourceTy::Value(r), .. }
        | ExternalEvent::PassByMutableReference { from: ResourceTy::Value(r), .. } => Some(*r.hash()),
        _ => None,
    }
}

/// Whether `e`, an event later on a line whose arrows (`group`) are
/// stacked, uses or ends a variable that one of those arrows moves or
/// copies into, and that nothing else on the line does anything else to
/// (`rest`: the line's other events): `E::V(a, b) => println!("{} {}",
/// a, b),` moves e into a and into b, then lends both to println! and
/// drops them (#1223). It goes on the row of the arrival's dot, the
/// line's own. On the row inserted below for the stack, a's column had a
/// second dot, on a row with no code, which the dipped `e -> b` ran
/// through.
fn follows_arrival_on_line(e: &ExternalEvent, group: &[ExternalEvent], rest: &[ExternalEvent]) -> bool {
    let Some(col) = use_or_end_column(e) else { return false };
    let arrival = |g: &ExternalEvent| matches!(g, ExternalEvent::Move { .. } | ExternalEvent::Copy { .. })
        && matches!(ResourceAccessPoint_extract(g).1, ResourceTy::Value(t) if *t.hash() == col);
    // (Nor when an arrow moves a part of it: `Some(pr) => pr,` moves
    // o into pr, then pr.0 into m below, and pr ends after that.)
    let part_of_col = |t: &ResourceTy| t.extract_rap().is_some_and(|r| r.is_member() && r.get_owner() as u64 == col);
    group.iter().filter(|g| arrival(g)).count() == 1
        && !group.iter().any(|g| !arrival(g) && uses_rap(g, col))
        && !group.iter().any(|g| { let (f, t) = ResourceAccessPoint_extract(g); part_of_col(f) || part_of_col(t) })
        && rest.iter().all(|o| use_or_end_column(o).is_some() || !uses_rap(o, col))
}

/// The (source, binding) column pairs of the arrows `evs` of one line of
/// an arm, when they are all bindings of the arm's pattern (`to` is
/// declared by the arm) from distinct variables that aren't bound there
/// themselves: `if let Some(a) = &x && let Some(b) = y {` (#510). Such
/// arrows are drawn side by side on their row, each binding's column
/// right after its source's (`binding_columns`), rather than one below
/// the other with a row added for each extra one: by default the
/// bindings' columns come after both sources, so `x -> a` ran over `y`'s
/// dot, and `y -> b` was a trapezoid through a blank row that pushed the
/// arm's body a row away from its code. A struct (or a field) has
/// columns of its fields next to it, so a line with one isn't changed.
fn side_by_side_bindings(evs: &[ExternalEvent], b_data: &ExtBranchData) -> Option<Vec<(u64, u64)>> {
    if evs.len() < 2 {
        return None;
    }
    let mut pairs = Vec::new();
    for e in evs {
        if !matches!(e, ExternalEvent::Move { .. } | ExternalEvent::Copy { .. }
            | ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. }) {
            return None;
        }
        let (ResourceTy::Value(from), ResourceTy::Value(to)) = ResourceAccessPoint_extract(e) else { return None };
        let plain = |r: &ResourceAccessPoint| !r.is_fn() && !r.is_struct_group() && !r.is_member();
        if !plain(from) || !plain(to) || !b_data.decl_vars.contains(to) || b_data.decl_vars.contains(from) {
            return None;
        }
        pairs.push((*from.hash(), *to.hash()));
    }
    let distinct = |hs: Vec<u64>| hs.iter().collect::<HashSet<_>>().len() == hs.len();
    (distinct(pairs.iter().map(|p| p.0).collect()) && distinct(pairs.iter().map(|p| p.1).collect()))
        .then_some(pairs)
}

/// True when the arrows `evs` of one line are two or more of the
/// let-chain bindings the plugin asked to draw side by side
/// (`VisualizationData::binding_columns`): `while let Some(b) = y &&
/// let Some(c) = z {` (#584), or `if let … && let …` without a branch
/// to put them in (#583). Like `side_by_side_bindings`'s, they go on the
/// line's own row, each binding's column right after its source's.
fn chain_bindings_side_by_side(evs: &[ExternalEvent], pairs: &[(u64, u64)]) -> bool {
    evs.len() >= 2 && evs.iter().all(|e| {
        matches!(e, ExternalEvent::Move { .. } | ExternalEvent::Copy { .. }
            | ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. })
            && matches!(ResourceAccessPoint_extract(e),
                (ResourceTy::Value(from), ResourceTy::Value(to)) if pairs.contains(&(*from.hash(), *to.hash())))
    })
}

/// Whether two arrows of one line can be drawn on one track: arrows of
/// the same kind going the same way out of one variable (a fan-out, `z`
/// lending to `p.a` and `p.b`) or into one (a fan-in, `p.a` and `p.b`
/// giving `z` its resource back). Their shared stretch then reads as one
/// arrow that forks. Columns are laid out in declaration (hash) order,
/// with a struct's fields right after it, so the hashes give the
/// direction.
fn arrows_share_track(a: &ExternalEvent, b: &ExternalEvent) -> bool {
    let ends = |e: &ExternalEvent| -> Option<(u64, u64)> {
        let (from, to) = ResourceAccessPoint_extract(e);
        Some((*from.extract_rap()?.hash(), *to.extract_rap()?.hash()))
    };
    let (Some((af, at)), Some((bf, bt))) = (ends(a), ends(b)) else { return false };
    std::mem::discriminant(a) == std::mem::discriminant(b)
        && (af < at) == (bf < bt)
        && (af == bf || at == bt)
}

/// The tracks of the arrows on one line of a struct write with reference
/// fields (#624). `p = P { a: &z, b: &z };` over `P { a: &x, b: &y }` has
/// four arrows (x's and y's borrows returned from `p.a` and `p.b`, `z`
/// lent to both), and each arrow after the first used to dip a whole row
/// lower, with a row inserted for it: the line grew four rows tall, and
/// the code below it moved away from its rows. Here arrows that fan out
/// of or into one variable share a track (`arrows_share_track`), and
/// tracks are half a row apart, so that line takes two rows.
///
/// Applies when every arrow on the line is between two variables and has
/// a struct field at one end. Returns each arrow's id with the id of its
/// track's first arrow, and the number of tracks.
fn struct_write_tracks(evs: &[ExternalEvent]) -> Option<(Vec<(usize, usize)>, usize)> {
    if evs.len() < 2 {
        return None;
    }
    let mut tracks: Vec<Vec<&ExternalEvent>> = Vec::new();
    let mut out = Vec::new();
    for e in evs {
        let (ResourceTy::Value(from), ResourceTy::Value(to)) = ResourceAccessPoint_extract(e) else { return None };
        if from.is_fn() || to.is_fn() || !(from.is_member() || to.is_member()) || from.hash() == to.hash() {
            return None;
        }
        match tracks.iter_mut().find(|t| t.iter().all(|o| arrows_share_track(o, e))) {
            Some(t) => {
                out.push((e.get_id(), t[0].get_id()));
                t.push(e);
            }
            None => {
                out.push((e.get_id(), e.get_id()));
                tracks.push(vec![e]);
            }
        }
    }
    Some((out, tracks.len()))
}

/// Rows a line's arrows on `n` tracks half a row apart reach below the
/// line's own row: the last track is `(n - 1) / 2` rows down, rounded
/// down, since one half a row down still sits above the next row.
fn half_row_tracks_extra_rows(n: usize) -> usize {
    n.saturating_sub(1) / 2
}

/// The (from, to) columns of the arrows an arm draws on `line`, its
/// nested conditionals' included (`else if`): moves, copies, borrows,
/// their ends and pattern bindings between two variables' columns. An
/// arrow to or from a function (`take(f)`) is a short one beside its dot.
fn arm_arrows_on_line(e_data: &[(usize, ExternalEvent)], line: usize, out: &mut Vec<(u64, u64)>) {
    for (l, e) in e_data {
        if let ExternalEvent::Branch { branches, .. } = e {
            for b in branches {
                arm_arrows_on_line(&b.e_data, line, out);
            }
            continue;
        }
        if *l != line {
            continue;
        }
        let (from, to) = ResourceAccessPoint_extract(e);
        if let (Some(f), Some(t)) = (from.extract_rap(), to.extract_rap()) {
            if !f.is_fn() && !t.is_fn() && f.hash() != t.hash() {
                out.push((*f.hash(), *t.hash()));
            }
        }
    }
}

/// Whether an arrow arm `j` draws on `line` would run along a stretch of
/// one an earlier arm draws there, both on the one row of a one-line
/// conditional (#1264). Columns are in declaration (hash) order, with
/// the moves `binding_columns` makes (as `timeline_panel` lays them
/// out), and in each column the arms' dots sit left to right in arm
/// order, all within the column's own slot. So an arrow spans the
/// positions (column, arm) from its left end to its right end, and two
/// arrows of different arms share a stretch when those spans overlap:
/// `f -> a` in the `if` arm and `h -> a` in the `else` arm, with f, h,
/// a left to right, share the stretch from h's `else` dot to a's `if`
/// dot. Arrows into a from opposite sides (`f -> a`, `a`, `h`) don't.
fn arms_arrows_overlap(branches: &[ExtBranchData], j: usize, line: usize, binding_columns: &[(u64, u64)]) -> bool {
    let arrows: Vec<Vec<(u64, u64)>> = branches[..=j].iter().map(|b| {
        let mut v = Vec::new();
        arm_arrows_on_line(&b.e_data, line, &mut v);
        v
    }).collect();
    if arrows[j].is_empty() {
        return false;
    }
    let mut order: Vec<u64> = arrows.iter().flatten().flat_map(|&(f, t)| [f, t])
        .chain(binding_columns.iter().flat_map(|&(f, t)| [f, t]))
        .collect();
    order.sort_unstable();
    order.dedup();
    for (from, to) in binding_columns {
        let (Some(_), Some(k)) = (order.iter().position(|h| h == from), order.iter().position(|h| h == to)) else { continue };
        let to = order.remove(k);
        let i = order.iter().position(|h| h == from).unwrap_or(k);
        order.insert(i + 1, to);
    }
    let rank = |h: u64| order.iter().position(|&o| o == h).unwrap_or(0);
    let span = |(f, t): (u64, u64), arm: usize| {
        let (a, b) = ((rank(f), arm), (rank(t), arm));
        (a.min(b), a.max(b))
    };
    arrows[j].iter().any(|&aj| {
        let (lo_j, hi_j) = span(aj, j);
        arrows[..j].iter().enumerate().any(|(i, ai)| ai.iter().any(|&a| {
            let (lo_i, hi_i) = span(a, i);
            lo_i.max(lo_j) < hi_i.min(hi_j)
        }))
    })
}

/// Whether `e`, an event of an arm, is drawn on a column that joins
/// after the conditional (`live_vars`). Not a scope end of a variable
/// the arm declares, or the arm's value copied out to the caller, on a
/// fn's last line.
#[expect(clippy::disallowed_methods, reason = "any() makes order irrelevant")]
fn on_joined_column(e: &ExternalEvent, live_vars: &HashSet<ResourceAccessPoint>) -> bool {
    let joins = |r: &ResourceTy| r.extract_rap().is_some_and(|r| live_vars.contains(r));
    match e {
        ExternalEvent::Branch { live_vars: inner, .. } => inner.iter().any(|r| live_vars.contains(r)),
        // Nor a move into the temporary tuple a scrutinee builds, dropped
        // at the closing `}` (`if let (Some(a), _) = (p, q) {`): its drop
        // is drawn under each arm, which ends there.
        ExternalEvent::Move { to: ResourceTy::Temporary { tuple: Some(_), .. }, .. } => false,
        // A borrow's end: its arrow lands on the lender's column. (The
        // reference's own column ends at its dot and joins a row below
        // anyway.)
        ExternalEvent::StaticDie { to, .. } | ExternalEvent::MutableDie { to, .. } => joins(to),
        ExternalEvent::RefDie { from, .. } => joins(from),
        e => { let (from, to) = ResourceAccessPoint_extract(e); joins(from) || joins(to) }
    }
}

/// A conditional written on one line (`if let Some(x) = k { x.push('!');
/// }`) whose arm stacked its arrows on rows below the line: the join's
/// row was the last of those, and an arm's last dot on a joining column
/// (s's "no longer mutably borrowed") sat level with the join dot,
/// reached by a short horizontal stretch (#1392). The join goes a row
/// lower. `merge_row` is the join's row after the arms' rows were added;
/// the events of `branches` are already on their rows.
fn one_line_join_below(
    branches: &[ExtBranchData],
    live_vars: &HashSet<ResourceAccessPoint>,
    split_line: usize,
    merge_line: usize,
    split_row: usize,
    merge_row: usize,
) -> bool {
    branch_is_collapsed(split_line, merge_line)
        && !branch_is_collapsed(split_row, merge_row)
        && branches.iter().any(|b| b.e_data.iter().any(|(l, e)| on_joined_column(e, live_vars) && match e {
            // A conditional nested in the arm joins on that row.
            ExternalEvent::Branch { merge_point, .. } => *merge_point == merge_row,
            _ => *l == merge_row,
        }))
}

/// A continuing arm can end a loan on a row below the last row of
/// its source span. Leave room for that dot before the join.
fn rows_below_late_arm_events(
    branches: &[ExtBranchData],
    live_vars: &HashSet<ResourceAccessPoint>,
    merge_row: usize,
) -> usize {
    branches.iter().filter(|b| !b.diverges)
        .flat_map(|b| b.e_data.iter())
        .filter(|(row, e)| *row > merge_row && !matches!(e, ExternalEvent::Branch { .. })
            && on_joined_column(e, live_vars))
        .map(|(row, _)| row + 1 - merge_row)
        .max().unwrap_or(0)
}

/// Rows to add below a conditional written on one line (`split_line`,
/// `merge_line`, in source lines) so that its join, on row `merge_row`,
/// sits below the join of every one-row diamond nested in its arms: a
/// one-line conditional whose arms got no rows of their own, drawn from a
/// fork a row above its row to a join a row below (`COLLAPSED_APEX`).
/// Level with the outer join (`if c { s.len(); } else { if s.is_empty() {
/// return; } }`), or with the outer one a one-row diamond as well (`if c
/// { if s.is_empty() { return; } } else { }`), the two diamonds' forks
/// and joins sat on one row and their legs crossed (#1534).
fn rows_below_nested_diamonds(branches: &[ExtBranchData], split_line: usize, merge_line: usize, merge_row: usize) -> usize {
    if !branch_is_collapsed(split_line, merge_line) {
        return 0;
    }
    branches.iter()
        .flat_map(|b| b.e_data.iter())
        .filter_map(|(_, e)| match e {
            ExternalEvent::Branch { split_point, merge_point, .. } if branch_is_collapsed(*split_point, *merge_point) =>
                Some((*merge_point + 2).saturating_sub(merge_row)),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

/// An arrow stack starts on an already placed row. Any rows reserved
/// below that same anchor also clear the stack's first tracks.
fn reserve_stack_rows(insertions: &mut HashMap<usize, usize>, row: usize, count: usize) -> usize {
    let reserved = insertions.entry(row).or_default();
    let additional = count.saturating_sub(*reserved);
    *reserved += additional;
    additional
}

/// Rows to add around the arms of a conditional written on one line
/// whose arms stack arrows (`let (a, b) = if c { (f, g) } else { (h,
/// k) };`, #1187). Each arm's stacked arrows run on rows inserted below
/// its own, and the next arm, on the same source line, started on the
/// first of those rows, with the join on the last arm's: an arrow of one
/// arm ran along the other arm's row or the join's, through their dots
/// and along their arrows. Instead each arm with events after the first
/// gets a row of its own below the previous arms' rows (an arm with no
/// events, like an implicit `else`, needs none), and the join one below
/// the last arm's (`before_merge`). Arms with one arrow each get rows of
/// their own too when those arrows would run along one stretch of the
/// row (`let a = if c { f } else { h };`: f -> a passes h's column on its
/// way to a, alongside h -> a, so only one of the two could be hovered
/// there, #1264). So do the arms of a one-line conditional with another
/// one in an arm (`if c { take(f) } else if d { take(g) } else { take(h)
/// }`), and the arms of that inner one (`forced`): drawn as a one-row
/// diamond inside the outer one's, the inner fork sat level with or above
/// the outer fork, and the outer leg into the arm ended in the middle of
/// the inner diamond (#1306). A one-line conditional whose arrows don't
/// stack and don't overlap, with no conditional of its own on the line,
/// keeps its arms side by side on one row (#117).
struct OneLineArmGaps {
    /// Arm j starts on the source line arm j - 1 ends on, has events,
    /// comes after an arm with events, and one of them stacks arrows or
    /// an arrow of arm j runs alongside one of an earlier arm's.
    gap_before: Vec<bool>,
    /// The last arm with events ends on the join's line.
    ends_on_merge: bool,
    /// A conditional over several lines whose arm has events on the
    /// join's line (`} else { take(s); }`): the join goes on a row of its
    /// own below that line. On the line's row it sat beside the arm's
    /// dot, and the arm's arrow to a call's logo ran through it, the logo
    /// on top of it (#1374).
    join_below: bool,
    /// One of those events is a one-line conditional nested in the arm
    /// (`} else if d { take(s); }`), which joins on the row below the
    /// line (`branch_is_collapsed`): the join goes a row below that one,
    /// onto the blank row below the line (`insert_blank_rows`). Level with
    /// it, or above it on the line's row, the two joins looked like one
    /// conditional's.
    join_past_inner: bool,
    /// Design Q9: a one-line conditional with separate arm rows forks one
    /// full row above its first arm, on every column.
    fork_above: bool,
}

/// Give successive MIR effects on the same source line distinct drawing rows.
fn ordered_effect_rows(
    events: &[ExternalEvent], order: &BTreeMap<usize, (usize, usize)>, allow_unranked: bool,
) -> Option<Vec<Vec<ExternalEvent>>> {
    let &(group, _) = events.iter().find_map(|e| order.get(&e.get_id()))?;
    let mut rows = BTreeMap::<_, Vec<_>>::new();
    let mut unranked = Vec::new();
    for event in events {
        match order.get(&event.get_id()) {
            Some(&(g, rank)) if g == group => rows.entry(rank).or_default().push(event.clone()),
            None if allow_unranked => unranked.push(vec![event.clone()]),
            _ => return None,
        }
    }
    // Unassociated arrows have no MIR rank on this row. They cannot
    // invalidate the proved order of the stores.
    (rows.len() > 1).then(|| rows.into_values().chain(unranked).collect())
}

/// Split effects in a proven MIR sequence into drawing rows.
fn ordered_store_rows(events: &[ExternalEvent], order: &BTreeMap<usize, (usize, (usize, usize, i8, usize))>) -> Option<Vec<Vec<ExternalEvent>>> {
    let &(group, _) = order.get(&events.first()?.get_id())?;
    let mut rows = BTreeMap::<_, Vec<_>>::new();
    for event in events {
        let &(g, rank) = order.get(&event.get_id())?;
        if group != g { return None; }
        rows.entry(rank).or_default().push(event.clone());
    }
    (rows.len() > 1).then(|| rows.into_values().collect())
}

impl OneLineArmGaps {
    fn of(
        branches: &[ExtBranchData],
        branch_type: &crate::svg_generator::data::BranchType,
        merge_point: usize,
        line_num: usize,
        live_vars: &HashSet<ResourceAccessPoint>,
        l_map: &HashMap<usize, usize>,
        binding_columns: &[(u64, u64)],
        arrow_tracks: &HashMap<usize, usize>,
        forced: bool,
        disagree: bool,
        one_row_per_arm: &BTreeSet<usize>,
        row_layout: &crate::event_order::RowLayout,
    ) -> Self {
        let spans: Vec<(usize, usize)> = (0..branches.len()).map(|j| branch_type.get_start_end(j)).collect();
        // Arm j and an earlier arm both have events on the line arm j
        // starts on (so they would be drawn on one row), and one of them
        // stacks arrows there. A `} else {` line, where the arm before
        // has nothing, needs no gap.
        let on_line = |b: &ExtBranchData, line: usize| b.e_data.iter().any(|(l, _)| *l == line);
        let stacks_on = |b: &ExtBranchData, line: usize| b.line_map.get(&line).is_some_and(|v| v.len() > 1);
        let shares_row = |j: usize| {
            let line = spans[j].0;
            j > 0
                && spans[j].0 == spans[j - 1].1
                && on_line(&branches[j], line)
                && branches[..j].iter().any(|b| on_line(b, line))
        };
        // Whether any arm stacks arrows: the rows it would insert, on
        // copies of everything `mutate_branch_lines` changes.
        let stacks = || branches.iter().zip(&spans).any(|(b, &(start, _))| {
            mutate_branch_lines(&mut b.clone(), &mut l_map.clone(), 0, (line_num, start),
                &mut binding_columns.to_vec(), &mut arrow_tracks.clone(), false, None, one_row_per_arm, &mut HashSet::new(), row_layout) > 0
        });
        let stacked: Vec<bool> = (0..spans.len())
            .map(|j| shares_row(j) && branches[..=j].iter().any(|b| stacks_on(b, spans[j].0)))
            .collect();
        let stacked = if stacked.iter().any(|&s| s) && stacks() { stacked } else { vec![false; spans.len()] };
        // The conditional's arms share its line, and an arm runs a
        // conditional of its own written on its line, whose arms share
        // that line too (`else if d { take(g) } else { take(h) }`), or it
        // is that inner one (`forced`).
        let has_diamond = |b: &ExtBranchData, start: usize| b.e_data.iter().any(|(l, e)|
            *l == start && matches!(e, ExternalEvent::Branch { split_point, merge_point, .. }
                if *split_point == start && branch_is_collapsed(*split_point, *merge_point)));
        let one_line = branch_is_collapsed(line_num, merge_point);
        let nests = one_line && (forced || branches.iter().zip(&spans).any(|(b, &(start, _))| has_diamond(b, start)));
        // Then every arm with events on the line the arm before it ends
        // on gets a row, even after arms with none (`if c { } else if d {
        // take(g) } else { take(h) }`): the outer conditional is no longer
        // one row, so the inner fork sits below the outer one.
        let own_row = |j: usize| j > 0 && spans[j].0 == spans[j - 1].1 && on_line(&branches[j], spans[j].0);
        // RustViz 3, design Q1: the arms leave a column in different states
        // (from MIR, `StateTable::arms_disagree`): one row per arm.
        let imaginary_arm = one_line && branches.iter().any(|b| b.imaginary.is_some());
        let disagree = disagree && one_line;
        let gap_before: Vec<bool> = (0..spans.len())
            .map(|j| stacked[j] || (imaginary_arm && j > 0)
                || ((nests || disagree) && own_row(j))
                || (shares_row(j) && arms_arrows_overlap(branches, j, spans[j].0, binding_columns)))
            .collect();
        let on_joined_column = |e: &ExternalEvent| on_joined_column(e, live_vars);
        let join_below = !branch_is_collapsed(line_num, merge_point)
            && branches.iter().any(|b| b.e_data.iter().any(|(l, e)| *l == merge_point && on_joined_column(e)));
        let join_past_inner = join_below && branches.iter().any(|b| b.e_data.iter().any(|(l, e)| *l == merge_point
            && matches!(e, ExternalEvent::Branch { split_point, merge_point: m, .. } if *m == merge_point && branch_is_collapsed(*split_point, *m))));
        let spread = gap_before.iter().any(|&s| s);
        let ends_on_merge = spread && branches.iter().zip(&spans).rev()
            .find(|(b, _)| !b.e_data.is_empty())
            .is_some_and(|(b, &(_, end))| end == merge_point && on_line(b, end));
        // A first-arm diamond needs a row of separation even if every
        // sibling arm is empty and therefore gets no extra row of its own.
        let first_arm_diamond = branches.first().zip(spans.first()).is_some_and(|(b, &(start, _))|
            start == line_num && has_diamond(b, start));
        let fork_above = one_line && line_num >= 2 && (spread || first_arm_diamond);
        OneLineArmGaps { gap_before, ends_on_merge: ends_on_merge || imaginary_arm, join_below, join_past_inner, fork_above }
    }

    /// Whether any arm got a row of its own: a one-line conditional
    /// nested in an arm is then given rows too (`forced`).
    fn spread(&self) -> bool {
        self.gap_before.iter().any(|&g| g)
    }

    fn before_arm(&self, j: usize) -> bool {
        self.gap_before.get(j).copied().unwrap_or(false)
    }

    /// The join goes on a row of its own below the arms when they were
    /// given rows of their own (the conditional is no longer drawn as a
    /// one-row diamond, whose join sits half a row below it).
    fn before_merge(&self) -> bool {
        (self.ends_on_merge && self.gap_before.iter().any(|&g| g)) || self.join_below
    }
}

/// RustViz 3, design Q1: the conditionals (their events' ids) written on
/// one line whose arms leave one of the columns drawn there in different
/// states (the state table's per-arm cells): each arm gets a row of its
/// own (`OneLineArmGaps`). Arms that agree stay on one row. Read while
/// the events' lines are still source lines.
fn one_row_layout(visualization_data: &mut VisualizationData) -> BTreeSet<usize> {
    fn walk(events: &[(usize, ExternalEvent)], table: &crate::facts::table::StateTable,
        out: &mut BTreeSet<usize>, exits: &mut BTreeSet<(usize, usize)>) {
        for (_, e) in events {
            if let ExternalEvent::Branch { body, branches, split_point, merge_point, live_vars, id, .. } = e {
                if branch_is_collapsed(*split_point, *merge_point) {
                    #[expect(clippy::disallowed_methods, reason = "collected into a sorted set")]
                    let names: BTreeSet<String> = live_vars.iter().map(|r| r.name().to_owned()).collect();
                    // (This conditional's own arms, by compiler identity: not
                    // a sibling conditional's on the same line.)
                    let sources: Vec<_> = branches.iter().map(|b| b.source).collect();
                    if table.arms_disagree(*body, *split_point, &names, &sources) {
                        out.insert(*id);
                    }
                    for (i, arm) in branches.iter().enumerate() {
                        if arm.diverges && arm.source.is_some_and(|source| table.arm_has_exit(*body, *split_point, source)) {
                            exits.insert((*id, i));
                        }
                    }
                }
                for b in branches {
                    walk(&b.e_data, table, out, exits);
                }
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(&visualization_data.preprocess_external_events, &visualization_data.state_table,
        &mut out, &mut visualization_data.exits_at_split);
    out
}

/// How far an arm's first row moves (`start`, the line it starts on, of a
/// conditional that splits on `split_line`): by the rows inserted above
/// it, `extra_lines`. An arm given a row of its own below a later line
/// it starts on (`} else if look(r) {`, sharing its row with the end of
/// the arm before it, #1278) still starts on that line, its condition's:
/// the stretch beside it is that arm's, not dashed as code "not part of
/// that branch" (#1380). Only its events go on the new row. A one-line
/// conditional's arm starts on its new row (#1264).
fn arm_start_shift(start: usize, split_line: usize, before_gap: usize, extra_lines: usize) -> usize {
    if start == split_line { extra_lines } else { before_gap }
}

/// Shifts the lines of the arm `b_data` by the rows inserted above it
/// and below its stacked arrows. `pattern_lines` are the (unshifted)
/// lines its conditional splits on and the arm starts on, where its
/// pattern binds (`} else if let Some(a) = &x && … {`);
/// `binding_columns` collects the pattern bindings drawn side by side
/// there (`side_by_side_bindings`).
/// Ids of the arrows listed in the line map of an arm of a conditional
/// among `events` (or nested in one).
fn arm_listed_arrows(events: &[(usize, ExternalEvent)]) -> HashSet<usize> {
    let mut out = HashSet::new();
    for (_, e) in events {
        if let ExternalEvent::Branch { branches, .. } = e {
            for b in branches {
                for evs in b.line_map.values() {
                    out.extend(evs.iter().map(|x| x.get_id()));
                }
                out.extend(arm_listed_arrows(&b.e_data));
            }
        }
    }
    out
}

pub fn mutate_branch_lines(
    b_data: & mut ExtBranchData,
    l_map: & mut HashMap<usize, usize>,
    mut extra_lines: usize,
    pattern_lines: (usize, usize),
    binding_columns: &mut Vec<(u64, u64)>,
    arrow_tracks: &mut HashMap<usize, usize>,
    in_spread_arm: bool,
    enclosing_fork: Option<(usize, bool)>,
    one_row_per_arm: &BTreeSet<usize>,
    fork_above: &mut HashSet<usize>,
    row_layout: &crate::event_order::RowLayout,
) -> usize {
    let mut stacked_stores = BTreeSet::new();
    let old_extra_lines = extra_lines;
    let src_line: HashMap<usize, usize> = b_data.e_data.iter().map(|(l, e)| (e.get_id(), *l)).collect();
    let old_line_map = b_data.line_map.clone();
    let nested_drawn = arm_listed_arrows(&b_data.e_data);
    let mut new_line_map: BTreeMap<usize, Vec<ExternalEvent>> = BTreeMap::new();
    let mut skippable_ev: HashSet<usize> = HashSet::new();
    // (source line, shift) for the rest of a line whose arrows were
    // split by `split_same_line_borrow_ends`: its later events go on
    // the row of the moved borrow ends, not the line's last row.
    let mut same_line_shift: Option<(usize, usize)> = None;
    let mut let_else_joins = BTreeMap::<usize, usize>::new();
    // Rows inserted below each (pre-shift) source line for stacked
    // arrows; see the ClosureCall case below.
    let mut extras_at_line: HashMap<usize, usize> = HashMap::new();
    // As in `place_external_events`: the split line of a conditional over
    // several lines nested here, and the rows inserted before it (#1417).
    let mut split_rows: Option<(usize, usize)> = None;
    // mutate actual events
    let mut i: usize = 0;
    let size: usize = b_data.e_data.len();
    while i < size {
        let (l, e) = b_data.e_data.get_mut(i).unwrap();
        let line_num = *l;
        let extra_lines_here = match split_rows {
            Some((src, extra)) if src == line_num && !matches!(e, ExternalEvent::Branch { .. }) => extra,
            _ => extra_lines,
        };
        let matched = row_layout.let_else_success_forks.get(&e.get_id());
        let join = matched.and_then(|fork| let_else_joins.get(fork)).copied();
        if let Some(join) = join {
            let padding = join.saturating_sub(*l + extra_lines);
            if padding > 0 {
                *l_map.entry(*l + extra_lines).or_default() += padding;
                extra_lines += padding;
            }
        }
        let new_line_num = join.unwrap_or(*l + extra_lines_here);
        if skippable_ev.contains(&e.get_id()) {
            i = i + 1;
            continue;
        }
        match (join, same_line_shift) {
            (Some(join), _) => {
                *l = join;
                same_line_shift = Some((line_num, join - line_num));
            }
            (_, Some((src, shift))) if src == line_num && !matches!(e, ExternalEvent::Branch { .. }) => *l += shift,
            _ => *l += extra_lines_here, // update starting line of event
        }
        // Earlier events already have their displayed rows, including
        // arrows laid out by the first member of a stack.
        let release_row = matches!(e, ExternalEvent::Branch { .. }).then(|| e.get_id())
            .filter(|fork| row_layout.end_before_fork.values().any(|id| id == fork))
            .and_then(|fork| b_data.e_data[..i].iter().filter_map(|(row, event)| {
                (row_layout.end_before_fork.get(&event.get_id()) == Some(&fork)).then_some(*row)
            }).max());
        let (l, e) = &mut b_data.e_data[i];
        match e {
            ExternalEvent::Branch {branches, split_point, merge_point, branch_type, live_vars, id, .. } => {
                let gaps = OneLineArmGaps::of(branches, branch_type, *merge_point, line_num, live_vars, l_map, binding_columns, arrow_tracks, in_spread_arm, one_row_per_arm.contains(id), one_row_per_arm, row_layout);
                // Leave a full row for the enclosing diagonal before the
                // inner fork. Earlier events on this row, such as a
                // let-chain's pattern binding, retain their positions.
                if let Some((fork, _)) = enclosing_fork.filter(|&(_, raised)| {
                    line_num == pattern_lines.0
                        && (gaps.fork_above || (raised && branch_is_collapsed(line_num, *merge_point)))
                }) {
                    let padding = (fork + 2).saturating_sub(*l);
                    if padding > 0 {
                        *l_map.entry(*l).or_insert(0) += padding;
                        *l += padding;
                        extra_lines += padding;
                    }
                }
                if let Some(end) = release_row {
                    let padding = (end + 1 + usize::from(gaps.fork_above)).saturating_sub(*l);
                    if padding > 0 {
                        *l_map.entry(*l).or_insert(0) += padding;
                        *l += padding;
                        extra_lines += padding;
                    }
                }
                split_rows = (*merge_point > line_num).then_some((line_num, extra_lines));
                *split_point = *l;
                let fork_row = *split_point - usize::from(gaps.fork_above);
                for (j, branch) in branches.iter_mut().enumerate(){ // mutate branches
                    let (start, end) = branch_type.get_mut_start_end(j);
                    let before_gap = extra_lines;
                    if gaps.before_arm(j) {
                        *l_map.entry(*start + extra_lines).or_insert(0) += 1;
                        extra_lines += 1;
                    }
                    let pattern_lines = (line_num, *start);
                    *start += arm_start_shift(*start, line_num, before_gap, extra_lines);
                    let b = mutate_branch_lines(branch, l_map, extra_lines, pattern_lines, binding_columns, arrow_tracks, gaps.spread(), Some((fork_row, gaps.fork_above)), one_row_per_arm, fork_above, row_layout);
                    extra_lines += b;
                    *end += extra_lines;
                }
                if gaps.before_merge()
                    || one_line_join_below(branches, live_vars, line_num, *merge_point, *split_point, *merge_point + extra_lines)
                {
                    *l_map.entry(*merge_point + extra_lines).or_insert(0) += 1;
                    extra_lines += 1;
                }
                for _ in 0..rows_below_nested_diamonds(branches, line_num, *merge_point, *merge_point + extra_lines) {
                    *l_map.entry(*merge_point + extra_lines).or_insert(0) += 1;
                    extra_lines += 1;
                }
                let merge_row = *merge_point + extra_lines;
                let late_rows = rows_below_late_arm_events(branches, live_vars, merge_row);
                *l_map.entry(merge_row).or_default() += late_rows;
                extra_lines += late_rows;
                *merge_point += extra_lines + usize::from(gaps.join_past_inner);
                // A collapsed fork's apex sits below its final row.
                // Put a transfer after that apex on both columns.
                let_else_joins.insert(*id, *merge_point + usize::from(branch_is_collapsed(*split_point, *merge_point)));
                if gaps.fork_above && !branch_is_collapsed(*split_point, *merge_point) {
                    fork_above.insert(*id);
                }
            }
            _ => {
                // add extra lines if we need to
                if e.is_arrow_ev() {
                    // Only the line map's own members trigger the
                    // stacking (once per line, like the top-level loop
                    // below); an off-map arrow on the same line used
                    // to trigger it again and double the extra rows.
                    let id = e.get_id();
                    // A nested arm reserves space for the arrows it draws.
                    let res = old_line_map.get(&line_num)
                        .filter(|ev| ev.iter().any(|x| x.get_id() == id))
                        .map(|ev| ev.iter().filter(|e| !nested_drawn.contains(&e.get_id())
                            || src_line.contains_key(&e.get_id()))
                            // A successful binding happens after its let-else
                            // fork, even when the preceding arrows share its
                            // source line. Reserve those rows separately.
                            .filter(|e| row_layout.let_else_success_forks.get(&e.get_id()) == matched)
                            .cloned().collect::<Vec<_>>());
                    let side_by_side = res.as_ref().and_then(|ev| {
                        let on_pattern_line = line_num == pattern_lines.0 || line_num == pattern_lines.1;
                        on_pattern_line.then(|| side_by_side_bindings(ev, b_data)).flatten()
                            .or_else(|| chain_bindings_side_by_side(ev, binding_columns).then(Vec::new))
                    });
                    let ordered = res.as_deref().and_then(|ev| {
                        let points = &row_layout.stack_points;
                        if let Some(&(group, _)) = ev.first().and_then(|e| points.get(&e.get_id()))
                            .filter(|(group, _)| row_layout.generation_ends.contains_key(group))
                        {
                            // Intermediate holder stops draw only dots. Give them
                            // rows in the same MIR sequence as the return arrows.
                            let mut effects = ev.to_vec();
                            effects.extend(b_data.e_data.iter().filter_map(|(_, e)| {
                                let id = e.get_id();
                                (matches!(e, ExternalEvent::RefDie { .. })
                                    && row_layout.generation_ends.contains_key(&id)
                                    && points.get(&id).is_some_and(|&(g, _)| g == group)).then(|| e.clone())
                            }));
                            ordered_store_rows(&effects, points)
                        } else {
                            ordered_store_rows(ev, points)
                        }
                        .or_else(|| ordered_effect_rows(ev, &row_layout.assignment_order, true))
                        .or_else(|| ordered_effect_rows(ev, &row_layout.call_rows, false))
                    });
                    let ex = match res {
                    Some(_) if ordered.is_some() => {
                        let mut row = new_line_num;
                        for mut group in ordered.unwrap() {
                            stacked_stores.extend(group.iter().map(ExternalEvent::get_id));
                            for event in &group {
                                skippable_ev.insert(event.get_id());
                                if let Some((l, _)) = b_data.e_data.iter_mut().find(|(_, e)| e.get_id() == event.get_id()) {
                                    *l = row;
                                }
                                for (l, drop) in &mut b_data.e_data[i..] {
                                    if *l == line_num && drop_at_arrival(drop, event, row_layout) {
                                        skippable_ev.insert(drop.get_id());
                                        *l = row;
                                    }
                                }
                            }
                            same_line_shift = Some((line_num, row - line_num));
                            group.retain(ExternalEvent::is_arrow_ev);
                            let count = group.len().max(1);
                            if !group.is_empty() {
                                new_line_map.insert(row, group);
                            }
                            row += count;
                        }
                        reserve_stack_rows(l_map, new_line_num, row - new_line_num - 1)
                    }
                    Some(ev) if side_by_side.is_some() => {
                        // All on the line's own row, and left out of the
                        // line map, so each is drawn as the first arrow on
                        // its line: straight along the row.
                        for e in &ev {
                            skippable_ev.insert(e.get_id());
                            if let Some((l, _)) = b_data.e_data[i..].iter_mut().find(|(_, p_e)| p_e.get_id() == e.get_id()) {
                                *l = new_line_num;
                            }
                        }
                        binding_columns.extend(side_by_side.into_iter().flatten());
                        0
                    }
                    Some(ev) => { // if there are multiple arrow events on this line
                        let (front, back) = split_same_line_borrow_ends(&ev, Some(b_data), row_layout);
                        let back_line = new_line_num + front.len();
                        for (e, row) in front.iter().map(|e| (e, new_line_num))
                            .chain(back.iter().map(|e| (e, back_line))) {
                            skippable_ev.insert(e.get_id());
                            let mut j = i;
                            while j < size { // need to mutate all their line numbers
                                let (l, p_e) = b_data.e_data.get_mut(j).unwrap();
                                if p_e.get_id() == e.get_id(){
                                    *l = row;
                                    copy_still_borrowed(p_e, e);
                                    break;
                                }
                                j += 1;
                            }
                        }
                        // As in the top-level loop: a variable bound on this
                        // line that an arrow moves out of is bound on the
                        // line's own row, before the arrow's dot (#731;
                        // `Some(pr) => pr,` binds pr.0 and moves it into
                        // m, #1200), as is a closure whose captures it
                        // borrows (#1420), and the uses and scope ends of a
                        // variable an arrow moves into share the arrival's
                        // dot (#1223).
                        let rest: Vec<ExternalEvent> = b_data.e_data[i + 1..].iter()
                            .filter(|(l, p_e)| *l == line_num && !skippable_ev.contains(&p_e.get_id()) && !ev.iter().any(|g| g.get_id() == p_e.get_id()))
                            .map(|(_, p_e)| p_e.clone())
                            .collect();
                        let own_row: HashSet<usize> = rest.iter()
                            .filter(|p_e| binds_source_of_line(p_e, &ev) || binds_borrower_of_line(p_e, &front)
                                || uses_ref_ended_in_front(p_e, &front, &back)
                                || follows_arrival_on_line(p_e, &ev, &rest)
                                || ref_die_with_departure(p_e, &front)
                                || front.iter().any(|g| part_moves_with_whole(p_e, g)))
                            .map(|p_e| p_e.get_id())
                            .collect();
                        for (l, p_e) in b_data.e_data[i + 1..].iter_mut() {
                            if own_row.contains(&p_e.get_id()) && skippable_ev.insert(p_e.get_id()) {
                                *l = new_line_num;
                            }
                        }
                        // As in the top-level loop: the old value's drop at
                        // a reassignment goes with the new value's arrival,
                        // on its dot (`*b = a` in a let-chain's condition,
                        // whose events are drawn in its arm, #1391). It was
                        // drawn after the line's later events (a move of b
                        // after it).
                        for g in front.iter() {
                            let Some(at) = b_data.e_data.iter().position(|(_, p_e)| p_e.get_id() == g.get_id()) else { continue };
                            let row = b_data.e_data[at].0;
                            let drops: Vec<usize> = (at + 1..size)
                                .filter(|&k| b_data.e_data[k].0 == line_num && drop_at_arrival(&b_data.e_data[k].1, g, row_layout)
                                    && !skippable_ev.contains(&b_data.e_data[k].1.get_id()))
                                .collect();
                            for (n, k) in drops.into_iter().enumerate() {
                                let (_, d) = b_data.e_data.remove(k);
                                skippable_ev.insert(d.get_id());
                                b_data.e_data.insert(at + 1 + n, (row, d));
                            }
                        }
                        let mut ev_len = if back.is_empty() { stacked_arrow_rows(&front, false) } else { ev.len() - 1 };
                        if let Some((tracks, n)) = struct_write_tracks(&front).filter(|_| back.is_empty()) {
                            arrow_tracks.extend(tracks);
                            ev_len = half_row_tracks_extra_rows(n);
                        }
                        if is_param_value_line(&ev) {
                            ev_len = 0;
                        }
                        // A stack that ends the borrow of a reference the arm
                        // declares (`let x = ra; (x.to_string(), h)`, #1277):
                        // the rest of the line went on the stack's last row,
                        // where that return arrow runs back to its lender, so
                        // a call's result moved into a column or a scope end
                        // put its dot under the arrow, which ran through it.
                        // Those go a row below the stack instead.
                        let ends_arm_ref = ev.iter().any(|g| matches!(g,
                            ExternalEvent::StaticDie { from: ResourceTy::Value(r), .. }
                            | ExternalEvent::MutableDie { from: ResourceTy::Value(r), .. } if b_data.decl_vars.contains(r)));
                        let below = ends_arm_ref && rest.iter().any(|p_e| !own_row.contains(&p_e.get_id())
                            && !matches!(p_e, ExternalEvent::ClosureCall { .. })
                            && !uses_ref_ended_on_line(p_e, &ev));
                        if ev_len > 0 && back.is_empty() && below {
                            ev_len += 1;
                        }
                        if !back.is_empty() {
                            same_line_shift = Some((line_num, back_line - line_num));
                            new_line_map.insert(back_line, back);
                        }
                        new_line_map.insert(new_line_num, front); // insert new line number into new event line map
                        reserve_stack_rows(l_map, new_line_num, ev_len)
                        },
                        None => {
                            0
                        }
                    };
                    extra_lines += ex;
                    *extras_at_line.entry(line_num).or_insert(0) += ex;
                } else if matches!(e, ExternalEvent::ClosureCall { .. })
                    || (!matches!(same_line_shift, Some((src, _)) if src == line_num)
                        && old_line_map.get(&line_num).is_some_and(|g| uses_ref_ended_on_line(e, g)))
                {
                    // Same as the top-level loop: a closure call's dot,
                    // or an event that draws no arrow (a write through
                    // `*x`, #587), stays on its line, above rows
                    // inserted for stacked arrows on that line.
                    *l -= extras_at_line.get(&line_num).copied().unwrap_or(0);
                }
                // no need for else since we already updated the line
            }
        }
        i += 1;
    }

    // Events between two arrows on the same dot share that dot. The
    // renderer also keeps off-map arrows here (an end in the parent
    // line map, for instance), so they need the same coordinate.
    let anchors: HashMap<_, _> = new_line_map.iter().flat_map(|(&row, group)|
        group.iter().map(move |e| (e.get_id(), row))).collect();
    let mut between = Vec::new();
    let mut bounds = BTreeMap::new();
    for (i, (_, ev)) in b_data.e_data.iter().enumerate() {
        if let Some(&row) = anchors.get(&ev.get_id()) {
            let src = src_line[&ev.get_id()];
            if let Some((j, prev)) = bounds.insert(src, (i, row)) {
                let next_lender = matches!(ev, ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. })
                    .then(|| ResourceAccessPoint_extract(ev).0.extract_rap()).flatten();
                let between_anchors = |e: &ExternalEvent| row_layout.between(b_data.e_data[j].1.get_id(), e.get_id(), ev.get_id());
                if prev == row && next_lender.is_some() && b_data.e_data[j+1..i].iter().any(|(_, e)|
                    ended_ref(e).is_some() && between_anchors(e) && ResourceAccessPoint_extract(e).1.extract_rap() == next_lender
                        && src_line.get(&e.get_id()) == Some(&src)) {
                    // Only events on this source row lie between these
                    // anchors; other branch rows have their own geometry.
                    for k in j+1..i {
                        let e = &b_data.e_data[k].1;
                        if between_anchors(e) && !matches!(e, ExternalEvent::Branch { .. }) {
                            between.push((k, row));
                        }
                    }
                }
            }
        }
    }
    for (k, row) in between { b_data.e_data[k].0 = row; }
    // replace line_map
    b_data.line_map = new_line_map;
    // A line's borrow ends laid out over several rows keep their order in
    // the line, so an end that stayed on the line's row (r2's, `let r2 =
    // r;` with r = &*m) came after those moved below it (r's and m's), and
    // the arm's states ran back up from the lower row: m's column stopped
    // at its lower dot and its dashed rest began a row further down, in
    // mid-air (#1527). The ends of one line go in row order. (Only ends
    // among themselves: a write drawn below the end of the reference it
    // writes through, `r.name = a` with r's last use, #1349, still comes
    // first.)
    row_layout.align_field_handoffs(&mut b_data.e_data);
    row_layout.align_store_events(&mut b_data.e_data, &stacked_stores);
    sort_line_ends_by_row(&mut b_data.e_data, &src_line);
    note_still_borrowed_on_later_rows(&mut b_data.e_data, &src_line, &row_layout.checked_shared_ends);
    extra_lines - old_extra_lines

}

/// Recursively shift every source-line reference inside an
/// `ExternalEvent` by `shift(line)`. Used when we inject blank
/// source lines between back-to-back functions.
fn shift_event_lines<F: Fn(usize) -> usize>(ev: &mut ExternalEvent, shift: &F) {
    if let ExternalEvent::Branch { branches, branch_type, split_point, merge_point, .. } = ev {
        *split_point = shift(*split_point);
        *merge_point = shift(*merge_point);
        match branch_type {
            crate::svg_generator::data::BranchType::If(_, v)
            | crate::svg_generator::data::BranchType::Loop(_, v)
            | crate::svg_generator::data::BranchType::Match(_, v) => {
                for (s, e) in v.iter_mut() {
                    *s = shift(*s);
                    *e = shift(*e);
                }
            }
        }
        for branch in branches.iter_mut() {
            for (line, sub) in branch.e_data.iter_mut() {
                *line = shift(*line);
                shift_event_lines(sub, shift);
            }
            let new_line_map: BTreeMap<usize, Vec<ExternalEvent>> = branch.line_map
                .iter()
                .map(|(k, v)| {
                    let mut v = v.clone();
                    for sub in v.iter_mut() { shift_event_lines(sub, shift); }
                    (shift(*k), v)
                })
                .collect();
            branch.line_map = new_line_map;
        }
    }
}

/// `(split_point, merge_point)` of every conditional in `ev` (nested
/// ones included) whose branches share source lines and that draws
/// branch columns (some variable is live in it).
fn collect_collapsed_branches(ev: &ExternalEvent, out: &mut Vec<(usize, usize)>) {
    if let ExternalEvent::Branch { branches, split_point, merge_point, live_vars, .. } = ev {
        if branch_is_collapsed(*split_point, *merge_point) && !live_vars.is_empty() {
            out.push((*split_point, *merge_point));
        }
        for branch in branches {
            for (_, sub) in &branch.e_data {
                collect_collapsed_branches(sub, out);
            }
        }
    }
}

/// Drop the source lines the plugin marked `// rustviz: hide` (the whole fn
/// body, plus its leading blank line) and shift every line-keyed structure
/// down to close the gap.
fn hide_source_lines(annotated_src_str: &str, source_rs_str: &str, visualization_data: &mut VisualizationData, hide_lines: &HashSet<usize>) -> (String, String) {
    if hide_lines.is_empty() {
        (annotated_src_str.to_string(), source_rs_str.to_string())
    } else {
        #[expect(clippy::disallowed_methods, reason = "sorted on the next line")]
        let mut sorted: Vec<usize> = hide_lines.iter().copied().collect();
        sorted.sort();
        let removed_set: HashSet<usize> = hide_lines.clone();
        // Number of hidden lines strictly less than `l`.
        let removed_before = move |l: usize| -> usize {
            sorted.iter().take_while(|&&r| r < l).count()
        };
        let shift = |l: usize| -> usize { l - removed_before(l) };

        let pruned_a: String = annotated_src_str
            .lines()
            .enumerate()
            .filter(|(i, _)| !removed_set.contains(&(i + 1)))
            .map(|(_, l)| l)
            .collect::<Vec<_>>()
            .join("\n");
        let pruned_s: String = source_rs_str
            .lines()
            .enumerate()
            .filter(|(i, _)| !removed_set.contains(&(i + 1)))
            .map(|(_, l)| l)
            .collect::<Vec<_>>()
            .join("\n");

        // Drop fn_start_lines pointing into a hidden range (the fn
        // is gone), shift the rest.
        visualization_data
            .fn_start_lines
            .retain(|_, l| !removed_set.contains(l));
        #[expect(clippy::disallowed_methods, clippy::iter_over_hash_type, reason = "updates each value on its own")]
        for v in visualization_data.fn_start_lines.values_mut() {
            *v = shift(*v);
        }

        // Drop events on hidden lines (events inside hidden fn
        // bodies); shift line numbers on the rest. Branch events
        // recurse via `shift_event_lines` and use the same closure.
        visualization_data
            .preprocess_external_events
            .retain(|(l, _)| !removed_set.contains(l));
        for (l, ev) in visualization_data.preprocess_external_events.iter_mut() {
            *l = shift(*l);
            shift_event_lines(ev, &shift);
        }

        let shifted_elm: BTreeMap<usize, Vec<ExternalEvent>> = visualization_data
            .event_line_map
            .iter()
            .filter(|(k, _)| !removed_set.contains(k))
            .map(|(k, v)| {
                let mut v = v.clone();
                for sub in v.iter_mut() { shift_event_lines(sub, &shift); }
                (shift(*k), v)
            })
            .collect();
        visualization_data.event_line_map = shifted_elm;

        // Prune source anchors before shifting rows so a hidden note
        // cannot land on the event that takes its place.
        visualization_data.approx_notes.retain(|note| {
            !matches!(note, crate::svg_generator::data::ApproxNote::SourceRow { line, .. }
                if removed_set.contains(line))
        });
        for note in visualization_data.approx_notes.iter_mut() {
            note.map_lines(|l| shift(l));
        }

        (pruned_a, pruned_s)
    }
}

/// Force a blank source line before each non-first fn that doesn't already
/// have one, and around a conditional whose branches share lines. Returns
/// the padded annotated and plain sources and the visual rows of the blanks
/// inserted.
fn insert_blank_rows(annotated_src_str: &str, source_rs_str: &str, visualization_data: &mut VisualizationData) -> (String, String, HashSet<usize>) {
    // Force a blank source line before each non-first fn that doesn't
    // already have one. Without this, per-fn labels (which are placed
    // one row above the fn signature) land on top of the previous
    // fn's last timeline row. Done in source-line space at the top of
    // render_svg so the rest of the pipeline sees consistent line
    // numbers.
    let a_lines_orig: Vec<&str> = annotated_src_str.lines().collect();
    let s_lines_orig: Vec<&str> = source_rs_str.lines().collect();

    #[expect(clippy::disallowed_methods, reason = "sorted on the next statement")]
    let mut sorted_fn_starts: Vec<usize> = visualization_data
        .fn_start_lines
        .values()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    sorted_fn_starts.sort();

    let mut needs_blank_at: Vec<usize> = Vec::new();
    for &src_f in sorted_fn_starts.iter().skip(1) {
        if src_f < 2 { continue; }
        let prev = a_lines_orig.get(src_f - 2).map(|s| s.trim()).unwrap_or("");
        if !prev.is_empty() {
            needs_blank_at.push(src_f);
        }
    }
    // A conditional whose branches share lines gets a blank row above
    // its first line and below its last, unless there already is one:
    // its branches are drawn as a diamond whose top and bottom corners
    // (the split and the join) sit on those rows (#117).
    let mut collapsed: Vec<(usize, usize)> = Vec::new();
    for (_, ev) in visualization_data.preprocess_external_events.iter() {
        collect_collapsed_branches(ev, &mut collapsed);
    }
    let is_blank = |line: usize| a_lines_orig.get(line.wrapping_sub(1)).map_or(true, |s| s.trim().is_empty());
    for &(split, merge) in &collapsed {
        if split >= 2 && !is_blank(split - 1) {
            needs_blank_at.push(split);
        }
        if merge < a_lines_orig.len() && !is_blank(merge + 1) {
            needs_blank_at.push(merge + 1);
        }
    }
    needs_blank_at.sort();
    needs_blank_at.dedup();
    // One whose split is on a fn's signature line (a one-line fn, `fn
    // pick(x, y) -> &str { if … { x } else { y } }`) forks on the row
    // above the signature, where the fn's column headers are drawn: the
    // fork dots and the condition's call logo sat on the headers (#1342).
    // The headers go a row higher (`raised_headers`). And one whose join
    // is on the last line before a fn joins on the row below that line,
    // where the next fn's headers are drawn. So a fn gets a blank row for
    // its headers, one for its fork, and one for the join above it (the
    // first fn, only one for its fork: its headers may sit above the first
    // line or on a line outside any fn, as they do anyway).
    for for_split in sorted_fn_starts.iter().copied().filter(|&f| f >= 1) {
        let first = sorted_fn_starts.first() == Some(&for_split);
        let raised = collapsed.iter().any(|(split, _)| *split == for_split);
        let blank_above = (1..for_split).rev().take_while(|&l| is_blank(l)).count();
        let above = for_split - 1 - blank_above;
        let join_above = above >= 1 && collapsed.iter().any(|(_, merge)| *merge == above);
        let rows = if first { usize::from(raised) } else { 1 + usize::from(raised) + usize::from(join_above) };
        if raised {
            #[expect(clippy::disallowed_methods, clippy::iter_over_hash_type, reason = "collects into a set")]
            for (hash, line) in visualization_data.fn_start_lines.iter() {
                if *line == for_split {
                    visualization_data.raised_headers.insert(*hash);
                }
            }
        }
        // Up to that many blank rows above the line (the ones pushed
        // above count towards them); listed once per row.
        let have = blank_above + usize::from(needs_blank_at.contains(&for_split));
        needs_blank_at.extend(std::iter::repeat_n(for_split, rows.saturating_sub(have)));
    }
    needs_blank_at.sort();

    let new_a_str: String;
    let new_s_str: String;
    // Visual-row positions (1-indexed) of the synthetic blank lines
    // we just inserted. The Kth blank lands at `needs_blank_at[K]
    // + K` because K earlier inserts have already shifted everything
    // after them by one. The code-panel renderer consults this to
    // leave those rows un-numbered in the gutter — line numbers in
    // the visualization stay 1:1 with the user's editor.
    let synthetic_blank_rows: HashSet<usize> = needs_blank_at
        .iter()
        .enumerate()
        .map(|(i, src)| src + i)
        .collect();
    if needs_blank_at.is_empty() {
        new_a_str = annotated_src_str.to_string();
        new_s_str = source_rs_str.to_string();
    } else {
        let blanks_at = |line: usize| needs_blank_at.iter().filter(|&&l| l == line).count();
        let mut new_a: Vec<String> = Vec::with_capacity(a_lines_orig.len() + needs_blank_at.len());
        let mut new_s: Vec<String> = Vec::with_capacity(s_lines_orig.len() + needs_blank_at.len());
        for (i, line) in a_lines_orig.iter().enumerate() {
            new_a.extend(std::iter::repeat_n(String::new(), blanks_at(i + 1)));
            new_a.push((*line).to_string());
        }
        for (i, line) in s_lines_orig.iter().enumerate() {
            new_s.extend(std::iter::repeat_n(String::new(), blanks_at(i + 1)));
            new_s.push((*line).to_string());
        }
        new_a_str = new_a.join("\n");
        new_s_str = new_s.join("\n");

        let blanks = needs_blank_at.clone();
        let shift = |line: usize| -> usize {
            line + blanks.iter().filter(|&&f| f <= line).count()
        };

        #[expect(clippy::disallowed_methods, clippy::iter_over_hash_type, reason = "updates each value on its own")]
        for v in visualization_data.fn_start_lines.values_mut() {
            *v = shift(*v);
        }
        for (line, ev) in visualization_data.preprocess_external_events.iter_mut() {
            *line = shift(*line);
            shift_event_lines(ev, &shift);
        }
        let shifted_elm: BTreeMap<usize, Vec<ExternalEvent>> = visualization_data
            .event_line_map
            .iter()
            .map(|(k, v)| {
                let mut v = v.clone();
                for sub in v.iter_mut() { shift_event_lines(sub, &shift); }
                (shift(*k), v)
            })
            .collect();
        visualization_data.event_line_map = shifted_elm;
    }
    (new_a_str, new_s_str, synthetic_blank_rows)
}

/// Give every external event its row, inserting the extra rows stacked arrows
/// need. Returns the number of rows inserted below each line.
fn place_external_events(source_rs_str: &str, visualization_data: &mut VisualizationData, one_row_per_arm: &BTreeSet<usize>) -> HashMap<usize, usize> {
    //-----------------------update line number for external events------------------
    // This might be the worst part of the code-base
    // extra lines need to be 'inserted' when two (or more) events that produce an arrow
    // occur on the same line (since the second+ arrow is rendered like a trapezoid)
    // However, it becomes more complicated with branches. The events inside branches need to actually be
    // mutated while the global events are just re-added. Honestly there's probably a better way to do this
    // but it turned out this way because it's built on RV1 code.
    // It's disgusting because it needs to be a single pass.
    // Layout chooses display rows and arrow tracks. Replay the events on
    // each dot in the body's semantic order, including off-map call uses.
    let sequence: HashMap<_, _> = visualization_data.preprocess_external_events.iter()
        .enumerate().map(|(i, (_, e))| (e.get_id(), i)).collect();
    let mut placed: Vec<(usize, ExternalEvent)> = Vec::new();
    let mut stacked_stores = BTreeSet::new();
    let mut i: usize = 0;
    let size: usize = visualization_data.preprocess_external_events.len();
    let mut event_line_map_replace: BTreeMap<usize, Vec<ExternalEvent>> = BTreeMap::new();
    let mut extra_lines: usize = 0;
    // Source lines used to absorb stacked-arrow extras into pre-existing
    // blank lines below — see the `Some(ev)` branch in the loop.
    let source_lines_for_absorb: Vec<&str> = source_rs_str.lines().collect();
    // (source_line, extras_inserted_immediately_after_this_line). Records
    // each stacked-arrow site so we can apply the same shift to
    // fn_start_lines below — otherwise per-fn label y is computed in
    // source-line space while everything else (events, code panel rows)
    // is in visual-row space, and a fn whose signature sits past a
    // stacked arrow would land its label on top of the previous fn's
    // last timeline row.
    let mut extras_at_source_line: Vec<(usize, usize)> = Vec::new();
    // Rows a conditional's arms inserted (stacked arrows in an arm, and
    // the rows `OneLineArmGaps` adds), by the conditional's source line:
    // only for placing the fns' column headers below.
    let mut branch_extras: Vec<(usize, usize)> = Vec::new();
    // A variable moved / copied into a call (`take(y)`, `takes(s, r.len())`)
    // on a line where another arrow lands (typically a borrow ending)
    // joins that line's stacked arrows, so the two are drawn on separate
    // rows instead of one covering the other (#200).
    let into_fn_extra: Vec<(usize, ExternalEvent)> = visualization_data
        .preprocess_external_events
        .iter()
        .filter(|(line, event)| {
            event.is_arrow_ev()
                && matches!(event, ExternalEvent::Move { .. } | ExternalEvent::Copy { .. })
                && visualization_data.event_line_map.get(line).map_or(false, |ev| {
                    !ev.iter().any(|x| x.get_id() == event.get_id())
                })
                && {
                    let (from, to) = ResourceAccessPoint_extract(event);
                    from.extract_rap().map_or(false, |rap| !rap.is_fn())
                        && to.extract_rap().map_or(false, |rap| rap.is_fn())
                }
        })
        .map(|(line, event)| (*line, event.clone()))
        .collect();
    for (line, event) in into_fn_extra {
        if let Some(ev) = visualization_data.event_line_map.get_mut(&line) {
            ev.push(event);
        }
    }
    for (row, event) in &visualization_data.preprocess_external_events {
        if visualization_data.row_layout.transfer_stack.contains(&event.get_id()) {
            let arrows = visualization_data.event_line_map.entry(*row).or_default();
            if !arrows.iter().any(|e| e.get_id() == event.get_id()) {
                arrows.push(event.clone());
            }
        }
    }
    for arrows in visualization_data.event_line_map.values_mut() {
        if arrows.len() > 1 {
            visualization_data.row_layout.order_transfers(arrows);
        }
    }
    let mut skippable_ev: HashSet<usize> = HashSet::new();
    // Arrows of the top level's line map that an arm holds and lists in
    // its own line map, so the arm draws them (a borrow end moved into
    // the arm a let-chain's later parts are drawn in, #1279): by id.
    let top_level_ids: HashSet<usize> = visualization_data.preprocess_external_events.iter().map(|(_, e)| e.get_id()).collect();
    let arm_drawn: HashSet<usize> = arm_listed_arrows(&visualization_data.preprocess_external_events)
        .into_iter().filter(|id| !top_level_ids.contains(id)).collect();
    let stages = &visualization_data.row_layout.reference_result_stages;
    let staged_lines: BTreeMap<_, _> = visualization_data.event_line_map.iter().filter_map(|(&line, arrows)| {
        let mut arrows = arrows.iter().filter(|e| !arm_drawn.contains(&e.get_id()));
        let &(group, _) = stages.get(&arrows.next()?.get_id())?;
        arrows.all(|e| stages.get(&e.get_id()).is_some_and(|&(g, _)| g == group)).then_some((line, group))
    }).collect();
    let mut line_insertion_map: HashMap<usize, usize> = HashMap::new();
    // The let-chain bindings the plugin found (before the arms' own are
    // added below).
    let chain_pairs = visualization_data.binding_columns.clone();
    // Same as in `mutate_branch_lines`: (source line, visual row) for
    // the rest of a line whose borrow ends were moved down a row.
    let mut same_line_row: Option<(usize, usize)> = None;
    let mut let_else_joins = BTreeMap::<usize, usize>::new();
    let mut first_lines: HashMap<u64, usize> = HashMap::new();
    first_event_lines(&visualization_data.preprocess_external_events, &mut first_lines);
    // The source line a conditional over several lines splits on, and the
    // rows inserted before it: an event listed after it on that line (a
    // borrow whose last use is the condition, `if r.is_empty() {`) is on
    // the split row, above the rows its arms inserted, not that many rows
    // further down, inside an arm (#1417).
    let mut split_rows: Option<(usize, usize)> = None;
    while i < size {
        let layout = &visualization_data.row_layout;
        let release_row = match &visualization_data.preprocess_external_events[i].1 {
            ExternalEvent::Branch { id, .. }
                if layout.pre_chain_releases.iter().any(|end| layout.end_before_fork.get(end) == Some(id)) =>
            {
                placed.iter().filter_map(|(row, event)| {
                    let end = event.get_id();
                    (layout.pre_chain_releases.contains(&end) && layout.end_before_fork.get(&end) == Some(id)).then_some(*row)
                }).max()
            }
            _ => None,
        };
        let (line_num, event) = visualization_data.preprocess_external_events.get_mut(i).unwrap();
        let mut branch_line = 0;
        if skippable_ev.contains(&event.get_id()) {
            i += 1;
            continue;
        }
        let matched = layout.let_else_success_forks.get(&event.get_id());
        let success_row = matched.and_then(|fork| let_else_joins.get(fork)).copied();
        if let Some(join) = success_row {
            let padding = join.saturating_sub(*line_num + extra_lines);
            if padding > 0 {
                *line_insertion_map.entry(*line_num + extra_lines).or_default() += padding;
                extra_lines += padding;
            }
            same_line_row = Some((*line_num, join));
        }
        let stage_group = matched.is_none().then(|| staged_lines.get(line_num).copied()).flatten();
        if !event.is_arrow_ev() && stages.get(&event.get_id()).is_some_and(|&(group, _)| Some(group) == stage_group) {
            // The argument's call mark is placed with the returns below.
            i += 1;
            continue;
        }
        // println!("skippable events {:#?}", skippable_ev);
        // println!("line {} event {:#?}", line_num, event);
        match event {
            // need to mutate line numbers of events inside the branch
            ExternalEvent::Branch { branches, split_point, merge_point, branch_type, live_vars, id, .. } => {
                let gaps = OneLineArmGaps::of(branches, branch_type, *merge_point, *line_num, live_vars, &line_insertion_map, &visualization_data.binding_columns, &visualization_data.arrow_tracks, false, one_row_per_arm.contains(id), one_row_per_arm, &visualization_data.row_layout);
                if let Some(end) = release_row {
                    let row = *split_point + extra_lines;
                    let padding = (end + 1 + usize::from(gaps.fork_above)).saturating_sub(row);
                    if padding > 0 {
                        *line_insertion_map.entry(row).or_default() += padding;
                        extra_lines += padding;
                    }
                }
                split_rows = (*merge_point > *split_point).then_some((*split_point, extra_lines));
                *split_point += extra_lines;
                branch_line = *line_num + extra_lines;
                let extra_before = extra_lines;
                let fork_row = *split_point - usize::from(gaps.fork_above);
                for (j, branch) in branches.iter_mut().enumerate() {
                    let (start, end) = branch_type.get_mut_start_end(j);
                    let before_gap = extra_lines;
                    if gaps.before_arm(j) {
                        *line_insertion_map.entry(*start + extra_lines).or_insert(0) += 1;
                        extra_lines += 1;
                    }
                    let pattern_lines = (*line_num, *start);
                    *start += arm_start_shift(*start, *line_num, before_gap, extra_lines);
                    // recurse into the branch
                    let b = mutate_branch_lines(branch, &mut line_insertion_map, extra_lines, pattern_lines, &mut visualization_data.binding_columns, &mut visualization_data.arrow_tracks, gaps.spread(), Some((fork_row, gaps.fork_above)), one_row_per_arm, &mut visualization_data.fork_above, &visualization_data.row_layout);
                    extra_lines += b;
                    *end += extra_lines;
                }
                if gaps.before_merge()
                    || one_line_join_below(branches, live_vars, *line_num, *merge_point, *split_point, *merge_point + extra_lines)
                {
                    *line_insertion_map.entry(*merge_point + extra_lines).or_insert(0) += 1;
                    extra_lines += 1;
                }
                for _ in 0..rows_below_nested_diamonds(branches, *line_num, *merge_point, *merge_point + extra_lines) {
                    *line_insertion_map.entry(*merge_point + extra_lines).or_insert(0) += 1;
                    extra_lines += 1;
                }
                let merge_row = *merge_point + extra_lines;
                let late_rows = rows_below_late_arm_events(branches, live_vars, merge_row);
                *line_insertion_map.entry(merge_row).or_default() += late_rows;
                extra_lines += late_rows;
                *merge_point += extra_lines + usize::from(gaps.join_past_inner);
                let_else_joins.insert(*id, *merge_point + usize::from(branch_is_collapsed(*split_point, *merge_point)));
                if gaps.fork_above && !branch_is_collapsed(*split_point, *merge_point) {
                    visualization_data.fork_above.insert(*id);
                }
                if extra_lines > extra_before {
                    branch_extras.push((*line_num, extra_lines - extra_before));
                }
            }
            _ => {}
        }
        // copies
        let line_num = *line_num;
        let event = event.clone();
        let final_line_num = match same_line_row {
            _ if branch_line != 0 => branch_line,
            Some((src, row)) if src == line_num => row,
            _ => match split_rows {
                Some((src, extra)) if src == line_num => line_num + extra,
                _ => line_num + extra_lines,
            },
        };

        // append event
        // append any events that are on the same line in event line map to avoid double counting
        if event.is_arrow_ev() {
            // `event_line_map` only holds variable-to-variable arrows.
            // An arrow that isn't in it but shares the line used to
            // stand in for the whole line: the map's events were
            // appended (again, if already done) and the arrow itself
            // was dropped. That lost e.g. `Move from String::from to
            // s.b` next to `Move from t to s.c`. A Move/Copy out of or
            // into a function call, to the caller, or into a place with no
            // column (`self.name = s`, `r.name = s`: `to` is
            // Anonymous; otherwise s would later be shown dropping a
            // resource it gave away) now gets appended on its own, as
            // does a borrow of a temporary (`let r = &{};`, `let r =
            // &S { a: 4 };`: `from` is Anonymous), which otherwise loses
            // r's "immutably borrows a resource" start whenever r's
            // borrow also ends on that line (#204).
            //
            // The off-map arrows still left out are ones whose endpoints
            // are wrong upstream, so drawing them would add a false
            // tooltip: a reference's borrow "returned" to a function it
            // never borrowed from (`for word in s.split_whitespace()`:
            // "Return immutably borrowed resource from word to
            // split_whitespace"), and calling a closure read as
            // initialising it ("add_one is initialized with a copy of
            // Anonymous resource"). A Copy from a temporary into a
            // function's argument (`Some(*x + 1)`) draws nothing either
            // way.
            let id = event.get_id();
            let line_ev = visualization_data.event_line_map.get(&line_num);
            let in_map = line_ev.map_or(false, |ev| ev.iter().any(|x| x.get_id() == id));
            if line_ev.is_some() && !in_map {
                let (from, to) = ResourceAccessPoint_extract(&event);
                let is_transfer = matches!(event, ExternalEvent::Move { .. } | ExternalEvent::Copy { .. });
                let from_fn = from.extract_rap().map_or(false, |rap| rap.is_fn());
                // A value moved / copied into a call (`take(b)`,
                // `it.sum()`): dropping it left `b` shown as still
                // owning (and later dropping) what it gave away.
                let into_fn = to.extract_rap().map_or(false, |rap| rap.is_fn())
                    && !from_fn;
                let into_unmodelled_place = matches!(to, ResourceTy::Anonymous | ResourceTy::Temporary { .. })
                    && !matches!(from, ResourceTy::Anonymous);
                // A pattern's binding of a literal's element (`n` in `(s,
                // n) => …` on `match (&t, 1)`): an arrow from nowhere,
                // which gives the variable its value. Left out, n's
                // column never got one (#1281).
                let bound_from_literal = is_transfer
                    && matches!(from, ResourceTy::Anonymous)
                    && matches!(to, ResourceTy::Value(r) if !r.is_fn() && !r.is_closure());
                let is_borrow = matches!(event, ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. });
                let borrow_of_temporary = is_borrow
                    && matches!(from, ResourceTy::Anonymous)
                    && matches!(to, ResourceTy::Value(_) | ResourceTy::Deref(_));
                // A borrow by something with no column (the loop's
                // iterator's `&pairs` in `for &(a, b) in &pairs`, #885) is
                // no arrow: drawn on the lender's column alone. It was
                // lost when its line had arrows (#1390's copies).
                let lend_to_unmodelled = is_borrow
                    && matches!(to, ResourceTy::Anonymous)
                    && matches!(from, ResourceTy::Value(r) if !r.is_fn());
                // A reference parameter's borrow ending (`r`'s last use
                // in `fn f(r: &mut T)` returns the borrow to the
                // caller) shares its line with the write through `r`
                // in `r[0] = x;` / `*r = s;`.
                let ref_param_ends = matches!(event, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. })
                    && matches!(to, ResourceTy::Caller);
                // A borrow stored in a place with no column (`v[0] = &u`,
                // `rh.r = &t`, #282) and its end are drawn on the
                // lender's column only, with no arrow, so they never
                // join the line's arrows. They used to be lost whenever
                // their line had another arrow (`rh`'s borrow of `hold`
                // ending on `rh.r = &t;`, #512).
                let place_borrow = (is_borrow && matches!(to, ResourceTy::Index(..)))
                    || (matches!(event, ExternalEvent::StaticDie { .. } | ExternalEvent::MutableDie { .. })
                        && (matches!(from, ResourceTy::Index(..)) || (matches!(from, ResourceTy::Anonymous)
                            && visualization_data.state_table.end_loans.contains_key(&event.get_id()))));
                // A borrow kept by the closure a call returned (`let g =
                // keep(|| s.len());`, #686) isn't one of the line's
                // stacked arrows (see `add_external_event`): it follows
                // the closure's arrival from the call on g's column.
                let kept_by_returned_closure = matches!(&event,
                    ExternalEvent::StaticBorrow { via, .. } | ExternalEvent::MutableBorrow { via, .. } if returned_closure(via));
                // The end, where a `for` loop ends, of the borrow its
                // iterator holds (#868) is no arrow either. It used to be
                // lost when its line had an arrow: `let r = &mut s; for e
                // in r.iter_mut() { .. }` ends r's own borrow of s there
                // too (#1046).
                let loop_iterator_end = matches!(&event,
                    ExternalEvent::StaticDie { static_lender: Some(StaticLender::LoopIterator { .. } | StaticLender::LoopHeadBorrow { .. }), .. }
                    | ExternalEvent::MutableDie { static_lender: Some(StaticLender::LoopIterator { .. } | StaticLender::LoopHeadBorrow { .. }), .. });
                if (is_transfer && (from_fn || into_fn || matches!(to, ResourceTy::Caller) || into_unmodelled_place))
                    || bound_from_literal
                    || borrow_of_temporary
                    || lend_to_unmodelled
                    || kept_by_returned_closure
                    || ref_param_ends
                    || place_borrow
                    || loop_iterator_end {
                    // The end of the caller's loan held by a column whose
                    // other borrows the line's stacked arrows give back
                    // (`k` in `let k = [a, b, c];` with `a` a moved `&mut`
                    // parameter, #1337) goes on the dot those arrows leave
                    // from, the line's own row, not on the row below the
                    // stack, where it was a second dot saying the same.
                    let row = match line_ev {
                        Some(g) if ref_param_ends && !matches!(same_line_row, Some((src, _)) if src == line_num)
                            && g.iter().filter_map(ended_ref).any(|r| ended_ref(&event) == Some(r)) =>
                            final_line_num - extras_at_source_line.iter().filter(|(s, _)| *s == line_num).map(|(_, ex)| *ex).sum::<usize>(),
                        _ => final_line_num,
                    };
                    placed.push((row, event.clone()));
                }
                i += 1;
                continue;
            }
            // The arms have already reserved rows for their arrows.
            // Plan the parent stack from the arrows it actually draws.
            let res = line_ev.map(|evs| evs.iter()
                .filter(|e| !arm_drawn.contains(&e.get_id()) && layout.let_else_success_forks.get(&e.get_id()) == matched)
                .cloned().collect::<Vec<_>>());
            let ordered = res.as_deref().and_then(|ev| {
                if let Some(group) = stage_group {
                    let mut groups = BTreeMap::<_, Vec<_>>::new();
                    for (_, event) in visualization_data.preprocess_external_events.iter()
                        .filter(|(row, e)| *row == line_num && !layout.let_else_success_forks.contains_key(&e.get_id())) {
                        if let Some((_, stage)) = stages.get(&event.get_id()).filter(|&&(g, _)| g == group) {
                            groups.entry(stage).or_default().push(event.clone());
                        }
                    }
                    return Some(groups.into_values().collect());
                }
                if ev.iter().any(|e| visualization_data.row_layout.transfer_stack.contains(&e.get_id())) {
                    return Some(ev.iter().cloned().map(|e| vec![e]).collect());
                }
                ordered_store_rows(ev, &visualization_data.row_layout.stack_points).or_else(|| ordered_effect_rows(ev, &visualization_data.row_layout.assignment_order, true)).or_else(|| ordered_effect_rows(ev, &visualization_data.row_layout.call_rows, false))
            });
            let ex = match res {
                Some(_) if ordered.is_some() => {
                    let mut row = final_line_num;
                    let mut needed = 0;
                    for mut group in ordered.unwrap() {
                        stacked_stores.extend(group.iter().map(ExternalEvent::get_id));
                        for e in &group {
                            placed.push((row, e.clone()));
                            skippable_ev.insert(e.get_id());
                            for (_, drop) in visualization_data.preprocess_external_events[i + 1..].iter()
                                .filter(|(l, d)| *l == line_num && drop_at_arrival(d, e, &visualization_data.row_layout)) {
                                if skippable_ev.insert(drop.get_id()) {
                                    placed.push((row, drop.clone()));
                                }
                            }
                        }
                        same_line_row = Some((line_num, row));
                        group.retain(ExternalEvent::is_arrow_ev);
                        let count = group.len().max(1);
                        if !group.is_empty() {
                            event_line_map_replace.insert(row, group);
                        }
                        needed += count;
                        row += count;
                    }
                    let blanks = source_lines_for_absorb.iter().skip(line_num).take_while(|l| l.trim().is_empty()).count();
                    let extra = (needed - 1).saturating_sub(blanks);
                    reserve_stack_rows(&mut line_insertion_map, final_line_num, extra)
                }
                Some(ev) if chain_bindings_side_by_side(&ev, &chain_pairs) => {
                    // A let-chain's bindings (#584): all on the line's
                    // own row, and left out of the line map, so each is
                    // drawn as the first arrow on its line, straight
                    // along the row (see `mutate_branch_lines`).
                    for e in &ev {
                        placed.push((final_line_num, e.clone()));
                        skippable_ev.insert(e.get_id());
                    }
                    0
                }
                Some(ev) => { // if there are multiple arrow events on this line
                    let (mut front, mut back) = split_same_line_borrow_ends(&ev, None, &visualization_data.row_layout);
                    // A field's part of a new value that arrives after the
                    // line moves its whole struct away (`x = Pair { a: s2, b:
                    // x.into_a() }`, #1546) goes below the move, with the
                    // struct's own new value.
                    if front.iter().any(|e| arrives_after_whole_move(e, &ev)) && front.iter().any(|e| !arrives_after_whole_move(e, &ev)) {
                        let (late, early): (Vec<ExternalEvent>, Vec<ExternalEvent>) = front.into_iter().partition(|e| arrives_after_whole_move(e, &ev));
                        front = early;
                        back.splice(0..0, late);
                    }
                    let back_row = final_line_num + front.len();
                    let rest_of_line: Vec<ExternalEvent> = visualization_data.preprocess_external_events[i + 1..]
                        .iter()
                        .filter(|(l, e)| *l == line_num && !ev.iter().any(|g| g.get_id() == e.get_id())
                            && (!layout.let_else_success_forks.contains_key(&e.get_id())
                                || layout.let_else_success_forks.get(&e.get_id()) == matched))
                        .map(|(_, e)| e.clone())
                        .collect();
                    // A variable bound on this line and copied or moved out
                    // of by one of its arrows is bound first: its binding
                    // goes on the line's own row, before the arrow's dot
                    // (#731).
                    // (And a use of a reference whose end the stack's first
                    // rows draw, before that end, #1424.)
                    let use_first: Vec<&ExternalEvent> = rest_of_line.iter()
                        .filter(|e| !skippable_ev.contains(&e.get_id()) && uses_ref_ended_in_front(e, &front, &back))
                        .collect();
                    for e in rest_of_line.iter().filter(|e| binds_source_of_line(e, &ev) || binds_borrower_of_line(e, &front)
                        || use_first.iter().any(|u| u.get_id() == e.get_id())) {
                        placed.push((final_line_num, e.clone()));
                        skippable_ev.insert(e.get_id());
                    }
                    for (e, row) in front.iter().map(|e| (e, final_line_num))
                        .chain(back.iter().map(|e| (e, back_row))) {
                        // The call whose result a borrow of the stack's
                        // first rows comes from (`let m2 =
                        // v.last_mut().unwrap();` after `if let Some(x2) =
                        // v.get(0) {` on one line) lends the lender first,
                        // on the borrow's row. Left in the line's sequence,
                        // it was appended on the row below the stack, after
                        // m2's borrow had ended (#1529).
                        if row == final_line_num && !back.is_empty() {
                            let pos = |id: usize| visualization_data.preprocess_external_events.iter().position(|(_, x)| x.get_id() == id);
                            let at = pos(e.get_id());
                            let lends: Vec<&ExternalEvent> = rest_of_line.iter().filter(|p| lends_for_borrow(p, e) && pos(p.get_id()) < at).collect();
                            for p in lends {
                                if skippable_ev.insert(p.get_id()) {
                                    placed.push((row, p.clone()));
                                }
                            }
                        }
                        // A reference this arrow gives a new value, whose
                        // old borrow ends on this line (`r2` in `(r1, r2)
                        // = (r2, r1);`, #751): the end comes before the
                        // new value, on the arrow's row. Left in the
                        // line's sequence it was appended after the rows
                        // inserted for the stack, below the swap.
                        for d in rest_of_line.iter().filter(|d| ref_die_before_arrow(d, e, line_num, &first_lines) || drop_before_new_borrow(d, e) || drop_with_lender_return(d, e)) {
                            if skippable_ev.contains(&d.get_id()) {
                                continue;
                            }
                            placed.push((row, d.clone()));
                            skippable_ev.insert(d.get_id());
                        }
                        placed.push((row, e.clone()));
                        skippable_ev.insert(e.get_id());
                        // The struct's fields move with it, on its row (#1283).
                        for d in rest_of_line.iter().filter(|d| part_moves_with_whole(d, e)) {
                            if skippable_ev.insert(d.get_id()) {
                                placed.push((row, d.clone()));
                            }
                        }
                        for d in rest_of_line.iter().filter(|d| drop_at_arrival(d, e, &visualization_data.row_layout)) {
                            if skippable_ev.insert(d.get_id()) {
                                placed.push((row, d.clone()));
                            }
                        }
                    }
                    // What later uses or ends a variable an arrow moved
                    // into shares the arrival's dot (#1223).
                    for e in rest_of_line.iter().filter(|e| follows_arrival_on_line(e, &ev, &rest_of_line)) {
                        if skippable_ev.insert(e.get_id()) {
                            placed.push((final_line_num, e.clone()));
                        }
                    }
                    // Stacked arrows draw at consecutive vertical positions
                    // starting at this line's row; we'd normally insert
                    // (n - 1) blank rows below to give them clearance.
                    // But if the source already has consecutive blank
                    // lines right after `line_num`, those blank rows do
                    // the same job — reuse them instead of stacking our
                    // own on top, which produces an awkward double gap.
                    let mut needed = if back.is_empty() { stacked_arrow_rows(&front, true) } else { ev.len() - 1 };
                    if let Some((tracks, n)) = struct_write_tracks(&front).filter(|_| back.is_empty()) {
                        visualization_data.arrow_tracks.extend(tracks);
                        needed = half_row_tracks_extra_rows(n);
                    }
                    if is_param_value_line(&ev) {
                        needed = 0;
                    }
                    let trailing_blanks = source_lines_for_absorb
                        .iter()
                        .skip(line_num) // 1-indexed → start at the line right after line_num
                        .take_while(|l| l.trim().is_empty())
                        .count();
                    let to_insert = needed.saturating_sub(trailing_blanks);
                    if !back.is_empty() {
                        same_line_row = Some((line_num, back_row));
                        event_line_map_replace.insert(back_row, back);
                    }
                    event_line_map_replace.insert(final_line_num, front); // insert new line number into new event line map
                    reserve_stack_rows(&mut line_insertion_map, final_line_num, to_insert)
                },
                None => {
                    placed.push((final_line_num, event.clone()));
                    0
                }
            };

            if ex > 0 {
                extras_at_source_line.push((line_num, ex));
            }
            extra_lines += ex;
        }
        else if matches!(event, ExternalEvent::ClosureCall { .. }) {
            // Blank rows inserted for stacked arrows on this same
            // source line go *below* it; the call's dot belongs on the
            // line itself, not on the first inserted row.
            let same_line: usize = extras_at_source_line.iter()
                .filter(|(s, _)| *s == line_num)
                .map(|(_, ex)| *ex)
                .sum();
            placed.push((final_line_num - same_line, event.clone()));
        }
        else {
            // Like a closure call, an event that draws no arrow and uses
            // a reference whose borrow ends on this line (the write in
            // `*x += 1;`) stays on the line's own row, with the end,
            // above rows inserted for the line's stacked arrows (#587).
            // It used to land on the first inserted row, below the end.
            let same_line: usize = match same_line_row {
                Some((src, _)) if src == line_num => 0,
                _ if branch_line != 0 => 0,
                _ if !visualization_data.event_line_map.get(&line_num)
                    .is_some_and(|g| uses_ref_ended_on_line(&event, g) || field_end_with_struct_move(&event, g)) => 0,
                _ => extras_at_source_line.iter()
                    .filter(|(s, _)| *s == line_num)
                    .map(|(_, ex)| *ex)
                    .sum(),
            };
            placed.push((final_line_num - same_line, event.clone()));
        }

        i += 1;
    }
    // A scope inside a condition block can be on the parent timeline.
    // The traversal has already laid out the whole conditional, including
    // rows below later arms. Only padding at or above the MIR scope end
    // belongs to its source line (including that line's arrow tracks).
    #[expect(clippy::disallowed_methods, reason = "collected by ascending visual row")]
    let padding: BTreeMap<_, _> = line_insertion_map.iter().filter(|(_, n)| **n > 0).map(|(&at, &extra)| (at, extra)).collect();
    for (row, event) in &mut placed {
        if visualization_data.row_layout.scope_end_ids.contains(&event.get_id()) {
            let mut last = visualization_data.preprocess_external_events[sequence[&event.get_id()]].0;
            for (&at, &extra) in &padding {
                if at > last { break; }
                last += extra;
            }
            *row = (*row).min(last);
        }
    }
    visualization_data.row_layout.align(&mut placed, &event_line_map_replace);
    visualization_data.row_layout.align_field_handoffs(&mut placed);
    crate::event_order::replay(&mut placed, &sequence, &visualization_data.row_layout);
    visualization_data.row_layout.align_store_events(&mut placed, &stacked_stores);
    for (row, event) in placed {
        visualization_data.append_processed_external_event(event, row);
    }

    for timeline in visualization_data.timelines.values_mut() {
        visualization_data.row_layout.project(&mut timeline.history);
    }

    info!("insert line map {:#?}", line_insertion_map);
    visualization_data.external_events.sort_by(|(l, _), (l1, _)| l.cmp(l1));
    info!("processed events {:#?}", visualization_data.external_events);
    visualization_data.event_line_map = event_line_map_replace;

    // Convert each fn_start_line from a source line number to the
    // corresponding visual row by adding the cumulative extras
    // inserted strictly before that source line. Events with the
    // same source line as a fn signature don't shift the signature
    // (the extras are placed *after* the event's row, not before).
    // A fn after a conditional whose arms inserted rows starts that much
    // lower too: its headers sat on the rows above it, over its code
    // (#1187's one-line arms add rows of their own).
    extras_at_source_line.extend(branch_extras);
    extras_at_source_line.sort_by_key(|(s, _)| *s);
    #[expect(clippy::disallowed_methods, clippy::iter_over_hash_type, reason = "updates each value on its own")]
    for src_line in visualization_data.fn_start_lines.values_mut() {
        let extras_before: usize = extras_at_source_line
            .iter()
            .take_while(|(s, _)| *s < *src_line)
            .map(|(_, n)| *n)
            .sum();
        *src_line += extras_before;
    }
    line_insertion_map
}

/// Sort the events of each line (and of each branch's lines) into the order
/// they are drawn in.
fn sort_line_map_events(visualization_data: &mut VisualizationData) {
    //------------------------sort HashMap<usize, Vec<ExternalEvent>>----------------------
    // We need to sort the event line map (the data structure that holds the events that produce arrows between timelines) by hash 
    // because when rendering the arrow we need some way to determine the direction of the arrow
    //
    // We have to sort after appending events because the order by which events are added to the processed external events matter
    // For example: say at line x: [StaticDie(a, b), StaticDie(b, c)]
    // but because of sorting the order gets switched such that at line x: [StaticDie(b, c), StaticDie(a, b)]
    // then (due to how events are appended above) b will return it's resource to c before reacquiring it from b which messes up its state
    for (_, event_vec) in &mut visualization_data.event_line_map {
        event_vec.sort_by(by_rap_hashes);
    }
    // A move into a call goes first: it sits on the line's own row, and
    // the line's other arrows (a borrow's return) stack below it (#200).
    for (_, event_vec) in &mut visualization_data.event_line_map {
        event_vec.sort_by_key(|e| !moves_into_fn(e));
        ends_after_own_borrows(event_vec);
        // When a previous loan ends before a capture on this dot, the
        // capture and its closure binding still share an endpoint. Keep
        // the incoming captures on the shallower tracks at that endpoint.
        for captures in visualization_data.row_layout.closure_captures.values() {
            if captures.len() > 1 && event_vec.iter().any(|e| ended_ref(e).is_some() &&
                event_vec.iter().any(|b| captures.contains(&b.get_id()) &&
                    visualization_data.row_layout.precedes(e.get_id(), b.get_id()) &&
                    ResourceAccessPoint_extract(e).1 == ResourceAccessPoint_extract(b).0)) {
                event_vec.sort_by_key(|e| !captures.contains(&e.get_id()));
            }
        }
    }
    // sort all the line maps in the branch events
    for (_, e) in visualization_data.preprocess_external_events.iter_mut() {
        match e {
            ExternalEvent::Branch { branches, .. } => {
                for b in branches.iter_mut() {
                    sort_branch_external_events(b);
                }
            }
            _ => {}
        }
    }
}

pub fn render_svg(
    annotated_src_str: &str,
    source_rs_str: &str,
    visualization_data: &mut VisualizationData,
    hide_lines: &HashSet<usize>,
    fact_errors: &[crate::facts::BodyError],
) -> (String, String, i32){
    info!("preprocessed events : {:#?}", visualization_data.preprocess_external_events);
    info!("ev_line_map: {:#?}", visualization_data.event_line_map);

    // First, drop any source lines that the plugin marked with the
    // `// rustviz: hide` form (the whole fn body, plus its leading
    // blank line) and shift every line-keyed structure down to
    // close the gap. Done before the fn-blank-line padding pass
    // below so that pass operates on the post-hide layout — `prev`
    // checks for fn neighbours, etc., reflect what the user will
    // actually see.
    let visible_lines: Vec<_> = (1..=source_rs_str.lines().count())
        .filter(|line| !hide_lines.contains(line))
        .collect();
    let one_row_per_arm = one_row_layout(visualization_data);
    let (post_hide_a, post_hide_s) = hide_source_lines(annotated_src_str, source_rs_str, visualization_data, hide_lines);
    let annotated_src_str: &str = post_hide_a.as_str();
    let source_rs_str: &str = post_hide_s.as_str();

    let (new_a_str, new_s_str, synthetic_blank_rows) = insert_blank_rows(annotated_src_str, source_rs_str, visualization_data);
    let annotated_src_str: &str = new_a_str.as_str();
    let source_rs_str: &str = new_s_str.as_str();

    let line_insertion_map = place_external_events(source_rs_str, visualization_data, &one_row_per_arm);

    sort_line_map_events(visualization_data);
    info!("processed line map {:#?}", visualization_data.event_line_map);

    let svg_code_template = CODE_PANEL_TEMPLATE;
    let svg_timeline_template = TIMELINE_PANEL_TEMPLATE;
    visualization_data.compute_states();
    note_member_borrows(visualization_data);
    visualization_data.field_lenders = timeline_panel::field_lender_groups(visualization_data);

    // println!("timelines {:#?}", visualization_data.timelines);
    
    let a_lines = annotated_src_str.lines();
    let s_lines = source_rs_str.lines();

    let mut handlebars = Handlebars::new();
    // We want to preserve the inputs `as is`, and want to make no changes based on html escape.
    handlebars.register_escape_fn(handlebars::no_escape);
    let code_svg_template = svg_code_template;
    let tl_svg_template = svg_timeline_template;
    // register the template. The template string will be verified and compiled.
    assert!(handlebars
        .register_template_string("code_svg_template", code_svg_template)
        .is_ok());
    assert!(handlebars
        .register_template_string("timeline_svg_template", tl_svg_template)
        .is_ok());

    // data for code panel
    let mut max_x_space: i64 = 0;
    let (output, line_of_code, row_lines) =
            code_panel::render_code_panel(a_lines, s_lines, &mut max_x_space, &visualization_data.event_line_map, &line_insertion_map, &synthetic_blank_rows);
    let code_panel_string = output;
    let num_lines = line_of_code;

    // data for tl panel
    visualization_data.row_lines = row_lines.iter()
        .map(|line| line.and_then(|line| visible_lines.get(line - 1).copied()))
        .collect();
    visualization_data.panel_lines = row_lines;
    let (timeline_panel_string, max_width, min_height) = timeline_panel::render_timeline_panel(visualization_data);
    // Each element's `data-rv-id`, and its rows as code-panel lines.
    let timeline_panel_string = rv_attrs::finalize(&timeline_panel_string, &visualization_data.panel_lines);
    let mut tl_rv = rv_attrs::invalid_states_attr(visualization_data, &visualization_data.panel_lines);
    let unreachable = visualization_data.state_table.unreachable_rows()
        .filter_map(|((line, col), row)| {
            let line = visible_lines.binary_search(&line).ok()? + 1;
            let row = visible_lines.binary_search(&row).ok()? + 1;
            Some(format!("{line}:{col}:{row}"))
        }).collect::<Vec<_>>().join(" ");
    if !unreachable.is_empty() {
        tl_rv.push_str(&format!(" data-rv-unreachable-rows=\"{unreachable}\""));
    }
    
    // Code-panel width: scale with the longest source line so long
    // function signatures (e.g. `fn compare_strings(_a: &String,
    // _b: &String) -> bool {`) aren't clipped at the SVG's right
    // edge. ~9 px per char at the rendered code font is a reasonable
    // approximation; +40 px padding accounts for the line-number
    // gutter and a little right-side margin. Cap to a 400 px floor so
    // tiny snippets keep the historical visual proportions.
    let mut code_panel_width = std::cmp::max(400, (max_x_space as i32) * 9 + 40);
    // Keep the notes below the source and timeline, without moving any
    // source row or requiring the reader to hover over a surviving dot.
    let mut height = ((num_lines + 1) * LINE_SPACE as i32 + BOTTOM_MARGIN
        - (OLD_FIRST_ROW_Y - FIRST_ROW_Y) as i32).max(min_height);
    let mut fact_failure_note = String::new();
    if !fact_errors.is_empty() {
        fact_failure_note.push_str("\n    <g class=\"rv-fact-failure\" fill=\"var(--rv-code)\" font-family=\"sans-serif\" font-size=\"14\">");
        // Student-facing: say "functions", and never print compiler paths such as `f::{closure#0}`.
        let funcs: Vec<String> = fact_errors.iter().map(|error| fact_failure_label(&error.func)).collect();
        let lines = std::iter::once("RustViz hit an internal error while analysing these functions:".to_owned())
            .chain(funcs)
            .chain(std::iter::once("This figure may be incomplete. Please report it.".to_owned()));
        for line in lines {
            let line = line.as_str();
            code_panel_width = code_panel_width.max(line.chars().count() as i32 * 10 + 40);
            height += 20;
            let escaped = handlebars::html_escape(line);
            write!(fact_failure_note, "\n        <text x=\"30\" y=\"{height}\">{escaped}</text>").unwrap();
        }
        fact_failure_note.push_str("\n    </g>");
        height += BOTTOM_MARGIN;
    }
    let mut svg_data = SvgData {
        visualization_name: "vis".to_owned(),
        // Both panels share one stylesheet, with a colour rule for
        // every hash either of them uses.
        css: theme_css()
            + CSS_TEMPLATE
            + &hash_css(max_hash_in(&code_panel_string).max(max_hash_in(&timeline_panel_string))),
        code: code_panel_string,
        fact_failure_note,
        diagram: timeline_panel_string,
        tl_id: "tl_".to_owned() + "vis",
        tl_width: code_panel_width,
        height,
        tl_rv,
    };

    let final_code_svg_content = handlebars.render("code_svg_template", &svg_data).unwrap();
    svg_data.tl_width = std::cmp::max(max_width, 200);
    let final_timeline_svg_content = handlebars
        .render("timeline_svg_template", &svg_data)
        .unwrap();

    // Prose in tooltips may quote `&&` / `<` (#1049): make every
    // attribute value valid XML before the SVG leaves the plugin.
    (
        escape_tooltip_attrs(&final_code_svg_content),
        escape_tooltip_attrs(&final_timeline_svg_content),
        svg_data.height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg_generator::data::{BranchType, Owner, StaticRef};

    fn arm(events: Vec<(usize, ExternalEvent)>, line_map: BTreeMap<usize, Vec<ExternalEvent>>) -> ExtBranchData {
        ExtBranchData {
            source: None, source_span: None, imaginary: None, e_data: events, line_map,
            decl_vars: HashSet::new(), diverges: false, exits: vec![], break_carries: vec![],
        }
    }

    fn owner(name: &str, hash: u64) -> ResourceTy {
        ResourceTy::Value(ResourceAccessPoint::Owner(Owner {
            name: name.into(), hash, is_copy: true, ..Default::default()
        }))
    }

    fn copy(id: usize) -> ExternalEvent {
        ExternalEvent::Copy {
            from: owner("from", 1), to: owner("to", 2), id,
            is_partial: false, into_closure: false, closure_value: false,
            into_ctor: None, pointee: None, break_alt: None, of_const: None,
        }
    }

    fn holder() -> ResourceAccessPoint {
        ResourceAccessPoint::StaticRef(StaticRef {
            binding: Default::default(), name: "r".into(), hash: 3, is_mut: false, pointee_value: true, member_of: None,
        })
    }

    fn place_arm(arm: &mut ExtBranchData, insertions: &mut HashMap<usize, usize>, extra: usize) -> usize {
        mutate_branch_lines(arm, insertions, extra, (1, 1), &mut vec![], &mut HashMap::new(),
            false, None, &BTreeSet::new(), &mut HashSet::new(), &Default::default())
    }

    #[test]
    fn shared_reservation_advances_events_only_by_new_rows() {
        let copies: Vec<_> = (0..4).map(copy).collect();
        let mut events: Vec<_> = copies.iter().cloned().map(|e| (6, e)).collect();
        events.push((7, copy(4)));
        let mut arm = arm(events, BTreeMap::from([(6, copies)]));
        let mut insertions = HashMap::from([(8, 2)]);
        assert_eq!(place_arm(&mut arm, &mut insertions, 2), 1);
        assert_eq!(insertions[&8], 3);
        assert_eq!(arm.e_data.last().unwrap().0, 10);
    }

    #[test]
    fn nested_loan_end_is_reserved_only_by_the_arm_that_draws_it() {
        let end = ExternalEvent::StaticDie {
            from: ResourceTy::Value(holder()), to: owner("to", 2), id: 2, slot: 2,
            static_lender: None, still_borrowed_by: vec![], of_ref_var: false, exhaustion: vec![],
        };
        let inner = arm(vec![(6, end.clone())], BTreeMap::from([(6, vec![end.clone()])]));
        let branch = ExternalEvent::Branch {
            body: rustc_hir::def_id::CRATE_DEF_ID.to_def_id(), join_id: None,
            live_vars: HashSet::new(), skipped_holds: BTreeMap::new(), on_exhaustion: BTreeSet::new(),
            branches: vec![inner], branch_type: BranchType::If(vec!["If".into()], vec![(6, 8)]),
            split_point: 6, merge_point: 8, maybe_init: HashSet::new(), loop_assigned: HashSet::new(),
            maybe_held: HashSet::new(), id: 3,
        };
        let mut outer = arm(vec![(6, copy(1)), (6, branch), (9, copy(4))],
            BTreeMap::from([(6, vec![copy(1), end])]));
        let mut insertions = HashMap::new();
        assert_eq!(place_arm(&mut outer, &mut insertions, 0), 0);
        assert_eq!(outer.e_data.last().unwrap().0, 9);
    }

    #[test]
    fn stacked_release_stays_above_the_nested_fork() {
        // The incoming arm evaluates an earlier operation, then releases
        // a loan before the following conditional can choose either arm.
        let end = ExternalEvent::StaticDie {
            from: ResourceTy::Value(holder()), to: owner("to", 2), id: 2, slot: 2,
            static_lender: None, still_borrowed_by: vec![], of_ref_var: false, exhaustion: vec![],
        };
        let branch = ExternalEvent::Branch {
            body: rustc_hir::def_id::CRATE_DEF_ID.to_def_id(), join_id: None,
            live_vars: HashSet::new(), skipped_holds: BTreeMap::new(), on_exhaustion: BTreeSet::new(),
            branches: vec![arm(vec![], BTreeMap::new()), arm(vec![(6, copy(4))], BTreeMap::new())],
            branch_type: BranchType::If(vec!["If".into(), "Else".into()], vec![(6, 6), (6, 6)]),
            split_point: 6, merge_point: 6, maybe_init: HashSet::new(), loop_assigned: HashSet::new(),
            maybe_held: HashSet::new(), id: 3,
        };
        let mut outer = arm(vec![(6, copy(1)), (6, end.clone()), (6, branch)],
            BTreeMap::from([(6, vec![copy(1), end])]));
        let mut layout = crate::event_order::RowLayout::default();
        layout.end_before_fork.insert(2, 3);
        layout.assignment_order.extend([(1, (1, 0)), (2, (1, 1))]);
        let mut raised = HashSet::new();
        mutate_branch_lines(&mut outer, &mut HashMap::new(), 0, (1, 1), &mut vec![], &mut HashMap::new(),
            false, None, &BTreeSet::from([3]), &mut raised, &layout);
        assert!(raised.contains(&3));
        let release = outer.e_data.iter().find(|(_, event)| event.get_id() == 2).unwrap().0;
        let fork = outer.e_data.iter().find(|(_, event)| event.get_id() == 3).unwrap().0 - 1;
        assert!(release <= fork, "release row {release}, fork row {fork}");
    }

    #[test]
    fn late_holder_only_loan_end_clears_the_join() {
        let holder = holder();
        let end = ExternalEvent::RefDie {
            from: ResourceTy::Value(holder.clone()), to: ResourceTy::Anonymous,
            id: 1, slot: 1, num_curr_borrowers: 0,
        };
        let arms = [arm(vec![(8, end)], BTreeMap::new())];
        assert_eq!(rows_below_late_arm_events(&arms, &HashSet::from([holder]), 6), 3);
        assert_eq!(rows_below_late_arm_events(&arms, &HashSet::new(), 6), 0);
    }
}

/// A function name for the internal-error note: `outer::{closure#0}` becomes
/// "a closure in `outer`", and other paths keep their last segments.
fn fact_failure_label(func: &str) -> String {
    match func.find("::{closure") {
        Some(i) => format!("a closure in `{}`", &func[..i]),
        None => format!("`{func}`"),
    }
}

#[cfg(test)]
mod fact_failure_label_tests {
    use super::fact_failure_label;
    #[test]
    fn closures_and_functions_read_like_source() {
        assert_eq!(fact_failure_label("question_mark"), "`question_mark`");
        assert_eq!(fact_failure_label("closure_never_returns::{closure#0}"), "a closure in `closure_never_returns`");
    }
}
