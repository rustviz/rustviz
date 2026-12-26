//! What happens to a value: has each event its dot, each dot its event, each
//! drop its triangle, and each value that comes from another column its arrow?

use super::list::{Kind, Mark, Point};
use super::read::Triangle;
use super::rustc::{Act, At, Body, Place, Step};
use super::shape::near;
use super::values::{has, Has, Track};
use super::{found, Found, Program, Rule};
use std::collections::{BTreeMap, BTreeSet};

pub const RULES: &[Rule] = &[
    Rule { name: "event-without-dot", says: "rustc moves, lends, reads or writes the variable on a row where it has no dot", look: event_without_dot },
    Rule { name: "dot-without-event", says: "a dot tells an event that rustc doesn't have there", look: dot_without_event },
    Rule { name: "dot-on-another-row", says: "a dot tells an event of another row", look: dot_on_another_row },
    Rule { name: "triangle-false", says: "a triangle where nothing is dropped", look: triangle_false },
    Rule { name: "triangle-missing", says: "a value is dropped on every way that comes here, and there is no filled triangle", look: triangle_missing },
    Rule { name: "triangle-too-sure", says: "a filled triangle, and on a way that comes here nothing is left to drop", look: triangle_too_sure },
    Rule { name: "maybe-unsaid", says: "a value is dropped on some of the ways that come here, and there is no triangle", look: maybe_unsaid },
    Rule { name: "arms-on-one-line", says: "on one lane something happens on two ways that exclude each other", look: arms_on_one_line },
    Rule { name: "arrival-unsaid", says: "a value comes from another column, and no arrow leads from there", look: arrival_unsaid },
];

fn event_without_dot(p: &Program) -> Vec<Found> {
    let mut out = Vec::new();
    for (hash, c, body) in p.columns() {
        let dots: Vec<(usize, &Mark)> = p.page.dots.iter().filter(|d| d.said.hash == hash).filter_map(|d| Some((d.said.line, p.mark(&d.said.id)?))).collect();
        let mut rows: BTreeMap<usize, (Act, At)> = BTreeMap::new();
        for l in body.instructions() {
            let Some(r) = body.line(l) else { continue };
            let stands = body.may_stand_on(l);
            for d in body.does(l).filter(|d| matches!(d.act, Act::Move | Act::Copy | Act::Borrow | Act::Write)) {
                if !c.places.iter().any(|x| d.place.meets(x)) || dots.iter().any(|(line, m)| stands.contains(line) || m.events.iter().any(|e| e.at == l)) { continue }
                rows.entry(r).or_insert((d.act, l));
            }
        }
        out.extend(rows.into_iter().map(|(r, (act, l))| found(format!("{}@L{r}", super::shape::column(p, hash)), format!("{act:?} at bb{}[{}]: {}", l.0, l.1, p.text(r)))));
    }
    out
}

/// Each dot action with its mark and its body.
fn dots(p: &Program) -> impl Iterator<Item = (&super::read::Dot, &Mark, &Body)> {
    p.page.actions().filter_map(|d| { let m = p.mark(&d.said.id)?; Some((d, m, p.body(m.body.or(p.list.columns.get(&d.said.hash)?.body)?)?)) })
}

fn dot_without_event(p: &Program) -> Vec<Found> {
    let mut out = Vec::new();
    for (d, m, body) in dots(p) {
        for e in &m.events {
            let acts: &[Act] = match e.role.as_str() {
                "Init" | "Write" => &[Act::Write], "Move" => &[Act::Move, Act::Copy], "Copy" | "Read" => &[Act::Copy, Act::Move, Act::Borrow],
                "Borrow" => &[Act::Borrow, Act::Move, Act::Copy], "Drop" => &[Act::Drop, Act::Dead], _ => continue };
            if !body.does(e.at).any(|x| acts.contains(&x.act)) { out.push(found(&d.said.id, format!("{} at bb{}[{}]", e.role, e.at.0, e.at.1))); }
        }
    }
    out
}

