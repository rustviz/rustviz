//! Coalesce receipts and permissions only after all the statements for the
//! dot have arrived. Keep the MIR transfer, including its path. A claim
//! about a discarded paraphrase never certifies the retained wording.
use super::*;
use crate::facts::draw_model::transfers::{Built, Part};
use rustc_middle::mir::Local;

type Line = (String, LineMeta);

fn plain(m: &LineMeta) -> bool {
    m.qualifiers.is_empty() && !m.depending_on_path && m.clauses.is_empty()
}

fn contract_tokens(m: &LineMeta) -> impl Iterator<Item = String> + '_ {
    m.tokens.iter().chain(m.clauses.iter().flat_map(|c| &c.tokens.0)).filter(|t| !t.starts_with('@')).cloned()
}

fn absorb(lines: &mut [Line], dst: usize, src: usize) {
    let transfer = contract_tokens(&lines[src].1).collect::<Vec<_>>();
    absorb_tokens(&mut lines[dst].1.tokens, &transfer);
    lines[src].0.clear();
}

/// Only the simple named variant case. Match every operand and receipt by
/// MIR identity and exact destination before omitting the long inventory.
fn variant(body: &SingleBody, at: Location, l: Local, name: &str, lines: &mut Vec<Line>) -> Option<()> {
    let c = body.model.constructions.iter().find(|c| c.local == l && c.at == at)?;
    let Built::Named(ctor) = &c.built else { return None };
    if c.inside || !c.place.projection.is_empty() || c.parts.is_empty() || !lines.iter().all(|(_, m)| plain(m)) {
        return None;
    }
    let header = construction_title(name, false, c);
    let head = lines.iter().position(|(t, _)| t == &header)?;
    let mut keep = BTreeSet::new();
    let mut calls = BTreeSet::new();
    let mut numbers = Vec::new();
    for (n, part) in c.parts.iter().enumerate() {
        let (i, t) = lines.iter().enumerate().find_map(|(i, (_, m))| {
            let t = body.model.transfers.get(m.transport?)?;
            (t.local == l && t.at == at && !t.staged && !t.source_side && t.proof.operand == Some(n)
                && matches!(&t.proof.destination_component[..], [crate::facts::value_flow::ReturnPart::Variant(v, field, len)]
                    if v == ctor && *field == n && *len == c.parts.len())).then_some((i, t))
        })?;
        match part {
            Part::Constant(k) if t.how == "copy" && t.source == *k && k.bytes().all(|b| b.is_ascii_digit()) => {
                numbers.push(k.as_str())
            }
            Part::Returned { .. } if t.how == "move" => {
                calls.insert((t.producer?, &t.destination, &t.source));
            }
            _ => return None,
        }
        keep.insert(i);
    }
    let mut receipts = Vec::new();
    for (i, (_, m)) in lines.iter().enumerate() {
        if i == head || keep.contains(&i) {
            continue;
        }
        let r = body.model.transfers.get(m.transport?)?;
        if r.how != "receipt" || !r.staged || !calls.contains(&(r.producer?, &r.destination, &r.source)) {
            return None;
        }
        receipts.push(i);
    }
    let compact = if numbers.len() == c.parts.len() && numbers.len() > 1 && numbers.len() <= 8 {
        let value = format!("{ctor}({})", numbers.join(", "));
        Some(format!("{} receives {} by copying its fields", styled_name_html(name), styled_name_html(&value)))
    } else if matches!(&c.parts[..], [Part::Constant(_), Part::Returned { .. }]) {
        // Keep operand order. Both positions and both modes were checked
        // above, including the producer of the moved operand.
        let (_, _, src) = calls.first()?;
        let call = src.strip_prefix("the value returned by ")?;
        if call.is_empty() || call.chars().any(char::is_whitespace) {
            return None;
        }
        Some(format!(
            "Rust builds {}'s {} by copying {} and moving the result of {}",
            styled_name_html(name),
            styled_name_html(ctor),
            styled_name_html(numbers.first()?),
            styled_name_html(call)
        ))
    } else {
        None
    };
    if let Some(line) = compact {
        let mut meta = LineMeta::default();
        for (_, old) in lines.iter() {
            absorb_tokens(&mut meta.tokens, &contract_tokens(old).collect::<Vec<_>>());
        }
        *lines = vec![(line, meta)];
    } else {
        for i in keep {
            absorb(lines, i, head);
            let Some(t) = lines[i].1.transport.and_then(|j| body.model.transfers.get(j)) else { continue };
            // The header and every receipt now name this very MIR
            // operand. Only the one-field case needs no field index.
            if let [Part::Returned { .. }] = c.parts.as_slice() {
                let src = t.source_phrase.to_html();
                let dst = t.destination_phrase.to_html();
                // Keep the receiver qualification of the transfer,
                // which may be more precise than the inventory.
                if let Some(call) = src.strip_prefix("the value returned by ") {
                    if t.source
                        .strip_prefix("the value returned by ")
                        .is_some_and(|n| !n.is_empty() && !n.chars().any(char::is_whitespace))
                        && t.destination == format!("the {ctor} payload of {name}")
                        && lines[i].0 == format!("Move from {src} to {dst}")
                    {
                        lines[i].0 = format!(
                            "The result of {call} moves into {}'s {} payload",
                            styled_name_html(name),
                            styled_name_html(ctor)
                        );
                    }
                }
            }
            for &j in &receipts {
                if lines[j].1.transport.is_some_and(|k| body.model.transfers[k].destination == t.destination) {
                    absorb(lines, i, j);
                }
            }
        }
    }
    Some(())
}

