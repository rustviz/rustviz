//! Read branching ink. No tree or dimensions from the layout pass.
//! The rings determine coordinates, never which contingencies to expect.
mod destruction;
mod family;
mod lane;
mod products;
mod strokes;
use strokes::Readings;

use super::*;
use captions::Sentence;
pub(super) use family::Gap;
pub(in crate::steps::audit) use family::{forks, Fork};
use family::{Family, Visit};
use lane::{Lines, Stop};

type Ways = u64;

struct Ring {
    x: Px,
    a: Option<Px>,
    b: Option<Px>,
    shoulder: Px,
    axes: Vec<Px>,
}

fn endpoints(node: Element<'_>) -> Result<[(Px, Px); 2]> {
    let (u, v) = node
        .attribute("points")
        .context("no vertices")?
        .split_once(' ')
        .context("short stroke")?;
    let point = |text: &str| -> Result<(Px, Px)> {
        let (x, y) = text.split_once(',').context("point")?;
        Ok((number(x)?, number(y)?))
    };
    Ok([point(u)?, point(v)?])
}

impl Mark<'_> {
    fn ways(&mut self) -> Result<Ways> {
        let text = self.tag.read("data-rv-ways")?;
        let ways = u64::from_str_radix(text, 16)?;
        ensure!(
            ways > 0 && text == format!("{ways:x}"),
            "noncanonical path set"
        );
        Ok(ways)
    }

    fn lane(&mut self, grid: &Grid, owner: u32, c: &Contract) -> Result<Slot> {
        let s = if self.el.has_attribute("data-rv-control") {
            self.tag.expect("data-rv-control", "true")?;
            self.tag.expect("style", "--ink:var(--rv-arrow)")?;
            c.columns.len()
        } else {
            let s = self.index('v', owner)?;
            ensure!(
                s < c.columns.len() && !c.omitted.contains(&s),
                "unknown column"
            );
            self.subject(grid, owner, c, Subject::Slot(s))?;
            s
        };
        Ok(s)
    }

    fn arm(
        &mut self,
        grid: &Grid,
        family: &Family<'_>,
        ways: Ways,
        more: &[Sentence],
    ) -> Result<()> {
        let (key, word) = family.arms.get(&ways).context("missing arm")?;
        self.tag.expect("data-rv-choice", key.to_string())?;
        self.dates(word.sites[0].first, word.sites[0].last)?;
        self.caption()?
            .verify(grid, std::iter::once(word).chain(more))
    }

    fn ring(
        mut self,
        grid: &mut Grid,
        family: &Family<'_>,
        s: Slot,
        ways: Ways,
    ) -> Result<(usize, Ring)> {
        let k = usize::try_from(self.tag.coord("data-rv-choice")?)?;
        let fork = family.forks.get(&k).context("unexpected test")?;
        ensure!(ways == fork.ways, "wrong visits at fork");
        self.tag.expect("pointer-events", "none")?;
        self.tag.expect("stroke", "var(--ink)")?;
        self.tag.expect("fill", "var(--rv-bg)")?;
        self.tag.expect("stroke-width", "2")?;
        self.tag.finish()?;
        let (upper, lower) = if fork.starts(family, s) {
            let [join] = children(self.el)?;
            (None, Some(join))
        } else if fork.spent == Some(s) {
            let [open] = children(self.el)?;
            (Some(open), None)
        } else {
            let [open, join] = children(self.el)?;
            (Some(open), Some(join))
        };
        let center = lower.or(upper).context("empty junction")?;
        let x = number(center.attribute("cx").context("no ring center")?)?;
        let ring = |element: Element<'_>| -> Result<Px> {
            let y = number(element.attribute("cy").context("no height")?)?;
            leaf(
                element,
                "circle",
                &[("cx", &x.to_string()), ("cy", &y.to_string()), ("r", "5")],
            )?;
            Ok(y)
        };
        let a = upper.map(ring).transpose()?;
        let b = lower.map(ring).transpose()?;
        if let Some(y) = a {
            grid.use_track(fork.syntax.test.last, y, 6, 6)?;
        }
        if let Some(y) = b {
            grid.use_track(fork.syntax.join, y, 6, 6)?;
        }
        Ok((
            k,
            Ring {
                x,
                a,
                b,
                shoulder: 0,
                axes: vec![],
            },
        ))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Entry,
    End(usize),
    Step(Fact),
    Transfer,
    Split(usize),
    Join(usize),
    Shoulder,
}

