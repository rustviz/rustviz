//! Place each body once. A row starts with one track. Append one if a
//! transfer cannot share its height with the previous marks. We never
//! reconsider a placed body or search among earlier tracks.
mod flow;
use super::{model::*, *};
use branch::Ways;
pub(super) use flow::Junction;
use std::ops::Bound::Excluded;
use unicode_width::UnicodeWidthStr;

const PITCH: usize = 36;
const SIDE: usize = 34;
const MARGIN: usize = 12;
const NEXT_SIGN: usize = 24;

// A numbered diamond needs room for the digits even halfway
// between its centre and either tip. Its hit box includes the ink.
pub(super) fn radius(port: Port) -> usize {
    match port {
        Port::Build(_, n) => 15 + 6 * n.ilog10() as usize,
        Port::Function(_) => 10,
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
    scope_before: bool,
    offset: usize,
}

#[derive(Default)]
pub(super) struct Row {
    pub first: usize,
    pub last: usize,
    header: bool,
    fork: bool,
    paired: bool,
    bands: Vec<Band>,
}

impl Row {
    pub fn tracks(&self) -> usize {
        self.bands.len().max(1)
    }

    fn fit(&mut self, index: usize, t: &Track, scope_before: bool) {
        if index == self.bands.len() {
            self.bands.push(Band::default());
        }
        let b = &mut self.bands[index];
        b.scope_before |= scope_before;
        // Dots and straight paths need six each way. The star
        // reaches up only. A loop includes a wide hit stroke.
        let mut include = |up, down| {
            b.up = b.up.max(up);
            b.down = b.down.max(down);
        };
        include(
            if t.dots.values().any(|d| d.through) {
                15
            } else {
                6
            },
            6,
        );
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
                // A fork can reserve whole tracks inside a long slope.
                // The diagonal tips of a paired return also need the
                // full pitch above and below their common stem.
                let floor = if self.fork || self.paired {
                    PITCH
                } else if b.scope_before {
                    28
                } else {
                    22
                };
                height += floor.max(2 * ((last + b.up) / 2 + 1));
            }
            b.offset = height;
            below = Some(b.down);
        }
        height / 2
    }
}

pub(super) struct At<T> {
    pub ways: Ways,
    pub x: usize,
    pub y: usize,
    pub row: usize,
    pub item: T,
}

pub(super) enum Purpose {
    Answer(Interval),
    Scope,
    Settled,
    Unsettled,
}

// Between changes the next row can start before the action
// marked above it. Take the union of those intervals, including
// rows belonging to another alternative on a parallel leg.
struct Connections {
    delayed: Vec<(usize, usize)>,
    // First and last track of the row that selects this name.
    declaration: Option<(usize, usize)>,
}

impl Connections {
    fn new(
        rows: &[Row],
        mut spans: Vec<(usize, usize)>,
        declaration: Option<(usize, usize)>,
    ) -> Self {
        spans.sort_unstable();
        let mut joined: Vec<(usize, usize)> = vec![];
        for (mark, change) in spans {
            let (a, b) = (rows[mark].last, rows[change.min(rows.len() - 1)].last);
            match joined.last_mut() {
                _ if b <= a => (),
                Some((_, end)) if a <= *end => *end = b.max(*end),
                _ => joined.push((a, b)),
            }
        }
        Self {
            delayed: joined,
            declaration,
        }
    }

    // From the last track of the row of the upper stop to the
    // lower stop, sample rows a+1 through b. A cut to make room
    // for an answer limits the stroke, never the candidate rows.
    fn next(
        &self,
        start: usize,
        limit: usize,
        mut above: usize,
        mut below: usize,
    ) -> (usize, Purpose) {
        if let Some((first, last)) = self.declaration {
            if start < first {
                return (limit.min(below).min(first), Purpose::Scope);
            }
            // The semicolon has no track. Its two stops are on
            // the same row, even when a lower ring lies between.
            above = above.max(last);
            if start < last {
                below = below.min(last);
            }
        }
        let end = limit.min(below);
        if below <= above {
            return (end, Purpose::Unsettled);
        }
        let at = start.max(above);
        let next = self.delayed.partition_point(|&(_, b)| b <= at);
        match self.delayed.get(next) {
            Some(&(from, to)) if from <= at => (end.min(to), Purpose::Unsettled),
            next => (
                next.map_or(end, |&(from, _)| end.min(from)),
                Purpose::Settled,
            ),
        }
    }
}

