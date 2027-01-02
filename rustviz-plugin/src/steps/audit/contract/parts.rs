//! A field heading must be a child of this declaration, must
//! be selected in the source and must keep its type and numbering.
use super::*;
use history::{Family as _, Payment};

impl Contract {
    pub(super) fn field_headings(&mut self, f: &Function) -> Result<()> {
        for col in f.bindings.len()..self.places.named() {
            let p = self.places.place(col);
            let b = &f.bindings[p.slot];
            let index = p.field.context("root as field heading")?;
            let member = b.members.get(index).context("unknown heading")?;
            let (source, field) = self.places.first(col).context("unmentioned field")?;
            ensure!(
                source.slot == p.slot
                    && field.index == index
                    && field.definition == member.definition
                    && member.visible
                    && Some(behaviour(&field.ty)) == member.transfer,
                "heading on wrong field"
            );
            let parent = &self.columns[p.slot];
            let label = crate::steps::audit::part(&parent.label, &member.name);
            let sentence = |id, claim| {
                Sentence::at(id, claim, b.token)
                    .to(Some(source.token))
                    .to(Some(field.token))
            };
            let mut title = vec![sentence(
                Fact::Heading(col),
                if reference(&b.ty) && takes(&field.ty) {
                    Claim::ReferencedField(label.clone(), field.ty.clone(), parent.label.clone())
                } else if let Some(depth) = basis::boundary(b, index).filter(|_| takes(&field.ty)) {
                    let owner = if depth == 0 {
                        parent.label.clone()
                    } else {
                        let i = b
                            .members
                            .index_of(&member.path[..depth])
                            .context("no owner of protected field")?;
                        crate::steps::audit::part(&parent.label, &b.members[i].name)
                    };
                    Claim::ProtectedField(label.clone(), field.ty.clone(), owner)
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
    pub(in super::super) fn operand(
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
                crate::steps::audit::selected_name(&root.label, Some(sel)),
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
                    value,
                } => {
                    let Some(kept) = left.get(&s) else { continue };
                    let b = &f.bindings[s];
                    let root = match cause {
                        Cause::Field { index, .. } => {
                            if kept.iter().any(|p| p.index == index) {
                                continue;
                            }
                            Some(index)
                        }
                        _ if kept.len() == b.members.len() => continue,
                        _ => None,
                    };
                    let prefix = root.map_or(&[][..], |i| &b.members[i].path[..]);
                    let due: Vec<_> = kept
                        .iter()
                        .filter(|p| b.members.unit(root, p.index))
                        .copied()
                        .collect();
                    ensure!(!due.is_empty(), "unpaid old fields");
                    Self::partial_bill(h, b, s, value, id, &due)?;
                    if let Some(charged) = Self::partial_labels(h, b, value)? {
                        self.replacing.insert(id, charged);
                        continue;
                    }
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
                            .map(|p| crate::steps::audit::part(&b.label, &b.members[p.index].name))
                            .collect(),
                    );
                }
                _ => {}
            }
        }
        Ok(())
    }

    // In an open enum the compiler can retain fewer Drops
    // than the names still present. Basis checked both payment
    // and absence, leaf by leaf, across this whole site.
    fn partial_labels(
        h: &Facts<'_>,
        b: &written::Binding,
        value: Id,
    ) -> Result<Option<Vec<String>>> {
        let Some(table) = h.parts.ladders.get(&value) else {
            return Ok(None);
        };
        let Some(Payment::Fields(indices)) = table.0.values().next() else {
            bail!("partial fallback")
        };
        ensure!(table.0.len() == 1, "unknown partial variant");
        Ok(Some(
            indices
                .iter()
                .map(|&i| crate::steps::audit::part(&b.label, &b.members[i].name))
                .collect(),
        ))
    }

    fn partial_bill(
        h: &Facts<'_>,
        b: &written::Binding,
        s: Slot,
        value: Id,
        id: Id,
        due: &[history::Portion],
    ) -> Result<()> {
        if b.owned().sum() {
            ensure!(
                matches!(h.events[id].action, Action::Drop{value:k,cause:Cause::Replace(owner)|Cause::Exit(owner)} if k==value&&s==owner)
                    && due.iter().all(|p| p.receipt == value),
                "different partial owner"
            );
            if let Some(table) = h.parts.ladders.get(&value) {
                ensure!(
                    table.0.len() == 1
                        && matches!(table.0.values().next(),Some(Payment::Fields(list)) if !list.is_empty() && list.iter().all(|i| due.binary_search_by_key(i, |p|p.index).is_ok())),
                    "wrong selected fields"
                );
            }
        } else {
            ensure!(
                h.parts.drops.get(&id).is_some_and(|bill| bill == due),
                "wrong partial field destruction"
            );
        }
        Ok(())
    }

    pub(super) fn partial_exit(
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
            if *state == State::Empty && b.owned().sum() {
                continue;
            }
            if let State::Moved(_) | State::Partial(_) = state {
                continue;
            }
            let State::Full(receipt) = *state else {
                bail!("missing surviving receipt")
            };
            let member = &b.members[index];
            let name = crate::steps::audit::part(&b.label, &member.name);
            if !b.members[..index].iter().enumerate().any(|(i, m)| {
                member.path.starts_with(&m.path) && matches!(h.parts.exit[&slot][i], State::Full(_))
            }) {
                if member.drops() {
                    drops.push(name.clone());
                }
                left.push(name);
            }
            if b.members.unit(None, index) {
                portions.push(history::Portion { index, receipt });
            }
        }
        if let Some(charged) = Self::partial_labels(h, b, receipt)? {
            drops = charged;
        }
        ensure!(
            drop.is_some() == !drops.is_empty(),
            "wrong drop at partial close"
        );
        if let Some((id, value)) = drop {
            ensure!(receipt == value, "wrong receipt at partial close");
            Self::partial_bill(h, b, slot, value, id, &portions)?;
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
            let (col, order) = if self.omitted.contains(&slot) {
                let (write, p) = h.result_receipt(k, slot)?;
                (p.slot, write)
            } else {
                (self.places.column(source.subject(Some(member))), k)
            };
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
                    .map(|p| crate::steps::audit::part(&b.label, &b.members[p.index].name))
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
            if b.owned().sum() && fields.is_empty() {
                continue;
            }
            let word = Sentence::at(
                Fact::Remaining(k),
                Claim::Remainder(b.label.clone(), fields),
                source.token,
            )
            .to(Some(member.token));
            let dot = changes
                .iter_mut()
                .find(|c| c.order == order && c.words.iter().any(|w| w.fact == Fact::Event(k)))
                .context("field transfer without its balance dot")?;
            dot.words.push(word);
        }
        ensure!(covered.is_empty(), "missing move out of a field");
        Ok(())
    }
}
