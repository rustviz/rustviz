//! A use can prolong an issue that did not supply the current
//! address. Connect it to a conflict even *after* the insertion or
//! on a different arm. A reborrow can also reach its own base.
use super::*;

// To reach the first conflicting operation, the proposed use
// must fill *every* gap between the components of old demand.
// Both kinds of intervals exclude the left endpoint.
struct Obstacle {
    missing: Vec<(Date, Date)>,
    cause: (Loss, usize),
}

#[derive(Clone, Default)]
struct Added {
    // Each reaching definition contributes one prefix. The same
    // written insertion can need two or more such prefixes here.
    until: BTreeMap<Id, Date>,
    here: Option<Id>,
}

impl Added {
    fn reaches(&self, obstacle: &Obstacle) -> bool {
        let holes = &obstacle.missing;
        let mut next = 0;
        for (&birth, &end) in &self.until {
            // The next old hole starts too early for this prefix.
            // A later definition cannot help. Otherwise skip all
            // holes covered through the right end of this prefix.
            if event(birth) > holes[next].0 {
                return false;
            }
            next += holes[next..].partition_point(|&(_, at)| at <= end);
            if next == holes.len() {
                return true;
            }
        }
        false
    }
}

pub(super) struct Checks {
    against: BTreeMap<Id, Obstacle>,
    // Old demands at earlier forks belong to the same prefix.
    parent: Option<usize>,
    spans: BTreeMap<Id, BTreeMap<Id, Date>>,
    supply: Supplies,
}

pub(super) fn required(
    f: &Function,
    h: &History,
    hits: &carriers::Hits,
    intervals: &Intervals,
    supply: Supplies,
    prefix: Option<(usize, &Checks)>,
) -> Check<Checks> {
    let mut spans = prefix.map(|(_, c)| c.spans.clone()).unwrap_or_default();
    let mut against = BTreeMap::new();
    let exits = h
        .closes
        .iter()
        .flat_map(|c| c.slots.iter().map(move |&s| (s, c)))
        .collect::<BTreeMap<_, _>>();
    for (&i, loan) in &h.shared.loans {
        // The result sent to the caller has no local interval
        // to extend by adding a statement.
        if h.shared.returned == Some(i) {
            continue;
        }
        let occupied = spans.entry(i).or_default();
        for s in &intervals[&i] {
            // An open cut precedes both a possible dispatch at the
            // next header and the generation of its first event.
            let end = date(&h.turns, s.until).min((h.events.len(), 0, 0));
            let e = occupied.entry(s.start).or_insert(end);
            *e = (*e).max(end);
        }
        let owner = loan.owner;
        if owner >= f.bindings.len()
            || h.shared.suspended.contains_key(&i)
            || (i < h.first() && f.bindings[owner].scope != f.body.block)
        {
            continue;
        }

        let (right, cause) = if let Some(&(k, loss)) = hits.get(&i) {
            if k < h.first() {
                continue;
            }
            let dot = if let Loss::Update(d) = loss { d } else { k };
            (event(k), (loss, h.events[dot].row))
        } else if !f.bindings[owner].ty.is_reference() {
            if !exits.contains_key(&owner) && h.piece.as_ref().is_some_and(|p| p.to.is_some()) {
                continue;
            }
            let close = exits.get(&owner).ok_or(Error::Carrier)?;
            (
                (close.cut, close.block.last, close.block.end),
                (Loss::Close(owner), h.closing_token(close.block).last),
            )
        } else {
            // Retirement of a pointer ends the restriction on
            // its dereference. It does not invalidate the object.
            continue;
        };
        let mut covered = event(i);
        if right <= covered {
            return Err(Error::Carrier);
        }
        let mut missing = vec![];
        for (&left, &until) in occupied.iter() {
            let start = event(left);
            if start >= right || covered >= right {
                break;
            }
            if start > covered {
                missing.push((covered, start));
            }
            covered = covered.max(until);
        }
        if covered < right {
            missing.push((covered, right));
        }
        if missing.is_empty() {
            return Err(Error::Carrier);
        }
        against.insert(i, Obstacle { missing, cause });
    }
    if h.piece.as_ref().is_none_or(|p| p.to.is_none()) {
        spans.clear();
    }
    Ok(Checks {
        against,
        supply,
        parent: prefix.map(|(i, _)| i),
        spans,
    })
}

type Key = (Position, Slot);

