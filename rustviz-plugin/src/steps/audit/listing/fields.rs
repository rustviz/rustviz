//! A producer and its consumer can agree on a truncated source
//! expression. Recover written inputs by their HIR occurrences,
//! including the fields for which no separate mark is needed.
mod checks;
mod constants;
mod temporaries;
mod views;
use super::*;
use crate::steps::history::{
    Action, Constructor, Field, Input, Label, Logical, Mode, Operator, SliceRange,
};
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    ExprKind as E,
};
use rustc_middle::ty;

#[derive(Default)]
struct Expressions<'tcx>(Vec<&'tcx hir::Expr<'tcx>>);

impl<'tcx> Visitor<'tcx> for Expressions<'tcx> {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if e.span.from_expansion() {
            // Rust supplies the aggregate, but its field expressions
            // are written. A bound may itself be a call or calculation.
            if matches!(
                e.span.ctxt().outer_expn_data().kind,
                rustc_span::ExpnKind::Desugaring(rustc_span::DesugaringKind::RangeExpr)
            ) {
                intravisit::walk_expr(self, e);
                return;
            }
            // The invocation can end a loan. Its generated calls
            // have separate compiler witnesses.
            self.0.push(e);
            crate::steps::expansion::visit_written_inputs(e, self);
            return;
        }
        if matches!(
            e.kind,
            E::If(..)
                | E::Match(..)
                | E::Block(_, None)
                | E::Lit(_)
                | E::Struct(..)
                | E::Call(..)
                | E::MethodCall(..)
                | E::Index(..)
                | E::Field(..)
                | E::AddrOf(..)
                | E::Tup(..)
                | E::Path(..)
                | E::Binary(..)
                | E::AssignOp(..)
                | E::Unary(hir::UnOp::Neg | hir::UnOp::Deref | hir::UnOp::Not, _)
        ) {
            self.0.push(e);
        }
        intravisit::walk_expr(self, e);
    }
}

pub(in crate::steps::audit) fn expressions<'tcx>(
    tcx: TyCtxt<'tcx>,
    def: hir::def_id::LocalDefId,
) -> Vec<&'tcx hir::Expr<'tcx>> {
    let mut syntax = Expressions::default();
    syntax.visit_body(tcx.hir_body_owned_by(def));
    syntax.0
}

pub(super) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    record: &Record,
    locate: impl Fn(Span) -> Option<Site>,
) -> Result<()> {
    let Some(Ok(proof)) = &record.proof else {
        return Ok(());
    };
    let types = tcx.typeck(record.def);
    let mut syntax = Expressions::default();
    let body = tcx.hir_body_owned_by(record.def);
    syntax.visit_body(body);
    let result = tcx
        .fn_sig(record.def)
        .instantiate_identity()
        .skip_norm_wip()
        .skip_binder()
        .output()
        .is_ref()
        .then_some(ReferenceReturn {
            tcx,
            args: body.params,
            function: record.written.as_ref().ok().context("missing function")?,
        });
    if let Some(returned) = &result {
        let declaration = match tcx.hir_node_by_def_id(record.def) {
            hir::Node::Item(item) => match item.kind {
                hir::ItemKind::Fn { sig, .. } => sig.decl,
                _ => bail!("not a function item"),
            },
            hir::Node::ImplItem(item) => match item.kind {
                hir::ImplItemKind::Fn(sig, _) => sig.decl,
                _ => bail!("not a function in an impl"),
            },
            _ => bail!("undeclared result"),
        };
        let site = locate(declaration.output.span()).context("no result extent")?;
        ensure!(
            returned.function.return_type == Some(site),
            "wrong result extent"
        );
    }
    for path in proof.iter() {
        let h = &path.value.observed;
        ensure!(
            path.via.len() == h.turns.len()
                && path.via.iter().zip(&h.turns).all(|(key, t)| {
                    key.test == t.fork.test
                        && key.arity == t.fork.arms.len()
                        && key.arm == t.arm
                        && key.determined == t.determined
                }),
            "different control word"
        );
        let calls = visit(
            tcx,
            file,
            types,
            &syntax,
            &path.value,
            result.as_ref(),
            &locate,
        )?;
        temporaries::inspect(
            tcx,
            file,
            types,
            record
                .written
                .as_ref()
                .ok()
                .context("missing input types")?,
            &calls,
            &path.value,
            &locate,
        )?;
    }
    Ok(())
}

