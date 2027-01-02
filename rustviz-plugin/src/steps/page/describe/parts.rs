//! The explanation of an incomplete value, or of a restriction
//! which reaches a parent or a child as well as the loan's subject.
use super::*;
use crate::steps::words::{HeldPlace, RecordLine};
use history::{Family, Subject};

impl Book<'_> {
    pub(super) fn record(
        &self,
        subject: Subject,
        name: String,
        root: &history::Answer,
        hidden: Option<(String, String)>,
        links: &mut Vec<Site>,
    ) -> Line {
        let slot = subject.slot;
        let owner = &self.f.bindings[slot];
        let a = subject.field.map_or(root, |i| &root.fields[i]);
        let mut text = RecordLine {
            name,
            hidden,
            missing: vec![],
            readable: vec![],
            movable: vec![],
            refill: vec![],
            loans: vec![],
        };
        if matches!(a.state, State::Partial(_)) || (!a.read && a.hidden_by.is_none()) {
            // Each list is a frontier. Saying the whole address
            // moved also accounts for the street inside it.
            for i in owner
                .members
                .subtree(subject.field)
                .skip(usize::from(subject.field.is_some()))
            {
                let m = &owner.members[i];
                let child = &root.fields[i];
                let parent = owner.members.parent_of(i).map_or(root, |p| &root.fields[p]);
                if matches!(parent.state, State::Moved(_)) {
                    continue;
                }
                let place = crate::steps::words::part(&owner.label, &m.name);
                if let State::Moved(k) = child.state {
                    let Read {
                        source,
                        field: Some(s),
                        ..
                    } = &self.h.events[k].action
                    else {
                        unreachable!("a field transfer left the hole")
                    };
                    links.extend([source.token, s.token]);
                    text.missing.push((place.clone(), self.h.events[k].row));
                    if child.assign {
                        text.refill.push(place.clone());
                    }
                }
                if child.read && !parent.read {
                    text.readable.push(place.clone());
                }
                if child.take == Some(true) && parent.take != Some(true) {
                    text.movable.push(place);
                }
            }
        }
        // A single holder can keep several issues. Partition before
        // removing duplicate call names, or one field could disappear.
        let mut by_issue = BTreeMap::<Id, Vec<Holder>>::new();
        for d in &a.demands {
            by_issue.entry(d.issue).or_default().push(d.by);
        }
        for (issue, by) in by_issue {
            let Borrow {
                access,
                source,
                field,
                ..
            } = &self.h.events[issue].action
            else {
                unreachable!()
            };
            links.push(source.token);
            let place = if let Some(s) = field {
                links.push(s.token);
                crate::steps::words::part(&owner.label, &owner.members[s.index].name)
            } else {
                owner.label.clone()
            };
            let mut indirect = false;
            let mut holders = vec![];
            let mut sent = std::collections::BTreeSet::new();
            for who in by {
                // A first name on the pattern is the immediate
                // holder of the field indicated on its arrow.
                let directly = matches!(who,Holder::Named{receipt,..} if matches!(self.h.events[receipt].action,
                    Write{input:Input::From(k),..} if matches!(self.view.subject_mark(k),Some(branch::SubjectMark::Bind(a,..)) if a.issue==issue)));
                indirect |=
                    access.kind == BorrowKind::Shared && !directly && narrower(self.h, issue, who);
                let (label, direct) = match who {
                    Holder::Named { slot, receipt } => {
                        let v = &self.f.bindings[slot];
                        indirect |=
                            matches!(self.h.shared.references[&receipt].origin, Origin::Result(_));
                        links.push(v.token);
                        (
                            v.label.clone(),
                            v.ty.is_mutable_reference()
                                && by_address(self.f, self.h, receipt, issue),
                        )
                    }
                    Holder::Argument { operand, call } => {
                        let (label, site) = &self.body.calls[&call];
                        links.extend([argument(self.h, operand), *site]);
                        if !sent.insert(call) {
                            continue;
                        }
                        (
                            label.clone(),
                            operand == issue && !self.h.shared.weakens(operand),
                        )
                    }
                    Holder::Lifetime {
                        argument: Some((operand, call)),
                        ..
                    } => {
                        indirect = true;
                        let (label, site) = &self.body.calls[&call];
                        links.extend([argument(self.h, operand), *site]);
                        if !sent.insert(call) {
                            continue;
                        }
                        (label.clone(), false)
                    }
                    Holder::Parameter { slot } | Holder::Lifetime { slot, .. } => {
                        indirect = true;
                        links.push(self.f.bindings[slot].token);
                        (self.f.bindings[slot].label.clone(), false)
                    }
                    _ => unreachable!("final use at a gap"),
                };
                indirect |= access.kind == BorrowKind::Mutable && !direct;
                holders.push(label);
            }
            let end = &self.h.shared.ends[self.view.until()[&issue]];
            let until = match end.requirement() {
                history::Requirement::Use(id) => {
                    let last = demand(self.f, self.h, id);
                    links.push(last.site);
                    links.extend(last.finish(self.file));
                    last.end
                }
                history::Requirement::Entrance { turn } => {
                    let t = &self.h.turns[turn];
                    links.push(branch::entrance(self.file, &t.fork, t.arm).1);
                    t.fork.arms[t.arm]
                        .body
                        .map_or(t.fork.test.last, |b| b.first)
                }
            };
            text.loans.push(HeldPlace {
                place,
                access: access.named(field.is_some()),
                holders,
                indirect,
                until,
            });
        }
        Line::Record(Box::new(text))
    }
}

