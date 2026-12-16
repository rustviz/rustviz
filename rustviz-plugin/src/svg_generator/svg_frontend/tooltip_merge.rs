//! S4 (lfE / D40.2): structural consolidation of tooltip [`Statement`]s.
//!
//! Every statement arrives with its MIR-derived [`PathQualifier`]s, [`StmtKind`]
//! and sentence [`Clause`]s. This pass never parses generated English back:
//! subsumes notes (`subsume`), joins consecutive element copies
//! (`join_element_copies`), drops repeated clauses (`drop_repeated_sentences`),
//! merges identical notes across paths (`merge_paths`), and groups a crowded
//! mark's roles or a lend's end (`collapse_roles`).

use super::statement::{
    and_list, no_period, render_clauses, render_qualifiers_head, upper_first_plain, Clause,
    ClauseTag, PathQualifier, Seg, Statement, StmtKind, StmtTokens,
};
use std::collections::{BTreeMap, BTreeSet};

fn norm_clause(text: &str) -> String { upper_first_plain(no_period(text.trim())) }
fn norm_body(stmt: &Statement) -> String { upper_first_plain(no_period(&stmt.render_body())) }

#[cfg(test)]
pub(crate) fn consolidate(notes: Vec<Statement>) -> Vec<String> {
    consolidate_tagged(notes).0
}

/// S5: `consolidate`, with each kept clause as a `Seg`: the tokens
/// (`StmtTokens`) it carries, and those of any statement it subsumed or
/// whose words it took over.
pub(crate) fn consolidate_tagged(mut notes: Vec<Statement>) -> (Vec<String>, Vec<Seg>) {
    notes.retain(|n| n.clauses.iter().any(|c| !c.text.trim().is_empty()));
    if notes.is_empty() { return (Vec::new(), Vec::new()); }
    let before = notes.len();
    subsume(&mut notes);
    join_element_copies(&mut notes);
    drop_repeated_sentences(&mut notes);
    merge_paths(&mut notes);
    collapse_roles(&mut notes);
    join_borrow_took_end(&mut notes);
    if before > 1 && notes.len() == 1 && notes[0].bullet { notes[0].bullet = false; }
    // (bkfix2 5, Book c10_01 item@L6: hoist a shared single path lead-in.)
    let segs: Vec<Seg> = notes.iter().flat_map(|n| {
        let qualifier = if n.qualifiers.is_empty() { String::new() } else { render_qualifiers_head(&n.qualifiers) };
        n.clauses.iter().map(move |c| {
            let mut tokens = c.tokens.clone();
            tokens.absorb(&n.tokens);
            // S5 statement evidence is deliberately broadcast. Claims are not.
            tokens.0.retain(|t| !t.starts_with('@') || c.tokens.0.contains(t));
            Seg { tokens: tokens.0, qualifier: qualifier.clone(), text: c.text.clone() }
        })
    }).collect();
    let hoist = notes.len() > 1 && notes.iter().all(|n| n.bullet && !n.leg_qualifier && !n.qualifiers.is_empty() && n.qualifier_key() == notes[0].qualifier_key());
    let lead = hoist.then(|| {
        let head = render_qualifiers_head(&notes[0].qualifiers);
        for n in &mut notes { n.qualifiers.clear(); }
        format!("{head}:")
    });
    (lead.into_iter().chain(notes.iter().map(Statement::render_line)).collect(), segs)
}

/// S5: `from` is subsumed by `into`, which states what `from` did: its
/// clauses' tokens and its own go to `into` (each of `into`'s clauses).
fn absorb(notes: &mut [Statement], into: usize, from: usize) {
    if into == from { return; }
    let mut t = notes[from].tokens.clone();
    for c in &notes[from].clauses { t.absorb(&c.tokens); }
    for c in notes[from].clauses.clone() {
        super::statement::carry_claims(&mut notes[into].clauses, &c);
    }
    t.0.retain(|x| !x.starts_with('@'));
    notes[into].tokens.absorb(&t);
}

/// S5: `from`'s clauses moved into `into` with their tokens; what `from`
/// had subsumed goes with them.
fn absorb_subsumed(notes: &mut [Statement], into: usize, from: usize) {
    if into == from { return; }
    let t = notes[from].tokens.clone();
    notes[into].tokens.absorb(&t);
}

fn covers(a: &Statement, b: &Statement) -> bool {
    a.qualifier_key() == b.qualifier_key() || a.qualifiers.is_empty() && arms_only(b)
}

fn arms_only(stmt: &Statement) -> bool {
    !stmt.leg_qualifier && stmt.qualifiers.iter().all(PathQualifier::is_arm)
}

fn chain_test_only(stmt: &Statement) -> bool {
    !stmt.leg_qualifier && !stmt.qualifiers.is_empty() && stmt.qualifiers.iter().all(PathQualifier::is_chain_test)
}

fn join_stmts(notes: &mut [Statement], gone: &mut [bool], keep: usize, other: usize) {
    let (first, second) = (keep.min(other), keep.max(other));
    let mut merged = notes[first].clauses.clone();
    merged.extend(notes[second].clauses.clone());
    notes[keep].clauses = merged;
    absorb_subsumed(notes, keep, other);
    gone[other] = true;
}

