//! Do the drawn ways go where the code does?
//!
//! Every line stands for points of rustc's control flow. From such a point
//! the code goes on to other points of the same column, and the page has to
//! lead there too; and where the page leads, code has to go.

use super::list::{Mark, Point, Shows};
use super::read::{Stroke, Xy};
use super::rustc::{Act, At, Body};
use super::shape::near;
use super::values::{owns, Has, Track};
use super::{found, Found, Program, Rule};
use std::collections::BTreeSet;

pub const RULES: &[Rule] = &[
    Rule { name: "way-broken", says: "code runs from one line to another, and the page doesn't lead there", look: way_broken },
    Rule { name: "way-impossible", says: "one line leads into another, and no code runs from the one to the other", look: way_impossible },
];

/// The instructions that can run next from a point.
fn next(body: &Body, p: Point) -> Vec<At> {
    match p {
        Point::Before(l) => vec![l],
        Point::After(l) => body.next.get(&l).cloned().unwrap_or_default(),
        Point::Edge(_, l) => vec![l],
    }
}

/// Code comes to the point at all. (A line passes the rows of code that never runs.)
fn runs(body: &Body, p: Point) -> bool { match p { Point::Before(l) | Point::After(l) => body.runs(l), Point::Edge(a, b) => body.next.get(&a).is_some_and(|n| n.contains(&b)) } }

/// The points a line begins with. (One that goes on past a row where nothing
/// happens to it has those of the row before.)
fn own(m: &Mark) -> impl Iterator<Item = Point> + '_ {
    let first = m.points.iter().map(|(_, r)| *r).filter(|r| m.rows.is_some_and(|x| *r <= x.0)).max();
    m.points.iter().filter(move |(_, r)| Some(*r) == first).map(|(p, _)| *p)
}

/// Whether the walk along `from -> to` passes the point.
fn passes(p: Point, from: Option<At>, to: At) -> bool {
    match p { Point::Before(l) => l == to, Point::After(l) => Some(l) == from, Point::Edge(a, b) => Some(a) == from && b == to }
}

/// A joined stroke can descend from several actions on its first row.
/// Each inlet starts at one of them. The centre path alone follows
/// just one of the incoming arms.
fn begins(s: &Stroke, at: Xy) -> bool {
    near(s.first(), at) || s.inlets.iter().any(|&(p, _)| near(p, at) && near((p.0, s.first().1), p))
}

/// Which lines each line leads into, over dots only.
fn leads(lines: &[(&Stroke, &Mark)]) -> Vec<BTreeSet<usize>> {
    let to: Vec<Vec<usize>> = lines.iter().map(|(a, _)| lines.iter().enumerate().filter(|(_, (b, _))| begins(b, a.last())).map(|(j, _)| j).collect()).collect();
    (0..lines.len()).map(|i| {
        let (mut seen, mut work) = (BTreeSet::new(), vec![i]);
        while let Some(x) = work.pop() { for &t in &to[x] { if seen.insert(t) { work.push(t); } } }
        seen
    }).collect()
}

