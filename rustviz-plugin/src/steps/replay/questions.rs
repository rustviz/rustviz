//! Answer insertions from complete per-local histories. There is no
//! backwards search. Each live String generation can be taken at most
//! once, and a fixed binding can be initialized at most once.
use super::{
    outline::{Between, Outline},
    Check, Error,
};
use crate::steps::{
    file::File,
    history::{Action, Answer, Close, Event, Gap, History, Id, Input, Mode, State},
    Kind,
};

// Read only the text *between* successive compiled items. A newline
// in a whitespace token gives a place to type a statement. Consecutive
// places at the same cut form a single interval.
fn insertions(file: &File, range: &Between) -> Check<Vec<(usize, usize)>> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};
    let Between {
        start,
        mut row,
        next,
    } = *range;
    let between = file.text.get(start..next.start).ok_or(Error::Source)?;
    let mut spans: Vec<(usize, usize)> = vec![];
    let mut offset = 0;
    for token in tokenize(between, FrontmatterAllowed::No) {
        let end = offset + token.len as usize;
        for _ in between[offset..end].matches('\n') {
            row += 1;
            if token.kind == TokenKind::Whitespace {
                match spans.last_mut() {
                    Some((_, last)) if *last + 1 == row => *last = row,
                    _ => spans.push((row, row)),
                }
            }
        }
        offset = end;
    }
    if row != next.first {
        return Err(Error::Source);
    }
    Ok(spans)
}

// A silent read must still name the same receipt at the first
// transfer of its result. Work back from the consumers of actual
// MIR operands. Unconsumed calculations end at their own operation.
fn silent_reads(events: &[Event], closes: &[Close], revisions: &[Vec<(Id, State)>]) -> Check<()> {
    if !events
        .iter()
        .any(|e| matches!(e.action, Action::Compute { .. }))
    {
        return Ok(());
    }
    let mut close = vec![0; revisions.len()];
    for end in closes {
        for &slot in &end.slots {
            close[slot] = end.cut;
        }
    }
    let mut boundary: Vec<_> = (0..events.len()).collect();
    for (i, event) in events.iter().enumerate().rev() {
        let (inputs, at): (&[Input], _) = match &event.action {
            Action::Compute { args, .. } => (args, boundary[i]),
            Action::Call { args, result, .. } => (
                args,
                if *result == Kind::String {
                    i
                } else {
                    boundary[i]
                },
            ),
            Action::Write { input, .. } | Action::Return { input } => {
                (std::slice::from_ref(input), i)
            }
            _ => continue,
        };
        for input in inputs {
            let k = match *input {
                Input::Constant => continue,
                Input::From(k) | Input::Computed(k) if k < i => k,
                _ => return Err(Error::Order),
            };
            boundary[k] = at;
            if let (
                Action::Compute { .. },
                Action::Read {
                    source, receipt, ..
                },
            ) = (&event.action, &events[k].action)
            {
                // The destination may be the source's own next write.
                // Examine the state just before that instruction.
                let slot = source.slot;
                let changes = &revisions[slot];
                let n = changes.partition_point(|&(id, _)| id < at);
                if at >= close[slot] || n == 0 || changes[n - 1].1 != State::Full(*receipt) {
                    return Err(Error::ChangedOperand { read: k, at });
                }
            }
        }
    }
    Ok(())
}

pub(super) fn finish(
    file: &File,
    outline: &Outline,
    events: Vec<Event>,
    parts: Vec<usize>,
) -> Check<History> {
    if parts.len() != events.len() || !parts.is_sorted() {
        return Err(Error::Order);
    }
    // The revisions in a slot are ordered by instruction, including
    // stores and takes with identical source coordinates.
    let mut revisions = vec![vec![]; outline.vars.len()];
    let mut used = vec![false; events.len()];
    let mut installed = vec![false; outline.vars.len()];
    for (id, e) in events.iter().enumerate() {
        let (slot, state) = match &e.action {
            Action::Empty { slot } => (*slot, State::Empty),
            Action::Enter { slot } => (*slot, State::Full(id)),
            Action::Write { target, .. } => (target.slot, State::Full(id)),
            Action::Read {
                source,
                mode: Mode::Move,
                receipt,
            } => {
                if *receipt >= id || std::mem::replace(&mut used[*receipt], true) {
                    return Err(Error::Ownership);
                }
                (source.slot, State::Moved(id))
            }
            _ => continue,
        };
        if matches!(state, State::Full(_)) {
            installed[slot] = true;
        }
        revisions[slot].push((id, state));
    }

    let mut gaps = Vec::new();
    for range in &outline.intervals {
        let point = range.start;
        for (first, last) in insertions(file, range)? {
            let cut = parts.partition_point(|&part| part <= point);
            let mut active = Vec::new();
            let mut current = std::collections::HashMap::new();
            for (slot, var) in outline.vars.iter().enumerate() {
                if var.declared.end <= point && point < var.scope.end {
                    active.push(slot);
                    current.insert(&var.name, slot);
                }
            }
            let mut slots = vec![];
            for &slot in &active {
                let var = &outline.vars[slot];
                let changes = &revisions[slot];
                let n = changes.partition_point(|&(at, _)| at < cut);
                let state = changes[n.checked_sub(1).ok_or(Error::Scope)?].1;
                let winner = current[&var.name];
                let hidden_by = (winner != slot).then_some(winner);
                let read = hidden_by.is_none() && matches!(state, State::Full(_));
                let take = (var.kind == Kind::String)
                    .then(|| read && matches!(state,State::Full(id) if !used[id]));
                slots.push(Answer {
                    state,
                    hidden_by,
                    read,
                    exclusive: var.mutable && read,
                    take,
                    assign: hidden_by.is_none() && (var.mutable || !installed[slot]),
                });
            }
            gaps.push(Gap {
                first,
                last,
                cut,
                active,
                slots,
            });
        }
    }
    let mut by_end = std::collections::BTreeMap::new();
    for (slot, var) in outline.vars.iter().enumerate() {
        let block = var.scope;
        by_end
            .entry(block.end)
            .or_insert_with(|| Close {
                block,
                slots: vec![],
                // Closing effects use the byte of '}'. An enclosing
                // calculation such as a + { b } ends one byte later.
                cut: parts.partition_point(|&point| point < block.end),
                outer: block == outline.block,
            })
            .slots
            .push(slot);
    }
    let closes: Vec<_> = by_end.into_values().collect();
    silent_reads(&events, &closes, &revisions)?;
    let exit = revisions
        .into_iter()
        .map(|changes| changes.last().map(|&(_, state)| state).ok_or(Error::Scope))
        .collect::<Check<Vec<_>>>()?;
    Ok(History {
        events,
        gaps,
        closes,
        exit,
    })
}
