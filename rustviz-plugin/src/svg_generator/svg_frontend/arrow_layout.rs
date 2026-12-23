//! Where the arrows run. Every dot stands when this is asked. The arrows are
//! placed one by one, the shortest first, each on the way that disturbs least
//! what stands; then each once more, now that all stand, until none finds a better one. Nothing is drawn to
//! be looked at and drawn again. Standard library only.
use std::collections::BTreeMap;

pub(crate) type P = (f64, f64);
pub(crate) type Key = (usize, usize);

/// From the centre of one dot to the centre of another.
pub(crate) struct Between { pub key: Key, pub tail: P, pub head: P }

/// A call's ƒ with its short arrow beside a dot: the stretch of the row it
/// takes on the side it likes best, and on the other. Or an arrow to the
/// caller, which turns up at its end.
pub(crate) struct Side { pub key: Key, pub dot: P, pub likes: (f64, f64), pub other: (f64, f64), pub turns: bool }

/// What stands and doesn't move.
#[derive(Default)]
pub(crate) struct Scene {
    pub dots: Vec<P>,
    /// The calls' ƒ: on their dots, or so far below them (above, if less than 0).
    pub signs: Vec<Corner>,
    /// The dots with a call's ƒ and its short arrow beside them (`Side`).
    pub calls: Vec<P>,
    /// Whether the rows are as they will be: no arrow gets another one.
    pub settled: bool,
    /// The arrows from and to the caller: left, top, right, bottom.
    pub fixed: Vec<(f64, f64, f64, f64)>,
    /// The columns' own lines.
    pub lines: Vec<(P, P)>,
    /// How many blank rows follow a row already, by its y.
    pub blank: BTreeMap<i64, usize>,
}

#[derive(Default, Debug)]
pub(crate) struct Laid {
    /// From tail to head, corner by corner.
    pub routes: BTreeMap<Key, Vec<P>>,
    /// Whether it goes on the side it doesn't like best, and how far below
    /// its dot.
    pub sides: BTreeMap<Key, (bool, f64)>,
    /// Blank rows needed below a row, by the row's y.
    pub extra: BTreeMap<i64, usize>,
    /// The way each arrow took.
    pub taken: BTreeMap<usize, usize>,
}

/// The distance of two rows, and of two tracks between them.
const ROW: f64 = 30.0;
const TRACK: f64 = ROW / 2.0;
/// How far along the row a leg from a dot to a track runs.
const LEG: f64 = 20.0;
const STEEP: f64 = 13.0;

/// What a way costs that...
mod cost {
    /// ... lies on another arrow,
    pub const SAME: f64 = 1000.0;
    /// ... puts a sign on another,
    pub const OVER: f64 = 300.0;
    /// ... runs through a dot that isn't its own,
    pub const DOT: f64 = 150.0;
    /// ... crosses another arrow,
    pub const CROSS: f64 = 80.0;
    /// ... runs through a sign or an arrow from or to the caller,
    pub const SIGN: f64 = 40.0;
    /// ... turns up to the caller right below another mark, as if it went there,
    pub const POINTS: f64 = 30.0;
    /// ... leaves or reaches a dot right beside another arrow,
    pub const CLOSE: f64 = 35.0;
    /// ... runs along a line that slants away from a fork, or puts its head on
    /// another arrow's at the same dot,
    pub const ALONG: f64 = 28.0;
    pub const HEADS: f64 = 24.0;
    /// ... needs a blank row,
    pub const BLANK: f64 = 30.0;
    /// ... hops over a dot on its row,
    pub const HOP: f64 = 8.0;
    /// ... has a corner, or runs above its row (the next one's is empty more
    /// often).
    pub const CORNER: f64 = 3.0;
    pub const ABOVE: f64 = 4.0;
}

/// A corner: its x, the row it hangs on, and how far below that row.
pub(crate) type Corner = (f64, f64, f64);

/// A way an arrow can take, and the blank row it needs below a row.
#[derive(Clone)]
struct Way { corners: Vec<Corner>, blank: Option<f64>, fee: f64 }