impl Checks {
    fn obstruction(
        &self,
        h: &History,
        visit: usize,
        slot: Slot,
        added: &Added,
        selected: Option<Example>,
    ) -> Check<Option<Interference>> {
        for &issue in self.supply.get(&slot).into_iter().flatten() {
            let Borrow {
                source,
                access,
                receipt,
            } = h.events[issue].action
            else {
                return Err(Error::Carrier);
            };
            if selected.is_some_and(|e| e.issue != source.token.start) {
                continue;
            }
            let conflict = self
                .against
                .get(&issue)
                .filter(|x| added.reaches(x))
                .map(|x| x.cause);
            if conflict.is_none() {
                // Only this installation can meet a returning
                // loan of its own base. Writing the binding kills
                // the restriction on its previous dereference.
                if added.here != Some(receipt)
                    || source.slot != slot
                    || event(issue) >= added.until[&receipt]
                {
                    continue;
                }
                if !access.through || access.kind != BorrowKind::Mutable || receipt >= issue {
                    return Err(Error::Carrier);
                }
            }
            return Ok(Some(Interference {
                visit,
                witnesses: 1 << visit,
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

// Endpoint of the added demand seen from one row. A use beyond a
// suspension contributes only up to the boundary on this row.
#[derive(Clone, Copy)]
struct Point {
    key: Key,
    birth: Id,
    until: Date,
    here: bool,
}

fn points(paths: &Paths<History>) -> Check<Vec<Vec<Point>>> {
    let mut rows = Vec::new();
    let mut need = vec![BTreeSet::new(); paths.entries().len()];
    for (entry, (tree, _)) in paths.entries().enumerate() {
        for p in tree {
            let h = &p.value;
            let mut row = vec![];
            for g in &h.gaps {
                for (&s, a) in g.active.iter().zip(&g.slots) {
                    if let State::Full(k) = a.state {
                        if a.read && h.shared.references.contains_key(&k) {
                            let key = (g.key(), s);
                            row.push(Point {
                                key,
                                birth: k,
                                until: insertion(g),
                                here: true,
                            });
                            if k < h.first() {
                                need[entry].insert(key);
                            }
                        }
                    }
                }
            }
            rows.push(row);
        }
    }
    // Carry a proposed use back through every piece without a
    // definition. An empty cycle cannot make an insertion reachable.
    loop {
        let mut changed = false;
        for (entry, (tree, exits)) in paths.entries().enumerate() {
            for (path, to) in tree.iter().zip(exits) {
                let Some(to) = *to else { continue };
                let h = &path.value;
                for key in need[to].clone() {
                    let State::Full(k) = h.exit[key.1] else {
                        return Err(Error::Carrier);
                    };
                    if k < h.first() {
                        changed |= need[entry].insert(key);
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    for ((p, to), row) in paths
        .entries()
        .flat_map(|(tree, exits)| tree.iter().zip(exits))
        .zip(&mut rows)
    {
        let Some(to) = *to else { continue };
        let h = &p.value;
        for &key in &need[to] {
            let State::Full(birth) = h.exit[key.1] else {
                return Err(Error::Carrier);
            };
            row.push(Point {
                key,
                birth,
                until: (h.events.len(), usize::MAX - 1, usize::MAX),
                here: false,
            });
        }
    }
    Ok(rows)
}

type Dispatches = BTreeMap<Vec<usize>, BTreeSet<(Key, Id)>>;

// A use after a new installation cannot contribute to the incoming
// value of an earlier dispatch.
fn continuations(paths: &Paths<History>, rows: &[Vec<Point>]) -> Dispatches {
    let mut at = Dispatches::new();
    for ((entry, path), row) in paths
        .entries()
        .enumerate()
        .flat_map(|(n, (tree, _))| tree.iter().map(move |p| (n, p)))
        .zip(rows)
    {
        let h = &path.value;
        let mut prefix = vec![entry];
        for (turn, t) in h.turns.iter().enumerate() {
            let set = at.entry(prefix.clone()).or_default();
            prefix.push(t.arm);
            for p in row {
                if p.birth < t.start && p.until > entrance(&h.turns, turn) {
                    set.insert((p.key, p.birth));
                }
            }
        }
    }
    at
}

impl Added {
    fn extend(&mut self, birth: Id, end: Date) {
        let date = self.until.entry(birth).or_insert(end);
        *date = (*date).max(end);
    }
}

pub(super) fn check(paths: &mut Paths<History>, checks: &[Checks]) -> Check<()> {
    let rows = points(paths)?;
    let edges = continuations(paths, &rows);
    let mut earlier = Vec::<BTreeMap<Key, Added>>::new();
    let mut refused = BTreeMap::<Key, (Example, Interference)>::new();
    let indexed = paths
        .entries()
        .enumerate()
        .flat_map(|(n, (tree, _))| tree.iter().map(move |p| (n, p)));
    for (visit, ((entry, path), facts)) in indexed.zip(checks).enumerate() {
        let h = &path.value;
        let mut dates = facts.parent.map(|v| earlier[v].clone()).unwrap_or_default();
        for d in dates.values_mut() {
            d.here = None;
        }
        let mut prefix = vec![entry];
        for (turn, t) in h.turns.iter().enumerate() {
            for &(key, birth) in &edges[&prefix] {
                dates
                    .entry(key)
                    .or_default()
                    .extend(birth, entrance(&h.turns, turn));
            }
            prefix.push(t.arm);
        }
        for p in &rows[visit] {
            let d = dates.entry(p.key).or_default();
            d.extend(p.birth, p.until);
            if p.here {
                d.here = Some(p.birth);
            }
        }
        for (&key, added) in &dates {
            // At a later definition the earlier prefix has ended.
            // This also establishes that a hole crossing the gap
            // between two prefixes cannot be supplied piecemeal.
            let mut previous = None;
            for (&d, &e) in &added.until {
                if event(d) >= e || previous.is_some_and(|x| x >= event(d)) {
                    return Err(Error::Carrier);
                }
                previous = Some(e);
            }
            // Select the least witness, then finish its column.
            let selected = refused.get(&key).map(|&(e, _)| e);
            if let Some(hit) = facts.obstruction(h, visit, key.1, added, selected)? {
                let pair = h.example(&hit).ok_or(Error::Carrier)?;
                let (example, proof) = refused.entry(key).or_insert((pair, hit));
                if *example == pair {
                    proof.witnesses |= hit.witnesses;
                }
            }
        }
        if h.piece.is_some() {
            earlier.push(dates);
        }
    }
    for h in paths.values_mut() {
        for g in &mut h.gaps {
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                if let Some(&(_, hit)) = refused.get(&((g.first, g.inline), slot)) {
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
