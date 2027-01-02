//! A producer and its consumer can agree on a truncated source
//! expression. Recover written inputs by their HIR occurrences,
//! including the fields for which no separate mark is needed.
use super::*;
use crate::steps::history::{Action, Constructor, Field, Input, Label, Mode, SliceRange};
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    ExprKind as E,
};
use rustc_middle::ty;

#[derive(Default)]
struct Expressions<'tcx>(Vec<&'tcx hir::Expr<'tcx>>, Vec<(Span, Span)>);

impl<'tcx> Visitor<'tcx> for Expressions<'tcx> {
    fn visit_local(&mut self, l: &'tcx hir::LetStmt<'tcx>) {
        if matches!(l.pat.kind, hir::PatKind::Wild) {
            if let Some(e) = l.init.filter(|e| matches!(e.kind, E::Path(_))) {
                self.1.push((l.pat.span, e.span))
            }
        }
        intravisit::walk_local(self, l);
    }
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
            return;
        }
        if let E::Loop(body, _, hir::LoopSource::Loop, _) = e.kind {
            self.0.push(e);
            self.visit_block(body);
            return;
        }
        if let E::Loop(control, _, hir::LoopSource::While, _) = e.kind {
            self.0.push(e);
            if let Some(hir::Expr {
                kind: E::If(test, body, _),
                ..
            }) = control.expr
            {
                self.visit_expr(test);
                self.visit_expr(body);
            }
            return;
        }
        if matches!(
            e.kind,
            E::If(..)
                | E::Match(..)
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
                | E::Unary(hir::UnOp::Neg | hir::UnOp::Deref, _)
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
    for path in proof.iter() {
        let h = &path.value.observed;
        ensure!(
            path.via.len() == h.turns.len()
                && path.via.iter().zip(&h.turns).all(|(key, t)| {
                    key.test == t.fork.test && key.arity == t.fork.arms.len() && key.arm == t.arm
                }),
            "different control word"
        );
        let mut abandoned = None;
        let paid = if let Some(p) = &h.piece {
            let header = syntax
                .0
                .iter()
                .find(|e| matches!(e.kind, E::Loop(..)))
                .and_then(|e| locate(e.span))
                .context("missing loop")?;
            abandoned = p.departure.map(|d| d.site.end..header.end);
            match (p.from, p.to) {
                (None, Some(_)) => 0..header.start,
                (Some(_), Some(_)) => header.start..header.end,
                (Some(_), None) => header.start..usize::MAX,
                _ => bail!("no incident loop"),
            }
        } else {
            0..usize::MAX
        };
        visit(
            tcx,
            file,
            types,
            &syntax,
            |start| paid.contains(&start) && abandoned.as_ref().is_none_or(|r| !r.contains(&start)),
            &path.value,
            result.as_ref(),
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
    let written = if let E::Loop(control, _, hir::LoopSource::While, _) = e.kind {
        let Some(hir::Expr {
            kind: E::If(test, body, Some(_)),
            ..
        }) = control.expr
        else {
            bail!("no while test")
        };
        E::If(test, body, None)
    } else {
        e.kind
    };
    let (test, selected) = match written {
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
    if matches!(e.kind, E::Lit(_)) {
        ensure!(*input == Input::Constant, "wrong literal at return");
        return Ok(());
    }
    let Input::From(k) = input else {
        bail!("missing operand of return")
    };
    let read = events.get(*k).context("missing returned operand")?;
    // Resolve the chosen call by its own name or brackets. Calls
    // inside the receiver and arguments can have the same signature.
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
        E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Mut, target) if mutable => {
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
        } if mutable
            && access.through
            && access.kind == history::BorrowKind::Mutable
            && slot < result.args.len()
            && proof.observed.shared.returned == Some(*k) =>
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
        ensure!(!mutable && target.slot == slot, "wrong binding at return");
        return Ok(());
    }
    ensure!(
        matches!(delivery.action, Action::Enter { slot: p } if p == slot)
            && result.args.get(slot).is_some_and(
                |p| matches!(p.pat.kind,hir::PatKind::Binding(_, binding, _, _) if binding == id)
            ),
        "wrong parameter at return"
    );
    if mutable {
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
    let segment = match parent.kind {
        E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, place) => {
            return Ok(place.hir_id == e.hir_id);
        }
        E::MethodCall(segment, receiver, [], _) if receiver.hir_id == e.hir_id => segment,
        _ => return Ok(false),
    };
    let method = types
        .type_dependent_def_id(parent.hir_id)
        .context("method on slice")?;
    let callee = locate(segment.ident.span).context("slice method token")?;
    let [Adjustment {
        kind: Adjust::Borrow(AutoBorrow::Ref(AutoBorrowMutability::Not)),
        target,
    }] = types.expr_adjustments(e)
    else {
        bail!("wrong adjustment on indexed receiver")
    };
    let trim = Some(method) == proof.str_trim;
    let owner = tcx
        .inherent_impl_of_assoc(method)
        .context("expected inherent method")?;
    ensure!(
        types.expr_ty(e).is_str()
            && matches!(*target.kind(), ty::Ref(_, t, hir::Mutability::Not) if t.is_str())
            && !method.is_local()
            && tcx
                .type_of(owner)
                .instantiate_identity()
                .skip_norm_wip()
                .is_str()
            && (trim || tcx.item_name(method) == rustc_span::sym::len),
        "expected len or trim on a string slice"
    );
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
        [r] => trim && r.position == 0 && Some(r.site) == locate(e.span),
        [] => !trim,
        _ => false,
    };
    ensure!(
        uses.next().is_none()
            && definition == &tcx.def_path_str(method)
            && args.as_slice() == [Input::From(call)]
            && required,
        "wrong use of indexed receiver"
    );
    Ok(true)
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
    let check = |expr: &'tcx hir::Expr<'tcx>, input: &Input| -> Result<()> {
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
            Input::Computed(i) | Input::From(i) if i > *receiver && i < call => {
                match &h.events[i].action {
                    Action::Read {
                        source,
                        mode: Mode::Copy,
                        ..
                    }
                    | Action::Load { source, .. } => source.token,
                    Action::Compute { site, .. } => *site,
                    Action::Call { path, .. } => *path,
                    _ => bail!("invalid index source"),
                }
            }
            _ => bail!("unordered index input"),
        };
        ensure!(
            scope.start <= origin.start && origin.end <= scope.end,
            "wrong index source"
        );
        Ok(())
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
    let copied = raw.elements.values().any(|(date, _, span)| {
        raw.points.get(call + 1) == Some(date)
            && locate(*span).is_some_and(|a| a.start <= object.start && a.end >= path.end)
    });
    ensure!(borrowed != copied, "wrong handling of index result");
    Ok(())
}

