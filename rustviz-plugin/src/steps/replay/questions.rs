//! Answer insertions from complete per-local histories. There is no
//! backwards search. Each live String generation can be taken at most
//! once, and a fixed binding can be initialized at most once.
use super::{outline::Outline, Check, Error};
use crate::steps::{
    file::File,
    history::{Action, Answer, Event, Gap, History, Mode, State},
    Kind,
};

// Read only the text *between* successive compiled items. A newline
// in a whitespace token gives a place to type a statement. Consecutive
// places at the same cut form a single interval.
fn insertions(file: &File, outline: &Outline, i: usize) -> Check<Vec<(usize, usize)>> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};
    let (start, mut row) = if i == 0 {
        (outline.block.start + 1, outline.block.first)
    } else {
        let previous = outline.items[i - 1];
        (previous.end, previous.last)
    };
    let next = outline.items[i];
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
    // Parts are numbered 1..=n. Part 0 is entry and n+1 is exit.
    for i in 0..outline.items.len() {
        for (first, last) in insertions(file, outline, i)? {
            let cut = parts.partition_point(|&part| part <= i);
            let mut slots = Vec::new();
            for (slot, var) in outline.vars.iter().enumerate() {
                if var.intro > i {
                    break;
                }
                let changes = &revisions[slot];
                let n = changes.partition_point(|&(at, _)| at < cut);
                let state = changes[n.checked_sub(1).ok_or(Error::Scope)?].1;
                let read = matches!(state, State::Full(_));
                let take = (var.kind == Kind::String)
                    .then(|| matches!(state, State::Full(id) if !used[id]));
                slots.push(Answer {
                    state,
                    read,
                    exclusive: var.mutable && read,
                    take,
                    assign: var.mutable || !installed[slot],
                });
            }
            gaps.push(Gap {
                first,
                last,
                cut,
                slots,
            });
        }
    }
    let exit = revisions
        .into_iter()
        .map(|changes| changes.last().map(|&(_, state)| state).ok_or(Error::Scope))
        .collect::<Check<Vec<_>>>()?;
    Ok(History { events, gaps, exit })
}
