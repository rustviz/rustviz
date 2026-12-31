//! Verify incidence and separation at the measured coordinates.
//! No placement search. A routed mark must actually touch the right
//! endpoints, and there must be room for its whole path.
use super::captions::Fact;
use super::*;

type Point = (Px, Px);

pub(super) struct Bounds {
    pub left: Px,
    pub right: Px,
}

impl Bounds {
    pub fn include(&mut self, left: Px, right: Px) {
        self.left = self.left.min(left);
        self.right = self.right.max(right);
    }
}

pub(super) struct Geometry {
    pub bounds: Bounds,
    pub columns: Vec<Px>,
    // At a cut, inner closures precede outer ones and all precede
    // the next instruction. Several can have no intervening drop.
    order: BTreeMap<(Id, usize, usize), Px>,
    count: usize,
    releases: Vec<Id>,
    // Last argument -> first direct borrow height on each column.
    joined: BTreeMap<Id, BTreeMap<Slot, Px>>,
    closed: BTreeMap<Slot, Px>,
    closing: BTreeMap<Slot, usize>,
    barriers: BTreeSet<Id>,
    events: BTreeMap<(Slot, Id), Px>,
    dots: BTreeMap<Px, BTreeSet<Px>>,
    // Open horizontal spans. Only a common endpoint can be shared.
    spans: BTreeMap<Px, Vec<(Px, Px)>>,
    signs: BTreeMap<Px, BTreeSet<Px>>,
    pending: BTreeMap<Point, (Id, Id)>,
    // Calls with a result sign, keyed independently of the incoming
    // arrows. A free sign can be adjacent to a later result sign.
    results: BTreeMap<(Id, usize), Point>,
    free: Vec<(Id, Option<Id>, usize, Point)>,
}

impl Geometry {
    pub fn new(width: Px, h: &History) -> Self {
        Self {
            bounds: Bounds {
                left: width,
                right: 0,
            },
            columns: vec![],
            order: BTreeMap::new(),
            count: h.events.len(),
            releases: h.shared.ends.iter().map(|e| e.after).collect(),
            joined: BTreeMap::new(),
            closed: BTreeMap::new(),
            barriers: h.departures().map(|c| c.cut).collect(),
            closing: h
                .closes
                .iter()
                .flat_map(|c| c.slots.iter().map(|&s| (s, c.block.end)))
                .collect(),
            events: BTreeMap::new(),
            dots: BTreeMap::new(),
            spans: BTreeMap::new(),
            signs: BTreeMap::new(),
            pending: BTreeMap::new(),
            results: BTreeMap::new(),
            free: vec![],
        }
    }

    pub fn release(&self, end: Id) -> Result<Id> {
        ensure!(end < self.releases.len(), "missing release");
        Ok(self.count + end)
    }

    pub fn invalid(&self, loss: history::Loss) -> Result<Px> {
        use history::Loss::*;
        match loss {
            Move(k) | Replace(k) => self.order.get(&(k, usize::MAX, 0)),
            Close(s) => self.closed.get(&s),
        }
        .copied()
        .context("missing cause of invalidation")
    }

    pub fn date(&mut self, index: Id, y: Px) -> Result<()> {
        let key = if let Some(end) = index.checked_sub(self.count) {
            (
                *self.releases.get(end).context("unaccounted release")?,
                usize::MAX,
                end + 1,
            )
        } else {
            (index, usize::MAX, 0)
        };
        ensure!(
            self.order.insert(key, y).is_none_or(|old| old == y),
            "inconsistent tracks"
        );
        Ok(())
    }

    pub fn dot(&mut self, s: Slot, y: Px, changes: &[Change]) -> Result<()> {
        ensure!(
            self.dots.entry(y).or_default().insert(self.columns[s]),
            "overlaid dots"
        );
        for effect in changes {
            if let Fact::Release(end) = effect.words[0].fact {
                self.date(self.release(end)?, y)?;
            } else if matches!(effect.words[0].fact, Fact::End(_)) {
                self.closed.insert(s, y);
                let key = (
                    effect.order,
                    *self.closing.get(&s).context("missing scope")?,
                    0,
                );
                ensure!(
                    self.order.insert(key, y).is_none_or(|at| at == y),
                    "split closure"
                );
            } else {
                if let Some(k) = effect.destruction {
                    // The first conflict and installation are at one
                    // height, even if the loan ended much earlier.
                    self.date(k, y)?;
                }
                self.date(effect.order, y)?;
            }
            for sentence in &effect.words {
                let id = match sentence.fact {
                    Fact::Event(i) => i,
                    Fact::Direct(i, end) => {
                        let last = self.releases[end] - 1;
                        self.joined.entry(last).or_default().entry(s).or_insert(y);
                        i
                    }
                    Fact::Release(k) => self.release(k)?,
                    _ => continue,
                };
                ensure!(
                    self.events.insert((s, id), y).is_none(),
                    "repeated event at dot"
                );
            }
        }
        Ok(())
    }

