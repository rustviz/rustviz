//! Count each terminal independently from the compiler visits.
//! Returning to the header, failing a test and reaching a written
//! break have separate supports, even at a common destination.
use super::*;
use crate::steps::{history::State, loops::Syntax};

#[derive(Clone, Copy)]
struct Rail {
    source: Px,
    center: Px,
    reach: Px,
    rise: Px,
    jump: Option<Site>,
}

#[derive(PartialEq, Eq)]
struct Heights {
    head: Px,
    back: Option<Px>,
    dispatch: Option<(Px, Px)>,
    land: Option<Px>,
    starts: BTreeMap<usize, Px>,
}

#[derive(Default)]
struct Routes {
    again: Ways,
    arrivals: Ways,
    skip: Ways,
    breaks: BTreeMap<usize, (Site, Ways)>,
    continues: BTreeMap<usize, (Site, Ways)>,
    continuing: Ways,
    leaving: Ways,
}

impl Routes {
    fn read(s: &Syntax, family: &Family<'_>) -> Result<Self> {
        let mut r = Self::default();
        let mut next = BTreeSet::new();
        for (i, v) in family.visits.iter().enumerate() {
            let h = &v.history;
            if h.entry == 0 {
                continue;
            }
            let arm = if let Some(test) = s.test {
                let t = h.turns.first().context("no test")?;
                ensure!(t.fork.test == test && t.arm < 2, "different while arms");
                t.arm
            } else {
                0
            };
            let bit = 1 << i;
            match (arm, h.to, h.departure) {
                (0, Some(to), None) => {
                    r.again |= bit;
                    next.insert(to);
                }
                (1, None, None) => r.skip |= bit,
                (0, Some(_), Some(d)) => {
                    ensure!(
                        s.continues.contains(&d.site),
                        "return from a different token"
                    );
                    let c = r.continues.entry(d.site.start).or_insert((d.site, 0));
                    ensure!(c.0 == d.site, "different continue tokens");
                    c.1 |= bit;
                    r.continuing |= bit;
                }
                (0, None, Some(d)) => {
                    ensure!(s.breaks.contains(&d.site), "exit from a different token");
                    let b = r.breaks.entry(d.site.start).or_insert((d.site, 0));
                    ensure!(b.0 == d.site, "different departure tokens");
                    b.1 |= bit;
                    r.leaving |= bit;
                }
                _ => bail!("wrong continuation"),
            }
        }
        r.arrivals = family
            .visits
            .iter()
            .enumerate()
            .filter(|(_, v)| next.contains(&v.history.entry))
            .fold(0, |mask, (i, _)| mask | (1 << i));
        ensure!(
            r.all() != 0
                && (r.skip != 0) == s.test.is_some()
                && (r.arrivals != 0) == (r.again != 0),
            "missing continuation"
        );
        Ok(r)
    }
    fn all(&self) -> Ways {
        self.again | self.continuing | self.skip | self.leaving
    }
}

fn arrivals(family: &Family<'_>, ways: Ways) -> Ways {
    let entries: BTreeSet<_> = family
        .visits
        .iter()
        .enumerate()
        .filter(|(i, _)| ways & (1 << i) != 0)
        .filter_map(|(_, v)| v.history.to)
        .collect();
    family
        .visits
        .iter()
        .enumerate()
        .filter(|(_, v)| entries.contains(&v.history.entry))
        .fold(0, |m, (i, _)| m | (1 << i))
}

