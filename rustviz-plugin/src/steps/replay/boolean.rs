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
    pub(super) accepted: BTreeMap<Site, Input>,
    pub(super) writes: BTreeMap<Id, usize>,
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

    // rustc can finish a terminating condition on either exit
    // of the switch. Consume its actual drops before recording a
    // consequence of the operand. Preserve every physical location,
    // in particular the switch itself, for the dataflow checks.
    fn finish_operand(&mut self, next: &mut mir::Location) -> Check<()> {
        let body = self.body;
        if self.program.temporaries.ends.is_empty() {
            return Ok(());
        }
        loop {
            let block = next.block;
            let bb = &body[block];
            if bb.is_cleanup {
                return Err(Error::Order);
            }
            // A no-glue end can occur in a prefix of a block that
            // already contains the first assignment of the arm.
            let mut through = 0;
            let mut private = true;
            for (i, s) in bb.statements.iter().enumerate() {
                if !matches!(s.kind, S::StorageDead(l) if self.outline.named(l).is_none()) {
                    private = false;
                    break;
                }
                let loc = mir::Location {
                    block,
                    statement_index: i,
                };
                if self.temporary_end(loc).is_some() {
                    through = i + 1;
                }
            }
            let loc = body.terminator_loc(block);
            let drop = self.temporary_end(loc).filter(|_| private);
            if drop.is_some() {
                through = bb.statements.len();
            }
            for (i, s) in bb.statements[..through].iter().enumerate() {
                self.walk_statement(
                    mir::Location {
                        block,
                        statement_index: i,
                    },
                    s,
                )?;
            }
            let Some((owner, end)) = drop else {
                next.statement_index = through;
                return Ok(());
            };
            let T::Drop { target, .. } = bb.terminator().kind else {
                return Err(Error::RuntimeDrop);
            };
            self.path.push(loc);
            self.end_temporary(loc, owner, end)?;
            next.block = target;
        }
    }

    pub(super) fn tested_boolean(
        &mut self,
        test: Site,
        mut value: Option<Value>,
        mut edge: Option<&mut mir::Location>,
    ) -> Check<Input> {
        let steps = self
            .outline
            .boolean
            .inputs
            .remove(&test)
            .ok_or(Error::Choices)?;
        for step in steps {
            value = Some(match step {
                Finish::Right(key) => {
                    if let Some(next) = edge.take() {
                        self.finish_operand(next)?;
                    }
                    self.finish_boolean(key, value)?
                }
                Finish::Both {
                    left,
                    op,
                    whole,
                    row,
                } => {
                    if let Some(next) = edge.take() {
                        self.finish_operand(next)?;
                    }
                    let a = self.booleans.accepted.remove(&left).ok_or(Error::Choices)?;
                    let b = value.ok_or(Error::Operand)?.input;
                    let id = self.record(
                        whole.end,
                        row,
                        Compute {
                            site: whole,
                            operator: Operator::Both(op, left),
                            args: vec![a, b],
                            kind: Kind::Value(Ground::Bool),
                            result: Kind::Value(Ground::Bool),
                        },
                    );
                    Value {
                        input: Input::Computed(id),
                        row: Some(row),
                        constant: None,
                    }
                }
                Finish::Not(site, last) => {
                    let arg = value.ok_or(Error::Operand)?;
                    let row = last.or(arg.row).ok_or(Error::Operand)?;
                    self.calculated(site, row, Operator::Not, Some(arg))
                }
            });
        }
        if let Some(next) = edge {
            self.finish_operand(next)?;
        }
        Ok(value.ok_or(Error::Operand)?.input)
    }

    // A real success and a bypass which already established that
    // result pay the same outstanding test, exactly once.
    pub(super) fn accept(
        &mut self,
        test: Site,
        value: Option<Value>,
        next: Option<&mut mir::Location>,
    ) -> Check<()> {
        let input = self.tested_boolean(test, value, next)?;
        if self.booleans.accepted.insert(test, input).is_some() {
            return Err(Error::Choices);
        }
        Ok(())
    }

    pub(super) fn checked_unit(&mut self, site: Site, s: &mir::Statement<'tcx>) -> Check<()> {
        let S::Assign(a) = &s.kind else {
            return Err(Error::Order);
        };
        let value = self.booleans.accepted.remove(&site).ok_or(Error::Choices)?;
        let id = self.record(
            site.end,
            site.last,
            Compute {
                site,
                operator: Operator::Assert,
                args: vec![value],
                kind: Kind::Value(Ground::Bool),
                result: Kind::UNIT,
            },
        );
        self.store(
            a.0,
            Value {
                input: Input::Computed(id),
                row: Some(site.last),
                constant: None,
            },
            s.source_info.span.source_callsite(),
        )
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
            let key = t.fork.test;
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
                self.early_writes.insert(self.events.len(), step);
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
            .remove(&test)
            .ok_or(Error::Choices)?;
        let Pending { step, span, right } =
            self.booleans.active.remove(&i).ok_or(Error::Destination)?;
        let value = self.finish_boolean(test, right)?;
        let Input::Computed(id) = value.input else {
            unreachable!()
        };
        self.booleans.writes.insert(id, step);
        self.deliver_boolean(saved.place.into(), value, span, step)
    }
}
