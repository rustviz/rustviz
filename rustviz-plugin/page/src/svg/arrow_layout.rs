//! Where the arrows run. Every dot stands when this is asked. The arrows are
//! placed one by one, the shortest first, each on the way that disturbs least
//! what stands; then each once more, now that all stand, until none finds a better one. Nothing is drawn to
//! be looked at and drawn again. Standard library only.
use std::collections::{BTreeMap, HashMap};
use std::hash::{BuildHasherDefault, Hasher};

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
    if t == h {
        // The same place can be both source and destination. A short
        // loop keeps a visible tail and a full arrowhead on that dot.
        return [1.0, -1.0].into_iter().map(|side| {
            let x = t.0 + side * 26.0;
            way(vec![(x,t.1,13.0),(x,t.1,-13.0)],None,if side>0.0 {0.0} else {1.0})
        }).collect();
    }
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
struct Table<'a> {
    scene: &'a Scene,
    blank: BTreeMap<i64, usize>,
    /// Each arrow's ways, and what stands near enough to matter to any of
    /// them: all else costs nothing, wherever the blank rows are.
    ways: Vec<Vec<Way>>,
    near: Vec<Near>,
    /// What was worked out already, with the same blank rows: the layouts tried
    /// one after the other have nearly all in common.
    states: HashMap<Vec<(i64, usize)>, u32>,
    state: u32,
    alone: Known<(u32, u32), f64>,
    pairs: Known<(u64, u32), f64>,
}

type Known<K, V> = HashMap<K, V, BuildHasherDefault<Mix>>;
/// (A quick hash: a layout asks many million times.)
#[derive(Default)]
struct Mix(u64);
impl Hasher for Mix {
    fn finish(&self) -> u64 { self.0 ^ self.0 >> 29 }
    fn write(&mut self, bytes: &[u8]) { for b in bytes { self.write_u64(u64::from(*b)); } }
    fn write_u32(&mut self, n: u32) { self.write_u64(u64::from(n)); }
    fn write_u64(&mut self, n: u64) { self.0 = (self.0.rotate_left(23) ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15); }
}

/// Indices into the scene's lists, and other arrows.
#[derive(Default)]
struct Near { dots: Vec<usize>, signs: Vec<usize>, fixed: Vec<usize>, lines: Vec<usize>, arrows: Vec<usize> }

/// How far a way runs above or below its ends at most, and how close a thing
/// must be to it to cost something (`Table::alone`, `Table::pair`).
const REACH: f64 = 6.0 * TRACK;
const TOUCH: f64 = 30.0;

/// A route, from its first corner on, and the box around it.
struct Route { points: Vec<P>, left: f64, right: f64, top: f64, end: f64 }
impl Route {
    fn new(points: Vec<P>) -> Self {
        let (top, end) = points.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        let (left, right) = points.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
        Route { points, left, right, top, end }
    }
    fn ends(&self) -> [P; 2] { [self.points[0], self.points[self.points.len() - 1]] }
}

impl<'a> Table<'a> {
    fn new(scene: &'a Scene, order: &[&Between]) -> Self {
        // (Blank rows only move things apart that aren't on one row.)
        let span = |a: P, b: P| (a.1.min(b.1), a.1.max(b.1));
        let near = order.iter().enumerate().map(|(i, a)| {
            let (top, end) = span(a.tail, a.head);
            let (top, end) = (top - REACH - TOUCH, end + REACH + TOUCH);
            let meets = |(t, e): (f64, f64)| t <= end && e >= top;
            fn all<T>(of: &[T], is: impl Fn(&T) -> bool) -> Vec<usize> { of.iter().enumerate().filter(|x| is(x.1)).map(|x| x.0).collect() }
            Near {
                dots: all(&scene.dots, |q| meets((q.1, q.1))),
                signs: all(&scene.signs, |q| meets((q.1.min(q.1 + q.2), q.1.max(q.1 + q.2)))),
                fixed: all(&scene.fixed, |b| meets((b.1, b.3))),
                lines: all(&scene.lines, |l| meets(span(l.0, l.1))),
                arrows: order.iter().enumerate().filter(|(j, b)| { let (t, e) = span(b.tail, b.head); *j != i && meets((t - REACH, e + REACH)) }).map(|x| x.0).collect(),
            }
        }).collect();
        let mut table = Table { scene, blank: BTreeMap::new(), ways: order.iter().map(|a| ways(a, &scene.blank)).collect(), near,
            states: HashMap::new(), state: 0, alone: Known::default(), pairs: Known::default() };
        table.set_blank(BTreeMap::new());
        table
    }

