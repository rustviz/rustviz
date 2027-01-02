//! Verify incidence and separation at the measured coordinates.
//! No placement search. A routed mark must actually touch the right
//! endpoints, and there must be room for its whole path.
mod parts;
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
    Entrance(usize),
    // At one byte nest joins with the ends of pattern scopes.
    Finish(std::cmp::Reverse<usize>, Option<usize>),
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

fn arm(port: Subject, word: &Claim, name: Option<&str>) -> Px {
    if let Some(name) = name {
        return 24 + cut(port).max(10) + 14 * name.width() as Px;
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
    pub lettering: BTreeMap<Px, Vec<(Px, Px)>>,
    pub rightmost_lane: Option<Px>,
    /// Measured stem ring and tip height for the selected issue.
    pub joint: Option<(Px, Px, Px)>,
    roots: Vec<Slot>,
    labels: BTreeMap<Id, (Slot, String)>,
    arrivals: BTreeMap<Id, (Slot, String)>,
    dots_only: BTreeSet<Id>,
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
    begins: BTreeMap<Slot, Px>,
    pub closed: BTreeMap<Slot, Px>,
    closing: BTreeMap<Slot, (usize, Option<usize>, usize)>,
    separate_closes: bool,
    ordered_closes: BTreeSet<Stamp>,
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
            .or_else(|| self.columns.values().copied().max())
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
        let mut labels = BTreeMap::new();
        let mut arrivals = BTreeMap::new();
        for (k, e) in h.events.iter().enumerate() {
            // A binding from &place is attached to the column of
            // place. Account for both the written selection and the
            // pattern path before measuring the shaft and label.
            if let history::Action::Borrow {
                source, receipt, ..
            }
            | history::Action::Read {
                source, receipt, ..
            }
            | history::Action::Load {
                source, receipt, ..
            } = e.action
            {
                if c.omitted.contains(&source.slot) && h.f.bindings[source.slot].result_subject() {
                    ensure!(
                        !c.transfers.contains_key(&k),
                        "shaft from an unnamed result"
                    );
                    continue;
                }
                if source.receiver.is_some() && h.f.test_address(source.slot) {
                    let (_, root, field, _) = c.borrowed_place(h, receipt)?;
                    let (s, name, _) = c.operand(root, field);
                    let full = crate::steps::audit::selected_name(
                        &name,
                        e.action.selection().map(|(_, s)| s),
                    );
                    if full != c.columns[s].label {
                        labels.insert(k, (s, full));
                    }
                    continue;
                }
            }
            if let Some((p, field)) = e.action.occurrence() {
                if c.places
                    .column(history::Subject::member(p.slot, field.index))
                    == p.slot
                {
                    let name = crate::steps::audit::part(&c.columns[p.slot].label, &field.spelling);
                    // The final receipt can share a visible transfer
                    // or follow the read as a separate dot. Derive the
                    // two ends independently of the wording on either.
                    match e.action {
                        history::Action::Store {
                            input: history::Input::From(i),
                            ..
                        }
                        | history::Action::WriteField {
                            input: history::Input::From(i),
                            ..
                        } if c.transfers.contains_key(&i) => {
                            ensure!(
                                arrivals.insert(i, (p.slot, name)).is_none(),
                                "two destinations on one arrow"
                            );
                        }
                        // A saved result visits its own column first.
                        // Only the installation reaches the selected place.
                        history::Action::Store { .. } | history::Action::WriteField { .. }
                            if c.transfers.contains_key(&k) =>
                        {
                            ensure!(
                                arrivals.insert(k, (p.slot, name)).is_none(),
                                "two installations on one arrow"
                            );
                        }
                        // A load through a pointer has a separate star
                        // even for +=. Its label and the store's label
                        // must both identify the one written field.
                        history::Action::Read {
                            mode: history::Mode::Update,
                            ..
                        } => {}
                        _ => {
                            labels.insert(k, (p.slot, name));
                        }
                    }
                }
            }
        }
        for (id, end) in h.shared.ends.iter().enumerate() {
            if let Some(label) = labels.get(&end.issue).cloned() {
                labels.insert(h.events.len() + id, label);
            }
        }
        let dots_only = labels
            .keys()
            .filter(|k| !c.transfers.contains_key(*k))
            .copied()
            .collect();
        Ok(Self {
            labels,
            arrivals,
            dots_only,
            lettering: BTreeMap::new(),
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
            roots: (0..c.columns.len())
                .map(|s| c.places.place(s).slot)
                .collect(),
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
                        (
                            t.start,
                            t.fork.test.end,
                            Phase::Entrance(c.release_rank[id]),
                        )
                    }
                })
                .collect(),
            joint: None,
            storage: BTreeSet::new(),
            joined: BTreeMap::new(),
            begins: BTreeMap::new(),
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
            separate_closes: h.turns.is_empty() && !h.parts.remaining.is_empty(),
            ordered_closes: BTreeSet::new(),
            closing: h
                .closes
                .iter()
                .flat_map(|c| {
                    c.slots.iter().rev().enumerate().map(|(rank, &s)| {
                        (
                            s,
                            (
                                c.block.end,
                                c.arm.then_some(c.block.start),
                                if h.turns.is_empty() { 0 } else { rank },
                            ),
                        )
                    })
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
    pub fn losses(&self, h: &Facts<'_>, c: &Contract) -> Result<BTreeMap<Slot, BTreeMap<Px, Px>>> {
        use history::{Action, Input, Loss};
        let mut result = BTreeMap::<_, BTreeMap<_, _>>::new();
        let mut following = BTreeMap::new();
        for (&id, r) in h.shared.references.iter().rev() {
            let s = r.slot;
            if c.omitted.contains(&s) {
                continue;
            }
            let y = self.event_height(id)?;
            let next = following.insert(s, (id, y));
            let end = next.map_or(Px::MAX, |(_, n)| n);
            ensure!(y < end, "coincident receipts");
            let Some(lost) = r.lost else { continue };
            let at = self.invalid(h, c, r, lost)?;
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
        for (&root, cols) in &c.places.families {
            if let Some(loss) = result.get(&root).cloned() {
                for &s in &cols[1..] {
                    ensure!(
                        result.insert(s, loss.clone()).is_none(),
                        "independent reference at child"
                    );
                }
            }
        }
        Ok(result)
    }

    fn invalid(
        &self,
        h: &Facts<'_>,
        contract: &Contract,
        reference: &history::Reference,
        loss: history::Loss,
    ) -> Result<Px> {
        use history::Loss::*;
        match loss {
            Move(k) | Replace(k) | Borrow(k) | Read(k) | SharedBorrow(k) | Reservation(k)
            | Update(k) => self.order.get(&(k, usize::MAX, Phase::Event)),
            Activation(call) => {
                let k = reference.obstacle().context("no local supplier")?;
                let place=h.shared.loans[&k].place();
                // Read either a distinct end dot or the unique direct
                // arrow on this column. Never use the call result date.
                let (&id,_)=h.shared.arguments.iter().find(|&(id,w)|w.call==call &&
                    matches!(h.events[*id].action,history::Action::Borrow {access,..}
                        if h.shared.loans[id].place().overlaps(place,&h.f.bindings[place.slot].members) && access.kind==history::BorrowKind::Reserved))
                    .context("no activating argument")?;
                let owner = contract.places.column(h.shared.loans[&id].place());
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

    pub fn binding(&self, s: Slot) -> Slot {
        self.roots[s]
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

    pub fn boundaries(&mut self, t: &history::Turn, top: Option<Px>, bottom: Px) -> Result<()> {
        let split = (t.start, t.fork.test.end, Phase::Split);
        let join = (
            t.end,
            t.fork.extent.end,
            Phase::Finish(std::cmp::Reverse(t.fork.extent.start), None),
        );
        if let Some(y) = top {
            ensure!(self.order.insert(split, y).is_none(), "repeated split");
        }
        ensure!(self.order.insert(join, bottom).is_none(), "repeated join");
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
        self.begins.entry(s).or_insert(y);
        for effect in changes {
            if let Fact::Release(end) = effect.words[0].fact {
                self.date(self.release(end)?, y)?;
            } else if matches!(effect.words[0].fact, Fact::End(_)) {
                self.closed.insert(s, y);
                let &(end, frame, rank) = self.closing.get(&s).context("missing scope")?;
                let rank = if self.separate_closes {
                    effect.destruction.unwrap_or(usize::MAX)
                } else {
                    rank
                };
                let phase = frame.map_or(Phase::Close(rank), |start| {
                    // A match occupying the entire expression joins just
                    // before its own temporary can expire here.
                    Phase::Finish(std::cmp::Reverse(start), Some(rank))
                });
                let key = (effect.order, end, phase);
                if self.separate_closes {
                    self.ordered_closes.insert(key);
                }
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
    pub fn loan(&self, slot: Slot, index: Id, end: &history::LoanEnd) -> Result<(Px, Px)> {
        let a = self.time(end.issue)?;
        let stamp = self.releases[index];
        let after = stamp.0;
        let b = if let Some(history::Holder::Storage { slot: s, .. }) = end.last().map(|u| u.by) {
            ensure!(s == self.binding(slot), "other pointer closed");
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
            // A construction without an incoming transfer and
            // an unkept result each stand on their own at the edge.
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
    pub fn route(&mut self, el: Element<'_>, id: Id, t: &Transfer) -> Result<(Px, Px, Px)> {
        use Subject::*;
        let (start, end) = if id < self.count {
            (
                self.labels.get(&id).cloned(),
                self.arrivals.get(&id).cloned(),
            )
        } else {
            (None, self.labels.get(&id).cloned())
        };
        let field = start.is_some() || end.is_some();
        let label_name = start.as_ref().or(end.as_ref()).map(|(_, s)| s.as_str());
        let mut parts = el.children();
        let hit = parts.next().context("arrow hit area")?;
        let shaft = parts.next().context("shaft")?;
        let head = parts.next().context("arrowhead")?;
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
            ensure!(start.is_none(), "name on the common stem");
            if let Some((s, name)) = end {
                ensure!(s == slot, "label at the wrong tip");
                let (left, right) = self.label(
                    parts.next().context("missing field on a return")?,
                    Some(s),
                    &name,
                    (tip, tip - 7),
                    true,
                )?;
                ensure!(
                    left == to + 21 && right + 4 <= x - 36,
                    "overlapping shoulder"
                );
            }
            ensure!(parts.next().is_none(), "extra shape on a tip");
            return Ok((tip, if field { 20 } else { 6 }, 6));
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
                (from, from.0 - arm(t.to, &t.word.claim, label_name))
            }
            (Call(_) | Caller | Build(..), Slot(d)) => {
                let (x, y) = self.axis(d, id)?;
                ((x + arm(t.from, &t.word.claim, label_name), y), x)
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
                let b = a - arm(t.from, &t.word.claim, label_name);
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
        let mut lo = lo;
        if a == b {
            if let Some((s, name)) = start.as_ref().or(end.as_ref()) {
                ensure!(
                    t.from == Slot(*s) && t.to == Slot(*s),
                    "loop at another column"
                );
                let caption = match (start.as_ref(), end.as_ref()) {
                    (Some((_, first)), Some((q, last))) if first != last => {
                        ensure!(q == s, "loop crossing columns");
                        format!("{first} to {last}")
                    }
                    _ => name.clone(),
                };
                let (left, right) = self.label(
                    parts.next().context("missing loop label")?,
                    None,
                    &caption,
                    (y, y + 4),
                    false,
                )?;
                ensure!(right == a - 42, "detached loop label");
                lo = left;
            }
        } else {
            let mut room = (a - b).abs();
            for (tag, port, u, v, offset, facing) in [
                (
                    start,
                    t.from,
                    a,
                    b,
                    if b > a { 18 } else { 11 },
                    cut(t.to) + 12,
                ),
                (end, t.to, b, a, 21, cut(t.from) + 2),
            ] {
                let Some((s, name)) = tag else { continue };
                ensure!(port == Slot(s), "field label at another column");
                let label = parts.next().context("missing field label")?;
                let (left, right) =
                    self.label(label, (port == t.to).then_some(s), &name, (y, y - 7), u < v)?;
                ensure!(
                    if u < v {
                        left == u + offset && right + facing <= v
                    } else {
                        right == u - offset && left >= v + facing
                    },
                    "wrong field name or position"
                );
                room -= offset + right - left;
            }
            ensure!(room >= 4, "overlapping field labels");
        }
        ensure!(parts.next().is_none(), "extra shape on arrow");
        self.bounds.include(lo - 6, hi + 6);
        self.spans.entry(y).or_default().push((lo, hi));
        for (port, x) in [(t.from, a), (t.to, b)] {
            if matches!(port, Call(_) | Build(..)) {
                self.anchor(port, id, x, y)?;
            }
        }
        // Measure the whole target, including any required selectors
        // at either end. A label on a loop sits beside it.
        let (up, down) = if a == b {
            (16, 16)
        } else if field {
            (20, 6)
        } else if t.to == Caller || t.from == Caller {
            (14, 6)
        } else {
            (6, 6)
        };
        Ok((y, up, down))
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
        for (&y, spans) in &mut self.lettering {
            spans.sort_unstable();
            ensure!(
                spans.windows(2).all(|w| w[0].1 + 4 <= w[1].0),
                "overlapping field names"
            );
            for &(a, b) in spans.iter() {
                ensure!(
                    self.dots
                        .get(&y)
                        .is_none_or(|xs| xs.range(a - 10..=b + 10).next().is_none()),
                    "field name over a dot"
                );
                ensure!(
                    self.signs
                        .get(&y)
                        .is_none_or(|xs| xs.iter().all(|(&x, &half)| x + half < a || b < x - half)),
                    "field name over a sign"
                );
            }
        }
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
                || self.storage.contains(&key)
                || self.ordered_closes.contains(&key);
            if let Some((z, ended)) = previous {
                ensure!(
                    z < y || (!ended_here && !ended),
                    "effect sharing a return track"
                );
            }
            let joined = (phase == Phase::Event || ended_here) && self.joined.contains_key(&event);
            previous = Some((y, ended_here || joined));
        }
        // Binding numbers are identities. The heading check visits
        // places in declaration order within each group.
        let mut positions: Vec<_> = self.columns.values().copied().collect();
        positions.sort_unstable();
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
