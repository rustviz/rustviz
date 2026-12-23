//! Arrows, call signs, names and ticks: are they whole, does one hide or
//! touch another, and does every value that goes somewhere have one?

use super::read::{far, gap, off, pieces, Arrow, Page, Said, Sign, Xy};
use super::{found, Found, Program, Rule};
use std::collections::{BTreeMap, BTreeSet};

/// An arrow's end stands this close to the middle of its dot.
pub const AT_DOT: f64 = 9.0;

pub const RULES: &[Rule] = &[
    Rule { name: "arrow-end-loose", says: "an arrow starts or ends at no dot and no call sign", look: arrow_end_loose },
    Rule { name: "arrow-through-dot", says: "an arrow runs through a dot it has nothing to do with", look: arrow_through_dot },
    Rule { name: "arrow-over-sign", says: "an arrow runs over a call sign", look: arrow_over_sign },
    Rule { name: "arrow-along-line", says: "an arrow runs along a column's line", look: arrow_along_line },
    Rule { name: "arrow-in-later-row", says: "an arrow's bend reaches down to a row that isn't its own", look: arrow_in_later_row },
    Rule { name: "arrows-on-one-shaft", says: "two arrows run on one shaft", look: arrows_on_one_shaft },
    Rule { name: "arrows-read-as-one", says: "one arrow goes on where another ends, with nothing between them", look: arrows_read_as_one },
    Rule { name: "tick-in-the-way", says: "a tick touches an arrow, a call sign or another column", look: tick_in_the_way },
    Rule { name: "sign-covered", says: "a call sign lies on a line, a dot, a bracket or another sign", look: sign_covered },
    Rule { name: "names-overlap", says: "a column's name touches another name or a call sign", look: names_overlap },
    Rule { name: "move-unsaid", says: "a value moves away, and no arrow or call sign says where", look: |p| nothing_said(p, MOVES) },
    Rule { name: "borrow-unsaid", says: "a value is lent, and no arrow or call sign says to whom", look: |p| nothing_said(p, BORROWS) },
];

/// `a` on the page, away from the shape's own edge.
fn ink(s: &Sign) -> super::read::Area { if s.beside { s.area.shrunk(2.0, 3.0) } else { s.area.shrunk(1.0, 2.0) } }

fn ends(a: &Arrow) -> Vec<Xy> { std::iter::once(a.tail()).chain(a.tips.iter().copied()).collect() }

/// The arrow ends at the sign: at its height, or right above or below it.
fn at_sign(s: &Sign, p: Xy) -> bool {
    let (a, m) = (&s.area, s.area.middle());
    a.off((p, p)) < 9.0 && ((p.1 - m.1).abs() <= 7.0 || (a.left - 2.0..=a.right + 2.0).contains(&p.0))
}

/// A dot or a call sign is there.
pub fn held(page: &Page, e: Xy) -> bool { page.dots.iter().any(|d| far(d.at, e) <= AT_DOT) || page.signs.iter().any(|s| at_sign(s, e)) }

fn arrow_end_loose(p: &Program) -> Vec<Found> {
    let page = &p.page;
    page.arrows.iter().flat_map(|a| {
        // (To and from the caller, an arrow leaves the figure.)
        let caller = a.said.id.contains("caller");
        ends(a).into_iter().enumerate().filter(move |(_, e)| !caller && !held(page, *e))
            .map(|(i, e)| found(&a.said.id, format!("its {} at {e:?}", if i == 0 { "tail" } else { "tip" }))).collect::<Vec<_>>()
    }).collect()
}

fn arrow_through_dot(p: &Program) -> Vec<Found> {
    p.page.arrows.iter().flat_map(|a| {
        let own = ends(a);
        p.page.dots.iter().filter(move |d| own.iter().all(|e| far(*e, d.at) >= 12.0)).filter(|d| a.shaft.iter().any(|s| off(d.at, *s) < 6.5))
            .map(|d| found(&a.said.id, format!("through {}", d.said.id))).collect::<Vec<_>>()
    }).collect()
}

