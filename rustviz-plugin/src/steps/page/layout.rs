//! Place each body once. A row starts with one track. Append one if a
//! transfer cannot share its height with the previous marks. We never
//! reconsider a placed body or search among earlier tracks.
use super::{model::*, *};
use std::ops::Bound::Excluded;
use unicode_width::UnicodeWidthStr;

const PITCH: usize = 36;
const SIDE: usize = 34;
const MARGIN: usize = 12;
const CALL_RADIUS: usize = 10;

mod calls;

// A numbered diamond needs room for the digits even halfway
// between its centre and either tip. Its hit box includes the ink.
pub(super) fn radius(port: Port) -> usize {
    match port {
        Port::Build(_, n) => 15 + 6 * n.ilog10() as usize,
        Port::Function(_) => CALL_RADIUS,
        _ => 6,
    }
}

fn arm(port: Port, arrow: &Arrow) -> usize {
    match port {
        Port::Build(..) => 26 + radius(port),
        // After the dot (6), sign (10) and arrowhead (9), leave
        // at least three complete dashes on a call borrow.
        Port::Function(_) if arrow.loan().is_some() => 50,
        _ => SIDE,
    }
}

// All bodies sharing a source row contribute to each track's
// envelope. Its upper and lower extremes can come from different
// bodies. Include transparent targets as well as visible strokes.
#[derive(Default)]
struct Band {
    up: usize,
    down: usize,
    wide_before: bool,
    offset: usize,
}

// One ordinary baseline for a maximal omission. None of its
// physical rows can receive a heading or a track.
#[derive(Default)]
pub(super) enum ListingRow {
    #[default]
    Source,
    Omission(usize),
    Continuation,
}

#[derive(Default)]
pub(super) struct Row {
    pub listing: ListingRow,
    pub first: usize,
    pub last: usize,
    header: bool,
    bands: Vec<Band>,
}

impl Row {
    pub fn tracks(&self) -> usize {
        self.bands.len().max(1)
    }

    fn fit(&mut self, index: usize, t: &Track, pair: bool) {
        if index == self.bands.len() {
            self.bands.push(Band::default());
        }
        let b = &mut self.bands[index];
        let star = t.dots.values().any(|d| d.through);
        // Keep the star close to its own dot even under an
        // arrowhead. This constrains the distance between centres,
        // independently of the room taken by other targets.
        b.wide_before |= pair || star;
        // Dots and straight paths need six each way. The star
        // reaches up only. A loop includes a wide hit stroke.
        let mut include = |up, down| {
            b.up = b.up.max(up);
            b.down = b.down.max(down);
        };
        include(if star { 15 } else { 6 }, 6);
        for a in &t.arrows {
            if a.start == a.end {
                include(16, 16);
            } else if a.arrow.to == Port::Caller || a.arrow.from == Port::Caller {
                include(14, 6);
            }
        }
        for (_, s) in &t.signs {
            let half = if matches!(s.port, Port::Build(..)) {
                15
            } else {
                13
            };
            include(half, half);
        }
    }

    // Leave clear space between the targets. Keeping the step
    // even gives an integer centre for the printed line.
    fn place_bands(&mut self) -> usize {
        let mut height = 0;
        let mut below = None;
        for b in &mut self.bands {
            if let Some(last) = below {
                let floor = if b.wide_before { 28 } else { 22 };
                height += floor.max(2 * ((last + b.up) / 2 + 1));
            }
            b.offset = height;
            below = Some(b.down);
        }
        height / 2
    }
}

pub(super) struct At<T> {
    pub x: usize,
    pub y: usize,
    pub row: usize,
    pub item: T,
}

pub(super) enum Purpose {
    Answer(Interval),
    Scope,
    Connection {
        settled: bool,
        first: usize,
        last: usize,
        word: Word,
    },
}

pub(super) struct Stroke {
    pub slot: Slot,
    pub start: usize,
    pub end: usize,
    pub brush: Brush,
    pub purpose: Purpose,
}