fn subsume(notes: &mut Vec<Statement>) {
    let mut gone = vec![false; notes.len()];
    let find_same = |notes: &[Statement], gone: &[bool], i: usize, key: &str, pred: &dyn Fn(&Statement) -> bool| {
        (0..notes.len()).find(|&j| j != i && !gone[j] && notes[j].qualifier_key() == key && pred(&notes[j]))
    };

    // 1. Caller's-loan hold end (D14, D40.2).
    for i in 0..notes.len() {
        let StmtKind::CallerHoldEnd { holder, last_use } = &notes[i].kind else { continue };
        let (holder, last_use) = (holder.clone(), *last_use);
        for j in 0..notes.len() {
            if j == i || gone[j] || !covers(&notes[i], &notes[j]) { continue; }
            if match &notes[j].kind {
                StmtKind::HolderStopsCallerBorrow { holder: h } => *h == holder,
                StmtKind::LastUseIn { holder: h, is_ref: true } => last_use && *h == holder,
                StmtKind::LoanContinuesThroughAnother => true,
                _ => false,
            } { gone[j] = true; absorb(notes, i, j); }
        }
    }

    // 2. Reference returned to the caller.
    for i in 0..notes.len() {
        match &notes[i].kind {
            StmtKind::RefPassedToCaller { .. } => for j in 0..notes.len() {
                if j != i && !gone[j] && covers(&notes[i], &notes[j]) && matches!(notes[j].kind, StmtKind::LoanContinuesThroughAnother) { gone[j] = true; absorb(notes, i, j); }
            },
            StmtKind::RefReturnedFrom { holder } => {
                let holder = holder.clone();
                for j in 0..notes.len() {
                    if j != i && !gone[j] && covers(&notes[i], &notes[j]) && matches!(&notes[j].kind, StmtKind::HolderRefReturned { holder: h } if *h == holder) { gone[j] = true; absorb(notes, i, j); }
                }
            }
            _ => {}
        }
    }

    // 3. Formatting macro borrow + reference pass + lend.
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let StmtKind::FormattingBorrow { call, place } = &notes[i].kind else { continue };
        let (call, place, key) = (call.clone(), place.clone(), notes[i].qualifier_key());
        if let Some(j) = find_same(notes, &gone, i, &key, &|s| matches!(&s.kind, StmtKind::SharedRefPassedToCall { place: p, call: c } if *p == place && *c == call)) {
            // Drop pure boilerplate "The reference itself is transferred; the data it points to is not copied"
            // when FormattingBorrow already explains the implicit shared reference.
            const BOILERPLATE: &str = "The reference itself is transferred; the data it points to is not copied";
            for clause in &mut notes[j].clauses {
                let trimmed_dot = clause.text.trim_end().trim_end_matches('.');
                if let Some(prefix) = trimmed_dot.strip_suffix(&format!(" {BOILERPLATE}")) {
                    clause.text = prefix.trim_end().to_owned();
                } else if trimmed_dot == BOILERPLATE {
                    clause.text.clear();
                }
            }
            notes[j].clauses.retain(|c| !c.text.trim().is_empty());
            if notes[j].clauses.is_empty() {
                gone[j] = true;
                absorb(notes, i, j);
            } else {
                join_stmts(notes, &mut gone, i, j);
            }
        }
        if let Some(j) = find_same(notes, &gone, i, &key, &|s| matches!(&s.kind, StmtKind::LendTo { place: p, call: Some(c), through: false } if *p == place && *c == call)) {
            join_stmts(notes, &mut gone, j, i);
            if notes[j].leg_qualifier { notes[j].leg_qualifier = false; }
        }
    }
    // 3b. Strip reference-transfer boilerplate on formatting-macro calls even when
    // no FormattingBorrow clause is present (e.g. `format!("{}: {}", self.a, self.b)`).
    {
        const BOILERPLATE: &str = "The reference itself is transferred; the data it points to is not copied";
        for i in 0..notes.len() {
            if gone[i] { continue; }
            let StmtKind::SharedRefPassedToCall { call, .. } = &notes[i].kind else { continue };
            if !matches!(call.as_str(), "println!" | "format!" | "eprintln!" | "print!" | "eprint!" | "write!" | "writeln!" | "dbg!") {
                continue;
            }
            for clause in &mut notes[i].clauses {
                let trimmed_dot = clause.text.trim_end().trim_end_matches('.');
                if let Some(prefix) = trimmed_dot.strip_suffix(&format!(" {BOILERPLATE}")) {
                    clause.text = prefix.trim_end().to_owned();
                } else if trimmed_dot == BOILERPLATE {
                    clause.text.clear();
                }
            }
            notes[i].clauses.retain(|c| !c.text.trim().is_empty());
        }
    }

    // 4. Method call receiver pass + lend.
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let StmtKind::MethodPass { place, call, through } = &notes[i].kind else { continue };
        let (place, call, through, key) = (place.clone(), call.clone(), *through, notes[i].qualifier_key());
        if let Some(j) = find_same(notes, &gone, i, &key, &|s| matches!(&s.kind, StmtKind::LendTo { place: p, call: Some(c), through: t } if *p == place && *c == call && *t == through)) {
            join_stmts(notes, &mut gone, j, i);
        }
    }

    // 5. Holder stop + last use on the same path.
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let (StmtKind::HolderStopsRef { holder } | StmtKind::HolderStopsCallerBorrow { holder }) = &notes[i].kind else { continue };
        let (holder, key) = (holder.clone(), notes[i].qualifier_key());
        if let Some(j) = find_same(notes, &gone, i, &key, &|s| matches!(&s.kind, StmtKind::LastUseIn { holder: h, is_ref: true } if *h == holder)) {
            join_stmts(notes, &mut gone, i, j);
        }
    }

    // 6. Reference returned from holder + holder passes its reference to caller.
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let StmtKind::RefReturnedFrom { holder } = &notes[i].kind else { continue };
        let (holder, key) = (holder.clone(), notes[i].qualifier_key());
        if let Some(j) = find_same(notes, &gone, i, &key, &|s| matches!(&s.kind, StmtKind::RefPassedToCaller { holder: h, .. } if *h == holder)) {
            let StmtKind::RefPassedToCaller { tail, .. } = &notes[j].kind else { unreachable!() };
            let head = upper_first_plain(no_period(&render_clauses(&notes[i].clauses)));
            let made = Clause::made_from(format!("{head}; {}.", no_period(tail)), notes[i].clauses.iter().chain(&notes[j].clauses));
            notes[i].clauses = vec![made];
            absorb_subsumed(notes, i, j);
            gone[j] = true;
        }
    }

    // 7. Reference state vs reference borrow.
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let StmtKind::RefState { holder, mutable, target_plain, initially_plain, .. } = &notes[i].kind else { continue };
        let (holder, mutable, target_plain, initially_plain) = (holder.clone(), *mutable, target_plain.clone(), initially_plain.clone());
        for j in 0..notes.len() {
            if j == i || gone[j] || (!covers(&notes[j], &notes[i]) && !covers(&notes[i], &notes[j])) { continue; }
            if let StmtKind::RefBorrows { holder: h, mutable: m, target_plain: t, generic: false } = &notes[j].kind {
                if *h == holder && *m == mutable {
                    if *t == target_plain { gone[i] = true; absorb(notes, j, i); break; }
                    if initially_plain.as_deref() == Some(t.as_str()) { gone[j] = true; absorb(notes, i, j); }
                }
            }
        }
    }

    // 8. Generic borrow ("a value"/"a resource") + specific borrow.
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let StmtKind::RefBorrows { holder, mutable, generic: true, .. } = &notes[i].kind else { continue };
        let (holder, mutable, key) = (holder.clone(), *mutable, notes[i].qualifier_key());
        if let Some(j) = find_same(notes, &gone, i, &key, &|s| s.clauses.len() == 1 && matches!(&s.kind, StmtKind::RefBorrows { holder: h, mutable: m, generic: false, .. } if *h == holder && *m == mutable)) {
            join_stmts(notes, &mut gone, i, j);
        }
    }

    // 9. Borrow end (no longer borrowed / another loan still live) + loan no longer restricts.
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let (place, mutable) = match &notes[i].kind {
            StmtKind::NoLongerBorrowed { place, mutable, .. } => (place.clone(), *mutable),
            StmtKind::AnotherLoanStillLive { place } => (place.clone(), false),
            _ => continue,
        };
        let key = notes[i].qualifier_key();
        if let Some(j) = find_same(notes, &gone, i, &key, &|s| matches!(&s.kind, StmtKind::LoanNoLongerRestricts { place: p, mutable: m } if *p == place && *m == mutable)) {
            join_stmts(notes, &mut gone, i, j);
        }
    }

    // 10. bkfix2 7: store through mutable ref beside its RefState.
    for i in 0..notes.len() {
        if gone[i] || notes[i].clauses.len() != 1 { continue; }
        let StmtKind::RefState { holder, mutable: true, target_html, initially_plain: None, is_caller: false, .. } = &notes[i].kind else { continue };
        let (holder, target_html, key) = (holder.clone(), target_html.clone(), notes[i].qualifier_key());
        if let Some(j) = find_same(notes, &gone, i, &key, &|s| s.clauses.len() == 1 && matches!(&s.kind, StmtKind::WriteThroughRef { holder: h, .. } if *h == holder)) {
            let StmtKind::WriteThroughRef { lead, tail, .. } = &notes[j].kind else { unreachable!() };
            let subject = if lead.is_empty() { upper_first_plain(&target_html) } else { target_html };
            let made = Clause::made_from(format!("{lead}{subject}{tail}."), notes[j].clauses.iter().chain(&notes[i].clauses));
            notes[j].clauses = vec![made];
            absorb_subsumed(notes, j, i);
            gone[i] = true;
        }
    }

    let mut k = 0;
    notes.retain(|_| { let keep = !gone[k]; k += 1; keep });
}