fn dot_on_another_row(p: &Program) -> Vec<Found> {
    dots(p).filter_map(|(d, m, body)| {
        // (A branch's value for a `let`, which rustc gathers in a variable of its own first.)
        let rows: BTreeSet<usize> = m.events.iter().flat_map(|e| if e.role == "Init" { fed_by(body, e.at) } else { BTreeSet::from([e.at]) }).flat_map(|l| body.may_stand_on(l)).collect();
        (!rows.is_empty() && !rows.contains(&d.said.line)).then(|| found(&d.said.id, format!("of row {rows:?}")))
    }).collect()
}

/// An instruction, and those that make what it only passes on.
fn fed_by(body: &Body, l: At) -> BTreeSet<At> {
    let (mut out, mut work) = (BTreeSet::from([l]), vec![l]);
    while let Some(l) = work.pop() {
        for d in body.does(l).filter(|d| matches!(d.act, Act::Move | Act::Copy | Act::Borrow) && !body.is_named(d.place.local)) {
            work.extend(body.instructions().filter(|w| body.does(*w).any(|x| x.act == Act::Write && x.place.local == d.place.local)).filter(|w| out.insert(*w)));
        }
    }
    out
}

pub struct Drop {
    pub at: At,
    /// What the ways bring to be dropped.
    ways: BTreeSet<Has>,
    /// What is surely there to be dropped, whichever way came: the column's
    /// own value, or a part of it that is left.
    left: Option<Place>,
    /// The column's own part of it, if it has anything a drop could find.
    pub own: Option<Place>,
    /// What of that part falls, if it is there: its innermost places with
    /// something to drop.
    falls: Vec<Place>,
}

impl Drop {
    /// Something falls here that is there at one of `on`.
    pub fn finds(&self, p: &Program, body: &Body, on: &[Point]) -> bool {
        self.falls.iter().any(|g| { let f = p.follow(body, g); on.iter().any(|&o| {
            let (at, ways) = match o { Point::Before(l) => (l, f.before.get(&l)), Point::After(l) => (l, f.after.get(&l)), Point::Edge(a, b) => (a, f.on.get(&(a, b))) };
            ways.is_some_and(|w| w.iter().any(|w| has(w) > Has::Emptied)) && !body.is_empty_or_emptied(g, at)
        }) })
    }
}

/// The drops of a column's places, or of parts of them.
pub fn drops(p: &Program, hash: u64) -> Vec<Drop> {
    let Some((c, body)) = p.list.columns.get(&hash).and_then(|c| Some((c, p.body(c.body?)?))) else { return Vec::new() };
    let mut out = Vec::new();
    for l in body.instructions() {
        for d in body.does(l).filter(|d| d.act == Act::Drop && !d.glue.is_empty() && c.places.iter().any(|x| d.place.meets(x))) {
            // What lies behind a reference isn't its own.
            if c.places.iter().all(|x| x.has(&d.place) && d.place.path[x.path.len()..].contains(&Step::Deref) && !body.owns_behind(x, &d.place.path)) { continue }
            let ways = |x: &Place| p.follow(body, x).before.get(&l).map(|w| w.iter().map(has).collect::<BTreeSet<Has>>());
            // Of a variable's drop, the part in this column.
            let part = c.places.iter().find(|x| d.place.has(x)).unwrap_or(&d.place);
            let Some(here) = ways(part) else { continue };
            // (Nothing of a number has to be dropped, nor of a `None`.)
            // (A part that is written anew falls in the variable's column, if it has none of its own.)
            let part_of_it = d.replaces && !d.place.behind_pointer() && !p.columns().any(|(h, o, b)| h != hash && b.id == body.id && o.places.iter().any(|x| x.meets(&d.place) && !c.places.iter().any(|y| x.has(y))));
            let own = (part_of_it || c.places.iter().any(|x| d.place.has(x) || body.owns_behind(x, &d.place.path))) && !body.type_of(d.place.local).starts_with("impl ") && !c.places.iter().any(|x| body.is_empty(x, l));
            let falls = d.glue.iter().filter(|g| own && part.has(g) && !d.glue.iter().any(|h| h != *g && g.has(h))).cloned().collect();
            let own = own && !c.places.iter().any(|x| body.may_be_empty(x, l));
            let mut parts = d.glue.iter().filter(|g| part.has(g) && !d.glue.iter().any(|h| h != *g && g.has(h)));
            let left = if !own || !d.glue.iter().any(|g| part.has(g)) { None } else if here.iter().eq([&Has::All]) { Some(part.clone()) }
                else { parts.find(|g| !body.is_empty(g, l) && ways(g).is_some_and(|w| w.iter().eq([&Has::All]))).cloned() };
            let own = (own && d.glue.iter().any(|g| part.has(g))).then(|| part.clone());
            out.push(Drop { at: l, ways: here, left, own, falls });
        }
    }
    out
}