fn ways(a: &Between, blank: &BTreeMap<i64, usize>) -> Vec<Way> {
    let (t, h) = (a.tail, a.head);
    let (tail, head) = ((t.0, t.1, 0.0), (h.0, h.1, 0.0));
    let s = (h.0 - t.0).signum();
    let w = (h.0 - t.0).abs();
    let way = |mid: Vec<Corner>, blank: Option<f64>, fee: f64| Way { fee: fee + mid.len() as f64 * cost::CORNER, corners: [vec![tail], mid, vec![head]].concat(), blank };
    // Down (or up) to a track, along it and back. (Too narrow for two legs:
    // one corner.)
    let reach = |row: f64, d: f64, leg: f64| if w < 3.2 * LEG { vec![((t.0 + h.0) / 2.0, row, d)] } else { vec![(t.0 + s * leg, row, d), (h.0 - s * leg, row, d)] };
    let track = |row: f64, d: f64| reach(row, d, LEG);
    if t.1 == h.1 {
        let mut out = vec![way(Vec::new(), None, 0.0), way(track(t.1, TRACK), None, 0.0), way(track(t.1, -TRACK), None, cost::ABOVE)];
        // (The second track also by a steeper way: there and back between the
        // same two dots would run into each other. The third one is too steep
        // to run beside that.)
        for (k, leg) in (2..=6).map(|k| (k, LEG)).chain([(2, STEEP)]) {
            let d = k as f64 * TRACK;
            // (Never on another row: that far down only over blank ones.)
            let more = (d / ROW).floor() - blank.get(&(t.1.round() as i64)).copied().unwrap_or(0) as f64;
            out.push(way(reach(t.1, d, leg), (more > 0.0).then_some(more), k as f64 + cost::BLANK * (d / ROW).floor()));
        }
        return out;
    }
    let down = (h.1 - t.1).signum();
    if w < 1.0 {
        // In one column: around what stands between.
        return [1.0, -1.0, 2.0, -2.0].into_iter().map(|side: f64| {
            let x = t.0 + side.signum() * (10.0 + 15.0 * side.abs());
            way(vec![(x, t.1, down * 10.0), (x, h.1, -down * 10.0)], None, 4.0 * side.abs() + if side < 0.0 { 2.0 } else { 0.0 })
        }).collect();
    }
    let leg = LEG.min(w / 2.0);
    let far = ((h.1 - t.1).abs() / ROW).min(4.0);
    vec![
        // Slanting only at the tail, only at the head, or all the way.
        way(vec![(t.0 + s * leg, h.1, 0.0)], None, 2.0 * far),
        way(vec![(h.0 - s * leg, t.1, 0.0)], None, 2.0 * far + 1.0),
        way(Vec::new(), None, if far > 1.0 { 4.0 } else { 7.0 }),
        // Along a track beside the tail's row or the head's.
        way(vec![(t.0 + s * leg, t.1, down * TRACK), (h.0 - s * leg, t.1, down * TRACK)], None, 2.0 * far),
        way(vec![(t.0 + s * leg, h.1, -down * TRACK), (h.0 - s * leg, h.1, -down * TRACK)], None, 2.0 * far),
        way(vec![(t.0 + s * leg, h.1, down * TRACK), (h.0 - s * leg, h.1, down * TRACK)], None, 2.0 * far + 2.0),
        way(vec![(t.0 + s * leg, t.1, -down * TRACK), (h.0 - s * leg, t.1, -down * TRACK)], None, 2.0 * far + 2.0),
    ]
}

fn dist(a: P, b: P) -> f64 { (a.0 - b.0).hypot(a.1 - b.1) }

/// How far a point is from a stretch.
fn off(p: P, (a, b): (P, P)) -> f64 {
    let l = (b.0 - a.0).powi(2) + (b.1 - a.1).powi(2);
    let t = if l == 0.0 { 0.0 } else { (((p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)) / l).clamp(0.0, 1.0) };
    dist(p, (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)))
}

fn cross((a, b): (P, P), (c, d): (P, P)) -> bool {
    let o = |p: P, q: P, r: P| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    o(a, b, c) * o(a, b, d) < -1e-6 && o(c, d, a) * o(c, d, b) < -1e-6
}

/// Points along a route, 3 px apart.
fn along(route: &[P]) -> Vec<P> {
    stretches(route).flat_map(|(a, b)| {
        let n = (dist(a, b) / 3.0).ceil().max(1.0) as usize;
        (0..n).map(move |i| { let t = i as f64 / n as f64; (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)) })
    }).collect()
}

fn stretches(p: &[P]) -> impl Iterator<Item = (P, P)> + '_ { p.windows(2).map(|w| (w[0], w[1])) }