fn movement(body: &SingleBody, at: Location, l: Local, name: &str, lines: &mut [Line]) {
    let n = styled_name_html(name);
    for i in 0..lines.len() {
        let Some(t) = lines[i].1.transport.and_then(|j| body.model.transfers.get(j)) else { continue };
        if t.local != l || t.at != at || t.staged || t.alternative || t.reference || t.occurrence.is_some() {
            continue;
        }
        let from = t.source_phrase.to_html();
        let to = t.destination_phrase.to_html();
        let duplicate = match t.how {
            "receipt" if !t.source_side && to == n && plain(&lines[i].1) => format!("{n} is bound to a value"),
            "move" if lines[i].0 == format!("Move from {from} to {to}") => {
                if t.source_side && from == n {
                    format!("{n}'s value is moved to {to}")
                } else if t.source_side
                    && t.proof.source.as_ref().is_some_and(|p| p.local == l && !p.projection.is_empty())
                {
                    format!("Part of {n}'s value ({from}) is moved to {to}")
                } else if !t.source_side && to == n && plain(&lines[i].1) {
                    format!("{n} is bound to a value")
                } else {
                    continue;
                }
            }
            _ => continue,
        };
        if let Some(j) = lines.iter().position(|(text, m)| plain(m) && *text == duplicate) {
            if t.source_side && from != n {
                // Spell out that only part moved. Keep its path prefix
                // even when the unqualified move used to be listed first.
                use crate::facts::EndProjection::{Downcast, Field};
                if t.proof.source.as_ref().is_some_and(|p| matches!(p.projection.as_slice(), [Downcast(_), Field(0)])) {
                    if let Some(variant) = t
                        .source
                        .strip_prefix("the ")
                        .and_then(|s| s.strip_suffix(&format!(" payload of {name}")))
                        .filter(|v| !v.is_empty() && !v.chars().any(char::is_whitespace))
                    {
                        lines[j].0 = format!("Part of {n} (the {} payload) moves to {to}", styled_name_html(variant));
                    }
                }
                lines[j].1.qualifiers = lines[i].1.qualifiers.clone();
                absorb(lines, j, i);
            } else {
                absorb(lines, i, j);
            }
        }
    }
}

// The leg of a value transported onto a join dot can already be
// empty. Recover the *call's* arm from compiler edges that dominate
// the call and do not dominate the join.
fn joined_arguments(body: &SingleBody, lines: &mut [Line]) {
    let order = &body.model.exec_order;
    for (_, meta) in lines {
        let Some(t) = meta.transport.and_then(|i| body.model.transfers.get(i)) else { continue };
        if !meta.qualifiers.is_empty() || meta.depending_on_path || t.how != "argument" { continue; }
        let arms: Vec<_> = body.committed.iter().filter_map(|(branch, arm, entry)| {
            if body.macro_branches.contains(branch) || !order.block_dominates(*entry, t.at.block) { return None; }
            let join = *body.model.branch_joins.get(branch)?;
            if order.block_dominates(*entry, join.block) || !order.strictly_acyclic_reaches(t.at, join) { return None; }
            body.arm_labels.get(branch)?.get(*arm)
        }).collect();
        if let [label] = arms.as_slice() {
            meta.qualifiers.push(PathQualifier::from_arm_label(label, styled_name_html));
        }
    }
}

// A mark may describe two different residual paths. Earlier failure
// can skip the later copy and call even when that call has no enclosing
// success arm (e.g. ? inside a short-circuit test).
fn separate_try_operands(body: &SingleBody, name: &str, locals: &BTreeSet<Local>, at: &BTreeSet<Location>, lines: &mut [Line]) {
    use crate::svg_generator::svg_frontend::statement::PhraseKind;
    let sites: BTreeSet<_> = lines.iter().flat_map(|(_, m)| &m.qualifiers).filter_map(|q| match q {
        PathQualifier::Phrase { kind: PhraseKind::EarlyReturn { site, .. }, .. } => Some(site),
        _ => None,
    }).collect();
    if sites.len() < 2 { return; }
    let Some((i, t)) = lines.iter().enumerate().find_map(|(i, (_, m))| {
        let t = body.model.transfers.get(m.transport?)?;
        (t.how == "argument" && body.try_calls.contains(&t.at) && !t.proof.definitions.is_empty()
            && at.iter().all(|p| t.proof.definitions.contains(p))).then_some((i, t))
    }) else { return };
    if at.len() != 1 || locals.len() != 1 || !t.proof.selected.as_ref()
        .is_some_and(|id| id.projection.is_empty() && locals.contains(&id.local)) { return; }
    if lines[i].1.qualifiers.is_empty() {
        // The first operand needs no such guard. Its copy can precede
        // both residuals on this mark.
        if !body.try_calls.iter().any(|&other| body.model.exec_order.strictly_acyclic_reaches(other, t.at)) {
            return;
        }
        let guard = format!("If execution reaches the `?` on {}", styled_name_html(name));
        lines[i].1.qualifiers.push(PathQualifier::phrase(guard, format!("If execution reaches the `?` on {name}"), false));
    }
    let guard = lines[i].1.qualifiers.clone();
    let copy = crate::svg_generator::hover_messages::event_dot_copy_to(&name.to_owned());
    for (text, meta) in lines {
        if plain(meta) && text == &copy { meta.qualifiers = guard.clone(); }
    }
}

// A replacement's incoming transport and an outgoing move may have
// been summarized together at the first operand. Keep the destination
// statement at the consuming move, after the actual installation.
fn replace_then_move(body: &SingleBody, name: &str, at: &BTreeSet<Location>, l: Local, lines: &mut [Line]) {
    let slot = PlaceId::local(l);
    let Some(t) = lines.iter().find_map(|(_, m)| {
        let t = body.model.transfers.get(m.transport?)?;
        (plain(m) && t.how == "move" && t.proof.store.as_ref() == Some(&slot)
            && t.proof.final_at == Some(t.at) && at.contains(&t.at)).then_some(t)
    }) else { return };
    let order = &body.model.exec_order;
    if !body.model.arrow_records.iter().any(|r| r.transfer == "move" && r.source_place.as_ref() == Some(&slot)
        && r.at.is_some_and(|p| at.contains(&p) && order.strictly_acyclic_reaches(t.at, p))) { return; }
    let n = styled_name_html(name);
    let summary = format!("{n}'s resource is moved");
    let Some(i) = lines.iter().position(|(s,m)| plain(m) && *s == summary) else { return };
    let Some(j) = lines.iter().rposition(|(s,m)| plain(m) && s.starts_with(&format!("{summary} to "))) else { return };
    if i < j { absorb(lines, j, i); }
}

