//! Joins the marks of the drawn page to the account and writes both texts.
//! The drawing hands its marks over as a list (`facts::marks`): each says
//! which events it stands for, and which points a line runs between.
use super::*;
use crate::facts::effects::{EffectId, EffectKind, EffectSlot};
use crate::facts::marks::{Column, Cut, End, Mark, MarkKind, Marks, Without};
use super::say::{Rel, Said, When};
use super::ways::Spot;
use crate::facts::{Fact, SegmentPoint};
use std::fmt::Write;

/// Whether a mark's event is this one. `loose`: at the same place of the
/// graph, whichever way on, and of the same kind.
fn matches(e: &Event<'_>, id: &EffectId, loose: bool) -> bool {
    let (mine, its) = (&e.ev.occurrence, &id.occurrence);
    let kind = EffectKind::of(&e.ev.fact);
    if loose { return mine.at == its.at && (kind == id.role || id.role == EffectKind::ValueTransfer); }
    if mine != its || kind != id.role { return false; }
    match (&e.ev.fact, &id.slot) {
        (Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. }, slot) =>
            matches!(slot, EffectSlot::Loan(l) if l.loan == *loan),
        (_, EffectSlot::Operand(_)) => true,
        (_, EffectSlot::Place(p)) => e.ev.place.as_ref() == Some(p),
        _ => false,
    }
}

/// A text's sentences, without their full stops. (`?` belongs to the code.)
fn split(s: &str) -> Vec<&str> { s.trim_end_matches('.').split(". ").collect() }

