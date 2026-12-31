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
    if pat.walk_short(|p| !matches!(p.kind, P::Binding(..))) {
        Ok(())
    } else {
        Err((PatternBinding, pat.span))
    }
}

impl<'tcx> Reader<'_, 'tcx> {
    // A scalar may be computed. For a variant test retain the
    // identity of the named place inspected by the discriminant.
    fn subject(
        &mut self,
        input: &hir::Expr<'tcx>,
        reason: crate::steps::Reason,
    ) -> Check<(Box<Expr>, Option<usize>)> {
        let test = Box::new(self.expr(input, Use::Finish)?);
        let count = match *self.types.expr_ty(input).kind() {
            ty::Bool => Some(2),
            ty::Int(..) | ty::Uint(..) | ty::Char => None,
            ty::Adt(d, _)
                if d.is_enum()
                    && (d.did().is_local()
                        || Some(d.did()) == self.cx.lang_items().option_type())
                    && matches!(test.form, Form::Read(_)) =>
            {
                Some(d.variants().len())
            }
            _ => return Err((reason, input.span)),
        };
        Ok((test, count))
    }

    fn pattern(
        &self,
        input: &hir::Expr<'tcx>,
        pat: &hir::Pat<'tcx>,
        reason: crate::steps::Reason,
    ) -> Check<(Site, Selector)> {
        source(self.cx, pat.hir_id, pat.span)?;
        let bad = (reason, pat.span);
        let ty = self.types.expr_ty(input);
        if self.types.node_type(pat.hir_id) != ty {
            return Err(bad);
        }
        let pattern = self.file.written(pat.span)?;
        let selector = match pat.kind {
            P::Wild => Selector::Rest,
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

    /// One tested literal or variant is required. A wildcard on
    /// its own can mention an uninitialized place without reading it.
    pub(super) fn matching(
        &mut self,
        extent: Site,
        input: &hir::Expr<'tcx>,
        alternatives: &'tcx [hir::Arm<'tcx>],
    ) -> Check<Form> {
        for a in alternatives {
            no_binding(a.pat)?;
        }
        if alternatives.len() < 2 {
            return Err((Match, input.span));
        }
        let (test, count) = self.subject(input, Match)?;
        let mut arms = Vec::new();
        let mut seen = BTreeSet::new();
        let mut rest = false;
        for a in alternatives {
            source(self.cx, a.hir_id, a.span)?;
            let (pattern, selector) = self.pattern(input, a.pat, Match)?;
            if rest || a.guard.is_some() || (selector != Selector::Rest && !seen.insert(selector)) {
                return Err((Match, a.pat.span));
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
            return Err((Match, input.span));
        }
        self.choice(extent, test, arms)
    }

    fn choice(&mut self, extent: Site, test: Box<Expr>, arms: Vec<Alternative>) -> Check<Form> {
        self.branching = true;
        self.charge(test.site);
        *self.transfers.entry(extent.last).or_default() += 1;
        Ok(Form::Choose { test, arms })
    }

    pub(super) fn conditional(
        &mut self,
        extent: Site,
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
        let (test, first) = if let E::Let(l) = test.kind {
            self.plain(test)?;
            let (pattern, selector) = self.pattern(l.init, l.pat, If)?;
            if l.ty.is_some() || selector == Selector::Rest {
                return Err((If, l.pat.span));
            }
            let (input, count) = self.subject(l.init, If)?;
            if count == Some(1) {
                return Err((If, l.pat.span));
            }
            (input, Label::Let { pattern, selector })
        } else {
            if contains_let {
                return Err((If, test.span));
            }
            (Box::new(self.expr(test, Use::Finish)?), Label::Then)
        };
        let yes = self.expr(yes, Use::Finish)?;
        let no = no.map(|e| self.expr(e, Use::Finish)).transpose()?;
        self.choice(
            extent,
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
// Computations, tests and saved call inputs remain straight.
// An address can be a direct call input. Every such input is
// consumed before the next choice or enclosing join.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Operand,
    Unit,
    Result,
}

fn expression(e: &Expr, position: Position) -> Result<Cost, crate::steps::Reason> {
    if e.ty.is_reference() {
        return Err(Branch);
    }
    match &e.form {
        Form::Choose { test, arms } => {
            let reason = match arms[0].label {
                Label::Case { .. } => Match,
                _ => If,
            };
            if position == Position::Operand || (e.ty == Kind::UNIT) != (position == Position::Unit)
            {
                return Err(reason);
            }
            expression(test, Position::Operand)?;
            let mut cost = Cost::default();
            for arm in arms {
                let n = match &arm.body {
                    Some(b) if b.ty == e.ty => expression(b, position)?,
                    None if position == Position::Unit => Cost::ONE,
                    _ => return Err(reason),
                };
                cost.arm(n);
            }
            Ok(cost)
        }
        Form::Borrow { .. } | Form::Format { .. } | Form::Build { .. } => Err(Branch),
        Form::Block(block) => scope(block, position),
        Form::Calculate { args, .. } | Form::Call { args, .. } => {
            for arg in args {
                if matches!(e.form, Form::Call { .. }) && arg.ty.is_reference() {
                    if !matches!(arg.form, Form::Borrow { .. } | Form::Literal(_)) {
                        return Err(Branch);
                    }
                } else {
                    expression(arg, Position::Operand)?;
                }
            }
            Ok(Cost::ONE)
        }
        Form::Update { value, .. } | Form::Assign { value, .. } => {
            expression(value, Position::Operand)
        }
        Form::Read(_) | Form::Literal(_) => Ok(Cost::ONE),
    }
}

fn scope(b: &Scope, position: Position) -> Result<Cost, crate::steps::Reason> {
    let mut cost = Cost::ONE;
    let within = |p| {
        if position == Position::Operand {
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

pub(super) fn check(
    body: &Scope,
    bindings: &[Binding],
    discards: &[Site],
    at: Span,
) -> Check<usize> {
    if !discards.is_empty() {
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
    if bindings.iter().any(|b| b.ty.is_reference()) {
        return one_reference(body, bindings)
            .then_some(2)
            .ok_or((Branch, at));
    }
    let position =
        if body.ends_in_return() || body.tail.as_ref().is_some_and(|e| e.ty != Kind::UNIT) {
            Position::Result
        } else {
            Position::Unit
        };
    let Cost { ways, lanes } = scope(body, position).map_err(|why| (why, at))?;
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

// The first crossing. Read the checked argument roles, never the
// spelling of a local function. The only reserved method on String
// with a unit result and a string slice input here is push_str.
fn one_reference(body: &Scope, bindings: &[Binding]) -> bool {
    fn piece(statements: &[Statement]) -> bool {
        let [s] = statements else {
            return statements.is_empty();
        };
        let Action::Evaluate(e) = &s.action else {
            return false;
        };
        let Form::Call { args, .. } = &e.form else {
            return false;
        };
        if e.ty != Kind::UNIT {
            return false;
        }
        match args.as_slice() {
            [a] => matches!(a.form, Form::Read(Place { slot: 1 | 2, .. })),
            [a, b] => {
                matches!(a.form, Form::Borrow {source: Place{slot:1,..}, access,..} if access.kind == BorrowKind::Reserved)
                    && b.ty == Kind::STR
                    && matches!(b.form, Form::Literal(_))
            }
            _ => false,
        }
    }
    let [c, x, r] = bindings else { return false };
    if c.ty != Kind::Value(Ground::Bool)
        || c.mutable
        || x.ty != Kind::STRING
        || !x.mutable
        || r.ty != Kind::Shared(Ground::String)
        || r.mutable
        || body.ends_in_return()
    {
        return false;
    }
    let [first, rest @ ..] = &body.statements[..] else {
        return false;
    };
    let Action::Let {
        slot: 2,
        value: Some(init),
    } = &first.action
    else {
        return false;
    };
    if !matches!(init.form,Form::Borrow{source: Place{slot:1,..},access,..} if access.direct_shared())
    {
        return false;
    }
    let choice = match (rest, &body.tail) {
        ([], Some(e)) => e,
        (
            [Statement {
                action: Action::Evaluate(e),
                ..
            }, suffix @ ..],
            None,
        ) if piece(suffix) => e,
        _ => return false,
    };
    let Form::Choose { test, arms } = &choice.form else {
        return false;
    };
    matches!(test.form, Form::Read(Place { slot: 0, .. }))
        && arms[0].label == Label::Then
        && arms.iter().all(|a| {
            a.body.as_ref().is_none_or(
                |e| matches!(&e.form, Form::Block(b) if b.tail.is_none() && piece(&b.statements)),
            )
        })
}