/// What stands, with the blank rows put in so far.
struct Table<'a> { scene: &'a Scene, blank: BTreeMap<i64, usize>, placed: Vec<Vec<Corner>> }

impl Table<'_> {
    /// Where a row is by now.
    fn at(&self, row: f64) -> f64 { row + self.blank.range(..row.round() as i64).map(|b| *b.1 as f64 * ROW).sum::<f64>() }

    fn points(&self, corners: &[Corner]) -> Vec<P> { corners.iter().map(|&(x, row, d)| (x, self.at(row) + d)).collect() }

    fn price(&self, way: &Way) -> f64 {
        let route = self.points(&way.corners);
        let (tail, head) = (route[0], route[route.len() - 1]);
        let (top, end) = route.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        let (left, right) = route.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
        let mine = |p: P| dist(p, tail) < 1.0 || dist(p, head) < 1.0;
        let level = |(a, b): (P, P)| a.1 == b.1;
        let points = along(&route);
        let mut sum = way.fee;
        for &q in &self.scene.dots {
            let q = (q.0, self.at(q.1));
            if q.1 < top - 12.0 || q.1 > end + 12.0 || q.0 < left - 12.0 || q.0 > right + 12.0 || mine(q) { continue; }
            // (On its own row it hops.)
            if stretches(&route).any(|s| off(q, s) < 9.5 && !(level(s) && s.0.1 == q.1)) { sum += cost::DOT; }
            else if stretches(&route).any(|s| level(s) && s.0.1 == q.1 && q.0 > s.0.0.min(s.1.0) && q.0 < s.0.0.max(s.1.0)) { sum += cost::HOP; }
        }
        for &(x, row, d) in &self.scene.signs {
            let dot = (x, self.at(row));
            // (On its own dot; one above it is in the way there too.)
            if d == 0.0 && mine(dot) { continue; }
            let q = (x, dot.1 + d);
            if stretches(&route).any(|s| !(d != 0.0 && level(s) && s.0.1 == dot.1) && [(4.0, -9.0), (0.0, 0.0), (-3.0, 6.0)].iter().any(|&(x, y)| off((q.0 + x, q.1 + y), s) < 5.0)) { sum += cost::SIGN; }
        }
        // (A dot whose call's ƒ stands beside it: over the dot is over the ƒ,
        // on either side.)
        for &q in &self.scene.calls {
            let q = (q.0, self.at(q.1));
            if !mine(q) && stretches(&route).any(|s| level(s) && s.0.1 == q.1 && q.0 > s.0.0.min(s.1.0) && q.0 < s.0.0.max(s.1.0)) { sum += cost::SIGN; }
        }
        for &(l, t, r, b) in &self.scene.fixed {
            let mid = self.at((t + b) / 2.0);
            let h = (b - t) / 2.0;
            if points.iter().any(|p| p.0 > l + 3.0 && p.0 < r + 2.0 && (p.1 - mid).abs() < h) { sum += cost::SIGN; }
        }
        // (Level ones only cross.)
        for &(a, b) in &self.scene.lines {
            if (a.1 - b.1).abs() < 1.0 { continue; }
            let line = ((a.0, self.at(a.1)), (b.0, self.at(b.1)));
            // (At its own dot: it leaves or arrives at less than 30 degrees
            // off. Beside an upright one its head hides something, and a shaft
            // that goes down with it over rows.)
            let upright = (a.0 - b.0).abs() < 1.0;
            let long = dist(tail, route[1]) > 1.5 * ROW;
            let (ends, near) = if upright { (&[(head, route[route.len() - 2]), (tail, route[1])][..if long { 2 } else { 1 }], 0.35) } else { (&[(tail, route[1]), (head, route[route.len() - 2])][..], 0.5) };
            let beside = ends.iter().any(|&(at, next)| {
                let Some((from, to)) = [line, (line.1, line.0)].into_iter().find(|l| dist(l.0, at) < 8.0) else { return false };
                let ((x, y), (u, v)) = ((next.0 - at.0, next.1 - at.1), (to.0 - from.0, to.1 - from.1));
                let long = x.hypot(y) * u.hypot(v);
                x * u + y * v > 0.0 && (x * v - y * u).abs() < near * long
            });
            if beside || !upright && points.iter().filter(|&&p| !mine(p) && dist(p, tail) > 6.0 && dist(p, head) > 6.0 && off(p, line) < 4.0).count() > 3 { sum += cost::ALONG; }
        }
        for other in &self.placed {
            let other = self.points(other);
            if other.iter().all(|p| p.1 < top - 12.0) || other.iter().all(|p| p.1 > end + 12.0) { continue; }
            sum += stretches(&route).map(|a| stretches(&other).filter(|&b| cross(a, b)).count()).sum::<usize>() as f64 * cost::CROSS;
            // (Two at one dot from nearly the same direction, a head among them.)
            let away = |p: &[P], at: P| if dist(p[0], at) < 1.0 { Some((p[1], false)) } else if dist(p[p.len() - 1], at) < 1.0 { Some((p[p.len() - 2], true)) } else { None };
            for at in [tail, head] {
                if let (Some((a, x)), Some((b, y))) = (away(&route, at), away(&other, at)) {
                    let turn = ((a.1 - at.1).atan2(a.0 - at.0) - (b.1 - at.1).atan2(b.0 - at.0)).abs();
                    if (x || y) && turn.min(std::f64::consts::TAU - turn) < 0.5 { sum += cost::HEADS; }
                }
            }
            // (Where both start or end at one dot they are close for a bit.)
            let shared: Vec<P> = [tail, head].into_iter().filter(|&p| [other[0], other[other.len() - 1]].iter().any(|&q| dist(p, q) < 1.0)).collect();
            let gap = |p: P| stretches(&other).map(|s| off(p, s)).fold(f64::MAX, f64::min);
            // (So they are where one passes the other's dot.)
            let met: Vec<P> = [tail, head].into_iter().filter(|&p| gap(p) < 1.0)
                .chain([other[0], other[other.len() - 1]].into_iter().filter(|&q| stretches(&route).any(|s| off(q, s) < 1.0))).collect();
            let (inner, outer): (Vec<P>, Vec<P>) = points.iter().copied().partition(|&p| met.iter().any(|&q| dist(p, q) < if shared.iter().any(|&s| dist(s, q) < 1.0) { 26.0 } else { 12.0 }));
            if outer.iter().filter(|&&p| gap(p) < 7.0).count() > 8 { sum += cost::SAME; }
            if inner.iter().filter(|&&p| shared.iter().all(|&q| dist(p, q) > 13.0) && gap(p) < 3.0).count() > 2 { sum += cost::CLOSE; }
        }
        sum
    }
}

