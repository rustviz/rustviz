//! The extra rule applies only to functions with a written choice.
//! Count completions structurally, before any history is expanded.
use super::*;
use crate::steps::{history::Label, paths::MAX_WAYS};

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn conditional(
        &mut self,
        extent: Site,
        test: &hir::Expr<'tcx>,
        yes: &hir::Expr<'tcx>,
        no: Option<&hir::Expr<'tcx>>,
    ) -> Check<Form> {
        self.branching = true;
        let test = Box::new(self.expr(test, Use::Finish)?);
        self.charge(test.site);
        *self.transfers.entry(extent.last).or_default() += 1;
        let yes = self.expr(yes, Use::Finish)?;
        let no = no.map(|e| self.expr(e, Use::Finish)).transpose()?;
        Ok(Form::Choose {
            test,
            arms: vec![
                Alternative {
                    label: Label::Then,
                    body: Some(yes),
                },
                Alternative {
                    label: if no.is_some() {
                        Label::Else
                    } else {
                        Label::Skip
                    },
                    body: no,
                },
            ],
        })
    }
}

// At most eight side-by-side lanes in any column, even if all
// choices touch it. Independent successive forks reuse that space.
const MAX_LANES: usize = 8;

#[derive(Clone, Copy, Default)]
struct Cost {
    ways: usize,
    lanes: usize,
}
impl Cost {
    const ONE: Self = Self { ways: 1, lanes: 1 };
    fn arm(&mut self, b: Self) {
        self.ways = self.ways.saturating_add(b.ways);
        self.lanes = self.lanes.saturating_add(b.lanes);
    }
    fn then(&mut self, b: Self) {
        self.ways = self.ways.saturating_mul(b.ways);
        self.lanes = self.lanes.max(b.lanes);
    }
}

// Unit statements and unit tails. Ground transfers and calculations
// keep their straight rule. A choice never interrupts a saved operand.
fn expression(e: &Expr, control: bool) -> Option<Cost> {
    if e.ty.is_reference() {
        return None;
    }
    match &e.form {
        Form::Choose { test, arms } if control && e.ty == Kind::UNIT => {
            expression(test, false)?;
            let mut cost = Cost::default();
            for arm in arms {
                let n = match &arm.body {
                    Some(b) => expression(b, true)?,
                    None => Cost::ONE,
                };
                cost.arm(n);
            }
            Some(cost)
        }
        Form::Choose { .. } | Form::Borrow(_) | Form::Format { .. } | Form::Build { .. } => None,
        Form::Block(block) => scope(block, control),
        Form::Calculate { args, .. } | Form::Call { args, .. } => {
            for arg in args {
                expression(arg, false)?;
            }
            Some(Cost::ONE)
        }
        Form::Update { value, .. } | Form::Assign { value, .. } => expression(value, false),
        Form::Read(_) | Form::Literal(_) => Some(Cost::ONE),
    }
}

fn scope(b: &Scope, control: bool) -> Option<Cost> {
    let mut cost = Cost::ONE;
    for s in &b.statements {
        let n = match &s.action {
            Action::Let { value: Some(e), .. } => expression(e, false)?,
            Action::Let { value: None, .. } => Cost::ONE,
            Action::Evaluate(e) => expression(e, control)?,
        };
        cost.then(n);
    }
    if let Some(e) = &b.tail {
        cost.then(expression(e, control && !b.ends_in_return())?);
    }
    Some(cost)
}

pub(super) fn check(
    body: &Scope,
    bindings: &[Binding],
    discards: &[Site],
    at: Span,
) -> Check<usize> {
    if !discards.is_empty() || bindings.iter().any(|b| b.ty.is_reference()) {
        return Err((Branch, at));
    }
    // A spelling can be reused in disjoint scopes. Keep a single
    // lookup winner everywhere in an individual active stack.
    let mut through = BTreeMap::new();
    for b in bindings {
        if through
            .insert(&b.name, b.scope.end)
            .is_some_and(|end| end > b.token.start)
        {
            return Err((Name, at));
        }
    }
    let Cost { ways, lanes } = scope(body, true).ok_or((Branch, at))?;
    for (dimension, measured, limit) in [("ways", ways, MAX_WAYS), ("lanes", lanes, MAX_LANES)] {
        if measured > limit {
            return Err((
                Budget {
                    ways,
                    dimension,
                    measured,
                    limit,
                },
                at,
            ));
        }
    }
    Ok(ways)
}