pub(super) fn fold(
    body: &SingleBody,
    name: &str,
    at: &BTreeSet<Location>,
    locals: &BTreeSet<Local>,
    join: bool,
    lines: &mut Vec<Line>,
) {
    if join { joined_arguments(body, lines); }
    separate_try_operands(body, name, locals, at, lines);
    if locals.len() == 1 && at.len() > 1 {
        replace_then_move(body, name, at, *locals.first().unwrap(), lines);
    }
    if at.len() == 1
        && locals.len() == 1
        && !locals.is_disjoint(&body.variants)
        && lines.iter().any(|(_, m)| m.transport.is_some())
    {
        let l = *locals.first().unwrap();
        let at = *at.first().unwrap();
        if variant(body, at, l, name, lines).is_none() {
            movement(body, at, l, name, lines);
        }
    }
    if locals.len() == 1 && at.len() == 1 {
        let l = *locals.first().unwrap();
        if body.iterator_items.contains_key(&l) {
            item(body, *at.first().unwrap(), l, name, lines);
        }
    }
    receivers(name, lines);
    lines.retain(|(t, _)| !t.is_empty());
    chronological_order(name, locals, lines);
    lines.retain(|(t, _)| !t.is_empty());
}

/// Normalize presentation order of unqualified statements on a single dot into
/// true MIR chronological order without dropping any teaching clause or claim:
/// 1. Absorb redundant bare `x's resource/value is moved` into exact `moved to <dest>`.
/// 2. Place RefMut guard writes/drops before the borrow-end of `borrow_mut`.
/// 3. For a single call C on this dot, place borrow/pass to C before C's borrow end.
/// 4. On single-local dots without reassignment, place incoming arrival/transfer before outgoing copy/move.
/// 5. On single-local dots, place unqualified scope-exit (+ its drop note) after non-scope-exit uses/borrows/ends.
fn chronological_order(name: &str, locals: &BTreeSet<Local>, lines: &mut Vec<Line>) {
    if lines.len() <= 1 {
        return;
    }
    let n = styled_name_html(name);
    let unqual = |m: &LineMeta, text: &str| {
        m.qualifiers.is_empty()
            && !m.depending_on_path
            && m.exit_route.is_none()
            && m.bare_exit.is_none()
            && !m.fail_path_note
            && !text.starts_with("On ")
            && !text.starts_with("If ")
    };

    // (1) Absorb bare "{n}'s resource is moved" / "{n}'s value is moved" into a later
    // specific "{n}'s resource is moved to ..." on the same dot (e.g. Book B09, P72, P86).
    let has_reassign = lines.iter().any(|(t, m)| {
        matches!(m.acquire_kind, Some(AcquireKind::Reassign { .. }))
            || t.starts_with(&format!("{n} is assigned a new "))
            || t.contains("The right-hand side moved this place's old value")
    });
    {
        for noun in ["resource", "value"] {
            let bare = format!("{n}'s {noun} is moved");
            let prefix = format!("{n}'s {noun} is moved to ");
            if let (Some(i), Some(j)) = (
                lines.iter().position(|(t, m)| plain(m) && (*t == bare || *t == format!("{bare}."))),
                lines.iter().rposition(|(t, m)| plain(m) && t.starts_with(&prefix)),
            ) {
                if i < j && !lines[i + 1..j].iter().any(|(_, m)| m.acquire_kind.is_some()) {
                    absorb(lines, j, i);
                }
            }
        }
        lines.retain(|(t, _)| !t.is_empty());
    }

    // (1b) Collapse verbose per-site borrow-end triplets (`The borrow written at L109:C9 ...`)
    // when another loan of the same place remains live (P03 #431): keep the exact
    // site subject, merge `ends, but another loan...` + `ends when C returns` +
    // `is used by H for the last time here` into one concise sentence.
    {
        let mut i = 0;
        while i < lines.len() {
            let prefix = if plain(&lines[i].1) {
                lines[i].0
                    .strip_prefix("The borrow written at ")
                    .and_then(|r| r.split_once(" ends, but another loan of "))
                    .map(|(site, rest)| (format!("The borrow written at {site} "), rest.trim_end_matches('.').to_owned()))
            } else {
                None
            };
            if let Some((site_prefix, another_rest)) = prefix {
                let mut when_idx = None;
                let mut last_idx = None;
                let mut call_tail = None;
                let mut holder_who = None;
                for j in (i + 1)..lines.len() {
                    if !plain(&lines[j].1) { continue; }
                    let Some(after) = lines[j].0.strip_prefix(&site_prefix) else { continue };
                    if when_idx.is_none() {
                        if let Some(tail) = after.strip_prefix("ends when ") {
                            when_idx = Some(j);
                            call_tail = Some(tail.trim_end_matches('.').to_owned());
                            continue;
                        }
                    }
                    if last_idx.is_none() {
                        if let Some(who) = after.strip_prefix("is used by ").and_then(|s| s.strip_suffix(" for the last time here.").or_else(|| s.strip_suffix(" for the last time here"))) {
                            last_idx = Some(j);
                            holder_who = Some(who.to_owned());
                        }
                    }
                }
                if let (Some(wi), Some(tail)) = (when_idx, call_tail) {
                    let who_note = holder_who.map(|w| format!(" ({w}'s last use)")).unwrap_or_default();
                    lines[i].0 = format!("{site_prefix}ends when {tail}{who_note}; another loan of {another_rest}.");
                    absorb(lines, i, wi);
                    if let Some(li) = last_idx {
                        absorb(lines, i, li);
                    }
                }
            }
            i += 1;
        }
        lines.retain(|(t, _)| !t.is_empty());
    }

    // (2) RefMut guard write / drop must appear AFTER `borrow_mut`'s lend and
    // BEFORE `borrow_mut`'s borrow-end lines (never ahead of an earlier call
    // such as `inspect(&x); *x.borrow_mut() = 2;`).
    let guard_write_pos = lines.iter().position(|(t, m)| {
        unqual(m, t) && t.starts_with("This assignment writes through the RefMut guard's mutable reference.")
    });
    if let Some(gw) = guard_write_pos {
        let bm_lend = lines.iter().position(|(t, m)| {
            unqual(m, t) && t.contains("borrowed by ") && t.contains("borrow_mut")
        });
        let search_from = bm_lend.map_or(0, |p| p + 1);
        let first_end = lines[search_from..].iter().position(|(t, m)| {
            unqual(m, t)
                && (matches!(m.kind, StmtKind::NoLongerBorrowed { .. } | StmtKind::BorrowEndsWhenCallReturns { .. })
                    || t.contains("is no longer immutably borrowed")
                    || t.contains("This is the end of the borrow "))
        }).map(|off| search_from + off);
        let target = first_end.or_else(|| bm_lend.map(|p| p + 1));
        if let Some(fe) = target.filter(|&fe| fe != gw && (fe < gw || bm_lend.is_some_and(|bm| gw < bm))) {
            let mut moved = vec![lines.remove(gw)];
            let mut adj_fe = if gw < fe { fe - 1 } else { fe };
            // Also bring the temporary RefMut guard drop with it.
            if let Some(gd) = lines.iter().position(|(t, m)| {
                unqual(m, t) && t.contains("temporary RefMut guard is dropped here")
            }) {
                moved.push(lines.remove(gd));
                if gd < adj_fe { adj_fe -= 1; }
            }
            let pos = adj_fe.min(lines.len());
            for (k, item) in moved.into_iter().enumerate() {
                lines.insert(pos + k, item);
            }
        }
    }

    // (3) For any call C with a single unqualified return-end on this dot, ensure
    // unqualified borrow/pass lines to C precede the end of C's borrow.
    let mut single_calls: Vec<String> = Vec::new();
    for (t, m) in lines.iter() {
        if !unqual(m, t) {
            continue;
        }
        let call = match &m.kind {
            StmtKind::BorrowEndsWhenCallReturns { call, .. } => Some(call.clone()),
            _ => t
                .strip_prefix("This borrow ends when ")
                .and_then(|s| s.strip_suffix(" returns").or_else(|| s.strip_suffix(" returns.")))
                .map(|c| crate::expr_visitor_utils::display_text(c)),
        };
        if let Some(c) = call {
            if !c.is_empty() && !c.contains(' ') && !single_calls.contains(&c) {
                single_calls.push(c);
            }
        }
    }
    for call in single_calls {
        let c_html = styled_name_html(&call);
        let end_indices: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, (t, m))| {
                unqual(m, t)
                    && (matches!(&m.kind, StmtKind::BorrowEndsWhenCallReturns { call: k, .. } if *k == call)
                        || matches!(&m.kind, StmtKind::NoLongerBorrowed { call: Some(k), .. } if *k == call)
                        || t.starts_with(&format!("This borrow ends when {c_html} returns"))
                        || t.starts_with(&format!("This is the end of the borrow {c_html} took"))
                        || t.starts_with(&format!("{c_html} no longer borrows ")))
            })
            .map(|(i, _)| i)
            .collect();
        let return_count = lines
            .iter()
            .filter(|(t, m)| {
                unqual(m, t)
                    && (matches!(&m.kind, StmtKind::BorrowEndsWhenCallReturns { call: k, .. } if *k == call)
                        || t.starts_with(&format!("This borrow ends when {c_html} returns")))
            })
            .count();
        if return_count != 1 || end_indices.is_empty() {
            continue;
        }
        let first_end = end_indices[0];
        let mut to_move = Vec::new();
        for (i, (t, m)) in lines.iter().enumerate() {
            if i <= first_end || !unqual(m, t) {
                continue;
            }
            let is_pass_or_lend = matches!(
                &m.kind,
                StmtKind::LendTo { call: Some(k), .. }
                    | StmtKind::MethodPass { call: k, .. }
                    | StmtKind::FormattingBorrow { call: k, .. }
                    | StmtKind::SharedRefPassedToCall { call: k, .. }
                    if *k == call
            ) || t.contains(&format!("is passed to {c_html}"))
                || t.contains(&format!("borrows {n} for formatting")) && call == "println!"
                || t.contains(&format!("borrowed by {c_html}"));
            if is_pass_or_lend {
                to_move.push(i);
            }
        }
        if !to_move.is_empty() {
            let mut extracted = Vec::new();
            for &idx in to_move.iter().rev() {
                extracted.push(lines.remove(idx));
            }
            extracted.reverse();
            for (k, item) in extracted.into_iter().enumerate() {
                lines.insert(first_end + k, item);
            }
        }
        // (3b) When a single call C on this dot borrows through `{n}` and ends
        // `{n}`'s own held borrow at C's return, `{n}`'s HoldEnd / LastUseIn
        // must not appear BEFORE C's LendTo/pass (e.g. `read(copy)` on a guard).
        if !has_reassign {
            let is_hold_end = |t: &str, m: &LineMeta| {
                unqual(m, t)
                    && (t.starts_with(&format!("{n}'s immutable borrow ends"))
                        || t.starts_with(&format!("{n}'s mutable borrow ends")))
            };
            let is_last_use = |t: &str, m: &LineMeta| {
                unqual(m, t) && matches!(&m.kind, StmtKind::LastUseIn { holder, .. } if holder == name)
            };
            let is_call_lend = |t: &str, m: &LineMeta| {
                unqual(m, t)
                    && (matches!(
                        &m.kind,
                        StmtKind::LendTo { call: Some(k), .. }
                            | StmtKind::MethodPass { call: k, .. }
                            | StmtKind::SharedRefPassedToCall { call: k, .. }
                            if *k == call
                    ) || t.contains(&format!("borrowed by {c_html}")))
            };
            if let Some(first_early_end) = lines.iter().position(|(t, m)| is_hold_end(t, m) || is_last_use(t, m)) {
                let late_lends: Vec<usize> = lines
                    .iter()
                    .enumerate()
                    .filter(|(i, (t, m))| *i > first_early_end && is_call_lend(t, m))
                    .map(|(i, _)| i)
                    .collect();
                if !late_lends.is_empty() {
                    let mut extracted = Vec::new();
                    for &idx in late_lends.iter().rev() {
                        extracted.push(lines.remove(idx));
                    }
                    extracted.reverse();
                    for (k, item) in extracted.into_iter().enumerate() {
                        lines.insert(first_early_end + k, item);
                    }
                    // Also place `{n}'s ... borrow ends` after `{c_html} no longer borrows ...`
                    // so the holder's own borrow ends as/after the call releases its borrow.
                    if let (Some(he), Some(call_rel)) = (
                        lines.iter().position(|(t, m)| is_hold_end(t, m)),
                        lines.iter().position(|(t, m)| {
                            unqual(m, t)
                                && (matches!(&m.kind, StmtKind::NoLongerBorrowed { call: Some(k), .. } if *k == call)
                                    || t.starts_with(&format!("{c_html} no longer borrows ")))
                        }),
                    ) {
                        if he < call_rel {
                            let item = lines.remove(he);
                            lines.insert(call_rel, item);
                        }
                    }
                }
            }
        }
    }

    // (3c) Closure-parameter arrival ("When <call> calls the closure, its parameter {n} ...")
    // describes how `{n}` receives its value on closure entry and belongs right after
    // `{n}`'s initial binding/ownership statement, before any borrow, call, or scope exit.
    if !has_reassign {
        let param_marker = format!(" calls the closure, its parameter {n} ");
        let param_indices: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, (t, m))| unqual(m, t) && t.starts_with("When ") && t.contains(&param_marker))
            .map(|(i, _)| i)
            .collect();
        if !param_indices.is_empty() {
            let insert_at = lines
                .iter()
                .position(|(t, m)| {
                    unqual(m, t)
                        && (m.acquire_kind.is_some()
                            || t.starts_with(&format!("{n} is bound to "))
                            || t.starts_with(&format!("{n} acquires ownership")))
                })
                .map_or(0, |p| p + 1);
            if param_indices.iter().any(|&i| i > insert_at) {
                let mut extracted = Vec::new();
                for &idx in param_indices.iter().rev() {
                    extracted.push(lines.remove(idx));
                }
                extracted.reverse();
                let pos = insert_at.min(lines.len());
                for (k, item) in extracted.into_iter().enumerate() {
                    lines.insert(pos + k, item);
                }
            }
        }
    }

    // (4) Incoming arrival/transfer into {n} before outgoing copy/move from {n}
    // within each matching qualifier group (unqualified or identical qualifier),
    // excluding self-reassignment staging ("to the value being prepared for {n}").
    let acquire_count = lines.iter().filter(|(_, m)| m.acquire_kind.is_some()).count();
    let qual_key = |m: &LineMeta| -> String {
        let mut ks: Vec<String> = m.qualifiers.iter().map(PathQualifier::key).collect();
        ks.sort();
        ks.join("|")
    };
    if !has_reassign && acquire_count <= 1 {
        let is_incoming = |t: &str, m: &LineMeta| {
            !m.depending_on_path
                && !m.fail_path_note
                && !t.contains(&format!("from the value previously taken from {n}"))
                && (t.starts_with(&format!("{n} acquires ownership from the caller"))
                    || t.starts_with(&format!("{n} is a copy of the caller's value"))
                    || t.starts_with(&format!("{n} is bound to a value from the caller"))
                    || (t.starts_with("Copy from ") || t.starts_with("Move from "))
                        && (t.ends_with(&format!(" to {n}")) || t.ends_with(&format!(" to {n}.")))
                        && !t.starts_with(&format!("Copy from {n} "))
                        && !t.starts_with(&format!("Move from {n} ")))
        };
        let is_outgoing = |t: &str, m: &LineMeta| {
            !m.depending_on_path
                && !m.fail_path_note
                && !t.contains(&format!("to the value being prepared for {n}"))
                && (t == format!("{n}'s value is copied")
                    || t == format!("{n}'s value is copied.")
                    || t.starts_with(&format!("Copy from {n} to "))
                    || t.starts_with(&format!("Move from {n} to "))
                    || t.starts_with(&format!("{n}'s resource is moved to "))
                    || t.starts_with(&format!("{n}'s value is moved to "))
                    || t == format!("{n}'s resource is moved")
                    || t == format!("{n}'s resource is moved.")
                    || t == format!("{n}'s value is moved")
                    || t == format!("{n}'s value is moved.")
                    || t.starts_with(&format!("Part of {n}'s resource (")) && t.contains(") is moved")
                    || t.starts_with(&format!("Part of {n}'s value (")) && t.contains(") is moved"))
        };
        let qkeys: Vec<String> = {
            let mut ks = Vec::new();
            for (_, m) in lines.iter() {
                let k = qual_key(m);
                if !ks.contains(&k) {
                    ks.push(k);
                }
            }
            ks
        };
        for qk in qkeys {
            if let Some(first_out) = lines.iter().position(|(t, m)| qual_key(m) == qk && is_outgoing(t, m)) {
                let late_in: Vec<usize> = lines
                    .iter()
                    .enumerate()
                    .filter(|(i, (t, m))| *i > first_out && qual_key(m) == qk && is_incoming(t, m))
                    .map(|(i, _)| i)
                    .collect();
                if !late_in.is_empty() {
                    let mut extracted = Vec::new();
                    for &idx in late_in.iter().rev() {
                        extracted.push(lines.remove(idx));
                    }
                    extracted.reverse();
                    for (k, item) in extracted.into_iter().enumerate() {
                        lines.insert(first_out + k, item);
                    }
                }
            }
        }
        // Also handle an arm-scoped binding whose single incoming transfer is arm-qualified
        // while its outgoing move/use inside that arm is unqualified (e.g. `Expr::Neg(x) => simplify(*x)`).
        if let Some(first_out) = lines.iter().position(|(t, m)| qual_key(m).is_empty() && is_outgoing(t, m)) {
            let incoming_indices: Vec<usize> = lines
                .iter()
                .enumerate()
                .filter(|(_, (t, m))| is_incoming(t, m))
                .map(|(i, _)| i)
                .collect();
            if incoming_indices.len() == 1 && incoming_indices[0] > first_out {
                let idx = incoming_indices[0];
                let mut moved = vec![lines.remove(idx)];
                if idx < lines.len() && lines[idx].0.contains("travels with the moved value into ") {
                    moved.push(lines.remove(idx));
                }
                for (k, item) in moved.into_iter().enumerate() {
                    lines.insert(first_out + k, item);
                }
            }
        }
    }

    // (4b) Within any non-empty qualifier group (including embedded "On the ... path, "
    // qualifiers), place scope exit after same-qualifier or refined early-return
    // borrow-ends and uses (e.g. early-return drop after borrow end on that exit).
    let eff_qual_key = |t: &str, m: &LineMeta| -> String {
        let norm = |s: &str| {
            let mut out = String::with_capacity(s.len());
            let mut rest = s;
            while let Some(i) = rest.find("&lt;") {
                out.push_str(&rest[..i]);
                if let Some(j) = rest[i + 4..].find("&gt;") {
                    rest = &rest[i + 4 + j + 4..];
                } else {
                    rest = "";
                    break;
                }
            }
            out.push_str(rest);
            let clean = crate::expr_visitor_utils::display_text(&out).replace('`', "");
            let clean = clean
                .strip_prefix("path:")
                .or_else(|| clean.strip_prefix("arm:"))
                .or_else(|| clean.strip_prefix("phrase:"))
                .or_else(|| clean.strip_prefix("chain:"))
                .unwrap_or(&clean);
            let clean = clean.strip_prefix("On the ").unwrap_or(clean);
            let clean = clean.strip_suffix(" path").unwrap_or(clean);
            if let Some(site) = clean.strip_prefix("early-return:") {
                let site = site.trim_start_matches("at ").trim();
                format!("early-return ? at {site}")
            } else {
                clean.to_owned()
            }
        };
        let qk = qual_key(m);
        if !qk.is_empty() {
            return norm(&qk);
        }
        if let Some(rest) = t.strip_prefix("On the ") {
            if let Some((q, _)) = rest.split_once(" path, ").or_else(|| rest.split_once(" path: ")) {
                return norm(q);
            }
        }
        if t.starts_with("If the function returns through ")
            || t.starts_with("If the loop ends through ")
            || t.starts_with("If the block ends through ")
        {
            if let Some((q, _)) = t.split_once(", ").or_else(|| t.split_once(": ")) {
                return norm(q).to_lowercase();
            }
        }
        String::new()
    };
    let strip_early_col = |s: &str| -> String {
        if let Some((head, tail)) = s.rsplit_once(":C") {
            if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
                return head.to_owned();
            }
        }
        s.to_owned()
    };
    let non_empty_qkeys: Vec<String> = {
        let mut ks = Vec::new();
        for (t, m) in lines.iter() {
            let k = eff_qual_key(t, m);
            if !k.is_empty() && !ks.contains(&k) {
                ks.push(k);
            }
        }
        ks
    };
    for qk in non_empty_qkeys {
        let is_q_scope = |t: &str, m: &LineMeta| {
            eff_qual_key(t, m) == qk
                && (m.scope_here
                    || t.contains(&format!("{n} goes out of scope"))
                    || m.clauses.iter().any(|c| c.text.contains(&format!("{n} goes out of scope"))))
        };
        if let Some(first_q_scope) = lines.iter().position(|(t, m)| is_q_scope(t, m)) {
            let qk_row = strip_early_col(&qk);
            let qk_suffix = format!(" / {qk_row}");
            let late_same_q: Vec<usize> = lines
                .iter()
                .enumerate()
                .filter(|(i, (t, m))| {
                    if *i <= first_q_scope || is_q_scope(t, m) || m.trailing_note || m.unwind_note {
                        return false;
                    }
                    let q2 = eff_qual_key(t, m);
                    let q2_row = strip_early_col(&q2);
                    let same_or_refined = q2 == qk
                        || (qk.contains("early-return")
                            && (q2_row == qk_row || q2_row.ends_with(&qk_suffix)));
                    same_or_refined
                        && (t.contains("borrow")
                            || t.contains("last use")
                            || t.contains("returned to ")
                            || t.contains("passed to "))
                })
                .map(|(i, _)| i)
                .collect();
            if !late_same_q.is_empty() {
                let mut extracted = Vec::new();
                for &idx in late_same_q.iter().rev() {
                    extracted.push(lines.remove(idx));
                }
                extracted.reverse();
                for (k, item) in extracted.into_iter().enumerate() {
                    lines.insert(first_q_scope + k, item);
                }
            }
        }
    }

    // (4c) Passing an operand to the `?` operator runs unconditionally before
    // the `?`'s early-return path can run; place it ahead of any early-return `?`
    // qualified lines on the same dot (e.g. `gate` / `input` scope exit on early return).
    let q_mark = styled_name_html("?");
    let try_pass_pat = format!("passed to the {q_mark} operator");
    let try_move_pat = format!("moved into the {q_mark} operator");
    if let Some(first_try_early) = lines.iter().position(|(t, m)| {
        m.qualifiers.iter().any(|q| q.key().contains("early-return"))
            || t.contains("On the early-return")
    }) {
        let late_try_pass: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(i, (t, m))| {
                *i > first_try_early
                    && unqual(m, t)
                    && (t.contains(&try_pass_pat)
                        || t.contains(&try_move_pat)
                        || t.contains("passed to the ? operator")
                        || t.contains("moved into the `?` operator"))
            })
            .map(|(i, _)| i)
            .collect();
        if !late_try_pass.is_empty() {
            let mut extracted = Vec::new();
            for &idx in late_try_pass.iter().rev() {
                extracted.push(lines.remove(idx));
            }
            extracted.reverse();
            for (k, item) in extracted.into_iter().enumerate() {
                lines.insert(first_try_early + k, item);
            }
        }
    }

    // (5) Unqualified scope exit ("{n} goes out of scope...") + its attached drop/no-drop
    // explanation belong AFTER all unqualified non-scope-exit, non-trailing lines on this dot,
    // provided no new binding/acquire for a shadowed local follows the scope exit.
    let is_scope_exit = |t: &str, m: &LineMeta| {
        unqual(m, t)
            && !m.trailing_note
            && !m.unwind_note
            && (m.scope_here
                || t == format!("{n} goes out of scope")
                || t.starts_with(&format!("{n} goes out of scope."))
                || t.starts_with(&format!("{n} goes out of scope here"))
                || t.ends_with(&format!(" {n} goes out of scope"))
                || t.ends_with(&format!(" {n} goes out of scope."))
                || m.clauses.iter().any(|c| {
                    c.text == format!("{n} goes out of scope")
                        || c.text.starts_with(&format!("{n} goes out of scope."))
                        || c.text.starts_with(&format!("{n} goes out of scope here"))
                }))
    };
    let first_scope = lines.iter().position(|(t, m)| is_scope_exit(t, m));
    let has_rebind_after_scope = first_scope.is_some_and(|fs| {
        lines[fs + 1..].iter().any(|(t, m)| {
            m.acquire_kind.is_some()
                || t.starts_with(&format!("{n} is bound to "))
                || t.starts_with(&format!("{n} acquires ownership"))
                || t.starts_with(&format!("{n} gets a new "))
                || t.starts_with(&format!("{n} receives "))
        })
    });
    if first_scope.is_some() && !has_rebind_after_scope {
        let is_scope_companion = |t: &str, m: &LineMeta| {
            unqual(m, t)
                && (t.starts_with("No resource is dropped")
                    || t.starts_with("Its resource is dropped")
                    || t.starts_with("Its value is dropped")
                    || t.starts_with("Its captured ")
                    || t.starts_with("The Box's heap allocation"))
        };
        let is_trailing = |t: &str, m: &LineMeta| {
            m.trailing_note || m.unwind_note || !unqual(m, t)
        };
        let mut scope_group = Vec::new();
        let mut other_body = Vec::new();
        let mut trailing = Vec::new();
        let mut in_scope = false;
        let mut seen_trailing = false;
        for item in lines.drain(..) {
            if is_scope_exit(&item.0, &item.1) {
                in_scope = true;
                scope_group.push(item);
            } else if in_scope && is_scope_companion(&item.0, &item.1) {
                scope_group.push(item);
            } else {
                in_scope = false;
                if is_trailing(&item.0, &item.1) && (seen_trailing || item.1.trailing_note || item.1.unwind_note) {
                    seen_trailing = true;
                    trailing.push(item);
                } else {
                    other_body.push(item);
                }
            }
        }
        lines.extend(other_body);
        lines.extend(scope_group);
        lines.extend(trailing);
    }
    let _ = locals;

    // (5b) Early-return scope-exit lines ("If the function returns through the `return` at L...,
    // X goes out of scope here...") always happen last on the return path — AFTER any borrow ends,
    // moves, or last-use notes on the same line (e.g. `if stop { see(r); return; }` where `s`'s
    // borrow ends when `see(r)` returns before `s` drops on `return`).
    let is_early_return_scope = |t: &str, m: &LineMeta| {
        !m.trailing_note
            && !m.unwind_note
            && (t.contains("goes out of scope") || t.contains("go out of scope"))
            && (t.contains("If the function returns through")
                || m.qualifiers.iter().any(|q| {
                    let k = q.key();
                    k.contains("if the function returns through")
                }))
    };
    let is_non_scope_event = |t: &str, m: &LineMeta| {
        !m.trailing_note
            && !m.unwind_note
            && !is_early_return_scope(t, m)
            && !t.contains("goes out of scope")
            && !t.contains("go out of scope")
    };
    if let Some(first_er) = lines.iter().position(|(t, m)| is_early_return_scope(t, m)) {
        if lines[first_er + 1..].iter().any(|(t, m)| is_non_scope_event(t, m)) {
            let mut before_er = Vec::new();
            let mut er_scopes = Vec::new();
            let mut tail = Vec::new();
            let mut in_tail = false;
            for item in lines.drain(..) {
                if is_early_return_scope(&item.0, &item.1) {
                    er_scopes.push(item);
                } else if item.1.trailing_note || item.1.unwind_note || in_tail {
                    in_tail = true;
                    tail.push(item);
                } else {
                    before_er.push(item);
                }
            }
            lines.extend(before_er);
            lines.extend(er_scopes);
            lines.extend(tail);
        }
    }
}