/// An arrow on one of its ways.
#[derive(Clone)]
struct Placed { key: Key, n: usize, way: Way }

/// The blank rows the ways ask for, by the row above.
fn need(scene: &Scene, placed: &[Placed], tails: &BTreeMap<Key, i64>) -> BTreeMap<i64, usize> {
    let mut blank: BTreeMap<i64, usize> = BTreeMap::new();
    if scene.settled { return blank; }
    for p in placed { if let Some(n) = p.way.blank { let b = blank.entry(tails[&p.key]).or_default(); *b = (*b).max(n as usize); } }
    blank
}

impl Table<'_> {
    /// Each of these once; then, with all in place, each once more, as long as
    /// one finds a better way: the first ones couldn't know what came after
    /// them, and a blank row one of them asked for can be gone again. (`set`:
    /// the way one has already.)
    fn settle(&mut self, these: &[&Between], tails: &BTreeMap<Key, i64>, chosen: &mut Vec<Placed>, set: &dyn Fn(&Between) -> Option<usize>) {
        for _ in 0..5 {
            let mut moved = false;
            for a in these {
                let had = chosen.iter().position(|c| c.key == a.key).map(|i| chosen.remove(i));
                let fixed = set(a);
                if let (Some(had), Some(_)) = (&had, fixed) { chosen.push(had.clone()); continue; }
                self.placed = chosen.iter().map(|c| c.way.corners.clone()).collect();
                let mut best: Option<(f64, Placed)> = None;
                for (n, way) in ways(a, &self.scene.blank).into_iter().enumerate().filter(|(n, _)| fixed.is_none_or(|t| t == *n)) {
                    chosen.push(Placed { key: a.key, n, way });
                    self.blank = need(self.scene, chosen, tails);
                    let Some(this) = chosen.pop() else { continue };
                    // (What it has it keeps, unless another is better.)
                    let price = self.price(&this.way) - if had.as_ref().is_some_and(|h| h.n == n) { 1.0 } else { 0.0 };
                    if best.as_ref().is_none_or(|b| price < b.0) { best = Some((price, this)); }
                }
                let Some((_, this)) = best else { continue };
                moved |= had.is_none_or(|h| h.n != this.n);
                chosen.push(this);
            }
            if !moved { break; }
        }
    }

    /// What some of them cost together, each among all others.
    fn sum(&mut self, chosen: &[Placed], tails: &BTreeMap<Key, i64>, near: &[Key]) -> f64 {
        self.blank = need(self.scene, chosen, tails);
        (0..chosen.len()).filter(|&i| near.contains(&chosen[i].key)).map(|i| {
            self.placed = chosen.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, c)| c.way.corners.clone()).collect();
            self.price(&chosen[i].way)
        }).sum()
    }
}

