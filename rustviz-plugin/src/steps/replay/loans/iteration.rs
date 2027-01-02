//! A compiler location can occur at several distinct steps. Reuse
//! rustc's static bit, but keep track of each generating occurrence.
use super::*;

impl Machine<'_, '_> {
    pub(in crate::steps::replay) fn beginning(&self) -> usize {
        let Some(p) = self.program.iteration.as_ref() else {
            return 0;
        };
        self.path
            .iter()
            .rposition(|loc| loc.block == p.header() && loc.statement_index == 0)
            .unwrap_or(0)
    }
}

impl Walk<'_, '_> {
    pub(super) fn death(&self, l: Local, at: usize) -> Option<usize> {
        let ends = self.deaths.get(&l)?;
        ends.get(ends.partition_point(|&end| end <= at)).copied()
    }

    pub(super) fn occurrence(&self, index: usize, step: usize) -> Option<Id> {
        self.events(step).find(|e| {
            self.evidence
                .issues
                .get(e)
                .is_some_and(|w| w.index == index)
        })
    }

    // The last instruction is a real predecessor of the test.
    // A live variable here must reach at least one actual use through
    // its successor, unless it is kept by a universal obligation.
    pub(super) fn suspend(&mut self, h: &mut History, issue: Id, i: usize) -> Check<()> {
        let index = self.evidence.issues[&issue].index;
        let p = self.path[i];
        let mut debts = vec![];
        for (&l, indices) in &self.origins {
            if !indices.contains(&index) || !self.live.needed(l, p) {
                continue;
            }
            let slot = self
                .outline
                .named(l)
                .ok_or(bad(i, "anonymous operand at test"))?;
            let receipt = self.carriers.at(l, i).and_then(|v| v.receipt);
            let uses = self.live.after(l, p);
            if uses.is_empty() {
                return Err(bad(i, "no later use"));
            }
            self.evidence.departures.note_exit(slot, uses)?;
            debts.push(Departed {
                slot,
                receipt,
                uses: vec![],
            });
        }
        if let Some(&slot) = self.universal.get(&index) {
            debts.push(Departed {
                slot,
                receipt: None,
                uses: vec![],
            });
        }
        debts.sort_by_key(|d| (d.slot, d.receipt));
        if debts.is_empty() || h.shared.suspended.insert(issue, debts).is_some() {
            return Err(bad(i, "missing or repeated suspension"));
        }
        Ok(())
    }
}

#[test]
fn each_borrow_needs_the_end_of_its_own_storage() {
    use crate::steps::{compiler_test::with_compiler, read};
    for (fixture, function, through) in [
        ("86/borrow_a_local", "borrow_a_number", false),
        ("86/borrow_again", "borrow_again", true),
    ] {
        with_compiler(fixture, |tcx, mut file| {
            let records = read(tcx, &mut file);
            let r = records.iter().find(|r| r.name == function).unwrap();
            let f = r.written.as_ref().ok().unwrap();
            let p = r.lowered.as_ref().ok().unwrap();
            let cycle = p.iteration.as_ref().unwrap();
            let head = cycle.header();
            let via = &p.normal.entries().nth(1).unwrap().0[0].via;
            for visits in [1, 2] {
                for change in [false, true] {
                    // These walks have no drops. Repeat the same arm
                    // without consulting the proposed history.
                    let mut m = Machine::from_compiler(tcx, &file, r.def, p)
                        .unwrap()
                        .bindings(f)
                        .unwrap();
                    m.begin();
                    assert_eq!(m.walk(mir::START_BLOCK).unwrap(), Some(head));
                    let mut first = 0;
                    for _ in 0..visits {
                        m.outline = Outline::read(tcx, &file, r.def, m.body, p, via, true).unwrap();
                        m = m.bindings(f).unwrap();
                        m.visits.clear();
                        m.turns.clear();
                        m.dead.clear();
                        m.last_store = None;
                        first = m.events.len();
                        assert_eq!(m.walk(head).unwrap(), Some(head));
                    }
                    let mut h = m
                        .finish(Some(Piece {
                            first,
                            from: Some(cycle.syntax.keyword),
                            back: visits > 1,
                            to: Some(cycle.syntax.keyword),
                            departure: None,
                            earlier: vec![],
                            cuts: vec![],
                        }))
                        .unwrap();
                    let mut input = m.facts.input_facts.as_deref().unwrap().clone();
                    if !change {
                        prove(&m, &input, &mut h).unwrap();
                        continue;
                    }
                    let table = m.facts.location_table.as_ref().unwrap();
                    let deaths: Vec<_> = m
                        .path
                        .iter()
                        .copied()
                        .filter(|loc| {
                            m.body[loc.block]
                                .statements
                                .get(loc.statement_index)
                                .is_some_and(|s| matches!(s.kind, S::StorageDead(_)))
                        })
                        .collect();
                    // One static fact, used again on each visit. All
                    // facts at assignments and at return remain intact.
                    if through {
                        let n = input.loan_killed_at.len();
                        input
                            .loan_killed_at
                            .retain(|&(_, p)| !deaths.iter().any(|&l| table.mid_index(l) == p));
                        assert_eq!(input.loan_killed_at.len() + 1, n);
                    } else {
                        let n = input.loan_invalidated_at.len();
                        input
                            .loan_invalidated_at
                            .retain(|&(p, _)| !deaths.iter().any(|&l| table.start_index(l) == p));
                        assert_eq!(input.loan_invalidated_at.len() + 1, n);
                    }
                    let error = prove(&m, &input, &mut h).unwrap_err();
                    let Error::Loan { step, reason } = error else {
                        panic!("{error:?}")
                    };
                    if through {
                        // The missing fact also affects the last
                        // visit. A failure there alone would allow
                        // the *first* borrow to reach the next write.
                        let original = m.facts.input_facts.as_deref().unwrap();
                        let end = m
                            .path
                            .iter()
                            .position(|&loc| {
                                deaths.contains(&loc)
                                    && original
                                        .loan_killed_at
                                        .iter()
                                        .any(|&(_, p)| p == table.mid_index(loc))
                            })
                            .unwrap();
                        assert_eq!(step, end + 1);
                    }
                    assert_eq!(
                        reason,
                        match (through, visits) {
                            (true, _) => "missing pointer kill",
                            (false, 1) => "no invalidation through storage end",
                            (false, _) => "invalidation after storage end",
                        }
                    );
                }
            }
        });
    }
}
