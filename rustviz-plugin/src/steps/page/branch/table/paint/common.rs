//! Ordinary levels and departures. Separate the receipt from
//! any destruction which can precede it on a subset of arrivals.
use super::*;
use crate::steps::words::Remaining;
use collect::Parts;
use stops::Place;

impl Page<'_, '_> {
    pub(super) fn ordinary(
        &mut self,
        mut parts: Parts,
        level: &Level,
        ways: Ways,
    ) -> Result<Moment> {
        let mut special = None;
        let arrow = if parts.arrows.ways == 0 {
            None
        } else {
            let arrow = if parts
                .arrows
                .iter()
                .any(|(_, a)| matches!(a.word.claim, Claim::CallBorrow { .. }))
            {
                let a = Self::loan(parts.arrows, ways)?;
                let Port::Column(s) = a.from else {
                    bail!("unnamed borrowed argument")
                };
                special = Some((s, a.word.clone()));
                a
            } else {
                parts.arrows.common(ways)?
            };
            Some(arrow)
        };
        let mut dots = vec![];
        for slot in parts.order {
            let ds = parts
                .dots
                .remove(&slot)
                .context("missing ordinary column")?;
            let words = if let Some((_, w)) = special.as_ref().filter(|(s, _)| *s == slot) {
                ensure!(
                    ds.iter()
                        .all(|(_, d)| d.words.len() == 1 && d.payment() == w.fact),
                    "wrong argument dot"
                );
                vec![w.clone()]
            } else {
                self.receipt(level, slot, &ds)?
            };
            dots.push(ds.finish(words, ways)?);
        }
        ensure!(parts.dots.is_empty(), "extra ordinary column");
        Ok(Moment {
            row: parts.row,
            dots,
            arrow,
            signs: parts.signs.signs(ways)?,
        })
    }

