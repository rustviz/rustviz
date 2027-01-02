//! The extra rule applies only to functions with a written choice.
//! Count completions structurally, before any history is expanded.
use super::*;
use crate::steps::{
    history::{Label, Selector},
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
                body: Some(Box::new(self.expr(a.body)?)),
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
        self.choice(ungrouped, test, None, arms)
    }

    fn choice(
        &mut self,
        ungrouped: Site,
        test: Box<Expr>,
        negated: Option<Site>,
        arms: Vec<Alternative>,
    ) -> Check<Form> {
        self.branching = true;
        self.charge(negated.unwrap_or(test.site));
        *self.transfers.entry(ungrouped.last).or_default() += 1;
        Ok(Form::Choose {
            test,
            negated,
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
        let mut negated = None;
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
                let whole = self.plain(operand)?;
                self.positions.require(operand, Entry::Condition)?;
                let inner = self.file.ungrouped(operand)?;
                let at = operand.span.lo() + BytePos((inner.start - whole.start) as u32);
                if self.types.type_dependent_def_id(operand.hir_id).is_some()
                    || !self.types.expr_ty(arg).is_bool()
                    || !self.file.snippet(inner).starts_with('!')
                    || !self.bangs.remove(&at)
                {
                    return Err((Expression, operand.span));
                }
                negated.get_or_insert(whole);
                operand = arg;
            }
            (Box::new(self.expr(operand)?), Label::Then)
        };
        let yes = self.expr(yes)?;
        let no = no.map(|e| self.expr(e)).transpose()?;
        self.choice(
            ungrouped,
            test,
            negated,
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
    /// Only fallthrough multiplies the next statement.
    ways: usize,
    leaving: usize,
    continuing: usize,
    lanes: usize,
}
impl Cost {
    const ONE: Self = Self {
        ways: 1,
        leaving: 0,
        continuing: 0,
        lanes: 1,
    };
    fn arm(&mut self, b: Self) {
        self.ways = self.ways.saturating_add(b.ways);
        self.leaving = self.leaving.saturating_add(b.leaving);
        self.continuing = self.continuing.saturating_add(b.continuing);
        self.lanes = self.lanes.saturating_add(b.lanes);
    }
    fn then(&mut self, b: Self) {
        self.leaving = self
            .leaving
            .saturating_add(self.ways.saturating_mul(b.leaving));
        self.continuing = self
            .continuing
            .saturating_add(self.ways.saturating_mul(b.continuing));
        self.ways = self.ways.saturating_mul(b.ways);
        self.lanes = self.lanes.max(b.lanes);
    }
}

// A result position passes the same destination to every tail.
// An earlier call argument can wait while a later one is chosen.
// Computations and tests remain straight.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Operand,
    Argument,
    Unit,
    Result,
}

impl Position {
    fn operand(self) -> Self {
        match self {
            Self::Argument => Self::Argument,
            _ => Self::Operand,
        }
    }
}

