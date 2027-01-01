//! The only Boolean known on a word is the result supplied by
//! skipping. Follow it only through a direct chain of tests.
use super::*;
use crate::steps::words::Ground;

impl Frame<'_> {
    fn bypass(&self, e: &Expr, input: &Input) -> Option<bool> {
        let Input::Computed(k) = input else {
            return None;
        };
        let Compute {
            operator,
            args: values,
            ..
        } = &self.events[*k].action
        else {
            return None;
        };
        match (&e.form, operator) {
            (
                Form::Calculate {
                    op: Operator::Not,
                    args,
                },
                Operator::Not,
            ) => self.bypass(&args[0], &values[0]).map(|v| !v),
            (Form::Choose { arms, .. }, Operator::Logical(op)) => match values.first() {
                Some(right) => self.bypass(arms[0].body.as_ref()?, right),
                None => Some(!op.continues()),
            },
            _ => None,
        }
    }

    pub(super) fn determined(
        &self,
        label: Label,
        test: &Expr,
        reversed: bool,
        input: &Input,
    ) -> Option<usize> {
        let first = match label {
            Label::Then => !reversed,
            Label::Right(op) => op.continues(),
            _ => return None,
        };
        self.bypass(test, input)
            .map(|value| usize::from(first != value))
    }

    // The test consumes the left operand. The result consumes only
    // the right operand, if reached. Neither operand is consumed twice.
    pub(super) fn boolean(
        &mut self,
        e: &Expr,
        op: Logical,
        right: Option<Pending>,
        dest: Delivery,
    ) -> Check<Option<Pending>> {
        let row = e.ungrouped.last;
        let args = right.into_iter().map(|p| p.input).collect();
        let value = self.emit(
            row,
            Compute {
                site: e.site,
                operator: Operator::Logical(op),
                kind: Kind::Value(Ground::Bool),
                args,
                result: e.ty.clone(),
            },
        );
        self.deliver(
            Pending {
                arm_value: None,
                input: Input::Computed(value),
                row: Some(row),
            },
            dest,
            &e.ty,
            Some(e),
        )
    }
}
