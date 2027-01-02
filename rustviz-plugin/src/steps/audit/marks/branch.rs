//! Read branching ink. No tree or dimensions from the layout pass.
//! The rings determine coordinates, never which contingencies to expect.
mod destruction;
mod family;
mod lane;
mod strokes;
use strokes::Readings;
mod repeat;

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
        let (upper, lower) = if fork.fresh == Some(s) {
            let [join] = children(self.el)?;
            (None, Some(join))
        } else if fork.spent == Some(s) || fork.reaches == 0 {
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
    Loop(usize),
    Jump(usize),
    Approach(usize),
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
    drops: BTreeSet<Px>,
    rings: BTreeMap<(Slot, usize), Ring>,
    legs: BTreeMap<(Slot, Ways), (Px, Mark<'a>)>,
    stems: Vec<(Slot, Ways, Mark<'a>)>,
    arrows: Vec<(Ways, Mark<'a>)>,
    glyphs: Vec<(Ways, Mark<'a>)>,
    signs: BTreeMap<Px, Vec<(Px, Px)>>,
    pending: BTreeMap<Px, BTreeSet<Px>>,
    joint: Option<(Px, Px)>,
    sides: BTreeMap<(Slot, bool), (Ways, Mark<'a>)>,
    jumps: BTreeMap<(Slot, Ways), Mark<'a>>,
    heads: BTreeMap<Slot, (Ways, Mark<'a>)>,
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
                )
            })
            .context("missing dot occurrence")?
            .fact;
        let (group, crossing, track) = if fact.branch_end() {
            let payment = family.payments.get(fact, 1 << ways.trailing_zeros())?;
            (payment.at(s), payment.crossing, payment.visits)
        } else if fact == Fact::End(s) {
            let h = &family
                .visits
                .get(ways.trailing_zeros() as usize)
                .context("missing departure")?
                .history;
            let close = h
                .closes
                .iter()
                .find(|c| c.slots.contains(&s))
                .context("no scope to close")?;
            let site = h
                .departure
                .filter(|d| {
                    !close.outer
                        && close.block.start < d.site.start
                        && d.site.end <= close.block.end
                })
                .map_or(close.block.end - 1, |d| d.site.start);
            (site as Ways, ways, ways)
        } else {
            (0, ways, ways)
        };
        let due = family.dots.remove(&(s, fact, group)).context("extra dot")?;
        ensure!(ways == due.ways, "wrong paths on dot");
        destruction::check(&due, family, f, s, fact, m.caption()?)
            .context("drop statement and visits")?;
        let (row, words) = due.words(family, f, s, fact)?;
        m.caption()?.verify(grid, &words)?;
        m.dates(row, row)?;
        let destruction = if due.destroyed == 0 {
            None
        } else {
            let certain = due.destroyed == ways;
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
            visit.c.columns[s].changes[i].through(&visit.history, s)
        });
        let star = stars.next().context("dot with no visit")?;
        ensure!(
            stars.all(|mark| mark == star),
            "different accesses on one dot"
        );
        let y = dot(m.el, x, destruction, waiting, star)?;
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
        if destruction.is_some() {
            ensure!(self.drops.insert(y), "destructions sharing a track");
        }
        for (i, v) in family.visits.iter_mut().enumerate() {
            if crossing & !ways & (1 << i) != 0 {
                v.stops[s].push(Stop::Pass(y));
            }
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
                "glyph on wrong paths for {fact:?}, expected {actual:x}, got {ways:x}"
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
            "break" | "continue" => ensure!(
                m.f.iteration.is_some() && self.jumps.insert((s, ways), mark).is_none(),
                "unexpected jump"
            ),
            "head" => ensure!(
                m.f.iteration.is_some() && self.heads.insert(s, (ways, mark)).is_none(),
                "unexpected loop start"
            ),
            "back" | "leave" => {
                ensure!(
                    m.f.iteration.is_some()
                        && self
                            .sides
                            .insert((s, mark.kind == "back"), (ways, mark))
                            .is_none(),
                    "unexpected loop route"
                );
            }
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
                let x = if family.forks[key].fresh == Some(s) {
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

    fn dates(&self, fork: &family::Fork) -> Result<(Option<Px>, Option<Px>)> {
        let k = fork.syntax.test.start;
        let rings = || fork.columns.iter().filter_map(|&s| self.rings.get(&(s, k)));
        let top = rings().find_map(|r| r.a);
        let bottom = rings().find_map(|r| r.b);
        ensure!(
            bottom.is_some() == (fork.reaches != 0),
            "missing or abandoned join"
        );
        Ok((top, bottom))
    }

    // No projection sees two sibling arms. A neutral column can
    // carry independent forks in both of them on the same row.
    // Require row then arm order even without an upper ring. A
    // release on the implicit skip is due on the test row, above
    // later rows of the first arm. Below the join one return can
    // have separate tips with the supports of these arms again.
    fn arm_order(
        &self,
        grid: &Grid,
        family: &Family<'_>,
        header: Option<crate::steps::file::Site>,
    ) -> Result<()> {
        for fork in family.forks.values() {
            let (_, bottom) = self.dates(fork)?;
            // The return from a loop is a continuation, after both
            // private legs of the tested input. There is no lower
            // ring to delimit them on that particular column.
            let until = if header == Some(fork.syntax.test) {
                self.marks
                    .iter()
                    .find_map(|(&y, &(role, _))| matches!(role, Use::Loop(2 | 3)).then_some(y))
                    .context("missing loop ports")?
            } else {
                bottom.unwrap_or_else(|| grid.last(fork.syntax.join))
            };
            // The ports of the loop and the room for its arrows are
            // not actions in an arm, even when only the visits of one
            // arm use them. On a single row a continue from the last
            // arm lands above the first. routes checks their heights.
            let arms = self.marks.range(..until).filter_map(|(&y, &(role, ways))| {
                if matches!(role, Use::Loop(_) | Use::Approach(_)) {
                    return None;
                }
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
        through: &BTreeSet<Slot>,
        mut bounds: Bounds,
    ) -> Result<Bounds> {
        let neutral = centers.len();
        if let Some((_, j)) = self.rings.iter().find(|((s, _), _)| *s == neutral) {
            centers.push(j.x);
        } else if through.contains(&neutral) {
            // In loop { continue; } the head is paid by the
            // continue alone. Its landing ring gives the center.
            let side = self
                .sides
                .get(&(neutral, true))
                .or_else(|| self.heads.get(&neutral))
                .map(|(_, mark)| mark)
                .or_else(|| {
                    self.jumps
                        .range((neutral, 0)..=(neutral, Ways::MAX))
                        .map(|(_, m)| m)
                        .find(|m| m.kind == "continue")
                })
                .context("missing control lane")?;
            let start = if side.kind == "head" {
                children::<1>(side.el)?[0]
            } else {
                children::<5>(side.el)?[4]
            };
            centers.push(number(
                start.attribute("cx").context("missing control ring")?,
            )?);
        }
        let mut ranges: Vec<_> = centers.iter().map(|&x| (x, x)).collect();
        for (&k, fork) in &family.forks {
            let (a, b) = self.dates(fork)?;
            ensure!(
                a.is_some() == fork.columns.iter().any(|&s| Some(s) != fork.fresh),
                "missing or extra upper ring"
            );
            let mut width = 0;
            for &s in &fork.columns {
                let ring = self.rings.get(&(s, k)).context("missing rings")?;
                ensure!(
                    ring.b == b.filter(|_| fork.spent != Some(s))
                        && ring.a == a.filter(|_| fork.fresh != Some(s)),
                    "unaligned rings"
                );
                let mut previous = None;
                let mut left = None;
                for &ways in &fork.choices {
                    let &(x, _) = self.legs.get(&(s, ways)).context("missing leg")?;
                    let (mut lo, mut hi) = (x, x);
                    // After one arm has left, a *later* choice can
                    // have a subset of the other's visits. Require
                    // actual lexical containment as well.
                    for child in family.forks.values().filter(|child| {
                        child.columns.contains(&s)
                            && fork.syntax.extent.start <= child.syntax.extent.start
                            && child.syntax.extent.end <= fork.syntax.extent.end
                    }) {
                        for &inner in &child.choices {
                            if inner & ways == inner {
                                let &(z, _) =
                                    self.legs.get(&(s, inner)).context("missing nested leg")?;
                                lo = lo.min(z);
                                hi = hi.max(z);
                            }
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
                width = width.max(last - first);
            }
            // Measure the furthest apart child lanes, even if the
            // child junctions are nested. Their slopes may consume
            // whole tracks, which must then be free of other marks.
            let extra = if fork.choices.len() > 2 {
                ((width - 132).max(0) + 65) / 66
            } else {
                0
            };
            let bottom = fork.syntax.join;
            let top = fork.syntax.test.last;
            ensure!(
                b.is_none_or(
                    |b| b - 36 * extra >= a.map_or(grid.first(top), |y| y + 36 * extra) + 36
                ),
                "compressed slopes"
            );
            // The gap out of a split and the gap into a join
            // also contain the first and last 16 pixels of slope.
            for i in 0..=extra {
                if let Some(y) = a {
                    grid.slope_below.insert(y + 36 * i);
                }
                if let Some(y) = b {
                    grid.slope_above.insert(y - 36 * i);
                }
            }
            for i in 1..=extra {
                for (row, y) in a
                    .map(|y| (top, y + 36 * i))
                    .into_iter()
                    .chain(b.map(|b| (bottom, b - 36 * i)))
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
        for (s, (lo, hi)) in ranges.into_iter().enumerate() {
            if family.visits[0].c.omitted.contains(&s) {
                continue;
            }
            let room = if s == neutral {
                52
            } else {
                (8 * family.visits[0].c.columns[s].label.width() as Px + 4).max(52)
            };
            // Include the outer edge of the 11px hover target.
            let room = if through.contains(&s) {
                let count = self.jumps.range((s, 0)..=(s, Ways::MAX)).count() as Px;
                room.max(82 + 18 * count)
            } else {
                room
            };
            ensure!(lo - room >= bounds.right, "overlapping column envelopes");
            bounds.include(lo - room, hi + room);
        }
        Ok(bounds)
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
        test: Option<crate::steps::file::Site>,
    ) -> Result<()> {
        for (i, t) in v.history.turns.iter().enumerate() {
            let k = t.fork.test.start;
            if test == Some(t.fork.test) && !forks.contains_key(&k) {
                continue;
            }
            let fork = forks.get(&k).context("missing fork")?;
            let ways = fork.choices[t.arm];
            let (a, b) = self.dates(fork)?;
            let rejoins = fork.reaches & bit != 0;
            if rejoins {
                v.geo
                    .boundaries(i, t, a, b.context("missing joined arm")?)?;
            } else if test != Some(t.fork.test) {
                v.geo.interrupted(t, a)?;
            }
            for &s in &fork.columns {
                let ring = &self.rings[&(s, k)];
                let (x, _) = self.legs[&(s, ways)];
                ensure!(bit & ways != 0, "wrong selected arm");
                v.stops[s].push(match ring.a {
                    Some(y) => Stop::Open(y, ring.x, x, ways, ring.shoulder),
                    None => Stop::Begin(ring.x, x, ways),
                });
                if rejoins {
                    v.stops[s].push(Stop::Close(
                        b.context("no ring")?,
                        ring.x,
                        x,
                        ways,
                        ring.b.map(|_| ring.shoulder),
                    ));
                }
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
    let mut centers = vec![];
    let common = &family.visits[0].c;
    for s in 0..common.columns.len() {
        if common.omitted.contains(&s) {
            centers.push(0);
            continue;
        }
        let mark = Mark::read(
            nodes.next().context("missing header")?,
            m.owner,
            &mut serial,
        )?;
        centers.push(mark.header(grid, m.owner, common, s, m.top)?);
    }
    let mut ink = Ink::default();
    let mut layer = 0;
    for el in nodes {
        let mark = Mark::read(el, m.owner, &mut serial)?;
        let z = match mark.kind {
            "connector" | "rail" | "line" | "scope" | "state" => 0,
            "leg" | "fork" | "back" | "leave" | "break" | "continue" | "head" => 1,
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
    let mut through = BTreeSet::new();
    if let Some(s) = &m.f.iteration {
        for v in family.visits.iter().filter(|v| v.history.entry == 0) {
            let inputs = &v
                .history
                .boundaries
                .last()
                .context("missing margin before loop")?;
            ensure!(
                inputs.before == s.statement.start
                    && (through.is_empty() || through.iter().eq(&inputs.gap.active)),
                "different frames at the test"
            );
            through.extend(inputs.gap.active.iter().copied());
        }
        if through.is_empty() {
            through.insert(centers.len());
        }
    }
    area = ink.lanes(grid, &family, &mut centers, &through, area)?;
    if let Some(loop_) = &m.f.iteration {
        ink.routes(grid, &mut family, m.f, loop_, &centers, &through)?;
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
    // Recover each first loss at the owner's observed dot. Split
    // a shared stroke there on every contributing visit. An
    // uncharged arrival continues with its own state.
    let mut losses = BTreeMap::<(Slot, Px), Ways>::new();
    for (i, v) in family.visits.iter_mut().enumerate() {
        v.losses = v.geo.losses(&v.history, &v.c.omitted)?;
        for (&s, spans) in &v.losses {
            // The entry stop already has the inherited loss.
            // Only new losses split the stroke at a visible mark.
            for &y in spans.keys().filter(|&&y| y != Px::MIN) {
                *losses.entry((s, y)).or_default() |= 1 << i;
            }
        }
    }
    for ((s, y), lost) in losses {
        let &(_, ways) = ink.marks.get(&y).context("missing loss mark")?;
        ensure!(ways & lost == lost, "loss on another leg");
        for (i, v) in family.visits.iter_mut().enumerate() {
            if ways & (1 << i) != 0 {
                v.stops[s].push(if lost & (1 << i) != 0 {
                    Stop::Lost(y)
                } else {
                    Stop::Pass(y)
                });
            }
        }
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
    let mut lines = Lines::new(grid, &edits, &family)?;
    for (i, v) in family.visits.iter_mut().enumerate() {
        let bit = 1 << i;
        ink.route(
            bit,
            v,
            &family.forks,
            m.f.iteration.as_ref().and_then(|s| s.test),
        )?;
        lines.follow(bit, v, &centers)?;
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
    ink.arm_order(grid, &family, m.f.iteration.as_ref().and_then(|s| s.test))?;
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
