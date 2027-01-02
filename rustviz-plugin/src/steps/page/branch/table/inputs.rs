//! Track the copies still contributing to a scalar calculation.
//! A later write can make an earlier value worth showing, even
//! if neither a loan nor a move in that column would have done so.
use super::*;
use history::{Action::*, BorrowKind, Input, Label, Mode};

impl Marks {
    pub(super) fn calculated_inputs(&mut self, t: &Table<'_>, r: Row) -> Result<()> {
        let h = t.history(r);
        let mut visible = BTreeSet::new();
        let left: BTreeMap<_, _> = h
            .turns
            .iter()
            .filter(|t| matches!(t.fork.arms[0].label, Label::Right(_)))
            .map(|t| (t.end, &t.input))
            .collect();
        // A direct index has one public read even when the bounds
        // check and projection both use the same saved number.
        for event in &h.events {
            if let Load {
                index:
                    Some(history::Subscript {
                        key: Input::From(k),
                        ..
                    }),
                ..
            } = event.action
            {
                if matches!(
                    h.events[k].action,
                    Read {
                        mode: Mode::Copy,
                        ..
                    }
                ) {
                    self.charged_reads.insert(t.date(r, Local::Event(k))?);
                }
            }
        }
        if left.is_empty()
            && !h.events.iter().any(|e| {
                matches!(e.action,Lend{value,..} if h.private_temporary(value))
                    || matches!(
                        e.action,
                        Call {
                            format: Some(_),
                            ..
                        }
                    )
            })
        {
            return Ok(());
        }
        let mut changed = vec![0; h.exit.len()];
        let mut waiting = vec![Vec::new(); h.events.len()];
        for (i, e) in h.events.iter().enumerate() {
            let mut pass = |input: &Input, operator: bool, forward: bool| {
                let k = match input {
                    Input::Constant => return,
                    Input::Computed(k) | Input::From(k) => *k,
                };
                if operator
                    && matches!(
                        h.events[k].action,
                        Read {
                            mode: Mode::Copy,
                            ..
                        }
                    )
                {
                    waiting[k].push(k);
                }
                for j in std::mem::take(&mut waiting[k]) {
                    let Read { source, .. } = h.events[j].action else {
                        unreachable!()
                    };
                    if changed[source.slot] > j {
                        visible.insert(j);
                    } else if forward {
                        waiting[i].push(j);
                    }
                }
            };
            match &e.action {
                Load {
                    index: Some(index), ..
                } => pass(&index.key, false, false),
                Compute { args, .. } => {
                    if let Some(first) = left.get(&i) {
                        pass(first, true, true);
                    }
                    for arg in args {
                        pass(arg, true, true);
                    }
                }
                Lend { value, .. } if h.private_temporary(*value) => {
                    pass(&Input::From(*value), false, true)
                }
                Call { args, result, .. } => {
                    for a in args {
                        pass(a, false, !result.marked_result() && !result.is_reference());
                    }
                }
                Save { input, .. } | Store { input, .. } | Return { input } => {
                    pass(input, false, false)
                }
                Write { target, input, .. } => {
                    pass(input, false, false);
                    changed[target.slot] = i;
                }
                Borrow { source, access, .. }
                    if !access.through && access.kind == BorrowKind::Mutable =>
                {
                    changed[source.slot] = i;
                }
                Complete { call } => {
                    let Call { args, .. } = &h.events[*call].action else {
                        unreachable!()
                    };
                    for a in args {
                        if let Input::From(k) = a.address(&h.events) {
                            if let Borrow { source, access, .. } = h.events[*k].action {
                                if !access.through && access.kind != BorrowKind::Shared {
                                    changed[source.slot] = i;
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        for i in visible {
            if i >= t.arrivals[r.0].first {
                self.charged_reads.insert(t.date(r, Local::Event(i))?);
            }
        }
        Ok(())
    }
}
