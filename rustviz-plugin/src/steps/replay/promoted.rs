use super::*;
use crate::steps::arithmetic::promoted::{Ingredient, Product};

impl<'tcx> Machine<'_, 'tcx> {
    // A promoted constant passed by an explicit shared address is
    // immediate. Its calculations belong to the promoted body.
    pub(super) fn constant_address(&mut self, c: &mir::ConstOperand<'tcx>) -> Check<Option<Value>> {
        let Some(p) = self
            .path
            .last()
            .and_then(|loc| self.program.temporaries.addresses.constants.get(loc))
        else {
            return Ok(None);
        };
        let raw = if p.pointer.is_some() {
            let rustc_middle::ty::Ref(_, target, mir::Mutability::Not) = *c.const_.ty().kind()
            else {
                return Err(Error::Operand);
            };
            target
        } else {
            c.const_.ty()
        };
        let ty = lowered::classify(self.tcx, self.file, raw, c.span).map_err(|_| Error::Operand)?;
        let Kind::Shared(inner) = &ty else {
            return Err(Error::Operand);
        };
        if site(self.file, c.span)? != p.token
            || p.steps.last().ok_or(Error::Operand)?.result != Kind::Value(inner.clone())
        {
            return Err(Error::Operand);
        }
        for step in &p.steps {
            if !p.product() && step.operator != Operator::Literal {
                let expr = self
                    .outline
                    .calculations
                    .pop_front()
                    .ok_or(Error::Operand)?;
                if expr.target.is_some() || expr.site != step.site {
                    return Err(Error::Order);
                }
            }
        }
        Ok(Some(Value {
            input: Input::Constant,
            row: None,
            constant: Some(Immediate::Ground(Constant {
                site: p.token,
                value: Literal::Address(ty),
            })),
        }))
    }

    /// The promotion has no outer reads. Charge its operations to
    /// the use of this address, in the order of its own assignments.
    pub(super) fn printed_constant(
        &mut self,
        source: Local,
        token: Site,
        at: mir::Location,
    ) -> Check<Input> {
        let p = &self.program.formats.promotions[&source];
        if p.token != token || p.address != at || !self.path.contains(&p.load) {
            return Err(Error::Order);
        }
        if p.folded() {
            let root = p.steps.last().ok_or(Error::Operand)?;
            let result = root.result.clone();
            let span = construction::inner_span(
                self.file,
                p.source,
                root.site == token && root.product == Some(Product::Tuple),
            )?;
            let row = self.file.original_site(span).ok_or(Error::Source)?.last;
            return Ok(Input::Computed(self.record(
                token.end,
                row,
                Compute {
                    site: token,
                    operator: Operator::Literal,
                    args: vec![Input::Constant],
                    kind: result.clone(),
                    result,
                },
            )));
        }
        let mut operands = Vec::new();
        for step in &p.steps {
            let (site, row) = if step.operator == Operator::Literal {
                let span = construction::inner_span(self.file, p.source, false)?;
                (
                    token,
                    self.file.original_site(span).ok_or(Error::Source)?.last,
                )
            } else {
                let expr = self
                    .outline
                    .calculations
                    .pop_front()
                    .ok_or(Error::Operand)?;
                if expr.target.is_some() || step.site != expr.site {
                    return Err(Error::Order);
                }
                (expr.site, expr.finish)
            };
            let args = step
                .args
                .iter()
                .map(|arg| match *arg {
                    Ingredient::Step(i) => operands
                        .get(i)
                        .copied()
                        .map(Input::Computed)
                        .ok_or(Error::Operand),
                    Ingredient::Token(_) => Ok(Input::Constant),
                })
                .collect::<Check<_>>()?;
            operands.push(self.record(
                site.end,
                row,
                Compute {
                    site,
                    operator: step.operator,
                    args,
                    kind: step.kind.clone(),
                    result: step.result.clone(),
                },
            ));
        }
        operands
            .last()
            .copied()
            .map(Input::Computed)
            .ok_or(Error::Operand)
    }
}