impl Ink<'_> {
    fn header(&mut self, grid: &mut Grid, s: &Syntax, slot: Slot, x: Px, all: Ways) -> Result<Px> {
        let (ways, mut mark) = self.heads.remove(&slot).context("missing start ring")?;
        ensure!(ways == all, "wrong visits at start");
        mark.caption()?.verify(
            grid,
            &[Sentence::at(
                Fact::Control(s.keyword.start, s.keyword.end),
                Claim::StartLoop,
                s.keyword,
            )],
        )?;
        mark.dates(s.keyword.first, s.keyword.first)?;
        mark.tag.finish()?;
        let [node] = children(mark.el)?;
        let y = number(node.attribute("cy").context("missing header height")?)?;
        leaf(
            node,
            "circle",
            &[
                ("cx", &x.to_string()),
                ("cy", &y.to_string()),
                ("r", "5"),
                ("stroke", "var(--ink)"),
                ("stroke-width", "2"),
                ("fill", "var(--rv-bg)"),
            ],
        )?;
        grid.use_track(s.keyword.first, y, 6, 6)?;
        Ok(y)
    }

    // Only forks still enclosing this token can change the
    // departure lane. An earlier choice can have rejoined.
    fn departing_lane(&self, h: &Facts<'_>, slot: Slot, site: Site) -> Option<Px> {
        h.turns.iter().rev().find_map(|t| {
            let extent = t.fork.extent;
            if extent.start <= site.start && site.end <= extent.end {
                self.rings
                    .get(&(slot, t.fork.test.start))
                    .map(|ring| ring.axes[t.arm])
            } else {
                None
            }
        })
    }

    fn side(
        &mut self,
        grid: &mut Grid,
        s: &Syntax,
        slot: Slot,
        rail: Rail,
        back: bool,
        (ways, next): (Ways, Ways),
        evidence: Option<(Claim, Vec<Site>)>,
    ) -> Result<(Px, Px)> {
        let Rail {
            source,
            center: x,
            reach,
            rise,
            jump,
        } = rail;
        let (shown, mut mark) = if jump.is_some() {
            (
                ways,
                self.jumps
                    .remove(&(slot, ways))
                    .context("missing jump arrow")?,
            )
        } else {
            self.sides
                .remove(&(slot, back))
                .context("missing loop edge")?
        };
        ensure!(shown == ways, "wrong paying leaves");
        if jump.is_some() {
            ensure!(
                mark.kind == if back { "continue" } else { "break" },
                "wrong direction at a jump"
            );
        }
        mark.tag.expect("data-rv-next", format!("{next:x}"))?;
        let brace = Site {
            first: s.body.last,
            start: s.body.end - 1,
            ..s.body
        };
        let (start_site, end_site, sign, claim) = if let (true, Some(site)) = (back, jump) {
            (
                site,
                s.keyword,
                -1,
                if s.test.is_some() {
                    Claim::ContinueTest
                } else {
                    Claim::ContinueBody
                },
            )
        } else if back {
            (
                brace,
                s.keyword,
                -1,
                if s.test.is_some() {
                    Claim::BackToTest
                } else {
                    Claim::BackToBody
                },
            )
        } else if let Some(site) = jump {
            (site, brace, 1, Claim::BreakLoop)
        } else {
            (s.keyword, brace, 1, Claim::LeaveWhile)
        };
        let (claim, sites) = evidence.unwrap_or((claim, vec![]));
        let mut word = Sentence::at(
            Fact::Control(start_site.start, start_site.end),
            claim,
            start_site,
        )
        .to(Some(end_site));
        for t in sites {
            word = word.to(Some(t));
        }
        mark.caption()?.verify(grid, &[word])?;
        if back {
            mark.dates(s.keyword.first, start_site.last)?;
        } else {
            mark.dates(start_site.first, s.body.last)?;
        }
        mark.tag.finish()?;
        let [hit, rail, head, start, finish] = children(mark.el)?;
        let from = number(start.attribute("cy").context("missing start ring")?)?;
        let to = number(finish.attribute("cy").context("missing end ring")?)?;
        ensure!((to - from) * sign > 0, "edge points the wrong way");
        grid.use_track(
            if let Some(site) = jump {
                site.first
            } else if back {
                s.body.last
            } else {
                s.test.context("exit without a test")?.last
            },
            from,
            6,
            6,
        )?;
        grid.use_track(if back { s.keyword.first } else { s.body.last }, to, 6, 6)?;

        let outer = x + sign * reach;
        let tip = x + sign * 6;
        let corner = to - sign * rise;
        ensure!((corner - from) * sign > 0, "no room for arrow");
        let path = format!("{source},{from} {outer},{from} {outer},{corner} {tip},{to}");
        leaf(
            hit,
            "polyline",
            &[("class", "hit"), ("stroke-width", "11"), ("points", &path)],
        )?;
        leaf(
            rail,
            "polyline",
            &[
                ("stroke", "var(--ink)"),
                ("fill", "none"),
                ("stroke-width", "2"),
                ("points", &path),
            ],
        )?;
        let base = tip + 9 * sign;
        leaf(
            head,
            "polyline",
            &[
                ("fill", "none"),
                ("stroke", "var(--ink)"),
                ("stroke-width", "2"),
                (
                    "points",
                    &format!("{base},{} {tip},{to} {base},{}", to - 6, to + 6),
                ),
            ],
        )?;
        for (ring, x, y) in [(start, source, from), (finish, x, to)] {
            leaf(
                ring,
                "circle",
                &[
                    ("cx", &x.to_string()),
                    ("cy", &y.to_string()),
                    ("r", "5"),
                    ("stroke", "var(--ink)"),
                    ("stroke-width", "2"),
                    ("fill", "var(--rv-bg)"),
                ],
            )?;
        }
        Ok((from, to))
    }

    pub(super) fn routes(
        &mut self,
        grid: &mut Grid,
        family: &mut Family<'_>,
        f: &Function,
        s: &Syntax,
        axes: &[Px],
        through: &BTreeSet<Slot>,
    ) -> Result<()> {
        let r = Routes::read(s, family)?;
        let n = r.breaks.len();
        let count = r.continues.len();
        let ups = count + usize::from(r.again != 0);
        let mut measured = None;
        for &slot in through {
            let x = axes[slot];
            let width = if n + count == 0 {
                0
            } else {
                self.rings
                    .iter()
                    .filter(|((k, t), _)| *k == slot && s.in_body(*t))
                    .flat_map(|(_, ring)| ring.axes.iter())
                    .map(|&y| (y - x).abs())
                    .max()
                    .unwrap_or(0)
            };
            let rail = Rail {
                source: x,
                center: x,
                reach: 76 + width,
                rise: 0,
                jump: None,
            };
            let mut starts = BTreeMap::new();
            let mut landing = None;
            for (i, (&key, &(site, ways))) in r.continues.iter().enumerate() {
                let h = &family.visits[ways.trailing_zeros() as usize].history;
                let source = self.departing_lane(h, slot, site).unwrap_or(x);
                let arrow = Rail {
                    source,
                    jump: Some(site),
                    reach: rail.reach + 18 * i as Px,
                    rise: 16 * (ups - i - 1) as Px,
                    ..rail
                };
                let why = continuation(f, s, family, slot, ways)?;
                let to = arrivals(family, ways);
                ensure!(to != 0, "continue without a destination");
                let (from, end) = self.side(grid, s, slot, arrow, true, (ways, to), why)?;
                ensure!(*landing.get_or_insert(end) == end, "different heads");
                starts.insert(key, from);
            }
            let back = if r.again != 0 {
                let why = continuation(f, s, family, slot, r.again)?;
                let outer = Rail {
                    reach: rail.reach + 18 * count as Px,
                    ..rail
                };
                let (back, head) =
                    self.side(grid, s, slot, outer, true, (r.again, r.arrivals), why)?;
                ensure!(
                    *landing.get_or_insert(head) == head,
                    "different head at closing brace"
                );
                Some(back)
            } else {
                None
            };
            let head = match landing {
                Some(to) => to,
                None => self.header(grid, s, slot, x, r.all())?,
            };
            let dispatch = if r.skip != 0 {
                let outer = Rail {
                    reach: rail.reach + 18 * n as Px,
                    ..rail
                };
                Some(self.side(grid, s, slot, outer, false, (r.skip, r.skip), None)?)
            } else {
                None
            };
            let mut land = dispatch.map(|(_, to)| to);
            for (i, (&key, &(site, ways))) in r.breaks.iter().enumerate() {
                let h = &family.visits[ways.trailing_zeros() as usize].history;
                let source = self.departing_lane(h, slot, site).unwrap_or(x);
                let arrow = Rail {
                    source,
                    reach: rail.reach + 18 * (n - i - 1) as Px,
                    rise: 16 * (i + usize::from(dispatch.is_some())) as Px,
                    jump: Some(site),
                    ..rail
                };
                let (from, to) = self.side(grid, s, slot, arrow, false, (ways, ways), None)?;
                ensure!(*land.get_or_insert(to) == to, "different destinations");
                starts.insert(key, from);
            }
            let levels = Heights {
                head,
                back,
                dispatch,
                land,
                starts,
            };
            ensure!(
                measured.as_ref().is_none_or(|old| old == &levels),
                "disconnected control"
            );
            measured = Some(levels);
        }
        ensure!(
            self.sides.is_empty() && self.heads.is_empty() && self.jumps.is_empty(),
            "extra loop routes"
        );
        let Heights {
            head,
            back,
            dispatch,
            land,
            starts,
        } = measured.context("no loop ports")?;
        self.reserve(head, Use::Loop(0), r.all())?;
        let mut prior = head;
        for i in 1..=(16 * ups.saturating_sub(1)).div_ceil(36) {
            let space = head + 36 * i as Px;
            grid.use_track(s.keyword.first, space, 6, 6)?;
            self.reserve(space, Use::Approach(i), r.continuing)?;
            prior = space;
        }
        if let Some((branch, _)) = dispatch {
            ensure!(prior < branch, "reversed test");
            self.reserve(branch, Use::Loop(1), r.all())?;
            prior = branch;
        }
        for (&key, &from) in &starts {
            ensure!(prior < from, "reversed departures");
            let (_, ways) = r
                .breaks
                .get(&key)
                .or_else(|| r.continues.get(&key))
                .context("unknown jump")?;
            self.reserve(from, Use::Jump(key), *ways)?;
            prior = from;
        }
        if let Some(y) = back {
            ensure!(prior < y, "reversed return");
            self.reserve(y, Use::Loop(2), r.again)?;
            prior = y;
        }
        if let Some(y) = land {
            ensure!(prior < y, "reversed arrival");
            self.reserve(y, Use::Loop(3), r.skip | r.leaving)?;
            // The first incoming edge is horizontal. Read enough
            // room for the other ends, in order at the same ring.
            let inner = if r.skip == 0 { n.saturating_sub(1) } else { n };
            for i in 1..=(inner * 16).div_ceil(36) {
                let space = y - 36 * i as Px;
                ensure!(prior < space, "insufficient space for arrows");
                grid.use_track(s.body.last, space, 6, 6)?;
                self.reserve(space, Use::Approach(i), r.leaving)?;
            }
        }
        for (i, v) in family.visits.iter_mut().enumerate() {
            let h = &v.history;
            let bit = 1 << i;
            if h.entry == 0 {
                for &slot in through {
                    if slot == v.c.columns.len() {
                        continue;
                    }
                    v.stops[slot].push(Stop::Suspend(head));
                }
                continue;
            }
            let take = r.skip & bit == 0;
            if let Some((branch, exit)) = dispatch {
                let t = &h.turns[0];
                if h.departure.is_some() {
                    v.geo.interrupted(t, Some(branch))?;
                } else if take {
                    v.geo
                        .boundaries(0, t, Some(branch), back.context("missing back")?)?;
                } else {
                    v.geo.leaving(t, branch, exit)?;
                }
                match t.input {
                    history::Input::From(id) | history::Input::Computed(id) => ensure!(
                        (h.first..t.start).contains(&id),
                        "missing input to the test"
                    ),
                    history::Input::Constant => {
                        ensure!(t.start == h.first, "operation on a literal test")
                    }
                }
                v.geo.test(t, head, branch)?;
            }
            if let Some(d) = h.departure {
                let from = starts[&d.site.start];
                let exit = if h.to.is_some() {
                    None
                } else {
                    Some(land.context("missing destination")?)
                };
                v.geo.jump(d, s.body.end, from, exit)?;
                for (slot, stops) in v.stops.iter_mut().enumerate() {
                    let lane = self.departing_lane(h, slot, d.site);
                    if through.contains(&slot) {
                        let x = lane.unwrap_or(axes[slot]);
                        stops.push(if exit.is_some() {
                            Stop::Jump(from, x, exit)
                        } else {
                            Stop::Continue(from, x)
                        });
                    } else if let Some(x) = lane {
                        stops.push(Stop::Jump(from, x, None));
                    }
                }
            }
            for &slot in through {
                if slot == v.c.columns.len() {
                    continue;
                }
                use history::{Action, Mode};
                let stops = &mut v.stops[slot];
                let mut access = None;
                for e in &h.events[..h.first] {
                    match e.action {
                        Action::Enter { slot: x }
                        | Action::Write {
                            target: crate::steps::written::Place { slot: x, .. },
                            ..
                        } if x == slot => {
                            access = Some(if f.bindings[slot].mutable {
                                Access::ReadWrite
                            } else {
                                Access::Read
                            });
                        }
                        Action::Empty { slot: x } if x == slot => access = Some(Access::None),
                        Action::Read {
                            source,
                            mode: Mode::Move,
                            ..
                        } if source.slot == slot => access = Some(Access::None),
                        _ => (),
                    }
                }
                let mut access = access.context("binding missing at the test")?;
                if h.shared
                    .references
                    .range(..h.first)
                    .rev()
                    .find(|(_, r)| r.slot == slot)
                    .is_some_and(|(_, r)| r.lost.is_some_and(|l| l.before(h.first)))
                {
                    access = Access::None;
                }
                for (&k, l) in h.shared.loans.range(..h.first) {
                    if l.owner == slot
                        && (h.shared.suspended.contains_key(&k)
                            || h.shared.ends.iter().any(|e| e.issue == k))
                    {
                        let Action::Borrow { access: a, .. } = h.events[k].action else {
                            bail!("no loan")
                        };
                        ensure!(access != Access::None, "incoming borrow without an owner");
                        access = if a.kind == crate::steps::words::BorrowKind::Mutable {
                            Access::None
                        } else {
                            Access::Read
                        };
                    }
                }
                stops.push(Stop::Start(head, access));
                if take {
                    if let Some((branch, _)) = dispatch {
                        stops.push(Stop::Pass(branch));
                    }
                    if h.departure.is_none() {
                        stops.push(Stop::Suspend(back.context("missing return")?));
                    }
                } else {
                    let (branch, exit) = dispatch.context("leave outside while")?;
                    stops.push(Stop::Leave(branch, exit));
                }
            }
        }
        Ok(())
    }
}

