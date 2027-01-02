//! The width of a column depends on simultaneous lanes, not complete
//! paths. At a split save its cursor, draw the child strips in source
//! order and meet their final brushes before resuming in the middle.
use super::*;
use crate::steps::words::Claim;
use branch::{Stage, Trail};

const KNEE: usize = 16;
const LANE: usize = 66;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Tick {
    row: usize,
    track: usize,
}

impl Tick {
    fn y(self, rows: &[Row]) -> usize {
        let row = &rows[self.row];
        row.first + row.bands[self.track].offset
    }
}

pub struct Leg {
    pub x: usize,
    pub ways: Ways,
    // An if let temporary has been dropped on this leg.
    pub after: Option<Brush>,
}

pub struct Junction {
    pub slot: Slot,
    pub x: usize,
    pub ways: Ways,
    pub fork: history::Fork,
    pub start: Option<usize>,
    pub end: usize,
    // A binding supplied in the arms has no incoming stroke.
    pub before: Option<Brush>,
    pub shoulder: usize,
    pub legs: Vec<Leg>,
}

#[derive(Clone, Copy)]
struct Pen {
    // Preserve the operation or control which supplied this
    // state. A vertical need not start at a visible dot.
    when: Tick,
    shoulder: usize,
    ways: Ways,
    brush: Brush,
}

struct Edge {
    x: usize,
    slot: Slot,
    pen: Pen,
    end: Tick,
    shoulder: usize,
}

#[derive(Default)]
pub(super) struct Links {
    edges: Vec<Edge>,
    heads: Vec<(Slot, Tick, Ways, Word)>,
    sides: Vec<(Tick, Tick, Side)>,
    splits: Vec<(Option<Tick>, Tick, Junction)>,
    stems: Vec<(Tick, usize, Ways, Stem)>,
}

