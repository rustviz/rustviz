//! Count the two kinds of arrival without unfolding a path or
//! asking whether an expression happens to be constant.
use super::*;

pub(super) struct Outcomes {
    yes: usize,
    no: usize,
    lanes: usize,
}

impl Outcomes {
    fn reverse(mut self) -> Self {
        std::mem::swap(&mut self.yes, &mut self.no);
        self
    }

    fn and(self, right: Self) -> Self {
        Self {
            yes: self.yes.saturating_mul(right.yes),
            no: self.no.saturating_add(self.yes.saturating_mul(right.no)),
            lanes: self.lanes.max(right.lanes.saturating_add(1)),
        }
    }

    pub(super) fn choose(self, first: bool, a: Cost, b: Cost) -> Cost {
        let test = if first { self } else { self.reverse() };
        Cost {
            ways: test
                .yes
                .saturating_mul(a.ways)
                .saturating_add(test.no.saturating_mul(b.ways)),
            lanes: test.lanes.max(a.lanes.saturating_add(b.lanes)),
        }
    }
}

pub(super) fn test(e: &Expr) -> Result<Outcomes, (crate::steps::Reason, Site)> {
    if let Form::Calculate {
        op: Operator::Not,
        args,
    } = &e.form
    {
        return Ok(test(&args[0])?.reverse());
    }
    if let Form::Choose {
        test: left, arms, ..
    } = &e.form
    {
        if let Label::Right(op) = arms[0].label {
            let l = test(left)?;
            let r = test(arms[0].body.as_ref().unwrap())?;
            return Ok(if op.continues() {
                l.and(r)
            } else {
                l.reverse().and(r.reverse()).reverse()
            });
        }
    }
    // A block here has a real result. Even if its tail short
    // circuits, the switch outside can still take either edge.
    let value = expression(e, Position::Operand)?;
    Ok(Outcomes {
        yes: value.ways,
        no: value.ways,
        lanes: value.lanes,
    })
}