/// `taken`: the way each arrow (by its event) took when the rows were planned.
/// It takes it again, now that the blank rows it asked for are there.
pub(crate) fn lay(scene: &Scene, between: &[Between], beside: &[Side], taken: &BTreeMap<usize, usize>) -> Laid {
    let mut table = Table { scene, blank: BTreeMap::new(), placed: Vec::new() };
    let mut order: Vec<&Between> = between.iter().collect();
    // Level ones first, the narrow before the wide, which then run around them.
    order.sort_by(|a, b| {
        let size = |x: &Between| ((x.tail.1 - x.head.1).abs(), (x.tail.0 - x.head.0).abs());
        size(a).partial_cmp(&size(b)).unwrap_or(std::cmp::Ordering::Equal).then(a.key.cmp(&b.key))
    });
    let tails: BTreeMap<Key, i64> = order.iter().map(|a| (a.key, a.tail.1.round() as i64)).collect();
    let mut chosen: Vec<Placed> = Vec::new();
    table.settle(&order, &tails, &mut chosen, &|a| taken.get(&a.key.0).copied());
    // Where two still cross, more than one has to give way at once: one of them
    // takes another of its ways, and those around it settle anew. That stays if
    // it is better for all of them.
    for _ in 0..4 {
        let routes: Vec<Vec<P>> = { table.blank = need(scene, &chosen, &tails); chosen.iter().map(|c| table.points(&c.way.corners)).collect() };
        let crossed: Vec<Key> = (0..chosen.len()).filter(|&i| !taken.contains_key(&chosen[i].key.0) && (0..chosen.len()).any(|j| i != j && stretches(&routes[i]).any(|a| stretches(&routes[j]).any(|b| cross(a, b))))).map(|i| chosen[i].key).collect();
        let mut better = false;
        for key in crossed.into_iter().take(12) {
            let Some(a) = order.iter().find(|a| a.key == key) else { continue };
            let (top, end) = (a.tail.1.min(a.head.1) - 2.0 * ROW, a.tail.1.max(a.head.1) + 2.0 * ROW);
            let around: Vec<&Between> = order.iter().copied().filter(|b| b.tail.1.min(b.head.1) <= end && b.tail.1.max(b.head.1) >= top).collect();
            let near: Vec<Key> = around.iter().map(|b| b.key).collect();
            let mut best = (table.sum(&chosen, &tails, &near) - 1.0, None);
            for (n, way) in ways(a, &scene.blank).into_iter().enumerate() {
                if chosen.iter().any(|c| c.key == key && c.n == n) { continue; }
                let mut other = chosen.clone();
                for c in &mut other { if c.key == key { *c = Placed { key, n, way: way.clone() }; } }
                table.settle(&around, &tails, &mut other, &|b| if b.key == key { Some(n) } else { taken.get(&b.key.0).copied() });
                let sum = table.sum(&other, &tails, &near);
                if sum < best.0 { best = (sum, Some(other)); }
            }
            if let Some(other) = best.1 { chosen = other; better = true; }
        }
        if !better { break; }
    }
    let mut laid = Laid { taken: chosen.iter().map(|c| (c.key.0, c.n)).collect(), ..Laid::default() };
    table.blank = need(scene, &chosen, &tails);
    // The signs beside their dots, around the arrows.
    let mut boxes: Vec<(f64, f64, f64, f64)> = scene.fixed.iter().map(|b| { let d = table.at((b.1 + b.3) / 2.0) - (b.1 + b.3) / 2.0; (b.0, b.1 + d, b.2, b.3 + d) }).collect();
    // What an arrow to the caller could seem to go to, and where such arrows
    // point.
    let marks: Vec<P> = scene.dots.iter().copied().chain(beside.iter().filter(|s| !s.turns).map(|s| ((s.likes.0 + s.likes.1) / 2.0 + if s.likes.0 > s.dot.0 { 9.0 } else { -9.0 }, s.dot.1))).collect();
    let mut tips: Vec<P> = Vec::new();
    let routes: Vec<Vec<P>> = chosen.iter().map(|c| table.points(&c.way.corners)).collect();
    for s in beside {
        let y = table.at(s.dot.1);
        let mut best: Option<(f64, bool, f64)> = None;
        let (up, tracks) = if s.turns { (18.0, vec![0.0, TRACK]) } else { (9.0, vec![0.0, TRACK, -TRACK, 1.6 * TRACK, -1.6 * TRACK]) };
        let down = if s.turns { 4.0 } else { 9.0 };
        for (n, d) in tracks.into_iter().enumerate() {
            for other in [false, true] {
                let (l, r) = if other { s.other } else { s.likes };
                let area = (l, y + d - up, r, y + d + down);
                let bend = if l > s.dot.0 { r - 6.0 } else { l + 6.0 };
                let mut price = n as f64 * 6.0 + if other { 5.0 } else { 0.0 };
                price += routes.iter().filter(|p| stretches(p).any(|q| (1..=5).any(|i| {
                    let x = l + (r - l) * i as f64 / 6.0;
                    // (Close to its dot everything meets.)
                    (x - s.dot.0).abs() > 8.0 && off((x, y + d * ((x - s.dot.0).abs() / (r - l)).min(1.0)), q) < 7.0
                }) || s.turns && [6.0, 14.0].iter().any(|&u| off((bend, y + d - u), q) < 7.0))).count() as f64 * cost::CROSS;
                // (A line that slants away from a fork, or a reference's bracket.)
                let sign = (if l > s.dot.0 { r - 6.0 } else { l + 6.0 }, y + d);
                // (Its arrow may cross an upright line, but not run along a slanting one.)
                let part = |t: f64| (s.dot.0 + (sign.0 - s.dot.0) * t, y + d * t);
                let glyph = [(sign.0 + 4.0, sign.1 - 9.0), sign, (sign.0 - 3.0, sign.1 + 6.0)];
                let runs = |q: &(P, P), p: &[P]| p.iter().any(|&p| off(p, ((q.0.0, table.at(q.0.1)), (q.1.0, table.at(q.1.1)))) < 4.0);
                if !s.turns && scene.lines.iter().any(|q| runs(q, &glyph) || (q.0.0 - q.1.0).abs() > 1.0 && runs(q, &[part(0.5), part(0.7)])) { price += cost::SIGN; }
                // (Its ƒ rises above the row: an arrow close above meets it too.)
                if !s.turns && routes.iter().any(|p| stretches(p).any(|q| glyph.iter().any(|&g| off(g, q) < 5.0))) { price += cost::SIGN; }
                // (Two signs between two dots may stand close.)
                price += boxes.iter().filter(|b| b.0 < area.2 - 2.5 && b.2 > area.0 + 2.5 && b.1 < area.3 - 1.0 && b.3 > area.1 + 1.0).count() as f64 * cost::OVER;
                price += scene.dots.iter().filter(|q| { let q = (q.0, table.at(q.1)); q.0 > area.0 - 4.0 && q.0 < area.2 + 4.0 && dist(q, (s.dot.0, y)) > 1.0 && q.1 > area.1 - 3.0 && q.1 < area.3 + 3.0 }).count() as f64 * cost::SIGN;
                // (Right above its tip: up to where the next mark would be.)
                let above = |(x, at): P| (x - bend).abs() < 12.0 && at < y + d - up && at > y + d - up - 20.0;
                if s.turns {
                    let over = [6.0, 14.0].map(|u| (bend, y + d - up - u));
                    let hit = marks.iter().any(|m| above((m.0, table.at(m.1)))) || boxes.iter().any(|b| b.0 < bend && bend < b.2 && over.iter().any(|p| b.1 < p.1 && p.1 < b.3))
                        || routes.iter().any(|p| stretches(p).any(|q| over.iter().any(|&p| off(p, q) < 7.0)))
                        || scene.lines.iter().any(|q| over.iter().any(|&p| off(p, ((q.0.0, table.at(q.0.1)), (q.1.0, table.at(q.1.1)))) < 6.0));
                    if hit { price += cost::POINTS; }
                } else if tips.iter().any(|t| t.0 > area.0 - 2.0 && t.0 < area.2 + 2.0 && t.1 > area.1 && t.1 - 16.0 < area.3) { price += cost::POINTS; }
                if best.is_none_or(|b| price < b.0) { best = Some((price, other, d)); }
            }
        }
        let Some((_, other, d)) = best else { continue };
        let (l, r) = if other { s.other } else { s.likes };
        if s.turns { tips.push((if l > s.dot.0 { r - 6.0 } else { l + 6.0 }, y + d - up)); }
        boxes.push((l, y + d - up, r, y + d + down));
        laid.sides.insert(s.key, (other, d));
    }
    laid.routes = chosen.iter().map(|c| c.key).zip(routes).collect();
    laid.extra = table.blank.into_iter().filter(|b| b.1 > 0).collect();
    laid
}