    fn set_blank(&mut self, blank: BTreeMap<i64, usize>) {
        let next = self.states.len() as u32;
        self.state = *self.states.entry(blank.iter().map(|(r, n)| (*r, *n)).collect()).or_insert(next);
        self.blank = blank;
    }

    /// Where a row is by now.
    fn at(&self, row: f64) -> f64 { row + self.blank.range(..row.round() as i64).map(|b| *b.1 as f64 * ROW).sum::<f64>() }

    fn points(&self, corners: &[Corner]) -> Vec<P> { corners.iter().map(|&(x, row, d)| (x, self.at(row) + d)).collect() }

    /// What arrow `i` costs on its way `n` among the `chosen` others.
    fn price(&mut self, i: usize, n: usize, chosen: &Chosen) -> f64 {
        let (own, state) = ((i * WAYS + n) as u32, self.state);
        if self.pairs.len() > 4_000_000 { self.pairs.clear(); }
        let mut sum = match self.alone.get(&(own, state)) {
            Some(known) => *known,
            None => { let sum = self.alone(i, n); self.alone.insert((own, state), sum); sum }
        };
        for k in 0..self.near[i].arrows.len() {
            let j = self.near[i].arrows[k];
            let Some(m) = chosen[j] else { continue };
            let key = (u64::from(own) << 32 | (j * WAYS + m) as u64, state);
            sum += match self.pairs.get(&key) {
                Some(known) => *known,
                None => { let sum = self.pair(i, n, j, m); self.pairs.insert(key, sum); sum }
            };
        }
        sum
    }

