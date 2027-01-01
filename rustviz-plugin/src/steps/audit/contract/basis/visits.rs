//! Recover the paid interval and demands from the compiler operations.
//! In particular the list of permissions never determines their domain.
use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Part {
    pub first: usize,
    pub entry: usize,
    pub to: Option<usize>,
}

pub(in crate::steps::audit) struct Boundary {
    pub before: usize,
    pub gap: Gap,
    pub needs: BTreeMap<Slot, Use>,
}

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub(in crate::steps::audit) enum Use {
    Read { token: Site, later: bool },
    Insertion,
}

// Find the first witness of each entry in discovery order. A paid
// occurrence can have the same byte position as an earlier supplier.
// Equality of the entire witness, including its dates, is required.
pub(super) fn parts(f: &Function, proofs: &Paths<Proof>) -> Result<Vec<Part>> {
    let Some(s) = &f.iteration else {
        ensure!(
            proofs.entries().len() == 1 && proofs.iter().all(|p| p.value.observed.piece.is_none()),
            "truncated ordinary visit"
        );
        return Ok(vec![Part::default(); proofs.len()]);
    };
    let mut parents: Vec<Option<&Proof>> = vec![None];
    let mut result = vec![];
    for (entry, (words, edges)) in proofs.entries().enumerate() {
        let parent = *parents.get(entry).context("unreachable test")?;
        let first = parent.map_or(0, |p| p.observed.events.len());
        let later = parent.is_some_and(|p| !p.observed.turns.is_empty());
        for (word, &to) in words.iter().zip(edges) {
            let current = &word.value;
            let h = &current.observed;
            let p = h.piece.as_ref().context("missing loop boundary")?;
            let repeat = if entry == 0 {
                ensure!(word.via.is_empty(), "test in prologue");
                true
            } else {
                let [c] = &word.via[..] else {
                    bail!("missing test")
                };
                ensure!(c.test == s.test && c.arity == 2, "wrong test");
                c.arm == 0
            };
            ensure!(
                p.from == parent.map(|_| s.keyword)
                    && p.first == first
                    && p.back == later
                    && p.to == repeat.then_some(s.keyword)
                    && to.is_some() == repeat,
                "wrong source, payment or continuation"
            );
            if let Some(prefix) = parent {
                ensure!(
                    h.events.starts_with(&prefix.observed.events)
                        && current.positions.starts_with(&prefix.positions),
                    "changed incoming witness"
                );
            }
            if let Some(target) = to {
                ensure!(
                    target <= parents.len() && target != 0,
                    "wrong discovery order"
                );
                if target == parents.len() {
                    parents.push(Some(current));
                }
            }
            result.push(Part { entry, first, to });
        }
    }
    ensure!(parents.len() == proofs.entries().len(), "missing entry");
    Ok(result)
}

// Look for *the next need*, independently of simulating a missing
// value in the edited program. A replacement or close cuts the search.
// A second encounter with the insertion is a need in its own right.
fn required(facts: &[Facts<'_>], parts: &[Part], before: usize, slot: Slot) -> Result<Option<Use>> {
    let mut pending = Vec::new();
    for (i, h) in facts.iter().enumerate() {
        if let Some(b) = h.boundaries.iter().find(|b| b.before == before) {
            pending.push((i, b.gap.cut, false, true));
        }
    }
    let mut seen = BTreeSet::new();
    let mut needed = Vec::new();
    'path: while let Some((i, cut, later, initial)) = pending.pop() {
        if !seen.insert((i, cut, later, initial)) {
            continue;
        }
        let h = &facts[i];
        let next = h
            .boundaries
            .iter()
            .find(|b| b.before == before)
            .map(|b| b.gap.cut);
        for k in cut..=h.events.len() {
            if !initial && next == Some(k) {
                needed.push(Use::Insertion);
                continue 'path;
            }
            let Some(event) = h.events.get(k) else { break };
            match event.action {
                Action::Enter { slot: s } | Action::Empty { slot: s } if s == slot => {
                    continue 'path
                }
                Action::Write { target, .. } if target.slot == slot => continue 'path,
                Action::Read { source, .. } if source.slot == slot => {
                    needed.push(Use::Read {
                        token: source.token,
                        later,
                    });
                    continue 'path;
                }
                _ => (),
            }
        }
        if let Some(to) = parts[i].to {
            for (j, next) in parts.iter().enumerate().filter(|(_, x)| x.entry == to) {
                pending.push((j, next.first, later || parts[i].entry != 0, false));
            }
        }
    }
    needed.dedup();
    ensure!(needed.len() <= 1, "several different future demands");
    Ok(needed.into_iter().next())
}

