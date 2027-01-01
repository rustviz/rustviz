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
                .selection()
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
                Claim::Heading(label.clone(), field.ty.clone()),
            )];
            if !b.mutable {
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
                full: parent.full,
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
        // Index a partial installation by its receipt, independent
        // of the lexical order of the selected names.
        let mut incomplete = BTreeSet::new();
        for (id, e) in h.events.iter().enumerate() {
            match e.action {
                Action::Read {
                    field: Some(_),
                    receipt,
                    mode: Mode::Move,
                    ..
                } => {
                    incomplete.insert(receipt);
                }
                Action::Drop {
                    value,
                    cause: Cause::Replace(s),
                } if incomplete.contains(&value) => {
                    let b = &f.bindings[s];
                    let mut fields = vec![];
                    for p in h
                        .parts
                        .drops
                        .get(&id)
                        .context("missing partial replacement")?
                    {
                        ensure!(
                            p.receipt == value && b.members[p.index].drops(),
                            "wrong partial replacement"
                        );
                        fields.push(format!("{}.{}", b.label, b.members[p.index].name));
                    }
                    ensure!(!fields.is_empty(), "empty replacing drop");
                    self.replacing.insert(id, fields);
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
            if let State::Moved(_) = state {
                continue;
            }
            ensure!(*state == State::Full(receipt), "wrong surviving receipt");
            let member = &b.members[index];
            let name = format!("{}.{}", b.label, member.name);
            left.push(name.clone());
            if member.drops() {
                drops.push(name);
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
        for (&k, kept) in &h.parts.remaining {
            let Action::Read {
                source,
                field: Some(member),
                mode: Mode::Move,
                ..
            } = &h.events[k].action
            else {
                bail!("remainder without a move")
            };
            let slot = source.slot;
            let col = self
                .places
                .column(history::Subject::member(slot, member.index));
            let b = &f.bindings[slot];
            let fields = kept
                .iter()
                .map(|p| format!("{}.{}", b.label, b.members[p.index].name))
                .collect();
            let word = Sentence::at(
                Fact::Remaining(k),
                Claim::Remainder(b.label.clone(), fields),
                source.token,
            )
            .to(Some(member.token));
            let dot = self.columns[col]
                .changes
                .iter_mut()
                .find(|c| c.order == k && c.words.iter().any(|w| w.fact == Fact::Event(k)))
                .context("field transfer without a source dot")?;
            dot.words.push(word);
        }
        Ok(())
    }
}