/// Something falls on the way out that the tick stands for, as rustc has it.
pub fn finds(p: &Program, t: &super::read::Tick) -> bool {
    let Some(body) = p.list.columns.get(&t.hash).and_then(|c| p.body(c.body?)) else { return false };
    p.page.dots.iter().filter(|d| d.said.hash == t.hash && near(t.from, d.at)).any(|d| drops(p, t.hash).iter().any(|x| x.finds(p, body, &ways_to(body, d.said.line, x.at))))
}

/// Where the ways that come from this row to a drop leave it.
pub fn ways_to(body: &Body, row: usize, l: At) -> Vec<Point> {
    if body.is_cleanup(l) { body.exits(row, l).iter().map(|(x, t)| Point::Edge(*x, *t)).collect() } else { vec![Point::Before(l)] }
}

/// The dots of a column, the triangle of each (in it, or at the end of its
/// tick), and the drops it tells of.
fn drop_dots(p: &Program, hash: u64) -> Vec<(&super::read::Dot, Triangle, BTreeSet<At>)> {
    let page = &p.page;
    page.actions().filter(|d| d.said.hash == hash).map(|d| {
        let events = p.mark(&d.said.id).into_iter().flat_map(|m| &m.events).filter(|e| e.role == "Drop").map(|e| e.at).collect();
        (d, page.ticks.iter().filter(|t| t.hash == hash && near(t.from, d.at)).map(|t| t.triangle).max().unwrap_or_default().max(d.triangle), events)
    }).collect()
}

fn triangle_false(p: &Program) -> Vec<Found> {
    let mut out = Vec::new();
    for (hash, _, body) in p.columns() {
        let drops = drops(p, hash);
        for (d, _, _) in drop_dots(p, hash).into_iter().filter(|d| d.1 > Triangle::None) {
            let row = d.said.line;
            let here = drops.iter().filter(|x| body.may_stand_on(x.at).contains(&row));
            // (A `panic!`, or a call that never returns: the drops are on its way out.)
            // A normal Return also has no successor. In a short closure
            // it can share the row with a borrow that drops nothing.
            let ends = body.instructions().any(|l| body.line(l) == Some(row)
                && body.next[&l].is_empty() && body.blocks()[l.0]["diverges"] == true);
            if !ends && !here.clone().any(|x| x.ways.iter().any(|w| *w > Has::Emptied)) {
                out.push(found(&d.said.id, format!("{} drops here, none has anything left: {}", here.count(), p.text(row))));
            }
        }
    }
    out
}

