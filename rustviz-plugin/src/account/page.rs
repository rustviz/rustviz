//! Joins the marks of the drawn page to the account and writes both texts.
//! A mark says which events it stands for (`data-rv-effect`) and which
//! observations a line runs between (`data-rv-from-site`).
use super::*;
use crate::facts::draw_model::sites::{place_token, SiteOrigin};
use crate::facts::draw_model::BodyModel;
use super::say::{Rel, Said, When};
use super::ways::Spot;
use crate::facts::{Fact, SegmentPoint};
use crate::svg_generator::svg_frontend::timeline_panel::single::SingleBody;
use std::fmt::Write;

fn role(f: &Fact) -> &'static str {
    match f {
        Fact::Init { .. } => "Init", Fact::Move { .. } => "Move", Fact::Copy { .. } => "Copy", Fact::Borrow { .. } => "Borrow",
        Fact::BorrowEnd { .. } => "BorrowEnd", Fact::HoldEnd { .. } => "HoldEnd", Fact::Repoint { .. } => "Repoint",
        Fact::Drop { .. } => "Drop", Fact::ScopeEnd { .. } => "ScopeEnd", Fact::TempDrop { .. } => "TempDrop",
    }
}

/// One token of `data-rv-effect`: `{role}@{at}[~{successor}][^{exit}]/{slot}`.
struct Token<'t> { role: &'t str, at: String, slot: &'t str }
fn token(t: &str) -> Option<Token<'_>> {
    let (role, rest) = t.split_once('@')?;
    let (at, slot) = rest.split_once('/')?;
    Some(Token { role, at: at.to_owned(), slot })
}
fn place_in_graph(ev: &Ev) -> String {
    let mut s = format!("{:?}", ev.occurrence.at);
    if let Some(n) = ev.occurrence.successor { s.push_str(&format!("~{n:?}")); }
    if let Some(x) = ev.occurrence.exit { s.push_str(&format!("^{x:?}")); }
    s
}
fn matches(e: &Event<'_>, t: &Token<'_>, loose: bool) -> bool {
    let whole = place_in_graph(e.ev);
    let bare = |s: &str| s.split(['~', '^']).next().unwrap_or(s).to_owned();
    if loose { return bare(&whole) == bare(&t.at) && (role(&e.ev.fact) == t.role || t.role == "ValueTransfer"); }
    if whole != t.at || role(&e.ev.fact) != t.role { return false; }
    match &e.ev.fact {
        Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } =>
            t.slot.strip_prefix("loan").and_then(|s| s.split(':').next()).and_then(|s| s.parse::<usize>().ok()) == Some(*loan),
        _ => e.ev.place.as_ref().is_some_and(|p| place_token(p) == t.slot) || t.slot.starts_with("op"),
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

    fn cut(&self, model: &BodyModel, id: u32, depth: usize) -> Option<SegmentPoint> {
        if depth > 8 { return None; }
        match &model.sites.sites.get(id as usize)?.origin {
            SiteOrigin::Mir { point, .. } | SiteOrigin::Terminal { point, .. } | SiteOrigin::Point { point, .. } => Some(*point),
            SiteOrigin::Control { point, .. } => *point,
            SiteOrigin::Effect { effect, .. } | SiteOrigin::Structural { effect: Some(effect), .. } => {
                let o = &model.effect_ids.get(effect.0 as usize)?.0.occurrence;
                Some(match o.successor { Some(to) => SegmentPoint::Edge { from: o.at, to }, None => SegmentPoint::After(o.at) })
            }
            SiteOrigin::Derived { of: Some(of), .. } => self.cut(model, of.0, depth + 1),
            _ => None,
        }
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

fn sites(n: roxmltree::Node<'_, '_>, key: &str) -> Vec<u32> {
    n.attribute(key).unwrap_or("").split_whitespace().filter_map(|s| s.split_once(':')?.1.parse().ok()).collect()
}
fn cut_point(c: SegmentPoint) -> super::paths::Point {
    match c { SegmentPoint::Before(l) | SegmentPoint::After(l) => (l, None), SegmentPoint::Edge { from, to } => (from, Some(to.block)) }
}
fn c_places(col: Option<&(u32, Vec<PlaceId>)>) -> Vec<PlaceId> { col.map(|c| c.1.clone()).unwrap_or_default() }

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
    fn along(&self, model: &BodyModel, n: roxmltree::Node<'_, '_>, line: usize, to: usize, column: &[PlaceId], name: &str) -> (Option<Spot>, Option<&'a State>) {
        let mut ids = sites(n, "data-rv-from-site");
        ids.extend(sites(n, "data-rv-site"));
        let mut best: Option<(usize, rustc_middle::mir::Location, usize, SegmentPoint)> = None;
        for id in ids {
            let (Some(s), Some(c)) = (model.sites.sites.get(id as usize), self.cut(model, id, 0)) else { continue };
            if s.preferred_row > line { continue; }
            let (at, after) = match c { SegmentPoint::Before(l) => (l, 0), SegmentPoint::After(l) => (l, 1), SegmentPoint::Edge { from, .. } => (from, 2) };
            let key = (s.preferred_row, at, after, c);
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

pub(crate) fn write<'tcx>(
    tcx: TyCtxt<'tcx>, svg: &str, bodies: &[SingleBody], facts: &crate::facts::CrateFacts,
    rows: &BTreeMap<usize, (usize, i64)>, columns: &BTreeMap<u64, (u32, Vec<PlaceId>)>,
) {
    let Some(path) = std::env::var_os("RV3_ACCOUNT_OUT") else { return };
    let Ok(doc) = roxmltree::Document::parse(svg) else { return };
    let printed: BTreeMap<usize, usize> = rows.iter().map(|(s, (l, _))| (*s, *l)).collect();
    let source: BTreeMap<usize, usize> = rows.iter().map(|(s, (l, _))| (*l, *s)).collect();
    let mut accounts = BTreeMap::new();
    for b in bodies {
        let id = b.function.body;
        let (Some(f), Some(local)) = (facts.bodies.iter().find(|f| f.def_id == id), id.as_local()) else { continue };
        let body = &crate::portable::get_body_with_borrowck_facts(tcx, local).body;
        accounts.insert(id.index.as_u32(), (Account::new(tcx, body, f, printed.clone()), &b.model));
    }
    let nodes: Vec<_> = doc.descendants().filter(|n| n.has_attribute("data-rv-id")
        && matches!(n.attribute("data-rv-kind"), Some("dot" | "line" | "branch_line" | "arrow" | "call" | "fn" | "bracket"))).collect();
    let hash = |n: roxmltree::Node<'_, '_>| n.attribute("data-hash").and_then(|h| h.parse::<u64>().ok());
    let mut out = String::new();
    let mut unlinked = 0;
    let mut too_many = 0;
    for n in &nodes {
        let n = *n;
        let today = n.attribute("data-tooltip-text").unwrap_or("");
        let kind = n.attribute("data-rv-kind").unwrap_or("");
        let by_site;
        let mut col = hash(n).and_then(|h| columns.get(&h));
        if col.is_none() && !matches!(kind, "arrow" | "call" | "fn") {
            // (A lane drawn as a group carries no hash, but its sites.)
            by_site = n.attribute("data-rv-from-site").and_then(|s| s.split_whitespace().next()?.split_once(':')).and_then(|(b, i)| {
                let (b, i): (u32, usize) = (b.parse().ok()?, i.parse().ok()?);
                let model = accounts.get(&b)?.1;
                Some((b, model.sites.places.get(model.sites.sites.get(i)?.place.0 as usize)?.typed.clone()))
            });
            col = by_site.as_ref();
        }
        let owner = col.map(|c| c.0).or_else(|| ["data-rv-from-site", "data-rv-to-site", "data-rv-site"].iter()
            .find_map(|k| n.attribute(*k)?.split_whitespace().next()?.split_once(':')?.0.parse().ok()));
        // (An arrow from a call to the caller names no site: its row is in one function.)
        let row = n.attribute("data-rv-line").and_then(|l| l.parse().ok()).and_then(|l: usize| source.get(&l)).copied().unwrap_or(0);
        let owner = owner.or_else(|| accounts.iter().filter(|(_, (a, _))| (a.facts.first_line..=a.facts.last_line).contains(&row))
            .min_by_key(|(_, (a, _))| a.facts.last_line - a.facts.first_line).map(|(id, _)| *id));
        let label = n.attribute("data-rv-label").or(n.attribute("data-rv-var")).unwrap_or("");
        let line = n.attribute("data-rv-line").and_then(|l| l.parse().ok()).and_then(|l: usize| source.get(&l)).copied().unwrap_or(0);
        let end = n.attribute("data-rv-line-end").and_then(|l| l.parse().ok()).and_then(|l: usize| source.get(&l)).copied().unwrap_or(line + 1);
        let mut text = String::new();
        if let Some((a, model)) = owner.and_then(|o| accounts.get(&o)) {
            let label = col.and_then(|(_, ps)| ps.first()).and_then(|p| a.facts.column(p)).map_or(label, |c| c.name.as_str());
            let tokens: Vec<Token<'_>> = n.attribute("data-rv-effect").unwrap_or("").split_whitespace().filter_map(token).collect();
            let gave_up = a.gave_up.get();
            match kind {
                "dot" => if let Some((_, places)) = col {
                    let names = |m: &roxmltree::Node<'_, '_>, e: &Event<'_>, loose: bool| m.attribute("data-rv-effect").unwrap_or("")
                        .split_whitespace().filter_map(token).any(|t| matches(e, &t, loose));
                    let mine: Vec<_> = nodes.iter().filter(|m| m.attribute("data-rv-kind") == Some("dot") && hash(**m) == hash(n)).collect();
                    let mut items = a.slice(places, label, line, &|e| names(&n, e, false));
                    // Each event once, on the dot that names it.
                    let twins: Vec<_> = mine.iter().filter(|m| m.attribute("data-rv-line") == n.attribute("data-rv-line")).collect();
                    let me = twins.iter().position(|m| ***m == n);
                    items.retain(|(e, _)| {
                        if names(&n, e, false) { return true; }
                        if mine.iter().any(|m| names(m, e, false)) { return false; }
                        twins.iter().position(|m| names(m, e, true)).unwrap_or(0) == me.unwrap_or(0)
                    });
                    if a.facts.dead_lines.contains(&line) { text = "This line never runs.".into(); }
                    else {
                        text = a.tell(items, line);
                        let argument = places.first().filter(|p| (1..=a.body.arg_count).contains(&p.local.as_usize()) && p.projection.is_empty());
                        if let Some(p) = argument.filter(|_| n.attribute("data-rv-origin").is_some_and(|o| o.contains("argument"))) {
                            let first = a.parameter(p, label);
                            text = if text.is_empty() { first } else { format!("{first} {text}") };
                        }
                        if text.is_empty() && n.attribute("data-rv-event").is_some_and(|v| v.contains("field_prepared")) {
                            if let Some(w) = a.facts.columns.iter().find(|c| c.name == label).and_then(|c| a.completed(c, line)) { text = w; }
                        }
                        // A parameter without a destructor has no event of its own at the end.
                        if text.is_empty() && places.len() == 1 && places[0].projection.is_empty() && n.attribute("data-rv-event").is_some_and(|v| v.contains("go_out_of_scope"))
                            && (1..=a.body.arg_count).contains(&places[0].local.as_usize()) {
                            text = format!("{} goes out of scope.", a.shown(label));
                        }
                    }
                },
                "line" | "branch_line" | "bracket" => if let Some(p) = col.and_then(|c| c.1.first()) {
                    let column = a.facts.column(p).filter(|c| c.place == *p);
                    let name = column.map_or(label, |c| c.name.as_str());
                    let (at, state) = a.along(model, n, line, end, &c_places(col), name);
                    let gray = n.attribute("data-rv-state").is_some_and(|s| s.contains("_gray"));
                    if a.facts.dead_lines.contains(&line) && a.facts.dead_lines.contains(&(line + 1)) { text = "This line never runs.".into(); }
                    else if let (Some(st), Some(c), false) = (state, column, gray) { text = a.state(st, p, &c.name, line, at).unwrap_or_default(); }
                },
                _ => {
                    let mut found: Vec<&Event<'_>> = vec![];
                    for t in &tokens {
                        let exact: Vec<_> = a.events.iter().filter(|e| matches(e, t, false)).collect();
                        let near: Vec<_> = if exact.is_empty() { a.events.iter().filter(|e| matches(e, t, true)
                            || matches!(&e.ev.dest, Some(crate::facts::FactDest::Call(c)) if t.at.starts_with(&format!("{c:?}")) && t.slot.starts_with("op") && role(&e.ev.fact) == t.role)).collect() } else { exact };
                        for e in near { if !found.iter().any(|f| std::ptr::eq(*f, e)) { found.push(e); } }
                    }
                    found.sort_by_key(|e| e.order);
                    let one = |e: &Event<'_>| {
                        let p = match (&e.ev.place, &e.ev.fact) {
                            (Some(p), _) => p.clone(),
                            (None, Fact::BorrowEnd { loan, .. }) => a.loan(*loan)?.lender_place.clone()?,
                            _ => return None,
                        };
                        let c = a.facts.column(&p).map_or(label, |c| c.name.as_str());
                        a.event(e, &[p], c, Rel::Is)
                    };
                    let items: Vec<_> = found.into_iter().filter_map(|e| Some((e, one(e)?))).collect();
                    text = a.tell(items, line);
                    let to = n.attribute("data-rv-to-label").or(n.attribute("data-rv-to")).unwrap_or("");
                    if text.is_empty() && kind == "arrow" && !a.is_var(label) && label != "return" {
                        if to == "caller" { 
                            use rustc_middle::mir::{TerminatorKind, RETURN_PLACE};
                            let whole = a.body.basic_blocks.iter().any(|b| matches!(&b.terminator().kind, TerminatorKind::Call { destination, func, .. }
                                if destination.local == RETURN_PLACE && func.const_fn_def().is_some_and(|(d, _)| a.tcx.item_name(d).as_str() == label.rsplit("::").next().unwrap_or(label))));
                            text = if whole { format!("The caller gets what {label} returns.") } else { format!("What {label} returns goes into the value that the caller gets.") }; }
                        else if to.starts_with("(temporary") { text = format!("What {label} returns is a temporary value."); }
                    }
                    let target = a.facts.columns.iter().find(|c| c.name == to);
                    if let Some(c) = target.filter(|_| text.is_empty()) {
                        if label == "caller" { text = a.parameter(&c.place, &c.name); }
                        else {
                            // A result that arrives through a hidden step.
                            let items: Vec<_> = a.events.iter().filter(|e| e.row == line && matches!(e.ev.fact, Fact::Init { .. })
                                && e.ev.place.as_ref().is_some_and(|p| *p == c.place)).filter_map(|e| Some((e, one(e)?))).collect();
                            text = a.tell(items, line);
                            if text.is_empty() {
                                let items: Vec<_> = a.events.iter().filter(|e| e.row == line && matches!(e.ev.fact, Fact::Borrow { loan, .. }
                                    if a.loan(loan).is_some_and(|l| a.keeper(l).is_some_and(|k| k.place == c.place)))).filter_map(|e| Some((e, one(e)?))).collect();
                                text = a.tell(items, line);
                            }
                            if text.is_empty() && !a.is_var(label) { text = a.prepared(label, c, line).unwrap_or_default(); }
                        }
                    }
                }
            }
            if a.gave_up.get() > gave_up { too_many += 1; }
        } else { unlinked += 1; }
        let state = n.attribute("data-rv-state").unwrap_or("");
        let _ = writeln!(out, "## {} [{state}]\ntoday: {}\ntrial: {}", n.attribute("data-rv-id").unwrap_or(""), today.replace('\n', " "), text);
    }
    let unnamed: usize = accounts.values().map(|a| a.0.unnamed.get()).sum();
    let _ = writeln!(out, "## summary\nmarks {} unlinked {unlinked} left_out_for_lack_of_a_name {unnamed} marks_with_too_many_paths {too_many}", nodes.len());
    if let Err(e) = std::fs::write(&path, out) { eprintln!("rustviz: cannot write the account: {e}"); }
}