pub(super) struct Route {
    pub arrow: Arrow,
    pub start: usize,
    pub end: usize,
}

pub(super) struct Figure {
    pub body: Body,
    pub x: Vec<usize>,
    pub header: usize,
    pub dots: Vec<At<Dot>>,
    pub arrows: Vec<At<Route>>,
    pub signs: Vec<At<Sign>>,
    pub lines: Vec<Stroke>,
}

pub(super) struct Scene {
    pub width: usize,
    pub height: usize,
    pub rows: Vec<Row>,
    pub figures: Vec<Figure>,
}

struct Plan {
    body: Body,
    x: Vec<usize>,
    rows: BTreeMap<usize, Vec<Track>>,
}

#[derive(Default)]
struct Track {
    // The next track, even an otherwise empty one, lies across
    // this inline edit from us.
    edit_after: Option<usize>,
    closed: bool,
    free_input: bool,
    spans: BTreeMap<usize, usize>,
    dots: BTreeMap<usize, Dot>,
    arrows: Vec<Route>,
    signs: Vec<(usize, Sign)>,
}

// Every column has two free arms, one on each side. Use the right
// to receive a value, the left to send one. A self-loop uses the
// left arm at two distinct inclinations. Free signs go at the edge
// of this body, even on a page with a much wider neighbor.
impl Route {
    fn new(a: Arrow, x: &[usize], edge: &mut usize, continuation: bool) -> Self {
        use Port::*;
        let (start, end) = match (a.from, a.to) {
            (Column(s), Column(t)) => (x[s], x[t]),
            (Function(_) | Build(..) | Caller, Column(t)) => (x[t] + arm(a.from, &a), x[t]),
            (Column(s), Function(_) | Build(..) | Caller) => (x[s], x[s] - arm(a.to, &a)),
            (Function(_), Function(_)) => {
                // All such pairs are free. On a continuation the
                // preceding endpoint is still the rightmost sign.
                let room = CALL_RADIUS + 5;
                let start = if continuation {
                    *edge - room
                } else {
                    *edge + room
                };
                let end = start + 2 * CALL_RADIUS + 24;
                *edge = end + room;
                (start, end)
            }
            (Build(..), Caller) => {
                let end = *edge + 10;
                let start = end + arm(a.from, &a);
                *edge = start + radius(a.from) + 5;
                (start, end)
            }
            (Build(..), Build(..) | Function(_)) | (Function(_), Build(..)) => {
                let end = *edge + radius(a.to) + 5;
                let start = end + radius(a.to) + 24 + radius(a.from);
                *edge = start + radius(a.from) + 5;
                (start, end)
            }
            (Function(_) | Literal, Caller) => {
                let end = *edge + 10;
                *edge = end + SIDE + 14;
                (end + SIDE, end)
            }
            _ => unreachable!("transfer endpoints"),
        };
        Self {
            arrow: a,
            start,
            end,
        }
    }

    // A delivery to a call is tied to a column or free at the right.
    fn input(&self) -> Option<Port> {
        matches!(self.arrow.to, Port::Function(_)).then_some(self.arrow.from)
    }

    fn extent(&self) -> (usize, usize) {
        match self.start.cmp(&self.end) {
            std::cmp::Ordering::Less => (self.start, self.end),
            std::cmp::Ordering::Greater => (self.end, self.start),
            std::cmp::Ordering::Equal => (self.start - SIDE, self.start),
        }
    }