impl Body {
    pub(super) fn field_headings(&mut self, f: &Function) {
        for col in f.bindings.len()..self.groups.named() {
            let (p, field) = self.groups.first(col).unwrap();
            let b = &f.bindings[p.slot];
            let label = crate::steps::words::part(&b.label, &b.members[field.index].name);
            let title = |fact, claim| {
                Word::new(fact, claim, b.token)
                    .also(p.token)
                    .also(field.token)
            };
            let mut heading = vec![title(
                Fact::Heading(col),
                if b.ty.is_reference() && field.ty.moves() {
                    Claim::ReferencedField(label.clone(), field.ty.clone(), b.label.clone())
                } else if let Some(prefix) = b.drop_owner(field.index).filter(|_| field.ty.moves())
                {
                    let owner = b.members.index_of(prefix).map_or_else(
                        || b.label.clone(),
                        |i| crate::steps::words::part(&b.label, &b.members[i].name),
                    );
                    Claim::ProtectedField(label.clone(), field.ty.clone(), owner)
                } else {
                    Claim::Heading(label.clone(), field.ty.clone())
                },
            )];
            if matches!(b.ty, Kind::Shared(_)) {
                heading.push(title(
                    Fact::Fixed(col),
                    Claim::SharedField(b.label.clone(), label.clone()),
                ));
            } else if !b.fields_mutable() {
                heading.push(title(
                    Fact::Fixed(col),
                    Claim::FixedField(b.label.clone(), label.clone()),
                ));
            }
            let parent = &self.columns[p.slot];
            self.columns.push(Column {
                label,
                heading,
                scope: parent.scope.clone(),
                inside: Inside::default(),
                invalid: parent.invalid.clone(),
                hidden: parent.hidden.clone(),
                spelling: parent.spelling.clone(),
                unsettled: parent.unsettled.clone(),
            });
            self.intervals.push(vec![]);
        }
    }
}