// The spelling may be encountered at several entries. A lost
// occupant predates this iteration only if its supplying move is
// in the prefix of *each* arrival missing it, inside the body.
// For a full occupant ask the independent next-use search, then
// name the call that actually consumes that operand.
pub(super) fn question(
    file: &File,
    f: &Function,
    s: &Syntax,
    visits: &[(&Facts<'_>, &Contract)],
    slot: Slot,
    name: &str,
    premises: &[(Ways, &Sentence)],
    mut word: Sentence,
) -> Result<Sentence> {
    use crate::steps::{
        history::{Action, Input},
        words::NextNeed,
    };
    let mut age = None;
    let mut demand = None;
    for &(bit, why) in premises {
        let h = visits[bit.trailing_zeros() as usize].0;
        let Fact::Gap(k, _) = why.fact else {
            bail!("no question")
        };
        let g = &h.gaps[k];
        let a = &g.slots[g
            .active
            .binary_search(&slot)
            .ok()
            .context("absent binding")?];
        if let State::Moved(id) = a.state {
            let inside = h.entry != 0
                && (h.to.is_some()
                    || h.departure
                        .is_some_and(|d| g.cut <= d.first && g.last <= d.site.first));
            let from_body = matches!(h.events[id].action,Action::Read{source,..}
                if source.token.start>=s.body.start && source.token.end<=s.body.end);
            age = Some(age.unwrap_or(true) && id < h.first && inside && from_body);
        }
        let b = h
            .boundaries
            .iter()
            .find(|b| b.gap.first <= g.first && g.last <= b.gap.last)
            .context("missing statement")?;
        let needed = b.needs.get(&slot).copied().filter(|_| a.read);
        ensure!(
            *demand.get_or_insert(needed) == needed,
            "inconsistent future use"
        );
    }
    if let Some(earlier) = age {
        let Claim::AtBreak(
            crate::steps::words::Line::Joined(
                crate::steps::words::Join::Unavailable {
                    earlier: stated, ..
                },
                _,
            ),
            _,
        ) = &mut word.claim
        else {
            bail!("missing loss")
        };
        *stated = earlier;
        if earlier {
            word = word.to(Some(s.keyword));
        }
        return Ok(word);
    }
    let Some(u) = demand.flatten() else {
        return Ok(word);
    };
    let (need, back) = match u {
        NextUse::Insertion => (NextNeed::SameMove, true),
        NextUse::Read {
            token,
            when,
            moving,
        } => {
            let back = when != crate::steps::words::UseTime::Direct;
            let mut call = None;
            let mut tested = false;
            for (h, _) in visits {
                for (k, e) in h.operations() {
                    if let Action::Call {
                        path,
                        args,
                        format: None,
                        ..
                    } = &e.action
                    {
                        if args.len() != 1 {
                            continue;
                        }
                        for arg in args {
                            if let Input::From(i) = *arg {
                                if matches!(h.events[i].action, Action::Read {source, ..} if source.slot==slot && source.token==token)
                                {
                                    tested |= h.turns.iter().any(|t| {
                                        matches!(t.input, Input::From(id) if id == k)
                                            || (t.fork.test.start <= path.start
                                                && path.end <= t.fork.test.end)
                                    });
                                    ensure!(
                                        *call.get_or_insert(*path) == *path,
                                        "different consumers"
                                    );
                                }
                            }
                        }
                    }
                }
            }
            word = word.to(call).to(Some(token));
            let line = token.first;
            let need = match (when, moving, call) {
                (crate::steps::words::UseTime::NextBody, true, _) => NextNeed::Move {
                    line,
                    at_test: false,
                },
                (crate::steps::words::UseTime::NextTest, true, _) => NextNeed::Move {
                    line,
                    at_test: true,
                },
                (_, _, Some(path)) if !tested => NextNeed::Call {
                    function: spelling(file.snippet(path), f),
                    line,
                    when,
                },
                _ => NextNeed::Use { line, when },
            };
            (need, back)
        }
    };
    if back {
        let end = Site {
            first: s.body.last,
            start: s.body.end - 1,
            ..s.body
        };
        word = word.to(Some(end)).to(Some(s.keyword));
    }
    let Claim::AtBreak(state, allowed) = word.claim else {
        bail!("not an edit")
    };
    word.claim = Claim::CannotMove {
        state: Box::new(state),
        allowed,
        name: name.into(),
        need,
    };
    Ok(word)
}

// Reapply the actual changes up to this height on each incident row.
// Earlier transfer dates are already in the incoming prefix. Neither
// a future move nor one since repaired is evidence of a current loss.
pub(super) fn occupant(
    f: &Function,
    family: &Family<'_>,
    slot: Slot,
    ways: Ways,
    y: Px,
) -> Result<Sentence> {
    use history::{Action, Mode};
    let b = f.bindings.get(slot).context("state of unnamed column")?;
    let mut losses = BTreeSet::new();
    let mut possible = false;
    let mut empty = false;
    let mut sites = BTreeMap::new();
    for (i, v) in family.visits.iter().enumerate() {
        if ways & (1 << i) == 0 {
            continue;
        }
        let h = &v.history;
        let mut state = None;
        for (k, e) in h.events.iter().enumerate() {
            let status = match e.action {
                Action::Read {
                    source,
                    mode: Mode::Move,
                    ..
                } if source.slot == slot => Some(Some(source.token)),
                Action::Write { target, .. } if target.slot == slot => Some(None),
                Action::Enter { slot: s } if s == slot => Some(None),
                Action::Empty { slot: s } if s == slot => None,
                _ => continue,
            };
            if k >= h.first && v.geo.event_height(k)? > y {
                // Receive the components in fresh storage. A previous
                // visit's installation is not the present occupant.
                if v.c.assembling(slot, k) {
                    state = Some(None);
                }
                break;
            }
            state = Some(status);
        }
        match state.context("state predates declaration")? {
            Some(Some(t)) => {
                losses.insert(t.first);
                sites.insert(t.start, t);
            }
            Some(None) => possible = true,
            None => empty = true,
        }
    }
    let claim = if empty {
        if !possible && losses.is_empty() {
            Claim::Empty(b.label.clone())
        } else {
            Claim::PossiblyEmpty {
                name: b.label.clone(),
                moves: losses.into_iter().collect(),
            }
        }
    } else if losses.is_empty() {
        ensure!(possible, "no occupant");
        Claim::Occupant(b.label.clone(), b.ty.clone())
    } else {
        Claim::PriorMove {
            name: b.label.clone(),
            lines: losses.into_iter().collect(),
            possible,
        }
    };
    let w = Sentence::at(Fact::State(slot), claim, b.token);
    Ok(sites.into_values().fold(w, |w, t| w.to(Some(t))))
}

// Use the proof's independently recovered obligations, then locate
// the named use on an actual continuation. Calls are identified from
// their consuming operand so the short wording keeps its call link.
fn continuation(
    f: &Function,
    s: &Syntax,
    family: &Family<'_>,
    owner: Slot,
    ways: Ways,
) -> Result<Option<(Claim, Vec<Site>)>> {
    use crate::steps::words::{FutureUse, UseTime};
    use history::{Action, Input};
    let mut tokens = BTreeMap::new();
    let mut uses = BTreeMap::new();
    let mut through = None;
    let mut possible = false;
    for (i, v) in family.visits.iter().enumerate() {
        if ways & (1 << i) == 0 {
            continue;
        }
        let h = &v.history;
        let mut active = false;
        for (&id, loan) in &h.shared.loans {
            if loan.owner != owner {
                continue;
            }
            let Some(charged) = h.shared.suspended.get(&id) else {
                continue;
            };
            let Action::Borrow { source, access, .. } = h.events[id].action else {
                bail!("no issue")
            };
            active = true;
            ensure!(
                *through.get_or_insert(access.through) == access.through,
                "different places at the test"
            );
            tokens.insert(source.token.start, source.token);
            for reason in charged {
                let b = &f.bindings[reason.slot];
                tokens.insert(b.token.start, b.token);
                if reason.uses.is_empty() {
                    ensure!(
                        h.shared.caller_bound.contains(&reason.slot),
                        "no reason on loop edge"
                    );
                    uses.insert(b.token.start, FutureUse::Input(b.label.clone()));
                }
                for &site in &reason.uses {
                    if tokens.insert(site.start, site).is_some() && uses.contains_key(&site.start) {
                        continue;
                    }
                    let holder = b.label.clone();
                    let line = site.first;
                    let when = if s
                        .test
                        .is_some_and(|t| t.start <= site.start && site.end <= t.end)
                    {
                        UseTime::NextTest
                    } else {
                        let body = s.body.start < site.start && site.end < s.body.end;
                        ensure!(
                            body || site.start >= s.statement.end,
                            "future use outside continuation"
                        );
                        for w in &family.visits {
                            let row = &w.history;
                            for e in &row.events[row.first..] {
                                if let Action::Call {
                                    path,
                                    args,
                                    format: None,
                                    ..
                                } = &e.action
                                {
                                    if matches!(&args[..], [Input::From(k)] if matches!(row.events[*k].action,
                                        Action::Read{source,..} if source.token == site && source.slot == reason.slot))
                                    {
                                        tokens.insert(path.start, *path);
                                    }
                                }
                            }
                        }
                        if body {
                            UseTime::NextBody
                        } else {
                            UseTime::AfterLoop
                        }
                    };
                    let certain = on_every_arrival(family, s, ways, reason.slot, when, line)?;
                    let u = FutureUse::Read {
                        holder,
                        line,
                        when,
                        certain,
                    };
                    uses.insert(site.start, u);
                }
            }
        }
        possible |= !active;
    }
    let Some(through) = through else {
        return Ok(None);
    };
    ensure!(!uses.is_empty(), "borrow without a future");
    Ok(Some((
        Claim::AcrossTest {
            owner: f.bindings[owner].label.clone(),
            through,
            possible,
            uses: uses.into_values().collect(),
        },
        tokens.into_values().collect(),
    )))
}

// Refute certainty by a single next visit on which the incoming
// reference has no such use. Recover the position from the event
// index at the compiler's decision, even for a one-line loop.
fn on_every_arrival(
    family: &Family<'_>,
    s: &Syntax,
    ways: Ways,
    slot: Slot,
    when: crate::steps::words::UseTime,
    line: usize,
) -> Result<bool> {
    use crate::steps::words::UseTime;
    use history::Action::*;
    let next = arrivals(family, ways);
    ensure!(next != 0, "no next visit");
    'arrival: for (i, v) in family.visits.iter().enumerate() {
        let h = &v.history;
        if next & (1 << i) == 0 {
            continue;
        }
        let split = match s.test {
            None => h.first,
            Some(test) => {
                h.turns
                    .iter()
                    .find(|t| t.fork.test == test)
                    .context("missing decision before next use")?
                    .start
            }
        };
        for (k, e) in h.operations() {
            let use_of = match e.action {
                Empty { slot: s } | Enter { slot: s } if s == slot => break,
                Write { target, .. } if target.slot == slot => break,
                Read { source, .. }
                | Load { source, .. }
                | Borrow { source, .. }
                | Store { target: source, .. }
                | DropThrough { target: source, .. }
                | Mention { source, .. } => source,
                _ => continue,
            };
            if use_of.slot != slot || use_of.token.first != line {
                continue;
            }
            let part = if k < split {
                UseTime::NextTest
            } else if h.to.is_none() && h.departure.is_none_or(|d| k >= d.first) {
                UseTime::AfterLoop
            } else {
                UseTime::NextBody
            };
            if when == part {
                continue 'arrival;
            }
        }
        return Ok(false);
    }
    Ok(true)
}
