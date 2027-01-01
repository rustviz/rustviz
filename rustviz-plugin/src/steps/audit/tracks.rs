//! Verify incidence and separation at the measured coordinates.
//! No placement search. A routed mark must actually touch the right
//! endpoints, and there must be room for its whole path.
mod parts;
use super::captions::Fact;
use super::*;
use unicode_width::UnicodeWidthStr;

type Point = (Px, Px);
type Stamp = (Id, usize, usize);

fn cut(p: Subject) -> Px {
    match p {
        Subject::Call(_) => 10,
        Subject::Build(_, n) => 9 + 6 * n.to_string().len() as Px,
        _ => 6,
    }
}

fn arm(port: Subject, word: &Claim, name: Option<&str>) -> Px {
    if let Some(name) = name {
        return 24 + cut(port).max(10) + 14 * name.width() as Px;
    }
    match port {
        Subject::Call(_) if matches!(word, Claim::CallBorrow { .. } | Claim::Returned { .. }) => 50,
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
    roots: Vec<Slot>,
    labels: BTreeMap<Id, (Slot, String)>,
    arrivals: BTreeMap<Id, (Slot, String)>,
    dots_only: BTreeSet<Id>,
    // At a cut, inner closures precede outer ones and all precede
    // the next instruction. Several can have no intervening drop.
    order: BTreeMap<Stamp, Px>,
    literals: BTreeMap<Fact, Stamp>,
    reserved: BTreeMap<Stamp, Stamp>,
    count: usize,
    // Indexed by history identity. Each release has both an event
    // and a rank for breaking ties on separate tracks.
    releases: Vec<(Id, usize)>,
    storage: BTreeSet<Stamp>,
    // Last argument -> first direct borrow height on each column.
    joined: BTreeMap<Id, BTreeMap<Slot, Px>>,
    begins: BTreeMap<Slot, Px>,
    pub closed: BTreeMap<Slot, Px>,
    closing: BTreeMap<Slot, usize>,
    separate_closes: bool,
    ordered_closes: BTreeSet<Stamp>,
    barriers: BTreeSet<Id>,
    events: BTreeMap<(Slot, Id), Px>,
    dots: BTreeMap<Px, BTreeSet<Px>>,
    // Open horizontal spans. Only a common endpoint can be shared.
    spans: BTreeMap<Px, Vec<(Px, Px)>>,
    signs: BTreeMap<Px, BTreeMap<Px, Px>>,
    pending: BTreeMap<Point, (Subject, Id)>,
    // Calls with a result sign, keyed independently of the incoming
    // arrows. A free sign can be adjacent to a later result sign.
    results: BTreeMap<(Id, usize), Point>,
    free: Vec<(Id, Option<Id>, usize, Point)>,
}

impl Geometry {
    pub fn new(width: Px, h: &Facts<'_>, c: &Contract) -> Result<Self> {
        let mut literals = BTreeMap::new();
        for (id, e) in h.events.iter().enumerate() {
            if let history::Action::Build { fields, .. } = &e.action {
                for (i, f) in fields.iter().enumerate() {
                    if c.direct_literals.contains(&(id, i)) {
                        continue;
                    }
                    if let history::Element::Constant { cut, .. } = f.element {
                        literals.insert(Fact::Element(id, i), (cut, f.field.expression.end, 1));
                    }
                }
            }
        }
        let at = |fact| match fact {
            Fact::Event(i) => Ok((i, usize::MAX, 0)),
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
            if let Some((p, field)) = e.action.occurrence() {
                if c.places
                    .column(history::Subject::member(p.slot, field.index))
                    == p.slot
                {
                    let name = format!("{}.{}", c.columns[p.slot].label, field.spelling);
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
            literals,
            reserved,
            bounds: Bounds {
                left: width,
                right: 0,
            },
            columns: BTreeMap::new(),
            roots: (0..c.columns.len())
                .map(|s| c.places.place(s).slot)
                .collect(),
            order: BTreeMap::new(),
            count: h.events.len(),
            // A direct copy has two obligations in one instruction.
            // Its release follows both, with the arrow touching
            // the original read and the exact receiving dot.
            releases: h
                .shared
                .ends
                .iter()
                .enumerate()
                .map(|(id, e)| {
                    let after = match h.events[e.after].action {
                        history::Action::Load {
                            direct: Some(_), ..
                        } => e.after + 1,
                        _ => e.after,
                    };
                    (after, c.release_rank[id])
                })
                .collect(),
            storage: BTreeSet::new(),
            joined: BTreeMap::new(),
            begins: BTreeMap::new(),
            closed: BTreeMap::new(),
            barriers: h
                .closes
                .iter()
                .filter(|c| !c.slots.is_empty())
                .map(|c| c.cut)
                .collect(),
            separate_closes: !h.parts.remaining.is_empty(),
            ordered_closes: BTreeSet::new(),
            closing: h
                .closes
                .iter()
                .flat_map(|c| c.slots.iter().map(|&s| (s, c.block.end)))
                .collect(),
            events: BTreeMap::new(),
            dots: BTreeMap::new(),
            spans: BTreeMap::new(),
            signs: BTreeMap::new(),
            pending: BTreeMap::new(),
            results: BTreeMap::new(),
            free: vec![],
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

    pub fn invalid(
        &self,
        h: &Facts<'_>,
        contract: &Contract,
        reference: &history::Reference,
        loss: history::Loss,
    ) -> Result<Px> {
        use history::Loss::*;
        match loss {
            Move(k) | Replace(k) | Borrow(k) | Read(k) | SharedBorrow(k) | Reservation(k)
            | Update(k) => self.order.get(&(k, usize::MAX, 0)),
            Activation(call) => {
                let history::Origin::Issue(head) = reference.origin else {
                    bail!("no local supplier")
                };
                let k = reference.ancestor.unwrap_or(head);
                let place = h.shared.loans[&k].place();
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
            }
            Close(s) => self.closed.get(&s),
        }
        .copied()
        .context("missing cause of invalidation")
    }

    pub fn binding(&self, s: Slot) -> Slot {
        self.roots[s]
    }

    pub fn date(&mut self, index: Id, y: Px) -> Result<()> {
        let key = if let Some(end) = index.checked_sub(self.count) {
            let &(after, rank) = self.releases.get(end).context("unaccounted release")?;
            (after, usize::MAX, rank + 1)
        } else {
            (index, usize::MAX, 0)
        };
        ensure!(
            self.order.insert(key, y).is_none_or(|old| old == y),
            "inconsistent tracks"
        );
        Ok(())
    }

    pub fn dot(&mut self, s: Slot, y: Px, changes: &[Change]) -> Result<()> {
        ensure!(
            self.dots.entry(y).or_default().insert(self.columns[&s]),
            "overlaid dots"
        );
        self.begins.entry(s).or_insert(y);
        for effect in changes {
            if let Fact::Release(end) = effect.words[0].fact {
                self.date(self.release(end)?, y)?;
            } else if matches!(effect.words[0].fact, Fact::End(_)) {
                self.closed.insert(s, y);
                let rank = if self.separate_closes {
                    effect.destruction.unwrap_or(usize::MAX)
                } else {
                    0
                };
                let key = (
                    effect.order,
                    *self.closing.get(&s).context("missing scope")?,
                    rank,
                );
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
                                && self.events.insert((s, event), y).is_none(),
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
                        let last = self.releases[end].0 - 1;
                        self.joined.entry(last).or_default().entry(s).or_insert(y);
                        i
                    }
                    Fact::Release(k) => self.release(k)?,
                    _ => continue,
                };
                ensure!(
                    self.events.insert((s, id), y).is_none(),
                    "repeated event at dot"
                );
            }
        }
        Ok(())
    }

    // Never grant a write between the first direct borrow and
    // the last input, even if that input is on another column.
    pub fn joined_loans(
        &self,
        slot: Slot,
        states: &mut BTreeMap<Px, Option<Access>>,
    ) -> Result<()> {
        for (&last, starts) in &self.joined {
            let Some(&a) = starts.get(&slot) else {
                continue;
            };
            let &b = self
                .order
                .get(&(last, usize::MAX, 0))
                .context("missing last argument")?;
            ensure!(a <= b, "argument before its borrow");
            if matches!(
                states.range(a..b).next_back(),
                Some((_, Some(Access::ReadWrite)))
            ) {
                states.entry(b).or_insert(Some(Access::ReadWrite));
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
            if matches!(port, Subject::Build(..)) {
                ensure!(
                    self.columns
                        .values()
                        .max()
                        .is_none_or(|&c| c + 52 < x - half),
                    "floating construction among columns"
                );
            }
            Ok(None)
        }
    }

    pub fn forward(&mut self, call: Id, dest: Option<Id>, row: usize, x: Px, y: Px) {
        self.results.insert((call, row), (x, y));
        self.free.push((call, dest, row, (x, y)));
    }

    fn anchor(&mut self, port: Subject, event: Id, x: Px, y: Px) -> Result<()> {
        ensure!(
            self.pending.insert((x, y), (port, event)).is_none(),
            "two arrows need one sign"
        );
        Ok(())
    }

    fn axis(&self, s: Slot, id: Id) -> Result<Point> {
        let y = *self.events.get(&(s, id)).context("arrow without its dot")?;
        Ok((self.columns[&s], y))
    }

    // The polyline, its hit area and its polygon must agree. Check
    // even the interior vertices of the self-loop against a simple
    // outline. Counting endpoints would admit a doubled-back stroke.
    pub fn route(&mut self, el: Element<'_>, id: Id, t: &Transfer) -> Result<Px> {
        use Subject::*;
        let (start, end) = if id < self.count {
            (
                self.labels.get(&id).cloned(),
                self.arrivals.get(&id).cloned(),
            )
        } else {
            (None, self.labels.get(&id).cloned())
        };
        let label_name = start.as_ref().or(end.as_ref()).map(|(_, s)| s.as_str());
        let mut parts = el.children();
        let hit = parts.next().context("arrow hit area")?;
        let shaft = parts.next().context("shaft")?;
        let head = parts.next().context("arrowhead")?;
        let path = shaft.attribute("points").context("no shaft")?;
        let thick = t.moves
            || matches!(t.word.claim,Claim::CallBorrow{access,..} | Claim::Returned{access,..} | Claim::Borrow{access,..} | Claim::Release{access,..}
            if matches!(access.kind,history::BorrowKind::Mutable|history::BorrowKind::Reserved));
        let mut attrs = vec![
            ("class", "shaft arrow-shaft"),
            ("points", path),
            ("stroke-width", if thick { "4" } else { "2" }),
        ];
        if matches!(
            t.word.claim,
            Claim::Borrow { .. }
                | Claim::CallBorrow { .. }
                | Claim::Release { .. }
                | Claim::Returned { .. }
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
        if matches!(
            t.word.claim,
            Claim::CallBorrow { .. } | Claim::Returned { .. }
        ) {
            ensure!(
                matches!(points.as_slice(),[(x,_),(u,_)] if (x-u).abs()>=9+5*3+3*2),
                "three visible dashes"
            );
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
            (Build(..), Call(_) | Build(..)) | (Call(_), Build(..)) => {
                let &(x, y) = points.first().context("empty sign transfer")?;
                let a = x + cut(t.from);
                let b = x - 24 - cut(t.to);
                ensure!(
                    self.columns
                        .values()
                        .max()
                        .is_none_or(|&c| c + 52 < b - cut(t.to)),
                    "signs among columns"
                );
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
                    self.columns.values().max().is_none_or(|&c| c + 52 < b),
                    "return among unrelated columns"
                );
                ((a, y), b)
            }
            _ => bail!("invalid endpoints"),
        };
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
                    y + 4,
                    false,
                )?;
                ensure!(right == a - 42, "detached loop label");
                lo = left;
            }
        } else {
            let mut room = (a - b).abs();
            for (tag, port, u, v, offset, facing) in [
                (start, t.from, a, b, 11, cut(t.to) + 12),
                (end, t.to, b, a, 21, cut(t.from) + 2),
            ] {
                let Some((s, name)) = tag else { continue };
                ensure!(port == Slot(s), "field label at another column");
                let label = parts.next().context("missing field label")?;
                let (left, right) =
                    self.label(label, (port == t.to).then_some(s), &name, y - 7, u < v)?;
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
        if let Call(call) = t.from {
            if !matches!(t.word.fact, Fact::Release(_))
                && !matches!(t.word.claim, Claim::Contribute { .. })
            {
                self.results.insert((call, t.row), (a, y));
            }
        }
        Ok(y)
    }

    pub fn finish(mut self, width: Px) -> Result<Bounds> {
        use std::ops::Bound::Excluded;
        ensure!(
            self.bounds.left >= 12 && self.bounds.right <= width - 12,
            "clipped diagram"
        );
        ensure!(self.pending.is_empty(), "missing sign");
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
        for (&(event, close, release), &y) in &self.order {
            let ended_here = (close == usize::MAX && release != 0)
                || self.storage.contains(&(event, close, release))
                || self.ordered_closes.contains(&(event, close, release));
            if let Some((z, ended)) = previous {
                ensure!(
                    z < y || (!ended_here && !ended),
                    "effect sharing a return track"
                );
            }
            let joined = close == usize::MAX && self.joined.contains_key(&event);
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
                let i = positions.partition_point(|&c| c < x - half - 6);
                ensure!(
                    positions.get(i).is_none_or(|&c| c > x + half + 6),
                    "sign obscures a column on track {y}"
                );
                previous = Some(x + half);
            }
        }
        for (call, consumer, row, (x, y)) in self.free {
            if let Some(&(u, v)) = consumer
                .filter(|&dest| dest == call + 1 && !self.barriers.contains(&dest))
                .and_then(|dest| self.results.get(&(dest, row)))
            {
                let previous = self.signs[&y]
                    .range(..x)
                    .next_back()
                    .context("isolated result")?
                    .0;
                ensure!(
                    y == v && x > u && matches!(x - previous, 24 | 30),
                    "detached result sign"
                );
            } else {
                ensure!(
                    positions.last().is_none_or(|c| x > *c + 52),
                    "unpaired sign among columns"
                );
            }
        }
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