impl Book<'_> {
    pub(super) fn field_intervals(
        &mut self,
        i: usize,
        slot: Slot,
        gap: &history::Gap,
        parent: &history::Answer,
    ) {
        let Some(family) = self.body.groups.families.get(&slot) else {
            return;
        };
        let b = &self.f.bindings[slot];
        for &col in &family[1..] {
            let (p, field) = self.body.groups.first(col).unwrap();
            let answer = &parent.fields[field.index];
            let name = self.body.columns[col].label.clone();
            let mut links = vec![p.token, field.token];
            let hidden = answer.hidden_by.map(|s| {
                let other = &self.f.bindings[s];
                links.push(other.token);
                (b.spelling.clone(), other.label.clone())
            });
            let ancestor = if let State::Moved(k) = answer.state {
                self.h.events[k]
                    .action
                    .selection()
                    .filter(|(_, s)| s.index != field.index)
            } else {
                None
            };
            let line = if let Some((source, prior)) = ancestor {
                let State::Moved(k) = answer.state else {
                    unreachable!()
                };
                links.extend([source.token, prior.token]);
                Line::MissingRoot {
                    field: name,
                    owner: crate::steps::words::part(&b.label, &b.members[prior.index].name),
                    moved: Some(self.h.events[k].row),
                    hidden,
                }
            } else if matches!(parent.state, State::Empty | State::Moved(_)) {
                let moved = if let State::Moved(k) = parent.state {
                    if let Read { source, .. } = self.h.events[k].action {
                        links.push(source.token);
                    }
                    Some(self.h.events[k].row)
                } else {
                    None
                };
                Line::MissingRoot {
                    field: name,
                    owner: b.label.clone(),
                    moved,
                    hidden,
                }
            } else if answer.invalid.is_some() {
                self.invalid(answer, name, hidden, &mut links)
            } else if matches!(answer.state, State::Partial(_)) || !answer.demands.is_empty() {
                self.record(
                    Subject::member(slot, field.index),
                    name,
                    parent,
                    hidden,
                    &mut links,
                )
            } else {
                let when = match answer.state {
                    State::Moved(k) => {
                        let (p, f) = self.h.events[k].action.selection().unwrap();
                        links.extend([p.token, f.token]);
                        Some(self.h.events[k].row)
                    }
                    State::Full(_) => None,
                    _ => unreachable!("installed parent"),
                };
                if let Some((spelling, by)) = hidden {
                    Line::Shadow {
                        name,
                        spelling,
                        by,
                        value: when.map_or(Hidden::Full, Hidden::Moved),
                    }
                } else if let Some(line) = when {
                    Line::Lost { name, line }
                } else {
                    Line::Full(name, field.ty.clone())
                }
            };
            let claim = Claim::AtBreak(line, answer.permissions(false));
            let word = links
                .into_iter()
                .fold(Word::new(Fact::Gap(i, col), claim, b.token), Word::also);
            let brush = self.brush(answer);
            self.body.intervals[col].push(Interval {
                inline: gap.inline,
                actual: None,
                first: gap.first,
                last: gap.last,
                brush,
                word,
            });
        }
    }
    pub(super) fn brush(&self, answer: &history::Answer) -> Brush {
        if answer.invalid.is_some() || answer.demands.iter().any(|d|
            matches!(self.h.events[d.issue].action, Borrow { access, .. } if access.kind==BorrowKind::Mutable)) {
            Brush::Missing
        } else if answer.hidden_by.is_some() && matches!(answer.state, State::Full(_)) {
            Brush::Hidden
        } else if answer.exclusive {
            Brush::Full
        } else if answer.read {
            Brush::Double
        } else {
            Brush::Missing
        }
    }
}

impl Book<'_> {
    pub(super) fn operand_name(&self, id: Id, slot: Slot) -> String {
        if let Some((source, field)) = self.h.events[id].action.occurrence() {
            crate::steps::words::part(&self.f.bindings[source.slot].label, &field.spelling)
        } else {
            self.body.columns[slot].label.clone()
        }
    }

    pub(super) fn link_field(&self, id: Id, word: Word) -> Word {
        if let Some((_, f)) = self.h.events[id].action.occurrence() {
            word.also(f.token)
        } else {
            word
        }
    }
}