    fn receipt(&mut self, level: &Level, slot: Slot, ds: &On<Dot>) -> Result<Vec<Word>> {
        let t = self.table;
        let ways = ds.ways;
        let key = ds
            .unanimous(|_, d| Some(d.payment()))
            .context("two payments on one ordinary column")?;
        let destroyed = ds.supporting(|_, d| d.drop.is_some());
        if destroyed != 0 {
            ensure!(
                self.drops.insert((slot, key, ways), destroyed).is_none(),
                "duplicate destruction"
            );
        }
        // A through-store describes the change of the pointee
        // on one mark. Only a binding can have an old receipt.
        let older = ds.supporting(|_, d| d.drop.is_some() && d.install.is_some() && !d.through);
        let mut incoming = ds
            .unanimous(|_, d| {
                let skip = usize::from(d.drop.is_some() && d.install.is_some() && !d.through);
                let end = d.words.len()
                    - usize::from(matches!(d.words.last()?.fact, Fact::RemainingAt(_)));
                d.words.get(skip..end).map(|slice| slice.to_vec())
            })
            .with_context(|| {
                format!(
                    "different incoming words on {:?} column {slot}",
                    level.anchor
                )
            })?;
        if older != 0 {
            ensure!(older == destroyed, "mixed destruction roles");
            let mut places = level
                .parts
                .iter()
                .filter(|&&p| t.stops.installs.contains_key(&(p, Place::Binding(slot))));
            let &place = places.next().context("no installation")?;
            ensure!(
                places.next().is_none()
                    && t.stops.drops[&(place, Place::Binding(slot))].ways == older,
                "wrong installation"
            );
            let root = t.groups.place(slot).slot;
            let mut before = On::default();
            let cases = self.variants(root, ds, false)?;
            let fields = ds
                .unanimous(|r, d| {
                    t.groups
                        .field_charges(self.f, &t.history(r).events[d.install?].action)
                })
                .context("different kinds of replacement")?;
            // A complete field at every replacement already has
            // its exact name and type in the ordinary receipt.
            // Still require every payment within that destination.
            let parts = fields.then(|| self.destroyed(root, ds)).transpose()?;
            let intact = older == ways
                && ds.iter().all(|(r, d)| {
                    d.drop.is_some_and(|k| {
                        matches!(
                            t.history(r).events[k].action,
                            Action::Drop {
                                cause: history::Cause::Field { .. },
                                ..
                            }
                        )
                    }) && matches!(d.words[0].claim, Claim::Replaced(..))
                });
            for (r, d) in ds.iter().filter(|(r, _)| r.bit() & older != 0) {
                let mut word = d.words[0].clone();
                if let Some(bills) = &cases {
                    word.claim = Claim::OldCases(bills.clone());
                } else if let Some(fields) = parts.as_ref().filter(|_| !intact) {
                    ensure!(
                        matches!(word.claim, Claim::Replaced(..) | Claim::ReplacedParts(_)),
                        "wrong field receipt"
                    );
                    word.claim = Claim::OldParts(fields.clone());
                }
                before.put(r, word)?;
            }
            let mut old = before.common(older)?;
            if parts.is_none() && cases.is_none() {
                let Claim::Replaced(name, ty) = old.claim else {
                    bail!("replacement without a previous receipt")
                };
                let previous = t
                    .stops
                    .previous
                    .get(&(place, slot))
                    .is_some_and(|o| o.ways == ways);
                // This dot gives the old and the new receipt in time
                // order, even when the old one exists on just one way.
                let received = incoming.last_mut().context("no incoming value")?;
                let result = matches!(received.claim, Claim::Install { .. });
                if result {
                    debug_assert!(ty.moves() && ty.needs_drop());
                    received.claim = Claim::AfterDrop(name.clone());
                } else if let Claim::Finish { number, .. } = &received.claim {
                    // Order the old drop before the installation.
                    // Private packing can be on either side of it.
                    received.claim = Claim::Move(
                        format!("◇{number}"),
                        crate::steps::words::To::Named(name.clone()),
                    );
                }
                old.claim = if destroyed != ways {
                    Claim::MaybeReplaced {
                        name,
                        ty,
                        still: previous,
                    }
                } else if result {
                    Claim::OldValue(name, ty)
                } else {
                    Claim::Replaced(name, ty)
                };
            }
            incoming.insert(0, old);
        }
        incoming.extend(self.balance(ds)?);
        Ok(incoming)
    }

    pub(super) fn departures(
        &mut self,
        level: &Level,
        ways: Ways,
    ) -> Result<(Moment, Ways, Transition)> {
        let mut rows = None;
        let mut columns = BTreeMap::new();
        let mut order = vec![];
        for &part in &level.parts {
            let Departure(at, s) = part else { continue };
            let mut p = self.drafts.take(part, ways)?;
            ensure!(
                *rows.get_or_insert(p.row) == p.row
                    && p.arrows.ways == 0
                    && p.signs.ways == 0
                    && p.dots.len() == 1,
                "inconsistent close"
            );
            columns.insert(s, p.dots.remove(&s).context("missing closing dot")?);
            order.push((at, s));
        }
        let transition = self.cross(level, ways, &columns)?;
        let mut dots = vec![];
        for (at, s) in order {
            let ds = columns.remove(&s).context("repeated departing name")?;
            let words = self.departure(at, s, &ds)?;
            dots.push(ds.finish(words, ways)?);
        }
        Ok((
            Moment::dots(rows.context("empty departure")?, dots),
            ways,
            transition,
        ))
    }