    pub fn points(&self, y: usize) -> Vec<(usize, usize)> {
        let (a, b) = (self.start, self.end);
        if a == b {
            vec![
                (a - 4, y - 3),
                (a - 15, y - 10),
                (a - 29, y - 10),
                (a - SIDE, y - 5),
                (a - SIDE, y + 5),
                (a - 29, y + 10),
                (a - 16, y + 10),
                (a - 6, y + 4),
            ]
        } else if self.arrow.to == Port::Caller {
            let cut = match self.arrow.from {
                Port::Function(_) => 9,
                Port::Build(..) => radius(self.arrow.from),
                _ => 5,
            };
            vec![(a - cut, y), (b, y), (b, y - 14)]
        } else if self.arrow.from == Port::Caller {
            vec![(a, y - 9), (a, y), (b + 6, y)]
        } else {
            let (u, v) = (radius(self.arrow.from), radius(self.arrow.to));
            if a < b {
                vec![(a + u, y), (b - v, y)]
            } else {
                vec![(a - u, y), (b + v, y)]
            }
        }
    }
}

impl Track {
    // A pointed access must keep its own star and order, including
    // a saved copy before a second access on the same source line.
    fn separate(dots: &[Dot]) -> bool {
        dots.iter().any(|d| d.through)
            || dots
                .iter()
                .flat_map(|d| &d.words)
                .any(|w| matches!(w.fact, Fact::Release(_) | Fact::Storage(..)))
    }
    // Span interiors on this track are disjoint. It suffices to
    // check the last span starting strictly before the right end.
    fn busy(&self, dots: &[Dot], route: Option<&Route>, x: &[usize]) -> bool {
        // A release can follow the inspection of a completed let.
        // Even an unrelated drop inside the initializer must stand
        // above it. Do not coalesce the next effect into it either.
        // A direct call borrow ends with just a dot on the owner.
        if Self::separate(dots) || self.closed {
            return true;
        }
        let crosses = |lo, hi| {
            self.spans
                .range(..hi)
                .next_back()
                .is_some_and(|(_, &b)| b > lo)
        };
        if let Some(r) = route {
            // A column input following a free one would put the
            // later arrival on its left. Two columns carry their
            // own names and need no such separation.
            if self.free_input && matches!(r.input(), Some(Port::Column(_))) {
                return true;
            }
            let (lo, hi) = r.extent();
            if crosses(lo, hi)
                || self
                    .dots
                    .range((Excluded(lo), Excluded(hi)))
                    .next()
                    .is_some()
            {
                return true;
            }
        }
        dots.iter().any(|d| {
            let at = x[d.slot];
            // A receipt can lead a chain but cannot join one in
            // progress. This includes literal writes without arrows.
            crosses(at, at)
                || self.dots.get(&at).is_some_and(|old| {
                    d.install.is_some() || (d.drop.is_some() && old.drop.is_some())
                })
        })
    }

    fn add(
        &mut self,
        dots: Vec<Dot>,
        route: Option<Route>,
        signs: Vec<Sign>,
        x: &[usize],
        edge: &mut usize,
    ) {
        // Sibling arguments may share a track. A result or
        // replacement must stand below the last of them.
        self.closed = self.closed
            || Self::separate(&dots)
            || route.as_ref().is_some_and(|r| !r.arrow.returns.is_empty());
        for mut d in dots {
            let at = x[d.slot];
            if let Some(previous) = self.dots.get_mut(&at) {
                previous.words.append(&mut d.words);
                previous.drop = previous.drop.or(d.drop);
                previous.after = d.after;
            } else {
                self.dots.insert(at, d);
            }
        }
        for sign in signs {
            let at = match &route {
                Some(r) if sign.port == r.arrow.to => r.end,
                Some(r) => r.start,
                None => {
                    let room = radius(sign.port) + 5;
                    *edge += 2 * room;
                    *edge - room
                }
            };
            self.signs.push((at, sign));
        }
        if let Some(r) = route {
            self.free_input |= matches!(r.input(), Some(Port::Function(_) | Port::Build(..)));
            let (lo, hi) = r.extent();
            self.spans.insert(lo, hi);
            self.arrows.push(r);
        }
    }
}