impl Account<'_, '_> {
    /// Several events' sentences in the order of the graph: what holds on
    /// more ways once, one heading for what shares it.
    fn tell(&self, items: Vec<(&Event<'_>, Said)>, line: usize) -> String {
        let mut groups: Vec<(Said, Vec<&Event<'_>>)> = vec![];
        for (e, s) in items {
            match groups.iter_mut().find(|g| g.0 == s) { Some(g) => g.1.push(e), None => groups.push((s, vec![e])) }
        }
        let mut told: Vec<(String, Said)> = vec![];
        for (s, es) in groups {
            let Some(mut head) = self.heading(&es, line) else { self.unnamed.set(self.unnamed.get() + 1); continue };
            // A borrow from before the loop ends once, not on each pass.
            let mut s = s;
            if let Said::End { when, .. } = &mut s {
                if let When::Case(c) = when.clone() {
                    *when = When::Every;
                    let pass = c.0.starts_with("On ");
                    if head.is_empty() || head == "On each pass, " && pass { head = c.0; }
                    else if head.starts_with("When ") && c.0 == "On the first pass, " { head = format!("{} for the first time, ", head.trim_end_matches(", ")); }
                    else { *when = When::Some; }
                }
            }
            // Loans that end for one reason end in one sentence.
            if let Said::End { because, kind, of, still, when } = &s {
                if let Some((h, Said::End { because: b, kind: k, of: o, still: t, when: u })) = told.last_mut() {
                    if *h == head && b == because && k == kind && u == when { o.extend(of.clone()); t.push_str(still); continue; }
                }
            }
            told.push((head, s));
        }
        let mut out = String::new();
        let mut now = String::new();
        // Our own words change their case; code keeps its own.
        let own = |s: &str| ["The ", "This ", "It ", "Nothing ", "If ", "What ", "You ", "Rust ", "Its ", "On ", "An element ", "A slice ", "A temporary ", "One of "].iter().any(|w| s.starts_with(w));
        let low = |s: &str| if own(s) { format!("{}{}", s[..1].to_lowercase(), &s[1..]) } else { s.to_owned() };
        for (head, s) in told {
            let s = s.text();
            if head.is_empty() {
                if !out.is_empty() { out.push(' '); }
                if now.is_empty() { out.push_str(&s); } else { out.push_str("Either way, "); out.push_str(&low(&s)); }
                now = head;
                continue;
            }
            // All that depends on the test is one sentence with it.
            let s = split(&s).iter().map(|x| low(x)).collect::<Vec<_>>().join("; ");
            if head == now && out.ends_with('.') { out.pop(); out.push_str("; "); out.push_str(&s); }
            else { if !out.is_empty() { out.push(' '); } out.push_str(&head); out.push_str(&s); }
            out.push('.');
            now = head;
        }
        // Two fields leave together: what that means for the whole, once.
        if let Some(i) = out.rfind(" You can’t use ") {
            let tail = out[i..].split_inclusive(". ").next().unwrap_or("").trim_end().to_owned();
            if tail.ends_with(" as a whole after this.") && out.matches(tail.as_str()).count() > 1 {
                let keep = out.rfind(tail.as_str()).unwrap_or(0);
                out = format!("{}{}", out[..keep].replace(tail.as_str(), ""), &out[keep..]);
            }
        }
        out
    }

    /// The events of a column on a row, with their sentences: those of the
    /// row itself, and those a mark names although their row has no mark.
    fn slice<'e>(&'e self, column: &[PlaceId], label: &str, row: usize, named: &dyn Fn(&Event<'_>) -> bool) -> Vec<(&'e Event<'e>, Said)> {
        let mut out: Vec<(&Event<'_>, Rel, Said)> = vec![];
        for e in self.events.iter().filter(|e| e.row == row || e.row < row && matches!(e.ev.fact, Fact::BorrowEnd { .. }) && named(e)) {
            if matches!(e.ev.fact, Fact::Drop { .. } | Fact::ScopeEnd { .. }) && self.gone_before(e) { continue; }
            let rel = e.ev.place.as_ref().and_then(|p| self.rel(column, p));
            let said = match (&e.ev.fact, rel) {
                (Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. }, _) => {
                    // The loan's two sides: its lender and who holds it.
                    let Some(l) = self.loan(*loan) else { continue };
                    let mine = |p: &PlaceId| column.iter().any(|c| c == p || c.contains(p));
                    let holds = if matches!(e.ev.fact, Fact::Borrow { .. }) { l.direct_holders.iter().any(mine) || l.via_call.iter().any(mine) }
                        else { e.ev.loan_holders.iter().any(mine) || e.ev.end_places.iter().any(|p| mine(&p.id())) };
                    let lends = l.lender_place.as_ref().is_some_and(|p| self.rel(column, p).is_some_and(|r| r != Rel::Whole || matches!(e.ev.fact, Fact::Borrow { .. })));
                    if !holds && !lends { continue; }
                    // A copy of a reference concerns only the two that share it.
                    if !lends && self.copied(l).is_some() && !matches!(&e.ev.dest, Some(crate::facts::FactDest::Place(p)) if mine(p)) { continue; }
                    // The loop holds it, not the variable it hands out.
                    if !lends && self.looped(l) { continue; }
                    // The holder's own first value names all it borrows.
                    if !lends && matches!(e.ev.fact, Fact::Borrow { .. }) && !column.iter().any(|c| self.is_ref(c)) { continue; }
                    self.event(e, column, label, Rel::Is).map(|s| (Rel::Is, s))
                }
                (_, Some(r)) => self.event(e, column, label, r).map(|s| (r, s)),
                // The same write, seen from what is written.
                _ => self.written_through(e).filter(|(_, to, _)| to.iter().any(|(q, _)| column.iter().any(|c| q.contains(c) || c.contains(q))))
                    .and_then(|_| self.event(e, e.ev.place.as_slice(), label, Rel::Is)).map(|s| (Rel::Behind, s)),
            };
            if let Some((r, s)) = said { out.push((e, r, s)); }
        }
        // The end of a whole value speaks for its parts.
        let ends = |e: &Event<'_>| matches!(e.ev.fact, Fact::Drop { at_reassign: false, .. } | Fact::ScopeEnd { .. });
        let whole = out.iter().any(|(e, r, _)| ends(e) && *r == Rel::Is);
        let over = out.iter().any(|(e, r, _)| ends(e) && *r == Rel::Whole);
        out.retain(|(e, r, _)| !ends(e) || *r == Rel::Is || !whole && (*r == Rel::Whole || !over));
        out.into_iter().map(|(e, _, s)| (e, s)).collect()
    }
}

impl Account<'_, '_> {
    /// A field whose value is ready before its struct is.
    fn completed(&self, c: &crate::facts::ColumnInfo, line: usize) -> Option<String> {
        let whole = self.events.iter().find(|e| e.row >= line && matches!(e.ev.fact, Fact::Init { .. }) && e.ev.place.as_ref().is_some_and(|p| p.contains(&c.place)))?;
        Some(format!("{} gets its value when {} is complete, on L{}.", self.shown(&c.name), self.shown(c.name.split('.').next()?), self.line(whole.row)?))
    }
    /// A call's result that waits for the value it becomes a part of.
    fn prepared(&self, f: &str, c: &crate::facts::ColumnInfo, line: usize) -> Option<String> {
        let whole = self.events.iter().find(|e| e.row >= line && matches!(e.ev.fact, Fact::Init { .. }) && e.ev.place.as_ref().is_some_and(|p| p.contains(&c.place)))?;
        let from = self.events.iter().filter(|e| e.row == line).map(|e| e.ev.occurrence.at).next().or_else(|| self.body.basic_blocks.indices().map(|b| self.body.terminator_loc(b))
            .find(|l| { use crate::row_space::RowOf; self.tcx.row_of(self.body.source_info(*l).span.source_callsite()).0 == line }))?;
        self.reaches_always(from, &[self.point(whole.ev)]).then(|| self.delivered(f, c))
    }
}

fn cut_point(c: SegmentPoint) -> super::paths::Point {
    match c { SegmentPoint::Before(l) | SegmentPoint::After(l) => (l, None), SegmentPoint::Edge { from, to } => (from, Some(to.block)) }
}

impl<'a> Account<'a, '_> {
    /// A line from a row on starts behind all the row still does, as long
    /// as there is one way on and no later row begins.
    fn behind_row(&self, from: Spot, line: usize, to: usize) -> Spot {
        let mut best = from;
        let mut now = from;
        for _ in 0..400 {
            let at = match now {
                (_, Some(b)) => {
                    // (Where ways meet, the line would stand for the others too.)
                    let ways = self.body.basic_blocks.predecessors()[b].iter().filter(|p| crate::facts::graph::executable(self.body, **p).contains(&b)).count();
                    if ways > 1 { return best; }
                    b.start_location()
                }
                (l, None) => l,
            };
            let mut here = false;
            for e in self.events.iter().filter(|e| self.point(e.ev) == (at, None)) {
                if e.row > line { return best; }
                here |= e.row == line;
            }
            now = if at.statement_index < self.body[at.block].statements.len() { (at.successor_within_block(), None) } else {
                match crate::facts::graph::executable(self.body, at.block)[..] {
                    [one] => (at, Some(one)),
                    // The line goes into a body: it stands for the way in.
                    ref ways => {
                        let into: Vec<_> = ways.iter().filter(|w| self.next_row(w.start_location(), line).is_some_and(|r| r > line && r <= to)).collect();
                        let [one] = into[..] else { return best };
                        best = (at, Some(*one));
                        now = best;
                        continue;
                    }
                }
            };
            if here { best = now; }
        }
        best
    }
    /// The first other row on the straight way on.
    fn next_row(&self, mut at: Location, line: usize) -> Option<usize> {
        for _ in 0..400 {
            if let Some(r) = self.points.iter().find(|(r, l)| **r != line && l.contains(&at)).map(|p| *p.0) { return Some(r); }
            at = if at.statement_index < self.body[at.block].statements.len() { at.successor_within_block() } else {
                let [one] = crate::facts::graph::executable(self.body, at.block)[..] else { return None };
                one.start_location()
            };
        }
        None
    }
    /// The state along a line: read at the last observation of its run that
    /// is not below the line's first row.
    fn along(&self, m: &Mark, line: usize, to: usize, column: &[PlaceId], name: &str) -> (Option<Spot>, Option<&'a State>) {
        let mut best: Option<(usize, rustc_middle::mir::Location, usize, SegmentPoint)> = None;
        for &Cut { at: c, row } in m.path.from.iter().chain(&m.path.on) {
            if row > line { continue; }
            let (at, after) = match c { SegmentPoint::Before(l) => (l, 0), SegmentPoint::After(l) => (l, 1), SegmentPoint::Edge { from, .. } => (from, 2) };
            let key = (row, at, after, c);
            // The later one on the way: what the graph says, not the row.
            let later = best.as_ref().is_none_or(|b| {
                if b.1.block == at.block { return (at.statement_index, after) >= (b.1.statement_index, b.2); }
                match (self.goes_on(cut_point(b.3), at, &[]), self.goes_on(cut_point(c), b.1, &[])) {
                    (true, false) => true, (false, true) => false,
                    // (In a loop: the line's own start comes first in the list.)
                    _ => key.0 > b.0,
                }
            });
            if later { best = Some(key); }
        }
        // (Some samples hold only the columns they were taken for.)
        let sampled = |p: SegmentPoint| self.state_at(p).filter(|s| s.state.contains_key(name));
        let first = rustc_middle::mir::START_BLOCK.start_location();
        // (No observation of its own: only a parameter's first line is sure.)
        if best.is_none() && !(line == self.facts.first_line && column.iter().any(|c| (1..=self.body.arg_count).contains(&c.local.as_usize()))) {
            return (None, None);
        }
        let cut = best.map(|b| b.3).unwrap_or(SegmentPoint::Before(first));
        let near: Spot = match cut {
            SegmentPoint::Before(l) => (l, None),
            SegmentPoint::Edge { from, to } => (from, Some(to.block)),
            SegmentPoint::After(l) if l.statement_index < self.body[l.block].statements.len() => (l.successor_within_block(), None),
            SegmentPoint::After(l) => (l, crate::facts::graph::executable(self.body, l.block).first().copied()),
        };
        let spot = self.behind_row(near, line, to);
        // Walk on to the next sampled point, as long as nothing happens to the column.
        if spot == near { if let Some(s) = sampled(cut) { return (Some(spot), Some(s)); } }
        let mut at = match spot {
            (from, Some(to)) => { if let Some(s) = sampled(SegmentPoint::Edge { from, to: to.start_location() }) { return (Some(spot), Some(s)); } to.start_location() }
            (l, None) => l,
        };
        for _ in 0..200 {
            if let Some(s) = sampled(SegmentPoint::Before(at)) { return (Some(spot), Some(s)); }
            let touched = self.events.iter().any(|e| e.ev.occurrence.at == at && e.ev.place.as_ref().is_some_and(|p| self.rel(column, p).is_some())
                && !matches!(e.ev.fact, Fact::Copy { .. }));
            if touched { break; }
            if let Some(s) = sampled(SegmentPoint::After(at)) { return (Some(spot), Some(s)); }
            if at.statement_index < self.body[at.block].statements.len() { at = at.successor_within_block(); continue; }
            let next = crate::facts::graph::executable(self.body, at.block);
            let [one] = next[..] else { break };
            at = one.start_location();
        }
        let row = self.facts.rows.iter().find(|r| r.line == line).filter(|r| r.arms.is_empty() && r.after.state.contains_key(name));
        (Some(spot), row.map(|r| &r.after))
    }
}

/// Today's text and state of each element, by its id: the trial shows them
/// beside its own text. (Nothing is decided by them.)
fn today(svg: &str) -> Vec<(String, String, String)> {
    let Ok(doc) = roxmltree::Document::parse(svg) else { return vec![] };
    let get = |n: roxmltree::Node<'_, '_>, k: &str| n.attribute(k).unwrap_or("").to_owned();
    doc.descendants().filter(|n| n.has_attribute("data-rv-id")
        && matches!(n.attribute("data-rv-kind"), Some("dot" | "line" | "branch_line" | "arrow" | "call" | "fn" | "bracket")))
        .map(|n| (get(n, "data-rv-id"), get(n, "data-rv-state"), get(n, "data-tooltip-text").replace('\n', " "))).collect()
}

impl Account<'_, '_> {
    /// A dot: what happens to its column on its row. An event that several
    /// dots could tell is told once, by the one that stands for it.
    fn dot(&self, marks: &[Mark], n: usize, column: &Column, line: usize) -> String {
        if self.facts.dead_lines.contains(&line) { return "This line never runs.".into(); }
        let (m, places) = (&marks[n], &column.places[..]);
        let label = self.told(column);
        let names = |i: usize, e: &Event<'_>, loose: bool| marks[i].events.iter().any(|t| matches(e, t, loose));
        let mine: Vec<usize> = (0..marks.len()).filter(|&i| marks[i].kind == MarkKind::Dot && marks[i].column().is_some_and(|c| c.hash == column.hash)).collect();
        let mut items = self.slice(places, label, line, &|e| names(n, e, false));
        let twins: Vec<usize> = mine.iter().copied().filter(|&i| marks[i].rows.map(|r| r.0) == m.rows.map(|r| r.0)).collect();
        let me = twins.iter().position(|&i| i == n);
        items.retain(|(e, _)| {
            if names(n, e, false) { return true; }
            if mine.iter().any(|&i| names(i, e, false)) { return false; }
            twins.iter().position(|&i| names(i, e, true)).unwrap_or(0) == me.unwrap_or(0)
        });
        let text = self.tell(items, line);
        let is_argument = |p: &PlaceId| (1..=self.body.arg_count).contains(&p.local.as_usize()) && p.projection.is_empty();
        if let Some(p) = places.first().filter(|p| is_argument(p) && m.without.contains(&Without::ParameterArrives)) {
            let first = self.parameter(p, label);
            return if text.is_empty() { first } else { format!("{first} {text}") };
        }
        if !text.is_empty() { return text; }
        if m.without.contains(&Without::FieldReady) {
            if let Some(w) = self.facts.columns.iter().find(|c| c.name == label).and_then(|c| self.completed(c, line)) { return w; }
        }
        // A parameter without a destructor has no event of its own at the end.
        if m.without.contains(&Without::ScopeEnds) && matches!(places, [p] if is_argument(p)) {
            return format!("{} goes out of scope.", self.shown(label));
        }
        text
    }

