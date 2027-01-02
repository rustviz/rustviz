//! Number a source trace only after all of its destruction sites
//! have their common style. Every reference to a provisional
//! number is either a cut or the identity of a retained operation.
use super::*;

struct Numbers {
    before: Vec<usize>,
}

impl Numbers {
    fn id(&self, k: &mut usize) -> Check<()> {
        if self.before[*k] == self.before[*k + 1] {
            return Err(Error::Choices);
        }
        *k = self.before[*k];
        Ok(())
    }

    fn state(&self, state: &mut State) -> Check<()> {
        match state {
            State::Empty => Ok(()),
            State::Partial(k) | State::Full(k) | State::Moved(k) => self.id(k),
        }
    }

    fn input(&self, input: &mut Input) -> Check<()> {
        match input {
            Input::Constant => Ok(()),
            Input::From(k) | Input::Computed(k) => self.id(k),
        }
    }

    fn action(&self, a: &mut Action) -> Check<()> {
        match a {
            Enter { .. } | Empty { .. } | Retire { .. } => (),
            Mention {
                receipt, former, ..
            } => {
                for k in receipt.iter_mut().chain(former) {
                    self.id(k)?
                }
            }
            Read { receipt, .. }
            | Load { receipt, .. }
            | DropThrough { receipt, .. }
            | Borrow { receipt, .. }
            | Inspect { receipt, .. }
            | Complete { call: receipt }
            | Drop { value: receipt, .. }
            | Unused { value: receipt } => self.id(receipt)?,
            Store { input, receipt, .. } => {
                self.id(receipt)?;
                self.input(input)?;
            }
            Write { input, .. }
            | WriteField { input, .. }
            | Save { input, .. }
            | Return { input } => self.input(input)?,
            Compute { args, .. } | Call { args, .. } => {
                for i in args {
                    self.input(i)?
                }
            }
            Build { fields, .. } => {
                for field in fields {
                    match &mut field.element {
                        Element::Constant { cut, .. } => *cut = self.before[*cut],
                        Element::Produced(k) => self.id(k)?,
                    }
                }
            }
        }
        Ok(())
    }

    fn bind<T>(&self, entries: BTreeMap<Id, T>) -> Check<BTreeMap<Id, T>> {
        entries
            .into_iter()
            .map(|(mut k, v)| {
                self.id(&mut k)?;
                Ok((k, v))
            })
            .collect()
    }
}

pub(super) fn finalize(frame: &mut Frame<'_>, tables: BTreeMap<Id, Ladder>) -> Check<()> {
    let mut before = Vec::with_capacity(frame.events.len() + 1);
    let mut found = BTreeSet::new();
    frame.events.retain(|e| {
        before.push(before.len() - found.len());
        if let Drop {
            value,
            cause: Cause::Exit(_) | Cause::Replace(_),
        } = e.action
        {
            if let Some(table) = tables.get(&value) {
                if !table.0.values().any(Payment::retained) {
                    found.insert(value);
                    return false;
                }
            }
        }
        true
    });
    before.push(frame.events.len());
    if found.len()
        != tables
            .values()
            .filter(|t| !t.0.values().any(Payment::retained))
            .count()
    {
        return Err(Error::Choices);
    }
    if found.is_empty() {
        frame.parts.ladders = tables;
        return Ok(());
    }
    let n = Numbers { before };
    for e in &mut frame.events {
        n.action(&mut e.action)?;
    }
    for t in &mut frame.turns {
        t.start = n.before[t.start];
        t.end = n.before[t.end];
        n.input(&mut t.input)?;
    }
    for c in &mut frame.closes {
        c.cut = n.before[c.cut]
    }
    for c in &mut frame.cuts {
        c.at = n.before[c.at];
        for s in c.states.iter_mut().chain(c.fields.iter_mut().flatten()) {
            n.state(s)?
        }
    }
    for s in frame
        .slots
        .iter_mut()
        .chain(frame.fields.iter_mut().flatten())
    {
        n.state(s)?
    }
    for entries in [&mut frame.parts.remaining, &mut frame.parts.drops] {
        *entries = n.bind(std::mem::take(entries))?;
        for p in entries.values_mut().flatten() {
            n.id(&mut p.receipt)?
        }
    }
    frame.parts.ladders = n.bind(tables)?;
    frame.forwarded = n.bind(std::mem::take(&mut frame.forwarded))?;
    for step in frame.forwarded.values_mut().flatten() {
        step.cut = n.before[step.cut];
    }
    frame.slices = std::mem::take(&mut frame.slices)
        .into_iter()
        .map(|mut k| {
            n.id(&mut k)?;
            Ok(k)
        })
        .collect::<Check<_>>()?;
    Ok(())
}