/// The item receipt already names the element and the reference
/// mode. Only subsume the matching generic borrow or element state
/// on this binding, never the restriction on its lender.
fn item(body: &SingleBody, at: Location, l: Local, name: &str, lines: &mut [Line]) {
    let receipt = lines.iter().enumerate().find_map(|(i, (_, m))| {
        let t = body.model.transfers.get(m.transport?)?;
        if !m.qualifiers.is_empty()
            || m.depending_on_path
            || t.at != at
            || t.local != l
            || t.source_side
            || !t.reference
            || t.staged
            || t.alternative
            || t.destination != name
            || !matches!(t.how, "shared" | "mut")
        {
            return None;
        }
        Some((i, t.how == "mut", t.source.strip_prefix("each yielded element of ")?))
    });
    let Some((i, mutable, base)) = receipt else { return };
    let mut first = i;
    for j in 0..lines.len() {
        let (text, m) = &lines[j];
        if i == j || !plain(m) {
            continue;
        }
        let duplicate = match &m.kind {
            StmtKind::RefBorrows { holder, mutable: b, generic: true, target_plain } => {
                holder == name
                    && *b == mutable
                    && target_plain == "a value"
                    && *text
                        == format!(
                            "{} {} borrows a value",
                            styled_name_html(name),
                            if mutable { "mutably" } else { "immutably" }
                        )
            }
            StmtKind::RefState { holder, mutable: b, target_plain, .. } => {
                holder == name && *b == mutable && target_plain == &format!("an element of {base}")
            }
            _ => false,
        };
        if duplicate {
            absorb(lines, i, j);
            // An explicit clause tag replaces the line-wide defaults.
            // Keep the receipt and the obligation it subsumes together.
            let meta = &mut lines[i].1;
            if let Some(c) = meta.clauses.first_mut() {
                let obligations = meta.tokens.iter().filter(|t| !t.starts_with('@')).cloned().collect::<Vec<_>>();
                absorb_tokens(&mut c.tokens.0, &obligations);
            }
            first = first.min(j);
        }
    }
    lines.swap(first, i);
}