// A block can read the same name in a statement and again at
// its tail. Only the latter occurrence can supply the value.
// Each step must be strictly inside the braces of the preceding one.
fn tail<'tcx>(
    mut e: &'tcx hir::Expr<'tcx>,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<(&'tcx hir::Expr<'tcx>, Site)> {
    let site =
        |x: &hir::Expr<'_>| locate(x.span.source_callsite()).context("missing result expression");
    let mut extent = site(e)?;
    while let E::Block(block, _) = e.kind {
        e = block.expr.context("no tail in result position")?;
        let next = site(e)?;
        ensure!(
            extent.start < next.start && next.end < extent.end,
            "tail outside its block"
        );
        extent = next;
    }
    Ok((e, extent))
}

// A choice may have a closing parenthesis on a later line than
// its closing brace. Check the complete occurrence before checking
// any dates within it. An implicit else has no body at all.
fn choice<'tcx>(
    e: &'tcx hir::Expr<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    t: &history::Turn,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<Option<(&'tcx hir::Expr<'tcx>, Site)>> {
    let fork = &t.fork;
    ensure!(t.arm < fork.arms.len(), "unknown alternative");
    let body = |index: usize, written: &hir::Expr<'_>| -> Result<()> {
        let range = locate(written.span.source_callsite()).context("missing arm body")?;
        ensure!(fork.arms[index].body == Some(range), "incomplete arm body");
        Ok(())
    };
    let (test, selected) = match e.kind {
        E::Binary(op, left, right) => {
            let symbol = match op.node {
                hir::BinOpKind::And => Logical::And,
                hir::BinOpKind::Or => Logical::Or,
                _ => bail!("eager operation used as a choice"),
            };
            ensure!(
                fork.arms.len() == 2
                    && fork.arms[0].label == Label::Right(symbol)
                    && fork.arms[1].label == Label::Skip
                    && fork.arms[1].body.is_none()
                    && locate(op.span) == Some(fork.test)
                    && [e, left, right].iter().all(|x| types.expr_ty(x).is_bool()),
                "wrong Boolean dispatch"
            );
            body(0, right)?;
            return Ok(None);
        }
        E::If(condition, yes, no) => {
            ensure!(fork.arms.len() == 2, "wrong if arity");
            body(0, yes)?;
            if let Some(other) = no {
                body(1, other)?;
            } else {
                ensure!(fork.arms[1].body.is_none(), "no implicit skip");
            }
            ensure!(
                fork.arms[1].label
                    == if no.is_some() {
                        Label::Else
                    } else {
                        Label::Skip
                    },
                "wrong alternative for if"
            );
            let input = if let E::Let(l) = condition.kind {
                ensure!(
                    matches!(fork.arms[0].label, Label::Let{pattern,..} if Some(pattern) == locate(l.pat.span)),
                    "wrong if let pattern"
                );
                l.init
            } else {
                ensure!(fork.arms[0].label == Label::Then, "wrong first alternative");
                condition
            };
            (input, if t.arm == 0 { Some(yes) } else { no })
        }
        E::Match(subject, arms, hir::MatchSource::Normal) => {
            ensure!(fork.arms.len() == arms.len(), "wrong match arity");
            for (i, arm) in arms.iter().enumerate() {
                ensure!(
                    matches!(fork.arms[i].label, Label::Case{pattern,..} if Some(pattern) == locate(arm.pat.span)),
                    "wrong match pattern"
                );
                body(i, arm.body)?;
            }
            (subject, Some(arms[t.arm].body))
        }
        _ => bail!("no written choice"),
    };
    ensure!(locate(test.span) == Some(fork.test), "incomplete test");
    if types.expr_ty(e).is_unit() {
        return Ok(None);
    }
    // Only the innermost choice on a tail chain owns a receipt.
    // A call taking a chosen argument ends such a chain. Its
    // argument and its own result must each have a supplier.
    let (source, site) = tail(selected.context("no result on a skip")?, locate)?;
    if matches!(source.kind, E::If(..) | E::Match(..)) {
        Ok(None)
    } else {
        Ok(Some((source, site)))
    }
}

struct ReferenceReturn<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    args: &'tcx [hir::Param<'tcx>],
    function: &'a Function,
}

