//! A use can prolong an issue that did not supply the current
//! address. Connect it to a conflict even *after* the insertion or
//! on a different arm. A reborrow can also reach its own base.
use super::*;

#[derive(Clone, Copy)]
struct Obstacle {
    // The added interval (definition, use] must cover the first
    // missing point after 'left' through the last one at 'right'.
    left: Date,
    right: Date,
    cause: (Loss, usize),
}

pub(super) struct Checks {
    against: BTreeMap<Id, Obstacle>,
    supply: Supplies,
}

pub(super) fn required(
    f: &Function,
    h: &History,
    hits: &carriers::Hits,
    intervals: &Intervals,
    supply: Supplies,
) -> Check<Checks> {
    let mut against = BTreeMap::new();
    let exits = h
        .closes
        .iter()
        .flat_map(|c| c.slots.iter().map(move |&s| (s, c)))
        .collect::<BTreeMap<_, _>>();
    for end in &h.shared.ends {
        let i = end.issue;
        let owner = h.shared.loans[&i].owner;
        // Temporary arguments have no name to use at a gap.
        if owner >= f.bindings.len() {
            continue;
        }
        let (mut right, cause) = if let Some(&(k, loss)) = hits.get(&i) {
            let dot = if let Loss::Update(d) = loss { d } else { k };
            (event(k), (loss, h.events[dot].row))
        } else if !f.bindings[owner].ty.is_reference() {
            let close = exits.get(&owner).ok_or(Error::Carrier)?;
            (
                (close.cut, close.block.last, close.block.end),
                (Loss::Close(owner), close.block.last),
            )
        } else {
            // Retirement of a pointer ends the restriction on
            // its dereference. It does not invalidate the object.
            continue;
        };
        // The last connected run ending at the obstacle may have
        // many holders. Its open left endpoint is the last hole.
        for span in intervals[&i].iter().rev() {
            if event(span.start) < right && right <= date(&h.turns, span.until) {
                right = event(span.start);
            }
        }
        let left = date(&h.turns, end.requirement());
        if right <= left {
            return Err(Error::Carrier);
        }
        against.insert(i, Obstacle { left, right, cause });
    }
    Ok(Checks { against, supply })
}

type Key = (usize, Slot);

impl Checks {
    fn obstruction(
        &self,
        h: &History,
        visit: usize,
        slot: Slot,
        birth: Id,
        until: Date,
        here: bool,
    ) -> Check<Option<Interference>> {
        for &issue in self.supply.get(&slot).into_iter().flatten() {
            let Borrow { source, access, .. } = h.events[issue].action else {
                return Err(Error::Carrier);
            };
            let conflict = self
                .against
                .get(&issue)
                .filter(|x| event(birth) <= x.left && x.right <= until)
                .map(|x| x.cause);
            if conflict.is_none() {
                // The new statement itself accesses the slot. If
                // the issue flows back into the lifetime of its
                // own base, the new demand covers that issue up
                // to and including this access.
                if !here || source.slot != slot || event(issue) >= until {
                    continue;
                }
                if !access.through || access.kind != BorrowKind::Mutable || birth >= issue {
                    return Err(Error::Carrier);
                }
            }
            return Ok(Some(Interference {
                visit,
                issue,
                owner: source.slot,
                through: access.through,
                from: h.events[issue].row,
                conflict,
            }));
        }
        Ok(None)
    }
}

// Insert each proposed use into the continuation sets of its
// reaching definition. A use after a new installation cannot
// contribute to the incoming value of an earlier dispatch.
fn continuations(paths: &Paths<History>) -> BTreeMap<Vec<usize>, BTreeSet<(Key, Id)>> {
    let mut at = BTreeMap::<_, BTreeSet<_>>::new();
    for path in paths.iter() {
        let h = &path.value;
        let mut prefix = Vec::new();
        for (turn, t) in h.turns.iter().enumerate() {
            let set = at.entry(prefix.clone()).or_default();
            prefix.push(t.arm);
            for g in h
                .gaps
                .iter()
                .filter(|g| (g.cut, g.first, 0) > entrance(&h.turns, turn))
            {
                for (&slot, a) in g.active.iter().zip(&g.slots) {
                    if let State::Full(k) = a.state {
                        if a.read && k < t.start && h.shared.references.contains_key(&k) {
                            set.insert(((g.first, slot), k));
                        }
                    }
                }
            }
        }
    }
    at
}

pub(super) fn check(paths: &mut Paths<History>, checks: &[Checks]) -> Check<()> {
    let edges = continuations(paths);
    let mut refused = BTreeMap::new();
    for (visit, (path, facts)) in paths.iter().zip(checks).enumerate() {
        let h = &path.value;
        if facts.supply.is_empty() {
            continue;
        }
        let mut dates = BTreeMap::new();
        let mut prefix = vec![];
        for (turn, t) in h.turns.iter().enumerate() {
            for &(key, birth) in &edges[&prefix] {
                dates.insert(key, (birth, entrance(&h.turns, turn), false));
            }
            prefix.push(t.arm);
        }
        for g in &h.gaps {
            for (&slot, a) in g.active.iter().zip(&g.slots) {
                if let State::Full(k) = a.state {
                    if a.read && h.shared.references.contains_key(&k) {
                        dates.insert((g.first, slot), (k, (g.cut, g.first, 0), true));
                    }
                }
            }
        }
        for (key, (birth, until, here)) in dates {
            if refused.contains_key(&key) {
                continue;
            }
            if let Some(hit) = facts.obstruction(h, visit, key.1, birth, until, here)? {
                refused.insert(key, hit);
            }
        }
    }
    for h in paths.values_mut() {
        for g in &mut h.gaps {
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                if let Some(&hit) = refused.get(&(g.first, slot)) {
                    a.interference = Some(Box::new(hit));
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