pub(super) struct Stroke {
    pub x: usize,
    pub ways: Ways,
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
    // Upper or lower tip at one returning call.
    upper: Option<bool>,
}

pub(super) struct Stem {
    pub from: Port,
    pub word: Word,
}

pub(super) struct Figure {
    pub body: Body,
    pub x: Vec<usize>,
    pub header: usize,
    pub dots: Vec<At<Dot>>,
    pub arrows: Vec<At<Route>>,
    pub signs: Vec<At<Sign>>,
    pub lines: Vec<Stroke>,
    pub junctions: Vec<Junction>,
    pub stems: Vec<At<Stem>>,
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
    links: Option<flow::Links>,
}

#[derive(Default)]
struct Track {
    ways: Ways,
    closed: bool,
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
    fn new(a: Arrow, x: &[usize], edge: &mut usize) -> Self {
        use Port::*;
        let (start, end) = match (a.from, a.to) {
            (Column(s), Column(t)) => (x[s], x[t]),
            (Function(_) | Build(..) | Caller, Column(t)) => (x[t] + arm(a.from, &a), x[t]),
            (Column(s), Function(_) | Build(..) | Caller) => (x[s], x[s] - arm(a.to, &a)),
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
            upper: None,
        }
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
        if let Some(upper) = self.upper {
            let at = if upper { y + PITCH - 5 } else { y + 5 - PITCH };
            vec![(a - 5, at), (a - PITCH, y), (b + 6, y)]
        } else if a == b {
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
            || dots.iter().flat_map(|d| &d.words).any(|w| {
                matches!(
                    w.fact,
                    Fact::Release(_)
                        | Fact::ReleaseAt(..)
                        | Fact::Storage(..)
                        | Fact::StorageAt(..)
                        | Fact::StorageOn(..)
                )
            })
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
        for (i, sign) in signs.into_iter().enumerate() {
            let at = match &route {
                Some(r) if sign.port == r.arrow.to => r.end,
                Some(r) => r.start + i * NEXT_SIGN,
                None => {
                    let room = radius(sign.port) + 5;
                    *edge += 2 * room;
                    *edge - room
                }
            };
            self.signs.push((at, sign));
        }
        if let Some(r) = route {
            let (lo, hi) = r.extent();
            self.spans.insert(lo, hi);
            self.arrows.push(r);
        }
    }
}

// A sign needs room beside the *lane it belongs to*, including
// on a branch of the outermost column. A group of result signs
// can extend still farther to the right.
#[derive(Clone, Copy)]
struct Room {
    side: usize,
    extra: usize,
}

impl Room {
    const MIN: Self = Self { side: 52, extra: 0 };

    fn include(all: &mut [Self], m: &Moment) {
        use Port::*;
        let Some(a) = &m.arrow else { return };
        if let (Column(s), p @ (Build(..) | Function(_)))
        | (p @ (Build(..) | Function(_)), Column(s)) = (a.from, a.to)
        {
            all[s].side = all[s].side.max(arm(p, a) + radius(p) + 4);
        }
        if let (Function(_), Column(s)) = (a.from, a.to) {
            all[s].extra = all[s].extra.max((m.signs.len() - 1) * NEXT_SIGN);
        }
    }

