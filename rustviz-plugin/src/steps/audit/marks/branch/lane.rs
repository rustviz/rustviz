//! Follow one complete assignment of choices at a time through the
//! measured dots and rings. Between consecutive stops this path owes
//! exactly one straight stroke. A shared stroke takes the intersection
//! of *all* these obligations, including continuations of earlier joins.
use super::*;

pub(super) enum Stop {
    Dot(Px, Px, Option<Access>),
    Open(Px, Px, Px, Ways, Option<Px>),
    Close(Px, Px, Px, Ways, Px),
}

impl Stop {
    fn y(&self) -> Px {
        match *self {
            Stop::Dot(y, ..) | Stop::Open(y, ..) | Stop::Close(y, ..) => y,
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
    slopes: BTreeMap<(Slot, Ways, bool), Paint>,
}

impl Lines {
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
            stops.sort_by_key(Stop::y);
            for stop in stops {
                let at = stop.y();
                let end = if let Stop::Close(.., dy) = *stop {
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
                    Stop::Dot(_, axis, after) => {
                        ensure!(!plain && x == axis, "dot off its leg");
                        active = after.map(|state| (at, state));
                    }
                    Stop::Open(_, ring, chosen, ways, dy) => {
                        ensure!(ring == x && ways & bit != 0, "split off column");
                        if let Some(dy) = dy {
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
                        } else {
                            // Reserve the chosen position. Until a
                            // receipt, no stroke can enter this lane.
                            ensure!(!plain && active.is_none(), "premature receiver");
                        }
                        route.push((ring, ways));
                        x = chosen;
                    }
                    Stop::Close(_, ring, chosen, ways, _) => {
                        ensure!(
                            chosen == x && route.pop() == Some((ring, ways)),
                            "changed legs before join"
                        );
                        let prior = active.context("end of missing leg")?.1;
                        self.slopes
                            .entry((s, ways, false))
                            .or_default()
                            .add(bit, prior)?;
                        x = ring;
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
        let lower = if let Some(a) = ring.a {
            let [upper, lower] = children(m.el)?;
            pieces.push((upper, true, (ring.x, a), (x, a + ring.shoulder)));
            lower
        } else {
            let [lower] = children(m.el)?;
            lower
        };
        pieces.push((lower, false, (x, ring.b - ring.shoulder), (ring.x, ring.b)));
        for (node, top, u, v) in pieces {
            let p = self.slopes.remove(&(s, ways, top)).context("extra slope")?;
            ensure!(p.ways == ways, "missing selected path");
            segment(
                node,
                Tag::open(node, "g")?,
                true,
                u,
                v,
                p.access.context("empty slope")?,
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
            paint.ways & g.ways == g.ways && paint.access == Some(g.state),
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
        signs: &BTreeMap<Px, Vec<Px>>,
    ) -> Result<()> {
        ensure!(self.slopes.is_empty(), "missing slope");
        let mut parts: BTreeMap<Edge, Vec<_>> = BTreeMap::new();
        for (&(s, _), g) in &family.gaps {
            let e = self.gap(grid, s, g)?;
            parts.entry(e).or_default().push(g);
        }
        let mut pieces = BTreeMap::new();
        for (e, p) in self.straight {
            for (_, positions) in signs.range(e.a..=e.b) {
                ensure!(
                    positions.iter().all(|x| (x - e.x).abs() > 16),
                    "function sign across a lane"
                );
            }
            let state = p.access.context("empty stroke")?;
            let mut add = |a: Px, b: Px, ways: Ways, gap: Option<&'a Gap>| -> Result<()> {
                ensure!(
                    a < b
                        && pieces
                            .insert(Edge { a, b, ..e }, (ways, state, gap))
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
                if a < start {
                    add(a, start, p.ways, None)?;
                }
                add(start, end, g.ways, Some(g))?;
                a = end;
            }
            if a < e.b {
                add(a, e.b, p.ways, None)?;
            }
        }
        ensure!(parts.is_empty(), "uncovered edits");
        for (slot, ways, mut m) in strokes {
            let first = m.el.first_child().context("missing line")?;
            let [(u, a), (_, b)] = endpoints(first)?;
            let x = u + if m.kind == "connector"
                && matches!(
                    m.el.attribute("data-rv-state"),
                    Some("partial_privilege" | "full_privilege_uninit")
                ) {
                2
            } else {
                0
            };
            let (support, state, gap) =
                pieces.remove(&Edge { slot, x, a, b }).with_context(|| {
                    format!("unexpected line on column {slot} at {x} from {a} to {b}")
                })?;
            ensure!(ways == support, "line on other paths");
            if let Some(g) = gap {
                ensure!(m.kind == "line", "missing edit hover");
                m.dates(grid, g.first - 1, g.last)?;
                m.caption()?.verify(grid, [&g.word(grid, f, slot)])?;
            } else if family.arms.contains_key(&ways) {
                ensure!(m.kind == "rail", "missing leg hover");
                m.arm(grid, family, ways)?;
            } else {
                ensure!(m.kind == "connector", "hover outside break");
                m.tag.expect("pointer-events", "none")?;
            }
            segment(m.el, m.tag, m.kind != "connector", (x, a), (x, b), state)?;
        }
        ensure!(pieces.is_empty(), "missing strokes");
        Ok(())
    }
}
