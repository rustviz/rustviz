//! Verify incidence and separation at the measured coordinates.
//! No placement search. A routed mark must actually touch the right
//! endpoints, and there must be room for its whole path.
use super::captions::Fact;
use super::*;
use crate::steps::words::EndCause;
use unicode_width::UnicodeWidthStr;

mod calls;

type Point = (Px, Px);
// At a common byte and cut, an entire close precedes the fork.
// Ranks within it cannot double as another kind of boundary.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    Close(usize),
    Literal,
    Split,
    Leave,
    Jump,
    Resumed,
    Entrance(usize),
    Join(std::cmp::Reverse<usize>),
    Event,
    Release(usize),
}
type Stamp = (Id, usize, Phase);

fn cut(p: Subject) -> Px {
    match p {
        Subject::Call(_) => 10,
        Subject::Build(_, n) => 9 + 6 * n.to_string().len() as Px,
        _ => 6,
    }
}

fn call_loan(word: &Claim) -> bool {
    matches!(
        word,
        Claim::CallBorrow { .. }
            | Claim::Release {
                why: EndCause::Call(_) | EndCause::Unused(_) | EndCause::AfterCopy,
                ..
            }
    )
}

fn arm(port: Subject, word: &Claim) -> Px {
    if let Claim::FieldBorrow { place, .. } = word {
        return 34 + 14 * place.width() as Px;
    }
    match port {
        Subject::Call(_) if call_loan(word) => 50,
        Subject::Build(..) => cut(port) + 26,
        _ => 34,
    }
}

pub(super) struct Bounds {
    pub left: Px,
    pub right: Px,
}

impl Bounds {
    pub fn include(&mut self, left: Px, right: Px) {
        self.left = self.left.min(left);
        self.right = self.right.max(right);
    }
}

pub(super) struct Geometry {
    pub bounds: Bounds,
    pub columns: BTreeMap<Slot, Px>,
    pub rightmost_lane: Option<Px>,
    /// Measured stem ring and tip height for the selected issue.
    pub joint: Option<(Px, Px, Px)>,
    // At a cut, inner closures precede outer ones and all precede
    // the next instruction. Several can have no intervening drop.
    order: BTreeMap<Stamp, Px>,
    literals: BTreeMap<Fact, Stamp>,
    deliveries: BTreeMap<Id, Stamp>,
    reserved: BTreeMap<Stamp, Stamp>,
    count: usize,
    releases: Vec<Stamp>,
    storage: BTreeSet<Stamp>,
    // Last argument -> first direct borrow height on each column.
    joined: BTreeMap<Id, BTreeMap<Slot, Px>>,
    closed: BTreeMap<Slot, Px>,
    closing: BTreeMap<Slot, (usize, usize)>,
    barriers: BTreeSet<Id>,
    events: BTreeMap<(Slot, Id), Point>,
    dots: BTreeMap<Px, BTreeSet<Px>>,
    // Open horizontal spans. Only a common endpoint can be shared.
    spans: BTreeMap<Px, Vec<(Px, Px)>>,
    signs: BTreeMap<Px, BTreeMap<Px, Px>>,
    pending: BTreeMap<Point, (Subject, Id)>,
    // Measured centres in source and target order. Event order
    // can differ from the document order of the arrow elements.
    endpoints: BTreeMap<Id, (Px, Px)>,
    /// Later of two successive transfers meeting at one sign -> call.
    meetings: BTreeMap<Id, Id>,
}

