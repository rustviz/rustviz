//! Introduce a use on each selected instruction or edge. Solve
//! the additional liveness problem on rustc's graph, including
//! imaginary edges. For each first invalidation keep *all* the
//! instruction locations where membership would have to change.
use super::super::{control::Cut, lowered, Paths, Proof};
use super::*;
use mir::BasicBlock;

#[derive(Debug, PartialEq, Eq)]
struct Watch {
    issue: Id,
    first: usize,
    paid_from: usize,
    slots: BTreeSet<Slot>,
    until: Option<(usize, Loss)>,
    missing: Vec<Location>,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Watches(BTreeMap<(usize, Id), Watch>);

impl Evidence {
    pub(in crate::steps::replay) fn checks_edits(&self) -> bool {
        !self.edits.0.is_empty()
    }
}

impl Watches {
    pub(super) fn new(
        w: &Walk<'_, '_>,
        first: &BTreeMap<Id, invalidations::Conflict>,
    ) -> Check<Self> {
        let mut watches = Self::default();
        // With several installations the first conflict can be
        // retrospective even in a straight-line function.
        for (slot, var) in w.outline.vars.iter().enumerate() {
            let Some(set) = w.origins.get(&var.local) else {
                continue;
            };
            // Each generation has its own start and first conflict.
            // A static borrow index can describe several of them.
            for (&issue, witness) in &w.evidence.issues {
                let index = &witness.index;
                if !set.contains(index) {
                    continue;
                }
                if !w
                    .carriers
                    .all()
                    .any(|(_, c)| c.receipt.is_some() && c.trail.contains(index))
                {
                    return Err(bad(issue, "unwatched named loan"));
                }
                let watch = watches.0.entry((*index, issue)).or_insert_with(|| Watch {
                    issue,
                    first: w.points[issue],
                    slots: BTreeSet::new(),
                    // A conflict can be explained from a later word.
                    // Count its support only where it actually occurs.
                    paid_from: w.paid,
                    until: first.get(&issue).map(|c| (c.at.0, c.cause)),
                    missing: vec![],
                });
                watch.slots.insert(slot);
            }
        }
        Ok(watches)
    }

    pub(super) fn observe(&mut self, i: usize, loc: Location, required: &BTreeSet<usize>) {
        for ((index, _), w) in &mut self.0 {
            if w.first <= i && w.until.is_some_and(|(end, _)| i < end) && !required.contains(index)
            {
                w.missing.push(loc);
            }
        }
    }
}

// The graph includes each Start and Mid. Set a bit for each
// proposed statement that makes the named local live here.
struct Back {
    edges: Vec<Vec<usize>>,
    definitions: BTreeMap<Local, Vec<usize>>,
}

impl Back {
    fn new(input: &PoloniusInput, n: usize) -> Self {
        let mut edges = vec![vec![]; n];
        for &(p, q) in &input.cfg_edge {
            edges[q.as_usize()].push(p.as_usize());
        }
        let mut definitions = BTreeMap::<_, Vec<_>>::new();
        for &(l, p) in &input.var_defined_at {
            definitions.entry(l).or_default().push(p.as_usize());
        }
        Self { edges, definitions }
    }

