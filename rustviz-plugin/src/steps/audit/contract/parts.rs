//! A field heading must be a child of this declaration, must
//! be selected in the source and must keep its type and numbering.
use super::*;

impl Contract {
    pub(super) fn field_headings(&mut self, f: &Function, h: &Facts<'_>) -> Result<()> {
        for col in f.bindings.len()..self.places.named() {
            let p = self.places.place(col);
            let b = &f.bindings[p.slot];
            let index = p.field.context("root as field heading")?;
            let member = b.members.get(index).context("unknown heading")?;
            let k = self.places.first(col).context("unmentioned field")?;
            let (source, field) = h.events[k]
                .action
                .occurrence()
                .context("missing selection")?;
            ensure!(
                source.slot == p.slot
                    && field.index == index
                    && field.definition == member.definition
                    && member.visible
                    && behaviour(&field.ty) == member.transfer,
                "heading on wrong field"
            );
            let parent = &self.columns[p.slot];
            let label = format!("{}.{}", parent.label, member.name);
            let sentence = |id, claim| {
                Sentence::at(id, claim, b.token)
                    .to(Some(source.token))
                    .to(Some(field.token))
            };
            let mut title = vec![sentence(
                Fact::Heading(col),
                if reference(&b.ty) && takes(&field.ty) {
                    Claim::ReferencedField(label.clone(), field.ty.clone(), parent.label.clone())
                } else {
                    Claim::Heading(label.clone(), field.ty.clone())
                },
            )];
            let writable = match b.ty {
                Kind::Value(_) => b.mutable,
                Kind::Mutable(_) => true,
                Kind::Shared(_) => false,
            };
            if matches!(b.ty, Kind::Shared(_)) {
                title.push(sentence(
                    Fact::Fixed(col),
                    Claim::SharedField(parent.label.clone(), label.clone()),
                ));
            } else if !writable {
                title.push(sentence(
                    Fact::Fixed(col),
                    Claim::FixedField(parent.label.clone(), label.clone()),
                ));
            }
            self.columns.push(Column {
                label,
                title,
                scope: parent.scope.clone(),
                kind: field.ty.clone(),
                changes: vec![],
                intervals: vec![],
                shadows: parent.shadows.clone(),
                unsettled: vec![],
                full: if writable {
                    Access::ReadWrite
                } else {
                    Access::Read
                },
            });
        }
        Ok(())
    }
}

impl Contract {
    // A field can share a column without sharing its spelling, its
    // type, the transfer mode, the occurrence or the links.
    pub(super) fn operand(
        &self,
        p: written::Place,
        field: Option<&history::Selection>,
    ) -> (Slot, String, Kind) {
        let root = &self.columns[p.slot];
        match field {
            None => (p.slot, root.label.clone(), root.kind.clone()),
            Some(sel) => (
                self.places
                    .column(history::Subject::member(p.slot, sel.index)),
                format!("{}.{}", root.label, sel.spelling),
                sel.ty.clone(),
            ),
        }
    }
}