impl Geometry {
    fn last_lane(&self) -> Option<Px> {
        self.rightmost_lane
            .or_else(|| self.columns.last_key_value().map(|(_, &x)| x))
    }
    pub fn new(width: Px, h: &Facts<'_>, c: &Contract) -> Result<Self> {
        let mut literals = BTreeMap::new();
        for (id, e) in h.events.iter().enumerate() {
            if let history::Action::Build { fields, .. } = &e.action {
                for (i, f) in fields.iter().enumerate() {
                    if c.direct_literals.contains(&(id, i)) {
                        continue;
                    }
                    if let history::Element::Constant { cut, .. } = f.element {
                        literals.insert(
                            Fact::Element(id, i),
                            (cut, f.field.expression.end, Phase::Literal),
                        );
                    }
                }
            }
        }
        let at = |fact| match fact {
            Fact::Event(i) => Ok((i, usize::MAX, Phase::Event)),
            _ => literals.get(&fact).copied().context("unknown input time"),
        };
        let mut reserved = BTreeMap::new();
        for (&payment, &group) in &c.groups {
            ensure!(
                reserved.insert(at(payment)?, at(group)?).is_none(),
                "overlapping payments"
            );
        }
        Ok(Self {
            literals,
            deliveries: c
                .deliveries
                .iter()
                .map(|(&k, &(i, b))| {
                    (
                        k,
                        (
                            i,
                            b,
                            if b == usize::MAX {
                                Phase::Event
                            } else {
                                Phase::Literal
                            },
                        ),
                    )
                })
                .collect(),
            reserved,
            bounds: Bounds {
                left: width,
                right: 0,
            },
            columns: BTreeMap::new(),
            rightmost_lane: None,
            order: BTreeMap::new(),
            count: h.events.len(),
            releases: h
                .shared
                .ends
                .iter()
                .enumerate()
                .map(|(id, e)| match e.point {
                    history::End::Use(u) => {
                        // A direct copy and its first receipt are the
                        // same instruction. Its release follows both.
                        let after = match h.events[u.after].action {
                            history::Action::Load {
                                direct: Some(_), ..
                            } => u.after + 1,
                            _ => u.after,
                        };
                        (after, usize::MAX, Phase::Release(c.release_rank[id]))
                    }
                    history::End::Entry { turn, .. } => {
                        let t = &h.turns[turn];
                        // After a failed loop test the ends stand past
                        // the exit port, and the drop of a tested value
                        // stands before it.
                        (
                            if h.fails(turn) { t.end } else { t.start },
                            t.fork.test.end,
                            Phase::Entrance(c.release_rank[id]),
                        )
                    }
                })
                .collect(),
            joint: None,
            storage: BTreeSet::new(),
            joined: BTreeMap::new(),
            closed: BTreeMap::new(),
            barriers: h
                .closes
                .iter()
                .map(|c| c.cut)
                .chain(h.gaps.iter().map(|g| g.cut))
                .chain(
                    h.shared
                        .ends
                        .iter()
                        .filter_map(|e| e.last().map(|u| u.after + 1)),
                )
                .chain(h.turns.iter().flat_map(|t| [t.start, t.end]))
                .collect(),
            closing: h
                .closes
                .iter()
                .flat_map(|c| {
                    c.slots
                        .iter()
                        .rev()
                        .enumerate()
                        .map(|(rank, &s)| (s, (c.block.end, if h.joined() { rank } else { 0 })))
                })
                .collect(),
            events: BTreeMap::new(),
            dots: BTreeMap::new(),
            spans: BTreeMap::new(),
            signs: BTreeMap::new(),
            pending: BTreeMap::new(),
            endpoints: BTreeMap::new(),
            meetings: BTreeMap::new(),
        })
    }

    pub fn payment(&mut self, fact: Fact, y: Px) -> Result<()> {
        match fact {
            Fact::Event(i) => self.date(i, y),
            Fact::Element(..) => {
                let when = *self.literals.get(&fact).context("unknown immediate")?;
                ensure!(
                    self.order.insert(when, y).is_none_or(|old| old == y),
                    "split input"
                );
                Ok(())
            }
            _ => bail!("unexpected payment"),
        }
    }

    pub fn release(&self, end: Id) -> Result<Id> {
        ensure!(end < self.releases.len(), "missing release");
        Ok(self.count + end)
    }

