//! Place each body once. A row starts with one track. Append one if a
//! transfer cannot share its height with the previous marks. We never
//! reconsider a placed body or search among earlier tracks.
use super::{model::*, *};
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
    if let Some(name) = arrow.field() {
        // At 12 px allow a 14 px cell. Keep the lettering
        // clear of the dot, the sign and the head of the arrow.
        return 24 + radius(port).max(10) + 14 * name.width();
    }
    match port {
        Port::Build(..) => 26 + radius(port),
        // After the dot (6), sign (10) and arrowhead (9), leave
        // at least three complete dashes on a call borrow.
        Port::Function(_) if arrow.loan().is_some() => 50,
        _ => SIDE,
    }
}

#[derive(Default)]
pub(super) struct Row {
    pub first: usize,
    pub last: usize,
    header: bool,
    tracks: usize,
}

impl Row {
    pub fn tracks(&self) -> usize {
        self.tracks.max(1)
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
    Settled,
    Unsettled,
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

pub(super) struct Bracket {
    pub owner: Slot,
    pub left: usize,
    pub right: usize,
    pub end: usize,
}

pub(super) struct Figure {
    pub brackets: Vec<Bracket>,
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
        dots.iter()
            .any(|d| d.through || d.label.is_some() || d.own_track)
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
                || self
                    .dots
                    .get(&at)
                    .is_some_and(|old| d.installs || (d.drop.is_some() && old.drop.is_some()))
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

impl Plan {
    fn build(mut body: Body, rows: &mut [Row], left: usize) -> (Self, usize) {
        let mut right = left;
        let mut x = vec![0; body.columns.len()];
        // A same-row argument stands to the right of the consuming
        // call's result sign. Reserve the largest group in each column.
        let mut extra = vec![0; body.columns.len()];
        let mut arms = vec![52; body.columns.len()];
        let mut fields = vec![0; body.columns.len()];
        for m in &body.moments {
            for d in &m.dots {
                if let Some(name) = &d.label {
                    fields[d.slot] = fields[d.slot].max(20 + 14 * name.width());
                }
            }
            if let Some(a) = &m.arrow {
                use Port::*;
                for (port, label) in [a.from, a.to].into_iter().zip(&a.fields) {
                    let (Column(s), Some(name)) = (port, label) else {
                        continue;
                    };
                    if a.from == a.to {
                        fields[s] = fields[s].max(SIDE + 18 + 14 * name.width());
                    } else if matches!((a.from, a.to), (Column(_), Column(_))) {
                        arms[s] = arms[s].max(26 + 14 * name.width());
                    } else if a.to == Caller {
                        fields[s] = fields[s].max(arm(Caller, a) + 6);
                    }
                }
                if let (Column(s), p @ (Build(..) | Function(_)))
                | (p @ (Build(..) | Function(_)), Column(s)) = (a.from, a.to)
                {
                    // A long name on an outgoing address needs
                    // space only on the left of its column.
                    let pad = if a.field().is_some() && a.from == Column(s) {
                        &mut fields[s]
                    } else {
                        &mut arms[s]
                    };
                    *pad = (*pad).max(arm(p, a) + radius(p) + 4);
                }
            }
            if let Some(Arrow {
                from: Port::Function(_),
                to: Port::Column(s),
                ..
            }) = &m.arrow
            {
                extra[*s] = extra[*s].max((m.signs.len() - 1) * NEXT_SIGN);
            }
        }
        for slot in body.groups.order(body.columns.len()) {
            let (col, pad, space) = (&body.columns[slot], extra[slot], arms[slot]);
            if body.omitted.contains(&slot) {
                continue;
            }
            // Allow a 16px cell for bold fallback fonts at 14px.
            let half = (8 * col.label.width() + 4).max(space);
            let before = half.max(fields[slot]);
            x[slot] = right + before;
            right += before + half + pad;
        }
        let end = right;
        rows[body.top].header |= right > left;
        let mut bands: BTreeMap<usize, Vec<Track>> = BTreeMap::new();
        let mut extras = BTreeMap::new();
        for m in std::mem::take(&mut body.moments) {
            let single = m.construction();
            let edge = extras.entry(m.row).or_insert(end);
            let route = m.arrow.map(|a| Route::new(a, &x, edge));
            if route.as_ref().is_some_and(|r| r.arrow.to == Port::Caller) {
                *edge += m.signs.len().saturating_sub(1) * NEXT_SIGN;
            }
            let tracks = bands.entry(m.row).or_default();
            if tracks
                .last()
                .is_none_or(|t| single || t.busy(&m.dots, route.as_ref(), &x))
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
            rows[m.row].tracks = rows[m.row].tracks.max(tracks.len());
            right = right.max(*edge);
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
            brackets: vec![],
            header: rows[self.body.top].first.saturating_sub(PITCH),
            body: self.body,
            x: self.x,
            dots: vec![],
            arrows: vec![],
            signs: vec![],
            lines: vec![],
        };
        for (row, tracks) in self.rows {
            for (index, t) in tracks.into_iter().enumerate() {
                let y = rows[row].first + index * PITCH;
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
        fig.connect(rows);
        fig
    }
}

impl Figure {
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
        let mut dates = BTreeMap::new();
        let mut first = vec![usize::MAX; self.x.len()];
        let mut stops = vec![BTreeMap::new(); self.x.len()];
        for dot in &self.dots {
            let slot = dot.item.slot;
            first[slot] = first[slot].min(dot.row);
            stops[slot].insert(dot.y, dot.item.after);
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
        // Leave a gutter on each side, even when two families
        // abut. Use the same close as the last child stroke.
        for (&owner, family) in &self.body.groups.families {
            if family.len() > 1 && !self.body.omitted.contains(&owner) {
                let side = |s: Slot| (8 * self.body.columns[s].label.width()).max(42);
                let last = family[family.len() - 1];
                self.brackets.push(Bracket {
                    owner,
                    left: self.x[owner] - side(owner),
                    right: self.x[last] + side(last),
                    end: dates[&Fact::End(owner)],
                });
            }
        }
        // Every family begins and ends with the owner. Only actual
        // occurrences have dots. Other changes simply cut the line.
        for (s, mut bends) in std::mem::take(&mut self.body.bends) {
            if self.body.omitted.contains(&s) {
                continue;
            }
            let parent = self.body.groups.place(s).slot;
            first[s] = first[parent];
            let top = *stops[parent].first_key_value().unwrap().0;
            let mut paints = BTreeMap::from([(top, Some(Brush::Missing))]);
            // Simultaneous ends can be drawn at different heights.
            // A joined end is on the last input. An earlier issue
            // can still have a separate end dot below it. Count on
            // the actual tracks, preserving order within a track.
            bends.sort_by_key(|(fact, _)| dates[fact]);
            let mut base = Brush::Missing;
            let mut readers = 0usize;
            let mut writers = 0usize;
            for (fact, bend) in bends {
                match bend {
                    Bend::Occupancy(state) => base = state,
                    Bend::Loan {
                        entering,
                        exclusive,
                    } => {
                        let count = if exclusive {
                            &mut writers
                        } else {
                            &mut readers
                        };
                        if entering {
                            *count += 1
                        } else {
                            *count -= 1
                        }
                    }
                }
                let brush = if writers != 0 {
                    Brush::Missing
                } else if readers != 0 && base == Brush::Full {
                    Brush::Double
                } else {
                    base
                };
                paints.insert(dates[&fact], Some(brush));
            }
            paints.insert(dates[&Fact::End(parent)], None);
            for y in stops[s].keys() {
                // Even a read which did not change the state has to
                // interrupt the stroke on the column which supplied it.
                let brush = *paints.range(..=y).next_back().unwrap().1;
                paints.entry(*y).or_insert(brush);
            }
            stops[s] = paints;
        }
        // A semicolon or brace can change the selected binding without
        // a dot on this column. Only its row is known. Stop on both
        // edges, even if the spelling is lost and regained on one row.
        let mut switches: Vec<_> = self
            .body
            .columns
            .iter_mut()
            .zip(first)
            .map(|(col, first)| {
                let mut changes = BTreeMap::new();
                let mut switch = |row: usize, hide| {
                    changes.insert(rows[row].first, false);
                    changes.insert(rows[row].last, hide);
                };
                if let Some((decl, _)) = &col.scope {
                    if first < decl.last {
                        switch(decl.last, false);
                    }
                }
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
            for &s in &route.item.arrow.returns {
                // Record axes have already been cut at the final input.
                if !self
                    .body
                    .groups
                    .families
                    .contains_key(&self.body.groups.place(s).slot)
                {
                    returns[s].insert(route.y);
                }
            }
        }
        let mut hidden = vec![false; self.x.len()];
        let mut cursor: Vec<Option<(usize, Brush)>> = vec![None; self.x.len()];
        let mut boundaries = Vec::new();
        for (slot, changes) in stops.into_iter().enumerate() {
            boundaries.extend(changes.into_iter().map(|(at, after)| (at, slot, after)));
        }
        boundaries.sort_by_key(|&(at, s, _)| (at, self.x[s]));
        for (at, slot, after) in boundaries {
            if let Some((mut start, brush)) = cursor[slot] {
                let mut above = start;
                let wait = returns[slot]
                    .range((Excluded(start), Excluded(at)))
                    .next()
                    .copied();
                let invalid = self.body.columns[slot]
                    .invalid
                    .map(|fact| dates[&fact])
                    .unwrap_or(usize::MAX);
                let scope_end = self.body.columns[slot]
                    .scope
                    .as_ref()
                    .map_or(0, |(decl, _)| rows[decl.last].first);
                let mut stroke = |end, mut gap: Option<Interval>| {
                    let points = &mut switches[slot];
                    while start < end {
                        while let Some((y, hide)) = points.next_if(|&(at, _)| at <= start) {
                            above = above.max(y);
                            hidden[slot] = hide;
                        }
                        // Look for changes on both sides. The end of an
                        // answer can cut the stroke without changing it.
                        let mut below = points.peek().map_or(at, |&(y, _)| y.min(at));
                        let paint = if invalid <= start {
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
                            match doubts[slot].get(next) {
                                _ if below <= last => Purpose::Unsettled,
                                Some(&(from, to)) if from <= at => {
                                    bottom = bottom.min(to);
                                    Purpose::Unsettled
                                }
                                next => {
                                    bottom = next.map_or(bottom, |&(from, _)| bottom.min(from));
                                    Purpose::Settled
                                }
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
                while next[slot].peek().is_some_and(|g| rows[g.last].first <= at) {
                    let gap = next[slot].next().unwrap();
                    let begin = rows[gap.first - 1].last;
                    let end = rows[gap.last].first;
                    stroke(begin, None);
                    stroke(end, Some(gap));
                }
                stroke(at, None);
            }
            cursor[slot] = after.map(|b| (at, b));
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
        occupied.push((last, right));
        width = width.max(right + MARGIN);
        plans.push(plan);
    }
    let mut previous: Option<(usize, usize)> = None;
    for row in rows.iter_mut().skip(1) {
        // Centre the text among its marks. The gap between the nearest
        // tracks must exceed the difference in half-heights or a mark
        // can lie closer to the neighbouring line. Reserve half a pitch
        // of slack, using any heading space towards it.
        let half = (row.tracks() - 1) * (PITCH / 2);
        let header = if row.header { PITCH } else { 0 };
        row.first = match previous {
            None => 28 + header,
            Some((last, above)) => last + (PITCH + header).max(half.abs_diff(above) + PITCH / 2),
        };
        row.last = row.first + 2 * half;
        previous = Some((row.last, half));
    }
    let figures = plans.into_iter().map(|p| p.finish(&rows)).collect();
    Scene {
        rows,
        figures,
        width,
        height: previous.map_or(50, |(last, _)| last + 30),
    }
}
