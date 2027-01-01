//! The operand of a SwitchInt and the write to a Boolean place
//! can each finish several enclosing expressions. Consume them in
//! order. Only the former can also decide another arm on this edge.
use super::*;
use outline::Finish;

struct Pending {
    step: usize,
    span: Span,
    right: Option<Value>,
}

#[derive(Default)]
pub(super) struct Results {
    active: BTreeMap<usize, Pending>,
    // A fresh name can be initialized inside the operand, before
    // it comes into scope. Retain the physical instruction for the
    // initialization census even when the result waits for drops.
    pub installed: BTreeMap<Id, usize>,
}

impl<'tcx> Machine<'_, 'tcx> {
    fn calculated(
        &mut self,
        site: Site,
        row: usize,
        operator: Operator,
        value: Option<Value>,
    ) -> Value {
        let id = self.record(
            site.end,
            row,
            Compute {
                site,
                operator,
                kind: Kind::Value(Ground::Bool),
                args: value.into_iter().map(|v| v.input).collect(),
                result: Kind::Value(Ground::Bool),
            },
        );
        Value {
            input: Input::Computed(id),
            row: Some(row),
            constant: None,
            text: None,
        }
    }

    fn finish_boolean(&mut self, test: Site, right: Option<Value>) -> Check<Value> {
        let n = self.open.pop().ok_or(Error::Choices)?;
        let turn = &mut self.turns[n];
        let Label::Right(op) = turn.fork.arms[0].label else {
            return Err(Error::Choices);
        };
        if turn.fork.test != test || right.is_some() != (turn.arm == 0) {
            return Err(Error::Choices);
        }
        turn.end = self.events.len();
        self.visits[n].after = self.path.len();
        let site = turn.fork.extent;
        let row = turn.fork.join;
        Ok(self.calculated(site, row, Operator::Logical(op), right))
    }

    pub(super) fn tested_boolean(&mut self, test: Site, mut value: Option<Value>) -> Check<Input> {
        let steps = self
            .outline
            .boolean
            .inputs
            .remove(&test.start)
            .ok_or(Error::Choices)?;
        for step in steps {
            value = Some(match step {
                Finish::Right(key) => self.finish_boolean(key, value)?,
                Finish::Not(site, last) => {
                    let arg = value.ok_or(Error::Operand)?;
                    let row = last.or(arg.row).ok_or(Error::Operand)?;
                    self.calculated(site, row, Operator::Not, Some(arg))
                }
            });
        }
        Ok(value.ok_or(Error::Operand)?.input)
    }

    pub(super) fn store(&mut self, p: mir::Place<'tcx>, value: Value, span: Span) -> Check<()> {
        self.deliver_boolean(p, value, span, self.path.len())
    }

    /// If this is the private destination or dormant binding of an
    /// enclosing calculation, it has exactly one initial write on this
    /// visit. Only another short circuit can share that destination.
    fn deliver_boolean(
        &mut self,
        p: mir::Place<'tcx>,
        value: Value,
        span: Span,
        step: usize,
    ) -> Check<()> {
        if let Some(&i) = self.open.last() {
            let t = &self.turns[i];
            let key = t.fork.test.start;
            if let Some(saved) = self.outline.boolean.stored.get(&key) {
                if Some(saved.place) == p.as_local() {
                    let physical = self.path[step - 1];
                    let right = if let Some(arm) = t.fork.arms[t.arm].body {
                        let here = site(self.file, span)?;
                        if physical == saved.bypass || here.start < arm.start || here.end > arm.end
                        {
                            return Err(Error::Operand);
                        }
                        Some(value)
                    } else {
                        if physical != saved.bypass || value.input != Input::Constant {
                            return Err(Error::Operand);
                        }
                        None
                    };
                    if self
                        .booleans
                        .active
                        .insert(i, Pending { step, span, right })
                        .is_some()
                    {
                        return Err(Error::Destination);
                    }
                    return Ok(());
                }
            }
        }
        if step != self.path.len() {
            let local = p.as_local().ok_or(Error::Destination)?;
            if let Some(slot) = self.outline.named(local) {
                if self.outline.vars[slot].uninitialized || self.named[slot].is_some() {
                    return Err(Error::Destination);
                }
                self.booleans.installed.insert(self.events.len(), step);
            }
        }
        self.receive(p, value, span)
    }

    pub(super) fn join_boolean(&mut self, i: usize) -> Check<()> {
        let test = self.turns[i].fork.test;
        let saved = self
            .outline
            .boolean
            .stored
            .remove(&test.start)
            .ok_or(Error::Choices)?;
        let Pending { step, span, right } =
            self.booleans.active.remove(&i).ok_or(Error::Destination)?;
        let value = self.finish_boolean(test, right)?;
        self.deliver_boolean(saved.place.into(), value, span, step)
    }
}