    /// What a way costs with no other arrow there.
    fn alone(&self, i: usize, n: usize) -> f64 {
        let (way, near) = (&self.ways[i][n], &self.near[i]);
        let Route { points: route, left, right, top, end } = Route::new(self.points(&way.corners));
        let (tail, head) = (route[0], route[route.len() - 1]);
        let mine = |p: P| dist(p, tail) < 1.0 || dist(p, head) < 1.0;
        let level = |(a, b): (P, P)| a.1 == b.1;
        let points = along(&route);
        let mut sum = way.fee;
        for q in near.dots.iter().map(|q| self.scene.dots[*q]) {
            let q = (q.0, self.at(q.1));
            if q.1 < top - 12.0 || q.1 > end + 12.0 || q.0 < left - 12.0 || q.0 > right + 12.0 || mine(q) { continue; }
            // (On its own row it hops.)
            if stretches(&route).any(|s| off(q, s) < 9.5 && !(level(s) && s.0.1 == q.1)) { sum += cost::DOT; }
            else if stretches(&route).any(|s| level(s) && s.0.1 == q.1 && q.0 > s.0.0.min(s.1.0) && q.0 < s.0.0.max(s.1.0)) { sum += cost::HOP; }
        }
        for (x, row, d) in near.signs.iter().map(|q| self.scene.signs[*q]) {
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
        for (l, t, r, b) in near.fixed.iter().map(|q| self.scene.fixed[*q]) {
            let mid = self.at((t + b) / 2.0);
            let h = (b - t) / 2.0;
            if points.iter().any(|p| p.0 > l + 3.0 && p.0 < r + 2.0 && (p.1 - mid).abs() < h) { sum += cost::SIGN; }
        }
        // (Level ones only cross.)
        for (a, b) in near.lines.iter().map(|q| self.scene.lines[*q]) {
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
        sum
    }

    /// What way `n` of arrow `i` costs more because of way `m` of arrow `j`.
    fn pair(&self, i: usize, n: usize, j: usize, m: usize) -> f64 {
        let (route, other) = (Route::new(self.points(&self.ways[i][n].corners)), Route::new(self.points(&self.ways[j][m].corners)));
        if other.end < route.top - 12.0 || other.top > route.end + 12.0 || other.right < route.left - 12.0 || other.left > route.right + 12.0 { return 0.0; }
        let ([tail, head], ends) = (route.ends(), other.ends());
        let mut sum = stretches(&route.points).map(|a| stretches(&other.points).filter(|&b| cross(a, b)).count()).sum::<usize>() as f64 * cost::CROSS;
        // (Two at one dot from nearly the same direction, a head among them.)
        let away = |p: &[P], at: P| if dist(p[0], at) < 1.0 { Some((p[1], false)) } else if dist(p[p.len() - 1], at) < 1.0 { Some((p[p.len() - 2], true)) } else { None };
        for at in [tail, head] {
            if let (Some((a, x)), Some((b, y))) = (away(&route.points, at), away(&other.points, at)) {
                let turn = ((a.1 - at.1).atan2(a.0 - at.0) - (b.1 - at.1).atan2(b.0 - at.0)).abs();
                if (x || y) && turn.min(std::f64::consts::TAU - turn) < 0.5 { sum += cost::HEADS; }
            }
        }
        // (Where both start or end at one dot they are close for a bit.)
        let shared: Vec<P> = [tail, head].into_iter().filter(|&p| ends.iter().any(|&q| dist(p, q) < 1.0)).collect();
        let gap = |p: P| stretches(&other.points).map(|s| off(p, s)).fold(f64::MAX, f64::min);
        // (So they are where one passes the other's dot; with how far.)
        let met: Vec<(P, f64)> = [tail, head].into_iter().filter(|&p| gap(p) < 1.0)
            .chain(ends.into_iter().filter(|&q| stretches(&route.points).any(|s| off(q, s) < 1.0)))
            .map(|q| (q, if shared.iter().any(|&s| dist(s, q) < 1.0) { 26.0 } else { 12.0 })).collect();
        let (mut same, mut close) = (0, 0);
        for p in along(&route.points) {
            if p.0 < other.left - 7.0 || p.0 > other.right + 7.0 || p.1 < other.top - 7.0 || p.1 > other.end + 7.0 { continue; }
            let gap = gap(p);
            if gap >= 7.0 { continue; }
            if !met.iter().any(|&(q, d)| dist(p, q) < d) { same += 1; }
            else if gap < 3.0 && shared.iter().all(|&q| dist(p, q) > 13.0) { close += 1; }
        }
        if same > 8 { sum += cost::SAME; }
        if close > 2 { sum += cost::CLOSE; }
        sum
    }
}

/// The way each arrow takes, by its place in the order, if it has one yet.
type Chosen = Vec<Option<usize>>;
/// (More than any arrow has.)
const WAYS: usize = 16;

impl Table<'_> {
    /// The blank rows the ways ask for, by the row above.
    fn need(&self, order: &[&Between], chosen: &Chosen) -> BTreeMap<i64, usize> {
        let mut blank = BTreeMap::new();
        for (i, n) in chosen.iter().enumerate() { if let Some(n) = n { self.ask(order, i, *n, &mut blank); } }
        blank
    }
    fn ask(&self, order: &[&Between], i: usize, n: usize, blank: &mut BTreeMap<i64, usize>) {
        if self.scene.settled { return; }
        if let Some(n) = self.ways[i][n].blank { let b = blank.entry(order[i].tail.1.round() as i64).or_default(); *b = (*b).max(n as usize); }
    }

    /// Each of these once; then, with all in place, each once more, as long as
    /// one finds a better way: the first ones couldn't know what came after
    /// them, and a blank row one of them asked for can be gone again. (`set`:
    /// the way one has already.)
    fn settle(&mut self, order: &[&Between], these: &[usize], chosen: &mut Chosen, set: &dyn Fn(usize) -> Option<usize>) {
        for _ in 0..5 {
            let mut moved = false;
            for &i in these {
                let (had, fixed) = (chosen[i].take(), set(i));
                if had.is_some() && fixed.is_some() { chosen[i] = had; continue; }
                let others = self.need(order, chosen);
                let mut best: Option<(f64, usize)> = None;
                for n in (0..self.ways[i].len()).filter(|n| fixed.is_none_or(|t| t == *n)) {
                    let mut blank = others.clone();
                    self.ask(order, i, n, &mut blank);
                    if blank != self.blank { self.set_blank(blank); }
                    // (What it has it keeps, unless another is better.)
                    let price = self.price(i, n, chosen) - if had == Some(n) { 1.0 } else { 0.0 };
                    if best.is_none_or(|b| price < b.0) { best = Some((price, n)); }
                }
                let Some((_, n)) = best else { continue };
                moved |= had != Some(n);
                chosen[i] = Some(n);
            }
            if !moved { break; }
        }
    }

    /// What some of them cost together, each among all others.
    fn sum(&mut self, order: &[&Between], chosen: &Chosen, near: &[usize]) -> f64 {
        self.set_blank(self.need(order, chosen));
        near.iter().filter_map(|&i| Some((i, chosen[i]?))).map(|(i, n)| self.price(i, n, chosen)).sum()
    }
}

/// `taken`: the way each arrow (by its event) took when the rows were planned.
/// It takes it again, now that the blank rows it asked for are there.
pub(crate) fn lay(scene: &Scene, between: &[Between], beside: &[Side], taken: &BTreeMap<usize, usize>) -> Laid {
    let mut order: Vec<&Between> = between.iter().collect();
    // Level ones first, the narrow before the wide, which then run around them.
    order.sort_by(|a, b| {
        let size = |x: &Between| ((x.tail.1 - x.head.1).abs(), (x.tail.0 - x.head.0).abs());
        size(a).partial_cmp(&size(b)).unwrap_or(std::cmp::Ordering::Equal).then(a.key.cmp(&b.key))
    });
    let mut table = Table::new(scene, &order);
    let had = |i: usize| taken.get(&order[i].key.0).copied();
    let mut chosen: Chosen = vec![None; order.len()];
    table.settle(&order, &(0..order.len()).collect::<Vec<_>>(), &mut chosen, &had);
    // Where two still cross, more than one has to give way at once: one of them
    // takes another of its ways, and those around it settle anew. That stays if
    // it is better for all of them. (The last to settle are the last to be asked.)
    let mut line: Vec<usize> = (0..order.len()).collect();
    for _ in 0..4 {
        table.set_blank(table.need(&order, &chosen));
        let routes: Vec<Vec<P>> = chosen.iter().enumerate().map(|(i, n)| n.map_or(Vec::new(), |n| table.points(&table.ways[i][n].corners))).collect();
        let crossed: Vec<usize> = line.iter().copied().filter(|&i| had(i).is_none() && table.near[i].arrows.iter().any(|&j| stretches(&routes[i]).any(|a| stretches(&routes[j]).any(|b| cross(a, b))))).collect();
        let mut better = false;
        for i in crossed.into_iter().take(12) {
            let a = order[i];
            let (top, end) = (a.tail.1.min(a.head.1) - 2.0 * ROW, a.tail.1.max(a.head.1) + 2.0 * ROW);
            let around: Vec<usize> = (0..order.len()).filter(|&j| { let b = order[j]; b.tail.1.min(b.head.1) <= end && b.tail.1.max(b.head.1) >= top }).collect();
            let mut best = (table.sum(&order, &chosen, &around) - 1.0, None);
            for n in 0..table.ways[i].len() {
                if chosen[i] == Some(n) { continue; }
                let mut other = chosen.clone();
                other[i] = Some(n);
                table.settle(&order, &around, &mut other, &|j| if j == i { Some(n) } else { had(j) });
                let sum = table.sum(&order, &other, &around);
                if sum < best.0 { best = (sum, Some(other)); }
            }
            if let Some(other) = best.1 { chosen = other; better = true; line.retain(|j| !around.contains(j)); line.extend(around); }
        }
        if !better { break; }
    }
    let chosen: Vec<(usize, usize)> = chosen.into_iter().enumerate().filter_map(|(i, n)| Some((i, n?))).collect();
    let mut laid = Laid { taken: chosen.iter().map(|&(i, n)| (order[i].key.0, n)).collect(), ..Laid::default() };
    table.set_blank(table.need(&order, &chosen.iter().fold(vec![None; order.len()], |mut all, &(i, n)| { all[i] = Some(n); all })));
    // The signs beside their dots, around the arrows.
    let mut boxes: Vec<(f64, f64, f64, f64)> = scene.fixed.iter().map(|b| { let d = table.at((b.1 + b.3) / 2.0) - (b.1 + b.3) / 2.0; (b.0, b.1 + d, b.2, b.3 + d) }).collect();
    // What an arrow to the caller could seem to go to, and where such arrows
    // point.
    let marks: Vec<P> = scene.dots.iter().copied().chain(beside.iter().filter(|s| !s.turns).map(|s| ((s.likes.0 + s.likes.1) / 2.0 + if s.likes.0 > s.dot.0 { 9.0 } else { -9.0 }, s.dot.1))).collect();
    let mut tips: Vec<P> = Vec::new();
    let routes: Vec<Vec<P>> = chosen.iter().map(|&(i, n)| table.points(&table.ways[i][n].corners)).collect();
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
    laid.routes = chosen.iter().map(|&(i, _)| order[i].key).zip(routes).collect();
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
