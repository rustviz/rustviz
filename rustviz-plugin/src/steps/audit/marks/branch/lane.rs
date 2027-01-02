//! Follow one complete assignment of choices at a time through the
//! measured dots and rings. Between consecutive stops this path owes
//! exactly one straight stroke. A shared stroke takes the intersection
//! of *all* these obligations, including continuations of earlier joins.
use super::*;

pub(super) enum Stop {
    Dot(Px, Px, Option<Access>),
    Return(Px, Access),
    Member(Px, Option<Access>),
    Pass(Px),
    Lost(Px),
    Begin(Px, Px, Ways),
    Open(Px, Px, Px, Ways, Px),
    Close(Px, Px, Px, Ways, Option<Px>),
}

impl Stop {
    fn y(&self) -> Option<Px> {
        match *self {
            Stop::Dot(y, ..)
            | Stop::Lost(y)
            | Stop::Return(y, _)
            | Stop::Member(y, _)
            | Stop::Pass(y)
            | Stop::Open(y, ..)
            | Stop::Close(y, ..) => Some(y),
            Stop::Begin(..) => None,
        }
    }
}

impl Ink<'_> {
    // Recover effects from the measured transfers. A dot cuts its
    // actual lane, and possibly some strokes of the same product.
    // An uncharged arrival must also break there if it shares the
    // physical lane. It keeps its own state across that break.
    pub(super) fn effects(&self, visits: &mut [Visit<'_>]) -> Result<()> {
        let mut paid = BTreeMap::<(Slot, Px), Ways>::new();
        for (i, v) in visits.iter_mut().enumerate() {
            v.losses = v.geo.losses(&v.history, &v.c)?;
            for (s, stops) in v.stops.iter_mut().take(v.c.columns.len()).enumerate() {
                if v.c.omitted.contains(&s) {
                    continue;
                }
                let parent = v.c.places.place(s).slot;
                let product = v.c.places.families.contains_key(&parent);
                if product && !v.geo.closed.contains_key(&parent) {
                    ensure!(stops.is_empty(), "child without an owner");
                    continue;
                }
                let mut states = BTreeMap::new();
                for stop in stops.iter() {
                    if let Stop::Dot(y, _, after) = *stop {
                        ensure!(states.insert(y, after).is_none(), "two states on a row");
                    }
                }
                v.geo.states(&v.history, &v.c, s, &mut states)?;
                // A lender can invalidate a pointer with no payment
                // in the pointer's column. Do not restore any of its
                // fields on another operation before a new receipt.
                if let Some(spans) = v.losses.get(&s) {
                    for (&at, &until) in spans {
                        if product {
                            states.entry(at).or_insert(Some(Access::None));
                            for (_, state) in states.range_mut(at..until) {
                                if state.is_some() {
                                    *state = Some(Access::None);
                                }
                            }
                        } else {
                            ensure!(!states.contains_key(&at), "loss at a dot");
                            stops.push(Stop::Lost(at));
                            *paid.entry((s, at)).or_default() |= 1 << i;
                        }
                    }
                }
                for &y in states.keys() {
                    *paid.entry((s, y)).or_default() |= 1 << i;
                }
                for stop in stops.iter_mut() {
                    if let Stop::Dot(y, _, after) = stop {
                        *after = states.remove(y).context("undated state")?;
                    }
                }
                for (y, state) in states {
                    if product {
                        stops.push(Stop::Member(y, state));
                    } else {
                        let Some(after @ (Access::ReadWrite | Access::Read)) = state else {
                            bail!("wrong end of direct borrow")
                        };
                        stops.push(Stop::Return(y, after));
                    }
                }
            }
        }
        for ((s, y), paid) in paid {
            let &(_, track) = self.marks.get(&y).context("effect without a mark")?;
            let domain = self.crossings.get(&y).copied().unwrap_or(track);
            ensure!(domain & paid == paid, "effect on another leg");
            for (i, v) in visits.iter_mut().enumerate() {
                if domain & !paid & (1 << i) != 0 {
                    v.stops[s].push(Stop::Pass(y));
                }
            }
        }
        Ok(())
    }
}

// Two accounts can give the same common permission and disagree on
// which arrival lost it. Keep the two rights for each visit as well.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Paint {
    ways: Ways,
    read: Ways,
    write: Ways,
    pub(super) access: Option<Access>,
}

