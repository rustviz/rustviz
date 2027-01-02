//! Locate a local contribution by its evidence *before* renaming
//! event numbers. In particular a literal, a through-store and
//! the last input of a call may share an installation's row.
use super::*;

impl Labels {
    fn agrees(&self, t: &Table<'_>, r: Row, want: Endpoint, actual: Port) -> Result<bool> {
        Ok(match (want, actual) {
            (Endpoint::Function(at), Port::Function(i))
            | (Endpoint::Build(at), Port::Build(i, _)) => t.date(r, Local::Event(i))? == at,
            (Endpoint::Caller, Port::Caller) | (Endpoint::Literal, Port::Literal) => true,
            (p, Port::Column(s)) => self.slot(p)? == s,
            _ => false,
        })
    }
}

impl Table<'_> {
    fn check_local(&self, r: Row, stop: Stop, m: &Moment) -> Result<()> {
        use marks::Shape;
        let agrees = |p, k| self.labels.agrees(self, r, p, k);
        match stop {
            Ordinary(at) => match (self.marks.ordinary[&at], &m.arrow) {
                (Shape::Transfer { from, to, moved }, Some(a)) => {
                    ensure!(
                        moved == a.moved
                            && agrees(from, a.from)?
                            && agrees(to, a.to)?
                            && self.packing.chains.contains(&at) == a.continuation,
                        "incorrect transfer at {at}"
                    );
                }
                (Shape::At(p), None) => {
                    let actual = match m.dots.first() {
                        Some(d) => Port::Column(d.slot),
                        None => m.signs.first().context("missing sign")?.port,
                    };
                    ensure!(agrees(p, actual)?, "wrong port at {at}");
                }
                _ => bail!("missing or extra arrow at {at}"),
            },
            Payment(d, n) => {
                let e = &self.payments.ends[&d][n];
                ensure!(
                    m.arrow.is_some() == (e.arrows & r.bit() != 0),
                    "wrong support for sender"
                );
                if let Some(a) = &m.arrow {
                    ensure!(
                        a.to == Port::Column(e.owner)
                            && agrees(e.from.context("no sender")?, a.from)?,
                        "wrong release ports"
                    );
                }
            }
            Departure(..) => bail!("transfer instead of a departure"),
        }
        Ok(())
    }
}

impl Table<'_> {
    // Retain the written positions even in a single history. An
    // author excerpt can have removed either neighbour of an edit.
    pub(in crate::steps::page) fn divide(&self, body: &mut Body) -> Result<()> {
        let row = Row(0);
        let h = self.history(row);
        let mut edits = self
            .columns
            .iter()
            .enumerate()
            .filter_map(|(date, c)| {
                let Local::Question(k) = *c.visits.get(row)? else {
                    return None;
                };
                let g = &h.gaps[k];
                let byte = g.inline?;
                g.active
                    .iter()
                    .any(|s| !body.omitted.contains(s))
                    .then_some((date, byte, g.first))
            })
            .peekable();
        for (before, m) in body.moments.iter().enumerate() {
            if edits.peek().is_none() {
                break;
            }
            let date = self.anchor(row, m)?.at();
            while let Some((_, byte, row)) = edits.next_if(|&(d, _, _)| d < date) {
                body.dividers.push(Divider { row, byte, before });
            }
        }
        for (_, byte, row) in edits {
            body.dividers.push(Divider {
                row,
                byte,
                before: body.moments.len(),
            });
        }
        Ok(())
    }

    fn anchor(&self, r: Row, m: &Moment) -> Result<Stop> {
        let fact = if let Some(a) = &m.arrow {
            a.word.fact
        } else if let Some(dot) = m.dots.first() {
            dot.payment()
        } else {
            m.signs.first().context("empty level")?.words[0].fact
        };
        let date = |local| self.date(r, local);
        let at = match fact {
            Fact::Event(i) | Fact::Direct(i, _) => {
                let local = Local::Literal(i);
                let p = self.dates[r.0]
                    .get(&local)
                    .copied()
                    .unwrap_or(date(Local::Event(i))?);
                Ordinary(p)
            }
            Fact::End(s) => Departure(self.structure.closing[&s], s),
            Fact::Element(i, n) => Ordinary(date(Local::Element(i, n))?),
            Fact::TestEnd(..) => Ordinary(date(Local::Event(
                m.dots[0].drop.context("missing temporary")?,
            ))?),
            Fact::Release(i) => {
                let (at, n) = self.payments.placement[r.0][&i];
                Payment(at, n)
            }
            _ => bail!("unexpected producer {fact:?}"),
        };
        // The two tips of a stem retain their individual
        // positions. The stem itself has no additional charge.
        if matches!(at,Payment(d,_) if self.packing.stem==Some(d)) {
            return Ok(at);
        }
        self.schedule
            .carrier
            .get(&at)
            .copied()
            .context("mark without a level")
    }
}