impl Contract {
    pub(super) fn replacements(&mut self, f: &Function, h: &Facts<'_>) -> Result<()> {
        // At replacement compare the actual receipts due with the
        // last full children, even if they came from different writes.
        let mut left = BTreeMap::new();
        for (id, e) in h.events.iter().enumerate() {
            if let Some((p, _)) = e.action.field_change() {
                left.insert(p.slot, &h.parts.remaining[&id]);
            }
            match e.action {
                Action::Write { target, .. } => {
                    left.remove(&target.slot);
                }
                Action::Drop {
                    cause: cause @ (Cause::Replace(s) | Cause::Field { slot: s, .. }),
                    ..
                } => {
                    let Some(kept) = left.get(&s) else { continue };
                    let b = &f.bindings[s];
                    let prefix = match cause {
                        Cause::Field { index, .. } => {
                            if kept.iter().any(|p| p.index == index) {
                                continue;
                            }
                            &b.members[index].path[..]
                        }
                        _ if kept.len() == b.members.len() => continue,
                        _ => &[],
                    };
                    let due = h
                        .parts
                        .drops
                        .get(&id)
                        .context("missing partial replacement")?;
                    ensure!(
                        !due.is_empty()
                            && due.iter().eq(kept.iter().filter(|p| {
                                let m = &b.members[p.index];
                                m.path.starts_with(prefix)
                                    && m.drops()
                                    && b.members
                                        .get(p.index + 1)
                                        .is_none_or(|next| !next.path.starts_with(&m.path))
                            })),
                        "wrong partial replacement"
                    );
                    self.replacing.insert(
                        id,
                        kept.iter()
                            .filter(|p| {
                                let m = &b.members[p.index];
                                m.drops()
                                    && m.path.starts_with(prefix)
                                    && !kept.iter().any(|a| {
                                        a.index < p.index
                                            && m.path.starts_with(&b.members[a.index].path)
                                    })
                            })
                            .map(|p| format!("{}.{}", b.label, b.members[p.index].name))
                            .collect(),
                    );
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn partial_exit(
        &self,
        f: &Function,
        h: &Facts<'_>,
        slot: Slot,
        receipt: Id,
        drop: Option<(Id, Id)>,
    ) -> Result<(Exit, Option<Id>)> {
        let b = &f.bindings[slot];
        let mut left = vec![];
        let mut drops = vec![];
        let mut portions = vec![];
        for (index, state) in h
            .parts
            .exit
            .get(&slot)
            .context("missing family")?
            .iter()
            .enumerate()
        {
            if let State::Moved(_) | State::Partial(_) = state {
                continue;
            }
            let State::Full(receipt) = *state else {
                bail!("missing surviving receipt")
            };
            let member = &b.members[index];
            let name = format!("{}.{}", b.label, member.name);
            if !b.members[..index].iter().enumerate().any(|(i, m)| {
                member.path.starts_with(&m.path) && matches!(h.parts.exit[&slot][i], State::Full(_))
            }) {
                if member.drops() {
                    drops.push(name.clone());
                }
                left.push(name);
            }
            if member.drops()
                && b.members
                    .get(index + 1)
                    .is_none_or(|next| !next.path.starts_with(&member.path))
            {
                portions.push(history::Portion { index, receipt });
            }
        }
        ensure!(
            drop.is_some() == !drops.is_empty(),
            "wrong drop at partial close"
        );
        if let Some((id, value)) = drop {
            ensure!(
                receipt == value && h.parts.drops.get(&id) == Some(&portions),
                "wrong order at partial close"
            );
        }
        Ok((Exit::Parts { left, drops }, drop.map(|(k, _)| k)))
    }

    pub(super) fn remainders(&mut self, f: &Function, h: &Facts<'_>) -> Result<()> {
        // Start at the consumer. A field move whose receiving
        // field has this same parent gets one final balance here.
        // The intermediate balance was still checked by members().
        let mut covered = BTreeSet::new();
        for (&k, kept) in h.parts.remaining.iter().rev() {
            let (source, member) = h.events[k]
                .action
                .field_change()
                .context("balance without a change")?;
            let slot = source.slot;
            let col = self.places.column(source.subject(Some(member)));
            let b = &f.bindings[slot];
            let changes = &mut self.columns[col].changes;
            let names = || {
                kept.iter()
                    .filter(|p| {
                        !kept.iter().any(|other| {
                            other.index < p.index
                                && b.members[p.index]
                                    .path
                                    .starts_with(&b.members[other.index].path)
                        })
                    })
                    .map(|p| format!("{}.{}", b.label, b.members[p.index].name))
                    .collect::<Vec<_>>()
            };
            if let Action::WriteField { ref input, .. } = h.events[k].action {
                let incoming = match *input {
                    Input::From(i) => match &h.events[i].action {
                        Action::Read {
                            source: p,
                            field: Some(f),
                            mode: Mode::Move,
                            ..
                        } if p.slot == slot => {
                            ensure!(i < k && covered.insert(i), "repeated field move");
                            Some((p.token, f.token))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                let claim = if h.restored.contains(&k) {
                    Claim::Restored(b.label.clone())
                } else if incoming.is_some() {
                    ensure!(
                        !kept.is_empty() && kept.len() < b.members.len(),
                        "no partial result"
                    );
                    Claim::AfterAssignment(names())
                } else {
                    continue;
                };
                let dot = changes
                    .iter_mut()
                    .find(|c| c.order == k)
                    .context("missing field receipt")?;
                let balance = match incoming {
                    Some((owner, field)) => Sentence::at(Fact::Remaining(k), claim, owner)
                        .to(Some(field))
                        .to(Some(source.token)),
                    None => Sentence::at(Fact::Remaining(k), claim, source.token),
                };
                dot.words.push(balance.to(Some(member.token)));
                continue;
            }
            if covered.remove(&k) {
                continue;
            }
            let fields = names();
            let word = Sentence::at(
                Fact::Remaining(k),
                Claim::Remainder(b.label.clone(), fields),
                source.token,
            )
            .to(Some(member.token));
            let dot = changes
                .iter_mut()
                .find(|c| c.order == k && c.words.iter().any(|w| w.fact == Fact::Event(k)))
                .context("field transfer without a source dot")?;
            dot.words.push(word);
        }
        ensure!(covered.is_empty(), "missing move out of a field");
        Ok(())
    }
}
