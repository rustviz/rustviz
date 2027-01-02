use super::*;

impl Machine<'_, '_> {
    /// The promotion has no outer reads. Charge its operations to
    /// the use of this address, in the order of its own assignments.
    pub(super) fn printed_constant(
        &mut self,
        source: Local,
        token: Site,
        at: mir::Location,
    ) -> Check<Input> {
        let p = &self.program.formats.promotions[&source];
        if p.token != token || p.address != at || self.path.iter().rev().nth(1) != Some(&p.load) {
            return Err(Error::Order);
        }
        let mut operands = Vec::new();
        for step in &p.steps {
            let (site, row) = if step.operator == Operator::Literal {
                let span =
                    construction::inner_span(self.file, self.body.source_info(p.load).span, false)?;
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
                    Some(i) => operands
                        .get(i)
                        .copied()
                        .map(Input::Computed)
                        .ok_or(Error::Operand),
                    None => Ok(Input::Constant),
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