fn expression(e: &Expr, position: Position) -> Result<Cost, (crate::steps::Reason, Site)> {
    match &e.form {
        Form::Break | Form::Continue if position == Position::Unit => Ok(Cost {
            ways: 0,
            leaving: usize::from(matches!(e.form, Form::Break)),
            continuing: usize::from(matches!(e.form, Form::Continue)),
            lanes: 1,
        }),
        Form::Break | Form::Continue => Err((Branch, e.site)),
        Form::Mention { body, .. } => {
            if position != Position::Unit
                || e.ty != Kind::UNIT
                || body.as_ref().is_some_and(|b| b.ty != e.ty)
            {
                return Err((Match, e.site));
            }
            body.as_ref()
                .map_or(Ok(Cost::ONE), |b| expression(b, position))
        }
        Form::Choose { test, arms, .. } => {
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
            expression(test, Position::Operand)?;
            let mut cost = Cost::default();
            for arm in arms {
                let n = match &arm.body {
                    Some(b) if b.ty == e.ty => expression(b, position)?,
                    None if position == Position::Unit => Cost::ONE,
                    _ => return Err((reason, e.site)),
                };
                cost.arm(n);
            }
            Ok(cost)
        }
        // The adjustments, modes and supplier of a pointer are
        // checked on the straight piece that creates it. A block
        // passes its position to its tail.
        Form::Block(block) if e.ty == Kind::NEVER => scope(block, Position::Unit, None),
        Form::Block(block) => scope(block, position, None),
        Form::Read(_) | Form::Literal(_) | Form::Borrow { .. } | Form::Load(_) | Form::Share(_) => {
            Ok(Cost::ONE)
        }
        // The direct expansion has no editable break or control
        // transfer inside it. A String it returns is an ordinary
        // closed operand, including at the end of an arm.
        Form::Format { .. } => Ok(Cost::ONE),
        Form::Build { fields, .. } => {
            // Each contribution is evaluated once, left to right.
            // The delivery of the assembled whole can itself be a
            // choice result, but no partial product spans a decision.
            for input in fields {
                expression(&input.value, position.operand())?;
            }
            Ok(Cost::ONE)
        }
        Form::Call { path, args, .. } => {
            let whole = matches!(position, Position::Result | Position::Unit);
            let mut cost = Cost::ONE;
            for arg in args {
                let at = match &arg.form {
                    Form::Choose { arms, .. }
                        if arg.site.start < path.end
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
                    // A call occupying one whole written argument
                    // fills that position when it returns. Its own
                    // inputs have the same delivery rules recursively.
                    // A receiver or index has a separate boundary.
                    Form::Call { .. } if whole && arg.site.start >= path.end => Position::Result,
                    Form::Choose { .. } if whole && arg.ty != Kind::UNIT => Position::Result,
                    _ => Position::Argument,
                };
                cost.then(expression(arg, at)?);
            }
            Ok(cost)
        }
        Form::Calculate { args, .. } => {
            for arg in args {
                expression(arg, position.operand())?;
            }
            Ok(Cost::ONE)
        }
        Form::Slice(inner) => expression(inner, position.operand()),
        Form::FieldAddress { .. } | Form::Element(_) | Form::BorrowTemporary(_) => {
            Err((Branch, e.site))
        }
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

fn scope(
    b: &Scope,
    position: Position,
    header: Option<&crate::steps::loops::Syntax>,
) -> Result<Cost, (crate::steps::Reason, Site)> {
    // Count leaves up to a suspension separately from the product
    // of alternatives which continue to the following statement.
    let mut stopped = 0usize;
    let mut cost = Cost::ONE;
    let mut append = |n: Cost, at: Option<Site>| {
        if let Some(s) = header.filter(|s| Some(s.expression) == at) {
            let skip = usize::from(s.test.is_some());
            stopped = cost
                .ways
                .saturating_add(n.ways - skip)
                .saturating_add(n.continuing);
            cost.ways = skip.saturating_add(n.leaving);
            cost.lanes = cost.lanes.max(n.lanes - skip);
        } else {
            cost.then(n);
        }
    };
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
        let at = match &s.action {
            Action::Evaluate(e) => Some(e.site),
            _ => None,
        };
        append(n, at);
    }
    if let Some(e) = &b.tail {
        append(expression(e, position)?, Some(e.site));
    }
    cost.ways = cost.ways.saturating_add(stopped);
    Ok(cost)
}

pub(super) fn check(
    body: &Scope,
    outer: &hir::Block<'_>,
    header: Option<&crate::steps::loops::Syntax>,
) -> Check<usize> {
    let at = outer.span;
    let position =
        if body.return_end().is_some() || body.tail.as_ref().is_some_and(|e| e.ty != Kind::UNIT) {
            Position::Result
        } else {
            Position::Unit
        };
    let Cost { ways, lanes, .. } = scope(body, position, header).map_err(|(why, site)| {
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
