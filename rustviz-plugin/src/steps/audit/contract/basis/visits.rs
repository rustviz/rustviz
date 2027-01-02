//! Recover the paid interval and demands from the compiler operations.
//! In particular the list of permissions never determines their domain.
use super::*;
use crate::steps::words::UseTime;

#[derive(Clone, Copy, Default)]
pub(super) struct Part {
    pub first: usize,
    pub entry: usize,
    pub to: Option<usize>,
    pub parent: Option<usize>,
}

impl Boundary {
    pub(in crate::steps::audit) fn admits(&self, physical: &Gap) -> bool {
        match physical.inline {
            Some(p) => self.gap.inline == Some(p),
            None => {
                (self.gap.first..=self.gap.last).contains(&physical.first)
                    && physical.last <= self.gap.last
            }
        }
    }
}
pub(in crate::steps::audit) struct Boundary {
    pub before: usize,
    pub gap: Gap,
    pub needs: BTreeMap<Slot, Use>,
}

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub(in crate::steps::audit) enum Use {
    Read {
        token: Site,
        when: UseTime,
        moving: bool,
    },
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
                    if f.bindings[source.slot].scope == f.body.block {
                        state.last_store.remove(&source.slot);
                        state.moved.insert(source.slot, source.token.start);
                    }
                    continue;
                }
                _ => continue,
            };
            if f.bindings[slot].scope != f.body.block {
                continue;
            }
            state.installs.insert((slot, site.start));
            if let Some(leaf) = e.arm_value {
                state.installs.insert((slot, leaf.start));
            }
            state.last_store.insert(slot, site.start);
            state.moved.remove(&slot);
        }
        ensure!(
            (0..f.parameters)
                .all(|s| state.last_store.contains_key(&s) || state.moved.contains_key(&s)),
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
    let mut parents: Vec<Option<(usize, &Proof)>> = vec![None];
    let mut result = vec![];
    for (entry, (words, edges)) in proofs.entries().enumerate() {
        let owner = *parents.get(entry).context("unreachable test")?;
        let parent = owner.map(|(_, p)| p);
        let first = parent.map_or(0, |p| p.observed.events.len());
        let later = owner.is_some_and(|(i, _)| i >= proofs.entries().next().unwrap().0.len());
        for (word, &to) in words.iter().zip(edges) {
            let current = &word.value;
            let h = &current.observed;
            let p = h.piece.as_ref().context("missing loop boundary")?;
            let repeat = if entry == 0 {
                ensure!(
                    !word.via.iter().any(|c| Some(c.test) == s.test),
                    "test in prologue"
                );
                true
            } else if let Some(test) = s.test {
                let [c, ..] = &word.via[..] else {
                    bail!("missing test")
                };
                ensure!(c.test == test && c.arity == 2, "wrong test");
                c.arm == 0
            } else {
                true
            };
            // The independent syntax walk below must recover any
            // early exit in the selected arm, including empty ones.
            let repeat = repeat && p.departure.is_none_or(|d| s.continues.contains(&d.site));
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
                    parents.push(Some((result.len(), current)));
                }
            }
            result.push(Part {
                entry,
                first,
                to,
                parent: owner.map(|(i, _)| i),
            });
        }
    }
    ensure!(parents.len() == proofs.entries().len(), "missing entry");
    Ok(result)
}

mod links;

