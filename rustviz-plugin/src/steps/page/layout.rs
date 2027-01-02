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
const CALL_RADIUS: usize = 10;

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
    fork: bool,
    paired: bool,
    // Lower track of each gap crossed by a slope in any body.
    slopes: std::collections::BTreeSet<usize>,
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
            } else if a.arrow.field().is_some() {
                include(20, 6);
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
        for (index, b) in self.bands.iter_mut().enumerate() {
            if let Some(last) = below {
                // A slope may cross several gaps. Other marks on the
                // same line can use their ordinary spacing. Paired
                // returns keep the full pitch for their diagonal tips.
                let floor = if self.paired || self.slopes.contains(&index) {
                    PITCH
                } else if b.wide_before {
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

enum Connection {
    Scope,
    Link(bool),
}

pub(super) enum Purpose {
    Answer(Box<Interval>),
    Scope,
    Connection {
        settled: bool,
        first: usize,
        last: usize,
        words: Vec<Word>,
    },
}

// Between changes the next row can start before the action
// marked above it. Take the union of those intervals, including
// rows belonging to another alternative on a parallel leg.
struct Connections {
    delayed: Vec<(usize, usize)>,
    // The declaration phase and the final track of that row.
    declaration: Option<(usize, usize, usize)>,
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
            declaration: declaration.map(|(first, last)| {
                (
                    first,
                    last,
                    rows[rows.partition_point(|r| r.last < last)].last,
                )
            }),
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
    ) -> (usize, Connection) {
        if let Some((first, last, row_end)) = self.declaration {
            if start < first {
                return (limit.min(below).min(first), Connection::Scope);
            }
            // The semicolon has no track. Its two stops are on
            // the same row, even when a lower ring lies between.
            above = above.max(row_end);
            if start < last {
                below = below.min(last);
            }
        }
        let end = limit.min(below);
        if below <= above {
            return (end, Connection::Link(false));
        }
        let at = start.max(above);
        let next = self.delayed.partition_point(|&(_, b)| b <= at);
        match self.delayed.get(next) {
            Some(&(from, to)) if from <= at => (end.min(to), Connection::Link(false)),
            next => (
                next.map_or(end, |&(from, _)| end.min(from)),
                Connection::Link(true),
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
    // The next track, even an otherwise empty one, lies across
    // this inline edit from us.
    edit_after: Option<usize>,
    margin: flow::Margin,
    ways: Ways,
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
    fn new(a: Arrow, x: &[usize], edge: &mut usize) -> Self {
        use Port::*;
        let (start, end) = match (a.from, a.to) {
            (Column(s), Column(t)) => (x[s], x[t]),
            (Function(_) | Build(..) | Caller, Column(t)) => (x[t] + arm(a.from, &a), x[t]),
            (Column(s), Function(_) | Build(..) | Caller) => (x[s], x[s] - arm(a.to, &a)),
            (Function(_), Function(_)) => {
                // All such pairs are free. On a continuation the
                // preceding endpoint is still the rightmost sign.
                let room = CALL_RADIUS + 5;
                let start = if a.continuation {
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
            upper: None,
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
        dots.iter()
            .any(|d| d.through || d.own_track || d.label.is_some())
            || dots.iter().flat_map(|d| &d.words).any(|w| {
                matches!(
                    w.fact,
                    Fact::Release(_)
                        | Fact::ReleaseAt(..)
                        | Fact::ReleaseOn(..)
                        | Fact::Storage(..)
                        | Fact::StorageAt(..)
                        | Fact::StorageOn(..)
                        | Fact::StorageAcross(..)
                        | Fact::StorageFor(..)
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
                    // Mentions charge neither a read nor an address.
                    // They cannot be absorbed as further inputs.
                    || d.words.iter().any(|w|matches!(w.claim,crate::steps::words::Claim::Mention{..}))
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

// A sign needs room beside the *lane it belongs to*, including
// on a branch of the outermost column.
#[derive(Clone, Copy)]
struct Room {
    side: usize,
    // Space to the left for a selection, measured independently
    // of the signs on the other side of this lane.
    before: usize,
}

impl Room {
    const MIN: Self = Self {
        side: 52,
        before: 0,
    };

    fn include(all: &mut [Self], m: &Moment) {
        use Port::*;
        for d in &m.dots {
            if let Some(label) = &d.label {
                all[d.slot].before = all[d.slot].before.max(20 + 14 * label.width());
            }
        }
        let Some(a) = &m.arrow else { return };
        for (port, label) in [a.from, a.to].into_iter().zip(&a.fields) {
            let (Column(s), Some(name)) = (port, label) else {
                continue;
            };
            if a.from == a.to {
                all[s].before = all[s].before.max(SIDE + 18 + 14 * name.width());
            } else if matches!((a.from, a.to), (Column(_), Column(_))) {
                all[s].side = all[s].side.max(26 + 14 * name.width());
            } else if a.to == Caller {
                all[s].before = all[s].before.max(arm(Caller, a) + radius(Caller) + 4);
            }
        }
        if let (Column(s), p @ (Build(..) | Function(_)))
        | (p @ (Build(..) | Function(_)), Column(s)) = (a.from, a.to)
        {
            let room = if a.field().is_some() && a.from == Column(s) {
                &mut all[s].before
            } else {
                &mut all[s].side
            };
            *room = (*room).max(arm(p, a) + radius(p) + 4);
        }
    }

    fn half(&self, col: &Column) -> usize {
        // Allow a 16px cell for bold fallback fonts at 14px.
        (8 * col.label.width() + 4).max(self.side)
    }
}

fn divide(tracks: &mut Vec<Track>, byte: usize) {
    if tracks.is_empty() {
        tracks.push(Track::default());
    }
    tracks.last_mut().unwrap().edit_after = Some(byte);
    tracks.push(Track::default());
}

impl Interval {
    fn span(&self, rows: &[Row], edits: &Edits) -> (usize, usize) {
        match self.inline {
            Some(p) => edits[&p],
            None => (rows[self.first - 1].last, rows[self.last].first),
        }
    }
}

impl Plan {
    fn build(mut body: Body, rows: &mut [Row], left: usize) -> (Self, usize) {
        if body.branches.is_some() {
            return flow::arrange(body, rows, left);
        }
        let mut right = left;
        let mut x = vec![0; body.columns.len()];
        let mut space = vec![Room::MIN; body.columns.len()];
        for m in &body.moments {
            Room::include(&mut space, m);
        }
        for slot in body.groups.order(body.columns.len()) {
            let col = &body.columns[slot];
            let room = space[slot];
            if body.omitted.contains(&slot) {
                continue;
            }
            let half = room.half(col);
            let before = half.max(room.before);
            x[slot] = right + before;
            right += before + half;
        }
        let end = right;
        rows[body.top].header |= right > left;
        let mut bands: BTreeMap<usize, Vec<Track>> = BTreeMap::new();
        let mut extras = BTreeMap::new();
        // A divider can separate consecutive events. Decide which
        // pairs must meet before assigning a track to either one.
        let mut edits = std::mem::take(&mut body.dividers).into_iter().peekable();
        let mut moments = std::mem::take(&mut body.moments).into_iter();
        for i in 0..=moments.len() {
            while let Some(edit) = edits.next_if(|d| d.before == i) {
                divide(bands.entry(edit.row).or_default(), edit.byte);
            }
            let Some(m) = moments.next() else { break };
            let single = m.construction();
            // After a loss, start the new value on a separate
            // track even if the cause was on a different column.
            let resume = m.dots.iter().any(|d| {
                d.install
                    .is_some_and(|id| body.columns[d.slot].invalid.range(..id).next().is_some())
            });
            let edge = extras.entry(m.row).or_insert(end);
            let continuation = m.arrow.as_ref().is_some_and(|a| a.continuation);
            let route = m.arrow.map(|a| Route::new(a, &x, edge));
            let tracks = bands.entry(m.row).or_default();
            if tracks.last().is_none_or(|t| {
                (!t.dots.is_empty() || !t.arrows.is_empty() || !t.signs.is_empty())
                    && (single || resume || t.busy(&m.dots, route.as_ref(), &x))
            }) {
                debug_assert!(!continuation);
                tracks.push(Track::default());
            }
            let track = tracks.last_mut().unwrap();
            track.closed |= single;
            track.add(m.dots, route, m.signs, &x, edge);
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
                // Leave at least 16 px of each new target clear of
                // a pair of consecutive dots on the same column.
                let pair = index > 0
                    && t.dots
                        .keys()
                        .any(|x| tracks[index - 1].dots.contains_key(x));
                rows[row].paired |= t.arrows.iter().any(|a| a.upper.is_some());
                rows[row].fit(index, t, pair);
            }
        }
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
            junctions: vec![],
            stems: vec![],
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
                    fig.dots.push(At {
                        x,
                        y,
                        row,
                        ways: item.paid.unwrap_or(t.ways),
                        item,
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
            Some(links) => links.draw(&mut fig, rows, &edits),
            None => fig.connect(rows, &edits),
        }
        fig.frames();
        fig
    }
}

impl Inside {
    // A whole version lives from its own installation to the next
    // take or replacement. Restrictions are shorter overlays. Use a
    // single loan that actually covers the segment, preferring the
    // one excluding other writes even in the presence of readers.
    pub(super) fn word(
        &self,
        dates: &BTreeMap<Fact, usize>,
        rows: &[Row],
        start: usize,
        end: usize,
    ) -> Word {
        if let Some((row, word)) = &self.leaving {
            if rows[*row].last <= start {
                return word.clone();
            }
        }
        let i = self
            .revisions
            .partition_point(|v| dates[&Fact::Event(v.event)] <= start);
        if let Some((cause, word)) = i
            .checked_sub(1)
            .and_then(|n| self.conflicts.get(&self.revisions[n].event))
        {
            if dates[cause] <= start {
                return word.clone();
            }
        }
        if let Some(l) = self
            .loans
            .iter()
            .filter(|l| dates[&Fact::Event(l.issue)] <= start && end <= dates[&l.end])
            .max_by_key(|l| (l.priority, l.issue))
        {
            return l.word.clone();
        }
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

type Edits = BTreeMap<usize, (usize, usize)>;

// A statement boundary can split the tracks of a source row.
fn phase(site: Site, rows: &[Row], edits: &Edits) -> (usize, usize) {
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
}

impl Figure {
    fn frames(&mut self) {
        if self.body.groups.families.is_empty() {
            return;
        }
        let mut bounds: Vec<_> = self.x.iter().map(|&x| (x, x)).collect();
        for joint in &self.junctions {
            for leg in &joint.legs {
                let (lo, hi) = &mut bounds[joint.slot];
                *lo = (*lo).min(leg.x);
                *hi = (*hi).max(leg.x);
            }
        }
        let ends: BTreeMap<_, _> = self
            .dots
            .iter()
            .flat_map(|d| {
                d.item.dates().filter_map(move |f| match f {
                    Fact::End(slot) => Some((slot, d.y)),
                    _ => None,
                })
            })
            .collect();
        // Leave a gutter on each side, even when two families
        // abut. Use the same close as the last child stroke.
        for (&owner, family) in &self.body.groups.families {
            if family.len() > 1 && !self.body.omitted.contains(&owner) {
                let side = |s: Slot| (8 * self.body.columns[s].label.width()).max(42);
                let last = family[family.len() - 1];
                self.brackets.push(Bracket {
                    owner,
                    left: bounds[owner].0 - side(owner),
                    right: bounds[last].1 + side(last),
                    end: ends[&owner],
                });
            }
        }
    }

    // A declaration can first appear on more than one leg. A
    // single early appearance suffices to put its final row on
    // the column, including the continuation below a join.
    fn declarations(&self, rows: &[Row], edits: &Edits) -> Vec<Option<(usize, usize)>> {
        let mut dates = vec![None; self.body.columns.len()];
        for dot in &self.dots {
            let s = dot.item.slot;
            if let Some((site, _)) = &self.body.columns[s].scope {
                let span = phase(*site, rows, edits);
                if dot.y < span.0 {
                    dates[s] = Some(span);
                }
            }
        }
        for (&root, columns) in &self.body.groups.families {
            for &s in &columns[1..] {
                dates[s] = dates[root];
            }
        }
        dates
    }

    // Keep the value or the live loan in the explanation. The
    // spelling is a second fact, also on pale pieces of a leg.
    fn explain(columns: &[Column], slot: Slot, brush: Brush, mut words: Vec<Word>) -> Vec<Word> {
        if brush == Brush::Hidden {
            words.push(columns[slot].spelling.as_deref().unwrap().clone());
        }
        words
    }

    // A semicolon or brace can change the selected binding without
    // a dot on this column. Only its row is known. Stop on both
    // edges, even if the spelling is lost and regained on one row.
    fn switches(col: &Column, rows: &[Row], edits: &Edits, ways: Ways) -> BTreeMap<usize, Ways> {
        // Two disjoint arms may change the name at the same height.
        // A stop splits only the tracks which enter this declaration.
        let mut events = BTreeMap::new();
        let mut switch = |site: Site, on: Ways, hide: bool| {
            let (first, last) = phase(site, rows, edits);
            for (at, covered) in [(first, false), (last, hide)] {
                let (affected, hidden) = events.entry(at).or_insert((0, 0));
                *affected |= on;
                *hidden &= !on;
                if covered {
                    *hidden |= on;
                }
            }
        };
        let mut changes: Vec<_> = col
            .hidden
            .iter()
            .filter(|(_, _, on)| on & ways != 0)
            .collect();
        changes.sort_unstable_by_key(|&&(start, end, _)| {
            (start.end, end.map_or(usize::MAX, |s| s.end))
        });
        for &(start, end, on) in changes {
            switch(start, on & ways, true);
            if let Some(row) = end {
                switch(row, on & ways, false);
            }
        }
        let mut active = 0;
        events
            .into_iter()
            .map(|(y, (affected, hidden))| {
                active = (active & !affected) | hidden;
                (y, active)
            })
            .collect()
    }

    // Independently for each column, merge the sorted dots with the
    // disjoint insertion intervals. The line has full ink there and
    // above any other row where the changes drawn so far are just
    // those that have happened. A receipt may
    // precede the end of its let, in which case stop the scope
    // explanation at the first track of the last row.
    fn connect(&mut self, rows: &[Row], edits: &BTreeMap<usize, (usize, usize)>) {
        let mut next: Vec<_> = std::mem::take(&mut self.body.intervals)
            .into_iter()
            .map(|v| v.into_iter().peekable())
            .collect();
        let declarations = self.declarations(rows, edits);
        let mut dates = BTreeMap::new();
        let mut stops = vec![BTreeMap::new(); self.x.len()];
        let mut receipts = BTreeMap::new();
        for dot in &self.dots {
            let slot = dot.item.slot;
            stops[slot].insert(dot.y, dot.item.after);
            if let Some(id) = dot
                .item
                .install
                .filter(|_| !dot.item.through && self.body.groups.place(slot).field.is_none())
            {
                receipts.insert((slot, dot.y), id);
            }
            for fact in dot.item.dates() {
                dates.insert(fact, dot.y);
            }
        }
        // Repeated inputs can force the last argument lower than
        // the direct borrow, even on another column.
        let mut returns = vec![std::collections::BTreeSet::new(); self.x.len()];
        for route in &self.arrows {
            for &(s, k) in &route.item.arrow.returns {
                dates.insert(Fact::Release(k), route.y);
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
        self.body.family_stops(&dates, &mut stops);
        let mut switches: Vec<_> = self
            .body
            .columns
            .iter()
            .map(|col| Self::switches(col, rows, edits, 1).into_iter().peekable())
            .collect();
        let doubts: Vec<_> = self
            .body
            .columns
            .iter_mut()
            .zip(declarations)
            .map(|(col, decl)| Connections::new(rows, std::mem::take(&mut col.unsettled), decl))
            .collect();
        let mut hidden = vec![false; self.x.len()];
        // A loss does not affect a later value of the same
        // binding. Restart the search at each installation.
        let mut invalid = vec![usize::MAX; self.x.len()];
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
                // A loss changes this line at a dot in a different
                // column. Its row bounds the two spans as well.
                let invalid = invalid[slot];
                let mut stroke = |end, mut gap: Option<Interval>| {
                    let points = &mut switches[slot];
                    while start < end {
                        while let Some((y, hide)) = points.next_if(|&(at, _)| at <= start) {
                            above = above.max(y);
                            hidden[slot] = hide != 0;
                        }
                        // Look for changes on both sides. The end of an
                        // answer can cut the stroke without changing it.
                        let mut below = points.peek().map_or(at, |&(y, _)| y.min(at));
                        if let Some(y) = wait {
                            if y <= start {
                                above = above.max(y);
                            } else {
                                below = below.min(y);
                            }
                        }
                        let mut paint = if invalid <= start {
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
                        let (bottom, purpose) = if let Some(g) = gap.take() {
                            let bottom = end.min(below);
                            debug_assert_eq!((g.actual.unwrap_or(g.brush), end), (paint, bottom));
                            paint = g.brush;
                            (bottom, Purpose::Answer(Box::new(g)))
                        } else {
                            let last = rows[rows.partition_point(|r| r.last < above)].last;
                            let (bottom, kind) = doubts[slot].next(start, end, last, below);
                            let purpose = match kind {
                                Connection::Scope => Purpose::Scope,
                                Connection::Link(settled) => Purpose::Connection {
                                    settled,
                                    first: rows.partition_point(|r| r.last < start),
                                    last: rows.partition_point(|r| r.last < bottom),
                                    words: Self::explain(
                                        &self.body.columns,
                                        slot,
                                        paint,
                                        vec![self.body.columns[slot]
                                            .inside
                                            .word(&dates, rows, start, bottom)],
                                    ),
                                },
                            };
                            (bottom, purpose)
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
                let span = |g: &Interval| g.span(rows, edits);
                while next[slot].peek().is_some_and(|g| span(g).1 <= at) {
                    let gap = next[slot].next().unwrap();
                    let (begin, end) = span(&gap);
                    stroke(begin, None);
                    stroke(end, Some(gap));
                }
                stroke(at, None);
            }
            let parent = self.body.groups.place(slot).slot;
            if let Some(id) = receipts.get(&(parent, at)) {
                invalid[slot] = self.body.columns[parent]
                    .invalid
                    .get(id)
                    .map_or(usize::MAX, |key| dates[key]);
            }
            cursor[slot] = after.map(|b| (at, b));
        }
        debug_assert!(next.iter_mut().all(|g| g.peek().is_none()));
    }
}

pub(super) fn place(file: &File, bodies: Vec<Body>) -> anyhow::Result<Scene> {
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
        let (plan, right, placed) = drawing::one(body.owner, move || {
            let (plan, right) = Plan::build(body, &mut rows, left);
            plan.fit(&mut rows);
            Ok((plan, right, rows))
        })?;
        rows = placed;
        occupied.push((last, right));
        width = width.max(right + MARGIN);
        plans.push(plan);
    }
    let mut previous: Option<(usize, usize, bool)> = None;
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
            Some((last, above, fork)) => {
                let space = if row.fork || fork { PITCH + 18 } else { PITCH };
                last + (space + header).max(half.abs_diff(above) + PITCH / 2)
            }
        };
        row.last = row.first + 2 * half;
        previous = Some((row.last, half, row.fork));
    }
    let figures = plans
        .into_iter()
        .map(|p| drawing::one(p.body.owner, || Ok(p.finish(&rows))))
        .collect::<anyhow::Result<_>>()?;
    Ok(Scene {
        rows,
        figures,
        width,
        height: previous.map_or(50, |(last, _, _)| last + 30),
    })
}
