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
            let initial = ds.supporting(|r, _| {
                t.history(r)
                    .piece
                    .as_ref()
                    .is_some_and(|p| p.from.is_some() && !p.back)
            });
            let skipped = ds.supporting(|r, _| {
                t.history(r).piece.as_ref().is_some_and(|p| {
                    p.from.is_some() && !p.back && p.to.is_none() && p.departure.is_none()
                })
            });
            let inside = ds.iter().all(|(r, d)| {
                t.history(r).piece.as_ref().is_some_and(|p| {
                    p.to.is_some()
                        || p.departure
                            .is_some_and(|jump| d.install.is_some_and(|at| at < jump.first))
                })
            });
            old.claim =
                if destroyed != ways && ty == crate::steps::Kind::STRING && destroyed == skipped {
                    Claim::ReplacementAfterSkip
                } else if destroyed != ways
                    && ty == crate::steps::Kind::STRING
                    && inside
                    && destroyed == initial
                {
                    Claim::FirstReplacement
                } else if destroyed != ways {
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
            states.add(t, r, s)?
        }
        states.repaired(
            t,
            self.f,
            slot,
            leaving.iter().map(|(r, &state)| (r, state)),
        );
        let destroyed = t.payments.destroyed.get(&(at, slot)).map_or(0, |o| o.ways);
        ensure!(
            destroyed == ds.supporting(|_, d| d.drop.is_some()),
            "missing destruction at close"
        );
        if destroyed != 0 {
            let paid = self.drops.entry((slot, Fact::End(slot))).or_default();
            ensure!(*paid & ways == 0, "two departures on one visit");
            *paid |= destroyed;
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
        } else if destroyed != 0
            && self.f.bindings[slot].ty == crate::steps::Kind::STRING
            && destroyed
                == ds.supporting(|r, _| {
                    t.history(r).piece.as_ref().is_some_and(|p| {
                        p.from.is_some() && !p.back && p.to.is_none() && p.departure.is_none()
                    })
                })
        {
            Exit::NoIterations
        } else if destroyed != 0 {
            Exit::MaybeDropped {
                still: !states.empty,
                moves: states.moves(ways),
            }
        } else if states.losses.is_empty() {
            Exit::Plain
        } else if !states.empty && !states.full && states.losses.len() == 1 {
            Exit::Moved(states.losses.values().next().unwrap().first)
        } else {
            Exit::Departed(states.moves(ways).context("missing departing move")?)
        };
        word.pieces.extend(states.losses.values().copied());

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
    if values.ways & support == 0 {
        return Ok(None);
    }
    let remaining = values
        .unanimous(|_, v| Some(*v))
        .context("different remaining restrictions")?;
    ensure!(
        values.ways & !remaining.coverage.on == 0,
        "no evidence on a paying visit"
    );
    Ok(Some(remaining))
}