    fn half(&self, col: &Column) -> usize {
        // Allow a 16px cell for bold fallback fonts at 14px.
        (8 * col.label.width() + 4).max(self.side)
    }
}

impl Plan {
    fn build(mut body: Body, rows: &mut [Row], left: usize) -> (Self, usize) {
        if body.branches.is_some() {
            return flow::arrange(body, rows, left);
        }
        if let Some(chart) = &body.iteration {
            let mut right = left;
            let mut x = vec![];
            for column in &body.columns {
                let half = (8 * column.label.width() + 6).max(92);
                x.push(right + half);
                right += 2 * half;
            }
            rows[body.top].header = true;
            for row in &mut rows[chart.syntax.outer.first..=body.bottom] {
                row.fork = true;
            }
            for &(row, track) in chart.beats.values() {
                let bands = &mut rows[row].bands;
                if bands.len() <= track {
                    bands.resize_with(track + 1, Band::default);
                }
                bands[track].up = bands[track].up.max(16);
                bands[track].down = bands[track].down.max(16);
            }
            return (
                Self {
                    body,
                    x,
                    rows: BTreeMap::new(),
                    links: None,
                },
                right,
            );
        }
        let mut right = left;
        let mut x = vec![];
        let mut space = vec![Room::MIN; body.columns.len()];
        for m in &body.moments {
            Room::include(&mut space, m);
        }
        for (slot, (col, room)) in body.columns.iter().zip(space).enumerate() {
            if body.omitted.contains(&slot) {
                x.push(0);
                continue;
            }
            let half = room.half(col);
            x.push(right + half);
            right += 2 * half + room.extra;
        }
        let end = right;
        rows[body.top].header |= right > left;
        let mut bands: BTreeMap<usize, Vec<Track>> = BTreeMap::new();
        let mut extras = BTreeMap::new();
        for m in std::mem::take(&mut body.moments) {
            let single = m.construction();
            // After a loss, start the new value on a separate
            // track even if the cause was on a different column.
            let resume = m.dots.iter().any(|d| {
                d.install
                    .is_some_and(|id| body.columns[d.slot].invalid.range(..id).next().is_some())
            });
            let edge = extras.entry(m.row).or_insert(end);
            let route = m.arrow.map(|a| Route::new(a, &x, edge));
            if route.as_ref().is_some_and(|r| r.arrow.to == Port::Caller) {
                *edge += m.signs.len().saturating_sub(1) * NEXT_SIGN;
            }
            let tracks = bands.entry(m.row).or_default();
            if tracks
                .last()
                .is_none_or(|t| single || resume || t.busy(&m.dots, route.as_ref(), &x))
            {
                tracks.push(Track {
                    closed: single,
                    ..Track::default()
                });
            }
            tracks
                .last_mut()
                .unwrap()
                .add(m.dots, route, m.signs, &x, edge);
            right = right.max(*edge);
        }
        (
            Self {
                body,
                x,
                rows: bands,
                links: None,
            },
            right,
        )
    }

    // Use the same envelopes for ordinary events in either
    // drawing, including dots in the lanes of different arms.
    fn fit(&self, rows: &mut [Row]) {
        for (&row, tracks) in &self.rows {
            for (index, t) in tracks.iter().enumerate() {
                // A faded scope explanation between consecutive dots
                // should leave 16 px to point at after both radii.
                let scope = index > 0
                    && t.dots.iter().any(|(x, d)| {
                        tracks[index - 1].dots.contains_key(x)
                            && self.body.columns[d.slot]
                                .scope
                                .as_ref()
                                .is_some_and(|(decl, _)| row < decl.last)
                    });
                rows[row].paired |= t.arrows.iter().any(|a| a.upper.is_some());
                rows[row].fit(index, t, scope);
            }
        }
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
            junctions: vec![],
            stems: vec![],
        };
        for (row, tracks) in self.rows {
            for (index, t) in tracks.into_iter().enumerate() {
                let y = rows[row].first + rows[row].bands[index].offset;
                for (x, item) in t.dots {
                    fig.dots.push(At {
                        x,
                        y,
                        row,
                        item,
                        ways: t.ways,
                    });
                }
                for (x, item) in t.signs {
                    fig.signs.push(At {
                        x,
                        y,
                        row,
                        item,
                        ways: t.ways,
                    });
                }
                for item in t.arrows {
                    fig.arrows.push(At {
                        ways: t.ways,
                        x: item.start,
                        y,
                        row,
                        item,
                    });
                }
            }
        }
        match self.links {
            Some(links) => links.draw(&mut fig, rows),
            None if fig.body.iteration.is_some() => (),
            None => fig.connect(rows),
        }
        fig
    }
}