// Check the occurrence at the end of the selected arm against
// rustc, independently of both histories. The same name can
// occur twice on one row, even in the test and both answers.
fn returned(
    result: &ReferenceReturn<'_, '_>,
    e: &hir::Expr<'_>,
    site: Site,
    proof: &crate::steps::replay::Proof,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    let events = &proof.observed.events;
    let mut returns = events
        .iter()
        .filter(|e| matches!(e.action, Action::Return { .. }));
    let event = returns.next().context("missing return from a choice")?;
    ensure!(
        returns.next().is_none() && event.arm_value == Some(site),
        "wrong arm at return"
    );
    let Action::Return { ref input } = event.action else {
        unreachable!()
    };
    if matches!(e.kind, E::Lit(_)) || proof.addresses.iter().any(|(s, _)| *s == site) {
        ensure!(
            *input == Input::Constant && proof.literal == Some(site),
            "wrong literal at return"
        );
        return Ok(());
    }
    let Input::From(k) = input else {
        bail!("missing operand of return")
    };
    let read = events.get(*k).context("missing returned operand")?;
    // Resolve the chosen call by its own name or brackets. Calls
    // inside the receiver and arguments can have the same signature.
    if let E::Index(_, _, brackets) = e.kind {
        let (call, None) = elements::copy(result.function, events, *k)?
            .context("missing returned reference read")?
        else {
            bail!("direct installation at return")
        };
        ensure!(
            matches!(
                read.action,
                Action::Compute {
                    result: Kind::Shared(_),
                    ..
                }
            ) && matches!(events[call].action,Action::Call {path,..} if Some(path)==locate(brackets)),
            "wrong element at return"
        );
        return Ok(());
    }
    let span = match e.kind {
        E::Call(f, _) => Some(f.span),
        E::MethodCall(s, ..) => Some(s.ident.span),
        E::AddrOf(_, _, place) => match place.kind {
            E::Index(_, _, brackets) => Some(brackets),
            _ => None,
        },
        _ => None,
    };
    if let Some(span) = span {
        let name = locate(span).context("missing returned call")?;
        let Action::Call {
            ref result, path, ..
        } = read.action
        else {
            bail!("expected a call at return")
        };
        ensure!(
            result.is_reference() && name.start <= path.start && path.end <= name.end,
            "wrong call at return"
        );
        return Ok(());
    }

    // A mutable result can be written as &mut *p or be a
    // reborrow of p inserted by rustc. Resolve p itself.
    let mutable = result.function.result.is_mutable_reference();
    let e = match e.kind {
        E::AddrOf(hir::BorrowKind::Ref, mode, target) if mode.is_mut() == mutable => {
            let E::Unary(hir::UnOp::Deref, base) = target.kind else {
                bail!("expected a dereference at return")
            };
            base
        }
        _ => e,
    };
    let E::Path(hir::QPath::Resolved(None, path)) = e.kind else {
        bail!("missing reference path")
    };
    let hir::def::Res::Local(id) = path.res else {
        bail!("expected a local")
    };
    let hir::Node::Pat(hir::Pat {
        kind: hir::PatKind::Binding(_, _, ident, _),
        ..
    }) = result.tcx.hir_node(id)
    else {
        bail!("missing binding at return")
    };
    let definition = locate(ident.span).context("missing binding name")?;
    let slot = result
        .function
        .bindings
        .iter()
        .position(|b| b.token == definition)
        .context("missing binding at return")?;
    let [name] = path.segments else {
        bail!("expected a name")
    };
    let token = locate(name.ident.span).context("missing name")?;
    let (source, receipt) = match read.action {
        Action::Read {
            source,
            receipt,
            mode: history::Mode::Copy,
        } if !mutable => (source, receipt),
        Action::Borrow {
            source,
            receipt,
            access,
        } if access.through
            && access.kind
                == (if mutable {
                    history::BorrowKind::Mutable
                } else {
                    history::BorrowKind::Shared
                })
            && proof.observed.shared.returned.contains(k) =>
        {
            (source, receipt)
        }
        _ => bail!("wrong reference operation at return"),
    };
    ensure!(
        source.slot == slot
            && source.token == token
            && read.row == token.first
            && event.row == read.row,
        "wrong parameter at return"
    );
    let delivery = events.get(receipt).context("missing reference receipt")?;
    if let Action::Write { target, .. } = delivery.action {
        ensure!(target.slot == slot, "wrong binding at return");
        return Ok(());
    }
    ensure!(
        matches!(delivery.action, Action::Enter { slot: p } if p == slot)
            && result.args.get(slot).is_some_and(
                |p| matches!(p.pat.kind,hir::PatKind::Binding(_, binding, _, _) if binding == id)
            ),
        "wrong parameter at return"
    );
    if proof.observed.shared.returned.contains(k) {
        ensure!(
            proof.loans.returned_parameter(slot, *k),
            "wrong reborrow chain at return"
        );
        return Ok(());
    }
    let (from, to) = proof
        .loans
        .copied_regions(slot)
        .context("wrong region at return")?;
    let bounds = &proof.loans.assumptions;
    ensure!(
        witnesses::sources(bounds, to).contains(&from)
            || witnesses::sources(bounds, 0).contains(&from),
        "input does not outlive result"
    );
    Ok(())
}

