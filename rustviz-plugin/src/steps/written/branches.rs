//! The extra rule applies only to functions with a written choice.
//! Count completions structurally, before any history is expanded.
use super::*;
use crate::steps::{
    history::{Constructor, Label, Selector},
    paths::MAX_WAYS,
};

// Only decision patterns are subject to this restriction. A nested
// binding counts even when the top pattern names a variant.
fn no_binding(pat: &hir::Pat<'_>) -> Check<()> {
    if pat.span.from_expansion() {
        return Err((Expansion, pat.span));
    }
    if pat.walk_short(|p| !matches!(p.kind, P::Binding(..))) {
        Ok(())
    } else {
        Err((PatternBinding, pat.span))
    }
}

impl<'tcx> Reader<'_, 'tcx> {
    // A variant test inspects the tag of a named place or
    // the temporary holding the return value of a call.
    fn subject(
        &mut self,
        input: &hir::Expr<'tcx>,
        bad: (crate::steps::Reason, Span),
    ) -> Check<(Box<Expr>, Option<usize>)> {
        let test = Box::new(self.expr(input)?);
        let count = match *self.types.expr_ty(input).kind() {
            ty::Bool => Some(2),
            ty::Int(..) | ty::Uint(..) | ty::Char => None,
            ty::Adt(d, _)
                if d.is_enum()
                    && (d.did().is_local()
                        || Some(d.did()) == self.cx.lang_items().option_type())
                    && (matches!(test.form, Form::Read(_))
                        || (input.span.at_least_rust_2024()
                            && matches!(test.form, Form::Call { .. }))) =>
            {
                Some(d.variants().len())
            }
            _ => return Err(bad),
        };
        Ok((test, count))
    }

    fn pattern(
        &self,
        input: &hir::Expr<'tcx>,
        pat: &hir::Pat<'tcx>,
        bad: (crate::steps::Reason, Span),
    ) -> Check<(Site, Selector)> {
        source(self.cx, pat.hir_id, pat.span)?;
        let ty = self.types.expr_ty(input);
        if self.types.node_type(pat.hir_id) != ty {
            return Err(bad);
        }
        let pattern = self.file.written(pat.span)?;
        let selector = match pat.kind {
            P::Wild => Selector::Rest,
            // A wildcard in a field is still a field pattern.
            // A binding was reported separately by no_binding.
            P::TupleStruct(_, ps, _) if !ps.is_empty() => return Err((PatternFields, pat.span)),
            P::Struct(_, fs, _) if !fs.is_empty() => return Err((PatternFields, pat.span)),
            P::Expr(p) => {
                source(self.cx, p.hir_id, p.span)?;
                match (p.kind, *ty.kind()) {
                    (
                        hir::PatExprKind::Lit { lit, negated },
                        ty::Int(..) | ty::Uint(..) | ty::Char | ty::Bool,
                    ) => Selector::Bits(self.bits(lit.node, ty, negated, p.span)?),
                    (hir::PatExprKind::Path(q), ty::Adt(d, _)) => {
                        let Res::Def(
                            DefKind::Ctor(hir::def::CtorOf::Variant, hir::def::CtorKind::Const),
                            id,
                        ) = self.types.qpath_res(&q, p.hir_id)
                        else {
                            return Err(bad);
                        };
                        let index = d.variant_index_with_ctor_id(id);
                        if !d.variant(index).fields.is_empty() {
                            return Err(bad);
                        }
                        Selector::Variant(index.index())
                    }
                    _ => return Err(bad),
                }
            }
            _ => return Err(bad),
        };
        Ok((pattern, selector))
    }

    /// A lone wildcard does not dispatch. Only a local place
    /// is admitted there. Even {x} could need a read of x.
    pub(super) fn matching(
        &mut self,
        at: Span,
        ungrouped: Site,
        input: &hir::Expr<'tcx>,
        alternatives: &'tcx [hir::Arm<'tcx>],
    ) -> Check<Form> {
        for a in alternatives {
            no_binding(a.pat)?;
        }
        if let [a] = alternatives {
            source(self.cx, a.hir_id, a.span)?;
            if a.guard.is_some()
                || !matches!(a.pat.kind, P::Wild)
                || !self.types.expr_adjustments(input).is_empty()
            {
                return Err((Match, at));
            }
            source(self.cx, a.pat.hir_id, a.pat.span)?;
            let pattern = self.file.token(a.pat.span, false)?;
            if !matches!(input.kind, E::Path(..)) {
                return Err((Match, at));
            }
            let source = self.place(input)?;
            self.charge(source.token);
            self.branching = true;
            return Ok(Form::Mention {
                source,
                pattern,
                body: Box::new(self.expr(a.body)?),
            });
        }
        if alternatives.is_empty() {
            return Err((Match, at));
        }
        let (test, count) = self.subject(input, (Match, at))?;
        let mut arms = Vec::new();
        let mut seen = BTreeSet::new();
        let mut rest = false;
        for a in alternatives {
            source(self.cx, a.hir_id, a.span)?;
            let (pattern, selector) = self.pattern(input, a.pat, (Match, at))?;
            if rest || a.guard.is_some() || (selector != Selector::Rest && !seen.insert(selector)) {
                return Err((Match, at));
            }
            rest = selector == Selector::Rest;
            arms.push(Alternative {
                label: Label::Case { pattern, selector },
                body: Some(self.expr(a.body)?),
            });
        }
        // For bool and enums the finite domain also proves that the
        // last arm is nonempty. Integers and char require a default.
        if match count {
            None => !rest,
            Some(n) => {
                if rest {
                    seen.len() >= n
                } else {
                    seen.len() != n
                }
            }
        } {
            return Err((Match, at));
        }
        self.choice(ungrouped, test.site, false, test, arms)
    }

    pub(super) fn choice(
        &mut self,
        ungrouped: Site,
        dispatch: Site,
        reversed: bool,
        test: Box<Expr>,
        arms: Vec<Alternative>,
    ) -> Check<Form> {
        self.branching = true;
        self.charge(dispatch);
        *self.transfers.entry(ungrouped.last).or_default() += 1;
        Ok(Form::Choose {
            test,
            dispatch,
            reversed,
            arms,
            outgoing: None,
        })
    }

    pub(super) fn conditional(
        &mut self,
        at: Span,
        ungrouped: Site,
        test: &hir::Expr<'tcx>,
        yes: &hir::Expr<'tcx>,
        no: Option<&hir::Expr<'tcx>>,
    ) -> Check<Form> {
        // A let chain belongs to the condition, even if the
        // conjunction itself is the outermost expression.
        fn has_let(e: &hir::Expr<'_>) -> Check<bool> {
            match e.kind {
                E::Let(l) => {
                    no_binding(l.pat)?;
                    Ok(true)
                }
                E::Binary(op, left, right) if op.node == hir::BinOpKind::And => {
                    // Check both patterns even if the first is a let.
                    Ok(has_let(left)? | has_let(right)?)
                }
                _ => Ok(false),
            }
        }
        let contains_let = has_let(test)?;
        let dispatch = self.file.written(test.span)?;
        let mut reversed = false;
        let (test, first) = if let E::Let(l) = test.kind {
            self.plain(test)?;
            self.positions.require(test, Entry::Condition)?;
            let (pattern, selector) = self.pattern(l.init, l.pat, (If, at))?;
            if l.ty.is_some() || selector == Selector::Rest {
                return Err((If, at));
            }
            let (input, count) = self.subject(l.init, (If, at))?;
            if count == Some(1) {
                return Err((If, at));
            }
            (input, Label::Let { pattern, selector })
        } else {
            if contains_let {
                return Err((If, at));
            }
            // The leading Boolean negations of a condition reverse
            // the decision. Only the operand is evaluated into a
            // place. A ! in another position is a different case.
            let mut operand = test;
            while let E::Unary(hir::UnOp::Not, arg) = operand.kind {
                self.positions.require(operand, Entry::Condition)?;
                self.bang(operand, arg)?;
                reversed = !reversed;
                operand = arg;
            }
            (Box::new(self.expr(operand)?), Label::Then)
        };
        let yes = self.expr(yes)?;
        let no = no.map(|e| self.expr(e)).transpose()?;
        self.choice(
            ungrouped,
            if first == Label::Then {
                dispatch
            } else {
                test.site
            },
            reversed,
            test,
            vec![
                Alternative {
                    label: first,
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
        )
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

// A result position passes the same destination to every tail.
// For an assignment or argument this is a temporary. An ordinary
// arm result still needs its own destination. A short circuit in
// an operand only produces a Boolean.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Operand,
    Argument,
    Unit,
    Result,
}

impl Position {
    // A whole input can take a value after its arms have joined.
    fn input(self, arg: &Expr, otherwise: Self) -> Self {
        if arg.arm_result() && matches!(self, Self::Result | Self::Unit) && arg.ty != Kind::UNIT {
            Self::Result
        } else {
            otherwise
        }
    }

    fn inputs(self, path: Site, args: &[Expr]) -> Result<Cost, (crate::steps::Reason, Site)> {
        let mut cost = Cost::ONE;
        for arg in args {
            let at = match &arg.form {
                Form::Choose { arms, .. }
                    if arg.arm_result()
                        && arg.site.start < path.end
                        && (arg.site.start >= path.start || arg.ty.is_reference()) =>
                {
                    return Err((
                        match arms[0].label {
                            Label::Case { .. } => MatchWithReference,
                            _ => IfWithReference,
                        },
                        arg.site,
                    ))
                }
                _ => self.input(arg, Position::Argument),
            };
            cost.then(expression(arg, at)?);
        }
        Ok(cost)
    }

    fn operand(self) -> Self {
        match self {
            Self::Argument => Self::Argument,
            _ => Self::Operand,
        }
    }
}

mod outcomes;
fn expression(e: &Expr, position: Position) -> Result<Cost, (crate::steps::Reason, Site)> {
    match &e.form {
        Form::Mention { body, .. } => {
            if position != Position::Unit || e.ty != Kind::UNIT || body.ty != e.ty {
                return Err((Match, e.site));
            }
            expression(body, position)
        }
        Form::Choose {
            test,
            arms,
            reversed,
            ..
        } => {
            if let Label::Right(op) = arms[0].label {
                let yes = expression(arms[0].body.as_ref().unwrap(), position.operand())?;
                return Ok(outcomes::test(test)?.choose(op.continues(), yes, Cost::ONE));
            }
            let reason = match (&arms[0].label, position) {
                (Label::Case { .. }, Position::Argument) => return Err((MatchArgument, e.site)),
                (_, Position::Argument) => return Err((IfArgument, e.site)),
                (Label::Case { .. }, _) => Match,
                _ => If,
            };
            if position == Position::Operand || (e.ty == Kind::UNIT) != (position == Position::Unit)
            {
                return Err((reason, e.site));
            }
            // No test temporary can outlive a surrounding delivery.
            // On this step the choice itself must be in unit position.
            if test.ty.marked_result()
                && matches!(test.form, Form::Call { .. })
                && position != Position::Unit
            {
                return Err((reason, e.site));
            }
            let mut cost = Cost::default();
            let mut first = None;
            for arm in arms {
                let n = match &arm.body {
                    Some(b) if b.ty == e.ty => expression(b, position)?,
                    None if position == Position::Unit => Cost::ONE,
                    _ => return Err((reason, e.site)),
                };
                if arms[0].label == Label::Then && first.is_none() {
                    first = Some(n);
                } else {
                    cost.arm(n);
                }
            }
            if let Some(yes) = first {
                Ok(outcomes::test(test)?.choose(!reversed, yes, cost))
            } else {
                let mut result = expression(test, Position::Operand)?;
                result.then(cost);
                Ok(result)
            }
        }
        // The adjustments, modes and supplier of a pointer are
        // checked on the straight piece that creates it. A block
        // passes its position to its tail.
        Form::Lend { value, .. } => expression(value, position.operand()),
        Form::Block(block) => scope(block, position),
        Form::Load(_, Some(index)) => {
            position.inputs(index.brackets, std::slice::from_ref(&*index.key))
        }
        Form::Read(_)
        | Form::Literal(_)
        | Form::Borrow { .. }
        | Form::Load(_, None)
        | Form::Share(_) => Ok(Cost::ONE),
        // The direct expansion has no editable break or control
        // transfer inside it. A String it returns is an ordinary
        // closed operand, including at the end of an arm.
        Form::Format { args, .. } => {
            let mut cost = Cost::ONE;
            for arg in args {
                if let FormatInput::Produced(value) = arg {
                    // The expansion gives each expression its own
                    // destination before lending it to the formatter.
                    cost.then(expression(value, Position::Result)?);
                }
            }
            Ok(cost)
        }
        Form::Build { fields, shape } => {
            let mut cost = Cost::ONE;
            for input in fields {
                let at = match shape.constructor {
                    // The array store or repeat call supplies a destination
                    // for the whole input, including a call taking a choice.
                    Constructor::List | Constructor::Repeat { .. }
                        if input.value.ty != Kind::UNIT =>
                    {
                        Position::Result
                    }
                    _ => position.operand(),
                };
                cost.then(expression(&input.value, at)?);
            }
            Ok(cost)
        }
        Form::Call { path, args, .. } => position.inputs(*path, args),
        Form::Calculate { args, .. } => {
            let mut cost = Cost::ONE;
            for arg in args {
                cost.then(expression(arg, position.operand())?);
            }
            Ok(cost)
        }
        Form::Slice(inner) | Form::Element(inner) => expression(inner, position.operand()),
        Form::FieldAddress { .. } | Form::BorrowTemporary(_) => Err((Branch, e.site)),
        // The whole right side runs before selecting the place.
        // A built-in update also reads the current contents after
        // this choice. Neither operation carries an address over it.
        Form::Update { value, .. }
            if position == Position::Unit && matches!(value.form, Form::Choose { .. }) =>
        {
            expression(value, Position::Result)
        }
        Form::Assign { value, .. }
            if position == Position::Unit
                && matches!(value.form, Form::Choose { .. } | Form::Call { .. })
                && value.ty != Kind::UNIT =>
        {
            expression(value, Position::Result)
        }
        Form::Update { value, .. } | Form::Assign { value, .. } => {
            expression(value, position.operand())
        }
    }
}

fn scope(b: &Scope, position: Position) -> Result<Cost, (crate::steps::Reason, Site)> {
    let mut cost = Cost::ONE;
    let within = |p| {
        if matches!(position, Position::Operand | Position::Argument) {
            position
        } else {
            p
        }
    };
    for s in &b.statements {
        let n = match &s.action {
            Action::Let { value: Some(e), .. } => expression(e, within(Position::Result))?,
            Action::Let { value: None, .. } => Cost::ONE,
            Action::Evaluate(e) => expression(e, within(Position::Unit))?,
        };
        cost.then(n);
    }
    if let Some(e) = &b.tail {
        cost.then(expression(e, position)?);
    }
    Ok(cost)
}

pub(super) fn check(body: &Scope, outer: &hir::Block<'_>) -> Check<usize> {
    let at = outer.span;
    let position =
        if body.return_end().is_some() || body.tail.as_ref().is_some_and(|e| e.ty != Kind::UNIT) {
            Position::Result
        } else {
            Position::Unit
        };
    let Cost { ways, lanes } = scope(body, position).map_err(|(why, site)| {
        // Keep the exact expression for the independent HIR
        // witness of a construct-specific notice.
        let pos = |p| at.lo() + BytePos((p - body.block.start) as u32);
        (why, at.with_lo(pos(site.start)).with_hi(pos(site.end)))
    })?;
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