impl Plan {
    fn build(mut body: Body, history: &History, rows: &mut [Row], left: usize) -> (Self, usize) {
        let mut right = left;
        let mut x = vec![];
        let mut arms = vec![52; body.columns.len()];
        for a in body.moments.iter().filter_map(|m| m.arrow.as_ref()) {
            use Port::*;
            if let (Column(s), p @ (Build(..) | Function(_)))
            | (p @ (Build(..) | Function(_)), Column(s)) = (a.from, a.to)
            {
                arms[s] = arms[s].max(arm(p, a) + radius(p) + 4);
            }
        }
        for (slot, (col, space)) in body.columns.iter().zip(arms).enumerate() {
            if body.omitted.contains(&slot) {
                x.push(0);
                continue;
            }
            // Allow a 16px cell for bold fallback fonts at 14px.
            let half = (8 * col.label.width() + 4).max(space);
            x.push(right + half);
            right += 2 * half;
        }
        let end = right;
        rows[body.top].header |= right > left;
        let mut bands: BTreeMap<usize, Vec<Track>> = BTreeMap::new();
        let mut extras = BTreeMap::new();
        // A divider can separate consecutive events. Decide which
        // pairs must meet before assigning a track to either one.
        let continuations = calls::continuations(&body.moments, history);
        let mut edits = std::mem::take(&mut body.dividers).into_iter().peekable();
        let mut moments = std::mem::take(&mut body.moments).into_iter();
        for i in 0..=moments.len() {
            while let Some(edit) = edits.next_if(|d| d.before == i) {
                let tracks = bands.entry(edit.row).or_default();
                if tracks.is_empty() {
                    tracks.push(Track::default());
                }
                tracks.last_mut().unwrap().edit_after = Some(edit.byte);
                tracks.push(Track::default());
            }
            let Some(mut m) = moments.next() else { break };
            let single = m.construction();
            let edge = extras.entry(m.row).or_insert(end);
            let continuation = continuations.contains(&i);
            let route = m.arrow.map(|a| {
                if continuation {
                    m.signs.retain(|s| s.port != a.from);
                }
                Route::new(a, &x, edge, continuation)
            });
            let tracks = bands.entry(m.row).or_default();
            if tracks.last().is_none_or(|t| {
                (!t.dots.is_empty() || !t.arrows.is_empty() || !t.signs.is_empty())
                    && (single || t.busy(&m.dots, route.as_ref(), &x))
            }) {
                debug_assert!(!continuation);
                tracks.push(Track::default());
            }
            let track = tracks.last_mut().unwrap();
            track.closed |= single;
            track.add(m.dots, route, m.signs, &x, edge);
            right = right.max(*edge);
        }
        for (&row, tracks) in &bands {
            for (index, t) in tracks.iter().enumerate() {
                // Leave at least 16 px of each new target clear of
                // a pair of consecutive dots on the same column.
                let pair = index > 0
                    && t.dots
                        .keys()
                        .any(|x| tracks[index - 1].dots.contains_key(x));
                rows[row].fit(index, t, pair);
            }
        }
        (
            Self {
                body,
                x,
                rows: bands,
            },
            right,
        )
    }

    fn finish(self, rows: &[Row]) -> Figure {
        let mut fig = Figure {
            header: rows[self.body.top].first.saturating_sub(PITCH),
            body: self.body,
            x: self.x,
            dots: vec![],
            arrows: vec![],
            signs: vec![],
            lines: vec![],
        };
        let mut edits = BTreeMap::new();
        for (row, tracks) in self.rows {
            for (index, t) in tracks.into_iter().enumerate() {
                let y = rows[row].first + rows[row].bands[index].offset;
                if let Some(byte) = t.edit_after {
                    let next = rows[row].first + rows[row].bands[index + 1].offset;
                    edits.insert(byte, (y, next));
                }
                for (x, item) in t.dots {
                    fig.dots.push(At { x, y, row, item });
                }
                for (x, item) in t.signs {
                    fig.signs.push(At { x, y, row, item });
                }
                for item in t.arrows {
                    fig.arrows.push(At {
                        x: item.start,
                        y,
                        row,
                        item,
                    });
                }
            }
        }
        fig.connect(rows, &edits);
        fig
    }
}

