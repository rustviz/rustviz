//! Does a line say of its value what rustc does?

use super::list::{Column, Mark, Point, Shows};
use super::rustc::{Act, At, Body, Followed, Holds};
use super::{found, Found, Program, Rule};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub const RULES: &[Rule] = &[
    Rule { name: "gone-looks-alive", says: "a line shows a value on a way on which it was moved or dropped, or never given", look: gone_looks_alive },
    Rule { name: "value-looks-gone", says: "a line shows no value where every way has it", look: value_looks_gone },
    Rule { name: "partly-wrong", says: "a line says a part is gone where none is, or the other way round", look: partly_wrong },
    Rule { name: "value-not-drawn", says: "code that runs while the variable has its value is beside no line and no dot of it", look: value_not_drawn },
    Rule { name: "goes-unsaid", says: "a value is gone after this row, and its line goes on as if it weren't", look: goes_unsaid },
    Rule { name: "loop-line-short", says: "the loop's next pass reads the value, and its line ends before the loop does", look: loop_line_short },
];

/// What the ways bring to a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Has { Nothing, Emptied, Part, All }

pub fn has(h: &Holds) -> Has { match h { Holds::Nothing => Has::Nothing, Holds::All => Has::All, Holds::Without(_) => Has::Part, Holds::Emptied(_) => Has::Emptied } }

/// A column's places, each followed through its body.
pub struct Track<'a> { pub body: &'a Body, pub places: Vec<Rc<Followed>> }