fn triangle_missing(p: &Program) -> Vec<Found> {
    // First compare each planned fill with the physical dot itself.
    // A nearby triangle on a different exit cannot cover this one.
    let mut out: Vec<_> = p.page.actions().filter(|d| d.triangle != Triangle::Filled
        && p.mark(&d.said.id).is_some_and(|m| m.filled))
        .map(|d| found(&d.said.id, "listed drop has no filled triangle")).collect();
    for (hash, c, body) in p.columns() {
        let dots = drop_dots(p, hash);
        let drops = drops(p, hash);
        let ends: BTreeSet<At> = drops.iter().map(|d| d.at).collect();
        for Drop { at: l, left, .. } in drops {
            let Some(left) = left else { continue };
            let rows = body.may_stand_on(l);
            // Its own dots; or any on a row it can stand on.
            let its: Vec<_> = dots.iter().filter(|d| d.2.contains(&l)).collect();
            if its.iter().any(|d| d.1 == Triangle::Hollow && ends_empty_beside(p, body, l, &left, d.0.said.line)) { continue }
            if its.is_empty() && dots.iter().any(|d| d.1 == Triangle::Filled && rows.contains(&d.0.said.line)) { continue }
            let bare: Vec<usize> = if its.is_empty() { vec![body.last_row(l)] } else { its.iter().filter(|d| d.1 < Triangle::Filled).map(|d| d.0.said.line).collect() };
            // (A dot of several ways has a triangle only if all of them drop.)
            let track = Track { body, places: vec![p.follow(body, &left)] };
            let Some(row) = bare.into_iter().find(|r| body.always(*r, l, |a, b| track.at(Point::Edge(a, b)).contains(&Has::All), &ends)) else { continue };
            let mark = if c.places.iter().any(|x| body.is_named(x.local)) { format!("{}@L{row}", super::shape::column(p, hash)) } else { "a temporary".to_owned() };
            out.push(found(mark, format!("{}@L{row}, dropped at bb{}[{}]: {}", super::shape::column(p, hash), l.0, l.1, p.text(row))));
        }
    }
    out
}

/// Whether the variable's scope ends on this row too on a way that doesn't come
/// by the drop, with nothing left. (Of a way that jumps off further up, only the
/// drawing knows that it doesn't come here: a hollow triangle can be right.)
fn ends_empty_beside(p: &Program, body: &Body, l: At, left: &Place, row: usize) -> bool {
    let (ways, held) = (Ways::of(body), p.follow(body, left));
    body.instructions().filter(|&z| z != l && body.may_stand_on(z).contains(&row) && body.does(z).any(|d| d.act == Act::Dead && d.place.local == left.local))
        .any(|z| !(z.0 == l.0 && z.1 > l.1) && !ways.leads(l.0, z.0, &BTreeSet::new()) && held.before.get(&z).is_some_and(|w| w.iter().any(|h| has(h) == Has::Nothing)))
}

/// The drops of a dot of which some way brings something and some nothing, and
/// the triangle the dot has. (Several exits can share one drop: what the ways
/// of the dot's own row bring counts.)
fn doubtful(p: &Program) -> Vec<(&super::read::Dot, Triangle, Drop)> {
    let mut out = Vec::new();
    for (hash, _, body) in p.columns() {
        let ends: BTreeSet<At> = drops(p, hash).iter().map(|d| d.at).collect();
        for x in drops(p, hash) {
            let Some(own) = &x.own else { continue };
            if !x.ways.contains(&Has::All) || !x.ways.contains(&Has::Nothing) || body.line(x.at).is_none() { continue }
            let track = Track { body, places: vec![p.follow(body, own)] };
            for (d, t, at) in drop_dots(p, hash) {
                let row = d.said.line;
                let one = |has: &[Has]| body.always(row, x.at, |a, b| { let w = track.at(Point::Edge(a, b)); !w.is_empty() && w.iter().all(|h| has.contains(h)) }, &ends);
                // (A brace alone on its row: what the drop finds, if no way there jumped.)
                let split = if body.has_code(row) { !one(&[Has::All, Has::Part]) && !one(&[Has::Nothing, Has::Emptied]) } else { !body.ran(x.at).into_iter().any(|r| body.leaves(r)) };
                if at.contains(&x.at) && body.line(x.at) == Some(row) && split { out.push((d, t, Drop { at: x.at, ways: x.ways.clone(), left: None, own: None, falls: Vec::new() })); }
            }
        }
    }
    out
}

fn triangle_too_sure(p: &Program) -> Vec<Found> {
    doubtful(p).into_iter().filter(|x| x.1 == Triangle::Filled).map(|(d, _, x)| found(&d.said.id, format!("the ways bring {:?}: {}", x.ways, p.text(d.said.line)))).collect()
}