impl Inside {
    // A whole version lives from its own installation to the next
    // take or replacement. Restrictions are shorter overlays. Use a
    // single loan that actually covers the segment, preferring the
    // one excluding other writes even in the presence of readers.
    fn word(
        &self,
        dates: &BTreeMap<Fact, usize>,
        rows: &[Row],
        start: usize,
        end: usize,
        invalid: usize,
    ) -> Word {
        if let Some((row, word)) = &self.leaving {
            if rows[*row].last <= start {
                return word.clone();
            }
        }
        if invalid <= start {
            return self.conflict.clone().expect("checked loss");
        }
        if let Some(l) = self
            .loans
            .iter()
            .filter(|l| dates[&Fact::Event(l.issue)] <= start && end <= dates[&l.end])
            .max_by_key(|l| (l.priority, l.issue))
        {
            return l.word.clone();
        }
        let i = self
            .revisions
            .partition_point(|v| dates[&Fact::Event(v.event)] <= start);
        if i == 0 {
            return self.initial.clone().expect("fresh result or temporary");
        }
        let v = &self.revisions[i - 1];
        if let Some((row, word)) = &v.early {
            if start < rows[*row].first {
                return word.clone();
            }
        }
        v.word.clone()
    }
}

impl Figure {
    // Independently for each column, merge the sorted dots with the
    // disjoint insertion intervals. The line has full ink there and
    // above any other row where the changes drawn so far are just
    // those that have happened. A receipt may
    // precede the end of its let, in which case stop the scope
    // explanation at the first track of the last row.
    fn connect(&mut self, rows: &[Row], edits: &BTreeMap<usize, (usize, usize)>) {
        // Locate the phase containing a terminator. Intervening
        // statements can make the phase narrower than the row.
        let phase = |site: Site| {
            let r = &rows[site.last];
            let first = edits
                .range(..site.end)
                .next_back()
                .map_or(r.first, |(_, &(_, b))| r.first.max(b));
            let last = edits
                .range(site.end..)
                .next()
                .map_or(r.last, |(_, &(a, _))| r.last.min(a));
            (first, last)
        };
        let mut next: Vec<_> = std::mem::take(&mut self.body.intervals)
            .into_iter()
            .map(|v| v.into_iter().peekable())
            .collect();
        let mut dates = BTreeMap::new();
        let mut first = vec![usize::MAX; self.x.len()];
        for dot in &self.dots {
            let slot = dot.item.slot;
            first[slot] = first[slot].min(dot.y);
            if let Some(k) = dot.item.install {
                dates.insert(Fact::Event(k), dot.y);
            }
            // The triangle dates the drop even when the single
            // receipt caption also describes the arriving value.
            if let Some(id) = dot.item.drop {
                dates.insert(Fact::Event(id), dot.y);
            }
            for word in &dot.item.words {
                dates.insert(word.fact, dot.y);
                if let Fact::Direct(issue, end) = word.fact {
                    dates.insert(Fact::Event(issue), dot.y);
                    dates.insert(Fact::Release(end), dot.y);
                }
            }
        }
        // A semicolon or brace can change the selected binding without
        // a dot on this column. Stop on both sides of the phase
        // containing the change, even if the spelling is restored.
        let mut switches: Vec<_> = self
            .body
            .columns
            .iter_mut()
            .zip(first)
            .map(|(col, first)| {
                let mut changes = BTreeMap::new();
                let mut switch = |site, hide| {
                    let (first, last) = phase(site);
                    changes.insert(first, false);
                    changes.insert(last, hide);
                };
                if let Some((decl, _)) = &col.scope {
                    if first < phase(*decl).0 {
                        switch(*decl, false);
                    }
                }
                // On one row a temporary shadow ends before a
                // permanent one starts.
                col.hidden.sort_unstable_by_key(|&(start, end)| {
                    (start.end, end.map_or(usize::MAX, |s| s.end))
                });
                for &(start, end) in &col.hidden {
                    switch(start, true);
                    if let Some(row) = end {
                        switch(row, false);
                    }
                }
                changes.into_iter().peekable()
            })
            .collect();
        // Join the rows between each early or late dot and its change.
        let doubts: Vec<Vec<(usize, usize)>> = self
            .body
            .columns
            .iter_mut()
            .map(|col| {
                let mut joined: Vec<(usize, usize)> = vec![];
                col.unsettled.sort_unstable();
                for &(mark, change) in &col.unsettled {
                    let (from, to) = (rows[mark].last, rows[change.min(rows.len() - 1)].last);
                    match joined.last_mut() {
                        _ if to <= from => (),
                        Some((_, end)) if from <= *end => *end = to.max(*end),
                        _ => joined.push((from, to)),
                    }
                }
                joined
            })
            .collect();
        // Repeated inputs can force the last argument lower than
        // the direct borrow, even on another column.
        let mut returns = vec![std::collections::BTreeSet::new(); self.x.len()];
        for route in &self.arrows {
            for &(s, k) in &route.item.arrow.returns {
                dates.insert(Fact::Release(k), route.y);
                returns[s].insert(route.y);
            }
        }
        let mut hidden = vec![false; self.x.len()];
        let mut cursor: Vec<Option<(usize, Brush)>> = vec![None; self.x.len()];
        for dot in &self.dots {
            let slot = dot.item.slot;
            if let Some((mut start, brush)) = cursor[slot] {
                let mut above = start;
                let wait = returns[slot]
                    .range((Excluded(start), Excluded(dot.y)))
                    .next()
                    .copied();
                let invalid = self.body.columns[slot]
                    .invalid
                    .map(|fact| dates[&fact])
                    .unwrap_or(usize::MAX);
                let scope_end = self.body.columns[slot]
                    .scope
                    .as_ref()
                    .map_or(0, |(decl, _)| phase(*decl).0);
                let mut stroke = |end, mut gap: Option<Interval>| {
                    let points = &mut switches[slot];
                    while start < end {
                        while let Some((y, hide)) = points.next_if(|&(at, _)| at <= start) {
                            above = above.max(y);
                            hidden[slot] = hide;
                        }
                        // Look for changes on both sides. The end of an
                        // answer can cut the stroke without changing it.
                        let mut below = points.peek().map_or(dot.y, |&(at, _)| at.min(dot.y));
                        if let Some(y) = wait {
                            if y <= start {
                                above = above.max(y);
                            } else {
                                below = below.min(y);
                            }
                        }
                        let paint = if invalid <= start {
                            above = above.max(invalid);
                            Brush::Missing
                        } else {
                            below = below.min(invalid);
                            if hidden[slot] && brush != Brush::Missing {
                                Brush::Hidden
                            } else if wait.is_some_and(|y| start < y && brush == Brush::Full) {
                                Brush::Double
                            } else {
                                brush
                            }
                        };
                        let mut bottom = end.min(below);
                        let purpose = if let Some(g) = gap.take() {
                            debug_assert_eq!((g.brush, end), (paint, bottom));
                            Purpose::Answer(g)
                        } else if start < scope_end {
                            Purpose::Scope
                        } else {
                            // The first candidate is the row after the
                            // upper stop. None starts between two stops
                            // on one row, including a joint return.
                            let last = rows[rows.partition_point(|r| r.last < above)].last;
                            let at = start.max(last);
                            let next = doubts[slot].partition_point(|&(_, end)| end <= at);
                            let settled = match doubts[slot].get(next) {
                                _ if below <= last => false,
                                Some(&(from, to)) if from <= at => {
                                    bottom = bottom.min(to);
                                    false
                                }
                                next => {
                                    bottom = next.map_or(bottom, |&(from, _)| bottom.min(from));
                                    true
                                }
                            };
                            Purpose::Connection {
                                settled,
                                first: rows.partition_point(|r| r.last < start),
                                last: rows.partition_point(|r| r.last < bottom),
                                word: self.body.columns[slot]
                                    .inside
                                    .word(&dates, rows, start, bottom, invalid),
                            }
                        };
                        self.lines.push(Stroke {
                            slot,
                            start,
                            end: bottom,
                            brush: paint,
                            purpose,
                        });
                        start = bottom;
                    }
                };
                let span = |g: &Interval| match g.inline {
                    Some(p) => edits[&p],
                    None => (rows[g.first - 1].last, rows[g.last].first),
                };
                while next[slot].peek().is_some_and(|g| span(g).1 <= dot.y) {
                    let gap = next[slot].next().unwrap();
                    let (begin, end) = span(&gap);
                    stroke(begin, None);
                    stroke(end, Some(gap));
                }
                stroke(dot.y, None);
            }
            cursor[slot] = dot.item.after.map(|b| (dot.y, b));
        }
        debug_assert!(next.iter_mut().all(|g| g.peek().is_none()));
    }
}