// A written & can borrow an indexed place. For method syntax check
// how Rust borrows the slice and which result the method consumes.
fn indexed_borrow<'tcx>(
    tcx: TyCtxt<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    proof: &crate::steps::replay::Proof,
    e: &hir::Expr<'tcx>,
    call: usize,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<bool> {
    use ty::adjustment::{Adjust, Adjustment, AutoBorrow, AutoBorrowMutability};
    let hir::Node::Expr(parent) = tcx.parent_hir_node(e.hir_id) else {
        return Ok(false);
    };
    let (token, position) = match parent.kind {
        E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, place) => {
            return Ok(place.hir_id == e.hir_id);
        }
        E::MethodCall(segment, receiver, _, _) if receiver.hir_id == e.hir_id => {
            (segment.ident.span, 0)
        }
        E::Binary(op, left, right) if types.type_dependent_def_id(parent.hir_id).is_some() => {
            ensure!(
                left.hir_id == e.hir_id || right.hir_id == e.hir_id,
                "foreign operand"
            );
            (op.span, usize::from(right.hir_id == e.hir_id))
        }
        _ => return Ok(false),
    };
    // The method may use the stored reference. In this case
    // any shared reborrow is through both pointers and the index
    // address itself is read, as checked at the assignment.
    if !types.expr_ty_adjusted(e).is_ref() || types.expr_ty(e).is_ref() {
        return Ok(false);
    }
    let method = types
        .type_dependent_def_id(parent.hir_id)
        .context("method on slice")?;
    let callee = locate(token).context("consumer token")?;
    let [prefix @ .., Adjustment {
        kind: Adjust::Borrow(AutoBorrow::Ref(AutoBorrowMutability::Not)),
        target,
    }] = types.expr_adjustments(e)
    else {
        bail!("wrong adjustment on indexed receiver")
    };
    let place = match prefix {
        [] => types.expr_ty(e),
        [Adjustment {
            kind: Adjust::Deref(ty::adjustment::DerefAdjustKind::Overloaded(d)),
            target,
        }] if !d.mutbl.is_mut() => *target,
        _ => bail!("unsupported projection on indexed receiver"),
    };
    let bound = tcx
        .fn_sig(method)
        .instantiate(tcx, types.node_args(parent.hir_id))
        .skip_norm_wip();
    let sig = bound.skip_binder();
    let Some(&formal) = sig.inputs().get(position) else {
        bail!("missing operand")
    };
    ensure!(
        matches!(*target.kind(), ty::Ref(_, t, hir::Mutability::Not) if t == place)
            && crate::steps::lowered::same(
                tcx,
                tcx.instantiate_bound_regions_with_erased(bound).inputs()[position],
                *target
            ),
        "wrong reference to indexed place"
    );
    let retained = matches!((*formal.kind(),*sig.output().kind()),
        (ty::Ref(r,_,_),ty::Ref(t,_,_)) if r == t);
    let mut uses = proof
        .observed
        .events
        .iter()
        .skip(call + 1)
        .filter_map(|event| match &event.action {
            Action::Call {
                path,
                args,
                requires,
                definition,
                ..
            } if *path == callee => Some((args, requires, definition)),
            _ => None,
        });
    let (args, requires, definition) = uses.next().context("method on indexed receiver")?;
    let required = match requires.as_slice() {
        [r] => retained && r.position == position && Some(r.site) == locate(e.span),
        [] => !retained,
        _ => false,
    };
    ensure!(
        uses.next().is_none()
            && definition == &tcx.def_path_str(method)
            && args.len() == sig.inputs().len()
            && args.get(position) == Some(&Input::From(call))
            && required,
        "wrong use of indexed receiver"
    );
    Ok(true)
}

fn check_index<'tcx>(
    tcx: TyCtxt<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    events: &[history::Event],
    expr: &'tcx hir::Expr<'tcx>,
    input: &Input,
    start: usize,
    call: usize,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    let (value, scope) = tail(expr, locate)?;
    ensure!(
        types.expr_ty(expr) == tcx.types.usize && types.expr_ty(value) == tcx.types.usize,
        "wrong subscript operand type"
    );
    let origin = match *input {
        Input::Constant => {
            ensure!(matches!(value.kind, E::Lit(_)), "expected literal index");
            return Ok(());
        }
        Input::Computed(i) | Input::From(i) if i >= start && i < call => match &events[i].action {
            Action::Read {
                source,
                mode: Mode::Copy,
                ..
            }
            | Action::Load { source, .. } => source.token,
            Action::Compute { site, .. } => *site,
            Action::Call { path, .. } => *path,
            _ => bail!("invalid index source"),
        },
        _ => bail!("unordered index input"),
    };
    ensure!(
        scope.start <= origin.start && origin.end <= scope.end,
        "wrong index source"
    );
    Ok(())
}