fn arrow_over_sign(p: &Program) -> Vec<Found> {
    p.page.arrows.iter().flat_map(|a| {
        let own = ends(a);
        p.page.signs.iter().filter(|s| if s.beside { a.shaft.iter().any(|x| ink(s).off(*x) < 2.0) } else {
            own.iter().all(|e| far(*e, s.area.middle()) >= 12.0) && a.shaft.iter().any(|x| off(s.area.middle(), *x) < 8.0)
        }).map(|s| found(&a.said.id, format!("over {}", s.said.id))).collect::<Vec<_>>()
    }).collect()
}

fn part(s: (Xy, Xy), f: f64) -> Xy { (s.0.0 + (s.1.0 - s.0.0) * f, s.0.1 + (s.1.1 - s.0.1) * f) }

fn arrow_along_line(p: &Program) -> Vec<Found> {
    // (One that merely crosses it at 30 degrees is this close for 14 px.)
    const CLOSE: f64 = 3.5;
    let along = |s: (Xy, Xy), t: (Xy, Xy)| (0..=16).filter(|k| off(part(s, f64::from(*k) / 16.0), t) < CLOSE).count() as f64 / 16.0 * far(s.0, s.1);
    p.page.arrows.iter().filter_map(|a| {
        let s = p.page.strokes.iter().find(|s| a.shaft.iter().filter(|x| (x.0.1 - x.1.1).abs() >= 1.0)
            .any(|x| pieces(&s.points).filter(|y| gap(*x, *y) < CLOSE).any(|y| along(*x, y) > 4.0 * CLOSE)))?;
        Some(found(&a.said.id, format!("along {}", s.said.id)))
    }).collect()
}

fn arrow_in_later_row(p: &Program) -> Vec<Found> {
    let page = &p.page;
    page.arrows.iter().filter_map(|a| {
        let end = ends(a).iter().map(|e| e.1).fold(f64::MIN, f64::max);
        let low = a.shaft.iter().flat_map(|s| [s.0.1, s.1.1]).fold(f64::MIN, f64::max);
        // (Half a row is between a row's middle and the space below it. An
        // empty row of the program is such a space too.)
        let (row, y) = page.rows.iter().find(|(row, y)| **y > end + 15.0 && !p.text(**row).is_empty())?;
        (low > y - 8.0).then(|| found(&a.said.id, format!("down to {low:.0}, row {row} is at {y}")))
    }).collect()
}

/// How long two level or two upright pieces run side by side.
fn beside(s: (Xy, Xy), t: (Xy, Xy)) -> f64 {
    let turned = |s: (Xy, Xy)| ((s.0.1, s.0.0), (s.1.1, s.1.0));
    let level = |s: (Xy, Xy)| (s.0.1 - s.1.1).abs() < 0.6;
    let shared = |s: (Xy, Xy), t: (Xy, Xy)| if level(s) && level(t) && (s.0.1 - t.0.1).abs() < 4.5 {
        s.0.0.max(s.1.0).min(t.0.0.max(t.1.0)) - s.0.0.min(s.1.0).max(t.0.0.min(t.1.0)) } else { 0.0 };
    shared(s, t).max(shared(turned(s), turned(t)))
}

fn pairs(page: &Page) -> impl Iterator<Item = (&Arrow, &Arrow)> {
    page.arrows.iter().enumerate().flat_map(move |(i, a)| page.arrows[i + 1..].iter().map(move |b| (a, b)))
}

fn arrows_on_one_shaft(p: &Program) -> Vec<Found> {
    pairs(&p.page).filter_map(|(a, b)| {
        let long = a.shaft.iter().flat_map(|s| b.shaft.iter().map(move |t| beside(*s, *t))).fold(0.0, f64::max);
        // (A value the caller gives and gets back on one row.)
        let caller = |a: &Arrow| a.said.id.contains("caller");
        let mark = if caller(a) && caller(b) && a.said.line == b.said.line { "from the caller and back" } else { &a.said.id };
        (long > 8.0).then(|| found(mark, format!("{long:.0} px on {}", b.said.id)))
    }).collect()
}