    // Read each receipt's extent from its own column. A
    // change in another column can invalidate this value.
    // A loss at the next dot has an empty interval exactly
    // when that *same transfer* supplied the new value.
    pub fn losses(
        &self,
        h: &Facts<'_>,
        omitted: &BTreeSet<Slot>,
    ) -> Result<BTreeMap<Slot, BTreeMap<Px, Px>>> {
        use history::{Action, Input, Loss};
        let mut result = BTreeMap::<_, BTreeMap<_, _>>::new();
        let mut following = BTreeMap::new();
        let mut inherited = BTreeSet::new();
        for (&id, r) in h.shared.references.iter().rev() {
            let s = r.slot;
            if omitted.contains(&s) {
                continue;
            }
            if id < h.first {
                // Only the latest reaching name has a stroke here.
                // An earlier loss starts at the arrival itself.
                if !inherited.insert(s)
                    || h.events[id + 1..h.first].iter().any(|e| {
                        matches!(e.action,
                        Action::Read{receipt,mode:history::Mode::Move,..} if receipt==id)
                    })
                {
                    continue;
                }
                if r.lost.is_some_and(|l| h.prior_loss(id, l)) {
                    let end = following.get(&s).map_or(Px::MAX, |&(_, n)| n);
                    result.entry(s).or_default().insert(Px::MIN, end);
                    continue;
                }
            }
            let y = if id < h.first {
                Px::MIN
            } else {
                self.event_height(id)?
            };
            let next = following.insert(s, (id, y));
            let end = next.map_or(Px::MAX, |(_, n)| n);
            ensure!(y < end, "coincident receipts");
            let Some(lost) = r.lost else { continue };
            let at = self.invalid(h, r, lost)?;
            if let Some((write, _)) = next.filter(|&(_, n)| n == at) {
                let (Loss::Borrow(k) | Loss::SharedBorrow(k) | Loss::Read(k) | Loss::Move(k)) =
                    lost
                else {
                    bail!("unrelated loss at next receipt")
                };
                ensure!(
                    matches!(h.events[write].action,
                        Action::Write {target, input: Input::From(i), .. } if target.slot==s && i==k)
                        && self.events.get(&(s, k)).is_some_and(|&(_, v)| v == at),
                    "receipt without the interfering transfer"
                );
            } else {
                ensure!(
                    y < at && at < end && result.entry(s).or_default().insert(at, end).is_none(),
                    "loss outside its receipt"
                );
            }
        }
        Ok(result)
    }

    fn invalid(
        &self,
        h: &Facts<'_>,
        reference: &history::Reference,
        loss: history::Loss,
    ) -> Result<Px> {
        use history::Loss::*;
        match loss {
            Move(k) | Replace(k) | Borrow(k) | Read(k) | SharedBorrow(k) | Reservation(k)
            | Update(k) => self.order.get(&(k, usize::MAX, Phase::Event)),
            Activation(call) => {
                let k = reference.obstacle().context("no local supplier")?;
                let owner = h.shared.loans[&k].owner;
                // Read either a distinct end dot or the unique direct
                // arrow on this column. Never use the call result date.
                let (&id,_)=h.shared.arguments.iter().find(|&(id,w)|w.call==call &&
                    matches!(h.events[*id].action,history::Action::Borrow {source,access,..}
                        if source.slot==owner && access.kind==history::BorrowKind::Reserved))
                    .context("no activating argument")?;
                let end = h
                    .shared
                    .ends
                    .iter()
                    .position(|e| e.issue == id)
                    .context("no return")?;
                self.events
                    .get(&(owner, self.release(end)?))
                    .or_else(|| self.events.get(&(owner, id)))
                    .map(|(_, y)| y)
            }
            Close(s) => self.closed.get(&s),
        }
        .copied()
        .context("missing cause of invalidation")
    }

    fn stamp(&self, index: Id) -> Result<Stamp> {
        Ok(if let Some(end) = index.checked_sub(self.count) {
            *self.releases.get(end).context("unaccounted release")?
        } else {
            self.deliveries
                .get(&index)
                .copied()
                .unwrap_or((index, usize::MAX, Phase::Event))
        })
    }

    pub fn date(&mut self, index: Id, y: Px) -> Result<()> {
        let key = self.stamp(index)?;
        ensure!(
            self.order.insert(key, y).is_none_or(|old| old == y),
            "inconsistent tracks"
        );
        Ok(())
    }