fn join_element_copies(notes: &mut Vec<Statement>) {
    let mut i = 0;
    while i < notes.len() {
        let StmtKind::ElementCopy { from_html, index: start, to_plain, to_html } = &notes[i].kind else { i += 1; continue };
        let (start, to_plain, to_html, key) = (*start, to_plain.clone(), to_html.clone(), notes[i].qualifier_key());
        let mut sources = vec![from_html.clone()];
        let mut j = i + 1;
        while let Some(next) = notes.get(j) {
            if next.qualifier_key() != key { break; }
            let StmtKind::ElementCopy { from_html: f, index: idx, to_plain: t, .. } = &next.kind else { break };
            if *t != to_plain || *idx != start + sources.len() { break; }
            sources.push(f.clone());
            j += 1;
        }
        if sources.len() >= 3 {
            let items: Vec<_> = sources.iter().enumerate().map(|(k, s)| format!("{s} to element {} of {to_html}", start + k)).collect();
            notes[i].clauses = vec![Clause::made_from(format!("Copy from {}.", and_list(&items)), notes[i..j].iter().flat_map(|n| &n.clauses))];
            notes[i].kind = StmtKind::Plain;
            for k in i + 1..j { absorb_subsumed(notes, i, k); }
            notes.drain(i + 1..j);
        }
        i += 1;
    }
}

fn drop_repeated_sentences(notes: &mut Vec<Statement>) {
    let mut said: Vec<(String, String, usize)> = Vec::new();
    let has_tag = |tag: ClauseTag| notes.iter().position(|n| n.clauses.iter().any(|c| c.tag == tag));
    let (payload_gone, moved_payload, nothing_dropped) = (has_tag(ClauseTag::NoPayloadRemains), has_tag(ClauseTag::PayloadMovedOut), has_tag(ClauseTag::NoResourceDropped));
    let everywhere: Vec<(String, usize)> = notes.iter().enumerate().filter(|(_, n)| n.qualifiers.is_empty())
        .flat_map(|(i, n)| n.clauses.iter().map(move |c| (norm_clause(&c.text), i))).collect();
    let said_everywhere = |n: &str| everywhere.iter().find(|(t, _)| t == n).map(|(_, i)| *i);
    // (S5: a dropped clause is stated by the note that said it.)
    let mut claims = vec![];
    let mut by: Vec<(usize, usize, StmtTokens)> = Vec::new();

    for (i, note) in notes.iter_mut().enumerate() {
        let (key, arms, test) = (note.qualifier_key(), arms_only(note), chain_test_only(note));
        let mut kept = Vec::new();
        for (k, clause) in std::mem::take(&mut note.clauses).into_iter().enumerate() {
            let n = norm_clause(&clause.text);
            let covered = if k > 0 && !note.qualifiers.is_empty() && said_everywhere(&n).is_some() || test && said_everywhere(&n).is_some() { said_everywhere(&n) }
                else if payload_gone.is_some() && matches!(clause.tag, ClauseTag::NoResourceDropped | ClauseTag::NoValueInsideRemains) { payload_gone }
                else if moved_payload.is_some() && (clause.tag == ClauseTag::ValueInsideMovedOut || nothing_dropped.is_some() && clause.tag == ClauseTag::NoValueInsideRemains) { moved_payload }
                else { said.iter().find(|(k, t, _)| (k.is_empty() && arms || *k == key) && *t == n).map(|(_, _, j)| *j) };
            if let Some(j) = covered { claims.push((j,clause.clone())); if j != i { by.push((i, j, clause.tokens.clone())); } continue; }
            said.push((key.clone(), n, i));
            kept.push(clause);
        }
        note.clauses = kept;
    }
    // (A note left with no clause: what it had subsumed goes there too.)
    let emptied: Vec<(usize, StmtTokens)> = notes.iter().enumerate()
        .filter(|(_, n)| !n.clauses.iter().any(|c| !c.text.trim().is_empty()))
        .filter_map(|(i, n)| by.iter().find(|(from, _, _)| *from == i).map(|(_, j, _)| (*j, n.tokens.clone()))).collect();
    for (j, c) in claims {
        super::statement::carry_claims(&mut notes[j].clauses, &c);
    }
    for (_, j, mut t) in by {
        t.0.retain(|x| !x.starts_with('@'));
        notes[j].tokens.absorb(&t);
    }
    for (j, t) in emptied { notes[j].tokens.absorb(&t); }
    notes.retain(|n| n.clauses.iter().any(|c| !c.text.trim().is_empty()));
}