fn maybe_unsaid(p: &Program) -> Vec<Found> {
    doubtful(p).into_iter().filter(|x| x.1 == Triangle::None).map(|(d, _, x)| found(&d.said.id, format!("the ways bring {:?}: {}", x.ways, p.text(d.said.line)))).collect()
}

/// The hollow triangles, and that they are right.
pub fn unsure(p: &Program) -> BTreeSet<String> { doubtful(p).into_iter().filter(|x| x.1 == Triangle::Hollow).map(|x| x.0.said.id.clone()).collect() }

/// Pairs of dots on one lane whose events exclude each other: one run has the
/// one or the other, or on several passes of a loop either first.
fn arms_on_one_line(p: &Program) -> Vec<Found> {
    let same_lane = |a: &super::read::Dot, b: &super::read::Dot| (a.at.0 - b.at.0).abs() < 1.0;
    let mut out: BTreeMap<String, Found> = BTreeMap::new();
    for (up, low) in excluding(p) {
        // (They part at the upper one: it belongs to both.)
        if p.lines(up.said.hash).iter().filter(|(s, _)| near(s.first(), up.at)).count() > 1 { continue }
        // (Its way ends there with a tick: the line that goes on is the others'.)
        if p.page.ticks.iter().any(|t| t.hash == up.said.hash && near(t.from, up.at)) { continue }
        if same_lane(up, low) && joined(p, up, low) { out.insert(low.said.id.clone(), found(&low.said.id, format!("and {}: {} | {}", up.said.id, p.text(up.said.line), p.text(low.said.line)))); }
    }
    out.into_values().collect()
}

/// Whether the column's line runs on this lane all the way from one to the other.
pub fn joined(p: &Program, up: &super::read::Dot, low: &super::read::Dot) -> bool {
    let mut y = up.at.1;
    let on: Vec<(f64, f64)> = p.lines(up.said.hash).iter().flat_map(|(s, _)| s.points.windows(2)).map(|w| (w[0], w[1])).filter(|(a, b)| (a.0 - up.at.0).abs() < 3.0 && (b.0 - up.at.0).abs() < 3.0).map(|(a, b)| (a.1.min(b.1), a.1.max(b.1))).collect();
    while y < low.at.1 - 1.0 {
        let Some(end) = on.iter().filter(|(a, b)| *a <= y + 1.0 && *b > y + 1.0).map(|x| x.1).max_by(f64::total_cmp) else { return false };
        y = end;
    }
    true
}

/// The pairs of dots of a column whose events exclude each other, the upper
/// one first.
pub fn excluding(p: &Program) -> Vec<(&super::read::Dot, &super::read::Dot)> {
    let mut out = Vec::new();
    for (hash, _, body) in p.columns() {
        let ways = Ways::of(body);
        // (Two variables of one name can share a column, not a line.)
        let of = |at: At| p.list.columns[&hash].places.iter().enumerate().filter(|(_, c)| body.does(at).any(|d| d.place.meets(c))).map(|x| x.0).collect::<BTreeSet<usize>>();
        let mut dots: Vec<(&super::read::Dot, BTreeSet<(usize, usize)>)> = p.page.dots.iter().filter(|d| d.said.hash == hash).filter_map(|d| {
            let at: BTreeSet<(usize, usize)> = p.mark(&d.said.id)?.events.iter().filter(|e| ["Move", "Copy", "Borrow", "Init", "Read"].contains(&e.role.as_str())).flat_map(|e| of(e.at).into_iter().map(move |c| (e.at.0, c))).collect();
            (!at.is_empty()).then_some((d, at))
        }).collect();
        dots.sort_by(|a, b| a.0.at.1.total_cmp(&b.0.at.1));
        for (i, (low, l)) in dots.iter().enumerate() {
            let above = dots[..i].iter().filter(|u| u.0.said.line != low.said.line && u.1.iter().any(|a| l.iter().any(|b| a.1 == b.1)));
            // (Where the upper one's way comes to the lower one's row too, the ways
            // meet there: `if c { a } ⏎ else { b };`.)
            let rows: BTreeSet<usize> = body.instructions().filter(|&x| body.line(x) == Some(low.said.line)).map(|x| x.0).collect();
            let meets = |a: usize| { let heads: BTreeSet<usize> = ways.loops.iter().filter(|(_, all)| all.contains(&a)).map(|x| x.0).collect(); rows.iter().any(|&b| ways.leads(a, b, &heads)) };
            out.extend(above.filter(|(_, u)| !u.iter().any(|&a| meets(a.0) || l.iter().any(|&b| ways.in_order(a.0, b.0)))).map(|(up, _)| (*up, *low)));
        }
    }
    out
}