impl Links {
    pub(super) fn draw(self, fig: &mut Figure, rows: &[Row], edits: &Edits) {
        let declarations = fig.declarations(rows, edits);
        let columns = &fig.body.columns;
        let switches = |slot: Slot, ways| {
            columns.get(slot).map_or_else(BTreeMap::new, |col| {
                Figure::switches(col, rows, edits, ways)
            })
        };
        let paint = |mask: &BTreeMap<usize, Ways>, y: usize, ways: Ways, brush: Brush| {
            let hidden = mask.range(..=y).next_back().map_or(0, |(_, &on)| ways & on);
            match brush {
                Brush::Full | Brush::Double if hidden == ways => (Brush::Hidden, true),
                Brush::Full | Brush::Double => (brush, hidden == 0),
                _ => (brush, true),
            }
        };
        let branches = fig.body.branches.as_mut().unwrap();
        for dot in &fig.dots {
            let mut paid = 0;
            for (v, facts) in &dot.item.witnesses {
                let bit = 1 << v;
                assert_eq!(paid & bit, 0, "repeated arrival at a dot");
                paid |= bit;
                branches.walks[*v].measure(facts, dot.y);
            }
            assert_eq!(paid, dot.ways, "missing arrival at a dot");
        }
        for (s, head, ways, word) in self.heads {
            fig.heads.push((s, head.y(rows), ways, word));
        }
        for (from, to, mut side) in self.sides {
            side.from = from.y(rows);
            side.to = to.y(rows);
            fig.sides.push(side);
        }
        for (t, x, ways, item) in self.stems {
            fig.stems.push(At {
                x,
                y: t.y(rows),
                row: t.row,
                ways,
                item,
            });
        }
        for (a, b, mut j) in self.splits {
            j.start = a.map(|t| t.y(rows));
            j.end = b.y(rows);
            if let Some(y) = j.start {
                j.before = j
                    .before
                    .map(|b| paint(&switches(j.slot, j.ways), y, j.ways, b).0);
            }
            for l in &mut j.legs {
                l.after = l
                    .after
                    .map(|b| paint(&switches(j.slot, l.ways), j.end - 1, l.ways, b).0);
            }
            fig.junctions.push(j);
        }
        let mut gaps = std::mem::take(&mut fig.body.intervals)
            .into_iter()
            .map(|gaps| {
                gaps.into_iter()
                    .map(|g| (g.span(rows, edits).0, g))
                    .collect::<BTreeMap<_, _>>()
            })
            .collect::<Vec<_>>();
        // The row start has to belong to this arm. A closing
        // brace can end one body and start the next on that row.
        let mut doubts = BTreeMap::new();
        let mut selections = BTreeMap::new();
        for e in self.edges {
            let Edge {
                x,
                slot,
                pen,
                end,
                shoulder,
            } = e;
            let brush = pen.brush;
            let a = pen.when.y(rows) + pen.shoulder;
            let b = end.y(rows) - shoulder;
            let visible = branches
                .changing
                .get(slot)
                .filter(|_| brush != Brush::Waiting);
            let calendar = visible.map(|shifts| {
                doubts.entry((slot, pen.ways)).or_insert_with(|| {
                    let mut spans: Vec<_> = shifts
                        .iter()
                        .filter(|(_, w)| **w & pen.ways != 0)
                        .map(|(&p, _)| p)
                        .collect();
                    spans.extend(
                        branches
                            .code
                            .iter()
                            .filter(|(_, w)| w & pen.ways == 0)
                            .map(|&(row, _)| (row - 1, row)),
                    );
                    if let Some(arm) = branches.legs.get(&pen.ways) {
                        // (mark, change] is a set of row starts.
                        // Only starts after entry and through the
                        // last row of a body belong to the arm.
                        match arm.body {
                            None => spans.push((0, usize::MAX)),
                            Some(body) => {
                                spans.push((0, body.first));
                                spans.push((body.last, usize::MAX));
                            }
                        }
                    }
                    Connections::new(rows, spans, declarations[slot])
                })
            });
            // The slants shorten this vertical, but its two stops
            // are still on the rows of the actual rings.
            let high = rows[pen.when.row].last;
            let low = end.y(rows);
            let mask = selections
                .entry((slot, pen.ways))
                .or_insert_with(|| switches(slot, pen.ways));
            let mut cursor = a;
            let mut draw = |until: usize, ways: Ways, mut gap: Option<Interval>| {
                while cursor < until {
                    let above = match mask.range(..=cursor).next_back() {
                        Some((&y, _)) if y > high => {
                            rows[rows.partition_point(|r| r.last < y)].last
                        }
                        _ => high,
                    };
                    let below = mask
                        .range((Excluded(cursor), std::ops::Bound::Unbounded))
                        .next()
                        .map_or(low, |(&y, _)| low.min(y));
                    // A break may name only some of the visits on a
                    // straight column. A connector across disagreeing
                    // visits cannot offer a common permission.
                    let (mut brush, uniform) = paint(mask, cursor, ways, brush);
                    let (to, purpose) = if let Some(g) = gap.take() {
                        debug_assert_eq!(g.actual.unwrap_or(g.brush), brush);
                        brush = g.brush;
                        debug_assert!(until <= below);
                        (until, Purpose::Answer(Box::new(g)))
                    } else {
                        let (bottom, kind) = calendar
                            .as_ref()
                            .map_or((until, Connection::Link(true)), |c| {
                                c.next(cursor, until, above, below)
                            });
                        let purpose = match kind {
                            Connection::Scope => Purpose::Scope,
                            Connection::Link(settled) => Purpose::Connection {
                                settled: settled && uniform,
                                first: rows.partition_point(|r| r.last < cursor),
                                last: rows.partition_point(|r| r.last < bottom),
                                words: Figure::explain(
                                    columns,
                                    slot,
                                    brush,
                                    branches.words(slot, ways, rows, cursor, bottom),
                                ),
                            },
                        };
                        (bottom, purpose)
                    };
                    fig.lines.push(Stroke {
                        x,
                        slot,
                        ways,
                        brush,
                        start: cursor,
                        end: to,
                        purpose,
                    });
                    cursor = to;
                }
            };
            // A break in the left arm has no insertion meaning on
            // the parallel bypass, even at exactly the same height.
            if let Some(column) = gaps.get_mut(slot) {
                let starts: Vec<_> = column
                    .range(a.saturating_sub(KNEE)..b)
                    .filter(|(_, g)| branches.gaps[&g.key()] & pen.ways != 0)
                    .map(|(&start, _)| start)
                    .collect();
                for start in starts {
                    let g = column.remove(&start).unwrap();
                    draw(start, pen.ways, None);
                    draw(
                        g.span(rows, edits).1.min(b),
                        branches.gaps[&g.key()],
                        Some(g),
                    );
                }
            }
            draw(b, pen.ways, None);
        }
        debug_assert!(gaps.iter().all(BTreeMap::is_empty));
    }
}

