//! An inserted tag test is an operation of the compiler body.
//! Its observation consists of the raw trails, *including* the
//! alternatives inconsistent with this receipt. Recover the public
//! bill using the tested and transferred values of this visit.
use super::*;
use history::{Action::*, Constructor, Family, Ladder, Parts, Payment, Turn};

enum Evidence<'a> {
    Built(usize),
    Test(&'a Turn),
}

impl Evidence<'_> {
    fn permits(&self, n: usize) -> bool {
        match self {
            Evidence::Built(i) => *i == n,
            Evidence::Test(t) => {
                let key = |j: usize| match t.fork.arms[j].label {
                    Label::Let {
                        selector: Selector::Variant(i),
                        ..
                    }
                    | Label::Case {
                        selector: Selector::Variant(i),
                        ..
                    } => Some(i),
                    _ => None,
                };
                if let Some(i) = key(t.arm) {
                    return i == n;
                }
                !(0..t.fork.arms.len()).any(|j| key(j) == Some(n))
            }
        }
    }
}

impl Basis<'_> {
    pub(super) fn variants(
        &self,
        peers: &[Basis<'_>],
        turns: &[Turn],
        children: &[Vec<members::Child>],
        parts: &mut Parts,
    ) -> Result<()> {
        if self.tables.is_empty() {
            return Ok(());
        }
        let mut tracked = BTreeSet::new();
        for e in peers.iter().flat_map(|v| v.events) {
            if let Read {
                source,
                field: Some(m),
                mode: Mode::Move,
                ..
            } = &e.action
            {
                tracked.insert((source.slot, *m.path.first().context("empty projection")?));
            }
        }
        // Synchronize mutable observations and copies with their
        // actual inputs. The new holder gets the evidence at the
        // time of transfer, even if the old place changes later.
        let mut witnesses = vec![];
        let mut observed = BTreeMap::new();
        let mut payments = BTreeMap::new();
        for (k, e) in self.events.iter().enumerate() {
            match &e.action {
                Build {
                    shape:
                        history::Shape {
                            constructor: Constructor::Variant { index, .. },
                            ..
                        },
                    ..
                } => {
                    observed.insert(k, witnesses.len());
                    witnesses.push(Evidence::Built(*index));
                }
                Read {
                    mode: Mode::Discriminant,
                    receipt,
                    ..
                } => {
                    let test = turns
                        .iter()
                        .find(|t| t.input == Input::From(k))
                        .context("unread tag")?;
                    observed.insert(*receipt, witnesses.len());
                    witnesses.push(Evidence::Test(test));
                }
                Read {
                    field: None,
                    receipt: i,
                    ..
                }
                | Save {
                    input: Input::From(i),
                    ..
                }
                | Write {
                    input: Input::From(i),
                    ..
                } => {
                    if let Some(&earlier) = observed.get(i) {
                        observed.insert(k, earlier);
                    }
                }
                Borrow {
                    field: None,
                    receipt,
                    access,
                    ..
                } if access.kind != BorrowKind::Shared => {
                    observed.remove(receipt);
                }
                Drop {
                    value,
                    cause: Cause::Replace(s) | Cause::Exit(s),
                } => {
                    ensure!(
                        payments.insert(*value, (*s, k)).is_none(),
                        "two destructions of one installation"
                    )
                }
                _ => (),
            }
        }
        for (&value, table) in self.tables {
            let slot = match self
                .events
                .get(value)
                .context("missing owner of private test")?
                .action
            {
                Enter { slot }
                | Write {
                    target: written::Place { slot, .. },
                    ..
                } => slot,
                _ => bail!("private test on a non-installation"),
            };
            let b = &self.f.bindings[slot];
            let tree = b.owned();
            ensure!(
                tree.sum()
                    && drops(&b.ty)
                    && behaviour(&b.ty) != Behaviour::Destructor
                    && tree.iter().filter(|m| m.transfer.is_none()).count() == table.len(),
                "wrong private tag table"
            );
            let end = self
                .events
                .iter()
                .enumerate()
                .skip(value + 1)
                .find_map(|(i, e)| {
                    matches!(e.action,Write{target,..} if target.slot==slot).then_some(i)
                })
                .unwrap_or(self.events.len());
            ensure!(!self.events[value+1..end].iter().any(|e|matches!(e.action,Read{source,mode:Mode::Move,field:None,..} if source.slot==slot)),
                    "private test after a whole move");
            let fallback = tree
                .iter()
                .any(|m| m.drops() && !tracked.contains(&(slot, m.path[0])));
            let mut answers = Ladder::default();
            for (n, trail) in table.iter().enumerate() {
                let whole = fallback && !tracked.contains(&(slot, n));
                ensure!(whole == trail.is_none(), "wrong common fallback");
                let eligible = observed
                    .get(&value)
                    .is_none_or(|&i| witnesses[i].permits(n));
                let entry = if let Some(paths) = trail {
                    let mut next = 0;
                    let mut leaves = vec![];
                    for path in paths {
                        ensure!(
                            path.first() == Some(&n) && tracked.contains(&(slot, n)),
                            "field of unrelated case"
                        );
                        let pos = tree
                            .iter()
                            .position(|m| m.path == *path)
                            .context("unowned drop")?;
                        ensure!(
                            pos >= next && tree[pos].drops(),
                            "unordered field destruction"
                        );
                        let start = leaves.len();
                        next = pos;
                        while next < tree.len() && tree[next].path.starts_with(path) {
                            if unit(b, next) {
                                if eligible {
                                    ensure!(
                                        children[slot][next].before(end)? == State::Full(value),
                                        "missing paid field"
                                    )
                                }
                                leaves.push(next);
                            }
                            next += 1;
                        }
                        ensure!(leaves.len() > start, "empty covering drop");
                    }
                    Payment::Fields(leaves)
                } else {
                    Payment::Whole
                };
                if eligible {
                    answers.0.insert(n, entry);
                }
            }
            let paid = payments.get(&value);
            ensure!(
                !answers.0.is_empty()
                    && answers.0.values().any(Payment::retained) == paid.is_some()
                    && paid.is_none_or(|&(s, i)| s == slot && value < i && i < end),
                "wrong private destruction"
            );
            parts.ladders.insert(value, answers);
        }
        Ok(())
    }
}

