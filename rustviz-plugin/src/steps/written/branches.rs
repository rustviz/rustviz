//! The extra rule applies only to functions with a written choice.
//! Count completions structurally, before any history is expanded.
mod fresh;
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
        let test = Box::new(self.expr(input, Use::Finish)?);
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
                body: Box::new(self.expr(a.body, Use::Finish)?),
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
                body: Some(self.expr(a.body, Use::Finish)?),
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
            (Box::new(self.expr(operand, Use::Finish)?), Label::Then)
        };
        let yes = self.expr(yes, Use::Finish)?;
        let no = no.map(|e| self.expr(e, Use::Finish)).transpose()?;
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
// For an assignment or argument this is a temporary. Computations
// and tests remain straight. A call holding a reference in its list
// of arguments cannot enclose a choice during their evaluation.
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

// A borrow supplied directly to a call has the forms of 16. For
// a method the first input precedes the method name. Require that
// receiver itself to be a name. The only admitted method with a
// mutable String receiver takes a string slice.
fn call_borrow(arg: &Expr, path: Site, args: &[Expr]) -> bool {
    let Form::Borrow {
        source,
        access,
        forward,
    } = arg.form
    else {
        return false;
    };
    let named = arg.ungrouped.start == source.token.start;
    if arg.site.start < path.start {
        return named
            && forward.is_none()
            && (arg.ty != Kind::Mutable(Ground::String)
                || matches!(args, [_, text] if text.ty == Kind::STR));
    }
    if access.through {
        // An adjusted mutable parameter. An explicit dereference
        // would put a star or an ampersand before the name.
        named && forward.is_none()
    } else if access.kind == BorrowKind::Mutable {
        matches!(
            forward,
            Some(Forwarding {
                kind: BorrowKind::Reserved,
                ..
            })
        )
    } else {
        access.direct_shared() && forward.is_none()
    }
}

// Here all names are parameters. A test may read through a
// shared parameter or pass it to a call returning a scalar. It
// creates no owner or loan to carry through the dispatch.
fn simple_test(e: &Expr) -> bool {
    if e.ty.is_reference() || e.ty.marked_result() {
        return false;
    }
    match &e.form {
        Form::Literal(_) | Form::Read(_) | Form::Load(_) => true,
        Form::Calculate { args, .. } => args.iter().all(simple_test),
        Form::Call { args, .. } => args.iter().all(|a| {
            matches!(a.ty, Kind::Shared(_)) && matches!(a.form, Form::Read(_) | Form::Share(_))
        }),
        _ => false,
    }
}

// A shared parameter is copied straight to the caller. A leg
// cannot install a value in a local, borrow one, or carry an
// argument over a choice. Reuse the ordinary path and lane costs.
fn incoming(e: &Expr, result: &Kind) -> Option<Cost> {
    if &e.ty != result {
        return None;
    }
    match &e.form {
        Form::Read(_) => Some(Cost::ONE),
        Form::Block(b) if b.statements.is_empty() => incoming(b.tail.as_ref()?, result),
        Form::Choose { test, arms, .. } if simple_test(test) => {
            let mut cost = Cost::default();
            for arm in arms {
                cost.arm(incoming(arm.body.as_ref()?, result)?);
            }
            Some(cost)
        }
        _ => None,
    }
}

fn returned(body: &Scope, bindings: &[Binding]) -> Option<Cost> {
    let e = body.tail.as_ref()?;
    if !matches!(e.ty, Kind::Shared(_))
        || !body.statements.is_empty()
        || bindings
            .iter()
            .any(|b| b.ty.moves() || b.ty.marked_result())
    {
        return None;
    }
    incoming(e, &e.ty)
}