    // Never grant a write between the first direct borrow and
    // the last input, even if that input is on another column.
    pub fn joined_loans(
        &self,
        slot: Slot,
        states: &mut BTreeMap<Px, Option<Access>>,
    ) -> Result<()> {
        for (&last, starts) in &self.joined {
            let Some(&a) = starts.get(&slot) else {
                continue;
            };
            let &b = self
                .order
                .get(&(last, usize::MAX, 0))
                .context("missing last argument")?;
            ensure!(a <= b, "argument before its borrow");
            if matches!(
                states.range(a..b).next_back(),
                Some((_, Some(Access::ReadWrite)))
            ) {
                states.entry(b).or_insert(Some(Access::ReadWrite));
            }
            for (_, state) in states.range_mut(a..b) {
                ensure!(
                    matches!(state, Some(Access::Read | Access::ReadWrite)),
                    "move during a call"
                );
                *state = Some(Access::Read);
            }
        }
        Ok(())
    }

    pub fn sign(&mut self, x: Px, y: Px) -> Result<Option<(Id, Id)>> {
        ensure!(self.signs.entry(y).or_default().insert(x), "overlaid signs");
        self.bounds.include(x - 10, x + 10);
        Ok(self.pending.remove(&(x, y)))
    }

    pub fn forward(&mut self, call: Id, dest: Option<Id>, row: usize, x: Px, y: Px) {
        self.results.insert((call, row), (x, y));
        self.free.push((call, dest, row, (x, y)));
    }

    fn anchor(&mut self, call: Id, event: Id, x: Px, y: Px) -> Result<()> {
        ensure!(
            self.pending.insert((x, y), (call, event)).is_none(),
            "two arrows need one sign"
        );
        Ok(())
    }

    fn axis(&self, s: Slot, id: Id) -> Result<Point> {
        let y = *self.events.get(&(s, id)).context("arrow without its dot")?;
        Ok((self.columns[s], y))
    }