fn visit<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    types: &ty::TypeckResults<'tcx>,
    syntax: &Expressions<'tcx>,
    paid: impl Fn(usize) -> bool,
    proof: &crate::steps::replay::Proof,
    result: Option<&ReferenceReturn<'_, 'tcx>>,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    let h = &proof.observed;
    let (events, turns) = (h.events.as_slice(), h.turns.as_slice());
    // Visit the HIR in preorder, suppressing exactly the bodies
    // refused by earlier choices. Tests cannot have inner choices.
    let mut choices = turns.iter();
    let mut outside = Vec::<Site>::new();
    let mut mentions = events
        .iter()
        .skip(h.first())
        .filter_map(|e| match e.action {
            Action::Mention {
                source, pattern, ..
            } if pattern.start > source.token.start => Some((source.token, pattern)),
            _ => None,
        });
    let mut suppliers = BTreeMap::new();
    let mut wanted = BTreeMap::new();
    let mut returns = BTreeMap::new();
    let mut loads = BTreeMap::new();
    for (index, event) in events.iter().enumerate().skip(h.first()) {
        if let Action::Mention {
            source, pattern, ..
        } = event.action
        {
            if pattern.start < source.token.start {
                ensure!(
                    syntax.1.iter().any(
                        |&(p, s)| locate(p) == Some(pattern) && locate(s) == Some(source.token)
                    ),
                    "missing wildcard declaration"
                );
            }
        }
        if let Some(s) = event.arm_value {
            ensure!(
                suppliers.insert(s.bounds(), s).is_none(),
                "two receipts for one arm value"
            );
        }
        let span = match &event.action {
            Action::Build { shape, site, .. } if shape.constructor != Constructor::EmptyVector => {
                *site
            }
            Action::Compute { site, .. } => *site,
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
        if !paid(at.start) {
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
        if let E::Index(_, _, brackets) = e.kind {
            let site = locate(brackets).context("subscript without brackets")?;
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
            _ if e.span.from_expansion() => Some(at),
            E::Call(f, _) => locate(f.span),
            E::MethodCall(s, ..) => locate(s.ident.span),
            _ => None,
        };
        if let Some(head) = callee {
            if let Some((_, &(path, row, _))) = returns.range((head.start, 0)..(head.end, 0)).next()
            {
                ensure!(
                    path.end <= head.end && end_row(file, at, path.start)? == row,
                    "wrong call completion"
                );
                returns.remove(&path.bounds());
            }
        }
        if e.span.from_expansion() {
            continue;
        }
        if matches!(
            e.kind,
            E::If(..) | E::Match(..) | E::Loop(_, _, hir::LoopSource::While, _)
        ) && !outside
            .iter()
            .any(|s| s.start <= at.start && at.end <= s.end)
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
            let t = choices.next().context("missing written choice")?;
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
            for (i, a) in t.fork.arms.iter().enumerate() {
                if i != t.arm {
                    outside.extend(a.body);
                }
            }
        }
        let Some((claimed, event)) = wanted.remove(&(at.start, at.end)) else {
            continue;
        };
        ensure!(at == claimed, "expression rows");
        let Action::Build { fields, .. } = &event.action else {
            let last = match e.kind {
                E::Binary(_, _, right) | E::AssignOp(_, _, right) => right,
                E::Unary(hir::UnOp::Neg, arg) => arg,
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
    ensure!(choices.next().is_none(), "extra choice");
    ensure!(mentions.next().is_none(), "extra mention");
    ensure!(suppliers.is_empty(), "extra arm value");
    ensure!(loads.is_empty(), "missing copy through a pointer");
    ensure!(returns.is_empty(), "missing returning call");
    ensure!(wanted.is_empty(), "missing full expression");
    Ok(())
}
