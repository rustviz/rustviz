//! Follow one complete assignment of choices at a time through the
//! measured dots and rings. Between consecutive stops this path owes
//! exactly one straight stroke. A shared stroke takes the intersection
//! of *all* these obligations, including continuations of earlier joins.
use super::*;

pub(super) enum Stop {
    Start(Px, Access),
    Suspend(Px),
    // The failed test has already run. Carry its final state
    // through the arc without painting a vertical in the body.
    Leave(Px, Px),
    Jump(Px, Px, Option<Px>),
    Continue(Px, Px),
    Dot(Px, Px, Option<Access>),
    Return(Px),
    Pass(Px),
    Lost(Px),
    Begin(Px, Px, Ways),
    Open(Px, Px, Px, Ways, Px),
    Close(Px, Px, Px, Ways, Option<Px>),
}

impl Stop {
    fn y(&self) -> Option<Px> {
        match *self {
            Stop::Start(y, ..)
            | Stop::Suspend(y)
            | Stop::Leave(y, _)
            | Stop::Jump(y, _, _)
            | Stop::Continue(y, _)
            | Stop::Dot(y, ..)
            | Stop::Lost(y)
            | Stop::Return(y)
            | Stop::Pass(y)
            | Stop::Open(y, ..)
            | Stop::Close(y, ..) => Some(y),
            Stop::Begin(..) => None,
        }
    }
}

#[derive(Default)]
struct Paint {
    ways: Ways,
    access: Option<Access>,
}