/// The blocks of a body that run, how they follow each other, its loops (the
/// first block of each, and all), and those from which it still returns.
struct Ways { next: BTreeMap<usize, BTreeSet<usize>>, above: BTreeMap<usize, BTreeSet<usize>>, loops: Vec<(usize, BTreeSet<usize>)>, returns: BTreeSet<usize> }

impl Ways {
    fn of(body: &Body) -> Ways {
        let next: BTreeMap<usize, BTreeSet<usize>> = body.instructions().filter(|&l| body.end(l.0) == l).map(|l| (l.0, body.next[&l].iter().map(|x| x.0).collect())).collect();
        // The blocks every way to a block comes through.
        let all: BTreeSet<usize> = next.keys().copied().collect();
        let mut above: BTreeMap<usize, BTreeSet<usize>> = all.iter().map(|&b| (b, if b == 0 { BTreeSet::from([0]) } else { all.clone() })).collect();
        loop {
            let mut more = false;
            for &b in all.iter().filter(|b| **b != 0) {
                let mut new = next.iter().filter(|(_, to)| to.contains(&b)).map(|(a, _)| above[a].clone()).reduce(|a, b| &a & &b).unwrap_or_default();
                new.insert(b);
                if new != above[&b] { above.insert(b, new); more = true; }
            }
            if !more { break; }
        }
        let mut loops = Vec::new();
        for (&x, to) in &next {
            for &head in to.iter().filter(|h| above[&x].contains(h)) {
                let (mut all, mut work) = (BTreeSet::from([head, x]), vec![x]);
                while let Some(b) = work.pop() { if b != head { work.extend(next.iter().filter(|(_, to)| to.contains(&b)).map(|(a, _)| *a).filter(|a| all.insert(*a))); } }
                loops.push((head, all));
            }
        }
        let mut returns: BTreeSet<usize> = next.iter().filter(|(b, to)| to.is_empty() && body.never_returns(body.end(**b)).is_none()).map(|(b, _)| *b).collect();
        loop {
            let more: Vec<usize> = next.iter().filter(|(b, to)| !returns.contains(b) && to.iter().any(|x| returns.contains(x))).map(|(b, _)| *b).collect();
            if more.is_empty() { break; }
            returns.extend(more);
        }
        Ways { next, above, loops, returns }
    }

    fn leads(&self, from: usize, to: usize, not: &BTreeSet<usize>) -> bool {
        let (mut met, mut work) = (BTreeSet::new(), vec![from]);
        while let Some(b) = work.pop() {
            for &x in self.next.get(&b).into_iter().flatten() { if x == to { return true; } if !not.contains(&x) && met.insert(x) { work.push(x); } }
        }
        false
    }

    /// One surely comes before the other: within a pass (not back through what
    /// both come from), or whatever pass it is.
    fn in_order(&self, a: usize, b: usize) -> bool {
        if a == b { return true; }
        let (Some(x), Some(y)) = (self.above.get(&a), self.above.get(&b)) else { return true };
        let both: BTreeSet<usize> = x & y;
        let none = BTreeSet::new();
        // (Out of a loop that only the one is in, one comes over its start.)
        let by = |a: usize, b: usize| both.iter().copied().filter(|h| !self.loops.iter().any(|(_, all)| all.contains(h) && all.contains(&a) && !all.contains(&b))).collect::<BTreeSet<usize>>();
        // (What only a way into a panic does has no line of its own.)
        let returns = |x: usize| self.returns.contains(&x);
        returns(a) != returns(b) || both.contains(&a) || both.contains(&b) || self.leads(a, b, &by(a, b)) || self.leads(b, a, &by(b, a)) || self.leads(a, b, &none) && !self.leads(b, a, &none)
    }
}

