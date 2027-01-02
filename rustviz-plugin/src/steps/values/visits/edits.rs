//! Follow the proposed move from the function entry. The extra
//! statement recurs at its spelling. The first missing input on
//! each continuation ends that walk. The instruction checker works
//! back from failures in the edited MIR graph instead.
use super::*;
use crate::steps::loops::{Arrival as When, Demand as Need, Failure, Leg};

#[derive(Clone)]
struct Loss {
    source: Need,
    when: When,
    route: Vec<Leg>,
}

fn failures(
    paths: &Paths<History>,
    test: Option<Site>,
    before: usize,
    slot: Slot,
) -> Check<BTreeSet<Failure>> {
    let entries = paths.entries().collect::<Vec<_>>();
    let mut pending = VecDeque::from([(0, None::<Loss>)]);
    let mut seen = BTreeSet::new();
    let mut failed = BTreeSet::new();
    while let Some((index, input)) = pending.pop_front() {
        let key = input.as_ref().map(|v| (v.source, v.when));
        if !seen.insert((index, key)) {
            continue;
        }
        let &(tree, next) = entries.get(index).ok_or(Error::Choices)?;
        'word: for (path, &to) in tree.iter().zip(next) {
            let h = &path.value;
            let p = h.piece.as_ref().ok_or(Error::Choices)?;
            let when = if p.back { When::Again } else { When::Entry };
            let mut loss = input.clone();
            let consume = |old: &mut Option<Loss>, needed, failed: &mut BTreeSet<_>| {
                if let Some(v) = old.take() {
                    failed.insert(Failure {
                        lost: v.source,
                        on: v.when,
                        route: v.route,
                        needed,
                        when,
                    });
                    return false;
                }
                *old = Some(Loss {
                    source: needed,
                    when,
                    route: vec![],
                });
                true
            };
            let insert = p.cuts.iter().find(|g| g.before == before);
            for k in h.first()..=h.events.len() {
                if let Some(v) = &mut loss {
                    if let Some(t) = h
                        .turns
                        .first()
                        .filter(|t| Some(t.fork.test) == test && t.start == k)
                    {
                        v.route
                            .push(if t.arm == 0 { Leg::Enter } else { Leg::Leave });
                    }
                }
                if insert.is_some_and(|g| g.gap.cut == k)
                    && !consume(&mut loss, Need::Edit, &mut failed)
                {
                    continue 'word;
                }
                let Some(e) = h.events.get(k) else { break };
                match e.action {
                    Enter { slot: s } | Empty { slot: s } if s == slot => loss = None,
                    Write { target, .. } if target.slot == slot => loss = None,
                    Read {
                        source, ref mode, ..
                    } if source.slot == slot => {
                        if !consume(&mut loss, Need::Written(source.token.start), &mut failed) {
                            continue 'word;
                        }
                        if *mode != Mode::Move {
                            loss = None
                        }
                    }
                    Borrow { source, .. }
                    | Load { source, .. }
                    | Store { target: source, .. }
                    | DropThrough { target: source, .. }
                        if source.slot == slot && loss.is_some() =>
                    {
                        consume(&mut loss, Need::Written(source.token.start), &mut failed);
                        continue 'word;
                    }
                    _ => (),
                }
            }
            if let Some(next) = to {
                if let Some(v) = &mut loss {
                    v.route.push(if p.from == p.to {
                        Leg::Back
                    } else {
                        Leg::Entry
                    });
                }
                pending.push_back((next, loss));
            }
        }
    }
    Ok(crate::steps::loops::witnesses(failed))
}

pub(super) fn resolve(f: &Function, paths: &mut Paths<History>) -> Check<()> {
    // A fixed binding has room for one installation in its storage
    // lifetime. The prologue can reach every written store beyond
    // the header. An insertion in the body can also reach itself.
    // A body-local declaration starts fresh on the way back.
    let beyond: BTreeSet<_> = paths
        .entries()
        .skip(1)
        .flat_map(|(tree, _)| tree)
        .flat_map(|p| &p.value.events[p.value.first()..])
        .filter_map(|e| match e.action {
            Write { target, .. } => Some(target.slot),
            _ => None,
        })
        .collect();
    let mut queries = BTreeMap::new();
    for word in paths.iter() {
        let p = word.value.piece.as_ref().ok_or(Error::Choices)?;
        for b in &p.cuts {
            for (&slot, a) in b.gap.active.iter().zip(&b.gap.slots) {
                if a.take.is_some() && a.hidden_by.is_none() {
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        queries.entry((b.before, slot))
                    {
                        entry.insert(failures(
                            paths,
                            f.iteration.as_ref().and_then(|s| s.test),
                            b.before,
                            slot,
                        )?);
                    }
                }
            }
        }
    }
    for h in paths.values_mut() {
        let p = h.piece.as_mut().ok_or(Error::Choices)?;
        for b in &mut p.cuts {
            for (&slot, a) in b.gap.active.iter().zip(&mut b.gap.slots) {
                if a.hidden_by.is_some() {
                    continue;
                }
                let binding = &f.bindings[slot];
                if p.to.is_some()
                    && !binding.mutable
                    && binding.scope == f.body.block
                    && (p.from.is_some() || beyond.contains(&slot))
                {
                    a.assign = false;
                }
                if let Some(take) = &mut a.take {
                    let reasons = &queries[&(b.before, slot)];
                    if !*take
                        && reasons.is_empty()
                        && matches!(a.state, State::Full(_))
                        && a.demands.is_empty()
                        && a.invalid.is_none()
                    {
                        return Err(Error::Choices);
                    }
                    if !reasons.is_empty() {
                        *take = false;
                        b.failures.insert(slot, reasons.iter().cloned().collect());
                    }
                }
            }
        }
        for g in &mut h.gaps {
            let b = p
                .cuts
                .iter()
                .find(|b| b.gap.first <= g.first && g.last <= b.gap.last)
                .ok_or(Error::Choices)?;
            if b.gap.cut != g.cut || b.gap.active != g.active {
                return Err(Error::Choices);
            }
            for (a, answer) in g.slots.iter_mut().zip(&b.gap.slots) {
                a.take = answer.take;
                a.assign = answer.assign;
            }
        }
    }
    Ok(())
}