fn arrows_read_as_one(p: &Program) -> Vec<Found> {
    let page = &p.page;
    let goes_on = |a: &Arrow, b: &Arrow| {
        let (Some(last), Some(first)) = (a.shaft.last(), b.shaft.first()) else { return false };
        a.tips.iter().any(|tip| {
            let (t, m) = (first.0, ((tip.0 + first.0.0) / 2.0, (tip.1 + first.0.1) / 2.0));
            far(*tip, t) < 13.0 && [last.0.1 - last.1.1, first.0.1 - first.1.1, last.0.1 - first.0.1].iter().all(|d| d.abs() < 1.0)
                && (last.1.0 - last.0.0) * (first.1.0 - first.0.0) > 0.0
                && !page.dots.iter().any(|d| far(d.at, m) < AT_DOT) && !page.signs.iter().any(|s| s.area.off((*tip, t)) < 1.0)
        })
    };
    pairs(page).flat_map(|(a, b)| [(a, b), (b, a)]).filter(|(a, b)| goes_on(a, b)).map(|(a, b)| found(&a.said.id, format!("goes on as {}", b.said.id))).collect()
}

fn tick_in_the_way(p: &Program) -> Vec<Found> {
    let page = &p.page;
    let mut out = Vec::new();
    for t in &page.ticks {
        let mut hit = |what: &str| out.push(found(super::shape::column(p, t.hash), format!("its tick at {:?} touches {what}", t.from)));
        let s = (t.from, t.to);
        for a in page.arrows.iter().filter(|a| ends(a).iter().all(|e| far(*e, t.from) >= AT_DOT)) {
            if a.shaft.iter().any(|x| gap(s, *x) < 2.5) { hit(&a.said.id) }
        }
        // (An arrow that uses this very dot leaves on the other side.)
        for a in page.arrows.iter().filter(|a| ends(a).iter().any(|e| far(*e, t.from) < AT_DOT)) {
            if a.shaft.iter().any(|x| off(t.to, *x) < 2.5) { hit(&a.said.id) }
        }
        for g in page.signs.iter().filter(|g| (g.beside || far(g.area.middle(), t.from) >= AT_DOT) && ink(g).off(s) < 1.0) { hit(&g.said.id) }
        for l in page.strokes.iter().filter(|l| l.said.hash != t.hash) { if pieces(&l.points).any(|x| gap(s, x) < 2.0) { hit(&l.said.id) } }
    }
    out
}

fn sign_covered(p: &Program) -> Vec<Found> {
    let page = &p.page;
    let mut out = Vec::new();
    for (i, s) in page.signs.iter().enumerate() {
        for o in &page.signs[i + 1..] {
            let (w, h) = s.area.shares(&o.area);
            if w > 4.0 && h > 6.0 { out.push(found(&s.said.id, format!("on {}", o.said.id))); }
        }
        // (A sign on a column has its line behind it.)
        if !s.beside { continue }
        let area = ink(s);
        let on: Vec<&Said> = page.strokes.iter().filter(|l| pieces(&l.points).any(|x| area.off(x) < 1.0)).map(|l| &l.said)
            .chain(page.dots.iter().filter(|d| s.area.shrunk(-3.0, 0.0).has(d.at)).map(|d| &d.said))
            .chain(page.brackets.iter().filter(|b| pieces(&b.points).any(|x| area.off(x) < 1.0)).map(|b| &b.said)).collect();
        out.extend(on.into_iter().map(|o| found(&s.said.id, format!("on {}", o.id))));
    }
    out
}

fn names_overlap(p: &Program) -> Vec<Found> {
    let page = &p.page;
    let mut out = Vec::new();
    for (i, h) in page.headers.iter().enumerate() {
        let others = page.headers[i + 1..].iter().map(|o| (&o.said.id, o.area)).chain(page.signs.iter().map(|s| (&s.said.id, ink(s))));
        for (id, area) in others {
            let (w, t) = h.area.shares(&area);
            if w > 0.0 && t > 2.0 { out.push(found(&h.said.id, format!("touches {id}"))); }
        }
    }
    out
}

const MOVES: &[&str] = &["move"];
const BORROWS: &[&str] = &["borrow", "static_lend", "mutable_lend", "static_borrow", "mutable_borrow"];

