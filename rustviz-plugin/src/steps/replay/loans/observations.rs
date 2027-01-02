//! A single read can require the same pointer at two instructions.
//! Keep the event at the instruction which delivers the value. Also
//! identify the earlier demand, for both last uses and conflicts.
use super::*;

#[derive(Default)]
pub(super) struct Observations {
    by_event: BTreeMap<Id, Location>,
    by_location: BTreeMap<Location, Id>,
}

impl Observations {
    pub(super) fn read(m: &Machine<'_, '_>, h: &History) -> Check<Self> {
        let mut index = Self::default();
        let bounds = &m.program.arithmetic.bounds;
        if bounds.access.is_empty() {
            return Ok(index);
        }
        let steps: BTreeMap<_, _> = m
            .path
            .iter()
            .copied()
            .enumerate()
            .map(|(i, p)| (p, i))
            .collect();
        for (id, event) in h.events.iter().enumerate() {
            let Load {
                source,
                index: Some(_),
                ..
            } = event.action
            else {
                continue;
            };
            let last = m.points[id]
                .checked_sub(1)
                .ok_or(bad(id, "copy before entry"))?;
            let access = bounds
                .access
                .get(&m.path[last])
                .ok_or(bad(id, "copy without bounds"))?;
            if m.outline.vars[source.slot].local != access.base
                || !steps.get(&access.observes).is_some_and(|&i| i < last)
                || index.by_location.insert(access.observes, id).is_some()
            {
                return Err(bad(id, "wrong length observation"));
            }
            index.by_event.insert(id, access.observes);
        }
        Ok(index)
    }

    pub(super) fn earlier(&self, event: Id) -> Option<Location> {
        self.by_event.get(&event).copied()
    }

    pub(super) fn event(&self, location: Location) -> Option<Id> {
        self.by_location.get(&location).copied()
    }
}

#[cfg(test)]
#[test]
fn an_old_exclusive_loan_conflicts_at_both_accesses() {
    use crate::steps::{compiler_test::with_compiler, lowered, replay::runtime::Runtime};

    with_compiler("84/reading_a_seat", |tcx, file| {
        for name in ["last_read", "after_a_check"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
            let rt = Runtime::new(tcx, &facts.body).unwrap();
            let table = facts.location_table.as_ref().unwrap();
            let raw = facts.input_facts.as_deref().unwrap();
            let (copy, access) = p.arithmetic.bounds.access.first_key_value().unwrap();
            for way in p.normal.iter() {
                let mut m = Machine::for_path(tcx, &file, def, &p, &way.via, &rt).unwrap();
                let mut history = m.trace().unwrap();
                prove(&m, raw, &mut history).unwrap();
                let k = history
                    .events
                    .iter()
                    .position(|e| matches!(e.action, Load { .. }))
                    .unwrap();
                assert_eq!(m.path[m.points[k] - 1], *copy);
                let loss = |name: &str| {
                    history
                        .shared
                        .references
                        .values()
                        .find(|r| m.outline.vars[r.slot].name == name)
                        .unwrap()
                        .lost
                };
                assert_eq!(loss("row"), None);
                assert_eq!(loss("before"), Some(Loss::Read(k)));
                for at in [access.observes, *copy] {
                    let mut other = raw.clone();
                    other
                        .loan_invalidated_at
                        .retain(|&(point, _)| point != table.start_index(at));
                    assert_eq!(
                        other.loan_invalidated_at.len() + 1,
                        raw.loan_invalidated_at.len()
                    );
                    let mut m = Machine::for_path(tcx, &file, def, &p, &way.via, &rt).unwrap();
                    let mut h = m.trace().unwrap();
                    assert!(matches!(
                        prove(&m, &other, &mut h),
                        Err(Error::Loan {
                            reason: "missing access through the slice",
                            ..
                        })
                    ));
                }
            }
        }
    });
}