fn guard_edge(a: &Statement, b: &Statement) -> Option<String> {
    // (txfix2: the same effect on a guarded arm's path and on its guard's
    // false path, the guard's temporary dropped on each edge out of it.)
    if let ([PathQualifier::Arm { plain, .. }], [q]) = (a.qualifiers.as_slice(), b.qualifiers.as_slice()) {
        if q.guard_false_arm() == Some(plain.as_str()) && !b.leg_qualifier { return q.guard_false_test().map(str::to_owned); }
    }
    if !a.qualifiers.is_empty() || a.leg_qualifier || b.leg_qualifier || !matches!(a.kind, StmtKind::NoLongerBorrowed { .. }) { return None; }
    match b.qualifiers.as_slice() { [q] => q.guard_false_test().map(str::to_owned), _ => None }
}

/// If two statements share an identical body under complementary `If`/`Else`
/// sub-paths of the same outer prefix (e.g. `"If c is true, on the Else path"`
/// + `"If c is true, on the If path"` -> `"If c is true"`, or `"On the A / If path"`
/// + `"On the A / Else path"` -> `"On the A path"`), return the simplified qualifier.
fn strip_html_tags(s: &str) -> String {
    use crate::svg_generator::hover_messages::{SPAN_BEGIN, SPAN_END};
    let s = s.replace(SPAN_BEGIN, "").replace(SPAN_END, "");
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn split_flattened_if_else(text: &str) -> Option<(&str, bool, &str)> {
    use crate::svg_generator::hover_messages::{SPAN_BEGIN, SPAN_END};
    for (is_if, arm) in [(true, "If"), (false, "Else")] {
        for needle in [
            format!(", on the {SPAN_BEGIN}{arm}{SPAN_END} path: "),
            format!(", on the {arm} path: "),
        ] {
            if let Some((prefix, body)) = text.split_once(&needle) {
                if !prefix.is_empty() && !body.is_empty() {
                    return Some((prefix, is_if, body));
                }
            }
        }
    }
    None
}

fn complementary_pair_qualifier(a: &[PathQualifier], b: &[PathQualifier]) -> Option<PathQualifier> {
    let ([qa], [qb]) = (a, b) else { return None };
    match (qa, qb) {
        (
            PathQualifier::Phrase { text: ta, plain_key: pa, .. },
            PathQualifier::Phrase { text: tb, plain_key: pb, .. },
        ) => {
            fn split_if_else(s: &str) -> Option<(&str, bool)> {
                let (prefix, tail) = s.rsplit_once(", on the ")?;
                match strip_html_tags(tail).as_str() {
                    "If path" => Some((prefix, true)),
                    "Else path" => Some((prefix, false)),
                    _ => None,
                }
            }
            let (pref_ta, is_if_a) = split_if_else(ta)?;
            let (pref_tb, is_if_b) = split_if_else(tb)?;
            let (pref_pa, is_if_pa) = split_if_else(pa)?;
            let (pref_pb, is_if_pb) = split_if_else(pb)?;
            if pref_ta == pref_tb && pref_pa == pref_pb && is_if_a != is_if_b && is_if_pa == is_if_a && is_if_pb == is_if_b {
                return Some(PathQualifier::phrase(pref_ta.to_owned(), pref_pa.to_owned(), false));
            }
            // Guard-false subsumption: `"On the P path"` + `"On the P path, if the guard ... is false"` -> `"On the P path"`.
            let guard_subsumes = |broad_t: &str, broad_p: &str, narrow_p: &str| {
                (narrow_p.starts_with(&format!("{broad_p}, if the guard "))
                    && narrow_p.ends_with(" is false"))
                    .then(|| PathQualifier::phrase(broad_t.to_owned(), broad_p.to_owned(), false))
            };
            if let Some(q) = guard_subsumes(ta, pa, pb).or_else(|| guard_subsumes(tb, pb, pa)) {
                return Some(q);
            }
            None
        }
        (
            PathQualifier::Arm { plain: arm_p, styled: arm_s },
            PathQualifier::Phrase { plain_key: ph_p, .. },
        )
        | (
            PathQualifier::Phrase { plain_key: ph_p, .. },
            PathQualifier::Arm { plain: arm_p, styled: arm_s },
        ) => {
            // Complementary `if let`: `"On the P / If let path"` + `"On the P path, if the pattern doesn't match"` -> `"On the P path"`.
            if let Some(parent) = arm_p.strip_suffix(" / If let") {
                if ph_p == &format!("On the {parent} path, if the pattern doesn't match") {
                    return Some(PathQualifier::from_arm_label(
                        parent,
                        crate::svg_generator::hover_messages::styled_name_html,
                    ));
                }
            }
            // Guard-false subsumption: `Arm(P)` + `"On the P path, if the guard ... is false"` -> `Arm(P)`.
            if ph_p.starts_with(&format!("On the {arm_p} path, if the guard "))
                && ph_p.ends_with(" is false")
            {
                return Some(PathQualifier::arm(arm_p.clone(), arm_s.clone()));
            }
            None
        }
        _ => None,
    }
}

fn merge_paths(notes: &mut Vec<Statement>) {
    let mut out: Vec<Statement> = Vec::new();
    for note in notes.drain(..) {
        // Exact rendered-line dedup across mixed structured/flattened statements
        // (e.g. `Arm("Else / Else")` + flattened `"On the Else / Else path: ..."`).
        let note_rendered_norm = norm_clause(&strip_html_tags(&note.render_unbulleted()));
        if let Some(prev) = out
            .iter_mut()
            .find(|p| norm_clause(&strip_html_tags(&p.render_unbulleted())) == note_rendered_norm)
        {
            prev.tokens.absorb(&note.tokens);
            for c in &note.clauses {
                super::statement::carry_claims(&mut prev.clauses, c);
            }
            continue;
        }
        let body = norm_body(&note);
        if let Some(prev) = out.iter_mut().find(|p| norm_body(p) == body && (
            !p.qualifiers.is_empty() && !note.qualifiers.is_empty()
                && (p.qualifier_key() == note.qualifier_key()
                    || p.qualifiers.iter().chain(&note.qualifiers).all(PathQualifier::is_on_mergeable)
                    || complementary_pair_qualifier(&p.qualifiers, &note.qualifiers).is_some())
            || arms_only(p) && arms_only(&note)
            || guard_edge(p, &note).is_some() || guard_edge(&note, p).is_some()
        )) {
            // (S5: the same body on another path: clause for clause, what
            // the merged note's clauses stated.)
            prev.tokens.absorb(&note.tokens);
            if prev.clauses.len() == note.clauses.len() {
                for (p,n) in prev.clauses.iter_mut().zip(&note.clauses) {
                    let mut t = n.tokens.clone();
                    if norm_clause(&p.text) != norm_clause(&n.text) {
                        for id in t.0.iter_mut().filter(|s| s.starts_with('@')) {
                            *id = super::statement::unranged(id);
                        }
                    }
                    p.tokens.absorb(&t);
                }
            } else {
                for n in &note.clauses {
                    super::statement::carry_claims(&mut prev.clauses,n);
                    prev.tokens.absorb(&n.tokens);
                }
                prev.tokens.0.retain(|x|!x.starts_with('@'));
            }
            if let Some(test) = guard_edge(prev, &note).or_else(|| guard_edge(&note, prev)) {
                prev.qualifiers.clear();
                prev.leg_qualifier = false;
                let base = no_period(&render_clauses(&prev.clauses)).to_owned();
                let guard = if test.is_empty() { "the guard".to_owned() } else { format!("the guard {test}") };
                prev.clauses = vec![Clause::made_from(format!("{base} on either path out of {guard}."), prev.clauses.iter())];
                prev.clauses[0].tokens.0.push(format!("@guard:on either path out of {guard}"));
                continue;
            }
            if let Some(collapsed) = complementary_pair_qualifier(&prev.qualifiers, &note.qualifiers) {
                prev.leg_qualifier = false;
                prev.qualifiers = vec![collapsed];
                continue;
            }
            if prev.qualifier_key() != note.qualifier_key() && prev.leg_qualifier {
                prev.leg_qualifier = false;
                if let Some(last) = prev.clauses.last_mut() {
                    if !last.text.trim_end().ends_with(['.', '?', '!']) { last.text = format!("{}.", last.text.trim_end()); }
                }
            }
            if prev.qualifiers.is_empty() || note.qualifiers.is_empty() { prev.qualifiers.clear(); }
            else {
                for q in note.qualifiers {
                    if !prev.qualifiers.iter().any(|p| p.key() == q.key()) { prev.qualifiers.push(q); }
                }
            }
            continue;
        }
        // Also merge flattened single-clause complementary `If`/`Else` pairs under
        // the same outer condition prefix (e.g. `"If c is true, on the Else path: X"`
        // + `"If c is true, on the If path: X"` -> `"If c is true: X"`).
        if note.qualifiers.is_empty() && note.clauses.len() == 1 {
            if let Some((n_pref, n_is_if, n_body)) = split_flattened_if_else(&note.clauses[0].text) {
                let n_body_norm = norm_clause(n_body);
                if let Some(prev) = out.iter_mut().find(|p| {
                    p.qualifiers.is_empty()
                        && p.clauses.len() == 1
                        && split_flattened_if_else(&p.clauses[0].text).is_some_and(|(p_pref, p_is_if, p_body)| {
                            p_pref == n_pref && p_is_if != n_is_if && norm_clause(p_body) == n_body_norm
                        })
                }) {
                    let merged_text = format!("{n_pref}: {n_body}");
                    prev.tokens.absorb(&note.tokens);
                    for id in prev.clauses[0].tokens.0.iter_mut().filter(|s| s.starts_with('@')) {
                        *id = super::statement::unranged(id);
                    }
                    let mut nt = note.clauses[0].tokens.clone();
                    for id in nt.0.iter_mut().filter(|s| s.starts_with('@')) {
                        *id = super::statement::unranged(id);
                    }
                    prev.clauses[0].tokens.absorb(&nt);
                    prev.clauses[0].text = merged_text;
                    continue;
                }
            }
            // Also deduplicate exact duplicate flattened single-clause statements
            // (e.g. `"On the Else / Else path: This mark tracks borrowing."` repeated).
            let n_norm = norm_clause(&note.clauses[0].text);
            if let Some(prev) = out.iter_mut().find(|p| {
                p.qualifiers.is_empty()
                    && p.clauses.len() == 1
                    && norm_clause(&p.clauses[0].text) == n_norm
            }) {
                prev.tokens.absorb(&note.tokens);
                prev.clauses[0].tokens.absorb(&note.clauses[0].tokens);
                continue;
            }
        }
        out.push(note);
    }
    // Collapse redundant `"On this control-flow path: X"` paired with any qualified
    // copy of the exact same body `X` (e.g. outer trunk + inner `Else` branch_join
    // sharing one dot with identical text) into one clean unqualified `X`.
    let mut i = 0;
    while i < out.len() {
        let ctrl_body = (out[i].qualifiers.is_empty() && out[i].clauses.len() == 1)
            .then(|| out[i].clauses[0].text.strip_prefix("On this control-flow path: ").map(str::to_owned))
            .flatten();
        if let Some(body) = ctrl_body {
            let body_norm = norm_clause(&body);
            let mut matched_idxs = Vec::new();
            for (j, other) in out.iter().enumerate() {
                if j == i { continue; }
                let other_matches = norm_body(other) == body_norm
                    || (other.qualifiers.is_empty()
                        && other.clauses.len() == 1
                        && other.clauses[0]
                            .text
                            .split_once(" path: ")
                            .is_some_and(|(_, ob)| norm_clause(ob) == body_norm));
                if other_matches {
                    matched_idxs.push(j);
                }
            }
            if !matched_idxs.is_empty() {
                for id in out[i].clauses[0].tokens.0.iter_mut().filter(|s| s.starts_with('@')) {
                    *id = super::statement::unranged(id);
                }
                out[i].clauses[0].text = body;
                for &j in matched_idxs.iter().rev() {
                    let dup = out.remove(j);
                    if j < i { i -= 1; }
                    out[i].tokens.absorb(&dup.tokens);
                    for c in &dup.clauses {
                        super::statement::carry_claims(&mut out[i].clauses, c);
                    }
                }
            }
        }
        i += 1;
    }
    *notes = out;
}

/// Join adjacent unqualified `NoLongerBorrowed` + `"This is the end of the borrow X took."`
/// into a single concise bullet (e.g. `c15_08` / `x05` `borrow_mut` release).
fn join_borrow_took_end(notes: &mut Vec<Statement>) {
    let mut i = 0;
    while i + 1 < notes.len() {
        let can_join = notes[i].qualifiers.is_empty()
            && notes[i + 1].qualifiers.is_empty()
            && matches!(notes[i].kind, StmtKind::NoLongerBorrowed { .. })
            && !notes[i].clauses.iter().any(|c| {
                c.text.contains("This borrow ends") || c.text.contains("This is the end of the borrow")
            })
            && notes[i + 1].clauses.len() == 1
            && {
                let plain = strip_html_tags(&notes[i + 1].clauses[0].text);
                plain.starts_with("This is the end of the borrow ") && plain.ends_with(" took.")
            };
        if can_join {
            let next = notes.remove(i + 1);
            notes[i].tokens.absorb(&next.tokens);
            notes[i].clauses.extend(next.clauses);
        } else {
            i += 1;
        }
    }
}

/// lfO (D63): a crowded mark (>4 notes) states each role of its place once;
/// a lend's end is joined on a mark of any size (nrfix5, Book c8_04).
fn collapse_roles(notes: &mut Vec<Statement>) {
    if notes.len() < 2 { return; }
    let crowded = notes.len() > 4;
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Role { State, LendEnd, Hold }
    struct Of<'a> { role: Role, kind: &'static str, place: &'a str, call: Option<&'a str> }
    fn role_of(kind: &StmtKind) -> Option<Of<'_>> {
        let of = |role, kind, place, call| Some(Of { role, kind, place, call });
        match kind {
            StmtKind::CallerBorrowContinues => of(Role::Hold, "caller", "", None),
            StmtKind::HandoffContinues => of(Role::Hold, "handoff", "", None),
            StmtKind::LastUseIn { holder, .. } => of(Role::Hold, "last_use", holder, None),
            StmtKind::CallerBorrowLastUse { .. } => of(Role::Hold, "caller_last", "", None),
            StmtKind::GoesOutOfScope { holder } => of(Role::Hold, "scope", holder, None),
            StmtKind::HolderBorrowEnds { holder } => of(Role::Hold, "ends", holder, None),
            StmtKind::NoLongerBorrowed { place, call, .. } => of(Role::LendEnd, "free", place, call.as_deref()),
            StmtKind::BorrowEndsWhenCallReturns { place, call } => of(Role::LendEnd, "when", place.as_deref().unwrap_or(""), Some(call)),
            StmtKind::RefBorrows { holder, .. } => of(Role::State, "borrows", holder, None),
            StmtKind::BoundCopyable { holder } => of(Role::State, "copyable", holder, None),
            StmtKind::RefState { holder, .. } => of(Role::State, "refers", holder, None),
            _ => None,
        }
    }
    let roles: Vec<Option<Of<'_>>> = notes.iter().map(|n| role_of(&n.kind)).collect();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for o in roles.iter().flatten() { if !o.place.is_empty() { *counts.entry(o.place).or_default() += 1; } }
    let Some(place) = counts.iter().max_by_key(|(_, n)| **n).map(|(&x, _)| x.to_owned()) else { return };
    let calls: BTreeSet<&str> = notes.iter().filter_map(|n| match &n.kind {
        StmtKind::LendTo { place: p, call, through: false } if *p == place => Some(call.as_deref().unwrap_or("")),
        _ => None,
    }).collect();
    let call = (calls.len() == 1).then(|| calls.into_iter().next()).flatten().map(str::to_owned);

    let mut groups: BTreeMap<(Role, String), Vec<usize>> = BTreeMap::new();
    for (i, o) in roles.iter().enumerate() {
        let Some(o) = o else { continue };
        if !o.place.is_empty() && o.place != place { continue; }
        // Only join a `NoLongerBorrowed` with `BorrowEndsWhenCallReturns` when
        // both belong to the same call returning (`o.call == call.as_deref()`):
        // an unrelated outer borrow ending at `println!` must not be joined with
        // an inner borrow ending when `len` returns (txfix10a).
        if o.role == Role::LendEnd && (call.is_none() || o.call != call.as_deref()) { continue; }
        if o.kind == "ends" || (!crowded && o.role != Role::LendEnd) { continue; }
        let members = groups.entry((o.role, notes[i].qualifier_key())).or_default();
        if !members.iter().any(|&m| roles[m].as_ref().is_some_and(|x| x.kind == o.kind)) { members.push(i); }
    }

    let sorted_groups: Vec<Vec<usize>> = groups.into_iter().filter(|((role, _), m)| {
        if m.len() < 2 { return false; }
        if *role == Role::State {
            let (lo, hi) = (*m.iter().min().unwrap(), *m.iter().max().unwrap());
            let crosses_reassign = notes[lo + 1..hi].iter().any(|s| {
                s.clauses.iter().any(|c| {
                    c.text.contains("is assigned")
                        || c.text.contains("gets a new")
                        || c.text.contains("is given another reference")
                })
            });
            if crosses_reassign { return false; }
        }
        true
    }).map(|((role, _), mut members)| {
        if role == Role::LendEnd { members.sort_by_key(|&m| (roles[m].as_ref().is_some_and(|o| o.kind != "free"), m)); }
        members
    }).collect();
    drop(roles);

    let mut gone = vec![false; notes.len()];
    for members in sorted_groups {
        // Chronological order: if a Hold group includes GoesOutOfScope, place the
        // merged bullet at the scope-exit position (max) so it never jumps ahead of
        // a call's borrow-end (Book B16, Ver19 P84).
        let has_scope_exit = members
            .iter()
            .any(|&m| matches!(notes[m].kind, StmtKind::GoesOutOfScope { .. }));
        let anchor = if has_scope_exit {
            *members.iter().max().expect("members")
        } else {
            *members.iter().min().expect("members")
        };
        let mut combined: Vec<_> = members.iter().flat_map(|&m| notes[m].clauses.clone()).collect();
        if let Some(last) = combined.last_mut() {
            if !last.text.trim_end().ends_with(['.', '?', '!']) { last.text = format!("{}.", last.text.trim_end()); }
        }
        notes[anchor].clauses = combined;
        for &m in &members { if m != anchor { gone[m] = true; absorb_subsumed(notes, anchor, m); } }
    }
    let mut k = 0;
    notes.retain(|_| { let keep = !gone[k]; k += 1; keep });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg_generator::hover_messages::{SPAN_BEGIN, SPAN_END};
    use crate::svg_generator::svg_frontend::statement::NoElseKind;

    fn c(name: &str) -> String { format!("{SPAN_BEGIN}{name}{SPAN_END}") }

    #[test]
    fn paths_stated_once() {
        let x = c("x");
        let stmts = vec![
            Statement::with_kind(format!("{x} stops using its shared reference; the caller's value stays borrowed."), StmtKind::HolderStopsCallerBorrow { holder: "x".into() }).with_bullet(true).with_qualifier(PathQualifier::arm("Else", "Else")),
            Statement::with_kind(format!("This is the last use of this reference in {x} on this path."), StmtKind::LastUseIn { holder: "x".into(), is_ref: true }).with_bullet(true).with_qualifier(PathQualifier::arm("Else", "Else")),
            Statement::with_kind(format!("This is the last use of this reference in {x} on this path."), StmtKind::LastUseIn { holder: "x".into(), is_ref: true }).with_bullet(true).with_qualifier(PathQualifier::arm("If", "If")),
            Statement::with_kind(format!("{x}'s last use of the caller's shared reference in this function; the caller's borrow continues at least until the call returns"), StmtKind::CallerHoldEnd { holder: "x".into(), last_use: true }).with_bullet(true).with_qualifier(PathQualifier::arm("Else", "Else")),
            Statement::with_kind(format!("{x}'s last use of the caller's shared reference in this function; the caller's borrow continues at least until the call returns"), StmtKind::CallerHoldEnd { holder: "x".into(), last_use: true }).with_bullet(true).with_qualifier(PathQualifier::arm("If", "If")),
            Statement::plain(format!("{x} is returned to the caller.")).with_bullet(true).with_depending_on_path(true).with_qualifier(PathQualifier::arm("If", c("If"))),
        ];
        assert_eq!(consolidate(stmts), vec![
            format!("• On the Else and If paths: {x}'s last use of the caller's shared reference in this function; the caller's borrow continues at least until the call returns"),
            format!("• On the {} path: {x} is returned to the caller.", c("If")),
        ]);
    }

    #[test]
    fn implicit_else_leg_path_merges_with_a_written_path() {
        let t = c("(temporary)");
        let stmts = vec![
            Statement::plain(format!("{t}, the temporary created by make(), is dropped here.")).with_leg_qualifier(PathQualifier::arm("If", "If")),
            Statement::plain(format!("{t}, the temporary created by make(), is dropped here.")).with_leg_qualifier(PathQualifier::NoElse(NoElseKind::ConditionFalse)),
        ];
        assert_eq!(consolidate(stmts), vec![format!("On the If path and the path where the condition is false: {t}, the temporary created by make(), is dropped here.")]);
        let alone = vec![Statement::plain(format!("{t} is dropped here.")).with_leg_qualifier(PathQualifier::NoElse(NoElseKind::PatternNoMatch))];
        // (txfix17: the path first, never "… (on the path where …).")
        assert_eq!(consolidate(alone), vec![format!("If the pattern doesn't match: {t} is dropped here.")]);
    }

    #[test]
    fn formatting_borrow_stated_once() {
        let (r, p) = (c("r"), c("println!"));
        let stmts = vec![
            Statement::with_kind(format!("{r} is immutably borrowed by {p}; {r} is read-only while the borrow is live."), StmtKind::LendTo { place: "r".into(), call: Some("println!".into()), through: false }).with_bullet(true),
            Statement::with_kind(format!("{p} borrows {r} for formatting through an implicit shared reference, so {r} isn't moved."), StmtKind::FormattingBorrow { call: "println!".into(), place: "r".into() }).with_bullet(true),
            Statement::with_kind(format!("{r} is no longer immutably borrowed."), StmtKind::NoLongerBorrowed { place: "r".into(), mutable: false, call: Some("println!".into()) }).with_bullet(true),
            Statement::with_kind(format!("This borrow ends when {p} returns."), StmtKind::BorrowEndsWhenCallReturns { place: None, call: "println!".into() }).with_bullet(true),
            Statement::from_clauses(vec![Clause::new(format!("A shared reference to {r} is passed to {p}.")), Clause::new("The reference itself is transferred; the data it points to is not copied.")], StmtKind::SharedRefPassedToCall { place: "r".into(), call: "println!".into() }).with_bullet(true),
        ];
        assert_eq!(consolidate(stmts), vec![
            format!("• {r} is immutably borrowed by {p}; {r} is read-only while the borrow is live. {p} borrows {r} for formatting through an implicit shared reference, so {r} isn't moved. A shared reference to {r} is passed to {p}."),
            format!("• {r} is no longer immutably borrowed. This borrow ends when {p} returns."),
        ]);
    }

    #[test]
    fn small_marks_join_only_a_known_lend_end() {
        let (r, p) = (c("r"), c("println!"));
        let stmts = vec![
            Statement::with_kind(format!("{r} is no longer immutably borrowed."), StmtKind::NoLongerBorrowed { place: "r".into(), mutable: false, call: Some("println!".into()) }).with_bullet(true),
            Statement::with_kind(format!("This borrow ends when {p} returns."), StmtKind::BorrowEndsWhenCallReturns { place: None, call: "println!".into() }).with_bullet(true),
        ];
        assert_eq!(consolidate(stmts), vec![format!("• {r} is no longer immutably borrowed."), format!("• This borrow ends when {p} returns.")]);
    }

    #[test]
    fn repeated_sentence_once_and_unknown_notes_kept() {
        let (a, b, p) = (c("a"), c("b"), c("inspect"));
        let stmts = vec![
            Statement::from_clauses(vec![Clause::new(format!("A shared reference to {a} is passed to {p}.")), Clause::new("The reference itself is transferred; the data it points to is not copied.")], StmtKind::SharedRefPassedToCall { place: "a".into(), call: "inspect".into() }).with_bullet(true),
            Statement::from_clauses(vec![Clause::new(format!("A shared reference to {b} is passed to {p}.")), Clause::new("The reference itself is transferred; the data it points to is not copied.")], StmtKind::SharedRefPassedToCall { place: "b".into(), call: "inspect".into() }).with_bullet(true),
            Statement::plain("Something else.").with_bullet(true),
        ];
        assert_eq!(consolidate(stmts), vec![
            format!("• A shared reference to {a} is passed to {p}. The reference itself is transferred; the data it points to is not copied."),
            format!("• A shared reference to {b} is passed to {p}."),
            "• Something else.".to_owned(),
        ]);
    }

    #[test]
    fn crowded_mark_states_each_role_once() {
        let (t, p, v, some) = (c("third₂"), c("println!"), c("v"), c("Some(third)"));
        let stmts = vec![
            Statement::with_kind(format!("{t} immutably borrows a value."), StmtKind::RefBorrows { holder: "third₂".into(), mutable: false, target_plain: "a value".into(), generic: true }).with_bullet(true),
            Statement::with_kind(format!("{t} is bound to a copyable value."), StmtKind::BoundCopyable { holder: "third₂".into() }).with_bullet(true),
            Statement::plain(format!("Copy from the payload to {t}.")).with_bullet(true).with_qualifier(PathQualifier::arm("Some(third)", some.clone())),
            Statement::with_kind(format!("{t} is immutably borrowed by {p}; {t} is read-only while the borrow is live."), StmtKind::LendTo { place: "third₂".into(), call: Some("println!".into()), through: false }).with_bullet(true),
            Statement::with_kind(format!("{t}'s immutable borrow ends; this is the borrow of {v}."), StmtKind::HolderBorrowEnds { holder: "third₂".into() }).with_bullet(true),
            Statement::with_kind(format!("This is the last use of this reference in {t} on this path."), StmtKind::LastUseIn { holder: "third₂".into(), is_ref: true }).with_bullet(true),
            Statement::with_kind(format!("{t} is no longer immutably borrowed."), StmtKind::NoLongerBorrowed { place: "third₂".into(), mutable: false, call: Some("println!".into()) }).with_bullet(true),
            Statement::with_kind(format!("This borrow ends when {p} returns."), StmtKind::BorrowEndsWhenCallReturns { place: None, call: "println!".into() }).with_bullet(true),
            Statement::with_kind(format!("{t} goes out of scope."), StmtKind::GoesOutOfScope { holder: "third₂".into() }).with_bullet(true),
            Statement::with_kind(format!("{t} is a shared reference to an element of {v}."), StmtKind::RefState { holder: "third₂".into(), mutable: false, target_plain: "an element of v".into(), target_html: format!("an element of {v}"), initially_plain: None, is_caller: false }).with_bullet(true),
        ];
        assert_eq!(consolidate(stmts), vec![
            format!("• {t} immutably borrows a value. {t} is bound to a copyable value. {t} is a shared reference to an element of {v}."),
            format!("• On the {some} path: Copy from the payload to {t}."),
            format!("• {t} is immutably borrowed by {p}; {t} is read-only while the borrow is live."),
            format!("• {t}'s immutable borrow ends; this is the borrow of {v}."),
            format!("• {t} is no longer immutably borrowed. This borrow ends when {p} returns."),
            format!("• This is the last use of this reference in {t} on this path. {t} goes out of scope."),
        ]);
    }

    #[test]
    fn construct_lend_beside_call_lend_keeps_ends_apart() {
        let (v, index, len) = (c("v"), c("index"), c("len"));
        let stmts = vec![
            Statement::with_kind(format!("{v}'s resource is immutably borrowed by the indexing; {v} is read-only while the borrow is live."), StmtKind::LendTo { place: "v".into(), call: None, through: false }).with_bullet(true),
            Statement::with_kind(format!("{v}'s resource is immutably borrowed by {index}; {v} is read-only while the borrow is live."), StmtKind::LendTo { place: "v".into(), call: Some("index".into()), through: false }).with_bullet(true),
            Statement::with_kind(format!("This borrow ends, but another loan of {v} is still live."), StmtKind::AnotherLoanStillLive { place: "v".into() }).with_bullet(true),
            Statement::plain(format!("{v} stays borrowed by the indexing.")).with_bullet(true),
            Statement::with_kind(format!("This borrow ends when {index} returns."), StmtKind::BorrowEndsWhenCallReturns { place: None, call: "index".into() }).with_bullet(true),
            Statement::with_kind(format!("{v}'s resource is no longer immutably borrowed."), StmtKind::NoLongerBorrowed { place: "v".into(), mutable: false, call: Some("len".into()) }).with_bullet(true),
            Statement::with_kind(format!("This borrow ends when {len} returns."), StmtKind::BorrowEndsWhenCallReturns { place: None, call: "len".into() }).with_bullet(true),
        ];
        assert_eq!(consolidate(stmts), vec![
            format!("• {v}'s resource is immutably borrowed by the indexing; {v} is read-only while the borrow is live."),
            format!("• {v}'s resource is immutably borrowed by {index}; {v} is read-only while the borrow is live."),
            format!("• This borrow ends, but another loan of {v} is still live."),
            format!("• {v} stays borrowed by the indexing."),
            format!("• This borrow ends when {index} returns."),
            format!("• {v}'s resource is no longer immutably borrowed."),
            format!("• This borrow ends when {len} returns."),
        ]);
    }

    #[test]
    fn reservation_is_the_same_calls_lend() {
        let (q, put) = (c("q"), c("put"));
        let stmts = vec![
            Statement::with_kind(format!("{q}'s resource is mutably borrowed by {put}; {q} can't be used while the borrow is live."), StmtKind::LendTo { place: "q".into(), call: Some("put".into()), through: false }).with_bullet(true),
            Statement::with_kind(format!("{q} is reserved for a mutable borrow by the call to {put}: until that call starts, {q} can still be read, but not changed or moved."), StmtKind::LendTo { place: "q".into(), call: Some("put".into()), through: false }).with_bullet(true),
            Statement::plain(format!("The mutable borrow of {q} ends.")).with_bullet(true),
            Statement::with_kind(format!("{q}'s resource is no longer mutably borrowed."), StmtKind::NoLongerBorrowed { place: "q".into(), mutable: true, call: Some("put".into()) }).with_bullet(true),
            Statement::with_kind(format!("This borrow ends when {put} returns."), StmtKind::BorrowEndsWhenCallReturns { place: None, call: "put".into() }).with_bullet(true),
        ];
        assert!(consolidate(stmts).contains(&format!("• {q}'s resource is no longer mutably borrowed. This borrow ends when {put} returns.")));
    }

    #[test]
    fn different_qualifiers_are_both_named() {
        let (s, cond) = (c("self"), c("self.width &gt; other.width"));
        let stmts = vec![
            Statement::with_kind(format!("This is the last use of this reference in {s} on this path."), StmtKind::LastUseIn { holder: "self".into(), is_ref: true }).with_bullet(true).with_qualifier(PathQualifier::branch_on("On an outgoing branch", "On an outgoing branch", true)),
            Statement::with_kind(format!("This is the last use of this reference in {s} on this path."), StmtKind::LastUseIn { holder: "self".into(), is_ref: true }).with_bullet(true).with_qualifier(PathQualifier::chain_test(format!("If {cond} is true"), "If self.width > other.width is true".into())),
        ];
        assert_eq!(consolidate(stmts), vec![
            format!("• On an outgoing branch, this is the last use of this reference in {s} on this path."),
            format!("• If {cond} is true: This is the last use of this reference in {s} on this path."),
        ]);
    }
}
