//! Recover each waiting result from its consumer. Its name, type and
//! source keyword have to agree wherever that consumer is reached.
use super::*;

#[derive(PartialEq, Eq)]
pub(in crate::steps::audit) struct ResultPlace {
    pub(in crate::steps::audit) slot: Slot,
    pub(in crate::steps::audit) choice: Site,
    pub(super) keyword: &'static str,
    pub(super) anchor: Site,
    kind: Kind,
}

pub(in crate::steps::audit) fn results(
    file: &File,
    grid: &Grid,
    f: &Function,
    visits: &[&History],
) -> Result<Vec<ResultPlace>> {
    let mut places = BTreeMap::new();
    let mut separate = BTreeSet::new();
    for &h in visits {
        let mut used = BTreeSet::new();
        for (i, e) in h.events.iter().enumerate() {
            let Action::Write {
                target,
                input: Input::From(k),
            } = e.action
            else {
                continue;
            };
            let Action::Save {
                choice, ref result, ..
            } = h.events[k].action
            else {
                continue;
            };
            let root = h
                .turns
                .iter()
                .find(|t| t.fork.extent == choice)
                .context("result without choice")?;
            ensure!(
                root.start <= k
                    && k < root.end
                    && root.end <= i
                    && target.token.end <= choice.start
                    && e.row == choice.last
                    && e.arm_value.is_none()
                    && used.insert(choice.start),
                "result outside assignment"
            );
            let kind = f.bindings[target.slot].ty.clone();
            ensure!(
                kind == *result && !kind.is_reference() && kind != Kind::UNIT,
                "wrong result place"
            );
            let keyword = match root.fork.arms[0].label {
                Label::Case { .. } => "match",
                Label::Let { .. } | Label::Then => "if",
                _ => bail!("unknown choice"),
            };
            let anchor = grid.control(file, choice.start, root.fork.test.start, keyword)?;
            // Follow the lifetime of the old occupant. A move before
            // this expression clears the place. A move during the
            // expression proves it needed the column on the way in.
            let mut occupied = false;
            for event in &h.events[..k] {
                match event.action {
                    Action::Enter { slot } if slot == target.slot => occupied = true,
                    Action::Write { target: p, .. } if p.slot == target.slot => occupied = true,
                    Action::Read {
                        source,
                        mode: Mode::Move,
                        ..
                    } if source.slot == target.slot && source.token.end <= choice.start => {
                        occupied = false
                    }
                    _ => {}
                }
            }
            if occupied {
                separate.insert(choice.start);
            }
            let expected = ResultPlace {
                slot: target.slot,
                choice,
                keyword,
                anchor,
                kind,
            };
            if let Some(prior) = places.get(&choice.start) {
                ensure!(prior == &expected, "different results on one occurrence");
            } else {
                places.insert(choice.start, expected);
            }
        }
    }
    let mut next = f.bindings.len();
    for place in places.values_mut() {
        if separate.contains(&place.choice.start) {
            place.slot = next;
            next += 1;
        }
    }
    Ok(places.into_values().collect())
}

pub(super) fn find(places: &[ResultPlace], choice: Site) -> Result<&ResultPlace> {
    places
        .binary_search_by_key(&choice.start, |r| r.choice.start)
        .ok()
        .map(|i| &places[i])
        .filter(|r| r.choice == choice)
        .context("save without installation")
}

impl ResultPlace {
    pub(super) fn column(&self, i: usize) -> Column {
        let mut label = format!("{} result", self.keyword);
        if i != 0 {
            label.push_str(&crate::steps::words::number(i + 1));
        }
        Column {
            kind: self.kind.clone(),
            label,
            title: vec![],
            intervals: vec![],
            shadows: vec![],
            changes: vec![],
            full: Access::Waiting,
        }
    }

    pub(super) fn receive(
        &self,
        c: &mut Contract,
        h: &History,
        i: Id,
        seen: &mut BTreeSet<Id>,
    ) -> Result<()> {
        let e = &h.events[i];
        let Action::Save {
            ref input,
            ref result,
            ..
        } = e.action
        else {
            bail!("missing save")
        };
        let leaf = e.arm_value.context("which arm supplied this value?")?;
        let col = &c.columns[self.slot];
        let empty = if col.result() {
            col.changes.is_empty()
        } else {
            col.changes
                .last()
                .is_some_and(|change| change.after == Some(Access::None))
        };
        ensure!(
            self.kind == *result
                && empty
                && self.anchor.end <= leaf.start
                && leaf.end <= self.choice.end,
            "wrong saved value"
        );
        if let Input::From(k) = *input {
            ensure!(k < i && h.events[k].row == e.row, "wrong supplying row");
            let (kind, source) = match &h.events[k].action {
                Action::Read { source, .. } => (&c.columns[source.slot].kind, source.token),
                Action::Call { path, result, .. } => (result, *path),
                _ => bail!("wrong supplier"),
            };
            ensure!(
                kind == result && leaf.start <= source.start && source.end <= leaf.end,
                "wrong supplier or type"
            );
            c.use_input(h, k, Destination::Saving(i, self), seen)?;
        } else {
            ensure!(scalar(result), "missing whole operand");
            if let Input::Computed(k) = *input {
                let (ty, site) = Contract::calculated(h, k, i, seen)?;
                ensure!(ty == *result && site == leaf, "wrong result of calculation");
            }
            let word =
                Sentence::event(i, Claim::Provides(result.clone()), leaf).to(Some(self.anchor));
            c.columns[self.slot].add(i, e.row, word, Access::Waiting);
        }
        Ok(())
    }

    pub(super) fn install(
        &self,
        c: &mut Contract,
        h: &History,
        i: Id,
        old: Option<Id>,
    ) -> Result<()> {
        let Action::Write {
            target,
            input: Input::From(k),
        } = h.events[i].action
        else {
            bail!("missing assignment")
        };
        let col = &c.columns[self.slot];
        ensure!(
            col.changes
                .last()
                .is_some_and(|change| change.order == k && change.after == Some(Access::Waiting))
                && h.events[k + 1..i]
                    .iter()
                    .all(|e| matches!(e.action, Action::Drop { .. })),
            "missing or interrupted result"
        );
        let row = h.events[i].row;
        let moves = self.kind.moves();
        let claim = Claim::Install {
            name: c.columns[target.slot].label.clone(),
            keyword: self.keyword,
            moved: moves,
        };
        let word = Sentence::event(i, claim, target.token).to(Some(self.anchor));
        if self.slot == target.slot {
            ensure!(
                old.is_none() && !col.result(),
                "result over an existing value"
            );
            c.columns[target.slot].install(i, row, word, None);
            return Ok(());
        }
        c.columns[self.slot].close(i, row, word.clone(), None);
        c.columns[target.slot].install(i, row, word.clone(), old.map(|j| (j, target.token)));
        ensure!(
            c.transfers
                .insert(
                    i,
                    Transfer {
                        row,
                        from: Subject::Slot(self.slot),
                        to: Subject::Slot(target.slot),
                        moves,
                        word,
                        sign: vec![],
                    }
                )
                .is_none(),
            "two installations"
        );
        Ok(())
    }
}
