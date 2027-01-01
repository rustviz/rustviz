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

// Check substitution on *all* incoming edges. This includes the
// non-tree edge from a later visit back to a known destination.
// Recover a slot from operations, without reading a saved exit answer.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Inputs {
    returning: bool,
    installs: BTreeSet<(Slot, usize)>,
    last_store: BTreeMap<Slot, usize>,
    moved: BTreeMap<Slot, usize>,
}

impl Inputs {
    fn after(f: &Function, events: &[Event], returning: bool) -> Result<Self> {
        let mut state = Self {
            returning,
            installs: BTreeSet::new(),
            last_store: BTreeMap::new(),
            moved: BTreeMap::new(),
        };
        for e in events {
            let (slot, site) = match e.action {
                Action::Enter { slot } => {
                    (slot, f.bindings.get(slot).context("unknown input")?.token)
                }
                Action::Write { target, .. } => (target.slot, target.token),
                Action::Read {
                    source,
                    mode: Mode::Move,
                    ..
                } => {
                    state.moved.insert(source.slot, source.token.start);
                    continue;
                }
                _ => continue,
            };
            state.installs.insert((slot, site.start));
            state.last_store.insert(slot, site.start);
            state.moved.remove(&slot);
        }
        ensure!(
            state.last_store.len() == f.parameters,
            "missing argument at the test"
        );
        Ok(state)
    }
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
    let mut classes = BTreeMap::new();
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
                let arrival = Inputs::after(f, &h.events, entry != 0)?;
                let number = classes.len() + 1;
                ensure!(
                    *classes.entry(arrival).or_insert(number) == target,
                    "incoming values do not match the destination"
                );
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
    use crate::steps::{
        audit::{listing, Grid, Member},
        compiler_test::with_compiler,
        evidence, read, Trace,
    };
    for input in ["69/while_examples", "69/line_breaks"] {
        with_compiler(input, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            listing::inspect(tcx, &file, &records).unwrap();
            let mut seen = 0;
            for r in &records {
                let Ok(f) = &r.written else { continue };
                if f.iteration.is_none() {
                    continue;
                }
                let member = Member::derive(&file, &Grid::new(&file), r)
                    .unwrap_or_else(|e| panic!("{} {e:#}", r.name));
                assert_eq!(member.visits.len(), 5);
                for (h, c) in member.visits.iter().zip(member.contracts.iter()) {
                    if h.first > 0 {
                        assert!(c
                            .columns
                            .iter()
                            .flat_map(|c| &c.changes)
                            .all(|d| d.order >= h.first));
                    }
                }
                seen += 1;
            }
            assert!(seen > 0);
            let page = crate::steps::page::render(&file, &records);
            crate::steps::audit::publish(tcx, &file, &records, page)
                .unwrap_or_else(|e| panic!("{input} {e:#}"));
        });
    }
}

#[cfg(test)]
#[test]
fn an_unchanged_program_still_owes_its_breaks_and_dates() {
    use crate::steps::{compiler_test::with_compiler, evidence, read, Trace};
    with_compiler("69/while_examples", |tcx, mut file| {
        for (name, index, damage) in [
            ("replace_then_take", 3, "prefix"),
            ("replace_then_take", 3, "old move"),
            ("replace_then_take", 1, "earlier"),
            ("take_then_replace", 1, "later"),
            ("empty_body", 1, "recurring move"),
            ("replace_once", 2, "missing break"),
            ("replace_twice", 3, "missing cut"),
        ] {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Checked);
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            let f = r.written.as_ref().ok().unwrap();
            let proof = r.proof.as_mut().unwrap().as_mut().unwrap();
            Facts::check(&file, f, proof).unwrap();
            let h = &mut proof.values_mut().nth(index).unwrap().observed;
            let p = h.piece.as_mut().unwrap();
            match damage {
                "prefix" => p.first -= 1,
                "old move" => {
                    p.cuts[0].gap.slots[1].state = State::Full(1);
                    h.gaps[0].slots[1].state = State::Full(1);
                }
                "earlier" => p.back = true,
                "later" => p.cuts[2].failures.get_mut(&1).unwrap()[0].route.clear(),
                "recurring move" => {
                    p.cuts[0].failures.clear();
                    p.cuts[0].gap.slots[1].take = Some(true);
                    h.gaps[0].slots[1].take = Some(true);
                }
                "missing break" => h.gaps.clear(),
                "missing cut" => {
                    p.cuts.pop().unwrap();
                }
                _ => unreachable!(),
            }
            assert!(Facts::check(&file, f, proof).is_err(), "accepted {damage}");
        }
    });
}