/// The columns whose value, or a loan of it, an assignment at `l` puts into
/// its place, also through the compiler's own variables.
fn comes_from(p: &Program, body: &Body, l: At, part: Option<usize>, seen: &mut BTreeSet<At>, out: &mut BTreeSet<(u64, At)>) {
    if !seen.insert(l) || body.makes(l) { return }
    for d in body.does(l).filter(|d| matches!(d.act, Act::Move | Act::Copy | Act::Borrow) && (part.is_none() || d.part.is_none() || d.part == part)) {
        let on: Vec<u64> = p.columns().filter(|(_, c, b)| b.id == body.id && c.places.iter().any(|x| x.meets(&d.place))).map(|(h, ..)| h).collect();
        if !on.is_empty() { out.extend(on.into_iter().map(|h| (h, l))); continue }
        if body.is_named(d.place.local) { continue }
        let part = d.place.path.iter().find_map(|s| match s { Step::Field(n) => Some(*n), _ => None });
        let temp = Place { local: d.place.local, path: Vec::new() };
        for w in body.instructions().filter(|w| body.does(*w).any(|x| x.act == Act::Write && x.place == temp)) { comes_from(p, body, w, part, seen, out); }
    }
}

/// Where the value of `local` goes that is moved or lent at `l`, also through
/// the compiler's own variables: in a word, and each variable with where it
/// comes there. (A call the source doesn't have, the `deref` of `*guard`, the
/// `into_iter` of a `for`, is no end: what it gives goes on.)
pub fn goes_to(p: &Program, body: &Body, l: At, local: usize) -> (Option<&'static str>, Vec<(u64, At)>) {
    // (Which part of a new value it becomes: the others go their own ways.)
    let within = |l: At, takes: &dyn Fn(&Place) -> bool| -> BTreeSet<Vec<Step>> {
        body.does(l).filter(|d| matches!(d.act, Act::Move | Act::Copy | Act::Borrow) && takes(&d.place)).map(|d| d.part.map(Step::Field).into_iter().collect()).collect()
    };
    let bare = |path: &[Step]| path.iter().filter(|s| !matches!(s, Step::Variant(_))).cloned().collect::<Vec<_>>();
    let written = |l: At| body.callee(l).is_none_or(|c| !["::deref", "::deref_mut", "::into_iter"].iter().any(|n| c.ends_with(n)));
    let mut work: Vec<(At, BTreeSet<Vec<Step>>)> = vec![(l, within(l, &|x| x.local == local))];
    let mut seen = BTreeSet::from([l]);
    let (mut out, mut into) = (None, Vec::new());
    while let Some((l, parts)) = work.pop() {
        for w in body.does(l).filter(|d| d.act == Act::Write) {
            let goes: Vec<Place> = if parts.is_empty() { vec![w.place.clone()] } else { parts.iter().map(|x| Place { local: w.place.local, path: [&w.place.path[..], x].concat() }).collect() };
            let on: Vec<_> = p.columns().filter(|(_, c, b)| b.id == body.id && c.places.iter().any(|x| goes.iter().any(|g| x.meets(g) || Place { local: g.local, path: bare(&g.path) }.meets(&Place { local: x.local, path: bare(&x.path) }))) && b.is_named(w.place.local)).map(|(h, ..)| (h, l)).collect();
            if !on.is_empty() { into.extend(on); continue }
            if body.is_call(l) && written(l) { out = Some("into a call"); continue }
            if w.place.local == 0 { out = Some("to the caller"); continue }
            let takes = |x: &Place| x.local == w.place.local && goes.iter().any(|g| { let (a, b) = (bare(&g.path), bare(&x.path)); a.starts_with(&b) || b.starts_with(&a) });
            for x in body.instructions() { let of = within(x, &takes); if !of.is_empty() && seen.insert(x) { work.push((x, of)); } }
        }
    }
    (if into.is_empty() { out } else { Some("into a variable") }, into)
}