#[derive(Default)]
struct Ink<'a> {
    marks: BTreeMap<Px, (Use, Ways)>,
    crossings: BTreeMap<Px, Ways>,
    drops: BTreeSet<Px>,
    rings: BTreeMap<(Slot, usize), Ring>,
    legs: BTreeMap<(Slot, Ways), (Px, Mark<'a>)>,
    stems: Vec<(Slot, Ways, Mark<'a>)>,
    arrows: Vec<(Ways, Mark<'a>)>,
    glyphs: Vec<(Ways, Mark<'a>)>,
    signs: BTreeMap<Px, Vec<(Px, Px)>>,
    pending: BTreeMap<Px, BTreeSet<Px>>,
    joint: Option<(Px, Px)>,
}

impl<'a> Ink<'a> {
    fn reserve(&mut self, y: Px, role: Use, ways: Ways) -> Result<()> {
        ensure!(
            self.marks
                .insert(y, (role, ways))
                .is_none_or(|p| p == (role, ways)),
            "different actions sharing a track"
        );
        Ok(())
    }

    // No two actions can reuse a physical track on different
    // visits. A returning arrow is charged to the whole owner
    // payment after checking its own exact set of senders.
    fn transfer(&mut self, y: Px, ways: Ways) -> Result<()> {
        let (role, prior) = *self.marks.entry(y).or_insert((Use::Transfer, ways));
        ensure!(
            prior == ways && matches!(role, Use::Entry | Use::Step(_) | Use::Transfer),
            "transfer sharing a track with another way or boundary"
        );
        Ok(())
    }

    fn change(
        &mut self,
        mut m: Mark<'_>,
        grid: &mut Grid,
        family: &mut Family<'_>,
        f: &Function,
        s: Slot,
        ways: Ways,
    ) -> Result<()> {
        let transfer = m
            .caption()?
            .items
            .iter()
            .map(|w| w.fact)
            .find(|f| !matches!(f, Fact::Prior(_)))
            .context("unaccompanied replacement")?;
        let fact = m
            .caption()?
            .items
            .iter()
            .rev()
            .find(|i| {
                !matches!(
                    i.fact,
                    Fact::StorageAt(..)
                        | Fact::StorageOn(..)
                        | Fact::StorageAcross(..)
                        | Fact::StorageFor(..)
                        | Fact::RemainingAt(_)
                )
            })
            .context("missing dot occurrence")?
            .fact;
        let (group, crossing, track) = if fact.branch_end() {
            let payment = family.payments.get(fact, 1 << ways.trailing_zeros())?;
            (payment.at(s), payment.crossing, payment.visits)
        } else if fact == Fact::End(s) && family.forks.values().any(|fork| fork.spent == Some(s)) {
            (ways, ways, ways)
        } else {
            (0, ways, ways)
        };
        let due = family.dots.remove(&(s, fact, group)).context("extra dot")?;
        ensure!(ways == due.ways, "wrong paths on dot");
        destruction::check(&due, &family.visits, f, s, fact, m.caption()?)
            .context("drop statement and visits")?;
        let (row, words) = due.words(family, f, s, fact)?;
        m.caption()?.verify(grid, &words)?;
        m.dates(row, row)?;
        let destruction = if due.destroyed == 0 {
            None
        } else {
            let mut mixed = 0u64;
            for &(v, i) in &due.changes {
                let row = &family.visits[v];
                let Some(k) = row.c.columns[s].changes[i].destruction else {
                    continue;
                };
                if let history::Action::Drop { value, .. } = row.history.events[k].action {
                    if row
                        .history
                        .parts
                        .ladders
                        .get(&value)
                        .is_some_and(|l| l.0.values().any(|payment| !payment.retained()))
                    {
                        mixed |= 1 << v;
                    }
                }
            }
            if mixed != 0 {
                m.tag.expect("data-rv-drop-mixed", format!("{mixed:x}"))?;
            }
            let certain = due.destroyed == ways && mixed == 0;
            m.tag
                .expect("data-rv-drop", if certain { "true" } else { "may" })?;
            m.tag
                .expect("data-rv-drop-ways", format!("{:x}", due.destroyed))?;
            Some(certain)
        };
        m.tag.finish()?;
        let x = number(
            m.el.first_child()
                .and_then(|d| d.attribute("cx"))
                .context("no dot")?,
        )?;
        let mut waits = due
            .changes
            .iter()
            .map(|&(v, i)| family.visits[v].c.columns[s].changes[i].after == Some(Access::Waiting));
        let waiting = waits.next().context("dot without a way")?;
        ensure!(waits.all(|w| w == waiting), "dot with different roles");
        let mut stars = due.changes.iter().map(|&(v, i)| {
            let visit = &family.visits[v];
            visit.c.columns[s].changes[i].through(&visit.history, &visit.c.places, s)
        });
        let star = stars.next().context("dot with no visit")?;
        ensure!(
            stars.all(|mark| mark == star),
            "different accesses on one dot"
        );
        let mut labels = due.changes.iter().map(|&(v, i)| {
            let v = &family.visits[v];
            v.geo
                .dot_label(s, std::slice::from_ref(&v.c.columns[s].changes[i]))
        });
        let label = labels.next().context("no label visit")??;
        for l in labels {
            ensure!(l? == label, "different field labels on one dot");
        }
        let y = dot(
            m.el,
            x,
            destruction,
            waiting,
            star,
            &mut family.visits[due.changes[0].0].geo,
            label,
        )?;
        grid.use_track(row, y, if star { 15 } else { 6 }, 6)?;
        if star {
            grid.stars.insert(y);
        }
        self.pending.entry(x).or_default().insert(y);
        let role = match (&words[0].claim, fact) {
            (Claim::Parameter(..), _) => Use::Entry,
            (_, Fact::End(_)) => Use::End(f.bindings[s].scope.end),
            (Claim::Test(_), _) => {
                let token = words[0].sites[0];
                family
                    .forks
                    .iter()
                    .find(|(_, b)| {
                        let test = b.syntax.test;
                        test.start <= token.start && token.end <= test.end && test.last == row
                    })
                    .map_or(Use::Step(fact), |(&k, _)| Use::Split(k))
            }
            _ => Use::Step(transfer),
        };
        self.reserve(y, role, track)?;
        ensure!(
            *self.crossings.entry(y).or_insert(crossing) == crossing,
            "different domains at one track"
        );
        if destruction.is_some() {
            ensure!(self.drops.insert(y), "destructions sharing a track");
        }
        for (path, index) in due.changes {
            let v = &mut family.visits[path];
            let change = &v.c.columns[s].changes[index];
            v.geo.dot(s, x, y, std::slice::from_ref(change))?;
            v.stops[s].push(Stop::Dot(y, x, change.after));
        }
        Ok(())
    }

    fn decode(
        &mut self,
        m: &Member<'_>,
        mut mark: Mark<'a>,
        grid: &mut Grid,
        family: &mut Family<'_>,
    ) -> Result<()> {
        let ways = mark.ways()?;
        if mark.kind == "stem" {
            let pair = family
                .paired
                .as_ref()
                .context("stem without two suppliers")?;
            ensure!(ways == 3, "common stem on only one arm");
            mark.subject(grid, m.owner, &family.visits[0].c, Subject::Call(pair.call))?;
            mark.dates(pair.row, pair.row)?;
            mark.caption()?.verify(grid, [&pair.stem])?;
            mark.tag.finish()?;
            let [hit, shaft, ring] = children(mark.el)?;
            let mut c = Tag::open(ring, "circle")?;
            let (x, y) = (c.coord("cx")?, c.coord("cy")?);
            c.expect("r", "5")?;
            c.expect("fill", "var(--rv-bg)")?;
            c.expect("stroke", "var(--rv-arrow)")?;
            c.expect("stroke-width", "2")?;
            c.finish()?;
            ensure!(
                !ring.has_children() && self.joint.replace((x, y)).is_none(),
                "extra ink at stem"
            );
            let path = format!("{},{y} {x},{y}", x + 30);
            leaf(
                hit,
                "polyline",
                &[("class", "hit"), ("points", &path), ("stroke-width", "11")],
            )?;
            leaf(
                shaft,
                "polyline",
                &[
                    ("class", "shaft arrow-shaft"),
                    ("points", &path),
                    ("stroke-width", "2"),
                    ("stroke-dasharray", "5 3"),
                ],
            )?;
            grid.paired_returns.insert(pair.row);
            grid.use_track(pair.row, y, 6, 6)?;
            self.reserve(y, Use::Transfer, ways)?;
            return Ok(());
        }
        if matches!(mark.kind, "arrow" | "fn" | "build") {
            let fact = mark.caption()?.items[0].fact;
            let end = fact.branch_end();
            let actual = if end {
                family
                    .payments
                    .get(fact, 1 << ways.trailing_zeros())?
                    .arrows
            } else {
                *family.glyphs.get(&fact).context("glyph without evidence")?
            };
            let separate = actual != ways;
            ensure!(
                !separate || (mark.kind == "fn" && ways & actual == ways),
                "glyph on wrong paths"
            );
            if mark.kind == "arrow" {
                self.arrows.push((ways, mark));
            } else {
                // The per-visit reader below also checks the rectangle
                // exactly against the sign, including its numeral.
                let hit = mark
                    .el
                    .first_element_child()
                    .context("missing sign target")?;
                let coord = |name| number(hit.attribute(name).context("sign target coordinate")?);
                let r = coord("width")? / 2;
                let x = coord("x")? + r;
                let y = coord("y")? + coord("height")? / 2;
                let support = match self.marks.get(&y) {
                    Some((Use::Step(f), _)) if f.branch_end() => {
                        let p = family.payments.get(*f, 1 << ways.trailing_zeros())?;
                        ensure!(p.arrows == ways, "sign outside the actual return");
                        p.visits
                    }
                    _ => {
                        ensure!(!separate, "partial function sign away from its loan end");
                        ways
                    }
                };
                self.transfer(y, support)?;
                self.signs.entry(y).or_default().push((x, r));
                self.glyphs.push((ways, mark));
            }
            return Ok(());
        }
        let s = mark.lane(grid, m.owner, &family.visits[0].c)?;
        match mark.kind {
            "dot" => self.change(mark, grid, family, m.f, s, ways)?,
            "fork" => {
                let (test, ring) = mark.ring(grid, family, s, ways)?;
                if let Some(y) = ring.a {
                    self.reserve(y, Use::Split(test), ways)?;
                }
                if let Some(y) = ring.b {
                    self.reserve(y, Use::Join(test), ways)?;
                }
                ensure!(
                    self.rings.insert((s, test), ring).is_none(),
                    "fork repeated"
                );
            }
            "leg" => {
                let (key, _) = family.arms.get(&ways).context("unknown leg")?;
                ensure!(!self.rings.contains_key(&(s, *key)), "leg covers its rings");
                let first = mark
                    .el
                    .first_child()
                    .and_then(|n| n.first_child())
                    .context("missing slope")?;
                let [(from, _), (to, _)] = endpoints(first)?;
                let x = if family.forks[key].starts(family, s) {
                    from
                } else {
                    to
                };
                ensure!(
                    self.legs.insert((s, ways), (x, mark)).is_none(),
                    "repeated leg"
                );
            }
            _ => self.stems.push((s, ways, mark)),
        }
        Ok(())
    }

    fn dates(&self, fork: &family::Fork) -> Result<(Option<Px>, Px)> {
        let k = fork.syntax.test.start;
        let rings = || fork.columns.iter().filter_map(|&s| self.rings.get(&(s, k)));
        let top = rings().find_map(|r| r.a);
        let bottom = rings().find_map(|r| r.b).context("missing join")?;
        Ok((top, bottom))
    }

    // No projection sees two sibling arms. A neutral column can
    // carry independent forks in both of them on the same row.
    // Require row then arm order even without an upper ring. A
    // release on the implicit skip is due on the test row, above
    // later rows of the first arm. Below the join one return can
    // have separate tips with the supports of these arms again.
    fn arm_order(&self, grid: &Grid, family: &Family<'_>) -> Result<()> {
        for fork in family.forks.values() {
            let (_, bottom) = self.dates(fork)?;
            let arms = self.marks.range(..bottom).filter_map(|(&y, &(_, ways))| {
                fork.choices
                    .iter()
                    .position(|&arm| ways & arm == ways)
                    .map(|arm| (grid.row(y), arm))
            });
            ensure!(arms.is_sorted(), "arms out of source order");
        }
        Ok(())
    }

    // The unlabelled legs are readable in source order only if the
    // whole strips of siblings are disjoint, including nested forks.
    fn lanes(
        &mut self,
        grid: &mut Grid,
        family: &Family<'_>,
        centers: &mut Vec<Px>,
        bounds: &mut Bounds,
    ) -> Result<Vec<(Px, Px)>> {
        let neutral = centers.len();
        if let Some((_, j)) = self.rings.iter().find(|((s, _), _)| *s == neutral) {
            centers.push(j.x);
        }
        let mut ranges: Vec<_> = centers.iter().map(|&x| (x, x)).collect();
        for (&k, fork) in &family.forks {
            let (a, b) = self.dates(fork)?;
            ensure!(
                a.is_some() == fork.columns.iter().any(|&s| !fork.starts(family, s)),
                "missing or extra upper ring"
            );
            let mut extra = 0;
            for &s in &fork.columns {
                let ring = self.rings.get(&(s, k)).context("missing rings")?;
                ensure!(
                    ring.b == (fork.spent != Some(s)).then_some(b)
                        && ring.a == a.filter(|_| !fork.starts(family, s)),
                    "unaligned rings"
                );
                let mut previous = None;
                let mut left = None;
                let mut prior_axis = None;
                let mut nearest = Px::MAX;
                for &ways in &fork.choices {
                    let &(x, _) = self.legs.get(&(s, ways)).context("missing leg")?;
                    if let Some(last) = prior_axis.replace(x) {
                        nearest = nearest.min(x - last);
                    }
                    let (mut lo, mut hi) = (x, x);
                    for (&(_, inner), &(z, _)) in self.legs.range((s, 0)..=(s, Ways::MAX)) {
                        if inner & ways == inner {
                            lo = lo.min(z);
                            hi = hi.max(z);
                        }
                    }
                    ensure!(
                        previous.is_none_or(|p| lo >= p + 66),
                        "overlapping or reversed arms"
                    );
                    previous = Some(hi);
                    left.get_or_insert(lo);
                    ranges[s].0 = ranges[s].0.min(lo);
                    ranges[s].1 = ranges[s].1.max(hi);
                }
                let first = left.context("empty fork")?;
                let last = previous.context("empty fork")?;
                ensure!(first + last == 2 * ring.x, "uncentered fork");
                if fork.choices.len() > 2 {
                    // Measure the child axes themselves. A nested
                    // child may reserve several lanes on one side.
                    let radius = last - ring.x;
                    ensure!(
                        nearest >= 66 && 2 * radius <= 7 * nearest,
                        "invalid fan spacing"
                    );
                    let tracks = if radius <= nearest {
                        0
                    } else if radius <= 3 * nearest {
                        1
                    } else {
                        2
                    };
                    extra = extra.max(tracks);
                }
            }
            let bottom = fork.syntax.join;
            let top = fork.syntax.test.last;
            ensure!(
                b - 36 * extra >= a.map_or(grid.first(top), |y| y + 36 * extra) + 36,
                "compressed slopes"
            );
            // The gap out of a split and the gap into a join
            // also contain the first and last 16 pixels of slope.
            for i in 0..=extra {
                if let Some(y) = a {
                    grid.slope_below.insert(y + 36 * i);
                }
                grid.slope_above.insert(b - 36 * i);
            }
            for i in 1..=extra {
                for (row, y) in a
                    .map(|y| (top, y + 36 * i))
                    .into_iter()
                    .chain([(bottom, b - 36 * i)])
                {
                    grid.use_track(row, y, 6, 6)?;
                    ensure!(
                        self.marks.insert(y, (Use::Shoulder, fork.ways)).is_none(),
                        "occupied slope"
                    );
                }
            }
            for &s in &fork.columns {
                let ring = self.rings.get_mut(&(s, k)).unwrap();
                ring.shoulder = 16 + 36 * extra;
                ring.axes = fork
                    .choices
                    .iter()
                    .map(|&ways| self.legs[&(s, ways)].0)
                    .collect();
            }
        }
        ensure!(
            self.rings.len()
                == family
                    .forks
                    .values()
                    .map(|b| b.columns.len())
                    .sum::<usize>(),
            "extra fork"
        );
        for s in family.visits[0].c.places.order(ranges.len()) {
            let (lo, hi) = ranges[s];
            if family.visits[0].c.omitted.contains(&s) {
                continue;
            }
            let room = if s == neutral {
                52
            } else {
                (8 * family.visits[0].c.columns[s].label.width() as Px + 4).max(52)
            };
            ensure!(lo - room >= bounds.right, "overlapping column envelopes");
            bounds.include(lo - room, hi + room);
        }
        Ok(ranges)
    }

    fn paired(&self, family: &mut Family<'_>, axes: &[Px]) -> Result<()> {
        let Some(pair) = &family.paired else {
            return Ok(());
        };
        let (x, y) = self
            .joint
            .context("two returns without their common stem")?;
        let last = pair.owners[0].max(pair.owners[1]);
        ensure!(
            x == axes[last] + 76
                && axes.get(last + 1).is_some_and(|&c| c > x + 56)
                && self
                    .signs
                    .get(&y)
                    .is_some_and(|signs| signs.as_slice() == [(x + 40, 10)]),
            "obstructed return or missing common call sign"
        );
        for i in 0..2 {
            let at = if i == 0 { y - 36 } else { y + 36 };
            ensure!(
                self.marks.get(&at) == Some(&(Use::Step(pair.keys[i]), 1 << i)),
                "wrong tip height or support"
            );
            family.visits[i].geo.joint = Some((x, y, at));
        }
        Ok(())
    }

    fn route(
        &self,
        bit: Ways,
        v: &mut Visit<'_>,
        forks: &BTreeMap<usize, family::Fork>,
    ) -> Result<()> {
        for t in &v.history.turns {
            let k = t.fork.test.start;
            let fork = &forks[&k];
            let ways = fork.choices[t.arm];
            let (a, b) = self.dates(fork)?;
            v.geo.boundaries(t, a, b)?;
            for &s in &fork.columns {
                let ring = &self.rings[&(s, k)];
                let (x, _) = self.legs[&(s, ways)];
                ensure!(bit & ways != 0, "wrong selected arm");
                v.stops[s].push(match ring.a {
                    Some(y) => Stop::Open(y, ring.x, x, ways, ring.shoulder),
                    None => Stop::Begin(ring.x, x, ways),
                });
                v.stops[s].push(Stop::Close(
                    b,
                    ring.x,
                    x,
                    ways,
                    ring.b.map(|_| ring.shoulder),
                ));
            }
        }
        Ok(())
    }
}

fn select<'a>(list: &[(Ways, Mark<'a>)], bit: Ways) -> Vec<Mark<'a>> {
    list.iter()
        .filter(|(w, _)| w & bit != 0)
        .map(|(_, m)| m.clone())
        .collect()
}