// A subscript has one receiver and either an index or a range.
// Identify even two occurrences of the same bound by their source spans.
fn subscript<'tcx>(
    tcx: TyCtxt<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    proof: &crate::steps::replay::Proof,
    e: &hir::Expr<'tcx>,
    call: usize,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    let E::Index(base, key, _) = e.kind else {
        bail!("missing subscript")
    };
    let h = &proof.observed;
    let Action::Call {
        args,
        path,
        requires,
        range,
        ..
    } = &h.events[call].action
    else {
        bail!("index without call")
    };
    let [Input::From(receiver), inputs @ ..] = args.as_slice() else {
        bail!("missing indexed value")
    };
    let source = match h.events.get(*receiver).map(|e| &e.action) {
        Some(Action::Read {
            source,
            mode: Mode::Share,
            ..
        }) if matches!(
            types.expr_ty(base).kind(),
            ty::Ref(_, _, hir::Mutability::Not)
        ) =>
        {
            source
        }
        Some(Action::Borrow { source, access, .. })
            if access.kind == crate::steps::words::BorrowKind::Shared
                && match types.expr_ty(base).kind() {
                    ty::Ref(_, _, m) => m.is_mut() && access.through,
                    _ => !access.through,
                } =>
        {
            source
        }
        _ => bail!("wrong index receiver"),
    };
    let object = locate(base.span).context("indexed expression")?;
    ensure!(
        matches!(requires.as_slice(), [r] if r.position == 0 && r.site == object)
            && object.start <= source.token.start
            && source.token.end <= object.end,
        "wrong index operand"
    );
    let check = |expr, input| {
        check_index(
            tcx,
            types,
            &h.events,
            expr,
            input,
            *receiver + 1,
            call,
            locate,
        )
    };
    match (key.kind, inputs, range) {
        (E::Struct(_, fields, hir::StructTailExpr::None), parts, Some(shape))
            if key.span.from_expansion() =>
        {
            let names: &[&str] = match shape {
                SliceRange::Full => &[],
                SliceRange::From => &["start"],
                SliceRange::To => &["end"],
                SliceRange::Between => &["start", "end"],
            };
            ensure!(
                fields.len() == parts.len()
                    && fields
                        .iter()
                        .map(|f| f.ident.name.as_str())
                        .eq(names.iter().copied()),
                "wrong range endpoints"
            );
            for (field, input) in fields.iter().zip(parts) {
                check(field.expr, input)?;
            }
        }
        (_, [position], None) => check(key, position)?,
        _ => bail!("wrong index arguments"),
    }
    let borrowed = indexed_borrow(tcx, types, proof, e, call, locate)?;
    let raw = &proof.loans.instructions;
    // Ask which private pointer the call defined. Its use date
    // belongs to that pointer even across storage ends in the key.
    let defined = raw.points.get(call).context("missing subscript date")?;
    let copied = raw.pointers.iter().any(|pointer| {
        pointer.defined == *defined
            && pointer.slot.is_none()
            && raw
                .elements
                .get(&pointer.local)
                .is_some_and(|&(date, _, span)| {
                    pointer.used == Some(date)
                        && *defined < date
                        && locate(span)
                            .is_some_and(|a| a.start <= object.start && a.end >= path.end)
                })
    });
    ensure!(borrowed != copied, "wrong handling of index result");
    Ok(())
}

