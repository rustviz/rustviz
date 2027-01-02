//! Which choices owe ink? Start from the operations and edits of
//! each visit. A subset of walks alone no longer proves nesting.
//! For example one way through a || b also selects the if block.
use super::*;
use history::{End, Label, Turn};

fn inside(arm: &history::Arm, s: Site) -> bool {
    arm.body
        .is_some_and(|b| b.start <= s.start && s.end <= b.end)
}

pub(super) fn within(t: &Turn, s: Site) -> bool {
    inside(&t.fork.arms[t.arm], s)
}

pub(super) fn contains(f: &history::Fork, s: Site) -> bool {
    f.extent == s || f.arms.iter().any(|arm| inside(arm, s))
}

impl Fork {
    pub(in crate::steps::audit::marks::branch) fn contains(&self, s: Site) -> bool {
        contains(&self.syntax, s)
    }
}

// An entry or closing dot can coincide with the cut of an
// operation outside the arm. Use its own written occurrence.
pub(super) fn needed(t: &Turn, h: &Facts<'_>, c: &Contract) -> bool {
    if !matches!(t.fork.arms[0].label, Label::Right(_)) {
        return true;
    }
    let interval = t.start..t.end;
    let operation = |i: &Id| interval.contains(i);
    if c.transfers.keys().any(operation)
        || c.builds.keys().any(operation)
        || c.free.keys().any(operation)
        || h.turns.iter().any(|other| {
            !matches!(other.fork.arms[0].label, Label::Right(_)) && within(t, other.fork.extent)
        })
    {
        return true;
    }
    c.columns.iter().any(|col| {
        col.intervals.iter().any(|g| {
            h.closes.iter().any(|scope| {
                within(t, scope.block)
                    && match g.inline {
                        Some(byte) => scope.block.start < byte && byte < scope.block.end,
                        None => scope.block.first < g.first && g.last <= scope.block.last,
                    }
            })
        }) || col.changes.iter().any(|d| match d.words[0].fact {
            Fact::Release(k) => match h.shared.ends[k].point {
                End::Entry { turn, .. } => {
                    h.turns[turn].fork.test == t.fork.test || within(t, h.turns[turn].fork.extent)
                }
                End::Use(u) => operation(&u.after),
            },
            Fact::End(s) => h
                .closes
                .iter()
                .any(|b| b.slots.contains(&s) && within(t, b.block)),
            _ => operation(&d.order),
        })
    })
}

// At a dispatch which is forced on one arrival, an arm can
// exclude all the visits on which a name was still empty. There
// need not be any dot in that arm. Reconstruct each arriving
// state from the last change and any intervening invalidation.
pub(super) fn incident(m: &Member<'_>, forks: &mut BTreeMap<usize, Fork>) -> Result<()> {
    use history::Loss;
    let correlated: BTreeSet<_> = m
        .visits
        .iter()
        .flat_map(|h| &h.turns)
        .filter(|t| t.determined)
        .map(|t| t.fork.test.start)
        .collect();
    let mut entering = BTreeMap::<_, [lane::Paint; 2]>::new();
    for (i, (h, c)) in m.visits.iter().zip(&m.contracts).enumerate() {
        for t in &h.turns {
            let key = t.fork.test.start;
            if !correlated.contains(&key) {
                continue;
            }
            let Some(fork) = forks.get(&key) else {
                continue;
            };
            ensure!(fork.choices.len() == 2, "non-binary consequence");
            let cut = (t.start, t.fork.test.end);
            for (s, col) in c.columns.iter().take(m.f.bindings.len()).enumerate() {
                if fork.columns.contains(&s) {
                    continue;
                }
                let k = col
                    .changes
                    .partition_point(|d| position(h, &c.release_rank, d).0 < cut);
                let Some(mut access) = col.changes[..k].last().and_then(|d| d.after) else {
                    continue;
                };
                // A lost receipt can have a successor before this
                // choice. Only the reaching installation can expire.
                if let Some((_, _, Some((_, loss)))) = h
                    .installations()
                    .rev()
                    .find(|&(id, slot, _)| slot == s && id < t.start)
                {
                    let when = match loss {
                        Loss::Close(slot) => {
                            let b = h
                                .closes
                                .iter()
                                .find(|b| b.slots.contains(&slot))
                                .context("missing loss at scope exit")?;
                            (b.cut, b.block.end)
                        }
                        Loss::Move(j)
                        | Loss::Borrow(j)
                        | Loss::Activation(j)
                        | Loss::Replace(j)
                        | Loss::SharedBorrow(j)
                        | Loss::Read(j)
                        | Loss::Reservation(j)
                        | Loss::Update(j) => (j, usize::MAX),
                    };
                    if when < cut {
                        access = Access::None;
                    }
                }
                entering.entry((key, s)).or_default()[t.arm].add(1 << i, access)?;
            }
        }
    }
    for ((key, s), [a, b]) in entering {
        if a.access != b.access {
            ensure!(
                a.access.is_some() && b.access.is_some(),
                "partial incoming scope"
            );
            forks.get_mut(&key).unwrap().columns.insert(s);
        }
    }
    Ok(())
}
