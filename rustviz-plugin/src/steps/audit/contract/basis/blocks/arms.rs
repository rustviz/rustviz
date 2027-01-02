//! A word is a proposed sequence of choices. Each selected
//! expression determines whether there must be another number and
//! the exact choice it must answer. The operation positions locate
//! the cuts even when there is no operation in an arm.
use super::*;
use history::{Arm, Fork, Label, Turn};

impl Scan<'_> {
    pub(super) fn select(
        &mut self,
        e: &Expr,
        test: &Expr,
        subject_site: Site,
        arms: &[written::Alternative],
        outgoing: Option<Outgoing>,
        inherited: Option<Site>,
    ) -> Result<Option<Id>> {
        let n = self.result.turns.len();
        let edge = self.basis.via.get(n).context("missing choice in word")?;
        ensure!(edge.test == subject_site, "wrong choice in word");
        let (arm, trial) = if arms.iter().all(|a| a.candidates.is_empty()) {
            ensure!(edge.arity == arms.len(), "wrong number of alternatives");
            (edge.arm, None)
        } else {
            let mut routes = Vec::new();
            for (i, a) in arms.iter().enumerate() {
                ensure!(!a.candidates.is_empty(), "partial test table");
                for (j, candidate) in a.candidates.iter().enumerate() {
                    ensure!(!candidate.checks.is_empty(), "empty trial");
                    let member = (a.candidates.len() > 1).then_some(j);
                    let mut arrivals = vec![vec![]];
                    for check in &candidate.checks {
                        let mut next = Vec::new();
                        for mut path in arrivals {
                            if check.optional {
                                next.push(path.clone());
                            }
                            path.push(check.test.clone());
                            next.push(path);
                            ensure!(next.len() <= 64, "too many comparison routes");
                        }
                        arrivals = next;
                    }
                    routes.extend(arrivals.into_iter().map(|p| (i, member, p)));
                    ensure!(routes.len() <= 64, "too many arrivals");
                }
            }
            ensure!(routes.len() == edge.arity, "missing decision routes");
            let (arm, member, tests) = routes
                .into_iter()
                .nth(edge.arm)
                .context("missing comparison")?;
            (
                arm,
                Some(history::Trial {
                    choice: *edge,
                    member,
                    tests,
                }),
            )
        };
        let selected = arms.get(arm).context("unknown chosen arm")?;
        let subject = self.expression(test)?;
        ensure!(self.result.turns.len() == n, "dispatch inside a test");
        let points = self.basis.positions;
        let start = points.partition_point(|&p| p <= subject_site.end);
        ensure!(subject.is_none_or(|k| k < start), "late test result");
        let input = self.input(subject);
        self.boundary(start, None)?;
        let fork = Fork {
            extent: e.site,
            join: e.ungrouped.last,
            test: subject_site,
            arms: arms
                .iter()
                .map(|a| Arm {
                    label: a.label,
                    options: match &a.candidates[..] {
                        [] | [_] => vec![],
                        leaves => leaves.iter().map(|c| c.selector).collect(),
                    },
                    body: a.body.as_ref().map(|body| body.site),
                })
                .collect(),
        };
        self.result.turns.push(Turn {
            fork,
            trial,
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
        // Closing a block uses its final byte. The assignment from a
        // saved result and the common drop of a match are later.
        // In 2024 the end of an if-let temporary is still on the leg,
        // even on a skip. That brace can also end an outer else-if.
        let limit = e.ungrouped.end;
        let mut end = points.partition_point(|&p| p < limit);
        // At this very brace charge all the frames *inside*
        // the choice. A match temporary may have a common
        // close on that brace, outside the choice itself.
        use std::cmp::Reverse;
        let equal = (limit, Reverse(usize::MAX))..(limit, Reverse(e.site.start));
        for (_, close) in self.exits.range(equal) {
            if close.arm {
                end = end.max(close.cut)
            }
        }
        if points.get(end) == Some(&limit) {
            if let Action::Drop {
                cause: Cause::Test { turn, completed },
                ..
            } = self.basis.events[end].action
            {
                if turn >= n
                    && self.result.turns.get(turn).is_some_and(|t| {
                        let a = &t.fork.arms[0];
                        matches!(a.label, Label::Let { .. }) && a.body == Some(completed)
                    })
                {
                    end += 1;
                }
            }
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
                        None => literals::result(self.file, leaf)?.first,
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
        match source {
            Some(i) if matches!(self.basis.events[i].action, Action::Compute { .. }) => {
                Input::Computed(i)
            }
            Some(i) => Input::From(i),
            None => Input::Constant,
        }
    }

    // A constant has no event of its own. Follow the selected
    // tails to distinguish it from an earlier literal in the
    // same arm, even when both share a line.
    fn selected_tail(&self, mut e: &Expr) -> Result<Site> {
        loop {
            e = match &e.form {
                Form::Block(b) => b.tail.as_ref().context("missing tail of selected block")?,
                Form::Arm { body, .. } => body,
                Form::Choose { arms, .. } => {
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
        if matches!(value.form, Form::Choose { .. }) {
            let saved = self.need(At::Save(value.site))?;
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
