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
    field: Option<history::Selection>,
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
    named: usize,
) -> Result<Vec<ResultPlace>> {
    let mut places = BTreeMap::new();
    let mut initial = BTreeSet::new();
    let mut inside = BTreeMap::<_, BTreeMap<_, Site>>::new();
    for h in visits {
        let mut used = BTreeSet::new();
        for (i, e) in h.events.iter().enumerate() {
            let (Action::Write {
                target,
                input: Input::From(k),
                ..
            }
            | Action::WriteField {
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
                    && used.insert(choice.bounds()),
                "result outside assignment"
            );
            let through = h.indirect.contains_key(&i);
            ensure!(
                through == matches!(e.action, Action::Store { .. }),
                "wrong assignment path"
            );
            let field = e.action.destination_field().cloned();
            let kind = if let Some(sel) = &field {
                sel.ty.clone()
            } else {
                match (&f.bindings[target.slot].ty, through) {
                    (Kind::Mutable(base), true) => Kind::Value(base.clone()),
                    (_, true) => bail!("store by a nonmutable reference"),
                    (ty, false) => ty.clone(),
                }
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
            if !through && field.is_none() {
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
                                    .entry(choice.bounds())
                                    .or_default()
                                    .insert(p.token.bounds(), p.token);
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
                    initial.insert(choice.bounds());
                }
            }
            let expected = ResultPlace {
                slot: target.slot,
                choice,
                keyword,
                anchor,
                kind,
                target,
                field,
                through,
                inner: vec![],
            };
            if let Some(prior) = places.get(&choice.bounds()) {
                ensure!(prior == &expected, "different results on one occurrence");
            } else {
                places.insert(choice.bounds(), expected);
            }
        }
    }
    let mut next = named;
    for place in places.values_mut() {
        let key = place.choice.bounds();
        if !initial.contains(&key) {
            if let Some(writes) = inside.remove(&key) {
                place.inner.extend(writes.into_values());
            }
        }
        if place.through
            || place.field.is_some()
            || initial.contains(&key)
            || !place.inner.is_empty()
        {
            place.slot = next;
            next += 1;
        }
    }
    Ok(places.into_values().collect())
}

pub(super) fn find(places: &[ResultPlace], choice: Site) -> Option<&ResultPlace> {
    places
        .binary_search_by_key(&choice.bounds(), |r| r.choice.bounds())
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
            if let Some(field) = &self.field {
                Claim::FieldColumn {
                    name: crate::steps::audit::selected_name(
                        &f.bindings[self.target.slot].label,
                        Some(field),
                    ),
                    keyword: self.keyword,
                }
            } else if self.through {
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
        .to(Some(self.anchor))
        .to(self.field.as_ref().map(|s| s.token));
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
        let word = if let Some(k) = source {
            // A read, call or finished product reaches this column
            // on the very transfer that supplies it. A loan can end
            // before the private Save. Date both tips at k and keep
            // i as the identity of the value awaiting installation.
            c.use_input(h, k, Destination::Saving(self), seen)?;
            let t = c.transfers.get(&k).context("missing result transfer")?;
            ensure!(
                t.to == Subject::Slot(self.slot)
                    && t.row == h.events[i].row
                    && c.deliveries.insert(i, (k, usize::MAX)).is_none(),
                "different supplier of a saved value"
            );
            t.word.clone()
        } else {
            Sentence::event(i, provides(h, leaf, kind, None)?, leaf).to(Some(self.anchor))
        };
        c.columns[self.slot].add(i, h.events[i].row, word, Access::Waiting);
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
        | Action::WriteField {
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
                && self.field.as_ref() == h.events[i].action.destination_field()
                && self.through == matches!(h.events[i].action, Action::Store { .. }),
            "different assignment"
        );
        // The syntax walk matched this exact input to the store
        // and checked the join. Check the last effect on this
        // column. Other columns can close while the value waits.
        let col = &c.columns[self.slot];
        ensure!(
            k < i
                && matches!(h.events[k].action, Action::Save { choice, .. } if choice == self.choice)
                && col
                    .changes
                    .last()
                    .is_some_and(|change| change.marks(k) && change.after == Some(Access::Waiting)),
            "missing or interrupted result"
        );
        let row = h.events[i].row;
        let moves = takes(&self.kind);
        let (receiving, name, _) = c.operand(target, self.field.as_ref());
        let member = self.field.as_ref().map(|s| s.token);
        let word = if let Some((pointer, owners)) = h.indirect.get(&i) {
            let claim = Claim::IndirectWrite(
                pointer.clone(),
                self.kind.clone(),
                WriteFrom::Choice(self.keyword),
            );
            Sentence::event(i, claim, target.token)
                .to(Some(self.anchor))
                .to(member)
                .with_sites(owners)
        } else {
            let claim = Claim::Install {
                name,
                keyword: self.keyword,
                moved: moves,
            };
            Sentence::event(i, claim, target.token)
                .to(Some(self.anchor))
                .to(member)
        };
        if self.slot == receiving {
            ensure!(
                old.is_none() && !col.result(),
                "result over an existing value"
            );
            c.columns[receiving].install(i, row, word, None);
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
                        to: Subject::Slot(receiving),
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

// A match can enclose an if or conversely. Recover the smallest
// enclosing choice from the supplier, then read its selected index.
pub(super) fn provides(h: &Facts<'_>, at: Site, ty: &Kind, call: Option<&str>) -> Result<Claim> {
    use crate::steps::words::BranchName;
    let turn = h
        .turns
        .iter()
        .filter(|t| {
            t.fork.arms[t.arm]
                .body
                .is_some_and(|body| body.start <= at.start && at.end <= body.end)
        })
        .min_by_key(|t| t.fork.extent.end - t.fork.extent.start)
        .context("supply without a selected block")?;
    let branch = match (turn.fork.arms[0].label, turn.arm) {
        (Label::Case { .. }, _) => BranchName::MatchArm,
        (Label::Then | Label::Let { .. }, 0) => BranchName::IfBlock,
        (Label::Then | Label::Let { .. }, 1) if matches!(turn.fork.arms[1].label, Label::Else) => {
            BranchName::ElseBranch
        }
        _ => bail!("no result on this branch"),
    };
    Ok(Claim::Provides {
        branch,
        ty: ty.clone(),
        call: call.map(str::to_owned),
    })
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
        // The syntax check has already followed the reference from
        // this supplier through all adjustments to the precise Save.
        // Ground values arrive unchanged.
        let source = match &h.events[k].action {
            Action::Read { source, field, .. }
                if reference(result)
                    || field
                        .as_ref()
                        .map_or(&c.columns[source.slot].kind, |s| &s.ty)
                        == result =>
            {
                source.token
            }
            Action::Borrow { source, .. } if reference(result) => source.token,
            Action::Load {
                source, result: ty, ..
            } if ty == result => source.token,
            Action::Call {
                path, result: ty, ..
            } if reference(result) || ty == result => *path,
            Action::Build {
                shape, result: ty, ..
            } if ty == result => shape.head,
            _ => bail!("wrong supplier or type"),
        };
        ensure!(
            leaf.start <= source.start && source.end <= leaf.end,
            "wrong supply token"
        );
        Ok((result, leaf, Some(k)))
    } else {
        ensure!(
            scalar(result) || (*result == Kind::STR && *input == Input::Constant),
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

pub(super) fn argument(
    c: &mut Contract,
    h: &Facts<'_>,
    i: Id,
    call: Id,
    seen: &mut BTreeSet<Id>,
) -> Result<()> {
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
                            *kind == Kind::STR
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
            && c.calls[&call].1.end <= choice.start,
        "misplaced argument"
    );
    if let Some(k) = source {
        c.use_input(h, k, Destination::Argument(call), seen)?;
        // Only a scalar forwarded straight from another call has
        // no transfer. A copy through a pointer still has a sender.
        // Its receiving sign explains that argument on this arm.
        if matches!(&h.events[k].action, Action::Call { result, .. } if scalar(result)) {
            ensure!(!c.transfers.contains_key(&k), "extra scalar transfer");
        } else {
            ensure!(
                c.transfers
                    .get(&k)
                    .is_some_and(|t| t.to == Subject::Call(call)),
                "missing argument transfer"
            );
            c.explained.insert(k);
            return Ok(());
        }
    }
    let (name, path) = &c.calls[&call];
    let word = Sentence::event(i, provides(h, leaf, kind, Some(name))?, leaf).to(Some(*path));
    let sign = FreeSign {
        call,
        row: h.events[i].row,
        word,
    };
    ensure!(c.free.insert(i, sign).is_none(), "reused argument sign");
    Ok(())
}
