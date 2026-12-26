//! The lines, dots, ticks and brackets as shapes: do they meet, does one hide
//! another, can the pointer find them? Nothing here asks what they mean.

use super::read::{far, gap, off, off_line, pieces, Dot, Page, Stroke, Xy};
use super::{found, Found, Program, Rule};
use std::collections::BTreeMap;

/// How exactly two marks that belong together meet. (They are placed by the
/// same arithmetic; the middle of a double line is rounded.)
const NEAR: f64 = 0.6;
/// A dot's radius.
pub const DOT: f64 = 5.0;

pub const RULES: &[Rule] = &[
    Rule { name: "unknown-shape", says: "the page has an element the tests can't read: teach `page::read` what it is, and the rules what they ask of it", look: unknown_shape },
    Rule { name: "line-loose", says: "a line starts or ends where nothing is", look: line_loose },
    Rule { name: "fork-without-dot", says: "a line parts, or lines meet, where no dot is", look: fork_without_dot },
    Rule { name: "lines-on-one-another", says: "two lines run on one spot", look: lines_on_one_another },
    Rule { name: "dots-on-one-spot", says: "a dot hides another", look: dots_on_one_spot },
    Rule { name: "tick-loose", says: "the end of a way doesn't leave from a dot of its column", look: tick_loose },
    Rule { name: "bracket-loose", says: "a reference's bracket doesn't go from dot to dot, or runs over a line", look: bracket_loose },
    Rule { name: "pointer-misses", says: "the pointer doesn't find a line where it is drawn", look: pointer_misses },
    Rule { name: "off-the-page", says: "a mark lies outside the figure", look: off_the_page },
];

pub fn near(a: Xy, b: Xy) -> bool { far(a, b) <= NEAR }

pub fn dot_at(page: &Page, hash: u64, at: Xy) -> Option<&Dot> { page.dots.iter().find(|d| d.said.hash == hash && near(d.at, at)) }

/// A point, to be found by.
fn spot(p: Xy) -> (i64, i64) { ((p.0 * 2.0).round() as i64, (p.1 * 2.0).round() as i64) }

fn unknown_shape(p: &Program) -> Vec<Found> { p.page.unknown.iter().map(|s| found(s.clone(), "unknown")).collect() }

/// A field's line ends where the whole's does: with a dot only if something of
/// it is dropped there, else beside the whole's dot.
fn ends_with_whole(p: &Program, hash: u64, at: Xy) -> bool {
    let (me, Some(own)) = (super::arrows::variable(p, hash), p.list.columns.get(&hash)) else { return false };
    let field = own.places.iter().any(|x| x.path.iter().any(|s| matches!(s, super::rustc::Step::Field(_))));
    // (Where the list of marks has a dot of it, that has to be on the page.)
    let listed = |row: usize| p.list.marks.iter().any(|m| m.kind == super::list::Kind::Dot && m.on == Some(hash) && m.rows.is_some_and(|r| r.0 == row));
    field && p.page.dots.iter().any(|d| (d.at.1 - at.1).abs() < 1.0 && d.said.hash != hash && super::arrows::variable(p, d.said.hash) == me && !listed(d.said.line))
}

fn line_loose(p: &Program) -> Vec<Found> {
    let page = &p.page;
    let mut out = Vec::new();
    for s in &page.strokes {
        // A line goes on in the next stretch of itself.
        let goes_on = |at: Xy, end: fn(&Stroke) -> Xy| page.strokes.iter().any(|o| o.said.hash == s.said.hash && near(end(o), at));
        for &(start, _) in &s.inlets {
            if !goes_on(start, Stroke::last) && dot_at(page, s.said.hash, start).is_none() {
                out.push(found(&s.said.id, format!("inlet starts at {start:?}")));
            }
        }
        for (at, which, on) in [(s.first(), "starts", goes_on(s.first(), Stroke::last)), (s.last(), "ends", goes_on(s.last(), Stroke::first))] {
            if !on && dot_at(page, s.said.hash, at).is_none() && !(which == "ends" && ends_with_whole(p, s.said.hash, at)) { out.push(found(&s.said.id, format!("{which} at {at:?}"))); }
        }
    }
    out
}

fn fork_without_dot(p: &Program) -> Vec<Found> {
    let mut at: BTreeMap<(u64, bool, (i64, i64)), Vec<&Stroke>> = BTreeMap::new();
    for s in &p.page.strokes {
        at.entry((s.said.hash, true, spot(s.first()))).or_default().push(s);
        at.entry((s.said.hash, false, spot(s.last()))).or_default().push(s);
    }
    at.into_iter().filter(|(_, s)| s.len() > 1).filter_map(|((hash, starts, _), s)| {
        let here = if starts { s[0].first() } else { s[0].last() };
        dot_at(&p.page, hash, here).is_none().then(|| found(&s[0].said.id, format!("{} lines {} at {here:?}", s.len(), if starts { "part" } else { "meet" })))
    }).collect()
}