    fn departure(&mut self, at: Date, slot: Slot, ds: &On<Dot>) -> Result<Vec<Word>> {
        let t = self.table;
        let ways = ds.ways;
        let leaving = &t.consequences.leaving[&(at, slot)];
        let mut states = States::default();
        for (r, &s) in leaving.iter() {
            states.add(t, r, s)?
        }
        let destroyed = t.payments.destroyed.get(&(at, slot)).map_or(0, |o| o.ways);
        ensure!(
            destroyed == ds.supporting(|_, d| d.drop.is_some()),
            "missing destruction at close"
        );
        // The two ends of an if-let subject can have the same
        // anchor and declaration. Each charge is local to its dot.
        if destroyed != 0 {
            ensure!(
                self.drops
                    .insert((slot, Fact::End(slot), ways), destroyed)
                    .is_none(),
                "two departures"
            );
        }
        let mut word = ds
            .unanimous(|_, d| {
                let mut w = d.words[0].clone();
                let Claim::Leaves(_, _, why) = &mut w.claim else {
                    return None;
                };
                *why = Exit::Plain;
                Some(w)
            })
            .context("different closing names")?;
        let Claim::Leaves(_, _, why) = &mut word.claim else {
            unreachable!()
        };
        *why = if let Some(charges) = self.variants(slot, ds, true)? {
            Exit::Cases(charges)
        } else if states.partial != 0 {
            self.at_exit(slot, ds, destroyed)?
        } else if destroyed == ways {
            Exit::Dropped
        } else if destroyed != 0 {
            Exit::MaybeDropped {
                still: !states.empty,
                moves: states.moves(ways),
            }
        } else if states.losses.is_empty() {
            Exit::Plain
        } else if !states.empty && !states.full && states.losses.len() == 1 {
            Exit::Moved(states.losses.values().next().unwrap().date().first)
        } else {
            Exit::Departed(states.moves(ways).context("missing departing move")?)
        };
        word = states.links(word);

        let mut words = vec![word];
        if let Some(items) = t.consequences.storage.get(&(at, slot)) {
            ensure!(
                items.runs.ways == ds.supporting(|_, d| d.words.len() > 1),
                "missing surviving demand"
            );
            for (r, run) in items.runs.iter() {
                let d = ds.get(r).context("missing departure")?;
                ensure!(
                    d.words.len() == 2
                        && matches!(d.words[1].claim, Claim::Survives { .. })
                        && d.words[1].fact == Fact::StorageAt(slot, run.issues.len()),
                    "unpaid storage"
                );
            }
            words.extend(items.words(t, self.f, slot, at, None));
        } else {
            ensure!(
                ds.iter().all(|(_, d)| d.words.len() == 1),
                "spurious surviving demand"
            );
        }
        Ok(words)
    }
}

impl Page<'_, '_> {
    // The reservation already has its joint readers. Collect
    // the local links and qualify the remainder on its own rows.
    fn loan(arrows: On<Arrow>, ways: Ways) -> Result<Arrow> {
        let mut rest = On::default();
        let mut links = vec![];
        let mut bases = On::default();
        for (r, mut a) in arrows.into_rows() {
            let Claim::CallBorrow { still, .. } = &mut a.word.claim else {
                bail!("different argument roles")
            };
            if let Some(remains) = still.take() {
                rest.put(r, remains)?;
            }
            for &s in &a.word.pieces {
                if !links.contains(&s) {
                    links.push(s);
                }
            }
            a.word.pieces.truncate(2);
            bases.put(r, a)?;
        }
        let mut a = bases.common(ways)?;
        let Claim::CallBorrow { still, .. } = &mut a.word.claim else {
            unreachable!()
        };
        *still = remaining(&rest, ways)?;
        a.word.pieces = links;
        Ok(a)
    }
}

// A statement about a remaining restriction is certain only
// on its full crossing, including non-paying arrivals.
pub(super) fn remaining(values: &On<Remaining>, support: Ways) -> Result<Option<Remaining>> {
    let mut claims = vec![];
    for (row, rest) in values.iter() {
        if row.bit() & support == 0 {
            continue;
        }
        for (subject, mask) in &rest.0 {
            ensure!(row.bit() & mask.on != 0, "no evidence on a paying visit");
            if let Some((_, old)) = claims.iter().find(|(place, _)| place == subject) {
                ensure!(
                    old == mask,
                    "inconsistent support for surviving restriction"
                );
            } else {
                claims.push((subject.clone(), *mask));
            }
        }
    }
    Ok((!claims.is_empty()).then_some(Remaining(claims)))
}