/// Every arrow of the list from one column to another.
fn arrows(p: &Program) -> BTreeSet<(u64, u64)> {
    p.page.arrows.iter().filter_map(|a| p.mark(&a.said.id)).filter(|m| m.kind == Kind::Arrow).filter_map(|m| Some((m.on?, m.to?))).collect()
}

/// A value, or a loan of it, that comes from another variable's column.
pub struct Arrival {
    pub from: u64,
    /// Where it leaves there.
    pub at: At,
    pub to: u64,
    /// Where it comes.
    given: At,
    /// The arrows between the two. (A part's column stands in the variable's:
    /// one arrow is enough.)
    pub arrows: Vec<(u64, u64)>,
}

/// (What a call makes of a value is the call's: its sign tells of it.)
pub fn arrivals(p: &Program) -> Vec<Arrival> {
    let drawn = arrows(p);
    let same = |a: u64, b: u64| super::arrows::variable(p, a) == super::arrows::variable(p, b);
    let mut out = Vec::new();
    for (to, c, body) in p.columns() {
        for given in body.instructions().filter(|l| !body.makes(*l) && body.does(*l).any(|d| d.act == Act::Write && c.places.contains(&d.place))) {
            let mut from = BTreeSet::new();
            comes_from(p, body, given, None, &mut BTreeSet::new(), &mut from);
            out.extend(from.into_iter().filter(|(h, _)| !same(*h, to))
                .map(|(from, at)| Arrival { from, at, to, given, arrows: drawn.iter().copied().filter(|(a, b)| same(*a, from) && same(*b, to)).collect() }));
        }
    }
    out
}

fn arrival_unsaid(p: &Program) -> Vec<Found> {
    // (Where nothing at all is said of the value, `move-unsaid` or `borrow-unsaid` is.)
    let (bare, told) = (super::arrows::says_nothing(p), super::arrows::told(p));
    let (drawn, mut seen) = (arrows(p), BTreeSet::new());
    // (A constructor that is called by a variable, `f(s)`, is a call to the reader.)
    let called: BTreeSet<_> = p.page.arrows.iter().filter_map(|a| { let m = p.mark(&a.said.id)?; (m.kind == Kind::Arrow && m.to.is_none()).then(|| Some((a.said.line, super::arrows::variable(p, m.on?))))? }).collect();
    arrivals(p).into_iter().filter(|a| a.arrows.is_empty()).filter_map(|a| {
        let body = p.body(p.list.columns[&a.to].body?)?;
        let row = body.line(a.at).unwrap_or(0);
        let lender = super::arrows::variable(p, a.from);
        // (Of a variable and its parts, one arrow is missing.)
        // (Nor does a number that is only read to build a value with it, as in
        // `Some(n)`, have an arrow.)
        let read = body.does(a.at).any(|d| d.act == Act::Copy && p.list.columns[&a.from].places.iter().any(|x| x.meets(&d.place))) && !std::iter::once(row).chain(body.may_stand_on(a.at)).any(|r| told.contains(&(r, lender)));
        if read || called.contains(&(row, lender)) || bare.contains(&(row, lender)) || !seen.insert((row, lender, a.to)) { return None }
        let named = |h: u64| p.list.columns[&h].places.iter().any(|x| body.is_named(x.local));
        let mark = match (named(a.from), named(a.to)) {
            (_, false) => "to a temporary", (false, _) => "from a temporary",
            _ if body.does(a.at).any(|d| d.act == Act::Borrow) && drawn.iter().any(|(h, _)| super::arrows::variable(p, *h) == lender) => "a second name of one pattern",
            _ if a.at != a.given => "through a branch, a loop or a tuple", _ => "straight",
        };
        Some(found(mark, format!("{} > {} L{row}: {}", super::shape::column(p, a.from), super::shape::column(p, a.to), p.text(row))))
    }).collect()
}