/// The rows and variables that an arrow or a call sign is at.
pub fn told(p: &Program) -> BTreeSet<(usize, Variable)> {
    let page = &p.page;
    let said: Vec<Xy> = page.arrows.iter().flat_map(ends).collect();
    let calls: BTreeSet<(u64, usize)> = page.signs.iter().filter(|s| !s.beside).map(|s| (s.said.hash, s.said.line)).collect();
    page.dots.iter().filter(|d| calls.contains(&(d.said.hash, d.said.line)) || said.iter().any(|e| far(*e, d.at) < AT_DOT + 0.5))
        .map(|d| (d.said.line, variable(p, d.said.hash))).collect()
}

/// A variable with all of its parts: its function and its number there.
pub type Variable = (u64, usize);
pub fn variable(p: &Program, hash: u64) -> Variable {
    p.list.columns.get(&hash).and_then(|c| Some((c.body?, c.places.first()?.local))).unwrap_or((u64::MAX, hash as usize))
}

/// Rows on which a variable's dots tell one of `events`, and no arrow or
/// call sign is at any dot of the variable or its parts, nor where the value
/// comes to its new variable (a name in an arm is on the arm's row). With a
/// dot, and where the value goes.
fn unsaid<'a>(p: &'a Program, events: &[&str]) -> BTreeMap<(usize, Variable), (&'a Said, &'static str)> {
    let told = told(p);
    let mut asks: BTreeMap<(usize, Variable), &Said> = BTreeMap::new();
    for d in p.page.dots.iter().filter(|d| !d.said.pale && events.iter().any(|e| d.said.is(e))) { asks.entry((d.said.line, variable(p, d.said.hash))).or_insert(&d.said); }
    let drawn: BTreeSet<(Variable, Variable, usize)> = p.page.arrows.iter().filter_map(|a| { let m = p.mark(&a.said.id)?; Some((variable(p, m.on?), variable(p, m.to?), a.said.line)) }).collect();
    asks.into_iter().filter(|(k, _)| !told.contains(k)).filter_map(|(k, s)| {
        let body = p.body(k.1.0);
        let goes: Vec<_> = p.mark(&s.id).into_iter().flat_map(|m| &m.events).filter_map(|e| Some(super::events::goes_to(p, body?, e.at, k.1.1))).collect();
        let arrives = goes.iter().flat_map(|g| &g.1).any(|(to, at)| body.is_some_and(|b| b.may_stand_on(*at).iter().any(|r| drawn.contains(&(k.1, variable(p, *to), *r)))));
        (!arrives).then(|| (k, (s, goes.iter().find_map(|g| g.0).unwrap_or("nowhere"))))
    }).collect()
}

/// Where a value moves or is lent, and nothing at all is said of it.
pub fn says_nothing(p: &Program) -> BTreeSet<(usize, Variable)> {
    unsaid(p, MOVES).into_keys().chain(unsaid(p, BORROWS).into_keys()).collect()
}

/// Named by where the value goes.
fn nothing_said(p: &Program, events: &[&str]) -> Vec<Found> {
    unsaid(p, events).into_iter().filter(|(k, (s, to))| !needs_none(p, events, *k, s, to)).map(|((line, (body, local)), (s, to))| {
        let named = p.body(body).is_none_or(|b| b.is_named(local));
        found(if named { to.to_owned() } else { format!("a temporary, {to}") }, format!("{}: {}", s.id, p.text(line)))
    }).collect()
}

/// (What goes to no variable, no call and no caller, as in `let _ = &x`, has
/// its dot and the dot's text: there is nothing an arrow could lead to. A value
/// without a name is lent to calls all over: no sign for that.)
fn needs_none(p: &Program, events: &[&str], (_, (body, local)): (usize, Variable), s: &Said, to: &str) -> bool {
    !s.text.is_empty() && (to == "nowhere" || events == BORROWS && to == "into a call" && p.body(body).is_some_and(|b| !b.is_named(local)))
}
/// Whether a dot would be missed without its arrows and signs.
pub fn would_miss(p: &Program, d: &super::read::Dot, events: &[&str]) -> bool {
    let (Some(m), key) = (p.mark(&d.said.id), variable(p, d.said.hash)) else { return false };
    let Some(body) = p.body(key.0) else { return false };
    let to = m.events.iter().find_map(|e| super::events::goes_to(p, body, e.at, key.1).0).unwrap_or("nowhere");
    !needs_none(p, if events == MOVES { MOVES } else { BORROWS }, (d.said.line, key), &d.said, to)
}
