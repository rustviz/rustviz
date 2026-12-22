//! Joins the marks of the drawn page to the account and writes both texts.
//! A mark says which events it stands for (`data-rv-effect`) and which
//! observations a line runs between (`data-rv-from-site`).
use super::*;
use crate::facts::draw_model::sites::{place_token, SiteOrigin};
use crate::facts::draw_model::BodyModel;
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

impl Account<'_, '_> {
    /// Several events' sentences in the order of the graph: what holds on
    /// more ways once, one heading for what shares it.
    fn tell(&self, items: Vec<(&Event<'_>, String)>) -> String {
        let mut groups: Vec<(String, Vec<&Event<'_>>)> = vec![];
        for (e, s) in items {
            match groups.iter_mut().find(|g| g.0 == s) { Some(g) => g.1.push(e), None => groups.push((s, vec![e])) }
        }
        let mut out = String::new();
        let mut now = String::new();
        for (s, es) in groups {
            let first = es[0];
            let at = first.ev.occurrence.exit.unwrap_or(first.ev.occurrence.at);
            let Some(head) = self.heading(es.iter().map(|e| e.path.clone()).collect(), first.row, at) else {
                self.unnamed.set(self.unnamed.get() + 1);
                continue;
            };
            if !out.is_empty() { out.push(' '); }
            if head == now { out.push_str(&s); continue; }
            if head.is_empty() { out.push_str("Either way, "); } else { out.push_str(&head); }
            // Code keeps its own case; only our own words change it.
            let own = ["The ", "This ", "It ", "Calling "].iter().any(|w| s.starts_with(w));
            if own { out.push_str(&s[..1].to_lowercase()); out.push_str(&s[1..]); } else { out.push_str(&s); }
            now = head;
        }
        out
    }

    /// Everything on this row that touches the column, with its sentence.
    fn slice<'e>(&'e self, column: &[PlaceId], label: &str, row: usize) -> Vec<(&'e Event<'e>, String)> {
        let mut out = vec![];
        for e in self.events.iter().filter(|e| e.row == row) {
            let mut said = None;
            if let Some(rel) = e.ev.place.as_ref().and_then(|p| self.rel(column, p)) {
                said = self.event(e, column, label, rel);
            } else if let Some((r, to)) = self.written_through(e) {
                // The same write, seen from what is written.
                if to.iter().any(|(q, _)| column.iter().any(|c| q.contains(c) || c.contains(q))) {
                    let names: Vec<_> = to.iter().map(|(_, w)| w.as_str()).collect();
                    said = Some(format!("This line changes {} through {r}.", names.join(" or ")));
                }
            }
            if said.is_none() {
                match &e.ev.fact {
                    // The loan's two sides: its lender and who holds it.
                    Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } => {
                        let Some(l) = self.loan(*loan) else { continue };
                        let mine = |p: &PlaceId| column.iter().any(|c| c == p || c.contains(p));
                        let holds = if matches!(e.ev.fact, Fact::Borrow { .. }) { l.direct_holders.iter().any(mine) || l.via_call.iter().any(mine) }
                            else { e.ev.loan_holders.iter().any(mine) || e.ev.end_places.iter().any(|p| mine(&p.id())) };
                        let lends = l.lender_place.as_ref().is_some_and(|p| self.rel(column, p).is_some_and(|r| r != say::Rel::Behind));
                        if holds || lends { said = self.event(e, column, label, say::Rel::Is); }
                    }
                    _ => {}
                }
            }
            if let Some(s) = said { out.push((e, s)); }
        }
        out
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

fn site(n: roxmltree::Node<'_, '_>, key: &str) -> Option<u32> {
    n.attribute(key)?.split_whitespace().next()?.split_once(':')?.1.parse().ok()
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
    for n in &nodes {
        let n = *n;
        let today = n.attribute("data-tooltip-text").unwrap_or("");
        let kind = n.attribute("data-rv-kind").unwrap_or("");
        let col = hash(n).and_then(|h| columns.get(&h));
        let owner = col.map(|c| c.0).or_else(|| ["data-rv-from-site", "data-rv-to-site", "data-rv-site"].iter()
            .find_map(|k| n.attribute(*k)?.split_whitespace().next()?.split_once(':')?.0.parse().ok()));
        let label = n.attribute("data-rv-label").or(n.attribute("data-rv-var")).unwrap_or("");
        let line = n.attribute("data-rv-line").and_then(|l| l.parse().ok()).and_then(|l: usize| source.get(&l)).copied().unwrap_or(0);
        let mut text = String::new();
        if let Some((a, model)) = owner.and_then(|o| accounts.get(&o)) {
            let label = col.and_then(|(_, ps)| ps.first()).and_then(|p| a.facts.column(p)).map_or(label, |c| c.name.as_str());
            let tokens: Vec<Token<'_>> = n.attribute("data-rv-effect").unwrap_or("").split_whitespace().filter_map(token).collect();
            match kind {
                "dot" => if let Some((_, places)) = col {
                    let mut items = a.slice(places, label, line);
                    // Several dots of one column on the row: each event once,
                    // on the dot that names it.
                    let twins: Vec<_> = nodes.iter().filter(|m| m.attribute("data-rv-kind") == Some("dot") && hash(**m) == hash(n)
                        && m.attribute("data-rv-line") == n.attribute("data-rv-line")).collect();
                    if twins.len() > 1 {
                        let named = |m: &roxmltree::Node<'_, '_>, e: &Event<'_>, loose: bool| m.attribute("data-rv-effect").unwrap_or("")
                            .split_whitespace().filter_map(token).any(|t| matches(e, &t, loose));
                        let me = twins.iter().position(|m| **m == n);
                        items.retain(|(e, _)| {
                            let home = twins.iter().position(|m| named(m, e, false)).or_else(|| twins.iter().position(|m| named(m, e, true)));
                            home.unwrap_or(0) == me.unwrap_or(0)
                        });
                    }
                    if a.facts.dead_lines.contains(&line) { text = "This line never runs.".into(); }
                    else {
                        text = a.tell(items);
                        let argument = places.first().filter(|p| (1..=a.body.arg_count).contains(&p.local.as_usize()) && p.projection.is_empty());
                        if let Some(p) = argument.filter(|_| n.attribute("data-rv-origin").is_some_and(|o| o.contains("argument"))) {
                            let first = a.parameter(p, label);
                            text = if text.is_empty() { first } else { format!("{first} {text}") };
                        }
                    }
                },
                "line" | "branch_line" | "bracket" => if let Some(p) = col.and_then(|c| c.1.first()) {
                    let column = a.facts.column(p).filter(|c| c.place == *p);
                    let state = site(n, "data-rv-from-site").and_then(|s| a.cut(model, s, 0)).and_then(|c| a.state_at(c).or_else(|| match c {
                        SegmentPoint::Edge { to, .. } => a.state_at(SegmentPoint::Before(to)),
                        SegmentPoint::After(l) => a.state_at(SegmentPoint::Before(l.successor_within_block())),
                        _ => None,
                    })).or_else(|| a.facts.rows.iter().find(|r| r.line == line && r.arms.is_empty()).map(|r| &r.after));
                    if a.facts.dead_lines.contains(&line) && a.facts.dead_lines.contains(&(line + 1)) { text = "This line never runs.".into(); }
                    else if let (Some(st), Some(c)) = (state, column) { text = a.state(st, p, &c.name, line).unwrap_or_default(); }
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
                    let items: Vec<_> = found.into_iter().filter_map(|e| {
                        let p = e.ev.place.clone()?;
                        let c = a.facts.column(&p).map_or(label, |c| c.name.as_str());
                        Some((e, a.event(e, &[p], c, say::Rel::Is)?))
                    }).collect();
                    text = a.tell(items);
                }
            }
        } else { unlinked += 1; }
        let state = n.attribute("data-rv-state").unwrap_or("");
        let _ = writeln!(out, "## {} [{state}]\ntoday: {}\ntrial: {}", n.attribute("data-rv-id").unwrap_or(""), today.replace('\n', " "), text);
    }
    let unnamed: usize = accounts.values().map(|a| a.0.unnamed.get()).sum();
    let _ = writeln!(out, "## summary\nmarks {} unlinked {unlinked} left_out_for_lack_of_a_name {unnamed}", nodes.len());
    if let Err(e) = std::fs::write(&path, out) { eprintln!("rustviz: cannot write the account: {e}"); }
}