    // A false test enters the continuation at the far port. An
    // entrance release is below this port, not above a common join.
    pub fn leaving(&mut self, h: &Facts<'_>, split: Px, port: Px) -> Result<()> {
        let t = &h.turns[0];
        // A failed while-let can still owe the drop of its tested
        // input. That end lies between the decision and the exit.
        let skip = &h.events[t.start..t.end];
        ensure!(
            split < port
                && (skip.is_empty()
                    || (skip.len() == 1
                        && matches!(skip[0].action, history::Action::Drop {
                value, cause: history::Cause::Test { turn: 0, .. }
            } if t.input == history::Input::From(value)))),
            "operation outside failed test"
        );
        for (cut, phase, y) in [(t.start, Phase::Split, split), (t.end, Phase::Leave, port)] {
            ensure!(
                self.order
                    .insert((cut, t.fork.test.end, phase), y)
                    .is_none(),
                "repeated while exit"
            );
        }
        Ok(())
    }

    pub fn jump(
        &mut self,
        d: history::Departure,
        end: usize,
        from: Px,
        resumed: Option<Px>,
    ) -> Result<()> {
        // The jump follows the closes, including the empty ones.
        // A continue has no later operation in this visit.
        ensure!(
            self.order.insert((d.end, end, Phase::Jump), from).is_none(),
            "repeated jump"
        );
        if let Some(to) = resumed {
            ensure!(
                from < to
                    && self
                        .order
                        .insert((d.end, end, Phase::Resumed), to)
                        .is_none(),
                "wrong resumption"
            );
        }
        Ok(())
    }

    pub fn interrupted(&mut self, t: &history::Turn, top: Option<Px>) -> Result<()> {
        if let Some(y) = top {
            ensure!(
                self.order
                    .insert((t.start, t.fork.test.end, Phase::Split), y)
                    .is_none(),
                "repeated split"
            );
        }
        Ok(())
    }

    pub fn boundaries(
        &mut self,
        index: usize,
        t: &history::Turn,
        top: Option<Px>,
        bottom: Px,
    ) -> Result<()> {
        let split = (t.start, t.fork.test.end, Phase::Split);
        let join = (
            t.end,
            t.fork.extent.end,
            Phase::Join(std::cmp::Reverse(index)),
        );
        if let Some(y) = top {
            ensure!(self.order.insert(split, y).is_none(), "repeated split");
        }
        ensure!(self.order.insert(join, bottom).is_none(), "repeated join");
        Ok(())
    }

    // A call or comparison can supply a test without a named
    // result. Check every paid mark up to dispatch. Each required
    // input still owes its own mark in the ordinary inventory.
    pub fn test(&self, t: &history::Turn, top: Px, bottom: Px) -> Result<()> {
        let split = (t.start, t.fork.test.end, Phase::Split);
        ensure!(
            self.order
                .range(..split)
                .all(|(_, y)| top < *y && *y < bottom),
            "test outside the loop"
        );
        Ok(())
    }

    pub fn event_height(&self, id: Id) -> Result<Px> {
        self.order
            .get(&self.stamp(id)?)
            .copied()
            .context("undated transfer")
    }

    pub fn dot(&mut self, s: Slot, x: Px, y: Px, changes: &[Change]) -> Result<()> {
        ensure!(self.dots.entry(y).or_default().insert(x), "overlaid dots");
        for effect in changes {
            if let Fact::Release(end) = effect.words[0].fact {
                self.date(self.release(end)?, y)?;
            } else if matches!(effect.words[0].fact, Fact::End(_)) {
                self.closed.insert(s, y);
                let &(end, rank) = self.closing.get(&s).context("missing scope")?;
                let key = (effect.order, end, Phase::Close(rank));
                if let Some(Fact::Storage(first, n)) = effect.words.get(1).map(|w| w.fact) {
                    ensure!(
                        n != 0 && effect.words.len() == 2,
                        "empty or split storage end"
                    );
                    self.storage.insert(key);
                    for id in first..first + n {
                        let event = self.release(id)?;
                        ensure!(
                            self.releases[id].0 < effect.order
                                && self.events.insert((s, event), (x, y)).is_none(),
                            "misdated storage end"
                        );
                    }
                }
                ensure!(
                    self.order.insert(key, y).is_none_or(|at| at == y),
                    "split closure"
                );
            } else {
                if let Some(k) = effect.destruction {
                    // The first conflict and installation are at one
                    // height, even if the loan ended much earlier.
                    self.date(k, y)?;
                }
                if !matches!(effect.words[0].fact, Fact::Element(..)) || effect.words.len() > 1 {
                    self.date(effect.order, y)?;
                }
            }
            for sentence in &effect.words {
                if matches!(sentence.fact, Fact::Event(_) | Fact::Element(..)) {
                    self.payment(sentence.fact, y)?;
                }
                let id = match sentence.fact {
                    Fact::Event(i) => i,
                    Fact::Direct(i, end) => {
                        let (after, _, Phase::Release(_)) = self.releases[end] else {
                            bail!("a direct call ending on entry")
                        };
                        let last = after.checked_sub(1).context("no call argument")?;
                        self.joined.entry(last).or_default().entry(s).or_insert(y);
                        i
                    }
                    Fact::Release(k) => self.release(k)?,
                    _ => continue,
                };
                ensure!(
                    self.events.insert((s, id), (x, y)).is_none(),
                    "repeated event at dot"
                );
            }
        }
        Ok(())
    }

