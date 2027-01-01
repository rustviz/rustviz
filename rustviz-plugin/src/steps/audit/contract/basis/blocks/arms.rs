//! A word is a proposed sequence of arm numbers. Each selected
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
    ) -> Result<Option<Id>> {
        let n = self.result.turns.len();
        let edge = self.basis.via.get(n).context("missing choice in word")?;
        ensure!(
            edge.test == subject_site && edge.arity == arms.len(),
            "wrong choice in word"
        );
        let arm = edge.arm;
        let selected = arms.get(arm).context("unknown chosen arm")?;
        let subject = self.expression(test)?;
        ensure!(self.result.turns.len() == n, "dispatch inside a test");
        let points = self.basis.positions;
        let start = points.partition_point(|&p| p <= subject_site.end);
        let input = match subject {
            Some(k) if k >= start => bail!("late test result"),
            Some(k) if matches!(self.basis.events[k].action, Action::Compute { .. }) => {
                Input::Computed(k)
            }
            Some(k) => Input::From(k),
            None => Input::Constant,
        };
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
            arm,
            input,
            start,
            end: start,
        });
        let supplied = match &selected.body {
            Some(body) => self.expression(body)?,
            None => None,
        };
        // Closing a block uses its final byte. The assignment from a
        // saved result and the common drop of a match are later.
        // In 2024 the end of an if-let temporary is still on the leg,
        // even on a skip. That brace can also end an outer else-if.
        let limit = e.ungrouped.end;
        let mut end = points.partition_point(|&p| p < limit);
        if points.get(end) == Some(&limit) {
            if let Action::Drop {
                cause: Cause::Test { turn, completed },
                ..
            } = self.basis.events[end].action
            {
                if turn >= n
                    && self.result.turns.get(turn).is_some_and(|t| {
                        let a = t.fork.arms[0];
                        matches!(a.label, Label::Let { .. }) && a.body == Some(completed)
                    })
                {
                    end += 1;
                }
            }
        }
        ensure!(start <= end, "reversed arm cuts");
        self.boundary(end, Some(&e.ty))?;
        self.result.turns[n].end = end;
        Ok(supplied)
    }

    // Only an immediate argument or assignment can require the
    // anonymous destination. The special address pair installs the
    // named reference itself within the choice.
    pub(super) fn operand(&mut self, value: &Expr) -> Result<Option<Id>> {
        let producer = self.expression(value)?;
        if matches!(value.form, Form::Choose { .. }) && !reference(&value.ty) {
            return Ok(Some(self.need(At::Save(value.site))?));
        }
        Ok(producer)
    }
}
