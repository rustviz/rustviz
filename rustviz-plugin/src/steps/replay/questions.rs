//! Answer insertions from complete per-local histories. There is no
//! backwards search. Each non-Copy receipt can be taken at most
//! once, and a fixed binding can be initialized at most once.
use super::{
    outline::{Between, Outline},
    Check, Error,
};
use crate::steps::{
    file::File,
    history::{
        Action, Answer, Boundary, Close, Event, Gap, History, Id, Input, Mode, Piece, State, Turn,
    },
    words::{Ground, Kind},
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
        ..
    } = *range;
    let between = file.text.get(start..next.start).ok_or(Error::Source)?;
    let mut spans: Vec<(usize, usize)> = vec![];
    let mut offset = 0;
    for token in tokenize(between, FrontmatterAllowed::No) {
        // A gap may span trivia and empty statements. A delimiter
        // in it would put a claimed insertion inside an expression.
        if !matches!(
            token.kind,
            TokenKind::Whitespace
                | TokenKind::Semi
                | TokenKind::LineComment { .. }
                | TokenKind::BlockComment { .. }
        ) {
            return Err(Error::Source);
        }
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

// No later value may have replaced a silent read's input when the
// result arrives. A closed declaration keeps its final receipt in
// the history. Work back from the consumers of actual MIR operands.
fn silent_reads(events: &[Event], revisions: &[Vec<(Id, State)>]) -> Check<()> {
    if !events
        .iter()
        .any(|e| matches!(e.action, Action::Compute { .. }))
    {
        return Ok(());
    }
    let mut opaque = vec![Vec::new(); revisions.len()];
    for (i, e) in events.iter().enumerate() {
        if let Action::Borrow { source, access, .. } = e.action {
            if !access.through && access.kind == crate::steps::history::BorrowKind::Mutable {
                opaque[source.slot].push(i);
            }
        }
        let Action::Complete { call } = e.action else {
            continue;
        };
        let Action::Call { args, .. } = &events[call].action else {
            return Err(Error::Order);
        };
        for arg in args {
            if let Input::From(id) = *arg.address(events) {
                if let Action::Borrow { source, access, .. } = events[id].action {
                    if !access.through && access.kind != crate::steps::history::BorrowKind::Shared {
                        opaque[source.slot].push(i);
                    }
                }
            }
        }
    }
    let mut boundary: Vec<_> = (0..events.len()).collect();
    for (i, event) in events.iter().enumerate().rev() {
        let (inputs, at): (&[Input], _) = match &event.action {
            Action::Compute { args, .. } => (args, boundary[i]),
            Action::Call { args, result, .. } => (
                args,
                if matches!(
                    result,
                    Kind::Shared(_)
                        | Kind::Mutable(_)
                        | Kind::Value(Ground::String | Ground::Whole(_))
                ) {
                    i
                } else {
                    boundary[i]
                },
            ),
            Action::Write { input, .. }
            | Action::Save { input, .. }
            | Action::Store { input, .. }
            | Action::Return { input } => (std::slice::from_ref(input), i),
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
                let calls = &opaque[slot];
                let next = calls.partition_point(|&id| id <= k);
                if n == 0
                    || changes[n - 1].1 != State::Full(*receipt)
                    || calls.get(next).is_some_and(|&id| id < at)
                {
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
    parts: &[usize],
    turns: Vec<Turn>,
    mut piece: Option<Piece>,
) -> Check<History> {
    let prefix = piece.as_ref().map_or(0, |p| p.first);
    if parts.len() != events.len() || prefix > parts.len() || !parts[prefix..].is_sorted() {
        return Err(Error::Order);
    }
    // The revisions in a slot are ordered by instruction, including
    // stores and takes with identical source coordinates.
    let mut revisions = vec![vec![]; outline.vars.len()];
    let mut last_use = vec![None; events.len()];
    let mut moved = vec![false; events.len()];
    let mut installed = vec![false; outline.vars.len()];
    for (id, e) in events.iter().enumerate() {
        // A discriminant read needs the receipt and keeps it.
        // A PlaceMention needs no receipt, even after a move. Its
        // separate use for loan liveness is checked in loans.
        if let Action::Read { receipt, .. }
        | Action::Borrow { receipt, .. }
        | Action::Load { receipt, .. }
        | Action::DropThrough { receipt, .. }
        | Action::Store { receipt, .. }
        | Action::Inspect { receipt, .. } = e.action
        {
            if receipt >= id || moved[receipt] {
                return Err(Error::Ownership);
            }
            last_use[receipt] = Some(id);
        }
        let (slot, state) = match &e.action {
            Action::Empty { slot } => (*slot, State::Empty),
            Action::Enter { slot } => (*slot, State::Full(id)),
            Action::Write { target, .. } => (target.slot, State::Full(id)),
            Action::Read {
                source,
                mode: Mode::Move,
                receipt,
            } => {
                moved[*receipt] = true;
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
        let physical = insertions(file, range)?
            .into_iter()
            .map(|(first, last)| (first, last, None, false));
        let inline = range
            .left
            .filter(|s| s.last == range.next.first)
            .map(|s| (s.last, s.last, Some(s.end), false));
        let structural = piece.as_ref().map(|_| {
            (
                range.row + 1,
                range.next.first,
                range
                    .left
                    .filter(|item| item.last == range.next.first)
                    .map(|item| item.end),
                true,
            )
        });
        for (first, last, inline, structural) in physical.chain(inline).chain(structural) {
            let point = if structural {
                range.start
            } else {
                inline.unwrap_or(range.start)
            };
            let cut = prefix + parts[prefix..].partition_point(|&part| part <= point);
            let mut active = Vec::new();
            let mut current = std::collections::HashMap::new();
            for (slot, var) in outline.vars.iter().enumerate() {
                if var.entered && var.declared.end <= point && point < var.scope.end {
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
                let take = var
                    .kind
                    .moves()
                    .then(|| read && matches!(state,State::Full(id) if last_use[id].is_none_or(|last|last<cut)));
                slots.push(Answer {
                    state,
                    hidden_by,
                    demands: vec![],
                    invalid: None,
                    interference: None,
                    read,
                    exclusive: var.mutable && read,
                    through: var
                        .kind
                        .is_mutable_reference()
                        .then_some(crate::steps::history::Through { read, write: read }),
                    take,
                    assign: hidden_by.is_none() && (var.mutable || !installed[slot]),
                });
            }
            let gap = Gap {
                inline,
                first,
                last,
                cut,
                active,
                slots,
            };
            if structural {
                piece.as_mut().ok_or(Error::Choices)?.cuts.push(Boundary {
                    before: range.next.start,
                    gap,
                    failures: Default::default(),
                });
            } else {
                gaps.push(gap);
            }
        }
    }
    let mut by_end = std::collections::BTreeMap::new();
    for (block, statements) in &outline.blocks {
        let block = *block;
        let close = Close {
            block,
            statements: statements.clone(),
            slots: vec![],
            // Closing effects use the byte of '}'. An enclosing
            // calculation such as a + { b } ends one byte later.
            cut: prefix + parts[prefix..].partition_point(|&point| point < block.end),
            outer: block == outline.block,
        };
        if by_end.insert(block.end, close).is_some() {
            return Err(Error::Scope);
        }
    }
    for (slot, var) in outline.vars.iter().enumerate() {
        if !var.entered {
            if revisions[slot].last().is_some_and(|(k, _)| *k >= prefix)
                || (by_end.contains_key(&var.scope.end)
                    && !outline.jump.is_some_and(|(_, jump)| {
                        var.scope.start < jump.start
                            && jump.end <= var.token.start
                            && var.token.end <= var.scope.end
                    }))
            {
                return Err(Error::Scope);
            }
            continue;
        }
        if piece.as_ref().is_some_and(|p| p.to.is_some()) && var.scope == outline.block {
            continue;
        }
        let frame = by_end.get_mut(&var.scope.end).ok_or(Error::Scope)?;
        if frame.block != var.scope {
            return Err(Error::Scope);
        }
        frame.slots.push(slot);
    }
    let closes: Vec<_> = by_end.into_values().collect();
    silent_reads(&events, &revisions)?;
    let exit = revisions
        .into_iter()
        .zip(&outline.vars)
        .map(|(changes, var)| match changes.last() {
            Some(&(_, state)) => Ok(state),
            None if !var.entered => Ok(State::Empty),
            _ => Err(Error::Scope),
        })
        .collect::<Check<Vec<_>>>()?;
    Ok(History {
        piece,
        turns,
        shared: Default::default(),
        events,
        gaps,
        closes,
        exit,
    })
}