    // Never grant a write between the first direct borrow and
    // the last input, even if that input is on another column.
    pub fn time(&self, id: Id) -> Result<Px> {
        self.event_height(id)
    }

    // Read the two ends of the restriction. A direct payment is
    // made by the last input. A restriction killed by storage death
    // reaches precisely the closing dot of its own pointer.
    pub fn loan(
        &self,
        slot: Slot,
        index: Id,
        end: &history::LoanEnd,
        first: Id,
    ) -> Result<(Px, Px)> {
        let a = if end.issue < first {
            0
        } else {
            self.time(end.issue)?
        };
        let stamp = self.releases[index];
        let after = stamp.0;
        let b = if let Some(history::Holder::Storage { slot: s, .. }) = end.last().map(|u| u.by) {
            ensure!(s == slot, "other pointer closed");
            *self.closed.get(&s).context("missing storage end")?
        } else if let Some(&y) = self.order.get(&stamp) {
            y
        } else {
            let last = after.checked_sub(1).context("impossible call")?;
            ensure!(
                self.joined
                    .get(&last)
                    .is_some_and(|owners| owners.contains_key(&slot)),
                "missing release"
            );
            self.time(last)?
        };
        ensure!(a <= b, "loan running backwards");
        Ok((a, b))
    }

    pub fn joined_loans(
        &self,
        slot: Slot,
        states: &mut BTreeMap<Px, Option<Access>>,
    ) -> Result<()> {
        for (&last, starts) in &self.joined {
            let Some(&a) = starts.get(&slot) else {
                continue;
            };
            let b = self.event_height(last)?;
            ensure!(a <= b, "argument before its borrow");
            // The description can change when the brush does not.
            if let Some((_, &state)) = states.range(a..b).next_back() {
                states.entry(b).or_insert(state);
            }
            for (_, state) in states.range_mut(a..b) {
                ensure!(
                    matches!(state, Some(Access::Read | Access::ReadWrite)),
                    "move during a call"
                );
                *state = Some(Access::Read);
            }
        }
        Ok(())
    }

    pub fn sign(&mut self, port: Subject, x: Px, y: Px) -> Result<Option<Id>> {
        let half = cut(port);
        ensure!(
            self.signs.entry(y).or_default().insert(x, half).is_none(),
            "overlaid signs"
        );
        self.bounds.include(x - half, x + half);
        if let Some((expected, id)) = self.pending.remove(&(x, y)) {
            ensure!(port == expected, "wrong arrow sign");
            Ok(Some(id))
        } else {
            // A standalone diamond or ƒ belongs at the edge.
            // marks::signs checks which role the ƒ has here.
            ensure!(
                self.last_lane().is_none_or(|c| c + 52 < x - half),
                "detached sign among columns"
            );
            Ok(None)
        }
    }

    fn anchor(&mut self, port: Subject, event: Id, x: Px, y: Px) -> Result<()> {
        if let Some((old, prior)) = self.pending.insert((x, y), (port, event)) {
            let Subject::Call(id) = port else {
                bail!("two arrows at one diamond")
            };
            ensure!(
                old == port
                    && prior.abs_diff(event) == 1
                    && self.meetings.insert(prior.max(event), id).is_none(),
                "invalid shared sign"
            );
        }
        Ok(())
    }