struct Departure {
    token: Site,
    from: Tick,
    ways: Ways,
    columns: BTreeMap<Slot, (usize, Brush)>,
}

struct Drawing<'a> {
    through: Vec<Slot>,
    jumps: Vec<Departure>,
    rows: &'a mut [Row],
    bands: BTreeMap<usize, Vec<Track>>,
    x: Vec<usize>,
    pitch: Vec<usize>,
    pen: Vec<Option<Pen>>,
    no_variable: usize,
    free: BTreeMap<usize, usize>,
    edits: std::collections::BTreeSet<usize>,
    edge: usize,
    right: usize,
    links: Links,
}

#[derive(Default, PartialEq, Eq)]
pub(super) enum Margin {
    #[default]
    Ordinary,
    Shoulder,
    AfterEdit,
}

impl Drawing<'_> {
    fn allocate(&mut self, row: usize, track: Track) -> Tick {
        let tracks = self.bands.entry(row).or_default();
        // An ordinary point can close an inline answer. A lower
        // ring needs the vertical and then space for its slope.
        if track.ways != 0 && tracks.last().is_some_and(|t| t.margin == Margin::AfterEdit) {
            tracks.pop();
        }
        let index = tracks.len();
        tracks.push(track);
        Tick { row, track: index }
    }

    fn edge(&mut self, slot: Slot, pen: Pen, end: Tick, shoulder: usize) {
        self.links.edges.push(Edge {
            x: self.x[slot],
            slot,
            pen,
            end,
            shoulder,
        });
    }

    fn point(&mut self, m: Moment, ways: Ways, support: Ways, cuts: Vec<Slot>) {
        let free = m.arrow.as_ref().is_some_and(|a| {
            matches!(
                (a.from, a.to),
                (
                    Port::Function(_) | Port::Build(..),
                    Port::Function(_) | Port::Build(..)
                )
            )
        });
        let mut edge = if free {
            *self.free.get(&m.row).unwrap_or(&self.edge)
        } else {
            self.edge
        };
        let route = m.arrow.map(|a| Route::new(a, &self.x, &mut edge));
        if free {
            self.free.insert(m.row, edge);
        }
        // Callers deliver all parameters together. Give each other
        // effect its own track, including across sibling arms.
        let parameter = route.as_ref().is_some_and(|a| a.arrow.from == Port::Caller);
        let previous = self.bands.get(&m.row).and_then(|b| b.last());
        let when = if route.as_ref().is_some_and(|r| r.arrow.continuation)
            || parameter
                && previous.is_some_and(|t| {
                    !t.arrows.is_empty() && t.arrows.iter().all(|a| a.arrow.from == Port::Caller)
                }) {
            Tick {
                row: m.row,
                track: self.bands[&m.row].len() - 1,
            }
        } else {
            self.allocate(
                m.row,
                Track {
                    ways: support,
                    ..Track::default()
                },
            )
        };
        // A direct return can be attached to a later input on
        // another column of this call. Draw double up to that track.
        if let Some(r) = &route {
            for &(s, _) in &r.arrow.returns {
                let Some(pen) = self.pen[s] else { continue };
                if matches!(pen.brush, Brush::Full | Brush::Double)
                    && pen.when != when
                    && !m.dots.iter().any(|d| d.slot == s)
                {
                    self.edge(
                        s,
                        Pen {
                            brush: Brush::Double,
                            ..pen
                        },
                        when,
                        0,
                    );
                    self.pen[s] = Some(Pen {
                        when,
                        shoulder: 0,
                        ..pen
                    });
                }
            }
        }
        // This reference is still initialized. The conflicting
        // action on its owner closes the usable part of the stem.
        for s in cuts {
            let pen = self.pen[s].expect("loss within lifetime");
            self.edge(s, pen, when, 0);
            self.pen[s] = Some(Pen {
                when,
                shoulder: 0,
                brush: Brush::Missing,
                ..pen
            });
        }
        for d in &m.dots {
            if let Some(pen) = self.pen[d.slot] {
                self.edge(d.slot, pen, when, 0);
            }
            self.pen[d.slot] = d.after.map(|brush| Pen {
                when,
                brush,
                ways,
                shoulder: 0,
            });
        }
        self.bands.get_mut(&m.row).unwrap()[when.track]
            .add(m.dots, route, m.signs, &self.x, &mut edge);
        self.right = self.right.max(edge);
    }

    // Keep a single call sign and a common stem. Each tip is
    // paid by just its own issuing leg. The owner's vertical
    // permission belongs to both arrivals at this return.
    fn either(&mut self, stem: Word, tips: [(Ways, Moment); 2], ways: Ways) {
        let highest = tips.iter().map(|(_, m)| m.dots[0].slot).max().unwrap();
        let ring = self.x[highest] + 76;
        // At least one of the two neighbouring columns splits.
        // This leaves 137px or more between the common centres.
        debug_assert!(ring + 40 + 18 <= self.x[highest + 1]);
        let again = tips[0].1.dots[0].slot == tips[1].1.dots[0].slot;
        let row = tips[0].1.row;
        let [(a, mut top), (b, bottom)] = tips;
        let sign = top.signs.pop().unwrap();
        let from = sign.port;
        let high = self.allocate(
            row,
            Track {
                ways: a,
                ..Track::default()
            },
        );
        let middle = self.allocate(
            row,
            Track {
                ways,
                signs: vec![(ring + 40, sign)],
                ..Track::default()
            },
        );
        self.links
            .stems
            .push((middle, ring, ways, Stem { from, word: stem }));
        let low = self.allocate(
            row,
            Track {
                ways: b,
                ..Track::default()
            },
        );
        for (upper, when, mut m) in [(true, high, top), (false, low, bottom)] {
            let dot = m.dots.pop().unwrap();
            let s = dot.slot;
            let prior = self.pen[s].unwrap();
            self.edge(s, prior, when, 0);
            let brush = if prior.brush == Brush::Missing || (upper && again) {
                prior.brush
            } else {
                dot.after.unwrap()
            };
            self.pen[s] = Some(Pen {
                when,
                brush,
                ..prior
            });
            let t = &mut self.bands.get_mut(&row).unwrap()[when.track];
            t.dots.insert(self.x[s], dot);
            t.arrows.push(Route {
                start: ring,
                end: self.x[s],
                arrow: m.arrow.unwrap(),
                upper: Some(upper),
            });
        }
    }

    fn trail(&mut self, trail: Trail) -> Ways {
        let mut live = trail.ways;
        for step in trail.stages {
            match step {
                Stage::Edit { row, byte } => {
                    if self.edits.remove(&byte) {
                        let tracks = self.bands.entry(row).or_default();
                        // A split is followed by a sloping shoulder. An edit
                        // needs its whole target on the vertical below it.
                        if tracks.last().is_some_and(|t| t.margin == Margin::Shoulder) {
                            tracks.push(Track::default());
                        }
                        divide(tracks, byte);
                        tracks.last_mut().unwrap().margin = Margin::AfterEdit;
                    }
                }
                Stage::Point(m, support, cuts) => self.point(m, live, support, cuts),
                Stage::Return { stem, tips } => self.either(stem, *tips, live),
                Stage::Split {
                    fork,
                    slots,
                    arms,
                    dispatch,
                } => {
                    let domain = arms.iter().fold(0, |a, arm| a | arm.ways);
                    debug_assert!(live == domain || dispatch && live == arms[0].ways);
                    live &= self.split(fork, slots, arms, domain);
                }
                Stage::Repeat(r) => self.repeated(*r),
                Stage::Jump(token) => {
                    self.jump(token, live);
                    live = 0;
                }
            }
        }
        live
    }

    fn jump(&mut self, token: Site, ways: Ways) {
        let from = self.allocate(token.first, Track::default());
        let mut columns = BTreeMap::new();
        for i in 0..self.through.len() {
            let s = self.through[i];
            let brush = if let Some(pen) = self.pen[s].take() {
                self.edge(s, pen, from, 0);
                pen.brush
            } else {
                assert_eq!(s, self.no_variable);
                Brush::Control
            };
            columns.insert(s, (self.x[s], brush));
        }
        self.jumps.push(Departure {
            token,
            from,
            ways,
            columns,
        });
    }

    fn repeated(&mut self, r: branch::Repeat) {
        // The two arcs terminate different sets of pieces. Close the
        // current vertical before making an independent new brush.
        let first = r.keyword.first;
        let last = r.brace.last;
        for row in &mut self.rows[first..=last] {
            row.fork = true;
        }
        let head = self.allocate(first, Track::default());
        // Separate the returning rails as they arrive at the same
        // ring. Reserve height before any mark in the next test.
        for _ in 0..(r.returns.len().saturating_sub(1) * 16).div_ceil(PITCH) {
            let next = self.allocate(first, Track::default());
            self.rows[first].slopes.insert(next.track);
        }
        let yes = r.body.ways;
        let tests = r.dispatch.as_ref().map_or(yes, |d| d.test.ways);
        for (&s, &brush) in &r.start {
            let incoming = self.pen[s].take().expect("incoming binding");
            self.edge(s, incoming, head, 0);
            self.pen[s] = Some(Pen {
                when: head,
                shoulder: 0,
                ways: tests,
                brush,
            });
        }
        // Without a switch the body starts at the head. Only
        // explicit departures can then resume after the loop.
        let mut exits = r.start;
        let dispatch = r.dispatch.map(|d| {
            self.trail(d.test);
            let switch = self.allocate(d.row, Track::default());
            for (&s, brush) in &mut exits {
                let stem = self.pen[s].take().unwrap();
                self.edge(s, stem, switch, 0);
                *brush = stem.brush;
                self.pen[s] = Some(Pen {
                    when: switch,
                    shoulder: 0,
                    ways: yes,
                    brush: *brush,
                });
            }
            (switch, d.skip)
        });
        if exits.is_empty() {
            exits.insert(self.no_variable, Brush::Control);
        }
        self.through = exits.keys().copied().collect();
        let before = self.links.splits.len();
        let live = self.trail(r.body);
        debug_assert_eq!(live, r.returns.get(&r.brace.start).map_or(0, |a| a.ways));
        let (continues, jumps): (Vec<_>, Vec<_>) = std::mem::take(&mut self.jumps)
            .into_iter()
            .partition(|d| r.returns.contains_key(&d.token.start));
        debug_assert_eq!(r.returns.len(), continues.len() + usize::from(live != 0));
        self.through.clear();
        let back = (live != 0).then(|| self.allocate(last, Track::default()));
        // Nest the rails in order of departure. The earliest one
        // takes the outside. All point at the same resumption.
        let branches = jumps.len() + usize::from(dispatch.is_some());
        let approaches = (branches.saturating_sub(1) * 16).div_ceil(PITCH);
        for _ in 0..approaches {
            self.allocate(last, Track::default());
        }
        let exit = r
            .leave
            .as_ref()
            .map(|leave| (self.allocate(last, Track::default()), leave.ways));
        if let Some((end, _)) = exit {
            self.rows[last]
                .slopes
                .extend(end.track + 1 - approaches..=end.track);
        }
        for (s, brush) in exits {
            let center = self.x[s];
            let reach = 76
                + if jumps.is_empty() && continues.is_empty() {
                    0
                } else {
                    self.links.splits[before..]
                        .iter()
                        .filter(|(_, _, j)| j.slot == s)
                        .flat_map(|(_, _, j)| &j.legs)
                        .map(|l| l.x.abs_diff(center))
                        .max()
                        .unwrap_or(0)
                };
            if let Some(back) = back {
                if s != self.no_variable {
                    let pen = self.pen[s].take().unwrap();
                    self.edge(s, pen, back, 0);
                }
                let claim = if dispatch.is_some() {
                    Claim::BackToTest
                } else {
                    Claim::BackToBody
                };
                let arrow = &r.returns[&r.brace.start];
                let link = arrow.reasons.get(&s).cloned().unwrap_or_else(|| {
                    Word::new(Fact::Control(r.brace.start, r.brace.end), claim, r.brace)
                        .also(r.keyword)
                });
                self.links.sides.push((
                    back,
                    head,
                    Side {
                        slot: s,
                        jump: false,
                        start_x: center,
                        reach: reach + 18 * continues.len(),
                        rise: 0,
                        from: 0,
                        to: 0,
                        ways: live,
                        next: arrow.next,
                        link,
                    },
                ));
            }
            for (i, d) in continues.iter().enumerate() {
                let arrow = &r.returns[&d.token.start];
                debug_assert_eq!(arrow.ways, d.ways);
                let claim = if dispatch.is_some() {
                    Claim::ContinueTest
                } else {
                    Claim::ContinueBody
                };
                let link = arrow.reasons.get(&s).cloned().unwrap_or_else(|| {
                    Word::new(Fact::Control(d.token.start, d.token.end), claim, d.token)
                        .also(r.keyword)
                });
                // The latest return takes the outside on the left.
                self.links.sides.push((
                    d.from,
                    head,
                    Side {
                        slot: s,
                        jump: true,
                        start_x: d.columns[&s].0,
                        reach: reach + 18 * i,
                        rise: 16 * (r.returns.len() - 1 - i),
                        from: 0,
                        to: 0,
                        ways: d.ways,
                        next: arrow.next,
                        link,
                    },
                ));
            }
            if r.returns.is_empty() {
                self.links.heads.push((
                    s,
                    head,
                    tests,
                    Word::new(
                        Fact::Control(r.keyword.start, r.keyword.end),
                        Claim::StartLoop,
                        r.keyword,
                    ),
                ));
            }
            let Some((after, next)) = exit else { continue };
            let mut resumed = None;
            if let Some((from, no)) = dispatch {
                resumed = Some(brush);
                self.links.sides.push((
                    from,
                    after,
                    Side {
                        slot: s,
                        jump: false,
                        start_x: center,
                        reach: reach + 18 * jumps.len(),
                        rise: 0,
                        from: 0,
                        to: 0,
                        ways: no,
                        next: no,
                        link: Word::new(
                            Fact::Control(r.keyword.start, r.keyword.end),
                            Claim::LeaveWhile,
                            r.keyword,
                        )
                        .also(r.brace),
                    },
                ));
            }
            for (i, jump) in jumps.iter().enumerate() {
                let (x, carried) = jump.columns[&s];
                resumed = Some(resumed.map_or(carried, |b| b.meet(carried)));
                self.links.sides.push((
                    jump.from,
                    after,
                    Side {
                        slot: s,
                        jump: true,
                        start_x: x,
                        reach: reach + 18 * (jumps.len() - i - 1),
                        rise: 16 * (i + usize::from(dispatch.is_some())),
                        from: 0,
                        to: 0,
                        ways: jump.ways,
                        next: jump.ways,
                        link: Word::new(
                            Fact::Control(jump.token.start, jump.token.end),
                            Claim::BreakLoop,
                            jump.token,
                        )
                        .also(r.brace),
                    },
                ));
            }
            if s != self.no_variable {
                self.pen[s] = Some(Pen {
                    when: after,
                    shoulder: 0,
                    ways: next,
                    brush: resumed.expect("exit arrival"),
                });
            }
        }
        if let Some(leave) = r.leave {
            self.trail(leave);
        }
    }

    // A test dot may stand next to the rings of this choice.
    // Check the incoming strokes as well as the dot. Reading `a`
    // can have stopped a reference on a different column at the
    // very same height, even when only some visits lose it.
    fn beside_test(&self, test: Site, slots: &[Slot]) -> Option<Tick> {
        let row = test.last;
        let (last, earlier) = self.bands.get(&row)?.split_last()?;
        let tick = Tick {
            row,
            track: earlier.len(),
        };
        let dot = last.dots.values().next()?;
        let word = &dot.words[0];
        (last.dots.len() == 1
            && matches!(word.claim, Claim::Test(_))
            && test.start <= word.pieces[0].start
            && word.pieces[0].end <= test.end
            && slots
                .iter()
                .all(|&s| s != dot.slot && self.pen[s].is_none_or(|p| p.when != tick)))
        .then_some(tick)
    }

    fn split(
        &mut self,
        fork: history::Fork,
        slots: Vec<Slot>,
        arms: Vec<Trail>,
        ways: Ways,
    ) -> Ways {
        let row = fork.test.last;
        self.rows[row].fork = true;
        self.rows[fork.join].fork = true;
        // A column first supplied in the arms has no upper ring.
        // Do not reserve an empty track for an invisible split.
        let top = slots
            .iter()
            .any(|&s| s == self.no_variable || self.pen[s].is_some())
            .then(|| {
                self.beside_test(fork.test, &slots)
                    .unwrap_or_else(|| self.allocate(row, Track::default()))
            });
        let mut columns = vec![];
        let mut spread = 0;
        for &s in &slots {
            let original = self.pen[s].take();
            if let Some(pen) = original {
                self.edge(s, pen, top.expect("incoming stroke"), 0);
            }
            let before = if s == self.no_variable {
                Some(Brush::Control)
            } else {
                original.map(|p| p.brush)
            };
            let width: usize = arms
                .iter()
                .map(|a| a.widths.get(&s).copied().unwrap_or(1))
                .sum();
            let span = (width - 1) * self.pitch[s];
            spread = spread.max(span);
            let left = self.x[s] - span / 2;
            let j = Junction {
                slot: s,
                x: self.x[s],
                ways,
                fork: fork.clone(),
                before,
                shoulder: 0,
                start: None,
                end: 0,
                legs: vec![],
            };
            columns.push((original, j, left, vec![]));
        }
        // Leave room for the rays to separate. Binary splits point
        // in opposite directions even when one side contains a fork.
        let extra = if arms.len() > 2 {
            spread.saturating_sub(2 * LANE).div_ceil(LANE)
        } else {
            0
        };
        let shoulder = KNEE + PITCH * extra;
        if let Some(t) = top {
            self.rows[row]
                .slopes
                .extend(t.track + 1..=t.track + 1 + extra);
            for _ in 0..extra {
                self.allocate(row, Track::default());
            }
            self.bands.get_mut(&row).unwrap().last_mut().unwrap().margin = Margin::Shoulder;
        }
        let mut live = 0;
        for arm in arms {
            for (_, j, left, _) in &mut columns {
                let s = j.slot;
                let count = arm.widths.get(&s).copied().unwrap_or(1);
                self.x[s] = *left + (count - 1) * self.pitch[s] / 2;
                *left += count * self.pitch[s];
                self.pen[s] = j.before.map(|brush| Pen {
                    when: top.expect("upper slope"),
                    brush,
                    ways: arm.ways,
                    shoulder,
                });
            }
            let selected = arm.ways;
            live |= self.trail(arm);
            for (_, j, _, ends) in &mut columns {
                let s = j.slot;
                let pen = self.pen[s].take();
                j.legs.push(Leg {
                    x: self.x[s],
                    ways: selected,
                    after: pen.map(|p| p.brush),
                });
                ends.extend(pen.map(|p| (self.x[s], p)));
            }
        }
        // An input can be spent on every arm of a dispatch. Without
        // a surviving stroke there is no lower ring to reserve.
        let bottom = if live == 0 || columns.iter().all(|(_, _, _, ends)| ends.is_empty()) {
            top.expect("split without a lower ring")
        } else {
            for _ in 0..extra {
                self.allocate(fork.join, Track::default());
            }
            let bottom = self.allocate(fork.join, Track::default());
            self.rows[fork.join]
                .slopes
                .extend(bottom.track - extra..=bottom.track);
            bottom
        };
        for (original, mut j, _, ends) in columns {
            j.shoulder = shoulder;
            let s = j.slot;
            let Some(first) = ends.first() else {
                // No value survives to join. A companion column
                // still carries all the ways to the lower ring.
                debug_assert!(live == 0 || j.before == Some(Brush::Waiting));
                self.x[s] = j.x;
                self.links.splits.push((top, bottom, j));
                continue;
            };
            let mut after = first.1.brush;
            for (x, pen) in ends {
                self.x[s] = x;
                self.edge(s, pen, bottom, shoulder);
                after = after.meet(pen.brush);
            }
            self.x[s] = j.x;
            self.pen[s] = (s != self.no_variable || original.is_some()).then_some(Pen {
                when: bottom,
                brush: after,
                ways: if live == ways {
                    original.map_or(ways, |p| p.ways)
                } else {
                    live
                },
                shoulder: 0,
            });
            self.links.splits.push((top, bottom, j));
        }
        live
    }
}

