//! Track the copies still contributing to a scalar calculation.
//! A later write can make an earlier value worth showing, even
//! if neither a loan nor a move in that column would have done so.
use super::*;
use history::{Action::*, BorrowKind, Input, Mode};

impl Plan {
    pub(super) fn calculated_inputs(&mut self, h: &History) {
        let left: BTreeMap<_, _> = h
            .turns
            .iter()
            .filter(|t| matches!(t.fork.arms[0].label, Label::Right(_)))
            .map(|t| (t.end, &t.input))
            .collect();
        if left.is_empty() {
            return;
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
                        self.marked_reads.insert((source.slot, source.token.start));
                    } else if forward {
                        waiting[i].push(j);
                    }
                }
            };
            match &e.action {
                Compute { args, .. } => {
                    if let Some(first) = left.get(&i) {
                        pass(first, true, true);
                    }
                    for arg in args {
                        pass(arg, true, true);
                    }
                }
                Call { args, result, .. } => {
                    for a in args {
                        pass(a, false, !result.marked_result() && !result.is_reference());
                    }
                }
                Save { input, .. } | Store { input, .. } | Return { input } => {
                    pass(input, false, false)
                }
                Write { target, input } => {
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
                        if let Input::From(k) = a {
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
    }
}