impl<'a> Track<'a> {
    pub fn of(p: &Program, c: &Column, body: &'a Body) -> Self { Track { body, places: c.places.iter().map(|x| p.follow(body, x)).collect() } }

    /// What the ways bring, over all of the column's places. (Two variables
    /// of one name share a column; one of them has the value at a time.)
    fn over<'b>(&'b self, one: impl Fn(&'b Followed) -> Option<&'b super::rustc::Ways>) -> BTreeSet<Has> {
        let each: Vec<BTreeSet<Has>> = self.places.iter().map(|f| one(f).into_iter().flatten().map(has).collect()).collect();
        let mut all: BTreeSet<Has> = each.iter().flatten().copied().collect();
        if !each.iter().all(|e| e.is_empty() || e.contains(&Has::Nothing)) { all.remove(&Has::Nothing); }
        all
    }
    pub fn before(&self, l: At) -> BTreeSet<Has> { self.over(|f| f.before.get(&l)) }
    pub fn at(&self, p: Point) -> BTreeSet<Has> {
        self.over(|f| match p { Point::Before(l) => f.before.get(&l), Point::After(l) => f.after.get(&l), Point::Edge(a, b) => f.on.get(&(a, b)) })
    }
}

/// The variable owns what it shows: it isn't a reference, or read through one.
pub fn owns(c: &Column, body: &Body) -> bool { !c.is_reference && c.places.iter().all(|x| !x.behind_pointer() && !body.is_reference(x.local) && !body.type_of(x.local).starts_with('&')) }

/// What the ways bring to the points a line stands for on its own rows.
pub fn ways(track: &Track, m: &Mark) -> BTreeSet<Has> {
    m.points.iter().filter(|(_, r)| m.rows.is_some_and(|x| (x.0..=x.1).contains(r))).flat_map(|(at, _)| track.at(*at)).collect()
}

fn look(p: &Program, wrong: impl Fn(Shows, &BTreeSet<Has>, bool) -> bool) -> Vec<Found> {
    let mut out = Vec::new();
    for (hash, c, body) in p.columns() {
        let track = Track::of(p, c, body);
        for (s, m) in p.lines(hash) {
            let Some(shows) = m.shows else { continue };
            if s.said.pale { continue }
            let ways = ways(&track, m);
            if !ways.is_empty() && wrong(shows, &ways, owns(c, body)) { out.push(found(&s.said.id, format!("shows {shows:?}, rustc: {ways:?}"))); }
        }
    }
    out
}

fn gone_looks_alive(p: &Program) -> Vec<Found> {
    let mut out = look(p, |s, ways, _| s.held() && ways.iter().all(|w| *w <= Has::Emptied) || s == Shows::Partly && ways.iter().eq([&Has::Nothing]));
    out.retain(|f| !p.mark(&f.mark).is_some_and(|m| m.on.is_some_and(|h| m.rows.is_some_and(|r| guarded(p, h, r)))));
    out
}

/// A pattern's name in its guard: the guard reads the value where it is, and
/// only an arm that is taken gets it.
fn guarded(p: &Program, hash: u64, rows: (usize, usize)) -> bool {
    let dots = || p.page.dots.iter().filter(|d| d.said.hash == hash).filter_map(|d| Some((d.said.line, p.mark(&d.said.id)?)));
    let given = |from: usize| dots().filter(|(r, m)| *r >= from && m.events.iter().any(|e| e.role == "Init")).map(|x| x.0).min();
    dots().filter(|(r, m)| *r <= rows.0 && m.without.iter().any(|w| w == "GuardReads")).any(|(r, _)| given(r).is_some_and(|g| rows.1 <= g))
}
fn value_looks_gone(p: &Program) -> Vec<Found> {
    let mut out = look(p, |s, ways, owns| owns && s == Shows::Nothing && ways.iter().eq([&Has::All]));
    out.retain(|f| !p.mark(&f.mark).is_some_and(|m| m.on.is_some_and(|h| m.rows.is_some_and(|r| soon(p, h, r)))));
    out
}

/// Inside its own `let`, a value that is there can't be used yet: the line
/// shows it as none.
pub fn soon(p: &Program, hash: u64, rows: (usize, usize)) -> bool {
    p.columns().filter(|(h, ..)| *h == hash).any(|(_, c, b)| c.places.iter().filter_map(|x| b.declared(x.local)).any(|d| d.0 <= rows.0 && rows.1 <= d.1))
}

fn partly_wrong(p: &Program) -> Vec<Found> {
    look(p, |s, ways, _| ways.contains(&Has::Part) && !ways.contains(&Has::All) && s.held() || s == Shows::Partly && ways.iter().eq([&Has::All]))
}

/// The source rows a column has a mark on.
fn covered(p: &Program, hash: u64) -> (Vec<(usize, usize)>, BTreeSet<usize>) {
    (p.lines(hash).iter().filter_map(|(_, m)| m.rows).collect(), p.page.dots.iter().filter(|d| d.said.hash == hash).map(|d| d.said.line).collect())
}

fn value_not_drawn(p: &Program) -> Vec<Found> {
    let mut out = Vec::new();
    for (hash, c, body) in p.columns().filter(|(_, c, b)| owns(c, b) && c.places.iter().any(|x| b.is_named(x.local))) {
        let track = Track::of(p, c, body);
        let (lines, dots) = covered(p, hash);
        let mut rows: BTreeMap<usize, At> = BTreeMap::new();
        for l in body.instructions() {
            let Some(r) = body.line(l) else { continue };
            if body.is_cleanup(l) { continue }
            if track.before(l).iter().eq([&Has::All]) && !(r..=body.statement_ends(r)).any(|r| lines.iter().any(|x| (x.0..=x.1).contains(&r)) || dots.contains(&r)) && !soon(p, hash, (r, r)) { rows.entry(r).or_insert(l); }
        }
        out.extend(rows.into_iter().map(|(r, l)| found(format!("{}@L{r}", super::shape::column(p, hash)), format!("held at bb{}[{}]: {}", l.0, l.1, p.text(r)))));
    }
    out
}

/// It failed an `assert!`: decided, no sign for that.
fn asserts(body: &Body, l: At) -> bool { body.macros(l).iter().any(|m| m.contains("assert")) }

fn jumps(text: &str) -> bool { ["break", "continue"].iter().any(|w| text.contains(w)) || returns(text) }

/// (`{x:?}` and `"?"` are no questions.)
fn returns(text: &str) -> bool { ["return ", "return;", "?;", "?)", "?.", "?,"].iter().any(|w| text.contains(w)) || text.ends_with('?') }

/// Where the code goes from the row while the value is there: the next rows,
/// or 0 for the end of the function.
fn goes_on(track: &Track, row: usize) -> BTreeSet<usize> {
    let body = track.body;
    let on = |l: At| body.line(l).filter(|_| !body.is_cleanup(l));
    let mut work: Vec<At> = body.instructions().filter(|l| on(*l) == Some(row))
        .flat_map(|l| body.next[&l].iter().map(move |t| (l, *t))).filter(|(l, t)| had(&track.at(Point::Edge(*l, *t)))).map(|x| x.1).collect();
    let (mut out, mut seen) = (BTreeSet::new(), BTreeSet::new());
    while let Some(l) = work.pop() {
        match on(l) {
            Some(r) => { if r != row { out.insert(r); } }
            None => { if body.next[&l].is_empty() { out.insert(0); } if seen.insert(l) { work.extend(&body.next[&l]); } }
        }
    }
    out
}

fn had(ways: &BTreeSet<Has>) -> bool { ways.contains(&Has::All) || ways.contains(&Has::Part) }

/// From `l` on, does some way leave its row without the value, or end?
fn leaves_without(track: &Track, l: At) -> bool {
    let rows = track.body.ran(l);
    let (mut work, mut seen) = (vec![l], BTreeSet::from([l]));
    while let Some(x) = work.pop() {
        let to = &track.body.next[&x];
        if to.is_empty() { return true }
        for &t in to {
            if !track.at(Point::Edge(x, t)).contains(&Has::Nothing) { continue }
            if !track.body.is_cleanup(t) && track.body.line(t).is_some_and(|r| !rows.contains(&r)) { return true }
            if seen.insert(t) { work.push(t); }
        }
    }
    false
}

fn goes_unsaid(p: &Program) -> Vec<Found> {
    // A conditional exit can leave the line intact on the other
    // path. The fate on the jump still needs its own tick.
    let mut out: Vec<_> = p.page.dots.iter().filter(|d|
        p.mark(&d.said.id).is_some_and(|m| m.exit_drop)
        && !p.page.ticks.iter().any(|t| t.hash == d.said.hash && super::shape::near(d.at,t.from)))
        .map(|d| found(&d.said.id, "exit drop with no tick")).collect();
    for (hash, c, body) in p.columns().filter(|(_, c, b)| owns(c, b)) {
        let track = Track::of(p, c, body);
        let lines = p.lines(hash);
        let mut rows: BTreeMap<usize, (&str, At)> = BTreeMap::new();
        // (A scope's end at which nothing falls needs no sign on a way out.)
        let drops = super::events::drops(p, hash);
        let falls = |r: usize, l: At| drops.iter().any(|d| d.at == l && d.finds(p, body, &super::events::ways_to(body, r, l)));
        for l in body.instructions() {
            let gives = body.does(l).find(|d| matches!(d.act, Act::Move | Act::Drop | Act::Dead) && !d.replaces && c.places.iter().any(|x| d.place.has(x)));
            let why = match (gives, body.never_returns(l)) {
                (Some(d), _) if leaves_without(&track, l) => match d.act { Act::Move => "moved", Act::Drop => "dropped", _ => continue },
                (_, Some(_)) if !asserts(body, l) && !drops.is_empty() => "a call that never returns",
                _ => continue,
            };
            // A scope's end is drawn where the scope ends, or where a jump leaves
            // it (several can share one end); the first is a line's own end.
            let at: Vec<usize> = if body.is_cleanup(l) { body.ran(l).into_iter().filter(|r| jumps(p.text(*r)) && body.exits(*r, l).iter().any(|(x, t)| had(&track.at(Point::Edge(*x, *t))))).collect() }
                else { body.line(l).into_iter().filter(|_| had(&track.before(l))).collect() };
            for r in at.into_iter().filter(|r| why != "dropped" || falls(*r, l)) { rows.entry(r).or_insert((why, l)); }
        }
        for (r, (why, l)) in rows {
            let on: Vec<_> = lines.iter().filter(|(s, m)| !s.waits && !s.said.pale && m.rows.is_some_and(|x| x.0 <= r && r < x.1)).collect();
            let alive: Vec<_> = on.iter().filter(|(_, m)| m.shows.is_some_and(|s| s.held() || s == Shows::Partly)).collect();
            // Its line ends there, beside the one that goes on; or its scope is
            // around what the `break` leaves, and it is told at the scope's end.
            if body.is_cleanup(l) && !returns(p.text(r)) && body.broken_ends(r).is_some_and(|e| body.last_row(l) >= e) { continue }
            let mut last = r;
            while let Some(end) = lines.iter().filter(|(s, _)| !s.waits).filter_map(|(_, m)| m.rows).filter(|x| x.0 <= last && last < x.1).map(|x| x.1).max() { last = end; }
            let alone = body.last_row(l) == last && !body.instructions().any(|x| !body.is_cleanup(x) && body.line(x).is_some_and(|x| r < x && x < last));
            if body.is_cleanup(l) && alone && !(returns(p.text(r)) && goes_on(&track, r).len() > 1) { continue }
            let ends = p.page.dots.iter().any(|d| d.said.hash == hash && d.said.line == r && !lines.iter().any(|(s, _)| super::shape::near(s.first(), d.at)));
            // (A field's line ends there without a dot, if nothing of it is dropped.)
            let stops = lines.iter().any(|(s, m)| m.rows.is_some_and(|x| x.1 == r) && !lines.iter().any(|(o, _)| super::shape::near(o.first(), s.last())));
            if ends || stops { continue }
            let told = on.len() > alive.len() || p.page.ticks.iter().any(|t| t.hash == hash && p.page.dots.iter().any(|d| d.said.hash == hash && d.said.line == r && super::shape::near(d.at, t.from)));
            if let (Some((s, _)), false) = (alive.first(), told) { out.push(found(format!("{}@L{r}", super::shape::column(p, hash)), format!("{why}, and {} goes on: {}", s.said.id, p.text(r)))); }
        }
    }
    out
}

/// The columns whose value the next pass of a loop reads, each with the last
/// row that the pass before it runs.
pub fn loop_reads(p: &Program) -> Vec<(u64, usize)> {
    let mut out = Vec::new();
    for (hash, c, body) in p.columns() {
        let track = Track::of(p, c, body);
        for &(from, start) in &body.back {
            if !track.at(Point::Edge(from, start)).iter().eq([&Has::All]) { continue }
            let (mut work, mut seen, mut read) = (vec![start], BTreeSet::from([start]), false);
            while let Some(l) = work.pop() {
                let mut written = false;
                for d in body.does(l).filter(|d| c.places.iter().any(|x| d.place.meets(x))) {
                    read |= matches!(d.act, Act::Move | Act::Copy | Act::Borrow);
                    written |= matches!(d.act, Act::Write | Act::Dead) && c.places.iter().any(|x| d.place.has(x));
                }
                if read { break }
                if !written { work.extend(body.next[&l].iter().filter(|t| seen.insert(**t))); }
            }
            if let (true, Some(end)) = (read, body.ran(from).last()) { out.push((hash, *end)); }
        }
    }
    out
}

fn loop_line_short(p: &Program) -> Vec<Found> {
    loop_reads(p).into_iter().filter(|(hash, end)| {
        let (lines, dots) = covered(p, *hash);
        !lines.iter().any(|x| (x.0..=x.1).contains(end)) && !dots.contains(end)
    }).map(|(hash, end)| found(format!("{}@L{end}", super::shape::column(p, hash)), format!("the next pass reads it: {}", p.text(end)))).collect()
}