/// A call's own receiver and its loan describe the same adjustment. Do
/// not fold another argument, a two-phase reservation or a kept holder
/// into it. Preparation does not promise the call runs.
fn receivers(name: &str, lines: &mut [Line]) {
    use StmtKind::*;
    let n = styled_name_html(name);
    for i in 0..lines.len() {
        if !plain(&lines[i].1) {
            continue;
        }
        let conditional = lines[i].1.conditional_payload;
        let (place, call, through, formatting) = match &lines[i].1.kind {
            MethodPass { place, call, through } => (place.clone(), call.clone(), *through, false),
            FormattingBorrow { place, call } if conditional => (place.clone(), call.clone(), false, true),
            _ => continue,
        };
        // Removing a separator between two path-qualified releases
        // can strand the second call under the first one's qualifier.
        // Keep the original boundaries on a mixed receiver dot.
        if place != name
            || lines.iter().any(|(_, m)| {
                matches!(&m.kind,
            BorrowEndsWhenCallReturns {call:other,..} | MethodPass {call:other,..}
                if *other != call)
            })
        {
            continue;
        }
        let c = styled_name_html(&call);
        let mut mutable = false;
        if !formatting {
            let mut new = None;
            for (kind, access) in [("shared", "read"), ("mutable", "read or write")] {
                let expected = if through {
                    format!("A {kind} reference through {n} is prepared for {c} (as self). {c} may {access} through it")
                } else {
                    format!("{n} is prepared for {c} by {kind} reference (as self, implicitly borrowed)")
                };
                let via = if through { "through" } else { "to" };
                if lines[i].0 == expected {
                    new = Some(format!("Rust prepares a {kind} reference {via} {n} for {c}"));
                } else if conditional
                    && !through
                    && kind == "shared"
                    && lines
                        .iter()
                        .any(|(_, m)| matches!(&m.kind,LendTo{place:p,call:Some(k),..} if p==&place && k==&call))
                    && lines[i].0 == format!("{n} is passed to {c} by {kind} reference (as self, implicitly borrowed)")
                {
                    new = Some(format!("{c} takes a {kind} reference to {n} as self"));
                }
                if new.is_some() {
                    mutable = kind == "mutable";
                    break;
                }
            }
            let Some(new) = new else { continue };
            lines[i].0 = new;
        }
        if formatting {
            if lines[i].0
                != format!("{c} borrows {n} for formatting through an implicit shared reference, so {n} isn't moved")
            {
                continue;
            }
            lines[i].0 = format!("A shared reference to {n} is passed to {c} for formatting, so {n} isn't moved");
        }
        let how = if mutable { "mutably" } else { "immutably" };
        for j in 0..lines.len() {
            if i == j || !lines[j].1.qualifiers.is_empty() || lines[j].1.depending_on_path {
                continue;
            }
            let duplicate = match &lines[j].1.kind {
                LendTo { place: p, call: Some(k), through: t }
                    if *p == place && *k == call && through == *t && plain(&lines[j].1) =>
                {
                    ["value", "resource"].into_iter().any(|noun| {
                        let restriction = if mutable { "can't be used" } else { "is read-only" };
                        let expected = if through {
                            format!("the {noun} {n} points to is {how} borrowed by {c}")
                        } else {
                            format!("{n}'s {noun} is {how} borrowed by {c}; {n} {restriction} while the borrow is live")
                        };
                        lines[j].0 == expected
                    })
                }
                SharedRefPassedToCall { place: p, call: k } if formatting && *p == place && *k == call => {
                    lines[j].0 == format!("a shared reference to {n} is passed to {c}")
                }
                _ => false,
            };
            if duplicate {
                if mutable && matches!(lines[j].1.kind, LendTo { .. }) {
                    lines[j].0 = format!("{n} can't be used while the borrow is live");
                    lines[j].1.tokens.retain(|t| !t.starts_with('@'));
                } else {
                    absorb(lines, i, j);
                }
            }
        }
        if !conditional {
            continue;
        }
        let ends = |m: &LineMeta| plain(m) && matches!(&m.kind,BorrowEndsWhenCallReturns{call:k,..} if k==&call);
        if let Some(j) = lines.iter().position(|(_, m)| ends(m)) {
            if let Some(k) = lines.iter().position(|(text,m)| plain(m) &&
                matches!(&m.kind,NoLongerBorrowed{place:p,mutable:b,call:Some(k)} if p==&place && k==&call && *b==mutable)
                && *text==format!("{n}'s value is no longer {how} borrowed")) {
                absorb(lines, j, k);
            }
        }
    }
}