fn way_broken(p: &Program) -> Vec<Found> {
    let mut out = Vec::new();
    for (hash, c, body) in p.columns().filter(|(_, c, b)| owns(c, b)) {
        let track = Track::of(p, c, body);
        let held = |p: Point| track.at(p).iter().any(|h| *h > Has::Emptied);
        let written = |l: At| body.does(l).any(|d| d.act == Act::Write && c.places.iter().any(|x| d.place.has(x)));
        let lines: Vec<_> = p.lines(hash).into_iter().filter(|(s, _)| !s.said.pale).collect();
        let points: Vec<(usize, Point)> = lines.iter().enumerate().flat_map(|(i, (_, m))| own(m).map(move |x| (i, x))).collect();
        let leads = leads(&lines);
        let row = |j: usize| lines[j].1.rows.map_or(0, |r| r.0);
        // Where a line begins; and where the variable gets a value, whose dot
        // the lines of that row leave.
        let from_lines = points.iter().filter(|(i, x)| lines[*i].1.shows != Some(Shows::Nothing) && held(*x)).map(|(i, x)| (lines[*i].0.said.id.clone(), row(*i), vec![*i], *x));
        let from_dots = body.instructions().filter(|l| written(*l)).filter_map(|l| {
            let dot = p.page.dots.iter().find(|d| d.said.hash == hash && p.mark(&d.said.id).is_some_and(|m| m.events.iter().any(|e| e.at == l)))?;
            Some((dot.said.id.clone(), dot.said.line, (0..lines.len()).filter(|i| begins(lines[*i].0, dot.at)).collect(), Point::After(l)))
        });
        for (name, first, on, start) in from_lines.chain(from_dots) {
            if matches!(start, Point::Edge(a, b) if body.back.contains(&(a, b))) { continue }
            // The first points of the column that the code meets from here.
            let from = match start { Point::Edge(_, l) => next(body, Point::Before(l)), _ => next(body, start) };
            let (mut seen, mut met) = (BTreeSet::new(), BTreeSet::new());
            let mut work: Vec<(Option<At>, At)> = from.into_iter().map(|t| (match start { Point::After(l) => Some(l), _ => None }, t)).collect();
            let begins = start;
            while let Some((a, t)) = work.pop() {
                if a.is_some_and(|a| body.back.contains(&(a, t))) || !seen.insert((a, t)) { continue }
                // (Another value in its place begins a line of its own.)
                if a.is_some_and(|a| written(a) && begins != Point::After(a)) { continue }
                let here: Vec<usize> = points.iter().filter(|(j, x)| (*x != start || on.is_empty() || !on.contains(j)) && passes(*x, a, t)).map(|(j, _)| *j).collect();
                if here.is_empty() { work.extend(body.next.get(&t).into_iter().flatten().filter(|n| held(Point::Edge(t, **n))).map(|n| (Some(t), *n))); } else { met.insert(here); }
            }
            for here in met {
                if here.iter().any(|j| on.contains(j) || on.iter().any(|i| leads[*i].contains(j))) || here.iter().all(|j| row(*j) <= first) { continue }
                // Two lines of one row leave its dot side by side.
                out.push(found(&name, format!("runs on to {}", lines[here[0]].0.said.id)));
            }
        }
    }
    out
}

/// Some code runs from a line to where another begins. (`None`: one of the
/// two has no code of its own.)
pub fn goes(body: &Body, a: &Mark, b: &Mark) -> Option<bool> {
    let (from, to): (Vec<Point>, Vec<Point>) = (a.points.iter().map(|x| x.0).filter(|x| runs(body, *x)).collect(), own(b).filter(|x| runs(body, *x)).collect());
    if from.is_empty() || to.is_empty() { return None }
    let mut work: Vec<At> = from.iter().flat_map(|x| next(body, *x)).collect();
    let mut seen: BTreeSet<At> = work.iter().copied().collect();
    while let Some(l) = work.pop() { work.extend(body.next.get(&l).into_iter().flatten().filter(|t| seen.insert(**t))); }
    Some(to.iter().any(|y| from.contains(y) || match y { Point::Before(l) | Point::After(l) => seen.contains(l), Point::Edge(f, t) => seen.contains(f) || seen.contains(t) }))
}

fn way_impossible(p: &Program) -> Vec<Found> {
    let mut out = Vec::new();
    for (hash, _, body) in p.columns() {
        let lines: Vec<_> = p.lines(hash).into_iter().filter(|(s, _)| !s.said.pale).collect();
        for (a, m) in &lines {
            for (b, n) in lines.iter().filter(|(b, _)| begins(b, a.last())) {
                if goes(body, m, n) == Some(false) { out.push(found(&a.said.id, format!("leads into {}", b.said.id))); }
            }
        }
    }
    out
}