pub(super) fn uses(facts: &mut [Facts<'_>], parts: &[Part]) -> Result<()> {
    let mut computed = BTreeMap::new();
    for h in &*facts {
        for b in &h.boundaries {
            for (&slot, a) in b.gap.active.iter().zip(&b.gap.slots) {
                if a.take.is_some() && a.read {
                    if let std::collections::btree_map::Entry::Vacant(e) =
                        computed.entry((b.before, slot))
                    {
                        e.insert(required(facts, parts, b.before, slot)?);
                    }
                }
            }
        }
    }
    for h in facts {
        for b in &mut h.boundaries {
            for (&slot, a) in b.gap.active.iter().zip(&mut b.gap.slots) {
                if let Some(take) = &mut a.take {
                    if let Some(&Some(reason)) = computed.get(&(b.before, slot)) {
                        b.needs.insert(slot, reason);
                        *take = false;
                    } else {
                        ensure!(*take == a.read, "no use for a refused move");
                    }
                }
            }
        }
        for g in &mut h.gaps {
            let b = h
                .boundaries
                .iter()
                .find(|b| b.gap.first <= g.first && g.last <= b.gap.last)
                .context("line break outside statement margins")?;
            ensure!(
                g.cut == b.gap.cut && g.active == b.gap.active,
                "two different breaks"
            );
            for (a, b) in g.slots.iter_mut().zip(&b.gap.slots) {
                a.take = b.take;
            }
            ensure!(
                g.slots == b.gap.slots,
                "different answers on a physical break"
            );
        }
    }
    Ok(())
}

pub(super) fn compare(h: &Facts<'_>, p: &history::Piece) -> Result<()> {
    use crate::steps::loops::{Demand, Leg};
    ensure!(h.boundaries.len() == p.cuts.len(), "missing structural cut");
    for (b, claimed) in h.boundaries.iter().zip(&p.cuts) {
        ensure!(
            b.before == claimed.before && b.gap == claimed.gap,
            "wrong structural cut or permission"
        );
        for (&slot, a) in b.gap.active.iter().zip(&b.gap.slots) {
            let failures = claimed.failures.get(&slot);
            ensure!(
                failures.is_some_and(|v| !v.is_empty()) == (a.take == Some(false)),
                "missing or extra move witness"
            );
            if let Some(&u) = b.needs.get(&slot) {
                ensure!(
                    failures
                        .into_iter()
                        .flatten()
                        .any(|v| v.lost == Demand::Edit
                            && match u {
                                Use::Insertion =>
                                    v.needed == Demand::Edit && v.route.contains(&Leg::Back),
                                Use::Read { token, later } =>
                                    v.needed == Demand::Written(token.start)
                                        && v.route.contains(&Leg::Back) == later,
                            }),
                    "wrong future input"
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn read_each_break_from_compiler_operations() {
    use crate::steps::{compiler_test::with_compiler, lowered, read, replay, values};
    for input in ["69/while_examples", "69/line_breaks"] {
        with_compiler(input, |tcx, mut file| {
            let records = read(tcx, &mut file);
            let mut seen = 0;
            for r in &records {
                let Ok(f) = &r.written else { continue };
                if f.iteration.is_none() {
                    continue;
                }
                let program = lowered::read(tcx, &file, r.def).unwrap();
                let source = values::evaluate(f).unwrap();
                let proofs = replay::check(tcx, &file, r.def, f, &source, &program).unwrap();
                let visits =
                    Facts::check(&file, f, &proofs).unwrap_or_else(|e| panic!("{} {e:#}", r.name));
                assert_eq!(visits.len(), 5);
                seen += 1;
            }
            assert!(seen > 0);
        });
    }
}
