//! Work backwards from the actual consumer. On a logical operation
//! the dispatch input has already been consumed by a switch, but the
//! result can still depend on its old value. See 80-short.
use super::*;

/// The calculation reads which need their own date. The page reader
/// runs this on its recovered turns and the checked compiler operations.
pub(in crate::steps) fn earlier_reads(
    events: &[Event],
    turns: &[Turn],
    slots: usize,
) -> Check<Vec<Id>> {
    if !events.iter().any(|e| matches!(e.action, Compute { .. })) {
        return Ok(vec![]);
    }
    let left: BTreeMap<_, _> = turns
        .iter()
        .filter(|t| matches!(t.fork.arms[0].label, Label::Right(_)))
        .map(|t| (t.end, &t.input))
        .collect();

    // Stop the within-operand check of 9 at a logical calculation
    // or the address of a private result. Follow each contributing
    // read through either one, all the way to delivery.
    let mut before: Vec<_> = (0..events.len()).map(|k| (k, k)).collect();
    let mut silent = vec![false; events.len()];
    let mut changes = vec![events.len(); slots];
    let mut due = Vec::new();
    for (i, event) in events.iter().enumerate().rev() {
        match &event.action {
            Read {
                source,
                mode: Mode::Copy,
                ..
            } if silent[i] => {
                let (near, at) = before[i];
                let next = changes[source.slot];
                if next < near {
                    return Err(Error::ChangedOperand { read: i, at: near });
                }
                if next < at {
                    due.push(i);
                }
            }
            Write { target, .. } => changes[target.slot] = i,
            Borrow { source, access, .. }
                if !access.through && access.kind == BorrowKind::Mutable =>
            {
                changes[source.slot] = i;
            }
            Complete { call } => {
                let Call { args, .. } = &events[*call].action else {
                    return Err(Error::Order);
                };
                for arg in args {
                    if let Input::From(id) = *arg {
                        if let Borrow { source, access, .. } = events[id].action {
                            if !access.through && access.kind != BorrowKind::Shared {
                                changes[source.slot] = i;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        let lent;
        let (inputs, limit): (&[Input], _) = match &event.action {
            Lend { value, .. }
                if *value < i
                    && matches!(&events[*value].action,
                Compute{result,..}|Call{result,..} if !result.marked_result()) =>
            {
                lent = [Input::From(*value)];
                (&lent, (*value, before[i].1))
            }
            Load {
                index: Some(index), ..
            } => (std::slice::from_ref(&index.key), (i, i)),
            Compute { args, .. } => (args, before[i]),
            Call { args, result, .. } => (
                args,
                match result {
                    Kind::Shared(_)
                    | Kind::Mutable(_)
                    | Kind::Value(Ground::String | Ground::Whole(_)) => (i, i),
                    _ => before[i],
                },
            ),
            Write { input, .. } | Save { input, .. } | Store { input, .. } | Return { input } => {
                (std::slice::from_ref(input), (i, i))
            }
            _ => continue,
        };
        let test = left.get(&i).copied();
        for input in inputs.iter().chain(test) {
            let k = match *input {
                Input::Constant => continue,
                Input::From(k) | Input::Computed(k) if k < i => k,
                _ => return Err(Error::Order),
            };
            // Each printed input has its own private destination.
            // Its generated address can keep the value waiting, but
            // cannot postpone the calculation until after later inputs.
            before[k] = if test.is_some()
                || matches!(
                    event.action,
                    Call {
                        format: Some(_),
                        ..
                    }
                ) {
                (k, limit.1)
            } else {
                limit
            };
            silent[k] = matches!(event.action, Compute { .. });
        }
    }
    Ok(due)
}