fn expression(
    e: &Expr,
    position: Position,
    bindings: &[Binding],
) -> Result<Cost, (crate::steps::Reason, Site)> {
    match &e.form {
        Form::Mention { body, .. } => {
            if position != Position::Unit || e.ty != Kind::UNIT || body.ty != e.ty {
                return Err((Match, e.site));
            }
            expression(body, position, bindings)
        }
        Form::Choose { test, arms, .. } => {
            let reason = match (&arms[0].label, position) {
                (Label::Case { .. }, Position::Argument) => return Err((MatchArgument, e.site)),
                (_, Position::Argument) => return Err((IfArgument, e.site)),
                _ if e.ty.is_reference() => return Err((SecondReference, e.site)),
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
            expression(test, Position::Operand, bindings)?;
            let mut cost = Cost::default();
            for arm in arms {
                let n = match &arm.body {
                    Some(b) if b.ty == e.ty => expression(b, position, bindings)?,
                    None if position == Position::Unit => Cost::ONE,
                    _ => return Err((reason, e.site)),
                };
                cost.arm(n);
            }
            Ok(cost)
        }
        // A block may contain the choice that prevents this
        // reference from having a single supplier.
        Form::Block(block) => {
            let cost = scope(block, position, bindings)?;
            if e.ty.is_reference() {
                Err((Branch, e.site))
            } else {
                Ok(cost)
            }
        }
        Form::Borrow {
            access,
            forward: None,
            ..
        } if access.direct_shared() => Ok(Cost::ONE),
        Form::Read(_) | Form::Literal(_) if e.ty.is_mutable_reference() => Err((Branch, e.site)),
        Form::Read(_) | Form::Literal(_) => Ok(Cost::ONE),
        _ if e.ty.is_reference() => Err((Branch, e.site)),
        // The direct expansion has no editable break or control
        // transfer inside it. A String it returns is an ordinary
        // closed operand, including at the end of an arm.
        Form::Format { .. } => Ok(Cost::ONE),
        Form::Borrow { .. } | Form::Build { .. } => Err((Branch, e.site)),
        Form::Call { path, args, .. } => {
            // An earlier argument can wait through a later choice.
            // On this step no saved address crosses that choice.
            let borrowed = args.iter().any(|a| a.ty.is_reference());
            let mut cost = Cost::ONE;
            for arg in args {
                if call_borrow(arg, *path, args) {
                    continue;
                }
                // A receiver always needs the direct form checked above.
                if arg.site.start < path.start {
                    return Err((Branch, arg.site));
                }
                let at = match &arg.form {
                    Form::Choose { arms, .. } if borrowed => {
                        return Err((
                            match arms[0].label {
                                Label::Case { .. } => MatchWithReference,
                                _ => IfWithReference,
                            },
                            arg.site,
                        ))
                    }
                    Form::Choose { .. }
                        if matches!(position, Position::Result | Position::Unit)
                            && arg.ty != Kind::UNIT =>
                    {
                        Position::Result
                    }
                    _ => Position::Argument,
                };
                cost.then(expression(arg, at, bindings)?);
            }
            Ok(cost)
        }
        Form::Calculate { args, .. } => {
            for arg in args {
                expression(arg, position.operand(), bindings)?;
            }
            Ok(Cost::ONE)
        }
        Form::Load(_)
        | Form::Share(_)
        | Form::FieldAddress { .. }
        | Form::Slice(_)
        | Form::Element(_)
        | Form::BorrowTemporary(_) => Err((Branch, e.site)),
        Form::Assign { target, .. } | Form::Update { target, .. } if target.through => {
            Err((Branch, e.site))
        }
        Form::Assign { value, .. }
            if position == Position::Unit
                && matches!(value.form, Form::Choose { .. } | Form::Call { .. })
                && !value.ty.is_reference()
                && value.ty != Kind::UNIT =>
        {
            expression(value, Position::Result, bindings)
        }
        Form::Update { value, .. } | Form::Assign { value, .. } => {
            expression(value, position.operand(), bindings)
        }
    }
}

fn scope(
    b: &Scope,
    position: Position,
    bindings: &[Binding],
) -> Result<Cost, (crate::steps::Reason, Site)> {
    let mut cost = Cost::ONE;
    let mut delayed_reference = false;
    let within = |p| {
        if matches!(position, Position::Operand | Position::Argument) {
            position
        } else {
            p
        }
    };
    for s in &b.statements {
        let n = match &s.action {
            Action::Let { slot, .. } if bindings[*slot].ty.is_mutable_reference() => {
                return Err((Branch, s.site))
            }
            // With no fields and a direct initializer, the
            // construction and the first receipt are adjacent.
            Action::Let {
                value:
                    Some(Expr {
                        form: Form::Build { fields, .. },
                        ..
                    }),
                ..
            } if fields.is_empty() => Cost::ONE,
            Action::Let { value: Some(e), .. } => {
                expression(e, within(Position::Result), bindings)?
            }
            Action::Let { slot, value: None } => {
                // Check the suppliers before declining the delayed
                // reference. Two alternatives have a specific notice.
                delayed_reference |= bindings[*slot].ty.is_reference();
                Cost::ONE
            }
            Action::Evaluate(e) => expression(e, within(Position::Unit), bindings)?,
        };
        cost.then(n);
    }
    if let Some(e) = &b.tail {
        cost.then(expression(e, position, bindings)?);
    }
    if delayed_reference {
        Err((Branch, b.block))
    } else {
        Ok(cost)
    }
}

pub(super) fn check(
    body: &Scope,
    bindings: &[Binding],
    second: Option<Span>,
    outer: &hir::Block<'_>,
) -> Check<usize> {
    let at = outer.span;
    // The choice rule requires a semicolon on an explicit return.
    if body.return_end().is_some() && outer.expr.is_some() {
        return Err((Branch, at));
    }
    // A spelling can be reused in disjoint scopes. Keep a single
    // lookup winner everywhere in an individual active stack.
    // The new name first enters lookup after its initializer.
    // An inner block may have closed before that happens.
    let mut active: Vec<_> = bindings.iter().collect();
    active.sort_by_key(|b| b.declared.end);
    let mut through = BTreeMap::new();
    for b in active {
        if through
            .insert(&b.name, b.scope.end)
            .is_some_and(|end| end > b.declared.end)
        {
            return Err((Name, at));
        }
    }
    if fresh::pair(body, bindings) {
        return Ok(2);
    }
    if let Some(span) = second {
        return Err((SecondReference, span));
    }
    let position =
        if body.return_end().is_some() || body.tail.as_ref().is_some_and(|e| e.ty != Kind::UNIT) {
            Position::Result
        } else {
            Position::Unit
        };
    let Cost { ways, lanes } = if let Some(cost) = returned(body, bindings) {
        cost
    } else {
        scope(body, position, bindings).map_err(|(why, site)| {
            // Keep the exact expression for the independent HIR
            // witness of a construct-specific notice.
            let pos = |p| at.lo() + BytePos((p - body.block.start) as u32);
            (why, at.with_lo(pos(site.start)).with_hi(pos(site.end)))
        })?
    };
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
