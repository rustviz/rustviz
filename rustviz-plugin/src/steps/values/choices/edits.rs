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

#[derive(Default)]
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
        let (right, cause) = if let Some(&(k, loss)) = hits.get(&i) {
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
        let mut covered = date(&h.turns, end.requirement());
        if right <= covered {
            return Err(Error::Carrier);
        }
        let mut missing = vec![];
        for span in &intervals[&i] {
            let start = event(span.start);
            if start >= right || covered >= right {
                break;
            }
            if start > covered {
                missing.push((covered, start));
            }
            covered = covered.max(date(&h.turns, span.until));
        }
        if covered < right {
            missing.push((covered, right));
        }
        if missing.is_empty() {
            return Err(Error::Carrier);
        }
        against.insert(i, Obstacle { missing, cause });
    }
    Ok(Checks { against, supply })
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
                ..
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

// Insert each proposed use into the continuation sets of its
// reaching definition. A use after a new installation cannot
// contribute to the incoming value of an earlier dispatch.
// Selecting a field can require the same grants even when borrowing
// the entire referent is ruled out by a loan of a different field.
fn uses_pointer(a: &Answer) -> bool {
    a.read || a.fields.iter().any(|field| field.read)
}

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
                .filter(|g| insertion(g) > entrance(&h.turns, turn))
            {
                for (&slot, a) in g.active.iter().zip(&g.slots) {
                    if let State::Full(k) = a.state {
                        if uses_pointer(a) && k < t.start && h.shared.references.contains_key(&k) {
                            set.insert(((g.key(), slot), k));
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
    let mut refused = BTreeMap::<Key, (Example, Interference)>::new();
    for (visit, (path, facts)) in paths.iter().zip(checks).enumerate() {
        let h = &path.value;
        if facts.supply.is_empty() {
            continue;
        }
        let mut dates = BTreeMap::<Key, Added>::new();
        let mut prefix = vec![];
        for (turn, t) in h.turns.iter().enumerate() {
            for &(key, birth) in &edges[&prefix] {
                dates
                    .entry(key)
                    .or_default()
                    .until
                    .insert(birth, entrance(&h.turns, turn));
            }
            prefix.push(t.arm);
        }
        for g in &h.gaps {
            for (&slot, a) in g.active.iter().zip(&g.slots) {
                if let State::Full(k) = a.state {
                    if uses_pointer(a) && h.shared.references.contains_key(&k) {
                        let d = dates.entry((g.key(), slot)).or_default();
                        d.until.insert(k, insertion(g));
                        d.here = Some(k);
                    }
                }
            }
        }
        for (key, added) in dates {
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
            if let Some(hit) = facts.obstruction(h, visit, key.1, &added, selected)? {
                let pair = h.example(&hit).ok_or(Error::Carrier)?;
                let (example, proof) = refused.entry(key).or_insert((pair, hit));
                if *example == pair {
                    proof.witnesses |= hit.witnesses;
                }
            }
        }
    }
    for h in paths.values_mut() {
        for g in &mut h.gaps {
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                if let Some(&(_, hit)) = refused.get(&((g.first, g.inline), slot)) {
                    let obstruct = |answer: &mut Answer| {
                        if answer.read {
                            answer.interference = Some(Box::new(hit));
                            answer.read = false;
                            answer.exclusive = false;
                            answer.take = answer.take.map(|_| false);
                            answer.through = answer.through.map(|_| Through {
                                read: false,
                                write: false,
                            });
                        }
                    };
                    obstruct(a);
                    // The shallow replacement of the pointer still
                    // works. A store to a field needs a valid pointer.
                    for field in &mut a.fields {
                        obstruct(field);
                        field.assign = false;
                    }
                }
            }
        }
    }
    Ok(())
}
