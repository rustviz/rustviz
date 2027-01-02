//! Recover both directed edges and their incidences from the compiler
//! visits. A branch has one common lower ring. Here there are two
//! destinations, and only one edge may point up.
use super::*;
use crate::steps::{history::State, loops::Syntax};

impl Ink<'_> {
    fn side(
        &mut self,
        grid: &mut Grid,
        s: &Syntax,
        slot: Slot,
        x: Px,
        back: bool,
        (ways, next): (Ways, Ways),
        evidence: Option<(Claim, Vec<Site>)>,
    ) -> Result<(Px, Px)> {
        let (shown, mut mark) = self
            .sides
            .remove(&(slot, back))
            .context("missing loop edge")?;
        ensure!(shown == ways, "wrong paying leaves");
        mark.tag.expect("data-rv-next", format!("{next:x}"))?;
        let brace = Site {
            first: s.body.last,
            start: s.body.end - 1,
            ..s.body
        };
        let (start_site, end_site, sign, claim) = if back {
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
        } else {
            (s.keyword, brace, 1, Claim::LeaveWhile)
        };
        let (claim, sites) = evidence.unwrap_or((claim, vec![]));
        let mut word =
            Sentence::at(Fact::At(start_site.start), claim, start_site).to(Some(end_site));
        for t in sites {
            word = word.to(Some(t));
        }
        mark.caption()?.verify(grid, &[word])?;
        mark.dates(s.keyword.first, s.body.last)?;
        mark.tag.finish()?;
        let [hit, rail, head, start, finish] = children(mark.el)?;
        let from = number(start.attribute("cy").context("missing start ring")?)?;
        let to = number(finish.attribute("cy").context("missing end ring")?)?;
        ensure!((to - from) * sign > 0, "edge points the wrong way");
        grid.use_track(
            if back {
                s.body.last
            } else {
                s.test.context("exit without a test")?.last
            },
            from,
            6,
            6,
        )?;
        grid.use_track(if back { s.keyword.first } else { s.body.last }, to, 6, 6)?;

        let outer = x + sign * 76;
        let tip = x + sign * 6;
        let path = format!("{x},{from} {outer},{from} {outer},{to} {tip},{to}");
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
        for (ring, y) in [(start, from), (finish, to)] {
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
        let mut legs = [0u64; 2];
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
            ensure!((arm == 0) == h.to.is_some(), "wrong continuation");
            legs[arm] |= 1 << i;
            next.extend(h.to);
        }
        let targets = family
            .visits
            .iter()
            .enumerate()
            .filter(|(_, v)| next.contains(&v.history.entry))
            .fold(0, |mask, (i, _)| mask | (1 << i));
        let [yes, no] = legs;
        ensure!(
            yes != 0 && (no != 0) == s.test.is_some() && targets != 0,
            "missing continuation"
        );
        let mut measured = None;
        for &slot in through {
            let x = axes[slot];
            let why = continuation(f, s, family, slot, yes)?;
            let (back, head) = self.side(grid, s, slot, x, true, (yes, targets), why)?;
            let dispatch = s
                .test
                .map(|_| self.side(grid, s, slot, x, false, (no, no), None))
                .transpose()?;
            let levels = (head, back, dispatch);
            ensure!(
                measured.replace(levels).is_none_or(|old| old == levels),
                "disconnected control"
            );
        }
        ensure!(self.sides.is_empty(), "extra loop routes");
        let (head, back, dispatch) = measured.context("no loop ports")?;
        ensure!(head < back, "reversed return");
        self.reserve(head, Use::Loop(0), yes | no)?;
        self.reserve(back, Use::Loop(2), yes)?;
        if let Some((branch, exit)) = dispatch {
            ensure!(
                head < branch && branch < back && back < exit,
                "wrong control order"
            );
            self.reserve(branch, Use::Loop(1), yes | no)?;
            self.reserve(exit, Use::Loop(3), no)?;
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
            let take = yes & bit != 0;
            if let Some((branch, exit)) = dispatch {
                let t = &h.turns[0];
                if take {
                    v.geo.boundaries(0, t, Some(branch), back)?;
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
                    stops.push(Stop::Suspend(back));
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
            let inside = h.entry != 0 && h.to.is_some();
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
                    function: spelling(file.snippet(path)),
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
                    let certain = on_every_arrival(family, s, reason.slot, when, line)?;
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
    slot: Slot,
    when: crate::steps::words::UseTime,
    line: usize,
) -> Result<bool> {
    use crate::steps::words::UseTime;
    use history::Action::*;
    let destinations: BTreeSet<_> = family
        .visits
        .iter()
        .filter(|v| v.history.entry != 0)
        .filter_map(|v| v.history.to)
        .collect();
    ensure!(!destinations.is_empty(), "no next visit");
    'arrival: for v in &family.visits {
        let h = &v.history;
        if !destinations.contains(&h.entry) {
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
            } else if h.to.is_none() {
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