    fn axis(&self, s: Slot, id: Id) -> Result<Point> {
        self.events
            .get(&(s, id))
            .copied()
            .context("arrow without its dot")
    }

    // The polyline, its hit area and its polygon must agree. Check
    // even the interior vertices of the self-loop against a simple
    // outline. Counting endpoints would admit a doubled-back stroke.
    pub fn route(&mut self, el: Element<'_>, id: Id, t: &Transfer) -> Result<Px> {
        use Subject::*;
        let ([hit, shaft, head], field) = if let Claim::FieldBorrow { place, .. } = &t.word.claim {
            let [hit, shaft, head, label] = children(el)?;
            ([hit, shaft, head], Some((place, label)))
        } else {
            (children(el)?, None)
        };
        let path = shaft.attribute("points").context("no shaft")?;
        let thick = t.moves
            || matches!(t.word.claim, Claim::ReturnBorrow(_))
            || matches!(t.word.claim,Claim::CallBorrow{access,..} | Claim::Borrow{access,..} | Claim::Release{access,..}
            if matches!(access.kind,history::BorrowKind::Mutable|history::BorrowKind::Reserved));
        let mut attrs = vec![
            ("class", "shaft arrow-shaft"),
            ("points", path),
            ("stroke-width", if thick { "4" } else { "2" }),
        ];
        if matches!(
            t.word.claim,
            Claim::Borrow { .. }
                | Claim::ReturnBorrow(_)
                | Claim::FieldBorrow { .. }
                | Claim::CallBorrow { .. }
                | Claim::Release { .. }
                | Claim::SelectedEnd(_)
        ) {
            attrs.push(("stroke-dasharray", "5 3"));
        }
        leaf(shaft, "polyline", &attrs)?;
        leaf(
            hit,
            "polyline",
            &[("class", "hit"), ("stroke-width", "11"), ("points", path)],
        )?;
        let points = path
            .split(' ')
            .map(|p| {
                let (x, y) = p.split_once(',').context("vertex")?;
                Ok((number(x)?, number(y)?))
            })
            .collect::<Result<Vec<Point>>>()?;
        if call_loan(&t.word.claim) {
            ensure!(
                matches!(points.as_slice(),[(x,_),(u,_)] if (x-u).abs()>=9+5*3+3*2),
                "three visible dashes"
            );
        }
        if matches!(t.word.claim, Claim::SelectedEnd(_)) {
            let (Call(_), Slot(slot)) = (t.from, t.to) else {
                bail!("wrong issuing endpoints")
            };
            let (x, y, tip) = self.joint.take().context("no common ring")?;
            let (to, h) = self.axis(slot, id)?;
            ensure!(h == tip && x >= to + 76, "wrong owner or tip");
            // Two 45 degree shoulders leave the open ring. Both
            // the visible and the wider hit path start outside it.
            let inside = if tip < y { y - 5 } else { y + 5 };
            ensure!(
                points == [(x - 5, inside), (x - 36, tip), (to + 6, tip)],
                "detached or reversed tip"
            );
            leaf(
                head,
                "polygon",
                &[
                    ("class", "arrow-head"),
                    ("points", "0,0 -9,-5 -9,5"),
                    (
                        "transform",
                        &format!("translate({} {tip}) rotate(180.000)", to + 6),
                    ),
                ],
            )?;
            self.date(id, tip)?;
            self.anchor(t.from, id, x + 40, y)?;
            self.bounds.include(to - 6, x + 50);
            self.spans.entry(tip).or_default().push((to, x));
            self.spans.entry(y).or_default().push((x, x + 40));
            return Ok(tip);
        }
        let ((a, y), b) = match (t.from, t.to) {
            (Slot(s), Slot(d)) => {
                let from = self.axis(s, id)?;
                let to = self.axis(d, id)?;
                ensure!(from.1 == to.1, "unequal tracks");
                (from, to.0)
            }
            (Slot(s), Call(_) | Caller | Build(..)) => {
                let from = self.axis(s, id)?;
                (from, from.0 - arm(t.to, &t.word.claim))
            }
            (Call(_) | Caller | Build(..), Slot(d)) => {
                let (x, y) = self.axis(d, id)?;
                ((x + arm(t.from, &t.word.claim), y), x)
            }
            (Call(source), Call(target)) => {
                let [(x, y), (u, v)] = points[..] else {
                    bail!("bent call transfer")
                };
                ensure!(
                    id == source
                        && id < target
                        && (t.word.fact == Fact::Event(id)
                            || matches!(t.word.fact, Fact::At(_, _, history::Op::Call)))
                        && v == y
                        && u - x == 24,
                    "short, reversed or misplaced call transfer"
                );
                ((x - 10, y), u + 10)
            }
            (Build(..), Call(_) | Build(..)) | (Call(_), Build(..)) => {
                let &(x, y) = points.first().context("empty sign transfer")?;
                let a = x + cut(t.from);
                let b = x - 24 - cut(t.to);
                ((a, y), b)
            }
            (Literal | Call(_) | Build(..), Caller) => {
                let &(x, y) = points.first().context("empty return")?;
                let a = x + match t.from {
                    Literal => 5,
                    Call(_) => 9,
                    _ => cut(t.from),
                };
                let b = a - arm(t.from, &t.word.claim);
                ensure!(
                    self.last_lane().is_none_or(|c| c + 52 < b),
                    "return among unrelated columns"
                );
                ((a, y), b)
            }
            _ => bail!("invalid endpoints"),
        };
        ensure!(
            self.endpoints.insert(id, (a, b)).is_none(),
            "repeated transfer"
        );
        self.date(id, y)?;
        let (lo, hi, angle) = if a == b {
            let outline = [
                (-4, -3),
                (-15, -10),
                (-29, -10),
                (-34, -5),
                (-34, 5),
                (-29, 10),
                (-16, 10),
                (-6, 4),
            ];
            ensure!(
                points.iter().map(|&(x, v)| (x - a, v - y)).eq(outline),
                "self-transfer"
            );
            (a - 34, a, "-30.964")
        } else if t.to == Caller {
            let offset = match t.from {
                Call(_) => 9,
                Build(..) => cut(t.from),
                _ => 5,
            };
            ensure!(points == [(a - offset, y), (b, y), (b, y - 14)], "return");
            (b, a, "-90.000")
        } else if t.from == Caller {
            ensure!(points == [(a, y - 9), (a, y), (b + 6, y)], "parameter");
            (b, a, "180.000")
        } else {
            let dir = (b - a).signum();
            ensure!(
                points == [(a + dir * cut(t.from), y), (b - dir * cut(t.to), y)],
                "wrong endpoints"
            );
            (
                a.min(b),
                a.max(b),
                if dir < 0 { "180.000" } else { "0.000" },
            )
        };
        let (end_x, end_y) = points.last().context("arrow end")?;
        leaf(
            head,
            "polygon",
            &[
                ("class", "arrow-head"),
                ("points", "0,0 -9,-5 -9,5"),
                (
                    "transform",
                    &format!("translate({end_x} {end_y}) rotate({angle})"),
                ),
            ],
        )?;
        if let Some((name, label)) = field {
            let Slot(owner) = t.from else {
                bail!("unowned field name")
            };
            let mut ink = Tag::open(label, "text")?;
            ink.expect("class", "label")?;
            ink.expect("style", "font-size:12px")?;
            ink.expect("text-anchor", "middle")?;
            let x = ink.coord("x")?;
            let half = 7 * name.width() as Px;
            // Check the actual clearances. No other column may
            // intervene, even when it has no event on this row.
            ensure!(
                t.to == Caller
                    && matches!(t.word.fact, Fact::Event(_))
                    && self
                        .columns
                        .range(..owner)
                        .next_back()
                        .is_none_or(|(_, p)| *p + 16 < b)
                    && x - half >= b + 23
                    && x + half <= a - 11
                    && ink.coord("y")? + 7 == y
                    && text(label)? == name,
                "wrong field name or position"
            );
            ink.finish()?;
        }
        self.bounds.include(lo - 6, hi + 6);
        self.spans.entry(y).or_default().push((lo, hi));
        for (port, x) in [(t.from, a), (t.to, b)] {
            if matches!(port, Call(_) | Build(..)) {
                self.anchor(port, id, x, y)?;
            }
        }
        Ok(y)
    }

