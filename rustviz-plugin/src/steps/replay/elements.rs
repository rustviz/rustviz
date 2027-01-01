//! Only the result of the immediately preceding selection can supply
//! a copy through a private address. The assignment can be the direct
//! installation or the production of an operand of a larger expression.
use super::*;

impl Machine<'_, '_> {
    pub(super) fn copy_element(
        &mut self,
        source: Local,
        target: Local,
        span: Span,
    ) -> Check<Value> {
        let value = self.scratch[source.index()].take().ok_or(Error::Operand)?;
        let Input::From(k) = value.input else {
            return Err(Error::Operand);
        };
        let Call {
            path, ref result, ..
        } = self.events[k].action
        else {
            return Err(Error::Operand);
        };
        let expr = site(self.file, span)?;
        let copied =
            lowered::scalar(self.tcx, self.body.local_decls[target].ty).ok_or(Error::Operand)?;
        if k + 1 != self.events.len()
            || !self.file.snippet(path).starts_with('[')
            || expr.start >= path.start
            || expr.end < path.end
            || !matches!((result, &copied), (Kind::Shared(x),Kind::Value(y)) if x == y)
        {
            return Err(Error::Operand);
        }
        let Some(whole) = self.outline.elements.remove(&path.start) else {
            let slot = self.outline.named(target).ok_or(Error::Destination)?;
            if !self
                .outline
                .stores
                .front()
                .is_some_and(|s| s.target.place.token == self.outline.vars[slot].token)
            {
                return Err(Error::Destination);
            }
            return Ok(value);
        };
        if expr.start < whole.start || expr.end > whole.end {
            return Err(Error::Operand);
        }
        let id = self.record(
            whole.end,
            path.last,
            Compute {
                site: whole,
                operator: Operator::CopyElement,
                kind: result.clone(),
                args: vec![Input::From(k)],
                result: copied,
            },
        );
        Ok(Value {
            constant: None,
            input: Input::Computed(id),
            row: Some(path.last),
        })
    }
}
