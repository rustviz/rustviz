//! Check an edit starting from each potential conflict. Can we
//! trace uninterrupted demand *back* to the issue, allowing one
//! further use of the name? An ancestor can have a disconnected
//! late requirement. It must be included in this question.
use super::*;
use family::{operation, When};
use history::Interference;

pub(super) type Barriers = BTreeMap<Id, (When, Loss)>;
// Decreasing order of right endpoints, including disconnected uses.
pub(super) type Spans = BTreeMap<Id, Vec<(When, Id)>>;

pub(super) fn spans(needs: &BTreeMap<Id, Vec<chains::Need>>) -> Spans {
    needs
        .iter()
        .map(|(&i, v)| {
            let mut periods = v.iter().map(|n| (n.until, n.from)).collect::<Vec<_>>();
            periods.sort_unstable_by(|a, b| b.cmp(a));
            (i, periods)
        })
        .collect()
}

pub(super) struct Extra {
    pub all: family::Ancestors,
    pub barriers: Barriers,
    pub spans: Spans,
}

#[derive(Default)]
struct Further {
    intervals: BTreeSet<(When, Id)>,
    // The edited access occurs only on a visiting word.
    direct: Option<(When, Id)>,
}

impl Extra {
    fn reaches(&self, i: Id, more: &Further, at: When) -> bool {
        // Starting at the conflict, work backwards in descending
        // order of end. The union of old and additional intervals
        // has reached 'back'. If neither list can reach it now,
        // all remaining right endpoints are too early.
        let mut back = at;
        let mut used = self.spans[&i].iter().copied().peekable();
        let mut added = more.intervals.iter().rev().copied().peekable();
        while back > operation(i) {
            let next = if used.peek() > added.peek() {
                used.next()
            } else {
                added.next()
            };
            let Some((until, birth)) = next else {
                return false;
            };
            if until < back {
                return false;
            }
            back = back.min(operation(birth));
        }
        true
    }

    fn refusal(
        &self,
        h: &Facts<'_>,
        visit: usize,
        slot: Slot,
        more: &Further,
        selected: Option<&Site>,
    ) -> Result<Option<Interference>> {
        for &issue in &self.all[slot] {
            let Action::Borrow {
                source,
                access,
                receipt,
                ..
            } = h.events[issue].action
            else {
                bail!("extra use without a borrow")
            };
            if selected.is_some_and(|s| *s != source.token) {
                continue;
            }
            let owner = source.slot;
            let conflict = if let Some(&(at, cause)) = self
                .barriers
                .get(&issue)
                .filter(|(at, _)| self.reaches(issue, more, *at))
            {
                let line = match cause {
                    Loss::Close(x) => {
                        h.closes
                            .iter()
                            .find(|c| c.slots.contains(&x))
                            .context("missing conflict at exit")?
                            .block
                            .last
                    }
                    Loss::Update(k) => h.events[k].row,
                    _ => h.events[at.0].row,
                };
                Some((cause, line))
            } else {
                let Some((end, birth)) = more.direct else {
                    continue;
                };
                if owner != slot || operation(issue) >= end || issue <= birth {
                    continue;
                }
                ensure!(
                    access.through && access.kind == BorrowKind::Mutable && birth == receipt,
                    "wrong loan at proposed operation"
                );
                None
            };
            return Ok(Some(Interference {
                visit,
                witnesses: 1 << visit,
                issue,
                from: h.events[issue].row,
                owner,
                through: access.through,
                conflict,
            }));
        }
        Ok(None)
    }
}