// Compare the actual signatures once all the receipts and restrictions
// have been derived. A target number is a claim, never a premise here.
pub(super) fn destinations(f: &Function, visits: &[Facts<'_>]) -> Result<()> {
    let mut classes = BTreeMap::new();
    for h in visits {
        let Some(target) = h.to else { continue };
        let arrival = (
            Inputs::after(f, h.events, h.entry != 0)?,
            links::Arriving::read(f, h)?,
        );
        let number = classes.len() + 1;
        ensure!(
            *classes.entry(arrival).or_insert(number) == target,
            "incoming values do not match the destination"
        );
    }
    Ok(())
}

// Look for *the next need*, independently of simulating a missing
// value in the edited program. A replacement or close cuts the search.
// A second encounter with the insertion is a need in its own right.
fn required(
    f: &Function,
    facts: &[Facts<'_>],
    parts: &[Part],
    before: usize,
    slot: Slot,
) -> Result<Option<Use>> {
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
                Action::Read { source, .. }
                | Action::Borrow { source, .. }
                | Action::Load { source, .. }
                | Action::Store { target: source, .. }
                | Action::DropThrough { target: source, .. }
                    if source.slot == slot =>
                {
                    // Locate the compiler use within this piece. A return
                    // to the test can still be followed by a departure.
                    let when = if !later {
                        UseTime::Direct
                    } else {
                        let test = f
                            .iteration
                            .as_ref()
                            .context("no loop for a later use")?
                            .test;
                        if let Some(test) = test {
                            let t = h.turns.first().context("no decision at this arrival")?;
                            ensure!(t.fork.test == test, "missing loop decision");
                            if k < t.start {
                                UseTime::NextTest
                            } else if h.to.is_some() || h.departure.is_some_and(|d| k < d.first) {
                                UseTime::NextBody
                            } else {
                                UseTime::AfterLoop
                            }
                        } else if h.to.is_some() || h.departure.is_some_and(|d| k < d.first) {
                            UseTime::NextBody
                        } else {
                            UseTime::AfterLoop
                        }
                    };
                    needed.push(Use::Read {
                        token: source.token,
                        when,
                        moving: matches!(
                            event.action,
                            Action::Read {
                                mode: history::Mode::Move,
                                ..
                            }
                        ),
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
    Ok(needed.into_iter().min_by_key(|u| match u {
        Use::Read { token, when, .. } => (*when != UseTime::Direct, token.start),
        Use::Insertion => (true, usize::MAX),
    }))
}

// Follow the declaration, not the receipt. A store or another
// occurrence of this edit is a second installation. A lexical
// close discharges the question even if this slot opens again.
fn written_again(facts: &[Facts<'_>], entry: usize, before: usize, slot: Slot) -> bool {
    let mut seen = BTreeSet::new();
    let mut todo = vec![entry];
    while let Some(next) = todo.pop() {
        if !seen.insert(next) {
            continue;
        }
        for h in facts.iter().filter(|h| h.entry == next) {
            if h.boundaries.iter().any(|b| b.before == before)
                || h.events[h.first..].iter().any(
                    |e| matches!(e.action, Action::Write { target, .. } if target.slot == slot),
                )
            {
                return true;
            }
            if !h.closes.iter().any(|c| c.slots.contains(&slot)) {
                todo.extend(h.to);
            }
        }
    }
    false
}

pub(super) fn uses(f: &Function, facts: &mut [Facts<'_>], parts: &[Part]) -> Result<()> {
    let mut refused = BTreeSet::new();
    let mut computed = BTreeMap::new();
    for h in &*facts {
        for b in &h.boundaries {
            for (&slot, a) in b.gap.active.iter().zip(&b.gap.slots) {
                if a.assign
                    && !f.bindings[slot].mutable
                    && !h.closes.iter().any(|c| c.slots.contains(&slot))
                    && h.to
                        .is_some_and(|to| written_again(facts, to, b.before, slot))
                {
                    refused.insert((b.before, slot));
                }
                if a.take.is_some() && a.read {
                    if let std::collections::btree_map::Entry::Vacant(e) =
                        computed.entry((b.before, slot))
                    {
                        e.insert(required(f, facts, parts, b.before, slot)?);
                    }
                }
            }
        }
    }
    for h in facts {
        for b in &mut h.boundaries {
            for (&slot, a) in b.gap.active.iter().zip(&mut b.gap.slots) {
                a.assign &= !refused.contains(&(b.before, slot));
                if let Some(take) = &mut a.take {
                    if let Some(&Some(reason)) = computed.get(&(b.before, slot)) {
                        b.needs.insert(slot, reason);
                        *take = false;
                    }
                }
            }
        }
        for g in &mut h.gaps {
            let b = h
                .boundaries
                .iter()
                .find(|b| b.admits(g))
                .context("line break outside statement margins")?;
            ensure!(
                g.cut == b.gap.cut && g.active == b.gap.active,
                "two different breaks"
            );
            for (a, b) in g.slots.iter_mut().zip(&b.gap.slots) {
                a.take = b.take;
                a.assign = b.assign;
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
    ensure!(h.departure == p.departure, "wrong departure or payment");
    ensure!(h.earlier == p.earlier, "wrong earlier storage end");
    ensure!(h.boundaries.len() == p.cuts.len(), "missing structural cut");
    for (b, claimed) in h.boundaries.iter().zip(&p.cuts) {
        ensure!(
            b.before == claimed.before && b.gap == claimed.gap,
            "wrong structural cut or permission"
        );
        for (&slot, a) in b.gap.active.iter().zip(&b.gap.slots) {
            let failures = claimed.failures.get(&slot);
            ensure!(
                failures.is_none_or(|v| !v.is_empty() && a.take == Some(false))
                    && (!b.needs.contains_key(&slot) || failures.is_some()),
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
                                Use::Read { token, when, .. } =>
                                    v.needed == Demand::Written(token.start)
                                        && v.route.contains(&Leg::Back) == (when != UseTime::Direct),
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
                let member = Member::derive(tcx, &file, &Grid::new(&file), r)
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
            Facts::check(tcx, r.def, &file, f, proof).unwrap();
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
            assert!(
                Facts::check(tcx, r.def, &file, f, proof).is_err(),
                "accepted {damage}"
            );
        }
    });
}

#[cfg(test)]
#[test]
fn recover_incoming_borrows_and_demands() {
    use crate::steps::{compiler_test::with_compiler, evidence, read, Trace};
    for input in ["86/borrow_in_while", "86/borrow_across_iterations"] {
        with_compiler(input, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let mut errors = vec![];
            let mut seen = 0;
            for r in &records {
                let Ok(f) = &r.written else { continue };
                if f.iteration.is_none() {
                    continue;
                }
                seen += 1;
                use crate::steps::audit::{Grid, Member};
                if let Err(e) = Member::derive(tcx, &file, &Grid::new(&file), r) {
                    errors.push(format!("{} {e:#}", r.name))
                }
            }
            assert_eq!(seen, 10);
            assert!(errors.is_empty(), "{}", errors.join("\n"));
            let page = crate::steps::page::render(&file, &records);
            crate::steps::audit::publish(tcx, &file, &records, page)
                .unwrap_or_else(|e| panic!("{input} {e:#}"));
        });
    }
}

#[cfg(test)]
#[test]
fn the_loop_and_adjacent_choices() {
    use crate::steps::audit::{Grid, Member};
    use crate::steps::{audit, compiler_test::with_compiler, evidence, page, read, replay, Trace};
    with_compiler("86/choices_in_while", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut errors = Vec::new();
        for r in records.iter().skip(3) {
            if !matches!(r.proof, Some(Ok(_))) {
                let compiler = r
                    .lowered
                    .as_ref()
                    .ok()
                    .zip(r.written.as_ref().ok())
                    .map(|(p, f)| replay::exceeds_visits(tcx, &file, r.def, f, p));
                errors.push(format!(
                    "{} no proof {:?} {:?} {compiler:?}",
                    r.name,
                    r.values.as_ref().and_then(|h| h.as_ref().err()),
                    r.proof.as_ref().and_then(|h| h.as_ref().err())
                ));
                continue;
            }
            if let Err(e) = Member::derive(tcx, &file, &Grid::new(&file), r) {
                errors.push(format!("{} {e:#}", r.name));
            }
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
        let page = page::render(&file, &records);
        audit::publish(tcx, &file, &records, page).unwrap();
    });
}

#[cfg(test)]
#[test]
fn an_extra_read_in_the_next_iteration_or_after_the_loop() {
    use crate::steps::{audit, compiler_test::with_compiler, evidence, page, read, Trace};
    with_compiler("86/longer_borrows", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut replies = 0;
        for r in records.iter().skip(1) {
            let f = r.written.as_ref().ok().unwrap();
            let slot = f.bindings.iter().position(|b| b.name == "p").unwrap();
            let paths = r
                .proof
                .as_ref()
                .and_then(|p| p.as_ref().ok())
                .unwrap_or_else(|| {
                    panic!(
                        "{} {:?} {:?}",
                        r.name,
                        r.values.as_ref().and_then(|h| h.as_ref().err()),
                        r.proof.as_ref().and_then(|h| h.as_ref().err())
                    )
                });
            let visits = Facts::check(tcx, r.def, &file, f, paths)
                .unwrap_or_else(|e| panic!("{} {e:#}", r.name));
            let test = f.iteration.as_ref().unwrap().keyword.first;
            for line in [test, test + 1, f.body.block.last] {
                let mut seen = false;
                for g in visits
                    .iter()
                    .flat_map(|v| &v.gaps)
                    .filter(|g| g.first == line)
                {
                    let a = &g.slots[g.active.iter().position(|&s| s == slot).unwrap()];
                    let refuse = matches!(line, 7 | 15 | 36 | 44);
                    assert_eq!(a.read, !refuse, "read p at {line}");
                    assert_eq!(
                        a.interference
                            .as_ref()
                            .and_then(|x| x.conflict.map(|(_, line)| line)),
                        match line {
                            7 | 15 => Some(12),
                            36 | 44 => Some(39),
                            _ => None,
                        }
                    );
                    seen = true;
                }
                assert!(seen, "missing insertion at {line}");
                replies += 1;
            }
        }
        assert_eq!(replies, 12);
        let page = page::render(&file, &records);
        audit::publish(tcx, &file, &records, page).unwrap();
    });
}

#[cfg(test)]
#[test]
fn an_earlier_close_must_come_from_the_checked_predecessor() {
    use crate::steps::{compiler_test::with_compiler, evidence, read, Trace};
    with_compiler("121/local_book", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Checked);
        let r = records.iter_mut().find(|r| r.name == "two_ends").unwrap();
        let f = r.written.as_ref().ok().unwrap();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap();
        Facts::check(tcx, r.def, &file, f, proof).unwrap();
        let end = proof
            .values_mut()
            .flat_map(|p| &mut p.observed.piece.as_mut().unwrap().earlier)
            .find(|e| e.token.first == 48)
            .unwrap();
        end.cut -= 1;
        let why = Facts::check(tcx, r.def, &file, f, proof).err().unwrap();
        assert!(
            format!("{why:#}").contains("wrong earlier storage end"),
            "{why:#}"
        );
    });
}