impl Book<'_> {
    fn portion_names(&self, slot: Slot, kept: &[history::Portion]) -> Vec<String> {
        let b = &self.f.bindings[slot];
        kept.iter()
            .filter(|p| {
                b.members
                    .parent_of(p.index)
                    .is_none_or(|j| kept.binary_search_by_key(&j, |q| q.index).is_err())
            })
            .map(|p| crate::steps::words::part(&b.label, &b.members[p.index].name))
            .collect()
    }

    fn partial_labels(&self, slot: Slot, receipt: Id) -> Option<Vec<String>> {
        let table = self.h.parts.ladders.get(&receipt)?;
        let [history::Payment::Fields(paid)] = table.0.values().collect::<Vec<_>>()[..] else {
            return None;
        };
        let b = &self.f.bindings[slot];
        Some(
            paid.iter()
                .map(|&i| crate::steps::words::part(&b.label, &b.members[i].name))
                .collect(),
        )
    }

    pub(super) fn old_fields(&self, slot: Slot, drop: Id) -> Option<Vec<String>> {
        let Drop { value, cause } = self.h.events[drop].action else {
            return None;
        };
        let b = &self.f.bindings[slot];
        let index = match cause {
            Cause::Replace(_) => None,
            Cause::Field { index, .. } => Some(index),
            _ => return None,
        };
        self.h
            .parts
            .remaining
            .range(value..drop)
            .rev()
            .find(|(i, _)| {
                self.h.events[**i]
                    .action
                    .field_change()
                    .is_some_and(|(p, _)| p.slot == slot)
            })
            .filter(|(_, kept)| match index {
                None => kept.len() < self.f.bindings[slot].members.len(),
                Some(i) => !kept.iter().any(|p| p.index == i),
            })
            .map(|(_, kept)| {
                if let Some(charged) = self.partial_labels(slot, value) {
                    return charged;
                }
                let paid = kept
                    .iter()
                    .filter(|p| {
                        b.members.contains_path(index, p.index) && b.members[p.index].drops()
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                self.portion_names(slot, &paid)
            })
    }

    pub(super) fn partial_exit(&self, slot: Slot, drop: Option<Id>) -> Exit {
        let b = &self.f.bindings[slot];
        let mut drops = vec![];
        let left = self.h.parts.exit[&slot]
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                matches!(s, State::Full(_))
                    && b.members
                        .parent_of(*i)
                        .is_none_or(|p| !matches!(self.h.parts.exit[&slot][p], State::Full(_)))
            })
            .map(|(i, _)| {
                let name = crate::steps::words::part(&b.label, &b.members[i].name);
                if drop.is_some() && b.members[i].drops() {
                    drops.push(name.clone());
                }
                name
            })
            .collect();
        if let State::Partial(receipt) = self.h.exit[slot] {
            if let Some(charged) = self.partial_labels(slot, receipt) {
                drops = charged;
            }
        }
        Exit::Parts { left, drops }
    }

    // A direct move within a record has one visible height for
    // two different balances. Show the balance after the write,
    // on the receipt. Otherwise the move speaks for its own source.
    pub(super) fn remainders(&mut self) {
        let mut owed = BTreeMap::<(Slot, Fact), Vec<Word>>::new();
        let mut partial = std::collections::BTreeSet::new();
        let mut within = BTreeMap::new();
        for (id, event) in self.h.events.iter().enumerate() {
            if let Write { target, .. } = event.action {
                partial.remove(&target.slot);
            }
            let Some((p, s)) = event.action.field_change() else {
                continue;
            };
            let kept = &self.h.parts.remaining[&id];
            let col = match self.view.subject_mark(id) {
                Some(branch::SubjectMark::Receive(_, _, dest)) => dest.slot,
                _ => self.body.groups.column(p.subject(Some(s))),
            };
            let owner = &self.f.bindings[p.slot];
            let fact = Fact::Remaining(id);
            let word = |claim| Word::new(fact, claim, p.token).also(s.token);
            let (at, explanation) = match event.action {
                Read { .. } => {
                    partial.insert(p.slot);
                    if let Destination::Store(write, target) = self.to[id] {
                        if target.slot == p.slot
                            && self.h.events[write].action.destination_field().is_some()
                        {
                            within.insert(write, (p.token, s.token));
                            continue;
                        }
                    }
                    if kept.is_empty() && owner.owned().sum() {
                        continue;
                    }
                    let fields = self.portion_names(p.slot, kept);
                    (
                        Fact::Event(id),
                        word(Claim::Remainder(owner.label.clone(), fields)),
                    )
                }
                WriteField { .. } => {
                    let from = within.remove(&id);
                    let claim = if kept.len() == owner.members.len() && partial.remove(&p.slot) {
                        Claim::Restored(owner.label.clone())
                    } else if from.is_some() {
                        Claim::AfterAssignment(self.portion_names(p.slot, kept))
                    } else {
                        continue;
                    };
                    let balance = match from {
                        Some((base, field)) => Word::new(fact, claim, base)
                            .also(field)
                            .also(p.token)
                            .also(s.token),
                        None => word(claim),
                    };
                    (Fact::Event(id), balance)
                }
                _ => unreachable!(),
            };
            owed.entry((col, at)).or_default().push(explanation);
        }
        debug_assert!(within.is_empty());
        for moment in &mut self.body.moments {
            for dot in &mut moment.dots {
                let words = dot.dates().find_map(|fact| owed.remove(&(dot.slot, fact)));
                if let Some(words) = words {
                    dot.words.extend(words);
                }
            }
        }
        debug_assert!(owed.is_empty());
    }
}