pub(super) fn read(
    file: &File,
    grid: &mut Grid,
    m: &mut Member<'_>,
    el: Element<'_>,
    width: Px,
) -> Result<Bounds> {
    let mut family = Family::derive(file, grid, m, width)?;
    let mut nodes = el.children();
    let mut area = Bounds {
        left: width,
        right: 0,
    };
    let mut serial = 0;
    let common = &family.visits[0].c;
    let mut centers = vec![0; common.columns.len()];
    let frames = frames(common, &mut nodes)?;
    for s in common.places.order(centers.len()) {
        if common.omitted.contains(&s) {
            continue;
        }
        let mark = Mark::read(
            nodes.next().context("missing header")?,
            m.owner,
            &mut serial,
        )?;
        centers[s] = mark.header(grid, m.owner, common, s, m.top)?;
    }
    let mut ink = Ink::default();
    let mut layer = 0;
    for el in nodes {
        let mark = Mark::read(el, m.owner, &mut serial)?;
        let z = match mark.kind {
            "connector" | "rail" | "line" | "scope" => 0,
            "leg" | "fork" => 1,
            "arrow" | "stem" => 2,
            "dot" => 3,
            "fn" | "build" => 4,
            _ => bail!("unexpected branch mark"),
        };
        ensure!(z >= layer, "changed paint order");
        layer = z;
        ink.decode(m, mark, grid, &mut family)?;
    }
    ensure!(family.dots.is_empty(), "missing branch dot");
    let ranges = ink.lanes(grid, &family, &mut centers, &mut area)?;
    for frame in frames {
        let mut ends = family
            .visits
            .iter()
            .filter_map(|v| v.geo.closed.get(&frame.first).copied());
        let close = ends.next().context("unclosed group")?;
        ensure!(ends.all(|y| y == close), "inconsistent group close");
        let edges = (ranges[frame.first].0, ranges[frame.last].1);
        bracket(
            frame,
            edges,
            close,
            &family.visits[0].c,
            grid.first(m.top) - 31,
            m.owner,
        )?;
    }
    ink.paired(&mut family, &centers)?;
    // Adjacent dots on one physical lane must leave
    // space for the scope answer. Grid::complete consults these
    // pairs only for consecutive tracks within a single row.
    for ys in ink.pending.values() {
        grid.pairs
            .extend(ys.iter().copied().zip(ys.iter().skip(1).copied()));
    }
    // Check the whole row of sign hit rectangles before
    // selecting visits. Vertical clearance uses all visits too.
    for xs in ink.signs.values_mut() {
        xs.sort_unstable();
        ensure!(
            xs.windows(2).all(|p| p[1].0 - p[0].0 >= p[0].1 + p[1].1),
            "overlapping signs"
        );
    }
    let payments = &family.payments;
    // Geometry does not come from the history. Record each candidate
    // span from its hit target, then test it against every visiting
    // sequence and demand the exact set of spans in Lines::verify.
    let mut edits = Edits::default();
    for (_, _, mark) in &ink.stems {
        if mark.kind == "line" {
            if let Fact::Inline(p, _) = mark.caption()?.items[0].fact {
                edits.record(mark, p)?;
            }
        }
    }
    for (i, v) in family.visits.iter_mut().enumerate() {
        let bit = 1 << i;
        ink.route(bit, v, &family.forks)?;
        // Floating glyphs must stand beyond even the final branch.
        // Check obstructions by real lanes below, including siblings.
        v.geo.rightmost_lane = Some(area.right - 52);
        v.geo.bounds.include(area.left, area.right);
        arrows(grid, &mut v.geo, m.owner, &v.c, select(&ink.arrows, bit))?;
        for (&id, t) in &v.c.transfers {
            let ways = if t.word.fact.branch_end() {
                payments.get(t.word.fact, bit)?.visits
            } else {
                *family
                    .glyphs
                    .get(&t.word.fact)
                    .context("unlisted transfer")?
            };
            ink.transfer(v.geo.event_height(id)?, ways)?;
        }
        signs(grid, &mut v.geo, m.owner, &v.c, select(&ink.glyphs, bit))?;
        edits.check(grid, &v.geo, &v.history, &v.c.omitted)?;
    }
    ink.arm_order(grid, &family)?;
    ink.effects(&mut family.visits)?;
    let mut lines = Lines::new(grid, &edits, &family)?;
    for (i, v) in family.visits.iter_mut().enumerate() {
        lines.follow(1 << i, v, &centers)?;
    }
    for ((s, ways), (x, mark)) in ink.legs {
        let &(k, _) = family.arms.get(&ways).context("extra arm")?;
        let ring = ink.rings.get(&(s, k)).context("leg without ring")?;
        lines.leg(grid, &family, s, mark, ways, ring, x)?;
    }
    lines.verify(grid, &edits, &family, m.f, ink.stems, &ink.signs)?;
    for visit in family.visits {
        let bounds = visit.geo.finish(&visit.c)?;
        area.include(bounds.left, bounds.right);
    }
    Ok(area)
}
