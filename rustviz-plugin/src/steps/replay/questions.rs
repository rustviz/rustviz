//! Answer insertions from complete per-local histories. There is no
//! backwards search. Record revisions of the parent and its
//! children independently. Index the last use of each receipt by
//! position, even when another position has the same supplier.
use super::{
    outline::{Between, Outline},
    Check, Error,
};
use crate::steps::{
    file::File,
    history::{
        Action, Answer, Cause, Close, Event, Family, Gap, History, Id, Input, Mode, Parts, Portion,
        State, Turn,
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
fn silent_reads(outline: &Outline, events: &[Event], revisions: &[Vec<Revision>]) -> Check<()> {
    if !events
        .iter()
        .any(|e| matches!(e.action, Action::Compute { .. }))
    {
        return Ok(());
    }
    let mut opaque = vec![Vec::new(); revisions.len()];
    for (i, e) in events.iter().enumerate() {
        if let Action::Borrow {
            source,
            access,
            ref field,
            ..
        } = e.action
        {
            if !access.through && access.kind == crate::steps::history::BorrowKind::Mutable {
                opaque[source.slot].push((i, source.subject(field.as_ref())));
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
                if let Action::Borrow {
                    source,
                    access,
                    ref field,
                    ..
                } = events[id].action
                {
                    if !access.through && access.kind != crate::steps::history::BorrowKind::Shared {
                        opaque[source.slot].push((i, source.subject(field.as_ref())));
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
            | Action::WriteField { input, .. }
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
                    source,
                    field,
                    receipt,
                    ..
                },
            ) = (&event.action, &events[k].action)
            {
                // The destination may be the source's own next write.
                // Examine the state just before that instruction.
                let slot = source.slot;
                let changes = &revisions[slot];
                let n = changes.partition_point(|change| change.at < at);
                let calls = &opaque[slot];
                let next = calls.partition_point(|&(id, _)| id <= k);
                if n == 0
                    || changes[n - 1].state(field.as_ref().map(|f| f.index))?
                        != State::Full(*receipt)
                    || calls[next..]
                        .iter()
                        .take_while(|&&(id, _)| id < at)
                        .any(|&(_, changed)| {
                            changed.overlaps(
                                source.subject(field.as_ref()),
                                &outline.vars[slot].members,
                            )
                        })
                {
                    return Err(Error::ChangedOperand { read: k, at });
                }
            }
        }
    }
    Ok(())
}

struct Revision {
    at: Id,
    parent: State,
    children: Vec<State>,
}

impl Revision {
    fn root(&self) -> Check<Id> {
        match self.parent {
            State::Full(k) | State::Partial(k) => Ok(k),
            _ => Err(Error::Ownership),
        }
    }

    fn state(&self, field: Option<usize>) -> Check<State> {
        match field {
            Some(i) => self.children.get(i).copied().ok_or(Error::Binding),
            None => Ok(self.parent),
        }
    }

    fn kept(&self) -> impl Iterator<Item = Portion> + '_ {
        self.children
            .iter()
            .enumerate()
            .filter_map(|(index, &s)| match s {
                State::Full(receipt) => Some(Portion { index, receipt }),
                _ => None,
            })
    }
}

fn extractable(var: &super::outline::Var, i: usize) -> bool {
    matches!(var.kind, Kind::Value(_))
        && !var.kind.destructor()
        && !var.members[..i]
            .iter()
            .any(|p| p.destructor() && var.members[i].path.starts_with(&p.path))
}

pub(super) fn finish(
    file: &File,
    outline: &Outline,
    events: Vec<Event>,
    parts: &[usize],
    turns: Vec<Turn>,
    ladders: std::collections::BTreeMap<Id, super::Ladder>,
) -> Check<History> {
    if parts.len() != events.len() || !parts.is_sorted() {
        return Err(Error::Order);
    }
    // The revisions in a slot are ordered by instruction, including
    // stores and takes with identical source coordinates.
    let mut revisions = (0..outline.vars.len())
        .map(|_| Vec::<Revision>::new())
        .collect::<Vec<_>>();
    let mut balances = Parts {
        ladders,
        ..Default::default()
    };
    let mut last_use = std::collections::BTreeMap::new();
    let mut installed = vec![false; outline.vars.len()];
    for (id, e) in events.iter().enumerate() {
        match &e.action {
            Action::Borrow {
                source,
                receipt,
                access,
                field,
            } if source.slot >= revisions.len() => {
                // A temporary String in a call has a producing event
                // but never a student name or revision.
                if !access.direct_shared()
                    || field.is_some()
                    || *receipt >= id
                    || !matches!(
                        events[*receipt].action,
                        Action::Call {
                            result: Kind::STRING,
                            ..
                        }
                    )
                {
                    return Err(Error::Ownership);
                }
                continue;
            }
            Action::Inspect { slot, receipt }
            | Action::Load {
                source: crate::steps::written::Place { slot, .. },
                receipt,
                ..
            }
            | Action::Store {
                target: crate::steps::written::Place { slot, .. },
                receipt,
                ..
            }
            | Action::DropThrough {
                target: crate::steps::written::Place { slot, .. },
                receipt,
                ..
            } => {
                let v = revisions[*slot].last().ok_or(Error::Ownership)?;
                if !outline.vars[*slot].kind.is_reference() || v.parent != State::Full(*receipt) {
                    return Err(Error::Ownership);
                }
                last_use.insert((*receipt, None), id);
                continue;
            }
            Action::Read {
                source,
                field,
                receipt,
                ..
            }
            | Action::Borrow {
                source,
                field,
                receipt,
                ..
            } => {
                let slot = source.slot;
                let v = revisions[slot].last().ok_or(Error::Ownership)?;
                let k = field.as_ref().map(|f| f.index);
                let tracked = !v.children.is_empty();
                if v.state(if tracked { k } else { None })? != State::Full(*receipt) {
                    return Err(Error::Ownership);
                }
                // A later child access always needs the root. The
                // converse holds for *all* still installed children.
                last_use.insert((v.root()?, None), id);
                let members = outline.vars[slot].owned();
                for (i, s) in v.children.iter().enumerate() {
                    if members.meet(k, Some(i)) {
                        let (State::Full(value) | State::Partial(value)) = *s else {
                            return Err(Error::Ownership);
                        };
                        last_use.insert((value, Some(i)), id);
                    }
                }
                if matches!(
                    e.action,
                    Action::Read {
                        mode: Mode::Move,
                        ..
                    }
                ) {
                    let mut children = v.children.clone();
                    let parent = match k {
                        Some(i) => {
                            if !extractable(&outline.vars[slot], i) {
                                return Err(Error::Ownership);
                            }
                            for (j, s) in children.iter_mut().enumerate() {
                                if members.contains_path(Some(i), j) {
                                    *s = State::Moved(id);
                                } else if members.contains_path(Some(j), i) {
                                    let (State::Full(r) | State::Partial(r)) = *s else {
                                        return Err(Error::Ownership);
                                    };
                                    *s = State::Partial(r);
                                }
                            }
                            State::Partial(v.root()?)
                        }
                        None => {
                            children.fill(State::Moved(id));
                            State::Moved(id)
                        }
                    };
                    let revision = Revision {
                        at: id,
                        parent,
                        children,
                    };
                    if let Some(taken) = k {
                        let case = members[taken].path[0];
                        balances.remaining.insert(
                            id,
                            revision
                                .kept()
                                .filter(|p| !members.sum() || members[p.index].path[0] == case)
                                .collect(),
                        );
                    }
                    revisions[slot].push(revision);
                }
                continue;
            }
            Action::WriteField { target, field, .. } => {
                let slot = target.slot;
                let prior = revisions[slot].last().ok_or(Error::Ownership)?;
                let root = prior.root()?;
                // Storing into an existing object needs that object,
                // but neither the old child nor any sibling.
                last_use.insert((root, None), id);
                let mut children = prior.children.clone();
                let members = outline.vars[slot].owned();
                for i in (0..children.len()).rev() {
                    if members.contains_path(Some(field.index), i) {
                        children[i] = State::Full(id);
                    } else if members.contains_path(Some(i), field.index) {
                        let (State::Full(r) | State::Partial(r)) = children[i] else {
                            return Err(Error::Ownership);
                        };
                        last_use.insert((r, Some(i)), id);
                        children[i] = if members
                            .subtree(Some(i))
                            .skip(1)
                            .any(|j| matches!(children[j], State::Moved(_)))
                        {
                            State::Partial(r)
                        } else {
                            State::Full(r)
                        };
                    }
                }
                let parent = if children.iter().any(|v| matches!(v, State::Moved(_))) {
                    State::Partial(root)
                } else {
                    State::Full(root)
                };
                let revision = Revision {
                    at: id,
                    parent,
                    children,
                };
                balances.remaining.insert(id, revision.kept().collect());
                revisions[slot].push(revision);
                continue;
            }
            Action::Drop {
                value,
                cause: Cause::Field { slot, index },
            } => {
                let v = revisions[*slot].last().ok_or(Error::Ownership)?;
                let members = outline.vars[*slot].owned();
                if !matches!(v.state(Some(*index))?, State::Full(r)|State::Partial(r) if r==*value)
                {
                    return Err(Error::RuntimeDrop);
                }
                let due: Vec<_> = v
                    .kept()
                    .filter(|p| members.unit(Some(*index), p.index))
                    .collect();
                if due.is_empty() {
                    return Err(Error::RuntimeDrop);
                }
                balances.drops.insert(id, due);
                continue;
            }
            Action::Drop {
                value,
                cause: Cause::Exit(slot) | Cause::Replace(slot),
            } => {
                let var = &outline.vars[*slot];
                let v = revisions[*slot].last().ok_or(Error::Ownership)?;
                if !matches!(v.parent, State::Full(r) | State::Partial(r) if r==*value) {
                    return Err(Error::Ownership);
                }
                if var.owned().sum() {
                    if balances
                        .ladders
                        .get(value)
                        .is_some_and(|rows| !rows.0.values().any(super::Payment::retained))
                    {
                        return Err(Error::RuntimeDrop);
                    }
                } else if !var.owned().is_empty() && !var.kind.destructor() {
                    let fields: Vec<_> = v
                        .kept()
                        .filter(|p| var.members.unit(None, p.index))
                        .collect();
                    if fields.is_empty() {
                        return Err(Error::RuntimeDrop);
                    }
                    balances.drops.insert(id, fields);
                }
                continue;
            }
            _ => {}
        }
        let (slot, state) = match e.action {
            Action::Empty { slot } => (slot, State::Empty),
            Action::Enter { slot } => (slot, State::Full(id)),
            Action::Write { target, .. } => (target.slot, State::Full(id)),
            _ => continue,
        };
        if matches!(state, State::Full(_)) {
            installed[slot] = true;
        }
        let children = vec![state; outline.vars[slot].owned().len()];
        revisions[slot].push(Revision {
            at: id,
            parent: state,
            children,
        });
    }

    let mut gaps = Vec::new();
    for range in &outline.intervals {
        let starts = insertions(file, range)?
            .into_iter()
            .map(|(first, last)| (first, last, None));
        let inline = range
            .left
            .filter(|s| s.last == range.next.first)
            .map(|s| (s.last, s.last, Some(s.end)));
        for (first, last, inline) in starts.chain(inline) {
            let point = inline.unwrap_or(range.start);
            let cut = parts.partition_point(|&part| part <= point);
            let mut active = Vec::new();
            let mut lookup = std::collections::HashMap::new();
            for (slot, var) in outline.vars.iter().enumerate() {
                if var.subject.is_none()
                    && var.entered
                    && var.declared.end <= point
                    && point < var.scope.end
                {
                    active.push(slot);
                    lookup.insert(&var.name, slot);
                }
            }
            let mut slots = vec![];
            for &slot in &active {
                let var = &outline.vars[slot];
                let changes = &revisions[slot];
                let n = changes.partition_point(|change| change.at < cut);
                let current = &changes[n.checked_sub(1).ok_or(Error::Scope)?];
                let state = current.parent;
                let winner = lookup[&var.name];
                let hidden_by = (winner != slot).then_some(winner);
                let read = hidden_by.is_none() && matches!(state, State::Full(_));
                let take = var.kind.moves().then(|| {
                    read && matches!(state,State::Full(id)
                        if last_use.get(&(id,None)).is_none_or(|&k|k<cut))
                });
                let mut fields = vec![];
                let writable = match var.kind {
                    Kind::Value(_) => var.mutable,
                    Kind::Mutable(_) => true,
                    Kind::Shared(_) => false,
                };
                for (i, member) in var.members.iter().enumerate() {
                    let child = match var.kind {
                        Kind::Value(_) => current.children[i],
                        _ => state,
                    };
                    let visible = hidden_by.is_none() && !var.members.sum() && member.visible;
                    let read = visible && matches!(child, State::Full(_));
                    fields.push(Answer {
                        state: child,
                        fields: vec![],
                        hidden_by,
                        demands: vec![],
                        invalid: None,
                        interference: None,
                        read,
                        exclusive: writable && read,
                        through: None,
                        take: member.moves().then(|| {
                            extractable(var, i)
                                && read
                                && matches!(child, State::Full(id)
                            if last_use.get(&(id,Some(i))).is_none_or(|&k|k<cut))
                        }),
                        assign: visible
                            && writable
                            && matches!(state, State::Full(_) | State::Partial(_))
                            && (var.kind.is_reference()
                                || var.members.parent_of(i).is_none_or(|parent| {
                                    matches!(
                                        current.children[parent],
                                        State::Full(_) | State::Partial(_)
                                    )
                                })),
                    });
                }
                slots.push(Answer {
                    fields,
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
            gaps.push(Gap {
                subjects: Default::default(),
                inline,
                first,
                last,
                cut,
                active,
                slots,
            });
        }
    }
    let mut by_end = std::collections::BTreeMap::new();
    let key = |s: crate::steps::Site| (s.end, std::cmp::Reverse(s.start));
    // Equal ends are common. Finish the braced body first, then
    // the enclosing pattern. A bare expression owns its last token.
    for (block, statements, arm) in outline
        .blocks
        .iter()
        .map(|(s, v)| (*s, v.clone(), false))
        .chain(outline.frames.iter().map(|s| (*s, vec![], true)))
    {
        let close = Close {
            block,
            statements,
            arm,
            slots: vec![],
            cut: parts.partition_point(|&p| p < block.end || arm && p == block.end),
            outer: block == outline.block,
        };
        if by_end.insert(key(block), close).is_some() {
            return Err(Error::Scope);
        }
    }
    for (slot, var) in outline.vars.iter().enumerate() {
        if !var.entered {
            if !revisions[slot].is_empty() || by_end.contains_key(&key(var.scope)) {
                return Err(Error::Scope);
            }
            continue;
        }
        let frame = by_end.get_mut(&key(var.scope)).ok_or(Error::Scope)?;
        if frame.block != var.scope || frame.arm != var.arm {
            return Err(Error::Scope);
        }
        frame.slots.push(slot);
    }
    // The first creation of storage or receipt determines the
    // destruction order. A pattern can reverse lexical order.
    for c in by_end.values_mut() {
        for &s in &c.slots {
            if revisions[s].is_empty() {
                return Err(Error::Scope);
            }
        }
        c.slots.sort_by_key(|&s| revisions[s][0].at);
    }
    // Several arm frames can finish on the same byte. An
    // enclosing frame drops its values and retires its pointers
    // after the inner frame has done both.
    for c in by_end.values_mut().filter(|c| c.arm) {
        while let Some(i) = c.cut.checked_sub(1).filter(|&i| parts[i] == c.block.end) {
            let (Action::Retire { slot }
            | Action::Drop {
                cause: Cause::Exit(slot),
                ..
            }) = events[i].action
            else {
                break;
            };
            let enclosing = outline.vars[slot].scope;
            if key(enclosing) <= key(c.block) {
                break;
            }
            c.cut = i;
        }
    }
    let closes: Vec<_> = by_end.into_values().collect();
    silent_reads(outline, &events, &revisions)?;
    let mut exit = vec![];
    for (slot, mut changes) in revisions.into_iter().enumerate() {
        let Some(last) = changes.pop() else {
            if outline.vars[slot].entered {
                return Err(Error::Scope);
            }
            exit.push(State::Empty);
            let n = outline.vars[slot].owned().len();
            if n != 0 {
                balances.exit.insert(slot, vec![State::Empty; n]);
            }
            continue;
        };
        exit.push(last.parent);
        if !last.children.is_empty() {
            let mut children = last.children;
            let members = outline.vars[slot].owned();
            if members.sum() && matches!(last.parent, State::Partial(_)) {
                let active = members
                    .iter()
                    .zip(&children)
                    .find(|(m, s)| m.transfer.is_none() && matches!(s, State::Partial(_)))
                    .ok_or(Error::Ownership)?
                    .0
                    .path[0];
                for (m, s) in members.iter().zip(&mut children) {
                    if m.path[0] != active {
                        *s = State::Empty
                    }
                }
            }
            balances.exit.insert(slot, children);
        }
    }
    Ok(History {
        turns,
        parts: balances,
        shared: Default::default(),
        events,
        gaps,
        closes,
        exit,
    })
}