/// A shaft drawn along a route: the path, its straight pieces, the centres of
/// its hops, and the head. The head's tip touches its dot; the tail starts at
/// its dot's edge, or beside the ƒ it leaves.
pub(crate) struct Shaft { pub path: String, pub pieces: Vec<(P, P)>, pub hops: Vec<(P, bool)>, pub head: [P; 3] }

/// `gap`: from the head's dot to the head's base.
pub(crate) fn shaft(route: &[P], dots: &dyn Fn(P) -> bool, on_row: &[P], others: &[Vec<P>], gap: f64) -> Shaft {
    let mut p = route.to_vec();
    let n = p.len();
    let towards = |a: P, b: P, d: f64| { let l = dist(a, b).max(1e-9); (a.0 + (b.0 - a.0) / l * d, a.1 + (b.1 - a.1) / l * d) };
    let (tail, end) = (p[0], p[n - 1]);
    p[0] = towards(tail, p[1], if dots(tail) { 5.25 } else { 11.0 });
    let base = towards(end, p[n - 2], gap);
    let l = dist(p[n - 2], end).max(1e-9);
    let (cos, sin) = ((end.0 - p[n - 2].0) / l, (end.1 - p[n - 2].1) / l);
    p[n - 1] = base;
    let head = [(base.0 + 6.0 * sin, base.1 - 6.0 * cos), (base.0 + 12.75 * cos, base.1 + 12.75 * sin), (base.0 - 6.0 * sin, base.1 + 6.0 * cos)];
    let r = 10.0;
    let mut path = format!("M {} {}", p[0].0, p[0].1);
    let (mut pieces, mut hops) = (Vec::new(), Vec::new());
    for (a, b) in stretches(&p) {
        let mut from = a;
        if a.1 == b.1 {
            let right = b.0 > a.0;
            let mut over: Vec<f64> = on_row.iter().filter(|q| (q.1 - a.1).abs() < 0.5 && q.0 > a.0.min(b.0) + r && q.0 < a.0.max(b.0) - r).map(|q| q.0).collect();
            over.sort_by(|x, y| if right { x.total_cmp(y) } else { y.total_cmp(x) });
            over.dedup();
            for x in over {
                // (Over it, unless another arrow runs there.)
                let up = !others.iter().any(|o| stretches(o).any(|s| off((x, a.1 - r), s) < 6.0)) || others.iter().any(|o| stretches(o).any(|s| off((x, a.1 + r), s) < 6.0));
                let d = if right { r } else { -r };
                path.push_str(&format!(" L {} {} A {r} {r} 0 0 {} {} {}", x - d, a.1, u8::from(right == up), x + d, a.1));
                pieces.push((from, (x - d, a.1)));
                hops.push(((x, a.1), up));
                from = (x + d, a.1);
            }
        }
        path.push_str(&format!(" L {} {}", b.0, b.1));
        pieces.push((from, b));
    }
    Shaft { path, pieces, hops, head }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arrow(n: usize, tail: P, head: P) -> Between { Between { key: (n, 0), tail, head } }

    #[test]
    fn two_arrows_between_two_dots_take_two_tracks() {
        let scene = Scene { dots: vec![(100.0, 65.0), (200.0, 65.0)], ..Default::default() };
        let laid = lay(&scene, &[arrow(1, (100.0, 65.0), (200.0, 65.0)), arrow(2, (200.0, 65.0), (100.0, 65.0))], &[], &BTreeMap::new());
        assert_eq!(laid.routes[&(1, 0)], [(100.0, 65.0), (200.0, 65.0)]);
        assert_eq!(laid.routes[&(2, 0)], [(200.0, 65.0), (180.0, 80.0), (120.0, 80.0), (100.0, 65.0)]);
        assert!(laid.extra.is_empty());
    }

    #[test]
    fn the_wide_one_runs_around_the_narrow_one() {
        let dots = vec![(100.0, 65.0), (200.0, 65.0), (300.0, 65.0), (400.0, 65.0)];
        let laid = lay(&Scene { dots, ..Default::default() }, &[arrow(1, (100.0, 65.0), (400.0, 65.0)), arrow(2, (300.0, 65.0), (200.0, 65.0))], &[], &BTreeMap::new());
        assert_eq!(laid.routes[&(2, 0)].len(), 2);
        assert_eq!(laid.routes[&(1, 0)].len(), 4);
    }

    #[test]
    fn a_blank_row_is_asked_for_only_where_every_track_is_taken() {
        let dots: Vec<P> = [65.0, 35.0, 95.0].into_iter().flat_map(|y| [100.0, 200.0, 300.0].map(|x| (x, y))).collect();
        let many: Vec<Between> = (0..4).map(|n| arrow(n, (100.0, 65.0), (300.0, 65.0))).collect();
        let laid = lay(&Scene { dots, ..Default::default() }, &many, &[], &BTreeMap::new());
        assert_eq!(laid.extra.keys().copied().collect::<Vec<_>>(), [65]);
        let ys: std::collections::BTreeSet<i64> = laid.routes.values().map(|r| r[1].1 as i64).collect();
        assert_eq!(ys.len(), 4);
    }

    #[test]
    fn three_give_way_together_where_two_cross() {
        // (`match (&left, &right) { (Some(a), Some(b)) .. }`: two lent on one
        // row to names on the next, and given back there.)
        let (l, r, a, b) = (100.0, 200.0, 400.0, 500.0);
        let dots = vec![(l, 65.0), (r, 65.0), (l, 95.0), (r, 95.0), (a, 95.0), (b, 95.0)];
        let all = [arrow(1, (l, 65.0), (a, 95.0)), arrow(2, (r, 65.0), (b, 95.0)), arrow(3, (a, 95.0), (l, 95.0)), arrow(4, (b, 95.0), (r, 95.0))];
        let laid = lay(&Scene { dots, ..Default::default() }, &all, &[], &BTreeMap::new());
        let routes: Vec<&Vec<P>> = laid.routes.values().collect();
        for i in 0..4 { for j in 0..i { assert!(!stretches(routes[i]).any(|p| stretches(routes[j]).any(|q| cross(p, q))), "{:?} {:?}", routes[i], routes[j]); } }
    }

    #[test]
    fn a_sign_goes_to_the_free_side() {
        let scene = Scene { dots: vec![(100.0, 65.0), (200.0, 65.0)], ..Default::default() };
        let side = Side { key: (9, 0), dot: (100.0, 65.0), likes: (105.0, 135.0), other: (65.0, 95.0), turns: false };
        assert_eq!(lay(&scene, &[arrow(1, (100.0, 65.0), (200.0, 65.0))], &[side], &BTreeMap::new()).sides[&(9, 0)], (true, 0.0));
    }

    #[test]
    fn two_arrows_of_one_dot_do_not_leave_on_top_of_each_other() {
        // (`let back = secret.map(|c| shift(c, 23));`: `c` comes from the
        // caller and goes into a call, beside the sign of what `back` gets.)
        let scene = Scene { dots: vec![(284.0, 665.0), (354.0, 665.0)], fixed: vec![(359.0, 653.0, 385.0, 669.0)], ..Default::default() };
        let back = Side { key: (1, 0), dot: (284.0, 665.0), likes: (289.0, 319.0), other: (249.0, 279.0), turns: false };
        let c = Side { key: (2, 0), dot: (354.0, 665.0), likes: (317.0, 349.0), other: (359.0, 394.0), turns: false };
        let laid = lay(&scene, &[], &[back, c], &BTreeMap::new());
        assert_eq!((laid.sides[&(1, 0)], laid.sides[&(2, 0)]), ((false, 0.0), (false, 0.0)));
    }
}