pub(super) fn place(file: &File, bodies: Vec<(Body, &History)>) -> anyhow::Result<Scene> {
    let mut width = 128;
    let mut rows: Vec<_> = (0..=file.lines.len()).map(|_| Row::default()).collect();
    let mut plans = Vec::new();
    // Start rows are ordered. Put each body beyond all earlier
    // ranges that still cover that row. Right edges on this stack
    // never decrease. An expired range below the top cannot matter
    // until it is uncovered, then it too can be popped. This handles
    // both repeated modules and definitions inside written types.
    let mut occupied: Vec<(usize, usize)> = vec![];
    for (body, h) in bodies {
        while occupied.last().is_some_and(|&(end, _)| end < body.top) {
            occupied.pop();
        }
        let left = occupied.last().map_or(MARGIN, |&(_, right)| right);
        let last = body.bottom;
        let (plan, right, placed) = drawing::one(body.owner, move || {
            let (plan, right) = Plan::build(body, h, &mut rows, left);
            Ok((plan, right, rows))
        })?;
        rows = placed;
        occupied.push((last, right));
        width = width.max(right + MARGIN);
        plans.push(plan);
    }
    let mut previous: Option<(usize, usize)> = None;
    for (n, row) in rows.iter_mut().enumerate().skip(1) {
        if file.author.hidden(n) {
            anyhow::ensure!(row.bands.is_empty() && !row.header, "mark on hidden row");
            if file.author.hidden(n - 1) {
                row.listing = ListingRow::Continuation;
                // Keep last monotone for searches by height.
                row.last = previous.unwrap().0;
                continue;
            }
            let mut last = n;
            while file.author.hidden(last + 1) {
                last += 1;
            }
            row.listing = ListingRow::Omission(last);
        }
        // Centre the text among its marks. The gap between the nearest
        // tracks must exceed the difference in half-heights or a mark
        // can lie closer to the neighbouring line. Reserve half a pitch
        // of slack, using any heading space towards it.
        let half = row.place_bands();
        let header = if row.header { PITCH } else { 0 };
        row.first = match previous {
            None => 28 + header,
            Some((last, above)) => last + (PITCH + header).max(half.abs_diff(above) + PITCH / 2),
        };
        row.last = row.first + 2 * half;
        previous = Some((row.last, half));
    }
    let figures = plans
        .into_iter()
        .map(|p| drawing::one(p.body.owner, || Ok(p.finish(&rows))))
        .collect::<anyhow::Result<_>>()?;
    Ok(Scene {
        rows,
        figures,
        width,
        height: previous.map_or(50, |(last, _)| last + 30),
    })
}
