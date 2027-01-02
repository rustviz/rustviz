//! The extra rule applies only to functions with a written choice.
//! Count completions structurally, before any history is expanded.
use super::*;
use crate::steps::{
    history::{Label, Selector},
    paths::MAX_WAYS,
};

use super::patterns::Installation;

struct Decision {
    test: Box<Expr>,
    setup: Option<Box<Installation>>,
}

enum Entrance {
    Single(Span),
    Case,
    Conditional,
}

fn binds(p: &hir::Pat<'_>) -> bool {
    !p.walk_short(|q| !matches!(q.kind, P::Binding(..)))
}

impl<'tcx> Reader<'_, 'tcx> {
    // Name a piece of storage by its operation. It is installed
    // before dispatch but it never enters the lexical name table.
    fn prepare(&mut self, input: &hir::Expr<'tcx>, begin: usize, value: &Expr) -> Check<Place> {
        let at = input.span;
        let bad = (PatternBinding, at);
        let token = self
            .file
            .range(value.ungrouped.start, value.ungrouped.start + 1)
            .ok_or(bad)?;
        if self.file.snippet(token) != "&" || !at.at_least_rust_2024() {
            return Err(bad);
        }
        let last = self.storage_end(input)?;
        let scope = self.file.range(begin, last.end).ok_or(bad)?;
        if token.start < begin || value.site.end > scope.end {
            return Err(bad);
        }
        let slot = self.bindings.len();
        let name = "&";
        self.suppliers.push(self.supplier(value));
        self.bindings.push(Binding {
            subject: Some(value.site),
            name: name.into(),
            spelling: name.into(),
            label: name.into(),
            declared: value.site,
            scope,
            last,
            token,
            ty: value.ty.clone(),
            // A tested type is a scalar or a sum. Its selected
            // components, if any, are opened by the pattern.
            members: vec![],
            mutable: false,
        });
        self.changes.push(Changes {
            last: 0,
            fields: vec![],
        });
        self.charge(token);
        Ok(Place::named(slot, token))
    }

    // The test reads the referent. The pattern starts at
    // the reference itself, including a freshly made reference.
    fn subject(
        &mut self,
        input: &hir::Expr<'tcx>,
        begin: usize,
        bad: (crate::steps::Reason, Span),
    ) -> Check<(Decision, Option<usize>)> {
        let mut test = Box::new(self.expr(input)?);
        let mut setup = None;
        let subject = self.types.expr_ty(input);
        if subject.is_ref() {
            if !self.types.expr_adjustments(input).is_empty() {
                return Err(bad);
            }
            let (Kind::Shared(inner) | Kind::Mutable(inner)) = &test.ty else {
                return Err(bad);
            };
            let ty = Kind::Value(inner.clone());
            let source = match &test.form {
                Form::Read {
                    source,
                    field: None,
                } => *source,
                Form::Borrow { forward: None, .. } | Form::Share { .. }
                    if matches!(input.kind, E::AddrOf(hir::BorrowKind::Ref, ..)) =>
                {
                    self.prepare(input, begin, &test)?
                }
                _ => return Err(bad),
            };
            let ungrouped = if self.bindings[source.slot].subject.is_some() {
                test.site
            } else {
                test.ungrouped
            };
            let inspection = Box::new(Expr {
                site: test.site,
                ungrouped,
                ty,
                form: Form::Load {
                    source,
                    field: None,
                },
            });
            if self.bindings[source.slot].subject.is_some() {
                setup = Some(Box::new(Installation {
                    slot: source.slot,
                    input: *test,
                }));
            }
            test = inspection;
        }
        let count = match *subject.peel_refs().kind() {
            ty::Bool => Some(2),
            ty::Int(..) | ty::Uint(..) | ty::Char => None,
            ty::Adt(d, _)
                if d.is_enum()
                    && (matches!(test.form, Form::Read { field: None, .. })
                        || matches!(test.form, Form::Load { field: None, .. })
                        || (input.span.at_least_rust_2024()
                            && matches!(test.form, Form::Call { .. }))) =>
            {
                Some(d.variants().len())
            }
            _ => return Err(bad),
        };
        Ok((Decision { test, setup }, count))
    }

    fn pattern(
        &self,
        input: &hir::Expr<'tcx>,
        pat: &hir::Pat<'tcx>,
        bad: (crate::steps::Reason, Span),
    ) -> Check<(Site, Selector)> {
        source(self.cx, pat.hir_id, pat.span)?;
        let ty = self.types.expr_ty(input).peel_refs();
        let pattern = self.file.written(pat.span)?;
        let mut test = pat;
        while let P::Binding(_, _, _, Some(inner)) | P::Ref(inner, hir::Pinnedness::Not, _) =
            test.kind
        {
            test = inner;
            source(self.cx, test.hir_id, test.span)?;
        }
        let selector = match test.kind {
            P::Wild | P::Binding(_, _, _, None) => Selector::Rest,
            _ if self.types.node_type(test.hir_id) != ty => return Err(bad),
            P::TupleStruct(..) | P::Struct(..) => {
                let case = self.variant(test, ty)?.ok_or(bad)?;
                // A single test must decide the whole pattern.
                if !test.walk_short(|part| {
                    part.hir_id == test.hir_id
                        || match part.kind {
                            P::Binding(..) | P::Wild | P::Tuple(..) => true,
                            P::TupleStruct(..) | P::Struct(..) => self
                                .types
                                .pat_ty(part)
                                .ty_adt_def()
                                .is_some_and(|d| d.is_struct()),
                            _ => false,
                        }
                }) {
                    return Err(if binds(test) {
                        (PatternBinding, test.span)
                    } else if !test.walk_short(|p|!matches!(p.kind,P::Expr(e) if matches!(e.kind,hir::PatExprKind::Lit{..}))) {
                        (PatternFields, test.span)
                    } else {
                        bad
                    });
                }
                Selector::Variant(case)
            }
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

    /// The scope of the names encloses the expression. In particular
    /// dropping a local declared inside a braced arm precedes dropping
    /// the names, even though both ends use the very same brace.
    fn arm(
        &mut self,
        input: &hir::Expr<'tcx>,
        pat: &hir::Pat<'tcx>,
        body: &hir::Expr<'tcx>,
        entrance: Entrance,
        prepared: Option<&Installation>,
    ) -> Check<Expr> {
        let names = binds(pat);
        if !matches!(entrance, Entrance::Single(_)) && !names {
            return self.expr(body);
        }
        let subject = if let Some(temp) = prepared {
            Place::named(temp.slot, self.bindings[temp.slot].token)
        } else {
            match (input.kind, self.types.expr_adjustments(input)) {
                (E::Path(hir::QPath::Resolved(_, p)), []) if matches!(p.res, Res::Local(_)) => {
                    self.place(input)?
                }
                (E::Unary(hir::UnOp::Deref, _), []) if !matches!(entrance, Entrance::Single(_)) => {
                    self.dereference(input, false)?
                }
                _ => {
                    return Err(match entrance {
                        Entrance::Single(at) if !names => (Match, at),
                        _ => (PatternBinding, pat.span),
                    })
                }
            }
        };
        let head = self.file.written(pat.span)?;
        let at = self.file.written(body.span.source_callsite())?;
        let scope = self
            .file
            .range(head.start, at.end)
            .ok_or((Pattern, pat.span))?;
        let declared = if matches!(entrance, Entrance::Conditional) {
            let token = self
                .file
                .range(at.start, at.start + 1)
                .ok_or((Pattern, pat.span))?;
            if self.file.snippet(token) != "{" {
                return Err((Pattern, pat.span));
            }
            token
        } else {
            self.file.final_token(head)
        };
        let subject = Place {
            arrival: names.then_some(declared),
            ..subject
        };
        let plan = self.receipts(pat, input, subject, declared, scope)?;
        let body = self.expr(body)?;
        for b in plan.bindings.iter().rev() {
            self.deactivate(b.slot)
        }
        Ok(Expr {
            site: body.site,
            ungrouped: body.ungrouped,
            ty: body.ty.clone(),
            form: Form::Arm {
                plan,
                scope,
                body: Box::new(body),
            },
        })
    }

    pub(super) fn matching(
        &mut self,
        at: Span,
        ungrouped: Site,
        input: &hir::Expr<'tcx>,
        alternatives: &'tcx [hir::Arm<'tcx>],
    ) -> Check<Form> {
        if let [a] = alternatives {
            source(self.cx, a.hir_id, a.span)?;
            if a.guard.is_some() || !(matches!(a.pat.kind, P::Wild) || binds(a.pat)) {
                return Err((Match, at));
            }
            self.branching = true;
            return Ok(self
                .arm(input, a.pat, a.body, Entrance::Single(at), None)?
                .form);
        }
        if alternatives.is_empty() {
            return Err((Match, at));
        }
        let (test, count) = self.subject(input, self.file.written(at)?.start, (Match, at))?;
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
                body: Some(self.arm(
                    input,
                    a.pat,
                    a.body,
                    Entrance::Case,
                    test.setup.as_deref(),
                )?),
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
        decision: Decision,
        negated: Option<Site>,
        arms: Vec<Alternative>,
    ) -> Check<Form> {
        self.branching = true;
        let Decision { test, setup } = decision;
        self.charge(negated.unwrap_or(test.site));
        *self.transfers.entry(ungrouped.last).or_default() += 1;
        Ok(Form::Choose {
            setup,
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
        fn has_let(e: &hir::Expr<'_>) -> bool {
            match e.kind {
                E::Let(_) => true,
                E::Binary(op, left, right) if op.node == hir::BinOpKind::And => {
                    has_let(left) || has_let(right)
                }
                _ => false,
            }
        }
        let mut negated = None;
        let (test, first, yes) = if let E::Let(l) = test.kind {
            self.plain(test)?;
            self.positions.require(test, Entry::Condition)?;
            let (pattern, selector) = self.pattern(l.init, l.pat, (If, at))?;
            if l.ty.is_some() || selector == Selector::Rest {
                return Err((If, at));
            }
            let (input, count) =
                self.subject(l.init, self.file.written(test.span)?.start, (If, at))?;
            if count == Some(1) {
                return Err((If, at));
            }
            let yes = self.arm(
                l.init,
                l.pat,
                yes,
                Entrance::Conditional,
                input.setup.as_deref(),
            )?;
            if input
                .setup
                .as_ref()
                .is_some_and(|v| self.bindings[v.slot].scope.end != yes.site.end)
            {
                return Err((If, at));
            }
            (input, Label::Let { pattern, selector }, yes)
        } else {
            if has_let(test) {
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
            (
                Decision {
                    setup: None,
                    test: Box::new(self.expr(operand)?),
                },
                Label::Then,
                self.expr(yes)?,
            )
        };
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
        Form::Arm { plan, body, .. } => {
            if !matches!(position, Position::Unit | Position::Result)
                || (e.ty == Kind::UNIT) != (position == Position::Unit)
                || (plan.mention.is_some() && position != Position::Unit)
                || body.ty != e.ty
            {
                return Err((Match, e.site));
            }
            expression(body, position)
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
        Form::Block(block) => scope(block, position),
        Form::Read { .. }
        | Form::Literal(_)
        | Form::Borrow { .. }
        | Form::Load { .. }
        | Form::Share { .. } => Ok(Cost::ONE),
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
                    Form::Choose { .. }
                        if matches!(position, Position::Result | Position::Unit)
                            && arg.ty != Kind::UNIT =>
                    {
                        Position::Result
                    }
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
        Form::Element(_) | Form::BorrowTemporary(_) => Err((Branch, e.site)),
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
            Action::Let { value: None, .. } | Action::Unpack(_) => Cost::ONE,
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