    /// A piece of a line: what can be done with the value along it.
    fn stretch(&self, m: &Mark, column: &Column, line: usize, end: usize) -> String {
        let Some(p) = column.places.first() else { return String::new() };
        let known = self.facts.column(p).filter(|c| c.place == *p);
        let (at, state) = self.along(m, line, end, &column.places, known.map_or(self.told(column), |c| c.name.as_str()));
        if std::env::var_os("RV3_ACCOUNT_WHY").is_some() {
            eprintln!("ACCOUNT {} {line}-{end}: {:?} {:?}, at {at:?}, known {}, state {:?}", self.told(column), m.path, m.state, known.is_some(), state.map(|s| s.state.get(self.told(column))));
        }
        if self.facts.dead_lines.contains(&line) && self.facts.dead_lines.contains(&(line + 1)) { return "This line never runs.".into(); }
        match (state, known, m.state.is_some_and(|s| s.waits)) {
            (Some(st), Some(c), false) => self.state(st, p, &c.name, line, at).unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// An arrow or a call: the events it stands for.
    fn arrow(&self, m: &Mark, line: usize) -> String {
        let label = match &m.on {
            Some(End::Column(c)) => c.label.as_str(),
            Some(End::Function(f)) => f.as_str(),
            Some(End::Caller) => "caller",
            Some(End::Returned) => "return",
            _ => "temp",
        };
        let mut found: Vec<&Event<'_>> = vec![];
        for t in &m.events {
            let exact: Vec<_> = self.events.iter().filter(|e| matches(e, t, false)).collect();
            let near: Vec<_> = if exact.is_empty() { self.events.iter().filter(|e| matches(e, t, true)
                || matches!(&e.ev.dest, Some(crate::facts::FactDest::Call(c)) if t.occurrence.at == *c
                    && matches!(t.slot, EffectSlot::Operand(_)) && EffectKind::of(&e.ev.fact) == t.role)).collect() } else { exact };
            for e in near { if !found.iter().any(|f| std::ptr::eq(*f, e)) { found.push(e); } }
        }
        found.sort_by_key(|e| e.order);
        let one = |e: &Event<'_>| {
            let p = match (&e.ev.place, &e.ev.fact) {
                (Some(p), _) => p.clone(),
                (None, Fact::BorrowEnd { loan, .. }) => self.loan(*loan)?.lender_place.clone()?,
                _ => return None,
            };
            let c = self.facts.column(&p).map_or(label, |c| c.name.as_str());
            self.event(e, &[p], c, Rel::Is)
        };
        let items: Vec<_> = found.into_iter().filter_map(|e| Some((e, one(e)?))).collect();
        let text = self.tell(items, line);
        if !text.is_empty() { return text; }
        let from_call = !self.is_var(label);
        if m.kind == MarkKind::Arrow && from_call && m.on != Some(End::Returned) {
            if m.to == Some(End::Caller) {
                use rustc_middle::mir::{TerminatorKind, RETURN_PLACE};
                let whole = self.body.basic_blocks.iter().any(|b| matches!(&b.terminator().kind, TerminatorKind::Call { destination, func, .. }
                    if destination.local == RETURN_PLACE && func.const_fn_def().is_some_and(|(d, _)| self.tcx.item_name(d).as_str() == label.rsplit("::").next().unwrap_or(label))));
                return if whole { format!("The caller gets what {label} returns.") } else { format!("What {label} returns goes into the value that the caller gets.") };
            }
            if m.to.as_ref().and_then(End::column).is_some_and(|c| c.label.starts_with("(temporary")) { return format!("What {label} returns is a temporary value."); }
        }
        let Some(c) = m.to.as_ref().and_then(End::column).and_then(|to| self.facts.columns.iter().find(|c| to.places.contains(&c.place))) else { return text };
        if m.on == Some(End::Caller) { return self.parameter(&c.place, &c.name); }
        // A result that arrives through a hidden step.
        let items: Vec<_> = self.events.iter().filter(|e| e.row == line && matches!(e.ev.fact, Fact::Init { .. })
            && e.ev.place.as_ref().is_some_and(|p| *p == c.place)).filter_map(|e| Some((e, one(e)?))).collect();
        let text = self.tell(items, line);
        if !text.is_empty() { return text; }
        let items: Vec<_> = self.events.iter().filter(|e| e.row == line && matches!(e.ev.fact, Fact::Borrow { loan, .. }
            if self.loan(loan).is_some_and(|l| self.keeper(l).is_some_and(|k| k.place == c.place)))).filter_map(|e| Some((e, one(e)?))).collect();
        let text = self.tell(items, line);
        if text.is_empty() && from_call { self.prepared(label, c, line).unwrap_or_default() } else { text }
    }

    /// A column's name in the source.
    fn told<'c>(&'c self, column: &'c Column) -> &'c str {
        column.places.first().and_then(|p| self.facts.column(p)).map_or(&column.label, |c| c.name.as_str())
    }
}

/// An element's id without its state and number: `s@L4-5:branch_line/side1`.
fn without_state(id: &str) -> String {
    let Some((head, tail)) = id.rsplit_once(':') else { return id.to_owned() };
    let rest = tail.find('/').map_or("", |i| &tail[i..]);
    format!("{head}{rest}")
}

/// A text for each mark of a list, in its order. `None`: the mark is of a
/// kind the account doesn't tell (a header, a word of the code), or there is
/// nothing to say.
pub(crate) fn texts<'tcx>(
    tcx: TyCtxt<'tcx>, marks: &Marks, bodies: &[rustc_hir::def_id::DefId], facts: &crate::facts::CrateFacts, rows: Option<&crate::row_space::SvgRows>,
) -> Vec<Option<String>> { tell(tcx, marks, bodies, facts, rows).0 }

/// What the account couldn't tell: marks in no function it knows, events
/// without a name, marks with too many paths.
struct Untold { unlinked: usize, unnamed: usize, too_many: usize }

fn tell<'tcx>(
    tcx: TyCtxt<'tcx>, marks: &Marks, bodies: &[rustc_hir::def_id::DefId], facts: &crate::facts::CrateFacts, rows: Option<&crate::row_space::SvgRows>,
) -> (Vec<Option<String>>, Untold) {
    let printed = rows.map(crate::row_space::SvgRows::printed).unwrap_or_default();
    let mut accounts = BTreeMap::new();
    for &id in bodies {
        let (Some(f), Some(local)) = (facts.bodies.iter().find(|f| f.def_id == id), id.as_local()) else { continue };
        let body = &crate::portable::get_body_with_borrowck_facts(tcx, local).body;
        accounts.insert(id.index.as_u32(), Account::new(tcx, body, f, printed.clone()));
    }
    let mut untold = Untold { unlinked: 0, unnamed: 0, too_many: 0 };
    let texts = marks.list.iter().enumerate().map(|(n, m)| {
        if !matches!(m.kind, MarkKind::Dot | MarkKind::Line { .. } | MarkKind::Bracket | MarkKind::Arrow | MarkKind::Call | MarkKind::Function) { return None; }
        let (line, last) = m.rows.map_or((0, 0), |(a, b)| (a.0, b.0));
        let end = if last == line { line + 1 } else { last };
        // (An arrow from a call to the caller names no event: its row is in one function.)
        let owner = m.body.or_else(|| accounts.iter().filter(|(_, a)| (a.facts.first_line..=a.facts.last_line).contains(&line))
            .min_by_key(|(_, a)| a.facts.last_line - a.facts.first_line).map(|(id, _)| *id));
        let Some(a) = owner.and_then(|o| accounts.get(&o)) else { untold.unlinked += 1; return None };
        let gave_up = a.gave_up.get();
        let text = match (m.kind, m.column()) {
            (MarkKind::Dot, Some(c)) => a.dot(&marks.list, n, c, line),
            (MarkKind::Line { .. } | MarkKind::Bracket, Some(c)) => a.stretch(m, c, line, end),
            (MarkKind::Arrow | MarkKind::Call | MarkKind::Function, _) => a.arrow(m, line),
            _ => String::new(),
        };
        if a.gave_up.get() > gave_up { untold.too_many += 1; }
        Some(text).filter(|t| !t.is_empty())
    }).collect();
    untold.unnamed = accounts.values().map(|a| a.unnamed.get()).sum();
    (texts, untold)
}