    fn additional(&self, local: Local, mut work: Vec<(usize, u64)>) -> Vec<u64> {
        let mut needed = vec![0u64; self.edges.len()];
        let mut stops = vec![false; self.edges.len()];
        for &p in self.definitions.get(&local).into_iter().flatten() {
            stops[p] = true
        }
        while let Some((p, mask)) = work.pop() {
            let extra = mask & !needed[p];
            if extra != 0 && !stops[p] {
                needed[p] |= extra;
                work.extend(self.edges[p].iter().map(|&q| (q, extra)));
            }
        }
        needed
    }
}

type Insertions = BTreeMap<Slot, BTreeMap<crate::steps::history::Position, BTreeMap<usize, Cut>>>;

fn insertions(proofs: &Paths<Proof>, program: &lowered::Program) -> Check<Insertions> {
    let mut all = Insertions::new();
    for (visit, p) in proofs.iter().enumerate() {
        let proof = &p.value;
        for (g, &at) in proof.observed.gaps.iter().zip(&proof.cuts) {
            for (&slot, a) in g.active.iter().zip(&g.slots) {
                if a.read && program.roots[slot].ty.is_reference() {
                    let group = all.entry(slot).or_default().entry(g.key()).or_default();
                    if group.insert(visit, at).is_some() {
                        return Err(Error::Order);
                    }
                }
            }
        }
    }
    Ok(all)
}

fn row(h: &History, hit: Loss) -> Check<usize> {
    Ok(match hit {
        Loss::Close(s) => {
            let c = h
                .closes
                .iter()
                .find(|c| c.slots.contains(&s))
                .ok_or(Error::Scope)?;
            crate::steps::replay::visits::storage_end(h, c).last
        }
        Loss::Activation(k)
        | Loss::SharedBorrow(k)
        | Loss::Borrow(k)
        | Loss::Replace(k)
        | Loss::Reservation(k)
        | Loss::Read(k)
        | Loss::Update(k)
        | Loss::Move(k) => h.events[k].row,
    })
}

pub(in crate::steps::replay) fn check(
    facts: &BodyWithBorrowckFacts<'_>,
    program: &lowered::Program,
    proofs: &mut Paths<Proof>,
) -> Check<()> {
    if !proofs.iter().any(|p| p.value.loans.checks_edits()) {
        return Ok(());
    }
    let table = facts.location_table.as_ref().ok_or(Error::Order)?;
    let input = facts.input_facts.as_deref().ok_or(Error::Order)?;
    let back = Back::new(input, table.all_points().count());
    let body = &facts.body;
    let mut refused = BTreeMap::new();
    for (slot, rows) in insertions(proofs, program)? {
        let local = Local::from_usize(program.roots[slot].local);
        let mut watches = vec![];
        for (visit, p) in proofs.iter().enumerate() {
            let h = &p.value.observed;
            for w in p
                .value
                .loans
                .edits
                .0
                .values()
                .filter(|w| w.slots.contains(&slot))
            {
                if w.until.is_some() && w.missing.is_empty() {
                    return Err(bad(w.issue, "existing invalidation"));
                }
                watches.push((visit, w, h));
            }
        }
        if watches.is_empty() {
            continue;
        }
        watches.sort_by_key(|&(visit, w, _)| (visit, w.issue));
        let edits = rows.into_iter().collect::<Vec<_>>();
        for group in edits.chunks(64) {
            let mut seeds = vec![];
            for (k, (_, cuts)) in group.iter().enumerate() {
                let mask = 1u64 << k;
                for &cut in cuts.values() {
                    match cut {
                        Cut::Before { block, statement } => {
                            let p = table.start_index(Location {
                                block: BasicBlock::from_usize(block),
                                statement_index: statement,
                            });
                            seeds.extend(back.edges[p.as_usize()].iter().map(|&q| (q, mask)));
                        }
                        Cut::Edge { from, .. } => {
                            let p = body.terminator_loc(BasicBlock::from_usize(from));
                            seeds.push((table.mid_index(p).as_usize(), mask));
                        }
                    }
                }
            }
            let live = back.additional(local, seeds);
            let edits = u64::MAX >> (64 - group.len());
            // Keep checking a refused edit on other walks. Earlier
            // choices can change a use even when both acts recur.
            for &(visit, w, h) in &watches {
                let issue = w.issue;
                let Borrow {
                    source,
                    access,
                    receipt,
                } = h.events[issue].action
                else {
                    return Err(Error::Operand);
                };
                let connected = if w.until.is_some_and(|(n, _)| n > w.paid_from) {
                    w.missing
                        .iter()
                        .fold(edits, |b, &loc| b & live[table.start_index(loc).as_usize()])
                } else {
                    0
                };
                let mut refused_here = connected;
                if source.slot == slot {
                    if !access.through || access.kind != BorrowKind::Mutable {
                        return Err(bad(issue, "nonexclusive cycle"));
                    }
                    for (k, (line, cuts)) in group.iter().enumerate() {
                        if cuts.contains_key(&visit)
                            && h.gaps.iter().any(|g| {
                                g.key() == *line
                                    && g.cut > issue
                                    && g.active
                                        .iter()
                                        .zip(&g.slots)
                                        .any(|(&s, a)| s == slot && a.state == State::Full(receipt))
                            })
                        {
                            refused_here |= 1 << k;
                        }
                    }
                }
                while refused_here != 0 {
                    let k = refused_here.trailing_zeros() as usize;
                    refused_here &= refused_here - 1;
                    let conflict = if connected & (1 << k) != 0 {
                        let (_, cause) = w.until.ok_or(Error::Order)?;
                        Some((cause, row(h, cause)?))
                    } else {
                        None
                    };
                    let hit = Interference {
                        visit,
                        witnesses: 1 << visit,
                        issue,
                        owner: source.slot,
                        through: access.through,
                        from: h.events[issue].row,
                        conflict,
                    };
                    let example = h.example(&hit).ok_or(Error::Operand)?;
                    let (selected, proof) =
                        refused.entry((group[k].0, slot)).or_insert((example, hit));
                    if *selected == example {
                        proof.witnesses |= 1 << visit;
                    }
                }
            }
        }
    }
    for p in proofs.values_mut() {
        for g in &mut p.observed.gaps {
            for (&s, a) in g.active.iter().zip(&mut g.slots) {
                if let Some(&(_, why)) = refused.get(&((g.first, g.inline), s)) {
                    if !a.read || a.interference.is_some() {
                        return Err(Error::Order);
                    }
                    a.interference = Some(Box::new(why));
                    a.read = false;
                    a.exclusive = false;
                    if let Some(t) = &mut a.take {
                        *t = false
                    }
                    if let Some(t) = &mut a.through {
                        t.read = false;
                        t.write = false;
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn a_repeated_write_conflicts_with_each_new_borrow() {
    use crate::steps::{compiler_test::with_compiler, evidence, read, Trace};
    with_compiler("86/borrow_across_iterations", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records
            .iter()
            .find(|r| r.name == "unused_reference_in_the_body")
            .unwrap();
        let proofs = r.proof.as_ref().unwrap().as_ref().unwrap();
        let proof = &proofs
            .iter()
            .find(|p| p.value.loans.issues.len() == 2)
            .unwrap()
            .value;
        let mut times = vec![];
        let mut sites = BTreeSet::new();
        for (&id, witness) in &proof.loans.issues {
            sites.insert(witness.index);
            let watch = proof
                .loans
                .edits
                .0
                .values()
                .find(|w| w.issue == id)
                .expect("each occurrence needs its own first invalidation");
            let (stop, cause) = watch.until.expect("write after this borrow");
            assert!(watch.first <= stop && watch.slots.len() == 1);
            assert_eq!(row(&proof.observed, cause).unwrap(), 36);
            times.push((watch.first, stop));
        }
        assert_eq!(sites.len(), 1);
        assert!(times[0].1 < times[1].0);
    });
}