fn space(trail: &Trail, pad: &mut [Room]) {
    for stage in &trail.stages {
        match stage {
            Stage::Repeat(r) => {
                for child in r.parts() {
                    space(child, pad);
                }
                let room = 92 + 18 * r.body.departures();
                if r.start.is_empty() {
                    let p = pad.last_mut().unwrap();
                    p.side = p.side.max(room);
                }
                for &s in r.start.keys() {
                    let p = &mut pad[s];
                    p.side = p.side.max(room);
                }
            }
            Stage::Point(m, ..) => Room::include(pad, m),
            Stage::Return { .. } | Stage::Edit { .. } | Stage::Jump(_) => {}
            Stage::Split { arms, .. } => {
                for arm in arms {
                    space(arm, pad);
                }
            }
        }
    }
}

pub(super) fn arrange(mut body: Body, rows: &mut [Row], left: usize) -> (Plan, usize) {
    let no_variable = body.columns.len();
    let mut right = left;
    rows[body.top].header |= no_variable > body.omitted.len();
    let branches = body.branches.as_mut().unwrap();
    let mut pad = vec![Room::MIN; no_variable + 1];
    space(&branches.root, &mut pad);
    // An adjacent stroke has its own hit width. Reserve eight
    // pixels past the sign's padded box on either side.
    let pitch: Vec<_> = pad.iter().map(|r| LANE.max(r.side + 8)).collect();
    let mut x = vec![];
    for (s, room) in pad.iter().enumerate() {
        if body.omitted.contains(&s) {
            x.push(0);
            continue;
        }
        let Some(&count) = branches.root.widths.get(&s) else {
            debug_assert_eq!(s, no_variable);
            break;
        };
        let core = body.columns.get(s).map_or(room.side, |c| room.half(c));
        let half = core + (count - 1) * pitch[s] / 2;
        x.push(right + half);
        right += 2 * half;
    }
    let mut d = Drawing {
        through: vec![],
        jumps: vec![],
        rows,
        bands: BTreeMap::new(),
        x: x.clone(),
        pitch,
        pen: vec![None; x.len()],
        no_variable,
        free: BTreeMap::new(),
        edits: body
            .intervals
            .iter()
            .flatten()
            .filter_map(|g| g.inline)
            .collect(),
        edge: right,
        right,
        links: Links::default(),
    };
    let ways = branches.root.ways;
    let root = std::mem::take(&mut branches.root);
    branches.root.ways = ways;
    d.trail(root);
    debug_assert!(d.edits.is_empty());
    debug_assert!(d.pen.iter().all(Option::is_none));
    (
        Plan {
            body,
            x,
            rows: d.bands,
            links: Some(d.links),
        },
        d.right,
    )
}