impl Paint {
    fn add(&mut self, bit: Ways, a: Access) -> Result<()> {
        ensure!(self.ways & bit == 0, "duplicate incidence");
        self.ways |= bit;
        self.access = Some(match (self.access, a) {
            (None, _) => a,
            (Some(x), _) if x == a => a,
            (Some(Access::Read | Access::ReadWrite), Access::Read | Access::ReadWrite) => {
                Access::Read
            }
            (Some(Access::None), Access::Read | Access::ReadWrite)
            | (Some(Access::Read | Access::ReadWrite), Access::None) => Access::None,
            _ => bail!("different kinds of lane"),
        });
        Ok(())
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct Edge {
    slot: Slot,
    x: Px,
    a: Px,
    b: Px,
}

#[derive(Default)]
pub(super) struct Lines {
    indexed: BTreeMap<(Slot, Ways), BTreeMap<Px, Edge>>,
    straight: BTreeMap<Edge, Paint>,
    hidden: Vec<BTreeMap<Px, bool>>,
    slopes: BTreeMap<(Slot, Ways, bool), Paint>,
}

impl Ring {
    // The 13px transparent target is allowed only where it cannot
    // cover the ink of a sibling. Measure the *shortened* segment.
    // All rays have the same rise. On an ideal ray, distance from
    // its neighbour grows linearly from zero at the ring.
    fn target(&self, node: Element<'_>, x: Px, top: bool) -> Result<[(Px, Px); 2]> {
        let hit = endpoints(node.first_child().context("no slant target")?)?;
        let (tip, knee) = if top {
            (hit[0], hit[1])
        } else {
            (hit[1], hit[0])
        };
        let y = if top {
            self.a.context("missing split")?
        } else {
            self.b.context("missing join")?
        };
        let dy = if top { 1 } else { -1 };
        ensure!(knee == (x, y + dy * self.shoulder), "target misses knee");
        let lift = (tip.1 - y) * dy;
        ensure!(
            lift > 0 && lift * 4 <= self.shoulder * 3,
            "short or reversed leg target"
        );
        let dx = i128::from(x - self.x);
        let h = i128::from(self.shoulder);
        let t = i128::from(lift);
        // At most half a pixel of rounding at the inner end.
        ensure!(
            (i128::from(tip.0 - self.x) * h - dx * t).abs() * 2 <= h,
            "target off ray"
        );
        for &other in &self.axes {
            if other == x {
                continue;
            }
            let u = i128::from(other - self.x);
            let lower = if u * dx + h * h <= 0 {
                // The closest point on the other ray is its origin.
                (dx * dx + h * h).isqrt()
            } else {
                // Determinant divided by an upper bound on length.
                (dx - u).abs() * h / ((u * u + h * h).isqrt() + 1)
            };
            // Radius 6.5, ink within 4, rounding at most 0.5.
            ensure!(lower * t > 11 * h, "leg target across a sibling");
        }
        Ok(hit)
    }
}

// Read each row below a stop, until the next stop. The question
// is about exactly these visits, including all earlier arrivals.
struct Rows<'a, 'h> {
    grid: &'a Grid,
    family: &'a Family<'h>,
    code: BTreeMap<usize, BTreeSet<Ways>>,
    bodies: BTreeMap<Ways, Option<Site>>,
    declarations: Vec<Option<Declaration<'a>>>,
}

impl<'a, 'h> Rows<'a, 'h> {
    fn new(grid: &'a Grid, family: &'a Family<'h>, lines: &BTreeMap<Edge, Paint>) -> Self {
        let mut code = BTreeMap::<_, BTreeSet<_>>::new();
        let mut bodies = BTreeMap::new();
        for fork in family.forks.values() {
            for (arm, &mask) in fork.syntax.arms.iter().zip(&fork.choices) {
                bodies.insert(mask, arm.body);
                let mut collect = |site| {
                    for row in grid.words(site) {
                        code.entry(row).or_default().insert(mask);
                    }
                };
                if let history::Label::Case { pattern, .. } = arm.label {
                    collect(pattern);
                }
                if let Some(body) = arm.body {
                    collect(body);
                }
            }
        }
        // Measure the earliest incident vertical over all arrivals.
        // A first dot in just one arm can precede the semicolon.
        let columns = &family.visits[0].c.columns;
        let mut first = vec![Px::MAX; columns.len() + 1];
        for e in lines.keys() {
            first[e.slot] = first[e.slot].min(e.a);
        }
        let declarations = columns
            .iter()
            .zip(first)
            .map(|(col, y)| Declaration::at(grid, col, y))
            .collect();
        Self {
            grid,
            family,
            code,
            bodies,
            declarations,
        }
    }

    fn settled(&self, s: Slot, ways: Ways, row: usize) -> bool {
        if let Some(body) = self.bodies.get(&ways) {
            // Test the row start against the independently checked
            // extent of this expression. A bypass has no expression.
            if !body.is_some_and(|b| b.first < row && row <= b.last) {
                return false;
            }
        }
        if self
            .code
            .get(&row)
            .is_some_and(|arms| arms.iter().any(|w| ways & w == 0))
        {
            return false;
        }
        self.family
            .visits
            .iter()
            .enumerate()
            .filter(|(i, _)| ways & (1 << i) != 0)
            .all(|(_, v)| connections::settled(&v.c.columns[s], row))
    }

    // A knee can come 16 pixels past the last track of a row.
    // The reserved margin guarantees that looking back 16 from
    // any start recovers its own row. The lower knee is already
    // nearer its own row and strictly below the previous stack.
    fn links(
        &self,
        e: Edge,
        ways: Ways,
        state: Access,
        hidden: &BTreeMap<Px, bool>,
        a: Px,
        b: Px,
        add: &mut impl FnMut(Px, Px, Ways, Role<'a, Gap>) -> Result<()>,
    ) -> Result<()> {
        if a == b {
            return Ok(());
        }
        if matches!(state, Access::Waiting | Access::Control) {
            return add(a, b, ways, Role::Link(true));
        }
        let mut from = a;
        let mut top = hidden
            .range(..=a)
            .next_back()
            .map_or(e.a - 16, |(&y, _)| y.max(e.a - 16));
        for bottom in hidden.range(a + 1..e.b).map(|(&y, _)| y).chain([e.b]) {
            let to = b.min(bottom);
            connections::read(
                self.grid,
                top..bottom,
                from..to,
                self.declarations[e.slot],
                |row| self.settled(e.slot, ways, row),
                |a, b, role| add(a, b, ways, role),
            )?;
            if to == b {
                break;
            }
            from = to;
            top = bottom;
        }
        Ok(())
    }
}

impl Lines {
    pub(super) fn new(grid: &Grid, columns: &[Column]) -> Result<Self> {
        let mut hidden = columns
            .iter()
            .map(|c| lookup(grid, c))
            .collect::<Result<Vec<_>>>()?;
        hidden.push(BTreeMap::new());
        Ok(Self {
            hidden,
            ..Self::default()
        })
    }

    pub fn follow(&mut self, bit: Ways, v: &mut Visit<'_>, centers: &[Px]) -> Result<()> {
        for (s, stops) in v.stops.iter_mut().enumerate() {
            if stops.is_empty() {
                continue;
            }
            let plain = s == v.c.columns.len();
            // The end of a combined direct borrow can be at the
            // last call input on another leg. Reconstruct the split
            // of the stroke from the actual input heights.
            let mut changes = BTreeMap::new();
            for stop in stops.iter() {
                if let Stop::Dot(y, _, after) = *stop {
                    ensure!(changes.insert(y, after).is_none(), "two states on a row");
                }
            }
            v.geo.joined_loans(s, &mut changes)?;
            for stop in stops.iter_mut() {
                if let Stop::Dot(y, _, after) = stop {
                    *after = changes.remove(y).context("undated state")?;
                }
            }
            for (y, state) in changes {
                ensure!(
                    state == Some(Access::ReadWrite),
                    "wrong end of direct borrow"
                );
                stops.push(Stop::Return(y));
            }
            let origin = centers[s];
            let mut active = None;
            let mut x = origin;
            let mut route = vec![];
            // A fresh column starts at one receipt per visit. Its
            // surrounding joins nest. Select the incident lanes from
            // outer to inner before reading the first visible mark.
            // Stable sort preserves the visit's order for this prefix.
            stops.sort_by_key(Stop::y);
            for stop in stops {
                let Some(at) = stop.y() else {
                    let Stop::Begin(ring, chosen, ways) = *stop else {
                        unreachable!()
                    };
                    ensure!(
                        !plain && active.is_none() && ring == x && ways & bit != 0,
                        "wrong initial lane"
                    );
                    route.push((ring, ways));
                    x = chosen;
                    continue;
                };
                let end = if let Stop::Close(.., Some(dy)) = *stop {
                    at - dy
                } else {
                    at
                };
                if let Some((a, access)) = active {
                    let edge = Edge {
                        slot: s,
                        x,
                        a,
                        b: end,
                    };
                    ensure!(
                        a < end
                            && self
                                .indexed
                                .entry((s, bit))
                                .or_default()
                                .insert(a, edge)
                                .is_none(),
                        "overlaid stops"
                    );
                    self.straight.entry(edge).or_default().add(bit, access)?;
                }
                match *stop {
                    Stop::Begin(..) => unreachable!(),
                    Stop::Start(_, state) => {
                        ensure!(
                            active.is_none() && route.is_empty(),
                            "arrival in a continuing lane"
                        );
                        active = Some((at, state));
                    }
                    Stop::Continue(_, lane) => {
                        ensure!(
                            x == lane && (plain || active.is_some()),
                            "no continuing lane"
                        );
                        active = None;
                        route.clear();
                        x = origin;
                    }
                    Stop::Jump(_, lane, resume) => {
                        ensure!(x == lane, "jump off another lane");
                        if let Some(next) = resume {
                            ensure!(at < next, "reversed break");
                            active = if plain {
                                None
                            } else {
                                Some((next, active.context("break outside lane")?.1))
                            };
                        } else {
                            ensure!(plain || active.is_none(), "unclosed local at break");
                            active = None;
                        }
                        route.clear();
                        x = origin;
                    }
                    Stop::Leave(start, finish) => {
                        let (_, state) = active.context("skip from a missing column")?;
                        ensure!(start < finish && route.is_empty(), "bad leaving edge");
                        active = Some((finish, state));
                    }
                    Stop::Suspend(_) => {
                        ensure!(
                            active.take().is_some() && route.is_empty(),
                            "missing incoming state"
                        );
                    }
                    Stop::Dot(_, axis, after) => {
                        ensure!(!plain && x == axis, "dot off its leg");
                        active = after.map(|state| (at, state));
                    }
                    Stop::Lost(_) => {
                        let (_, prior) = active.context("loss outside lifetime")?;
                        ensure!(prior != Access::None, "wrong cause of invalidation");
                        active = Some((at, Access::None));
                    }
                    Stop::Pass(_) => {
                        let (_, prior) = active.context("continuation outside owner's lifetime")?;
                        active = Some((at, prior));
                    }
                    Stop::Return(_) => {
                        ensure!(
                            active.is_some_and(|(_, a)| a == Access::Read),
                            "unexpected return"
                        );
                        active = Some((at, Access::ReadWrite));
                    }
                    Stop::Open(_, ring, chosen, ways, dy) => {
                        ensure!(ring == x && ways & bit != 0, "split off column");
                        let prior = if plain {
                            Access::Control
                        } else {
                            active.context("split outside lifetime")?.1
                        };
                        self.slopes
                            .entry((s, ways, true))
                            .or_default()
                            .add(bit, prior)?;
                        active = Some((at + dy, prior));
                        route.push((ring, ways));
                        x = chosen;
                    }
                    Stop::Close(_, ring, chosen, ways, outgoing) => {
                        ensure!(
                            chosen == x && route.pop() == Some((ring, ways)),
                            "changed legs before join"
                        );
                        x = ring;
                        if outgoing.is_none() {
                            ensure!(
                                !plain && active.is_none(),
                                "temporary still present at join"
                            );
                            continue;
                        }
                        let prior = active.context("end of missing leg")?.1;
                        self.slopes
                            .entry((s, ways, false))
                            .or_default()
                            .add(bit, prior)?;
                        active = (!plain || !route.is_empty()).then_some((at, prior));
                    }
                }
            }
            ensure!(active.is_none() && route.is_empty(), "unclosed route");
        }
        Ok(())
    }

    pub fn leg(
        &mut self,
        grid: &Grid,
        family: &Family<'_>,
        s: Slot,
        mut m: Mark<'_>,
        ways: Ways,
        ring: &Ring,
        x: Px,
    ) -> Result<()> {
        m.arm(grid, family, ways)?;
        m.tag.finish()?;
        let mut pieces = vec![];
        let mut strokes = m.el.children();
        if let Some(a) = ring.a {
            let upper = strokes.next().context("missing upper slope")?;
            pieces.push((upper, true, (ring.x, a), (x, a + ring.shoulder)));
        }
        let (test, _) = family.arms.get(&ways).context("unknown leg")?;
        let reaches = family.forks[test].reaches & ways;
        if let Some(b) = ring.b.filter(|_| reaches != 0) {
            let lower = strokes.next().context("missing lower slope")?;
            pieces.push((lower, false, (x, b - ring.shoulder), (ring.x, b)));
        }
        ensure!(strokes.next().is_none(), "extra slope");
        for (node, top, u, v) in pieces {
            let p = self.slopes.remove(&(s, ways, top)).context("extra slope")?;
            ensure!(
                p.ways == if top { ways } else { reaches },
                "missing selected path"
            );
            segment(
                node,
                Tag::open(node, "g")?,
                Some(ring.target(node, x, top)?),
                u,
                v,
                selection(
                    &self.hidden[s],
                    if top { u.1 } else { v.1 - 1 },
                    p.access.context("empty slope")?,
                ),
                false,
            )?;
        }
        Ok(())
    }

    fn gap(&self, grid: &Grid, s: Slot, g: &Gap) -> Result<Edge> {
        let (first, last) = (grid.last(g.first - 1), grid.first(g.last));
        let mid = (first + last) / 2;
        let path = 1 << g.ways.trailing_zeros();
        let (_, &e) = self
            .indexed
            .get(&(s, path))
            .and_then(|map| map.range(..=mid).next_back())
            .context("missing gap line")?;
        ensure!(
            mid < e.b && (first >= e.a || first + 16 == e.a) && (last <= e.b || last - 16 == e.b),
            "gap crosses change"
        );
        let paint = &self.straight[&e];
        ensure!(
            paint.ways & g.ways == g.ways
                && paint.access.map(|x| selection(&self.hidden[s], mid, x)) == Some(g.actual)
                && self.hidden[s]
                    .range(first.max(e.a) + 1..last.min(e.b))
                    .next()
                    .is_none(),
            "edit on wrong leg or state"
        );
        Ok(e)
    }

    pub fn verify<'a>(
        self,
        grid: &Grid,
        f: &Function,
        family: &'a Family<'_>,
        strokes: Vec<(Slot, Ways, Mark<'_>)>,
        signs: &BTreeMap<Px, Vec<(Px, Px)>>,
    ) -> Result<()> {
        ensure!(self.slopes.is_empty(), "missing slope");
        let mut parts: BTreeMap<Edge, Vec<_>> = BTreeMap::new();
        for (&(s, _), g) in &family.gaps {
            let e = self.gap(grid, s, g)?;
            parts.entry(e).or_default().push(g);
        }
        let rows = Rows::new(grid, family, &self.straight);
        let mut pieces = BTreeMap::new();
        for (e, p) in self.straight {
            for (_, positions) in signs.range(e.a..=e.b) {
                ensure!(
                    positions.iter().all(|&(x, r)| (x - e.x).abs() > r + 6),
                    "sign across a lane"
                );
            }
            let state = p.access.context("empty stroke")?;
            let hidden = &self.hidden[e.slot];
            let mut add = |a: Px, b: Px, ways: Ways, role| -> Result<()> {
                let state = selection(hidden, a, state);
                ensure!(
                    a < b
                        && pieces
                            .insert(Edge { a, b, ..e }, (ways, state, role))
                            .is_none(),
                    "overlaid lines"
                );
                Ok(())
            };
            let mut a = e.a;
            for g in parts.remove(&e).unwrap_or_default() {
                let start = e.a.max(grid.last(g.first - 1));
                let end = e.b.min(grid.first(g.last));
                ensure!(start >= a, "overlapping gap");
                ensure!(
                    rows.declarations[e.slot].is_none_or(|d| d.last <= start),
                    "answer before declaration"
                );
                rows.links(e, p.ways, state, hidden, a, start, &mut add)?;
                add(start, end, g.ways, Role::Answer(g))?;
                a = end;
            }
            rows.links(e, p.ways, state, hidden, a, e.b, &mut add)?;
        }
        ensure!(parts.is_empty(), "uncovered edits");
        for (slot, ways, mut m) in strokes {
            let first = m.el.first_child().context("missing line")?;
            let [(u, a), (_, b)] = endpoints(first)?;
            let x = u
                + if m.kind == "connector" && first.attribute("stroke-width") == Some("1.6") {
                    2
                } else {
                    0
                };
            let (support, state, role) =
                pieces.remove(&Edge { slot, x, a, b }).with_context(|| {
                    format!("unexpected line on column {slot} at {x} from {a} to {b}")
                })?;
            ensure!(ways == support, "line on other paths");
            // A hypothetical edit can lose a permission at the
            // break alone. The surrounding stroke is still owed.
            let state = match &role {
                Role::Answer(g) => {
                    ensure!(state == g.actual, "wrong access before the edit");
                    g.state
                }
                _ => state,
            };
            let full = match role {
                Role::Answer(g) => {
                    ensure!(m.kind == "line", "missing edit hover");
                    m.dates(g.first - 1, g.last)?;
                    m.caption()?.verify(grid, [&g.word])?;
                    true
                }
                Role::Scope(decl, word) => {
                    ensure!(m.kind == "scope", "missing declaration");
                    m.dates(decl.first, decl.last)?;
                    m.caption()?.verify(grid, [word])?;
                    false
                }
                Role::Link(full) => {
                    if family.arms.contains_key(&ways) {
                        ensure!(m.kind == "rail", "missing leg hover");
                        m.arm(grid, family, ways)?;
                    } else if f.iteration.is_some() {
                        ensure!(m.kind == "state", "missing state between stops");
                        m.dates(grid.row(a), grid.row(b))?;
                        let w = repeat::occupant(f, family, slot, ways, a)?;
                        m.caption()?.verify(grid, [&w])?;
                    } else {
                        ensure!(m.kind == "connector", "hover outside break");
                        m.tag.expect("pointer-events", "none")?;
                    }
                    full
                }
            };
            let hit = (m.kind != "connector").then_some([(x, a), (x, b)]);
            segment(m.el, m.tag, hit, (x, a), (x, b), state, full)?;
        }
        ensure!(pieces.is_empty(), "missing strokes");
        Ok(())
    }
}