// The checks above recover all charges from the actual instructions.
// Independently check *absence*. An available field under an active
// downcast can go unpaid only if a proper, tracked place was dead on
// every prefix of this particular destruction site.
struct Arrival<'a> {
    effects: &'a [history::Event],
    offset: Id,
    turns: &'a [Turn],
    bills: &'a Ladder,
}

impl Arrival<'_> {
    // Work backwards to the last operation affecting this one
    // path. A whole installation at the start set every bit.
    fn possible(&self, slot: Slot, path: &[usize]) -> Result<bool> {
        for (i, e) in self.effects.iter().enumerate().rev() {
            match &e.action {
                Read {
                    source,
                    mode: Mode::Discriminant,
                    ..
                } if source.slot == slot => {
                    let turn = self
                        .turns
                        .iter()
                        .find(|t| t.input == Input::From(i + self.offset))
                        .context("missing discriminant edge")?;
                    if !Evidence::Test(turn).permits(path[0]) {
                        return Ok(false);
                    }
                }
                Read {
                    source,
                    field: Some(field),
                    mode: Mode::Move,
                    ..
                } if source.slot == slot && path.starts_with(&field.path) => return Ok(false),
                Borrow {
                    source,
                    access,
                    field,
                    ..
                } if source.slot == slot
                    && !access.through
                    && access.kind != BorrowKind::Shared
                    && field.as_ref().is_none_or(|f| path.starts_with(&f.path)) =>
                {
                    return Ok(true)
                }
                _ => (),
            }
        }
        Ok(true)
    }

    fn remaining(&self, slot: Slot, path: &[usize]) -> bool {
        !self.effects.iter().any(|e| {
            matches!(&e.action,Read{source,mode: Mode::Move,field:Some(f),..}
            if source.slot==slot && path.starts_with(&f.path))
        })
    }
}

// Only the outermost destructor on a path can be paid by
// this ladder. Other leaves are ordinary obligations as before.
fn unit(b: &written::Binding, i: usize) -> bool {
    let m = &b.members[i];
    m.drops()
        && boundary(b, i).is_none()
        && (m.destructor()
            || b.members
                .get(i + 1)
                .is_none_or(|c| !c.path.starts_with(&m.path)))
}

pub(super) fn coverage(visits: &[Facts<'_>]) -> Result<()> {
    if visits.iter().all(|v| v.parts.ladders.is_empty()) {
        return Ok(());
    }
    let mut sites = BTreeMap::<(Slot, Option<usize>), Vec<Arrival<'_>>>::new();
    let mut tracked = BTreeSet::new();
    for v in visits {
        for e in v.events {
            if let Read {
                source,
                field: Some(m),
                mode: Mode::Move,
                ..
            } = &e.action
            {
                let tree = v.f.bindings[source.slot].owned();
                if !tree.sum() {
                    continue;
                }
                for n in 2..=m.path.len() {
                    let field = &m.path[..n];
                    let i = tree.index_of(field).context("unknown tracked field")?;
                    if tree[i].drops() {
                        tracked.insert((source.slot, field));
                    }
                }
            }
        }
        for (&receipt, bills) in &v.parts.ladders {
            let slot = match v.events[receipt].action {
                Enter { slot }
                | Write {
                    target: written::Place { slot, .. },
                    ..
                } => slot,
                _ => bail!("missing enum installation"),
            };
            let offset = receipt + 1;
            let tail = &v.events[offset..];
            let replacement = tail.iter().enumerate().find_map(|(i, e)| match e.action {
                Write { target, .. } if target.slot == slot => Some((i, target.token.start)),
                _ => None,
            });
            sites
                .entry((slot, replacement.map(|(_, site)| site)))
                .or_default()
                .push(Arrival {
                    effects: &tail[..replacement.map_or(tail.len(), |(i, _)| i)],
                    offset,
                    turns: &v.turns,
                    bills,
                });
        }
    }
    for ((slot, _), arrivals) in sites {
        let tree = visits[0].f.bindings[slot].owned();
        for (leaf, m) in tree.iter().enumerate() {
            if !unit(&visits[0].f.bindings[slot], leaf) {
                continue;
            }
            // The enum itself guards a field with no ordinary
            // tracked prefix. A downcast has no flag of its own.
            let mut possible = true;
            if let Some(holder) = (2..=m.path.len())
                .rev()
                .map(|n| &m.path[..n])
                .find(|&p| tracked.contains(&(slot, p)))
            {
                possible = false;
                for arrival in &arrivals {
                    if arrival.possible(slot, holder)? {
                        possible = true;
                        break;
                    }
                }
            }
            for arrival in &arrivals {
                if let Some(Payment::Fields(fields)) = arrival.bills.0.get(&m.path[0]) {
                    ensure!(
                        fields.binary_search(&leaf).is_ok()
                            == (possible && arrival.remaining(slot, &m.path)),
                        "missing or extra field in private ladder"
                    );
                }
            }
        }
    }
    Ok(())
}