    // The polyline, its hit area and its polygon must agree. Check
    // even the interior vertices of the self-loop against a simple
    // outline. Counting endpoints would admit a doubled-back stroke.
    pub fn route(&mut self, el: Element<'_>, id: Id, t: &Transfer) -> Result<Px> {
        use Subject::*;
        let [hit, shaft, head] = children(el)?;
        let path = shaft.attribute("points").context("no shaft")?;
        let mut attrs = vec![
            ("class", "shaft arrow-shaft"),
            ("points", path),
            ("stroke-width", if t.moves { "4" } else { "2" }),
        ];
        if matches!(
            t.word.claim,
            Claim::Borrow { .. }
                | Claim::CallBorrow { .. }
                | Claim::Release { .. }
                | Claim::Returned { .. }
        ) {
            attrs.push(("stroke-dasharray", "5 3"));
        }
        leaf(shaft, "polyline", &attrs)?;
        leaf(
            hit,
            "polyline",
            &[("class", "hit"), ("stroke-width", "11"), ("points", path)],
        )?;
        let points = path
            .split(' ')
            .map(|p| {
                let (x, y) = p.split_once(',').context("vertex")?;
                Ok((number(x)?, number(y)?))
            })
            .collect::<Result<Vec<Point>>>()?;
        let ((a, y), b) = match (t.from, t.to) {
            (Slot(s), Slot(d)) => {
                let from = self.axis(s, id)?;
                let to = self.axis(d, id)?;
                ensure!(from.1 == to.1, "unequal tracks");
                (from, to.0)
            }
            (Slot(s), Call(_) | Caller) => {
                let from = self.axis(s, id)?;
                (from, from.0 - 34)
            }
            (Call(_) | Caller, Slot(d)) => {
                let (x, y) = self.axis(d, id)?;
                ((x + 34, y), x)
            }
            (Literal | Call(_), Caller) => {
                let &(x, y) = points.first().context("empty return")?;
                let a = x + if t.from == Literal { 5 } else { 9 };
                ensure!(
                    self.columns.last().is_none_or(|&c| c + 52 < a - 34),
                    "return among unrelated columns"
                );
                ((a, y), a - 34)
            }
            _ => bail!("invalid endpoints"),
        };
        self.date(id, y)?;
        let (lo, hi, angle) = if a == b {
            let outline = [
                (-4, -3),
                (-15, -10),
                (-29, -10),
                (-34, -5),
                (-34, 5),
                (-29, 10),
                (-16, 10),
                (-6, 4),
            ];
            ensure!(
                points.iter().map(|&(x, v)| (x - a, v - y)).eq(outline),
                "self-transfer"
            );
            (a - 34, a, "-30.964")
        } else if t.to == Caller {
            let cut = if matches!(t.from, Call(_)) { 9 } else { 5 };
            ensure!(points == [(a - cut, y), (b, y), (b, y - 14)], "return");
            (b, a, "-90.000")
        } else if t.from == Caller {
            ensure!(points == [(a, y - 9), (a, y), (b + 6, y)], "parameter");
            (b, a, "180.000")
        } else {
            let dir = (b - a).signum();
            let cut = |p| if matches!(p, Call(_)) { 10 } else { 6 };
            ensure!(
                points == [(a + dir * cut(t.from), y), (b - dir * cut(t.to), y)],
                "wrong endpoints"
            );
            (
                a.min(b),
                a.max(b),
                if dir < 0 { "180.000" } else { "0.000" },
            )
        };
        let (end_x, end_y) = points.last().context("arrow end")?;
        leaf(
            head,
            "polygon",
            &[
                ("class", "arrow-head"),
                ("points", "0,0 -9,-5 -9,5"),
                (
                    "transform",
                    &format!("translate({end_x} {end_y}) rotate({angle})"),
                ),
            ],
        )?;
        self.bounds.include(lo - 6, hi + 6);
        self.spans.entry(y).or_default().push((lo, hi));
        if let Call(call) = t.from {
            self.anchor(call, id, a, y)?;
            if !matches!(t.word.fact, Fact::Release(_)) {
                self.results.insert((call, t.row), (a, y));
            }
        }
        if let Call(call) = t.to {
            self.anchor(call, id, b, y)?;
        }
        Ok(y)
    }

    pub fn finish(mut self, width: Px) -> Result<Bounds> {
        use std::ops::Bound::Excluded;
        ensure!(
            self.bounds.left >= 12 && self.bounds.right <= width - 12,
            "clipped diagram"
        );
        ensure!(self.pending.is_empty(), "missing function sign");
        ensure!(self.order.values().is_sorted(), "effects out of order");
        let mut previous: Option<(Px, bool)> = None;
        for (&(event, close, release), &y) in &self.order {
            if let Some((z, ended)) = previous {
                ensure!(
                    z < y || (release == 0 && !ended),
                    "effect sharing a return track"
                );
            }
            let joined = close == usize::MAX && self.joined.contains_key(&event);
            previous = Some((y, release != 0 || joined));
        }
        for (&y, xs) in &self.signs {
            let mut previous = None;
            for &x in xs {
                ensure!(previous.is_none_or(|p| x - p >= 20), "overlapping signs");
                let i = self.columns.partition_point(|&c| c < x - 16);
                ensure!(
                    self.columns.get(i).is_none_or(|&c| c > x + 16),
                    "sign obscures a column on track {y}"
                );
                previous = Some(x);
            }
        }
        for (call, consumer, row, (x, y)) in self.free {
            if let Some(&(u, v)) = consumer
                .filter(|&dest| dest == call + 1 && !self.barriers.contains(&dest))
                .and_then(|dest| self.results.get(&(dest, row)))
            {
                let previous = self.signs[&y]
                    .range(..x)
                    .next_back()
                    .context("isolated result")?;
                ensure!(
                    y == v && x > u && matches!(x - previous, 24 | 30),
                    "detached result sign"
                );
            } else {
                ensure!(
                    self.columns.last().is_none_or(|c| x > *c + 52),
                    "unpaired sign among columns"
                );
            }
        }
        for (y, spans) in &mut self.spans {
            spans.sort_unstable();
            let mut end = 0;
            for &(a, b) in spans.iter() {
                ensure!(end <= a && a < b, "overlaid shafts");
                end = b;
                let clear =
                    |xs: &BTreeSet<Px>| xs.range((Excluded(a), Excluded(b))).next().is_none();
                ensure!(
                    self.dots.get(y).is_none_or(clear) && self.signs.get(y).is_none_or(clear),
                    "obstructed shaft"
                );
            }
        }
        Ok(self.bounds)
    }
}