/// `svg`: the finished page, for today's texts alone. `suffix`: of the
/// file's name.
pub(crate) fn write<'tcx>(
    tcx: TyCtxt<'tcx>, svg: Option<&str>, marks: &Marks, bodies: &[rustc_hir::def_id::DefId], facts: &crate::facts::CrateFacts,
    rows: Option<&crate::row_space::SvgRows>, suffix: &str,
) {
    let Some(mut path) = std::env::var_os("RV3_ACCOUNT_OUT") else { return };
    path.push(suffix);
    let (texts, Untold { unlinked, unnamed, too_many }) = tell(tcx, marks, bodies, facts, rows);
    let mine: BTreeMap<&str, usize> = marks.elements.iter().map(|(id, m)| (id.as_str(), *m)).collect();
    // (Today's text stage gives a few lines another state, and with it
    // another id: those are told by their order.)
    let elements = match svg {
        Some(svg) => today(svg),
        None => marks.elements.iter().map(|(id, _)| (id.clone(), String::new(), String::new())).collect(),
    };
    let mut stateless: BTreeMap<String, (Vec<usize>, Vec<&str>)> = BTreeMap::new();
    for (id, m) in &marks.elements { stateless.entry(without_state(id)).or_default().0.push(*m); }
    for (id, ..) in &elements { stateless.entry(without_state(id)).or_default().1.push(id); }
    let renamed = |id: &str| {
        let (ours, theirs) = stateless.get(&without_state(id))?;
        ours.get(theirs.iter().position(|t| *t == id).filter(|_| ours.len() == theirs.len())?).copied()
    };
    let mut out = String::new();
    let mut missing = vec![];
    for (id, state, text) in &elements {
        let mark = mine.get(id.as_str()).copied().or_else(|| renamed(id));
        if mark.is_none() { missing.push(id.as_str()); }
        let _ = writeln!(out, "## {id} [{state}]\ntoday: {text}\ntrial: {}", mark.and_then(|m| texts[m].as_deref()).unwrap_or(""));
    }
    let _ = writeln!(out, "## summary\nmarks {} unlinked {unlinked} left_out_for_lack_of_a_name {unnamed} marks_with_too_many_paths {too_many}", elements.len());
    // (Drawn by today's text stage, not by the drawing.)
    if !missing.is_empty() { let _ = writeln!(out, "not_in_the_list {} {}", missing.len(), missing.join(" ")); }
    if let Err(e) = std::fs::write(&path, out) { eprintln!("rustviz: cannot write the account: {e}"); }
}
