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
    target: written::Place,
    through: bool,
    // A nonempty list witnesses occupancy strictly inside a choice
    // that starts with the destination empty on every visit.
    inner: Vec<Site>,
}

pub(in crate::steps::audit) fn results(
    file: &File,
    grid: &Grid,
    f: &Function,
    visits: &[Facts<'_>],
) -> Result<Vec<ResultPlace>> {
    let mut places = BTreeMap::new();
    let mut initial = BTreeSet::new();
    let mut inside = BTreeMap::<usize, BTreeMap<usize, Site>>::new();
    for h in visits {
        let mut used = BTreeSet::new();
        for (i, e) in h.events.iter().enumerate() {
            let (Action::Write {
                target,
                input: Input::From(k),
                ..
            }
            | Action::Store {
                target,
                input: Input::From(k),
                ..
            }) = e.action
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
            let through = h.indirect.contains_key(&i);
            ensure!(
                through == matches!(e.action, Action::Store { .. }),
                "wrong assignment path"
            );
            let kind = match (&f.bindings[target.slot].ty, through) {
                (Kind::Mutable(base), true) => Kind::Value(base.clone()),
                (_, true) => bail!("store by a nonmutable reference"),
                (ty, false) => ty.clone(),
            };
            ensure!(
                kind == *result && !reference(&kind) && kind != Kind::UNIT,
                "wrong result place"
            );
            let keyword = match root.fork.arms[0].label {
                Label::Case { .. } => "match",
                Label::Let { .. } | Label::Then => "if",
                _ => bail!("unknown choice"),
            };
            let anchor = grid.control(file, choice.start, root.fork.test.start, keyword)?;
            if !through {
                // Find the occupant at entry. A move during the expression
                // cannot undo that witness. Count every inner write too,
                // even one followed by an immediate move.
                let mut occupied = false;
                for event in &h.events[..k] {
                    match event.action {
                        Action::Enter { slot } if slot == target.slot => occupied = true,
                        Action::Write { target: p, .. } if p.slot == target.slot => {
                            if p.token.end <= choice.start {
                                occupied = true;
                            } else {
                                ensure!(
                                    choice.start <= p.token.start && p.token.end <= choice.end,
                                    "write outside choice"
                                );
                                inside
                                    .entry(choice.start)
                                    .or_default()
                                    .insert(p.token.start, p.token);
                            }
                        }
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
                    initial.insert(choice.start);
                }
            }
            let expected = ResultPlace {
                slot: target.slot,
                choice,
                keyword,
                anchor,
                kind,
                target,
                through,
                inner: vec![],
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
        let start = place.choice.start;
        if !initial.contains(&start) {
            if let Some(writes) = inside.remove(&start) {
                place.inner.extend(writes.into_values());
            }
        }
        if place.through || initial.contains(&start) || !place.inner.is_empty() {
            place.slot = next;
            next += 1;
        }
    }
    Ok(places.into_values().collect())
}

pub(super) fn find(places: &[ResultPlace], choice: Site) -> Option<&ResultPlace> {
    places
        .binary_search_by_key(&choice.start, |r| r.choice.start)
        .ok()
        .map(|i| &places[i])
        .filter(|r| r.choice == choice)
}

impl ResultPlace {
    pub(super) fn column(&self, f: &Function, i: usize) -> Column {
        let mut label = format!("{} result", self.keyword);
        if i != 0 {
            label.push_str(&crate::steps::words::number(i + 1));
        }
        let mut title = Sentence::at(
            Fact::ResultColumn(self.choice.start),
            if self.through {
                Claim::StoreColumn {
                    pointer: f.bindings[self.target.slot].label.clone(),
                    keyword: self.keyword,
                }
            } else {
                Claim::ResultColumn {
                    name: f.bindings[self.target.slot].label.clone(),
                    keyword: self.keyword,
                    still: self.inner.is_empty(),
                }
            },
            self.target.token,
        )
        .to(Some(self.anchor));
        title.sites.extend_from_slice(&self.inner);
        Column {
            kind: self.kind.clone(),
            label,
            title: vec![title],
            intervals: vec![],
            scope: None,
            unsettled: vec![],
            shadows: vec![],
            changes: vec![],
            full: Access::Waiting,
        }
    }

    pub(super) fn receive(
        &self,
        c: &mut Contract,
        h: &Facts<'_>,
        i: Id,
        seen: &mut BTreeSet<Id>,
    ) -> Result<()> {
        let (kind, leaf, source) = supply(c, h, i, seen)?;
        ensure!(
            self.kind == *kind && self.anchor.end <= leaf.start && leaf.end <= self.choice.end,
            "wrong saved value"
        );
        if let Some(k) = source {
            c.use_input(h, k, Destination::Saving(i, self), seen)?;
        } else {
            let word =
                Sentence::event(i, Claim::Provides(kind.clone()), leaf).to(Some(self.anchor));
            c.columns[self.slot].add(i, h.events[i].row, word, Access::Waiting);
        }
        Ok(())
    }

    pub(super) fn install(
        &self,
        c: &mut Contract,
        h: &Facts<'_>,
        i: Id,
        old: Option<Id>,
    ) -> Result<()> {
        let (Action::Write {
            target,
            input: Input::From(k),
            ..
        }
        | Action::Store {
            target,
            input: Input::From(k),
            ..
        }) = h.events[i].action
        else {
            bail!("missing assignment")
        };
        ensure!(
            target == self.target
                && self.through == matches!(h.events[i].action, Action::Store { .. }),
            "different assignment"
        );
        let col = &c.columns[self.slot];
        ensure!(
            col.changes
                .last()
                .is_some_and(|change| change.marks(k) && change.after == Some(Access::Waiting))
                && h.events[k + 1..i]
                    .iter()
                    .all(|e| matches!(e.action, Action::Drop { .. } | Action::DropThrough { .. })),
            "missing or interrupted result"
        );
        let row = h.events[i].row;
        let moves = takes(&self.kind);
        let word = if let Some((pointer, owners)) = h.indirect.get(&i) {
            let claim = Claim::IndirectWrite(
                pointer.clone(),
                self.kind.clone(),
                WriteFrom::Choice(self.keyword),
            );
            Sentence::event(i, claim, target.token)
                .to(Some(self.anchor))
                .with_sites(owners)
        } else {
            let claim = Claim::Install {
                name: c.columns[target.slot].label.clone(),
                keyword: self.keyword,
                moved: moves,
            };
            Sentence::event(i, claim, target.token).to(Some(self.anchor))
        };
        if self.slot == target.slot {
            ensure!(
                old.is_none() && !col.result(),
                "result over an existing value"
            );
            c.columns[target.slot].install(i, row, word, None);
            return Ok(());
        }
        c.columns[self.slot].close(i, row, vec![word.clone()], None);
        c.accept(h, i, target, old, word.clone());
        ensure!(
            c.transfers
                .insert(
                    i,
                    Transfer {
                        sign: None,
                        row,
                        from: Subject::Slot(self.slot),
                        to: Subject::Slot(target.slot),
                        moves,
                        word,
                    }
                )
                .is_none(),
            "two installations"
        );
        Ok(())
    }
}

// A Save has one of the terminal suppliers of 23. Check it before
// deciding whether this visit owes an arrow or a scalar supply.
fn supply<'h>(
    c: &Contract,
    h: &'h Facts<'_>,
    i: Id,
    seen: &mut BTreeSet<Id>,
) -> Result<(&'h Kind, Site, Option<Id>)> {
    let e = &h.events[i];
    let Action::Save {
        ref input,
        ref result,
        choice,
    } = e.action
    else {
        bail!("missing save")
    };
    let leaf = e.arm_value.context("which arm supplied this value?")?;
    ensure!(
        result != &Kind::UNIT && choice.start < leaf.start && leaf.end <= choice.end,
        "wrong result"
    );
    if let Input::From(k) = *input {
        ensure!(
            k < i
                && (h.events[k].row == e.row
                    || (reference(result) && c.deliveries.get(&i) == Some(&(k, usize::MAX)))),
            "wrong supplying row"
        );
        let (kind, source) = match &h.events[k].action {
            Action::Read { source, .. } => (&c.columns[source.slot].kind, source.token),
            Action::Borrow { source, .. } if reference(result) => (result, source.token),
            Action::Load { source, result, .. } => (result, source.token),
            Action::Call { path, result, .. } => (result, *path),
            Action::Build { shape, result, .. } => (result, shape.head),
            Action::Compute {
                site, result: kind, ..
            } if h.readings.contains_key(&k) => (kind, *site),
            _ => bail!("wrong supplier"),
        };
        // Borrow already has the expected reference kind. For a typed
        // supplier apply the conversion certified at this very event.
        let kind = if h.shared.slices.contains(&k)
            && !matches!(h.events[k].action, Action::Borrow { .. })
        {
            ensure!(
                *kind == Kind::Shared(Ground::String) && *result == Kind::STR,
                "wrong slice input"
            );
            result
        } else {
            kind
        };
        ensure!(
            kind == result && leaf.start <= source.start && source.end <= leaf.end,
            "wrong supplier or type"
        );
        Ok((result, leaf, Some(k)))
    } else {
        ensure!(
            scalar(result) || (result.literal_address() && *input == Input::Constant),
            "missing whole operand"
        );
        if let Input::Computed(k) = *input {
            let (ty, site) = Contract::calculated(h, k, i, seen)?;
            ensure!(ty == *result && site == leaf, "wrong result of calculation");
        }
        Ok((result, leaf, None))
    }
}

// Only the right operand of a built-in update can be a saved
// choice here. It is ready before the target read after the join.
// The caller checks the actual input to the operation.
pub(super) fn update(
    c: &Contract,
    h: &Facts<'_>,
    saved: Id,
    read: Id,
    kind: &Kind,
    seen: &mut BTreeSet<Id>,
) -> Result<Option<Id>> {
    let Action::Save { choice, .. } = h.events[saved].action else {
        bail!("missing update operand")
    };
    let turn = h
        .turns
        .iter()
        .find(|t| t.fork.extent == choice)
        .context("no choice for update")?;
    let arm = turn.fork.arms[turn.arm]
        .body
        .context("missing update arm")?;
    let (ty, leaf, source) = supply(c, h, saved, seen)?;
    ensure!(
        ty == kind
            && scalar(ty)
            && turn.start <= saved
            && saved < turn.end
            && turn.end <= read
            && seen.insert(saved)
            && arm.start <= leaf.start
            && leaf.end <= arm.end,
        "wrong selected update operand"
    );
    Ok(source)
}

pub(super) fn chosen_input<'h>(
    c: &Contract,
    h: &'h Facts<'_>,
    i: Id,
    call: Id,
    head: Site,
    seen: &mut BTreeSet<Id>,
) -> Result<(&'h Kind, Site, Option<Id>)> {
    let Action::Save { choice, .. } = h.events[i].action else {
        bail!("missing argument")
    };
    let turn = h
        .turns
        .iter()
        .find(|t| t.fork.extent == choice)
        .context("no choice for argument")?;
    let (kind, leaf, source) = supply(c, h, i, seen)?;
    let arm = turn.fork.arms[turn.arm]
        .body
        .context("no arm for argument")?;
    ensure!(
        turn.start <= i
            && (i < turn.end
                || (i == turn.end
                    && reference(kind)
                    && match source {
                        Some(k) => turn.start <= k && k < turn.end,
                        None =>
                            kind.literal_address()
                                && matches!(
                                    h.events[i].action,
                                    Action::Save {
                                        input: Input::Constant,
                                        ..
                                    }
                                ),
                    }
                    && h.positions[i] == choice.end))
            && turn.end <= call
            && seen.insert(i)
            && arm.start <= leaf.start
            && leaf.end <= arm.end
            && (head.end <= choice.start
                || (choice.end <= head.start
                    && !reference(kind)
                    && matches!(&h.events[call].action, Action::Call { args, .. }
                        if args.first() == Some(&Input::From(i))))),
        "misplaced argument"
    );
    Ok((kind, leaf, source))
}

pub(super) fn supplied_row(file: &File, h: &Facts<'_>, id: Id) -> Result<usize> {
    let e = &h.events[id];
    if matches!(&e.action, Action::Save { input: Input::Constant, result, .. } if reference(result))
    {
        Ok(literals::result(file, e.arm_value.context("missing literal")?)?.first)
    } else {
        Ok(e.row)
    }
}

pub(super) fn argument(
    file: &File,
    c: &mut Contract,
    h: &Facts<'_>,
    i: Id,
    call: Id,
    seen: &mut BTreeSet<Id>,
) -> Result<()> {
    let (kind, leaf, source) = chosen_input(c, h, i, call, c.calls[&call].1, seen)?;
    if let Some(k) = source {
        c.use_input(h, k, Destination::Argument(call), seen)?;
        // The receiving sign identifies the argument on this arm.
        // A whole result has a second sign for its own supplier.
        if !scalar(kind)
            || matches!(
                h.events[k].action,
                Action::Read { .. } | Action::Build { .. }
            )
        {
            let k = h.visible_source(k)?;
            ensure!(c.transfers.contains_key(&k), "missing argument transfer");
            c.explained.insert(k);
            return Ok(());
        }
    }
    let (name, path) = &c.calls[&call];
    let word = Sentence::event(
        i,
        Claim::SuppliesArgument {
            call: name.clone(),
            ty: kind.clone(),
        },
        leaf,
    )
    .to(Some(*path));
    let sign = FreeSign {
        call,
        row: supplied_row(file, h, i)?,
        word,
    };
    ensure!(c.free.insert(i, sign).is_none(), "reused argument sign");
    Ok(())
}
