//! A word is a proposed sequence of arm numbers. Each selected
//! expression determines whether there must be another number and
//! the exact choice it must answer. The operation positions locate
//! the cuts even when there is no operation in an arm.
use super::*;
use crate::steps::words::Ground;
use history::{Arm, Fork, Label, Logical, Operator, Turn};

// A skip fixes an answer only along a direct test chain. A
// comparison, a block and even the use of a saved Boolean are
// fresh tests. Use the previously visited syntax, never a value
// guessed from the contents of a slot.
fn forced(turns: &[Turn], label: Label, reversed: bool, mut e: &Expr) -> Result<Option<usize>> {
    let mut first = match label {
        Label::Then => !reversed,
        Label::Right(op) => op == Logical::And,
        _ => return Ok(None),
    };
    loop {
        match &e.form {
            Form::Calculate {
                op: Operator::Not,
                args,
            } => {
                first = !first;
                e = args.first().context("missing negated test")?;
            }
            Form::Choose { arms, dispatch, .. } => {
                let Some(Label::Right(op)) = arms.first().map(|a| a.label) else {
                    return Ok(None);
                };
                let t = turns
                    .iter()
                    .rev()
                    .find(|t| t.fork.test == *dispatch)
                    .context("missing earlier decision")?;
                if t.arm == 1 {
                    return Ok(Some(usize::from(first != (op == Logical::Or))));
                }
                e = arms[0].body.as_ref().context("missing right side")?;
            }
            _ => return Ok(None),
        }
    }
}

fn source(events: &[Event], id: Option<Id>) -> Input {
    match id {
        Some(k)
            if matches!(&events[k].action, Action::Compute { .. })
                && !elements::reference(&events[k].action) =>
        {
            Input::Computed(k)
        }
        Some(k) => Input::From(k),
        None => Input::Constant,
    }
}