impl Book<'_> {
    // A collapsed column needs a name for each selection. The
    // producer owns the outgoing end, an installation owns the
    // incoming end. A release reverses the original direction.
    pub(super) fn field_labels(&mut self) {
        let label = |fact: Fact| {
            let k = match fact {
                Fact::Event(k) | Fact::Direct(k, _) => k,
                Fact::Release(i) => self.h.shared.ends[i].issue,
                _ => return None,
            };
            if let Some(branch::SubjectMark::Bind(a, ..)) = self.view.subject_mark(k) {
                let base = match self.h.events[a.issue].action.selection() {
                    Some((p, s)) => {
                        crate::steps::words::part(&self.f.bindings[p.slot].label, &s.spelling)
                    }
                    None => self.f.bindings[a.place.slot].label.clone(),
                };
                let name = if let Some((_, s)) = self.h.events[k].action.selection() {
                    crate::steps::words::part(&base, &s.spelling)
                } else if base != self.body.columns[a.column].label {
                    base
                } else {
                    return None;
                };
                return Some((a.column, name));
            }
            let (p, s) = self.h.events[k].action.occurrence()?;
            let col = self.body.groups.column(p.subject(Some(s)));
            let owner = &self.f.bindings[p.slot].label;
            (col == p.slot).then(|| (col, crate::steps::words::part(&owner, &s.spelling)))
        };
        for m in &mut self.body.moments {
            if let Some(a) = &mut m.arrow {
                if let Some((s, name)) = label(a.word.fact) {
                    let end = usize::from(a.from != Port::Column(s));
                    a.fields[end] = Some(name);
                }
                if let Fact::Event(k) = a.word.fact {
                    if let Destination::Store(write, _) = self.to[k] {
                        if let Some((s, name)) = label(Fact::Event(write)) {
                            debug_assert_eq!(a.to, Port::Column(s));
                            a.fields[1] = Some(name);
                        }
                    }
                }
                if a.from == a.to {
                    if let Some(dest) = a.fields[1].take() {
                        a.fields[0] = Some(match a.fields[0].take() {
                            Some(src) if src != dest => format!("{src} to {dest}"),
                            _ => dest,
                        });
                    }
                }
            } else {
                for d in &mut m.dots {
                    d.label = d.words.iter().find_map(|w| {
                        let (s, name) = label(w.fact)?;
                        (s == d.slot).then_some(name)
                    });
                }
            }
        }
    }
}