/// The rows from which on to which two pieces are on one spot: how long.
fn together(s: (Xy, Xy), t: (Xy, Xy)) -> f64 {
    let (top, end) = (s.0.1.max(t.0.1), s.1.1.min(t.1.1));
    let x = |s: (Xy, Xy), y: f64| if s.1.1 == s.0.1 { s.0.0 } else { s.0.0 + (s.1.0 - s.0.0) * (y - s.0.1) / (s.1.1 - s.0.1) };
    if [top, end].iter().all(|y| (x(s, *y) - x(t, *y)).abs() < 2.0) { end - top } else { 0.0 }
}

/// (Two ways of one column part and meet: there they are close, but nowhere
/// at the two ends of a longer stretch.)
fn lines_on_one_another(p: &Program) -> Vec<Found> {
    let s = &p.page.strokes;
    let mut out = Vec::new();
    for (i, a) in s.iter().enumerate() {
        for b in &s[i + 1..] {
            if a.last().1 < b.first().1 || b.last().1 < a.first().1 { continue }
            let own = a.said.hash == b.said.hash;
            let on = a.segments().flat_map(|x| b.segments().map(move |y| (x, y)))
                .any(|(x, y)| if own { together(x, y) > 3.0 } else { gap(x, y) < 1.0 });
            if on { out.push(found(&a.said.id, format!("runs on {}", b.said.id))); }
        }
    }
    out
}

fn dots_on_one_spot(p: &Program) -> Vec<Found> {
    let d = &p.page.dots;
    d.iter().enumerate().flat_map(|(i, a)| d[i + 1..].iter().filter(move |b| far(a.at, b.at) < DOT)
        .map(move |b| found(&a.said.id, format!("under {} at {:?}", b.said.id, a.at)))).collect()
}

/// Something shows at the dot: lines part, join, start, end or change there,
/// or an arrow or a tick is at it.
pub fn something_shows(page: &Page, d: &Dot) -> bool {
    let own = || page.strokes.iter().filter(|s| s.said.hash == d.said.hash);
    let (into, out): (Vec<_>, Vec<_>) = (own().filter(|s| near(s.last(), d.at)).collect(), own().filter(|s| near(s.first(), d.at)).collect());
    let look = |s: &&Stroke, start: bool| (if start { s.brushes[0] } else { *s.brushes.last().unwrap() }, s.waits, s.said.pale);
    let changes = match (into.as_slice(), out.as_slice()) { ([], []) => false, ([a], [b]) => look(a, false) != look(b, true), _ => true };
    changes || page.ticks.iter().any(|t| t.hash == d.said.hash && near(t.from, d.at))
        || page.arrows.iter().any(|a| a.tips.iter().chain([&a.tail()]).any(|e| far(*e, d.at) < 9.0))
}

fn tick_loose(p: &Program) -> Vec<Found> {
    p.page.ticks.iter().filter(|t| dot_at(&p.page, t.hash, t.from).is_none() || far(t.from, t.to) < DOT)
        .map(|t| found(column(p, t.hash), format!("a tick at {:?}", t.from))).collect()
}

/// A last use through a reference can bring the holder's line to
/// the dot on the upright itself. Test all of the exposed segment,
/// including right up to that circle. An unrelated crossing or a
/// shared vertical behind the dot still counts.
fn covers(u: (Xy, Xy), (a, b): (Xy, Xy), joint: impl Fn(Xy) -> bool) -> bool {
    if gap(u, (a, b)) >= 2.0 { return false; }
    let trim = |p| if off(p, u) <= NEAR && joint(p) { DOT } else { 0.0 };
    let (first, last, length) = (trim(a), trim(b), far(a,b));
    if first + last >= length { return false; }
    let at = |d: f64| (a.0 + (b.0-a.0)*d/length, a.1 + (b.1-a.1)*d/length);
    gap(u, (at(first), at(length-last))) < 2.0
}

#[test]
fn a_reference_line_can_end_at_a_dot_on_the_strand_but_cannot_run_along_it() {
    let rail = ((25.,0.), (25.,60.));
    let end = (25.,30.);
    let last = ((0.,20.),end);
    assert!(!covers(rail,last,|p| p==end));
    assert!(covers(rail,last,|_|false));
    assert!(covers(rail,((24.,5.),end),|p| p==end));
    assert!(covers(rail,((10.,20.),(30.,20.)),|_|false));
    assert!(covers(rail,((10.,30.),(30.,30.)),|p| p==end));
}

