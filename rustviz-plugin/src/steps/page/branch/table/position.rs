//! Positions before packing. In particular the destination of
//! a choice is different from a supplier in one of its arms.
use super::*;
use history::{Cause, Element, Input};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Span(pub usize, pub usize);

impl From<Site> for Span {
    fn from(s: Site) -> Self {
        Self(s.start, s.end)
    }
}

pub(super) type Leg = (Span, usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Position {
    // A declaration or a return can have a supplier in either
    // alternative. For a join this is already the enclosing arm.
    pub leg: Option<Leg>,
    pub role: Operation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Operation {
    Enter(Slot),
    Empty(Slot),
    Mention(Span),
    Read(Span),
    Load(Span),
    DropThrough(Span),
    Store(Span),
    Borrow(Span),
    Inspect(Slot),
    Retire(Slot),
    Compute(Span),
    Complete(Span),
    Call(Span),
    Build(Span),
    Save(Span),
    Write(Span),
    Discard(Span),
    Tested(Span),
    Return,
    Split(Span),
    Entrance(Leg),
    Join(Span),
    Close(Span),
    LeaveScope(Span, Span),
    Break(Span),
    Question(usize),
    Element(Span, usize),
    Literal(Span),
}

/// All indices here belong to one history. A simultaneous end
/// and a conditional destruction are consequences of a position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Local {
    Event(Id),
    Split(usize),
    Entrance(usize),
    Join(usize),
    Close(usize),
    Break,
    Question(usize),
    Element(Id, usize),
    Literal(Id),
}

fn producer(h: &History, k: Id) -> Result<Span> {
    Ok(match &h.events[k].action {
        Action::Call { path, .. } => (*path).into(),
        Action::Read { source, .. } => source.token.into(),
        Action::Build { shape, .. } => shape.head.into(),
        _ => bail!("no producer of a temporary"),
    })
}

fn event(h: &History, k: Id) -> Result<Option<Operation>> {
    use Action::*;
    use Operation as O;
    Ok(Some(match &h.events[k].action {
        Enter { slot } => O::Enter(*slot),
        Empty { slot } => O::Empty(*slot),
        Mention { source, .. } => O::Mention(source.token.into()),
        Read { source, .. } => O::Read(source.token.into()),
        Load { source, .. } => O::Load(source.token.into()),
        DropThrough { target, .. } => O::DropThrough(target.token.into()),
        Store { target, .. } => O::Store(target.token.into()),
        Borrow { source, .. } => O::Borrow(source.token.into()),
        Inspect { slot, .. } => O::Inspect(*slot),
        Retire { slot } => O::Retire(*slot),
        Compute { site, .. } => O::Compute((*site).into()),
        Complete { call } => O::Complete(producer(h, *call)?),
        Call { path, .. } => O::Call((*path).into()),
        Build { shape, .. } => O::Build(shape.head.into()),
        Save { choice, .. } => O::Save((*choice).into()),
        Write { target, .. } => O::Write(target.token.into()),
        Unused { value }
        | Drop {
            value,
            cause: Cause::Discard,
        } => O::Discard(producer(h, *value)?),
        Drop {
            cause: Cause::Test { turn, .. },
            ..
        } => O::Tested(h.turns[*turn].fork.extent.into()),
        Drop {
            cause: Cause::Replace(_) | Cause::Exit(_),
            ..
        } => return Ok(None),
        Return { .. } => O::Return,
    }))
}

impl Arrival<'_> {
    pub(super) fn positions(self, file: &File) -> Result<Vec<(Position, Local)>> {
        use Operation as O;
        let h = self.history;
        let jump = h.piece.as_ref().and_then(|p| p.departure);
        let abandoned = |b: Site| {
            jump.filter(|d| {
                d.target.start < b.start && b.start <= d.site.start && d.site.end <= b.end
            })
        };
        let mut sequence = vec![];
        // At a cut the syntax orders empty interiors and nested
        // exits. Close the inner choice first even in an else-if
        // with the very same final byte.
        for (i, t) in h.turns.iter().enumerate() {
            if t.start < self.first {
                continue;
            }
            let test = t.fork.test.end;
            let site = t.fork.extent.into();
            sequence.push(((t.start, test, 1), O::Split(site), Local::Split(i)));
            sequence.push((
                (t.start, test, 2),
                O::Entrance((site, t.arm)),
                Local::Entrance(i),
            ));
        }
        for (i, t) in h.turns.iter().enumerate().rev() {
            if t.start >= self.first {
                let site = t.fork.extent;
                // A structural join closes the chosen arm in this word.
                // Every scope left by the jump is paid *inside* it.
                let last = jump
                    .filter(|d| site.start < d.site.start && d.site.end <= site.end)
                    .map_or(t.end, |d| d.end);
                sequence.push(((last, site.end, 3), O::Join(site.into()), Local::Join(i)));
            }
        }
        for (i, c) in h.closes.iter().enumerate() {
            if c.cut >= self.first {
                let (at, role) = match abandoned(c.block) {
                    Some(d) => (d.site.end, O::LeaveScope(c.block.into(), d.site.into())),
                    None => (c.block.end, O::Close(c.block.into())),
                };
                sequence.push(((c.cut, at, 0), role, Local::Close(i)));
            }
        }
        if let Some(d) = jump {
            sequence.push((
                (d.end, d.site.end, 2),
                O::Break(d.site.into()),
                Local::Break,
            ));
        }
        for (i, g) in h.gaps.iter().enumerate() {
            if g.cut >= self.first {
                let at = g.byte(&file.lines);
                sequence.push(((g.cut, at, 4), O::Question(at), Local::Question(i)));
            }
        }
        for (k, e) in h.events.iter().enumerate().skip(self.first) {
            // A choice can supply a reference before a private
            // reborrow fills the destination. Keep the mark with
            // that supply, inside each enclosing arm and block.
            let supplied = |leaf: Site| {
                let contains = |s: Site| s.start <= leaf.start && leaf.end <= s.end;
                let cut = h
                    .closes
                    .iter()
                    .filter(|c| contains(c.block))
                    .map(|c| c.cut)
                    .chain(
                        h.turns
                            .iter()
                            .filter(|t| contains(t.fork.extent))
                            .map(|t| t.end),
                    )
                    .fold(k, usize::min);
                (cut, leaf.end, 1)
            };
            if let Some(op) = event(h, k)? {
                let at = match (e.arm_value, &e.action) {
                    (Some(leaf), Action::Return { .. }) => supplied(leaf),
                    // A saved reference occupies the supplying
                    // position on every arm, even when only a
                    // literal needs a visible sign there.
                    (Some(leaf), Action::Save { result, .. }) if result.is_reference() => {
                        supplied(leaf)
                    }
                    _ => (k, usize::MAX, 0),
                };
                sequence.push((at, op, Local::Event(k)));
            }
            if let Action::Build { shape, fields, .. } = &e.action {
                for (n, field) in fields.iter().enumerate() {
                    if let Element::Constant { cut, .. } = field.element {
                        if cut >= self.first {
                            sequence.push((
                                (cut, field.field.expression.end, 1),
                                O::Element(shape.head.into(), n),
                                Local::Element(k, n),
                            ));
                        }
                    }
                }
            }
            // A literal address needs an explicit position in
            // its arm even if its installation follows the join.
            if let (
                Some(leaf),
                Action::Write {
                    input: Input::Constant,
                    ..
                },
            ) = (e.arm_value, &e.action)
            {
                if h.shared.references.contains_key(&k) {
                    let at = supplied(leaf);
                    if at.0 >= self.first {
                        sequence.push((at, O::Literal(leaf.into()), Local::Literal(k)));
                    }
                }
            }
        }
        sequence.sort_by_key(|entry| entry.0);
        let mut inside = vec![];
        let mut word = Vec::with_capacity(sequence.len());
        for (_, role, item) in sequence {
            match role {
                O::Join(at) => {
                    let (open, _) = inside.pop().context("unmatched join")?;
                    ensure!(open == at, "crossing choices");
                }
                O::Entrance(leg) => inside.push(leg),
                _ => {}
            }
            word.push((
                Position {
                    leg: inside.last().copied(),
                    role,
                },
                item,
            ));
        }
        ensure!(inside.is_empty(), "missing join");
        Ok(word)
    }
}
