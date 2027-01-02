//! Check a record stroke without trusting its neighbouring dots.
//! At each measured height intersect the periods of occupancy of
//! this path with *all* the loan intervals that cover it.
use super::*;
use history::{Action, BorrowKind, Mode};

impl Geometry {
    pub(in crate::steps::audit) fn states(
        &self,
        h: &Facts<'_>,
        c: &Contract,
        column: Slot,
        states: &mut BTreeMap<Px, Option<Access>>,
    ) -> Result<()> {
        let subject = c.places.place(column);
        let slot = subject.slot;
        if !c.places.families.contains_key(&slot) {
            return self.joined_loans(column, states);
        }
        let start = *self.begins.get(&slot).context("no family beginning")?;
        let close = *self.closed.get(&slot).context("no family end")?;
        let height = |id| {
            self.order
                .get(&self.stamp(id)?)
                .copied()
                .context("missing record date")
        };
        let touches = |other: Option<usize>| match (subject.field, other) {
            (Some(i), Some(j)) => {
                let members = &h.f.bindings[slot].members;
                members[i]
                    .path
                    .iter()
                    .zip(&members[j].path)
                    .all(|(a, b)| a == b)
            }
            _ => true,
        };
        let mut occupancy = BTreeMap::from([(start, false)]);
        for (i, event) in h.events.iter().enumerate() {
            match &event.action {
                Action::Enter { slot: x } | Action::Empty { slot: x } if *x == slot => {
                    occupancy.insert(height(i)?, matches!(event.action, Action::Enter { .. }));
                }
                Action::Write { target, .. } if target.slot == slot => {
                    occupancy.insert(height(i)?, true);
                }
                Action::WriteField { target, field, .. }
                    if target.slot == slot && touches(Some(field.index)) =>
                {
                    let kept = h.parts.remaining.get(&i).context("no field balance")?;
                    let present = match subject.field {
                        Some(j) => kept.iter().any(|p| p.index == j),
                        None => kept.len() == h.parts.exit[&slot].len(),
                    };
                    occupancy.insert(height(i)?, present);
                }
                Action::Read {
                    source,
                    mode: Mode::Move,
                    field,
                    ..
                } if source.slot == slot && touches(field.as_ref().map(|s| s.index)) => {
                    occupancy.insert(height(i)?, false);
                }
                _ => {}
            }
        }

        let mut intervals = vec![];
        let mut stops: BTreeSet<_> = occupancy.keys().chain(states.keys()).copied().collect();
        stops.insert(close);
        for (id, end) in h.shared.ends.iter().enumerate() {
            let k = end.issue;
            let p = h.shared.loans[&k].place();
            if p.slot != slot || !touches(p.field) {
                continue;
            }
            let Action::Borrow { access, .. } = h.events[k].action else {
                bail!("missing loan")
            };
            let owner = c.places.column(p);
            let a = self.axis(owner, k)?.1;
            let b = if let Some(history::Holder::Storage { slot: base, .. }) =
                end.last().map(|u| u.by)
            {
                ensure!(base == slot && access.through, "invalid base at retirement");
                close
            } else if c.columns[owner]
                .changes
                .iter()
                .any(|d| d.words.iter().any(|w| w.fact == Fact::Direct(k, id)))
            {
                let last = self.releases[id]
                    .0
                    .checked_sub(1)
                    .context("missing final argument")?;
                ensure!(
                    self.joined
                        .get(&last)
                        .is_some_and(|by| by.contains_key(&owner)),
                    "no joined issue at final argument"
                );
                height(last)?
            } else {
                self.axis(owner, self.release(id)?)?.1
            };
            ensure!(
                start <= a && a <= b && b <= close,
                "invalid measured loan interval"
            );
            stops.extend([a, b]);
            intervals.push((a, b, access.kind == BorrowKind::Mutable));
        }
        states.clear();
        for y in stops {
            ensure!(start <= y && y <= close, "field outside parent");
            if y == close {
                states.insert(y, None);
                continue;
            }
            let present = *occupancy.range(..=y).next_back().context("no occupancy")?.1;
            let mut paint = if present {
                c.columns[column].full
            } else {
                Access::None
            };
            for &(a, b, exclusive) in &intervals {
                // A loan of an intact field can overlap a missing
                // sibling. Taking the intersection never restores
                // even a read to an incomplete root.
                if a <= y && y < b {
                    if exclusive {
                        paint = Access::None
                    } else if paint == Access::ReadWrite {
                        paint = Access::Read
                    }
                }
            }
            states.insert(y, Some(paint));
        }
        Ok(())
    }
}

impl Geometry {
    /// Measure the rendered word. Even a column with no dot on
    /// this horizontal still needs full clearance on either side.
    pub(in crate::steps::audit) fn label(
        &mut self,
        el: Element<'_>,
        receiving: Option<Slot>,
        name: &str,
        (track, baseline): Point,
        right: bool,
    ) -> Result<(Px, Px)> {
        let mut tag = Tag::open(el, "text")?;
        tag.expect("class", "label")?;
        let mut style = String::from("font-size:12px;direction:ltr");
        if let Some(s) = receiving {
            style.push(';');
            style.push_str(&ink(Subject::Slot(self.binding(s)).color()));
        }
        tag.expect("style", style)?;
        tag.expect("text-anchor", if right { "start" } else { "end" })?;
        let x = tag.coord("x")?;
        let width = 14 * name.width() as Px;
        let (lo, hi) = if right {
            (x, x + width)
        } else {
            (x - width, x)
        };
        ensure!(
            tag.coord("y")? == baseline
                && text(el)? == name
                && self.columns.values().all(|&c| c + 10 < lo || c - 10 > hi),
            "wrong field name or position"
        );
        tag.finish()?;
        self.lettering.entry(track).or_default().push((lo, hi));
        self.bounds.include(lo, hi);
        Ok((lo, hi))
    }

    pub(in crate::steps::audit) fn dot_label(
        &self,
        slot: Slot,
        group: &[Change],
    ) -> Result<Option<String>> {
        let mut found = None;
        for word in group.iter().flat_map(|c| &c.words) {
            let k = match word.fact {
                Fact::Event(i) => i,
                Fact::Release(i) => self.release(i)?,
                _ => continue,
            };
            if self.dots_only.contains(&k) && self.labels[&k].0 == slot {
                ensure!(found.is_none() && group.len() == 1, "overlaid field label");
                found = Some(self.labels[&k].1.clone());
            }
        }
        Ok(found)
    }
}