// Every local witness on a dot keeps that dot's height. A direct
// return has a second, real date on its final input, including
// when some other column supplies that input.
fn witnesses(r: Row, m: &mut Moment) -> Result<()> {
    for d in &mut m.dots {
        let direct = matches!(d.payment(), Fact::Direct(..));
        let facts = d
            .dates()
            .filter(|f| !direct || !matches!(f, Fact::Release(_)))
            .collect();
        d.witnesses.push((r.0, facts));
    }
    if let Some(a) = m.arrow.as_ref().filter(|a| !a.returns.is_empty()) {
        let Port::Column(s) = a.from else {
            bail!("return without a final column input")
        };
        let final_input = m
            .dots
            .iter_mut()
            .find(|d| d.slot == s)
            .context("missing final input")?;
        final_input.witnesses[0]
            .1
            .extend(a.returns.iter().map(|&(_, k)| Fact::Release(k)));
    }
    Ok(())
}

impl Drafts {
    pub(super) fn add(&mut self, t: &Table<'_>, r: Row, b: &mut Body) -> Result<()> {
        let h = t.history(r);
        for (s, col) in std::mem::take(&mut b.intervals).into_iter().enumerate() {
            for item in col {
                let Fact::Gap(k, slot) = item.word.fact else {
                    bail!("question without a witness")
                };
                ensure!(slot == s, "question on the wrong name");
                let at = t.date(r, Local::Question(k))?;
                self.breaks.entry((at, s)).or_default().put(r, item)?;
            }
        }
        let word = |w: &mut Word| {
            let at = w.pieces[0].start;
            w.fact = match w.fact {
                Fact::Event(_)
                    if matches!(w.claim, Claim::Replaced(..) | Claim::ReplacedParts(_)) =>
                {
                    Fact::Prior(at)
                }
                Fact::Event(k) => {
                    use history::Input;
                    let op = &h.events[k].action;
                    let source = match op {
                        Action::Write { input, .. }
                        | Action::Return { input }
                        | Action::Save { input, .. } => match input {
                            Input::Computed(j) => &h.events[*j].action,
                            _ => op,
                        },
                        _ => op,
                    };
                    match source {
                        Action::Store { target, .. } => Fact::StoreAt(target.token.start),
                        // Two stops may have exactly the same links.
                        // Key the receipt by the destination even when
                        // the sentence begins with its supplier.
                        Action::Write {
                            target,
                            input: Input::From(_),
                            ..
                        } if target.token.start != at => Fact::StoreAt(target.token.start),
                        // The same initial byte can also select the
                        // receiver, e.g. in r.len() + 1.
                        Action::Compute { site, .. } if *site == w.pieces[0] => {
                            Fact::Calculated(at, site.end)
                        }
                        _ => Fact::At(source.receiver().map_or(at, |name| name.start)),
                    }
                }
                Fact::Direct(..) => Fact::DirectAt(at),
                Fact::Remaining(_) => Fact::RemainingAt(w.pieces.last().unwrap().start),
                Fact::Release(r) => {
                    let Action::Borrow { source, .. } = h.events[h.shared.ends[r].issue].action
                    else {
                        unreachable!("end without a borrow")
                    };
                    Fact::ReleaseAt(source.occurrence().start, at)
                }
                Fact::Storage(i, n) => {
                    Fact::StorageAt(h.shared.loans[&h.shared.ends[i].issue].owner, n)
                }
                Fact::Function(_) => Fact::Function(at),
                Fact::ResultType(_) => Fact::ResultType(at),
                Fact::Element(id, n) => {
                    let Action::Build { shape, .. } = &h.events[id].action else {
                        unreachable!()
                    };
                    Fact::Element(shape.head.start, n)
                }
                other => other,
            };
        };

        for mut m in std::mem::take(&mut b.moments) {
            witnesses(r, &mut m)?;
            if m.dots
                .first()
                .is_some_and(|d| matches!(d.payment(), Fact::End(_)))
            {
                ensure!(
                    m.arrow.is_none() && m.signs.is_empty(),
                    "transfer at a closing brace"
                );
                for mut d in m.dots {
                    let s = d.slot;
                    ensure!(d.payment() == Fact::End(s), "mixed close");
                    d.words.iter_mut().for_each(word);
                    let key = Departure(t.structure.closing[&s], s);
                    self.points
                        .entry(key)
                        .or_default()
                        .put(r, Moment::dots(m.row, vec![d]))?;
                }
                continue;
            }
            let key = t.anchor(r, &m)?;
            t.check_local(r, key, &m)?;
            if let Some(a) = &mut m.arrow {
                word(&mut a.word);
                a.from = port(h, a.from);
                a.to = port(h, a.to);
                for (s, k) in &mut a.returns {
                    let placement = t.payments.placement[r.0][k];
                    ensure!(
                        t.packing.returns[&placement].final_input == key.at()
                            && t.payments.ends[&placement.0][placement.1].owner == *s,
                        "wrong return on input"
                    );
                    *k = placement.1;
                }
            }
            for d in &mut m.dots {
                d.words.iter_mut().for_each(word);
            }
            for sign in &mut m.signs {
                sign.words.iter_mut().for_each(word);
                sign.port = port(h, sign.port);
            }
            self.points.entry(key).or_default().put(r, m)?;
        }
        self.products(t, r, b)
    }