impl Paint {
    pub(super) fn add(&mut self, bit: Ways, a: Access) -> Result<()> {
        ensure!(self.ways & bit == 0, "duplicate incidence");
        self.ways |= bit;
        if matches!(a, Access::Read | Access::ReadWrite) {
            self.read |= bit;
        }
        if a == Access::ReadWrite {
            self.write |= bit;
        }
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

// Independently follow the spelling on every visit to this piece.
// The physical edge can span a choice even when a question within it
// has fewer arrivals. No visibility or cut comes from a sibling.
#[derive(Default)]
struct Names(Vec<BTreeMap<Px, bool>>);

impl Names {
    fn on(&self, ways: Ways) -> impl Iterator<Item = &BTreeMap<Px, bool>> {
        self.0
            .iter()
            .enumerate()
            .filter_map(move |(v, changes)| (ways & (1 << v) != 0).then_some(changes))
    }

    fn cuts(&self, ways: Ways) -> BTreeSet<Px> {
        self.on(ways).flat_map(|m| m.keys().copied()).collect()
    }

    fn read(&self, ways: Ways, at: Px, state: Access) -> (Access, bool) {
        let mut visible = self.on(ways).map(|m| selection(m, at, state));
        let Some(first) = visible.next() else {
            return (state, true); // control
        };
        if visible.all(|a| a == first) {
            (first, true)
        } else {
            (state, false)
        }
    }
}

#[derive(Default)]
pub(super) struct Lines {
    indexed: BTreeMap<(Slot, Ways), BTreeMap<Px, Edge>>,
    straight: BTreeMap<Edge, Paint>,
    names: Vec<Names>,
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
    fn new(
        grid: &'a Grid,
        edits: &Edits,
        family: &'a Family<'h>,
        lines: &BTreeMap<Edge, Paint>,
    ) -> Self {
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
            .map(|(col, y)| Declaration::at(grid, edits, col, y))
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
        hidden: &BTreeSet<Px>,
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
            .map_or(e.a - 16, |&y| y.max(e.a - 16));
        for bottom in hidden.range(a + 1..e.b).copied().chain([e.b]) {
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
    pub(super) fn new(grid: &Grid, edits: &Edits, family: &Family<'_>) -> Result<Self> {
        let mut names: Vec<_> = family.visits[0]
            .c
            .columns
            .iter()
            .map(|_| Names::default())
            .collect();
        for v in &family.visits {
            for (n, col) in names.iter_mut().zip(&v.c.columns) {
                n.0.push(lookup(grid, edits, col)?);
            }
        }
        names.push(Names::default());
        Ok(Self {
            names,
            ..Self::default()
        })
    }

    pub fn follow(&mut self, bit: Ways, v: &mut Visit<'_>, centers: &[Px]) -> Result<()> {
        for (s, stops) in v.stops.iter_mut().enumerate() {
            if stops.is_empty() {
                continue;
            }
            let plain = s == v.c.columns.len();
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
                    Stop::Dot(_, axis, after) => {
                        ensure!(!plain && x == axis, "dot off its leg");
                        active = after.map(|state| (at, state));
                    }
                    Stop::Member(_, after) => {
                        ensure!(
                            !plain && (after.is_some() || active.is_some()),
                            "unexpected family stop"
                        );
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
                    Stop::Return(_, after) => {
                        ensure!(
                            active.is_some_and(|(_, a)| a == Access::Read),
                            "unexpected return"
                        );
                        active = Some((at, after));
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
        m.arm(grid, family, ways, &[])?;
        m.tag.finish()?;
        let mut pieces = vec![];
        let mut strokes = m.el.children();
        if let Some(a) = ring.a {
            let upper = strokes.next().context("missing upper slope")?;
            pieces.push((upper, true, (ring.x, a), (x, a + ring.shoulder)));
        }
        if let Some(b) = ring.b {
            let lower = strokes.next().context("missing lower slope")?;
            pieces.push((lower, false, (x, b - ring.shoulder), (ring.x, b)));
        }
        ensure!(strokes.next().is_none(), "extra slope");
        for (node, top, u, v) in pieces {
            let p = self.slopes.remove(&(s, ways, top)).context("extra slope")?;
            ensure!(p.ways == ways, "missing selected path");
            segment(
                node,
                Tag::open(node, "g")?,
                Some(ring.target(node, x, top)?),
                u,
                v,
                self.names[s]
                    .read(
                        ways,
                        if top { u.1 } else { v.1 - 1 },
                        p.access.context("empty slope")?,
                    )
                    .0,
                false,
            )?;
        }
        Ok(())
    }

    fn gap(&self, s: Slot, g: &Gap, first: Px, last: Px) -> Result<Edge> {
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
                && paint.access.map(|x| self.names[s].read(g.ways, mid, x))
                    == Some((g.actual, true))
                && self.names[s]
                    .cuts(g.ways)
                    .range(first.max(e.a) + 1..last.min(e.b))
                    .next()
                    .is_none(),
            "edit on wrong leg or state"
        );
        Ok(e)
    }

    pub fn verify(
        self,
        grid: &Grid,
        edits: &Edits,
        family: &Family<'_>,
        f: &Function,
        strokes: Vec<(Slot, Ways, Mark<'_>)>,
        signs: &BTreeMap<Px, Vec<(Px, Px)>>,
    ) -> Result<()> {
        ensure!(self.slopes.is_empty(), "missing slope");
        let mut parts: BTreeMap<Edge, Vec<_>> = BTreeMap::new();
        for (&(s, _), g) in &family.gaps {
            let (first, last) = match g.inline {
                Some(p) => edits.bounds(p)?,
                None => (grid.last(g.first - 1), grid.first(g.last)),
            };
            let e = self.gap(s, g, first, last)?;
            parts.entry(e).or_default().push((first, last, g));
        }
        let rows = Rows::new(grid, edits, family, &self.straight);
        // A label belongs to one track on one or more visits.
        // It must clear even a sibling with no mark on that track.
        let mut labels = BTreeMap::<Px, BTreeSet<_>>::new();
        for v in &family.visits {
            for (&y, spans) in &v.geo.lettering {
                labels.entry(y).or_default().extend(spans.iter().copied());
            }
        }
        let mut pieces = BTreeMap::new();
        for (e, p) in self.straight {
            for (_, spans) in labels.range(e.a..=e.b) {
                ensure!(
                    spans.iter().all(|&(lo, hi)| e.x + 10 < lo || e.x - 10 > hi),
                    "field name crosses a lane"
                );
            }
            for (_, positions) in signs.range(e.a..=e.b) {
                ensure!(
                    positions.iter().all(|&(x, r)| (x - e.x).abs() > r + 6),
                    "sign across a lane"
                );
            }
            let state = p.access.context("empty stroke")?;
            let hidden = self.names[e.slot].cuts(p.ways);
            let mut add = |a: Px, b: Px, ways: Ways, mut role| -> Result<()> {
                let (state, uniform) = self.names[e.slot].read(ways, a, state);
                if let Role::Link(ref mut full) = role {
                    *full &= uniform;
                }
                ensure!(
                    a < b
                        && pieces
                            .insert(Edge { a, b, ..e }, (ways, state, role, p))
                            .is_none(),
                    "overlaid lines"
                );
                Ok(())
            };
            let mut a = e.a;
            for (first, last, g) in parts.remove(&e).unwrap_or_default() {
                let start = e.a.max(first);
                let end = e.b.min(last);
                ensure!(start >= a, "overlapping gap");
                ensure!(
                    rows.declarations[e.slot].is_none_or(|d| d.last <= start),
                    "answer before declaration"
                );
                rows.links(e, p.ways, state, &hidden, a, start, &mut add)?;
                add(start, end, g.ways, Role::Answer(g))?;
                a = end;
            }
            rows.links(e, p.ways, state, &hidden, a, e.b, &mut add)?;
        }
        ensure!(parts.is_empty(), "uncovered edits");
        let mut readings = Readings::new(f, family);
        for (slot, ways, mut m) in strokes {
            let first = m.el.first_child().context("missing line")?;
            let [(u, a), (_, b)] = endpoints(first)?;
            let x = u;
            let (support, state, role, prior) =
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
                    let arm = family.arms.get(&ways).map(|(_, label)| label);
                    m.answer(grid, g.first, g.last, g.inline, &g.word, arm)?;
                    true
                }
                Role::Scope(decl, word) => {
                    ensure!(m.kind == "scope", "missing declaration");
                    m.dates(decl.first, decl.last)?;
                    m.caption()?.verify(grid, [word])?;
                    false
                }
                Role::Link(full) => {
                    let mut facts = readings.between(grid, slot, ways, a, b, prior)?;
                    if state == Access::Hidden {
                        facts.push(stretches::spelling(
                            f,
                            family.visits[0].c.places.place(slot).slot,
                        )?);
                    }
                    if family.arms.contains_key(&ways) {
                        ensure!(m.kind == "rail", "missing leg hover");
                        m.arm(grid, family, ways, &facts)?;
                    } else {
                        ensure!(
                            m.kind == "connector" && !facts.is_empty(),
                            "missing shared hover"
                        );
                        m.dates(grid.row(a), grid.row(b))?;
                        m.caption()?.verify(grid, &facts)?;
                    }
                    full
                }
            };
            segment(
                m.el,
                m.tag,
                Some([(x, a), (x, b)]),
                (x, a),
                (x, b),
                state,
                full,
            )?;
        }
        ensure!(pieces.is_empty(), "missing strokes");
        Ok(())
    }
}

#[test]
fn agreement_after_the_join_can_hide_a_swap() {
    for lost in [Access::Read, Access::None] {
        let mut left = Paint::default();
        left.add(1, lost).unwrap();
        left.add(2, Access::ReadWrite).unwrap();
        let mut right = Paint::default();
        right.add(1, Access::ReadWrite).unwrap();
        right.add(2, lost).unwrap();
        assert!(left.access == right.access);
        assert!(left != right);
    }
}