impl Figure {
    // A declaration can first appear on more than one leg. A
    // single early appearance suffices to put its final row on
    // the column, including the continuation below a join.
    fn declarations(&self, rows: &[Row]) -> Vec<Option<(usize, usize)>> {
        let mut dates = vec![None; self.body.columns.len()];
        for dot in &self.dots {
            let s = dot.item.slot;
            if let Some((site, _)) = &self.body.columns[s].scope {
                if dot.row < site.last {
                    let row = &rows[site.last];
                    dates[s] = Some((row.first, row.last));
                }
            }
        }
        dates
    }

    // A semicolon or brace can change the selected binding without
    // a dot on this column. Only its row is known. Stop on both
    // edges, even if the spelling is lost and regained on one row.
    fn switches(&mut self, rows: &[Row]) -> Vec<BTreeMap<usize, bool>> {
        let mut result = vec![];
        for col in &mut self.body.columns {
            let mut changes = BTreeMap::new();
            let mut switch = |row: usize, hide| {
                changes.insert(rows[row].first, false);
                changes.insert(rows[row].last, hide);
            };
            // On one row a temporary shadow ends before a
            // permanent one starts.
            col.hidden
                .sort_unstable_by_key(|&(start, end)| (start, end.unwrap_or(usize::MAX)));
            for &(start, end) in &col.hidden {
                switch(start, true);
                if let Some(row) = end {
                    switch(row, false);
                }
            }
            result.push(changes);
        }
        result
    }

    // Independently for each column, merge the sorted dots with the
    // disjoint insertion intervals. The line has full ink there and
    // above any other row where the changes drawn so far are just
    // those that have happened. A receipt may
    // precede the end of its let, in which case stop the scope
    // explanation at the first track of the last row.
    fn connect(&mut self, rows: &[Row]) {
        let mut next: Vec<_> = std::mem::take(&mut self.body.intervals)
            .into_iter()
            .map(|v| v.into_iter().peekable())
            .collect();
        let declarations = self.declarations(rows);
        let mut dates = BTreeMap::new();
        for dot in &self.dots {
            for fact in dot.item.dates() {
                dates.insert(fact, dot.y);
            }
        }
        let mut switches: Vec<_> = self
            .switches(rows)
            .into_iter()
            .map(|changes| changes.into_iter().peekable())
            .collect();
        let doubts: Vec<_> = self
            .body
            .columns
            .iter_mut()
            .zip(declarations)
            .map(|(col, decl)| Connections::new(rows, std::mem::take(&mut col.unsettled), decl))
            .collect();
        // Repeated inputs can force the last argument lower than
        // the direct borrow, even on another column.
        let mut returns = vec![std::collections::BTreeSet::new(); self.x.len()];
        for route in &self.arrows {
            for &s in &route.item.arrow.returns {
                returns[s].insert(route.y);
            }
        }
        let mut hidden = vec![false; self.x.len()];
        // A loss does not affect a later value of the same
        // binding. Restart the search at each installation.
        let mut invalid = vec![usize::MAX; self.x.len()];
        let mut cursor: Vec<Option<(usize, Brush)>> = vec![None; self.x.len()];
        for dot in &self.dots {
            let slot = dot.item.slot;
            if let Some((mut start, brush)) = cursor[slot] {
                let mut above = start;
                let wait = returns[slot]
                    .range((Excluded(start), Excluded(dot.y)))
                    .next()
                    .copied();
                // A loss changes this line at a dot in a different
                // column. Its row bounds the two spans as well.
                let invalid = invalid[slot];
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
                        if let Some(y) = wait.filter(|&y| y <= start) {
                            above = above.max(y);
                        }
                        let mut paint = if invalid <= start {
                            above = above.max(invalid);
                            Brush::Missing
                        } else {
                            below = below.min(invalid);
                            if hidden[slot] && brush != Brush::Missing {
                                Brush::Hidden
                            } else if let Some(y) =
                                wait.filter(|&y| start < y && brush == Brush::Full)
                            {
                                below = below.min(y);
                                Brush::Double
                            } else {
                                brush
                            }
                        };
                        let (bottom, purpose) = if let Some(g) = gap.take() {
                            let bottom = end.min(below);
                            debug_assert_eq!((g.actual.unwrap_or(g.brush), end), (paint, bottom));
                            paint = g.brush;
                            (bottom, Purpose::Answer(g))
                        } else {
                            let last = rows[rows.partition_point(|r| r.last < above)].last;
                            doubts[slot].next(start, end, last, below)
                        };
                        self.lines.push(Stroke {
                            x: self.x[slot],
                            ways: 0,
                            slot,
                            start,
                            end: bottom,
                            brush: paint,
                            purpose,
                        });
                        start = bottom;
                    }
                };
                while next[slot]
                    .peek()
                    .is_some_and(|g| rows[g.last].first <= dot.y)
                {
                    let gap = next[slot].next().unwrap();
                    let begin = rows[gap.first - 1].last;
                    let end = rows[gap.last].first;
                    stroke(begin, None);
                    stroke(end, Some(gap));
                }
                stroke(dot.y, None);
            }
            if let Some(id) = dot.item.install.filter(|_| !dot.item.through) {
                invalid[slot] = self.body.columns[slot]
                    .invalid
                    .get(&id)
                    .map_or(usize::MAX, |key| dates[key]);
            }
            cursor[slot] = dot.item.after.map(|b| (dot.y, b));
        }
        debug_assert!(next.iter_mut().all(|g| g.peek().is_none()));
    }
}