impl Scan<'_> {
    pub(super) fn select(
        &mut self,
        e: &Expr,
        test: &Expr,
        subject_site: Site,
        reversed: bool,
        arms: &[written::Alternative],
        outgoing: Option<Outgoing>,
        inherited: Option<Site>,
    ) -> Result<Option<Id>> {
        let subject = self.expression(test)?;
        let n = self.result.turns.len();
        let edge = self.basis.via.get(n).context("missing choice in word")?;
        ensure!(
            edge.test == subject_site && edge.arity == arms.len(),
            "wrong choice in word"
        );
        let arm = edge.arm;
        let selected = arms.get(arm).context("unknown chosen arm")?;
        let fixed = forced(&self.result.turns, arms[0].label, reversed, test)?;
        ensure!(
            edge.determined == fixed.is_some() && fixed.is_none_or(|i| i == arm),
            "wrong consequence of earlier test"
        );
        let points = self.basis.positions;
        let start = points.partition_point(|&p| p <= subject_site.end);
        ensure!(subject.is_none_or(|k| k < start), "late test result");
        let input = self.input(subject);
        if matches!(test.form, Form::Call { .. })
            && matches!(test.ty, Kind::Value(Ground::Whole(_)))
        {
            let call = subject.context("missing result for variant test")?;
            let read = self.need(At::InspectResult(call))?;
            ensure!(
                call + 1 == read
                    && read + 1 == start
                    && points[read] == subject_site.end
                    && self.basis.events[read].row == self.basis.events[call].row,
                "wrong tag read"
            );
        }
        self.boundary(start, None)?;
        let fork = Fork {
            extent: e.site,
            join: e.ungrouped.last,
            test: subject_site,
            arms: arms
                .iter()
                .map(|a| Arm {
                    label: a.label,
                    body: a.body.as_ref().map(|body| body.site),
                })
                .collect(),
        };
        self.result.turns.push(Turn {
            fork,
            determined: edge.determined,
            arm,
            input,
            start,
            end: start,
        });
        let delay = inherited.or_else(|| outgoing.map(|_| e.site));
        let supplied = match &selected.body {
            Some(body) => self.delivered(body, delay)?,
            None => None,
        };
        if let Label::Right(op) = arms[0].label {
            let end = self.need(At::Compute(e.site))?;
            let event = &self.basis.events[end];
            let expected: Vec<_> = selected
                .body
                .as_ref()
                .map(|_| source(self.basis.events, supplied))
                .into_iter()
                .collect();
            let boolean = Kind::Value(Ground::Bool);
            ensure!(
                start <= end
                    && points[end] == e.site.end
                    && event.row == e.ungrouped.last
                    && matches!(&event.action, Action::Compute {
                        operator: Operator::Logical(actual), kind, result, args, ..
                    } if *actual == op && *kind == boolean && *result == boolean && *args == expected),
                "wrong short-circuit result"
            );
            self.result.turns[n].end = end;
            return Ok(Some(end));
        }
        // Closing a block uses its final byte. The assignment from a
        // saved result and the common drop of a match are later.
        // In 2024 the end of an if-let temporary is still on the leg,
        // even on a skip. That brace can also end an outer else-if.
        let limit = e.ungrouped.end;
        let mut end = points.partition_point(|&p| p < limit);
        while points.get(end) == Some(&limit) {
            let on_leg = match self.basis.events[end].action {
                Action::Drop {
                    cause: Cause::Test { turn, completed },
                    ..
                } => {
                    turn >= n
                        && self.result.turns.get(turn).is_some_and(|t| {
                            let a = t.fork.arms[0];
                            matches!(a.label, Label::Let { .. }) && a.body == Some(completed)
                        })
                }
                Action::EndTemporary { value, .. } => {
                    let site = self
                        .result
                        .lent
                        .get(&value)
                        .context("temporary without its address")?;
                    self.result.turns[n..].iter().any(|t| {
                        let a = t.fork.arms[0];
                        matches!(a.label, Label::Let { .. })
                            && a.body.is_some_and(|s| s.end == limit)
                            && t.fork.test.start <= site.start
                            && site.end <= t.fork.test.end
                    })
                }
                _ => false,
            };
            if !on_leg {
                break;
            }
            end += 1;
        }
        if reference(&e.ty) {
            let (k, event) = self
                .basis
                .events
                .iter()
                .enumerate()
                .skip(self.front)
                .find(|(_, event)| At::of(&event.action).is_some())
                .context("no receiver for selected address")?;
            let body = selected.body.as_ref().context("address on a skip")?;
            let leaf = event.arm_value.context("missing address supplier")?;
            ensure!(
                body.site.start <= leaf.start
                    && leaf.end <= body.site.end
                    && match &event.action {
                        Action::Write { target, input, .. } =>
                            reference(&self.basis.f.bindings[target.slot].ty)
                                && *input == supplied.map_or(Input::Constant, Input::From),
                        Action::Save { result, input, .. } =>
                            *result == e.ty
                                && *input == supplied.map_or(Input::Constant, Input::From),
                        Action::Return { input } =>
                            reference(&self.basis.f.result)
                                && *input == supplied.map_or(Input::Constant, Input::From),
                        _ => false,
                    },
                "wrong receiver of chosen reference"
            );
            if let Some(wait) = delay {
                let row = if marks_supplier(&event.action) {
                    match supplied {
                        Some(id) => self.basis.events[id].row,
                        None => literals::result(self.file, leaf, &self.basis.constants)?.first,
                    }
                } else {
                    wait.last
                };
                // Delivery at the function's final adjustment is
                // inside the last brace. An inner block adjusts
                // after its own closing effects.
                let point = if matches!(event.action, Action::Return { .. })
                    && wait == self.basis.f.body.block
                {
                    wait.end - 1
                } else {
                    wait.end
                };
                ensure!(
                    end <= k && points[k] == point && event.row == row,
                    "wrong deferred installation"
                );
            } else {
                // An adjusted final block can deliver exactly on the
                // last brace, after its closes but before this join.
                if k == end && points[k] == limit {
                    end += 1;
                }
                ensure!(k < end, "missing installation in selected arm");
            }
        }
        ensure!(start <= end, "reversed arm cuts");
        self.boundary(end, delay.is_none().then_some(&e.ty))?;
        if let Some(Outgoing::Reborrow(step)) = outgoing {
            self.adjust(supplied, step, end)?;
        }
        self.result.turns[n].end = end;
        Ok(supplied)
    }

    // Follow the syntax to its own supplying event. A literal has
    // no producer and a calculated value has its own operation.
    pub(super) fn input(&self, source: Option<Id>) -> Input {
        self::source(self.basis.events, source)
    }

    // A constant has no event of its own. Follow the selected
    // tails to distinguish it from an earlier literal in the
    // same arm, even when both share a line.
    pub(super) fn selected_tail(&self, mut e: &Expr) -> Result<Site> {
        loop {
            e = match &e.form {
                Form::Block(b) => b.tail.as_ref().context("missing tail of selected block")?,
                Form::Mention { body, .. } => body,
                Form::Choose { arms, .. } if e.arm_result() => {
                    let turn = self
                        .result
                        .turns
                        .iter()
                        .find(|t| t.fork.extent == e.site)
                        .context("missing visit to result choice")?;
                    arms[turn.arm]
                        .body
                        .as_ref()
                        .context("missing result on selected arm")?
                }
                _ => return Ok(e.site),
            };
        }
    }

    // An immediate argument, update or assignment can require
    // a temporary. A selected address can have private reborrows.
    pub(super) fn operand(&mut self, value: &Expr) -> Result<Option<Id>> {
        let producer = self.expression(value)?;
        if reference(&value.ty) {
            self.reference_input(producer, &value.ty)?;
        }
        let mut subject = value;
        while let Form::Block(b) = &subject.form {
            let Some(tail) = b.tail.as_ref() else { break };
            subject = tail;
        }
        if subject.arm_result() {
            let saved = self.need(At::Save(subject.site))?;
            let site = self.selected_tail(value)?;
            ensure!(
                self.basis.events[saved].arm_value == Some(site),
                "wrong selected tail"
            );
            ensure!(
                matches!(&self.basis.events[saved].action, Action::Save { input, result, .. }
    if *input == self.input(producer) && *result == value.ty),
                "wrong arm supplier"
            );
            return Ok(Some(saved));
        }
        Ok(producer)
    }
}
