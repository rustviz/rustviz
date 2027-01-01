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
            (brace, s.keyword, -1, Claim::BackToTest)
        } else {
            (s.keyword, brace, 1, Claim::LeaveWhile)
        };
        let word = Sentence::at(Fact::At(start_site.start), claim, start_site).to(Some(end_site));
        mark.caption()?.verify(grid, &[word])?;
        mark.dates(s.keyword.first, s.body.last)?;
        mark.tag.finish()?;
        let [hit, rail, head, start, finish] = children(mark.el)?;
        let from = number(start.attribute("cy").context("missing start ring")?)?;
        let to = number(finish.attribute("cy").context("missing end ring")?)?;
        ensure!((to - from) * sign > 0, "edge points the wrong way");
        grid.use_track(if back { s.body.last } else { s.test.last }, from, 6, 6)?;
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
    ) -> Result<()> {
        let mut legs = [0u64; 2];
        let mut next = BTreeSet::new();
        for (i, v) in family.visits.iter().enumerate() {
            let h = &v.history;
            if h.entry == 0 {
                continue;
            }
            let t = h.turns.first().context("no test")?;
            ensure!(
                t.fork.test == s.test && t.arm < 2 && (t.arm == 0) == h.to.is_some(),
                "different while arms"
            );
            legs[t.arm] |= 1 << i;
            next.extend(h.to);
        }
        let targets = family
            .visits
            .iter()
            .enumerate()
            .filter(|(_, v)| next.contains(&v.history.entry))
            .fold(0, |mask, (i, _)| mask | (1 << i));
        let [yes, no] = legs;
        ensure!(yes != 0 && no != 0 && targets != 0, "missing continuation");
        let mut measured = None;
        for (slot, &x) in axes.iter().enumerate().take(f.parameters) {
            let (back, head) = self.side(grid, s, slot, x, true, (yes, targets))?;
            let (branch, exit) = self.side(grid, s, slot, x, false, (no, no))?;
            let levels = [head, branch, back, exit];
            ensure!(
                measured.replace(levels).is_none_or(|old| old == levels),
                "disconnected control"
            );
        }
        ensure!(self.sides.is_empty(), "extra loop routes");
        let [head, branch, back, exit] = measured.context("no loop ports")?;
        ensure!(
            head < branch && branch < back && back < exit,
            "wrong control order"
        );
        for (i, y) in [head, branch, back, exit].into_iter().enumerate() {
            self.reserve(y, Use::Loop(i), [yes | no, yes | no, yes, no][i])?;
        }
        for (i, v) in family.visits.iter_mut().enumerate() {
            let h = &v.history;
            let bit = 1 << i;
            if h.entry == 0 {
                for stops in v.stops.iter_mut().take(f.parameters) {
                    stops.push(Stop::Suspend(head));
                }
                continue;
            }
            let t = &h.turns[0];
            let take = yes & bit != 0;
            let close = if take { back } else { exit };
            v.geo.boundaries(0, t, Some(branch), close)?;
            let history::Input::From(id) = t.input else {
                bail!("no read at test")
            };
            let test = v.geo.event_height(id)?;
            ensure!(head < test && test < branch, "test outside the loop");
            let b = h.boundaries.first().context("missing arm entry")?;
            for (slot, stops) in v.stops.iter_mut().enumerate().take(f.parameters) {
                let k = b
                    .gap
                    .active
                    .binary_search(&slot)
                    .ok()
                    .context("inactive argument")?;
                let access = match b.gap.slots[k].state {
                    State::Full(_) if f.bindings[slot].mutable => Access::ReadWrite,
                    State::Full(_) => Access::Read,
                    _ => Access::None,
                };
                stops.push(Stop::Start(head, access));
                if take {
                    stops.push(Stop::Pass(branch));
                    stops.push(Stop::Suspend(back));
                } else {
                    stops.push(Stop::Suspend(branch));
                    stops.push(Stop::Start(exit, access));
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
            let inside = h.turns.first().is_some_and(|t| t.arm == 0);
            age = Some(age.unwrap_or(true) && id < h.first && inside);
        }
        let b = h
            .boundaries
            .iter()
            .find(|b| b.gap.first <= g.first && g.last <= b.gap.last)
            .context("missing statement")?;
        let needed = b.needs.get(&slot).copied();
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
        NextUse::Read { token, later } => {
            let mut call = None;
            for (h, _) in visits {
                for e in &h.events[h.first..] {
                    if let Action::Call { path, args, .. } = &e.action {
                        for arg in args {
                            if let Input::From(i) = *arg {
                                if matches!(h.events[i].action, Action::Read {source, ..} if source.slot==slot && source.token==token)
                                {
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
            let path = call.context("no call needs this value")?;
            word = word.to(Some(path)).to(Some(token));
            (
                NextNeed::Call {
                    function: spelling(file.snippet(path)),
                    line: token.first,
                    later,
                },
                later,
            )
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
    let mut sites = BTreeMap::new();
    for (i, v) in family.visits.iter().enumerate() {
        if ways & (1 << i) == 0 {
            continue;
        }
        let h = &v.history;
        let mut state = None;
        for (k, e) in h.events.iter().enumerate() {
            let loss = match e.action {
                Action::Read {
                    source,
                    mode: Mode::Move,
                    ..
                } if source.slot == slot => Some(source.token),
                Action::Write { target, .. } if target.slot == slot => None,
                Action::Enter { slot: s } if s == slot => None,
                _ => continue,
            };
            if k >= h.first && v.geo.event_height(k)? > y {
                break;
            }
            state = Some(loss);
        }
        if let Some(t) = state.context("state predates parameter")? {
            losses.insert(t.first);
            sites.insert(t.start, t);
        } else {
            possible = true;
        }
    }
    let claim = if losses.is_empty() {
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