fn visit<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    types: &ty::TypeckResults<'tcx>,
    syntax: &Expressions<'tcx>,
    proof: &crate::steps::replay::Proof,
    result: Option<&ReferenceReturn<'_, 'tcx>>,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<Vec<(Site, &'tcx hir::Expr<'tcx>)>> {
    let mut calls = Vec::new();
    let h = &proof.observed;
    let (events, turns) = (h.events.as_slice(), h.turns.as_slice());
    // Visit the HIR in preorder, suppressing exactly the bodies
    // refused by earlier choices. The dispatch of an if with a
    // compound test comes after the choices in its condition.
    let mut choices = BTreeMap::new();
    for t in turns {
        let s = t.fork.extent;
        ensure!(
            choices.insert((s.start, s.end), t).is_none(),
            "duplicate choice"
        );
    }
    let checked = checks::Checks::read(tcx, syntax, proof, locate)?;
    let promoted = constants::account(tcx, file, types, syntax, proof, locate)?;
    let mut inversions = std::collections::HashSet::new();
    let mut mentions = events.iter().filter_map(|e| match e.action {
        Action::Mention {
            source, pattern, ..
        } => Some((source.token, pattern)),
        _ => None,
    });
    let mut suppliers = BTreeMap::new();
    let mut wanted = BTreeMap::new();
    let mut returns = BTreeMap::new();
    let mut loads = BTreeMap::new();
    let mut indexed = BTreeMap::new();
    for (index, event) in events.iter().enumerate() {
        if let Some(s) = event.arm_value {
            ensure!(
                suppliers.insert(s.bounds(), s).is_none(),
                "two receipts for one arm value"
            );
        }
        let span = match &event.action {
            Action::Build { shape, site, .. }
                if matches!(
                    shape.constructor,
                    Constructor::Tuple | Constructor::Struct | Constructor::Variant { .. }
                ) =>
            {
                *site
            }
            Action::Compute { site, .. } => *site,
            Action::Load {
                source,
                index: Some(subscript),
                implicit: false,
                result,
                ..
            } => {
                ensure!(
                    indexed
                        .insert(
                            subscript.brackets.bounds(),
                            (index, source, subscript, result)
                        )
                        .is_none(),
                    "two reads of one slice position"
                );
                continue;
            }
            Action::Load {
                source,
                implicit: false,
                ..
            } => {
                ensure!(
                    loads
                        .insert(source.token.bounds(), (source.token, event.row))
                        .is_none(),
                    "two reads through one star"
                );
                continue;
            }
            Action::Call { path, result, .. } if *result != Kind::UNIT => {
                // Even a call with no loans must wait for its last
                // argument. Complete, if present, has this same date.
                if let Some(previous) = returns.insert(path.bounds(), (*path, event.row, index)) {
                    ensure!(
                        previous == (*path, event.row, index),
                        "wrong call completion"
                    );
                }
                continue;
            }
            Action::Complete { call } => {
                let event_call = h.events.get(*call).context("missing call")?;
                let Action::Call { path, .. } = event_call.action else {
                    bail!("completion without a call")
                };
                ensure!(
                    returns
                        .insert(path.bounds(), (path, event.row, *call))
                        .is_none(),
                    "two returns from one call"
                );
                continue;
            }
            _ => continue,
        };
        ensure!(
            wanted
                .insert((span.start, span.end), (span, event))
                .is_none(),
            "two producers at one expression"
        );
    }
    for &e in &syntax.0 {
        let Some(at) = locate(e.span.source_callsite()) else {
            continue;
        };
        // The inventory is common to the function, but each call,
        // load and producer belongs only to the visits executing it.
        if !super::entered(h, at) {
            continue;
        }
        if e.span.from_expansion() && checked.assertions.contains(&at) {
            let (site, event) = wanted.remove(&at.bounds()).context("missing assertion")?;
            ensure!(
                site == at
                    && event.row == at.last
                    && types.expr_ty(e).is_unit()
                    && matches!(&event.action,Action::Compute{operator:Operator::Assert,kind,args,result,..}
                    if *kind==Kind::Value(crate::steps::words::Ground::Bool) && *result==Kind::UNIT && args.len()==1),
                "wrong assertion or completion"
            );
            continue;
        }
        if let E::Unary(hir::UnOp::Deref, base) = e.kind {
            if let Some(ptr) = locate(base.span) {
                if let Some((_, &(name, row))) = loads.range((ptr.start, 0)..(ptr.end, 0)).next() {
                    let (head, op) = leading(file, at)?;
                    ensure!(
                        op == "*" && name.end <= ptr.end && end_row(file, at, head)? == row,
                        "wrong date of copy through a pointer"
                    );
                    loads.remove(&name.bounds());
                }
            }
        }
        // Rust gives the subscript its own span, from the
        // opening bracket through the closing bracket.
        if let E::Index(base, key, brackets) = e.kind {
            let site = locate(brackets).context("subscript without brackets")?;
            if types.type_dependent_def_id(e.hir_id).is_none() {
                let (id, source, subscript, result) = indexed
                    .remove(&site.bounds())
                    .context("slice position without access")?;
                let ty::Ref(_, slice, _) = *types.expr_ty(base).kind() else {
                    bail!("expected a slice reference")
                };
                let ty::Slice(item) = *slice.kind() else {
                    bail!("expected a slice")
                };
                let E::Path(hir::QPath::Resolved(_, p)) = base.kind else {
                    bail!("unnamed slice")
                };
                let token = locate(
                    p.segments
                        .last()
                        .context("missing pointer name")?
                        .ident
                        .span,
                );
                let kind = crate::steps::lowered::classify(tcx, file, item, e.span)
                    .map_err(|_| anyhow::anyhow!("unknown element type"))?;
                ensure!(
                    site == subscript.brackets
                        && events[id].row == site.last
                        && types.expr_ty(e) == item
                        && token == Some(source.token)
                        && kind == *result
                        && types.expr_ty_adjusted(e) == item,
                    "wrong pointer, type or date at slice access"
                );
                check_index(tcx, types, events, key, &subscript.key, 0, id, locate)?;
            }
            if let Some((path, row, call)) = returns.remove(&site.bounds()) {
                ensure!(
                    path == site
                        && row == site.last
                        && proof.index.is_some()
                        && types.type_dependent_def_id(e.hir_id) == proof.index,
                    "wrong subscript or completion"
                );
                subscript(tcx, types, proof, e, call, locate)?;
            }
        }
        // Find the name in the callee, independently of the grouping
        // recorded for this expression and its list of arguments.
        let callee = match e.kind {
            _ if e.span.from_expansion() => {
                printed::invocation(file, at).ok().map(|(head, _)| head)
            }
            E::Call(f, _) => locate(f.span),
            E::MethodCall(s, ..) => locate(s.ident.span),
            E::Binary(..) | E::AssignOp(..) if types.type_dependent_def_id(e.hir_id).is_some() => {
                let span = match e.kind {
                    E::Binary(op, ..) => op.span,
                    E::AssignOp(op, ..) => op.span,
                    _ => unreachable!(),
                };
                let operator = locate(span).context("unlocated operator")?;
                let &(path, _, action) = returns
                    .get(&operator.bounds())
                    .context("operator without completion")?;
                let def = types
                    .type_dependent_def_id(e.hir_id)
                    .context("missing definition")?;
                ensure!(path == operator, "wrong operator extent");
                let actual = crate::steps::lowered::classify(tcx, file, types.expr_ty(e), e.span)
                    .map_err(|_| anyhow::anyhow!("unknown operator result"))?;
                ensure!(
                    matches!(&events[action].action,
                    Action::Call{definition,args,result,format:None,..} if definition==&tcx.def_path_str(def)
                    && args.len()==2 && *result==actual),
                    "wrong operator result or definition"
                );
                Some(operator)
            }
            _ => None,
        };
        if let Some(head) = callee {
            let mut found = returns
                .range((head.start, 0)..(head.end, 0))
                .filter(|(_, (path, _, _))| path.end <= head.end);
            if let Some((_, &(path, row, call))) = found.next() {
                ensure!(found.next().is_none(), "more than one returning callee");
                if e.span.from_expansion() {
                    ensure!(head == path, "wrong macro head");
                }
                views::check(tcx, file, types, e, &events[call].action, proof, &locate)?;
                ensure!(
                    end_row(file, at, path.start)? == row,
                    "wrong call completion"
                );
                returns.remove(&path.bounds());
            }
            calls.push((head, e));
        }
        if e.span.from_expansion() {
            continue;
        }
        let logical = match e.kind {
            E::Binary(op, ..) if op.node == hir::BinOpKind::And => Some(Logical::And),
            E::Binary(op, ..) if op.node == hir::BinOpKind::Or => Some(Logical::Or),
            _ => None,
        };
        if let E::If(mut test, ..) = e.kind {
            while let E::Unary(hir::UnOp::Not, arg) = test.kind {
                inversions.insert(test.hir_id);
                test = arg;
            }
        }
        if matches!(e.kind, E::If(..) | E::Match(..))
            || logical.is_some() && !checked.both.contains_key(&at)
        {
            if let E::Match(input, [a], hir::MatchSource::Normal) = e.kind {
                let (place, pattern) = mentions.next().context("missing wildcard mention")?;
                let subject = locate(input.span).context("missing mentioned place")?;
                let pat = locate(a.pat.span).context("missing wildcard")?;
                ensure!(
                    matches!(a.pat.kind, hir::PatKind::Wild)
                        && subject.start <= place.start
                        && place.end <= subject.end
                        && pat.start <= pattern.start
                        && pattern.end <= pat.end,
                    "wrong wildcard occurrence"
                );
                continue;
            }
            let t = choices
                .remove(&(at.start, at.end))
                .context("missing written choice")?;
            ensure!(at == t.fork.extent, "incomplete choice");
            if let Some((value, s)) = choice(e, types, t, locate)? {
                // In a function returning a reference a choice can
                // also feed a local. The final read then has its
                // own occurrence, separate from the arm's Write.
                if let Some(result) = result.filter(|_| types.expr_ty(e).is_ref()) {
                    let delivery = events
                        .iter()
                        .find(|e| e.arm_value == Some(s))
                        .context("missing delivery")?;
                    match delivery.action {
                        Action::Return { .. } => returned(result, value, s, proof, locate)?,
                        Action::Write { .. } => (),
                        Action::Save { ref result, .. } if result.is_reference() => (),
                        _ => bail!("wrong reference destination"),
                    }
                }
                ensure!(
                    suppliers.remove(&s.bounds()) == Some(s),
                    "incomplete arm value"
                );
            }
        }
        let boolean = checked
            .both
            .get(&at)
            .copied()
            .or_else(|| logical.map(Operator::Logical))
            .or_else(|| {
                (matches!(e.kind, E::Unary(hir::UnOp::Not, _))
                    && !inversions.contains(&e.hir_id)
                    && !promoted.contains(&e.hir_id))
                .then_some(Operator::Not)
            });
        if let Some(op) = boolean {
            ensure!(
                matches!(wanted.get(&(at.start, at.end)).map(|(_, e)| &e.action), Some(Action::Compute {operator, ..}) if *operator == op)
                    && types.expr_ty(e).is_bool(),
                "missing Boolean operation"
            );
        }
        let Some((claimed, event)) = wanted.remove(&(at.start, at.end)) else {
            continue;
        };
        ensure!(at == claimed, "expression rows");
        let action = &event.action;
        let Action::Build { fields, .. } = action else {
            if let Action::Compute {
                operator: Operator::CopyElement,
                ..
            } = action
            {
                let E::Index(_, _, brackets) = e.kind else {
                    bail!("element without brackets")
                };
                let call = elements::operand(action).context("missing copied address")?;
                ensure!(
                    matches!(events.get(call).map(|e| &e.action),
                    Some(Action::Call {path,..}) if Some(*path)==locate(brackets)),
                    "copy from another subscript"
                );
                continue;
            }
            if let Action::Compute {
                operator: Operator::Literal,
                args,
                kind,
                result,
                ..
            } = action
            {
                ensure!(
                    (promoted.contains(&e.hir_id)
                        || matches!(e.kind, E::Lit(_))
                        || matches!(e.kind, E::Unary(hir::UnOp::Neg, arg) if matches!(arg.kind, E::Lit(_))))
                        && args.as_slice() == [Input::Constant]
                        && kind == result
                        && crate::steps::lowered::classify(tcx, file, types.expr_ty(e), e.span)
                            .as_ref()
                            == Ok(result)
                        && event.row == constants::last_row(file, at, e, locate)?,
                    "missing printed literal"
                );
                continue;
            }
            let last = match e.kind {
                E::Binary(_, _, right) | E::AssignOp(_, _, right) => right,
                E::Unary(hir::UnOp::Neg | hir::UnOp::Not, arg) => arg,
                _ => bail!("calculation without an operator"),
            };
            ensure!(
                locate(last.span.source_callsite()).is_some_and(|s| s.last == event.row),
                "wrong calculation date"
            );
            continue;
        };
        let input = |arg: &hir::Expr<'_>, field: &Field| -> Result<()> {
            ensure!(
                locate(arg.span.source_callsite()) == Some(field.expression),
                "incomplete field expression"
            );
            Ok(())
        };
        match e.kind {
            E::Struct(q, written, hir::StructTailExpr::None) => {
                let ty::Adt(def, _) = *types.expr_ty(e).kind() else {
                    bail!("not a record")
                };
                let variant = def.variant_of_res(types.qpath_res(q, e.hir_id));
                ensure!(
                    fields.len() == variant.fields.len() && written.len() == fields.len(),
                    "wrong field count"
                );
                for (arg, item) in written.iter().zip(fields) {
                    let given = &item.field;
                    let position = types.field_index(arg.hir_id);
                    let declared = variant.fields.get(position).context("unknown field")?;
                    // The compiler resolves the name in NFC. The mark
                    // retains the spelling at the use, including r#.
                    let label = locate(arg.ident.span).context("field outside source")?;
                    let word = fragment(file, label).context("missing field spelling")?;
                    ensure!(
                        declared.name == arg.ident.name
                            && given.index == position.index()
                            && given.label == Some(label)
                            && given.name.as_deref() == Some(word),
                        "wrong field name or position"
                    );
                    input(arg.expr, given)?;
                }
            }
            E::Tup(args) | E::Call(_, args) => {
                ensure!(args.len() == fields.len(), "wrong positional count");
                for (i, (arg, item)) in args.iter().zip(fields).enumerate() {
                    let field = &item.field;
                    ensure!(
                        field.index == i && field.label.is_none() && field.name.is_none(),
                        "wrong positional field"
                    );
                    input(arg, field)?;
                }
            }
            E::Path(_) if fields.is_empty() => (),
            _ => bail!("missing constructor"),
        }
    }
    ensure!(choices.is_empty(), "extra choice");
    ensure!(mentions.next().is_none(), "extra mention");
    ensure!(suppliers.is_empty(), "extra arm value");
    ensure!(indexed.is_empty(), "missing indexed place");
    ensure!(loads.is_empty(), "missing copy through a pointer");
    ensure!(returns.is_empty(), "missing returning call");
    ensure!(wanted.is_empty(), "missing full expression");
    Ok(calls)
}