// Pair this word with every word reaching the gap, including
// itself. A different word can give liveness to a *different*
// definition on this one, even if this one also visits the gap.
fn additional(
    file: &File,
    visit: usize,
    h: &Facts<'_>,
    slots: &BTreeSet<Slot>,
    peers: &[(usize, &Facts<'_>, &Gap)],
) -> Result<BTreeMap<Slot, Further>> {
    let mut all = BTreeMap::<Slot, Further>::new();
    for &(peer, other, gap) in peers {
        let here = (gap.cut, gap.byte(&file.lines));
        let until = if peer == visit {
            here
        } else {
            let (t, _) = h
                .turns
                .iter()
                .zip(&other.turns)
                // Earlier and later failures can reach the same
                // written arm. They already separate inside the
                // decision. For each shared continuation there
                // is also a peer with this precise prefix.
                .find(|(a, b)| a.arm != b.arm || a.trial != b.trial)
                .context("indistinguishable words")?;
            let fork = (t.start, t.fork.test.end);
            if fork >= here {
                continue;
            }
            fork
        };
        for (&s, a) in gap.active.iter().zip(&gap.slots) {
            if !slots.contains(&s) {
                continue;
            }
            let State::Full(id) = a.state else {
                bail!("proposed use without a value");
            };
            if operation(id) >= until {
                ensure!(peer != visit, "unreachable definition at insertion");
                continue;
            }
            ensure!(
                h.shared.references.get(&id).is_some_and(|r| r.slot == s),
                "wrong definition on prefix"
            );
            let x = all.entry(s).or_default();
            x.intervals.insert((until, id));
            if visit == peer {
                ensure!(
                    x.direct.replace((until, id)).is_none(),
                    "duplicate insertion"
                );
            }
        }
    }
    Ok(all)
}

// Read back the two ends of an objection from the independently
// recovered barriers. Compare the whole site and the operation.
// Neither equal dates nor equal indices suffice across visits.
fn issue<'a>(h: &'a Facts<'_>, x: &Interference) -> Result<&'a Site> {
    let Action::Borrow { source, .. } = &h.events[x.issue].action else {
        bail!("no loan at cited operation");
    };
    Ok(&source.token)
}

#[derive(PartialEq, Eq)]
enum Barrier {
    Closed(Slot),
    Moved(Site),
    Replaced(Site),
    Updated(Site),
    Shared(Site),
    Exclusive(Site),
    Activated(Site),
    Reserved(Site),
    Read(Site),
}

fn barrier(h: &Facts<'_>, x: &Interference) -> Result<Option<Barrier>> {
    let Some((loss, _)) = x.conflict else {
        return Ok(None);
    };
    let operand = |i: Id| match h.events[i].action {
        Action::Borrow { source, .. }
        | Action::Load { source, .. }
        | Action::Read { source, .. } => Ok(source.token),
        _ => bail!("no operand for a refusal"),
    };
    let target = |i: Id| {
        h.events[i..]
            .iter()
            .find_map(|e| match e.action {
                Action::DropThrough { target, .. }
                | Action::Store { target, .. }
                | Action::Write { target, .. } => Some(target.token),
                _ => None,
            })
            .context("missing target of replacement")
    };
    Ok(Some(match loss {
        Loss::Close(s) => Barrier::Closed(s),
        Loss::Move(k) => Barrier::Moved(operand(k)?),
        Loss::Replace(k) => Barrier::Replaced(target(k)?),
        Loss::Update(k) => Barrier::Updated(target(k)?),
        Loss::Read(k) => Barrier::Read(operand(k)?),
        Loss::Borrow(k) => Barrier::Exclusive(operand(k)?),
        Loss::SharedBorrow(k) => Barrier::Shared(operand(k)?),
        Loss::Reservation(k) => Barrier::Reserved(operand(k)?),
        Loss::Activation(k) => {
            let Action::Call { path, .. } = h.events[k].action else {
                bail!("no call")
            };
            Barrier::Activated(path)
        }
    }))
}

pub(super) fn verify(file: &File, visits: &mut [Facts<'_>], extra: &[Extra]) -> Result<()> {
    ensure!(visits.len() == extra.len(), "missing requirements");
    let mut arrivals = BTreeMap::<_, Vec<_>>::new();
    for (i, h) in visits.iter().enumerate() {
        for g in &h.gaps {
            arrivals.entry(g.key()).or_default().push((i, h, g));
        }
    }
    let mut refused = BTreeMap::<_, Interference>::new();
    for (line, peers) in arrivals {
        let (_, first, g) = peers[0];
        let slots = g
            .active
            .iter()
            .zip(&g.slots)
            .filter_map(|(&s, a)| match a.state {
                State::Full(id)
                    if (a.read || a.fields.iter().any(|p| p.read))
                        && first.shared.references.contains_key(&id) =>
                {
                    Some(s)
                }
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        for (visit, (h, x)) in visits.iter().zip(extra).enumerate() {
            if slots.is_empty() {
                break;
            }
            for (slot, more) in additional(file, visit, h, &slots, &peers)? {
                let selected = refused
                    .get(&(line, slot))
                    .map(|x| issue(&visits[x.visit], x))
                    .transpose()?;
                if let Some(proof) = x.refusal(h, visit, slot, &more, selected)? {
                    let first = refused.entry((line, slot)).or_insert(proof);
                    if barrier(&visits[first.visit], first)? == barrier(h, &proof)? {
                        first.witnesses |= 1 << visit;
                    }
                }
            }
        }
    }
    for f in visits {
        for g in &mut f.gaps {
            for (&s, a) in g.active.iter().zip(&mut g.slots) {
                if let Some(&x) = refused.get(&((g.first, g.inline), s)) {
                    ensure!(
                        (a.read || a.fields.iter().any(|p| p.read))
                            && a.invalid.is_none()
                            && a.hidden_by.is_none(),
                        "wrong permission before trying to extend"
                    );
                    // A field use also requires a live pointer.
                    // Only a shallow assignment to the root can avoid it.
                    for field in &mut a.fields {
                        field.assign = false;
                        if field.read {
                            field.read = false;
                            field.exclusive = false;
                            field.take = field.take.map(|_| false);
                            field.interference = Some(Box::new(x));
                        }
                    }
                    if !a.read {
                        continue;
                    }
                    a.interference = Some(Box::new(x));
                    a.read = false;
                    a.exclusive = false;
                    a.take = a.take.map(|_| false);
                    a.through = a.through.map(|_| Through {
                        read: false,
                        write: false,
                    });
                }
            }
        }
    }
    Ok(())
}