    // Read each family's local facts before meeting any colours.
    // A position index here has exactly the order of its horizontal
    // levels. Constituents packed onto one level have one date.
    fn products(&mut self, t: &Table<'_>, r: Row, body: &mut Body) -> Result<()> {
        if body.bends.is_empty() {
            return Ok(());
        }
        let levels = t.schedule.at.values().flatten().collect::<Vec<_>>();
        let order = levels
            .iter()
            .enumerate()
            .map(|(rank, level)| (level.anchor, rank))
            .collect::<BTreeMap<_, _>>();
        let mut dates = BTreeMap::new();
        let mut stops = vec![BTreeMap::new(); body.groups.named()];
        let mut losses = BTreeMap::<Slot, BTreeMap<usize, bool>>::new();
        for (key, visits) in &self.points {
            let Some(moment) = visits.get(r) else {
                continue;
            };
            let at = order[&t.schedule.carrier[key]];
            for dot in &moment.dots {
                for &fact in &dot.witnesses[0].1 {
                    ensure!(*dates.entry(fact).or_insert(at) == at, "fact on two levels");
                }
                if body.bends.contains_key(&dot.slot) {
                    stops[dot.slot].insert(at, dot.after);
                    if dot.install.is_some()
                        && !dot.through
                        && body.groups.place(dot.slot).field.is_none()
                    {
                        losses.entry(dot.slot).or_default().insert(at, false);
                    }
                }
            }
        }
        for (i, level) in levels.iter().enumerate() {
            for (&p, c) in &level.columns {
                let Endpoint::Binding(s) = p else { continue };
                if c.lost & r.bit() != 0 && body.groups.families.contains_key(&s) {
                    // A loss at a replacement belongs to the old receipt.
                    losses.entry(s).or_default().entry(i).or_insert(true);
                }
            }
        }
        body.family_stops(&dates, &mut stops);
        for (s, mut changes) in stops.into_iter().enumerate() {
            let root = body.groups.place(s).slot;
            if let Some(denials) = losses.get(&root) {
                for (&date, &lost) in denials {
                    if lost {
                        changes.entry(date).or_insert(Some(Brush::Missing));
                    }
                }
                for (date, state) in &mut changes {
                    if state.is_some()
                        && denials
                            .range(..=*date)
                            .next_back()
                            .is_some_and(|(_, lost)| *lost)
                    {
                        *state = Some(Brush::Missing);
                    }
                }
            }
            for (at, state) in changes {
                self.products
                    .entry(levels[at].anchor)
                    .or_default()
                    .entry(s)
                    .or_default()
                    .put(r, state)?;
            }
        }
        Ok(())
    }
}

/// Each port at a position has its own domain. A caption
/// supported everywhere can thus be on a transfer with fewer
/// contributors and a receiving dot with more.
pub(super) struct Parts {
    pub row: usize,
    pub order: Vec<Slot>,
    pub arrows: On<Arrow>,
    pub signs: On<Vec<Sign>>,
    pub dots: BTreeMap<Slot, On<Dot>>,
}

impl Drafts {
    pub(super) fn take(&mut self, key: Stop, ways: Ways) -> Result<Parts> {
        let points = self
            .points
            .remove(&key)
            .with_context(|| format!("missing {key:?}"))?;
        ensure!(points.ways == ways, "wrong domain of {key:?}");
        let row = points
            .unanimous(|_, m| Some(m.row))
            .context("different source lines for one mark")?;
        let order = if matches!(key, Ordinary(_)) {
            points
                .unanimous(|_, m| Some(m.dots.iter().map(|d| d.slot).collect()))
                .context("inconsistent transfer components")?
        } else {
            vec![]
        };
        let mut p = Parts {
            row,
            order,
            arrows: On::default(),
            signs: On::default(),
            dots: BTreeMap::new(),
        };
        for (r, m) in points.into_rows() {
            if let Some(a) = m.arrow {
                p.arrows.put(r, a)?;
            }
            if !m.signs.is_empty() {
                p.signs.put(r, m.signs)?;
            }
            for d in m.dots {
                p.dots.entry(d.slot).or_default().put(r, d)?;
            }
        }
        Ok(p)
    }
}
