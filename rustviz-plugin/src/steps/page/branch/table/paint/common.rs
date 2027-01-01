//! Ordinary levels and departures. Separate the receipt from
//! any destruction which can precede it on a subset of arrivals.
use super::*;
use crate::steps::words::{Readers, Remaining};
use collect::Parts;
use stops::Place;

impl Page<'_, '_> {
    pub(super) fn ordinary(
        &mut self,
        mut parts: Parts,
        level: &Level,
        at: Date,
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
                let a = self.loan(at, parts.arrows, ways)?;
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
                self.drops.insert((slot, key), destroyed).is_none(),
                "duplicate destruction"
            );
        }
        // A through-store describes the change of the pointee
        // on one mark. Only a binding can have an old receipt.
        let older = ds.supporting(|_, d| d.drop.is_some() && d.install.is_some() && !d.through);
        let mut incoming = ds
            .unanimous(|_, d| {
                let skip = usize::from(d.drop.is_some() && d.install.is_some() && !d.through);
                Some(d.words[skip..].to_vec())
            })
            .with_context(|| {
                format!(
                    "different incoming words on {:?} column {slot}",
                    level.anchor
                )
            })?;
        if older != 0 {
            ensure!(older == destroyed, "mixed destruction roles");
            let mut before = On::default();
            for (r, d) in ds.iter().filter(|(r, _)| r.bit() & older != 0) {
                before.put(r, d.words[0].clone())?;
            }
            let mut old = before.common(older)?;
            let Claim::Replaced(name, ty) = old.claim else {
                bail!("replacement without a previous receipt")
            };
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
            incoming.insert(0, old);
        }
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
            states.add(t.history(r), s)
        }
        let destroyed = t.payments.destroyed.get(&(at, slot)).map_or(0, |o| o.ways);
        ensure!(
            destroyed == ds.supporting(|_, d| d.drop.is_some()),
            "missing destruction at close"
        );
        if destroyed != 0 {
            ensure!(
                self.drops
                    .insert((slot, Fact::End(slot)), destroyed)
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
        *why = if destroyed == ways {
            Exit::Dropped
        } else if destroyed != 0 {
            Exit::MaybeDropped {
                still: !states.empty,
            }
        } else if states.losses.is_empty() {
            Exit::Plain
        } else if !states.empty && !states.full && states.losses.len() == 1 {
            Exit::Moved(states.dates()[0])
        } else {
            Exit::Departed {
                lines: states.dates(),
                possible: states.full || states.empty,
            }
        };
        word.pieces.extend(states.losses.values().copied());

        let mut words = vec![word];
        if let Some(items) = t.consequences.storage.get(&(at, slot)) {
            ensure!(
                items.ways == ds.supporting(|_, d| d.words.len() > 1),
                "missing surviving demand"
            );
            words.extend(storage(slot, ways, items, ds)?);
        } else {
            ensure!(
                ds.iter().all(|(_, d)| d.words.len() == 1),
                "spurious surviving demand"
            );
        }
        Ok(words)
    }
}

// Merge the statement about a surviving address only on
// agreement about its actual holders and waiting calls.
fn storage(
    slot: Slot,
    ways: Ways,
    items: &On<consequences::Survivors>,
    ds: &On<Dot>,
) -> Result<Vec<Word>> {
    let mut groups = BTreeMap::new();
    for (r, remains) in items.iter() {
        let w = &ds.get(r).context("missing departure")?.words[1];
        let Claim::Survives { held, waiting, .. } = &w.claim else {
            bail!("missing storage reason")
        };
        ensure!(
            w.fact == Fact::StorageAt(slot, remains.issues.len()),
            "unpaid storage"
        );
        let group = groups.entry((held, waiting)).or_insert_with(On::default);
        group.put(r, w)?;
    }
    let mut ordered = vec![];
    for ((held, waiting), g) in groups {
        let mut total = 0;
        let mut owners = vec![];
        let mut lifetime = false;
        let mut pieces = vec![];
        for (_, w) in g.iter() {
            let Fact::StorageAt(_, n) = w.fact else {
                unreachable!()
            };
            let Claim::Survives {
                owners: local,
                lifetime: need,
                ..
            } = &w.claim
            else {
                unreachable!()
            };
            total += n;
            lifetime |= need;
            for root in local {
                if !owners.contains(root) {
                    owners.push(root.clone());
                }
            }
            for &s in &w.pieces {
                if !pieces.contains(&s) {
                    pieces.push(s);
                }
            }
        }
        let possible = g.ways != ways;
        let fact = g
            .unanimous(|_, w| (!possible).then_some(w.fact))
            .unwrap_or(Fact::StorageOn(slot, total, g.ways));
        let claim = Claim::Survives {
            owners,
            lifetime,
            held: held.clone(),
            waiting: waiting.clone(),
            possible,
        };
        ordered.push((
            g.ways.trailing_zeros(),
            Word {
                fact,
                claim,
                pieces,
            },
        ));
    }
    ordered.sort_by_key(|(index, _)| *index);
    Ok(ordered.into_iter().map(|(_, w)| w).collect())
}

impl Page<'_, '_> {
    // A reservation and its call are certain. The prior
    // readers and the remaining restriction can each vary.
    fn loan(&self, at: Date, arrows: On<Arrow>, ways: Ways) -> Result<Arrow> {
        let mut readers = On::default();
        let mut rest = On::default();
        let mut links = vec![];
        let mut bases = On::default();
        let actual = self
            .table
            .consequences
            .readers
            .range((at, 0)..=(at, Slot::MAX))
            .fold(0, |mask, (_, o)| mask | o.ways);
        for (r, mut a) in arrows.into_rows() {
            let Claim::CallBorrow {
                readers: prior,
                still,
                ..
            } = &mut a.word.claim
            else {
                bail!("different argument roles")
            };
            readers.put(r, prior.take())?;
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
        ensure!(
            readers.supporting(|_, p| p.is_some()) == actual,
            "different readers"
        );
        let mut a = bases.common(ways)?;
        let Claim::CallBorrow {
            readers: names,
            still,
            ..
        } = &mut a.word.claim
        else {
            unreachable!()
        };
        *names = if let Some(same) = readers.unanimous(|_, n| Some(n.clone())) {
            same
        } else {
            let mut possible = BTreeSet::new();
            for (_, n) in readers.into_rows() {
                if let Some(Readers::Present { holders, .. }) = n {
                    possible.extend(holders);
                }
            }
            Some(Readers::Possible(possible.into_iter().collect()))
        };
        *still = remaining(&rest, ways)?;
        a.word.pieces = links;
        Ok(a)
    }
}

// A statement about a remaining restriction is certain only
// on its full crossing, including non-paying arrivals.
pub(super) fn remaining(values: &On<Remaining>, support: Ways) -> Result<Option<Remaining>> {
    if values.ways & support == 0 {
        return Ok(None);
    }
    let place = values
        .unanimous(|_, v| Some(v.place))
        .context("different remaining places")?;
    Ok(Some(Remaining {
        place,
        possible: values.ways & support != support || values.iter().any(|(_, v)| v.possible),
    }))
}