pub(super) fn place(file: &File, bodies: Vec<Body>) -> Scene {
    let mut width = 128;
    let mut rows: Vec<_> = (0..=file.lines.len()).map(|_| Row::default()).collect();
    let mut plans = Vec::new();
    // Start rows are ordered. Put each body beyond all earlier
    // ranges that still cover that row. Right edges on this stack
    // never decrease. An expired range below the top cannot matter
    // until it is uncovered, then it too can be popped. This handles
    // both repeated modules and definitions inside written types.
    let mut occupied: Vec<(usize, usize)> = vec![];
    for body in bodies {
        while occupied.last().is_some_and(|&(end, _)| end < body.top) {
            occupied.pop();
        }
        let left = occupied.last().map_or(MARGIN, |&(_, right)| right);
        let last = body.bottom;
        let (plan, right) = Plan::build(body, &mut rows, left);
        plan.fit(&mut rows);
        occupied.push((last, right));
        width = width.max(right + MARGIN);
        plans.push(plan);
    }
    let mut previous: Option<(usize, usize, bool)> = None;
    for row in rows.iter_mut().skip(1) {
        // Centre the text among its marks. The gap between the nearest
        // tracks must exceed the difference in half-heights or a mark
        // can lie closer to the neighbouring line. Reserve half a pitch
        // of slack, using any heading space towards it.
        let half = row.place_bands();
        let header = if row.header { PITCH } else { 0 };
        row.first = match previous {
            None => 28 + header,
            Some((last, above, fork)) => {
                let space = if row.fork || fork { PITCH + 18 } else { PITCH };
                last + (space + header).max(half.abs_diff(above) + PITCH / 2)
            }
        };
        row.last = row.first + 2 * half;
        previous = Some((row.last, half, row.fork));
    }
    let figures = plans.into_iter().map(|p| p.finish(&rows)).collect();
    Scene {
        rows,
        figures,
        width,
        height: previous.map_or(50, |(last, _, _)| last + 30),
    }
}