    // The two marks adjacent in execution can be far apart on
    // paper, or share a track. An edit must *separate* its two
    // sides. At equal cuts compare the bytes of closes and literals.
    pub fn divides(&self, cut: Id, byte: usize, a: Px, b: Px) -> Result<()> {
        use std::ops::Bound::{Excluded, Unbounded};
        let key = (cut, byte, Phase::Release(usize::MAX));
        ensure!(
            self.order
                .range(..=key)
                .next_back()
                .is_none_or(|(_, &y)| y <= a)
                && self
                    .order
                    .range((Excluded(key), Unbounded))
                    .next()
                    .is_none_or(|(_, &y)| b <= y),
            "inline edit crosses an operation"
        );
        Ok(())
    }

    pub fn finish(mut self, c: &Contract) -> Result<Bounds> {
        use std::ops::Bound::Excluded;
        ensure!(self.pending.is_empty(), "missing sign");
        ensure!(self.joint.is_none(), "unspent return stem");
        // Only the final input of a direct construction may share a
        // receipt. A split receipt shares only its own installation
        // and (in the indicated order) the one replacing drop.
        let mut exclusive = BTreeMap::new();
        for (key, group) in &self.reserved {
            let y = *self
                .order
                .get(key)
                .context("undated construction payment")?;
            ensure!(self.order.get(group) == Some(&y), "separated joint payment");
            ensure!(
                exclusive.insert(y, group).is_none_or(|g| g == group),
                "unrelated constructions on a track"
            );
        }
        for (key, y) in &self.order {
            if let Some(&group) = exclusive.get(y) {
                ensure!(
                    self.reserved.get(key) == Some(group),
                    "unrelated effect on construction track"
                );
            }
        }
        ensure!(self.order.values().is_sorted(), "effects out of order");
        let mut previous: Option<(Px, bool)> = None;
        for (&key @ (event, _, phase), &y) in &self.order {
            let ended_here = matches!(phase, Phase::Release(_) | Phase::Entrance(_))
                || self.storage.contains(&key);
            if let Some((z, ended)) = previous {
                ensure!(
                    z < y || (!ended_here && !ended),
                    "effect sharing a return track"
                );
            }
            let joined = (phase == Phase::Event || ended_here) && self.joined.contains_key(&event);
            previous = Some((y, ended_here || joined));
        }
        // The heading check visits retained slots in increasing
        // order and proves that their positions strictly increase.
        let positions: Vec<_> = self.columns.values().copied().collect();
        for (&y, xs) in &self.signs {
            let mut previous = None;
            for (&x, &half) in xs {
                ensure!(previous.is_none_or(|p| x - half >= p), "overlapping signs");
                // Leave 9 beyond a star's right edge, even on
                // another track. A diamond's corner can project
                // two units beyond its target at a sharp join.
                let corner = if half == 10 { 0 } else { 2 };
                let i = positions.partition_point(|&c| c + 15 + 9 + corner <= x - half);
                ensure!(
                    positions.get(i).is_none_or(|&c| c > x + half + 6),
                    "sign obscures a column on track {y}"
                );
                previous = Some(x + half);
            }
        }
        self.calls(c)?;
        for (y, spans) in &mut self.spans {
            spans.sort_unstable();
            let mut end = 0;
            for &(a, b) in spans.iter() {
                ensure!(end <= a && a < b, "overlaid shafts");
                end = b;
                let clear =
                    |xs: &BTreeSet<Px>| xs.range((Excluded(a), Excluded(b))).next().is_none();
                ensure!(
                    self.dots.get(y).is_none_or(clear)
                        && self
                            .signs
                            .get(y)
                            .is_none_or(|xs| xs.range((Excluded(a), Excluded(b))).next().is_none()),
                    "obstructed shaft"
                );
            }
        }
        Ok(self.bounds)
    }
}