fn bracket_loose(p: &Program) -> Vec<Found> {
    let page = &p.page;
    let mut out = Vec::new();
    for b in &page.brackets {
        for end in [b.points[0], b.points[b.points.len() - 1]] {
            if dot_at(page, b.said.hash, end).is_none() && !ends_with_whole(p, b.said.hash, end) { out.push(found(&b.said.id, format!("an end at {end:?}, where no dot is"))); }
        }
        // Its upright part, beside all of its column's lanes.
        let upright = pieces(&b.points).filter(|(p, q)| (p.0 - q.0).abs() < NEAR && (p.1 - q.1).abs() > DOT);
        for u in upright {
            if let Some(s) = page.strokes.iter().find(|s| s.segments().any(|q| covers(u, q,
                |p| s.said.hash == b.said.hash && dot_at(page,b.said.hash,p).is_some()))) {
                out.push(found(&b.said.id, format!("runs over {}", s.said.id)));
            }
        }
    }
    out
}

/// Test both endpoints and the whole length between them. A pointer
/// path could take a shortcut between two bends on the right line.
fn strays((a, b): (Xy, Xy), misses: impl Fn(Xy) -> bool) -> bool {
    let n = (far(a, b).ceil() as usize).max(1);
    (0..=n).any(|i| {
        let fraction = i as f64 / n as f64;
        misses((a.0 + (b.0 - a.0) * fraction, a.1 + (b.1 - a.1) * fraction))
    })
}

fn pointer_misses(p: &Program) -> Vec<Found> {
    let mut out = Vec::new();
    let mut missing: std::collections::BTreeSet<_> = p.list.of.iter()
        .filter(|(_, &i)| p.list.marks[i].kind == super::list::Kind::Line)
        .map(|(id, _)| id).collect();
    for s in &p.page.strokes {
        missing.remove(&s.said.id);
        let misses = |q| off_line(q, &s.touch) > 1.5;
        for &leg in &s.inlets {
            if strays(leg, misses) {
                out.push(found(&s.said.id, format!("inlet from {:?} to {:?} outside the pointer path", leg.0, leg.1)));
            }
        }
        let outside = |q| !s.segments().any(|seg| off(q, seg) <= 1.5);
        if s.touch.len() < 2 || s.touch.windows(2).any(|p| strays((p[0], p[1]), outside))
            || s.points.windows(2).any(|p| strays((p[0], p[1]), misses)) {
            out.push(found(&s.said.id, format!("found along {:?}, drawn along {:?}", s.touch, s.points)));
        }
    }
    // Losing the only polyline leaves a group with the right ID but
    // neither a stroke nor a target. The reader cannot make a Stroke.
    out.extend(missing.into_iter().map(|id| found(id, "no drawn line for this target")));
    out
}

fn off_the_page(p: &Program) -> Vec<Found> {
    let page = &p.page;
    let out = |q: Xy| !(0.0..=page.width).contains(&q.0) || !(0.0..=page.height).contains(&q.1);
    let corners = |a: &super::read::Area| vec![(a.left, a.top), (a.right, a.bottom)];
    let all = page.strokes.iter().map(|s| (&s.said, s.points.clone()))
        .chain(page.strokes.iter().flat_map(|s| s.inlets.iter().map(move |(p, q)| (&s.said, vec![*p, *q]))))
        .chain(page.dots.iter().map(|d| (&d.said, vec![(d.at.0 - DOT, d.at.1 - DOT), (d.at.0 + DOT, d.at.1 + DOT)])))
        .chain(page.arrows.iter().map(|a| (&a.said, a.shaft.iter().flat_map(|s| [s.0, s.1]).chain(a.tips.iter().copied()).collect())))
        .chain(page.brackets.iter().map(|b| (&b.said, b.points.clone())))
        .chain(page.signs.iter().map(|s| (&s.said, corners(&s.area)))).chain(page.headers.iter().map(|h| (&h.said, corners(&h.area))))
        .chain(page.frames.iter().map(|f| (&f.said, corners(&f.area))));
    all.filter_map(|(said, points)| points.into_iter().find(|q| out(*q) || q.0.is_nan() || q.1.is_nan()).map(|q| found(&said.id, format!("at {q:?} of {} × {}", page.width, page.height)))).collect()
}

/// A column by its name, for a message about a mark that has none.
pub fn column(p: &Program, hash: u64) -> String { p.page.headers.iter().find(|h| h.said.hash == hash).map_or_else(|| format!("column {hash}"), |h| h.said.id.trim_start_matches("hdr:").to_owned()) }
