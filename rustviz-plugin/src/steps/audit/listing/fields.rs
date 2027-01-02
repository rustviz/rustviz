//! A producer and its consumer can agree on a truncated source
//! expression. Recover written inputs by their HIR occurrences,
//! including the fields for which no separate mark is needed.
mod patterns;
use super::*;
use crate::steps::history::{Action, Constructor, Field, Input, Label, Mode, SliceRange};
pub(super) use patterns::pattern_limit;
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
            crate::steps::expansion::visit_written_calls(e, self);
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

// A format address is generated but its operand is written. Collect
// all selections in the body, including when both histories say zero.
// Do not confuse a compiler tuple field or a construction label with
// a source operation. Nested items and expressions in types have
// their own body owners.
#[derive(Default)]
struct Selections<'tcx> {
    patterns: Vec<patterns::Subject<'tcx>>,
    uses: Vec<&'tcx hir::Expr<'tcx>>,
    private: Vec<&'tcx hir::Expr<'tcx>>,
    declarations: Vec<(&'tcx hir::Pat<'tcx>, Span)>,
    operands: std::collections::HashMap<hir::HirId, (Span, usize)>,
}

impl<'tcx> Visitor<'tcx> for Selections<'tcx> {
    fn visit_local(&mut self, local: &'tcx hir::LetStmt<'tcx>) {
        if !local.pat.span.from_expansion()
            && !matches!(
                local.pat.kind,
                hir::PatKind::Binding(hir::BindingMode(hir::ByRef::No, _), _, _, None)
            )
        {
            self.patterns.push(patterns::Subject {
                pat: local.pat,
                init: local.init,
                entry: None,
            })
        }
        intravisit::walk_local(self, local)
    }
    fn visit_pat(&mut self, pat: &'tcx hir::Pat<'tcx>) {
        if let hir::PatKind::Binding(_, _, ident, _) = pat.kind {
            if !ident.span.from_expansion() {
                self.declarations.push((pat, ident.span));
            }
        }
        intravisit::walk_pat(self, pat);
    }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if !e.span.from_expansion() {
            fn opens<'tcx>(
                subject: &'tcx hir::Expr<'tcx>,
                pats: impl Iterator<Item = &'tcx hir::Pat<'tcx>>,
            ) -> bool {
                match subject.kind {
                    E::AddrOf(hir::BorrowKind::Ref, ..) => true,
                    E::Path(hir::QPath::Resolved(_, p))
                        if matches!(p.res, hir::def::Res::Local(_)) =>
                    {
                        false
                    }
                    E::Call(..) | E::MethodCall(..) | E::Struct(..) | E::Path(..) => {
                        let mut any = false;
                        for p in pats {
                            p.each_binding(|_, _, _, _| any = true)
                        }
                        any
                    }
                    _ => false,
                }
            }
            let mut names = |pat: &'tcx hir::Pat<'tcx>,
                             init: &'tcx hir::Expr<'tcx>,
                             body: &'tcx hir::Expr<'tcx>,
                             conditional| {
                let mut any = false;
                pat.each_binding(|_, _, _, _| any = true);
                if any {
                    self.patterns.push(patterns::Subject {
                        pat,
                        init: Some(init),
                        entry: Some((body, conditional)),
                    })
                }
            };
            match e.kind {
                E::If(test, yes, _) => {
                    if let E::Let(l) = test.kind {
                        if opens(l.init, std::iter::once(l.pat)) {
                            self.private.push(l.init);
                        }
                        names(l.pat, l.init, yes, true)
                    }
                }
                E::Match(input, arms, hir::MatchSource::Normal) => {
                    if opens(input, arms.iter().map(|a| a.pat)) {
                        self.private.push(input);
                    }
                    for a in arms {
                        names(a.pat, input, a.body, false)
                    }
                }
                _ => {}
            }
        }
        if matches!(e.kind, E::Field(..)) && !e.span.from_expansion() {
            self.uses.push(e);
        }
        // Only a direct argument has its own slot in the generated
        // tuple. Recover that slot independently of both accounts.
        if let E::Tup(items) = e.kind {
            if e.span.from_expansion()
                && matches!(
                    e.span.ctxt().outer_expn_data().kind,
                    ExpnKind::Desugaring(rustc_span::DesugaringKind::FormatLiteral {
                        source: true
                    })
                )
            {
                for (index, item) in items.iter().enumerate() {
                    if let E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, input) = item.kind
                    {
                        if item.span.ctxt() == e.span.ctxt() && matches!(input.kind, E::Field(..)) {
                            self.operands
                                .insert(input.hir_id, (e.span.source_callsite(), index));
                        }
                    }
                }
            }
        }
        intravisit::walk_expr(self, e);
    }
    fn visit_ty(&mut self, _: &'tcx hir::Ty<'tcx, hir::AmbigArg>) {}
    fn visit_path(&mut self, _: &hir::Path<'tcx>, _: hir::HirId) {}
}

// Independently enumerate one layer of the product. A tuple
// supplies types in order, with no declaration or visibility gate.
// For a tuple struct the numbered component has both, just like
// any named field. Only the direct formatting exception allows packed.
pub(super) struct Component<'tcx> {
    index: usize,
    name: rustc_span::Symbol,
    id: Option<rustc_hir::def_id::DefId>,
    pub ty: ty::Ty<'tcx>,
}

impl Component<'_> {
    fn spelling(&self, tcx: TyCtxt<'_>) -> String {
        self.id.map_or_else(
            || self.index.to_string(),
            |id| crate::steps::lowered::types::spelling(tcx, id, self.name),
        )
    }
    fn visible(&self, tcx: TyCtxt<'_>, record: &Record) -> bool {
        self.id
            .is_none_or(|id| tcx.visibility(id).is_accessible_from(record.def, tcx))
    }
}

pub(super) fn components<'tcx>(
    tcx: TyCtxt<'tcx>,
    t: ty::Ty<'tcx>,
    packed: bool,
) -> impl DoubleEndedIterator<Item = Component<'tcx>> + ExactSizeIterator {
    layer(tcx, t, packed, None)
}

pub(super) fn layer<'tcx>(
    tcx: TyCtxt<'tcx>,
    t: ty::Ty<'tcx>,
    packed: bool,
    case: Option<usize>,
) -> impl DoubleEndedIterator<Item = Component<'tcx>> + ExactSizeIterator {
    let count = match *t.kind() {
        ty::Adt(d, _) if d.is_enum() => case
            .and_then(|i| d.variants().raw.get(i))
            .map_or(0, |v| v.fields.len()),
        ty::Tuple(parts) => parts.len(),
        ty::Adt(d, _) if d.is_struct() && d.did().is_local() && (packed || !d.repr().packed()) => {
            d.non_enum_variant().fields.len()
        }
        _ => 0,
    };
    (0..count).map(move |index| match *t.kind() {
        ty::Tuple(parts) => Component {
            index,
            name: rustc_span::Symbol::intern(&index.to_string()),
            id: None,
            ty: parts[index],
        },
        ty::Adt(d, args) => {
            let v = case.map_or_else(|| d.non_enum_variant(), |i| &d.variants().raw[i]);
            let m = &v.fields.raw[index];
            Component {
                index,
                name: m.name,
                id: Some(m.did),
                ty: m.ty(tcx, args),
            }
        }
        _ => unreachable!(),
    })
}

// The set of selections, even if independently reconstructed, is
// insufficient. A sibling can be live without a mention or a move
// path. Recover the entire exposed tree from each declaration.
fn families<'tcx>(
    tcx: TyCtxt<'tcx>,
    record: &Record,
    file: &File,
    observed: &Selections<'tcx>,
    locate: &impl Fn(Span) -> Option<Site>,
) -> Result<()> {
    use crate::steps::words::Transfer;
    let f = record.written.as_ref().ok().context("missing program")?;
    let types = tcx.typeck(record.def);
    let mut declarations = BTreeMap::new();
    for &(pat, span) in &observed.declarations {
        let at = locate(span).context("missing binding token")?;
        ensure!(
            declarations.insert(at.start, (at, pat)).is_none(),
            "ambiguous owner"
        );
    }
    let mut refs = BTreeMap::new();
    for &init in &observed.private {
        let at = locate(init.span).context("missing subject")?;
        ensure!(
            refs.insert(at.start, (at, init)).is_none(),
            "ambiguous subject"
        );
    }
    let mut opened = std::collections::HashSet::new();
    for subject in &observed.patterns {
        let Some(init) = subject.base() else { continue };
        let id = match init.kind {
            E::Path(hir::QPath::Resolved(_, p)) => match p.res {
                hir::def::Res::Local(id) => id,
                _ if subject.entry.is_some() => init.hir_id,
                _ => continue,
            },
            _ if subject.entry.is_some() => init.hir_id,
            _ => continue,
        };
        subject.pat.walk_always(|pat| {
            if matches!(
                pat.kind,
                hir::PatKind::Struct(..) | hir::PatKind::TupleStruct(..)
            ) && types.pat_ty(pat).ty_adt_def().is_some_and(|d| d.is_enum())
            {
                pat.each_binding(|_, _, _, _| {
                    opened.insert(id);
                });
            }
        })
    }
    for b in &f.bindings {
        let (id, ty) = if let Some(at) = b.subject {
            let (operand, e) = refs.remove(&at.start).context("missing private subject")?;
            ensure!(
                operand == at && b.declared == at && types.expr_adjustments(e).is_empty(),
                "wrong subject extent"
            );
            match e.kind {
                E::AddrOf(hir::BorrowKind::Ref, m, _) => {
                    let op = file
                        .ungrouped(e)
                        .map_err(|_| anyhow::anyhow!("subject token"))?;
                    ensure!(
                        b.token.start == op.start
                            && fragment(file, b.token) == Some("&")
                            && b.name == "&"
                            && b.ty.is_reference()
                            && b.ty.is_mutable_reference() == m.is_mut()
                            && !b.mutable,
                        "wrong subject reference"
                    );
                }
                E::Call(..) | E::MethodCall(..) | E::Struct(..) | E::Path(..) => {
                    let name = |q: &hir::QPath<'_>| match q {
                        hir::QPath::TypeRelative(_, s) => s.ident,
                        hir::QPath::Resolved(_, p) => p.segments.last().unwrap().ident,
                    };
                    let (id, kind) = match &e.kind {
                        E::Call(c, args) => {
                            let E::Path(q) = &c.kind else {
                                bail!("missing callee")
                            };
                            (name(q), if args.is_empty() { "()" } else { "(…)" })
                        }
                        E::MethodCall(s, _, args, _) => {
                            (s.ident, if args.is_empty() { "()" } else { "(…)" })
                        }
                        E::Struct(q, fields, _) => {
                            (name(q), if fields.is_empty() { "{}" } else { "{…}" })
                        }
                        E::Path(q) => {
                            ensure!(
                                matches!(
                                    types.qpath_res(q, e.hir_id),
                                    hir::def::Res::Def(hir::def::DefKind::Ctor(..), _)
                                ),
                                "missing constructor"
                            );
                            (name(q), "")
                        }
                        _ => unreachable!(),
                    };
                    let word = fragment(file, locate(id.span).context("missing subject name")?)
                        .context("subject name")?;
                    ensure!(
                        b.token == file.final_token(at)
                            && b.name == "()"
                            && b.spelling == format!("{word}{kind}")
                            && !b.ty.is_reference()
                            && b.mutable,
                        "wrong expression for the temporary"
                    );
                }
                _ => bail!("unknown private subject"),
            }
            (e.hir_id, types.expr_ty(e))
        } else {
            let (at, pat) = declarations.remove(&b.token.start).context("no binding")?;
            ensure!(at == b.token, "wrong binding");
            (pat.hir_id, types.pat_ty(pat))
        };
        let mut expected = vec![];
        // Every declaration covers exactly the children of each
        // structurally exposed node. Walk the claimed preorder with
        // the compiler's list of outstanding obligations as a stack.
        let env = ty::TypingEnv::post_analysis(tcx, record.def);
        let t = ty.peel_refs();
        let mut pending = vec![];
        if opened.contains(&id) {
            let d = t
                .ty_adt_def()
                .filter(|d| d.is_enum())
                .context("downcast without an enum")?;
            for (i, v) in d.variants().iter().enumerate() {
                ensure!(i < b.members.len(), "missing case");
                let name = crate::steps::lowered::types::spelling(tcx, v.def_id, v.name);
                expected.push(history::Member {
                    path: vec![i],
                    definition: Some(v.def_id.index.as_u32()),
                    name: name.clone(),
                    visible: false,
                    transfer: None,
                });
                pending.push((t, vec![i], format!("{name}."), true, Some(i)));
            }
        } else {
            pending.push((t, vec![], String::new(), true, None));
        }
        while let Some((parent, path, prefix, visible, case)) = pending.pop() {
            let fields = layer(tcx, parent, false, case);
            ensure!(fields.len() <= b.members.len(), "missing subtree");
            let unary = fields.len() == 1;
            for field in fields.rev() {
                let t = field.ty;
                let props = crate::steps::query::properties(tcx, env, t);
                let transfer = match (props.needs_drop(), props.is_copy()) {
                    (true, false) if props.local_destructor() => Transfer::Destructor,
                    (true, false) => Transfer::MoveWithDrop,
                    (false, true) => Transfer::Copy,
                    (false, false) => Transfer::Move,
                    _ => bail!("Copy with drop glue"),
                };
                let mut route = path.clone();
                route.push(field.index);
                let part = field.spelling(tcx);
                let name = match case {
                    None => format!("{prefix}{part}"),
                    Some(_) => {
                        let tag = prefix.strip_suffix('.').context("case prefix")?;
                        if unary && part == "0" {
                            format!("({tag})")
                        } else {
                            format!("({tag}/{part})")
                        }
                    }
                };
                let allowed = visible && field.visible(tcx, record);
                ensure!(expected.len() < b.members.len(), "missing child");
                expected.push(history::Member {
                    path: route.clone(),
                    definition: field.id.map(|id| id.index.as_u32()),
                    name: name.clone(),
                    visible: allowed,
                    transfer: Some(transfer),
                });
                pending.push((t, route, format!("{name}."), allowed, None));
            }
        }
        expected.sort_by(|a, b| a.path.cmp(&b.path));
        ensure!(expected == b.members, "wrong list of children");
    }
    ensure!(
        declarations.is_empty() && refs.is_empty(),
        "unaccounted declaration"
    );
    Ok(())
}

fn selections(
    tcx: TyCtxt<'_>,
    file: &File,
    record: &Record,
    events: &[crate::steps::history::Event],
    outside: &[Site],
    unstarred: &[usize],
    locate: &impl Fn(Span) -> Option<Site>,
) -> Result<()> {
    let mut observed = Selections::default();
    observed.visit_body(tcx.hir_body_owned_by(record.def));
    families(tcx, record, file, &observed, locate)?;
    let implicit = patterns::verify(tcx, file, record, events, &observed, outside, locate)?;
    ensure!(
        unstarred.iter().all(|id| implicit.contains(id)),
        "missing copy through a pointer"
    );
    // A prefix has exactly one consumer, its immediate containing
    // selection. The outermost expression pays for all these tokens.
    observed.uses.retain(|e| {
        // The excluded spans were recovered from the typed choice on
        // this visit. A written selection in another arm is owed there.
        !locate(e.span)
            .is_some_and(|s| outside.iter().any(|a| a.start <= s.start && s.end <= a.end))
            && !matches!(tcx.parent_hir_node(e.hir_id),
        hir::Node::Expr(hir::Expr{kind:E::Field(child,_),..}) if child.hir_id==e.hir_id)
    });
    use history::BorrowKind;
    use ty::adjustment::{Adjust, Adjustment, AllowTwoPhase, AutoBorrow, AutoBorrowMutability};
    #[derive(PartialEq, Eq)]
    enum Role {
        Value,
        Address(BorrowKind),
        Assignment,
        Update,
    }
    let mut fields = BTreeMap::new();
    let mut updates = BTreeMap::new();
    let mut inputs = BTreeMap::new();
    for (issue, event) in events.iter().enumerate() {
        if let Action::Call {
            path,
            format: Some(_),
            args,
            ..
        } = &event.action
        {
            for (index, arg) in args.iter().enumerate() {
                if let history::Input::From(id) = arg {
                    ensure!(
                        inputs.insert(*id, (*path, index)).is_none(),
                        "repeated format operand"
                    );
                }
            }
        }
        if implicit.contains(&issue) {
            continue;
        }
        ensure!(
            event.action.receiver().is_none(),
            "unexplained implicit selection"
        );
        let (source, field, role) = match &event.action {
            Action::Borrow {
                source,
                field: Some(field),
                access,
                ..
            } => (source, field, Role::Address(access.kind)),
            Action::Read {
                source,
                field: Some(field),
                mode: history::Mode::Share,
                ..
            } => (source, field, Role::Address(BorrowKind::Shared)),
            Action::Load {
                source,
                field: Some(field),
                implicit,
                result,
                ..
            } => {
                ensure!(
                    *result == field.ty && !field.ty.moves(),
                    "wrong selected load"
                );
                if *implicit {
                    updates.insert(issue + 2, (source, field));
                    continue;
                }
                ensure!(event.row == field.token.last, "wrong projected load date");
                (source, field, Role::Value)
            }
            Action::Read {
                source,
                field: Some(field),
                mode,
                ..
            } => {
                if *mode == history::Mode::Update {
                    // A compound update's implicit read must be
                    // consumed by the installation at this same name.
                    updates.insert(issue + 2, (source, field));
                    continue;
                }
                ensure!(
                    matches!(
                        mode,
                        history::Mode::Move | history::Mode::Copy | history::Mode::Discriminant
                    ),
                    "wrong field read"
                );
                (source, field, Role::Value)
            }
            Action::Store {
                target,
                field: Some(field),
                input,
                ..
            }
            | Action::WriteField {
                target,
                field,
                input,
            } => {
                let role = if let Some((p, f)) = updates.remove(&issue) {
                    ensure!(
                        target == p
                            && field == f
                            && matches!(input,history::Input::Computed(k) if *k+1==issue),
                        "split field update"
                    );
                    Role::Update
                } else {
                    Role::Assignment
                };
                (target, field, role)
            }
            _ => continue,
        };
        ensure!(
            fields
                .insert(field.token.start, (issue, source, field, role))
                .is_none(),
            "duplicate selection"
        );
    }
    ensure!(
        updates.is_empty() && fields.len() == observed.uses.len(),
        "wrong count of field selections"
    );
    if fields.is_empty() {
        return Ok(());
    }
    let f = record
        .written
        .as_ref()
        .ok()
        .context("selection outside a drawing")?;
    let types = tcx.typeck(record.def);
    for e in observed.uses {
        let E::Field(_, ident) = e.kind else {
            unreachable!()
        };
        let at = locate(ident.span).context("missing selector")?;
        let (issue, source, field, role) = fields
            .remove(&at.start)
            .context("missing field selection")?;
        let autoref = match types.expr_adjustments(e) {
            [] => None,
            [Adjustment {
                kind: Adjust::Borrow(AutoBorrow::Ref(m)),
                target,
            }] => {
                let k = match m {
                    AutoBorrowMutability::Not => BorrowKind::Shared,
                    AutoBorrowMutability::Mut {
                        allow_two_phase_borrow: AllowTwoPhase::Yes,
                    } => BorrowKind::Reserved,
                    _ => bail!("unexpected field adjustment"),
                };
                ensure!(
                    matches!(*target.kind(), ty::Ref(_, t, mutability)
                    if t == types.expr_ty(e) && mutability.is_mut() == (k == BorrowKind::Reserved)),
                    "adjustment changed field type"
                );
                Some(k)
            }
            _ => bail!("adjusted field"),
        };
        if let Some((span, index)) = observed.operands.get(&e.hir_id) {
            let inv = locate(*span).context("missing invocation")?;
            ensure!(
                role == Role::Address(BorrowKind::Shared)
                    && autoref.is_none()
                    && matches!(
                        inputs.get(&issue), Some((path, pos))
                            if pos == index && inv.start == path.start
                                && path.end <= source.token.start && at.end <= inv.end
                    ),
                "wrong format position for field"
            );
        } else {
            let parent = tcx.parent_hir_node(e.hir_id);
            let expected = match parent {
                hir::Node::Expr(parent) => match parent.kind {
                    E::AddrOf(hir::BorrowKind::Ref, m, x)
                        if !parent.span.from_expansion() && x.hir_id == e.hir_id =>
                    {
                        Role::Address(if m.is_mut() {
                            BorrowKind::Mutable
                        } else {
                            BorrowKind::Shared
                        })
                    }
                    E::MethodCall(_, receiver, ..) if receiver.hir_id == e.hir_id => {
                        autoref.map_or(Role::Value, Role::Address)
                    }
                    E::AddrOf(..) => bail!("invalid field borrow"),
                    E::Assign(lhs, ..) if lhs.hir_id == e.hir_id => Role::Assignment,
                    E::AssignOp(_, lhs, _) if lhs.hir_id == e.hir_id => Role::Update,
                    _ => Role::Value,
                },
                _ => Role::Value,
            };
            ensure!(
                expected == role
                    && (autoref.is_none()
                        || matches!(parent, hir::Node::Expr(hir::Expr {
                        kind: E::MethodCall(_, recv, ..), ..
                    }) if recv.hir_id == e.hir_id))
                    && !inputs.contains_key(&issue)
                    && !f
                        .bindings
                        .get(source.slot)
                        .context("absent owner")?
                        .members
                        .is_empty(),
                "wrong source use of field"
            );
        }
        let mut chain = vec![];
        let mut base = e;
        while let E::Field(parent, member) = base.kind {
            if base.hir_id != e.hir_id {
                ensure!(
                    types.expr_adjustments(base).is_empty(),
                    "adjusted interior field"
                );
            }
            chain.push((base, member));
            base = parent;
        }
        let (place, through) = match (base.kind, types.expr_adjustments(base)) {
            (E::Unary(hir::UnOp::Deref, ptr), []) => {
                ensure!(
                    types.type_dependent_def_id(base.hir_id).is_none()
                        && types.expr_adjustments(ptr).is_empty(),
                    "overloaded star"
                );
                (ptr, true)
            }
            (_, []) => (base, false),
            (
                _,
                [Adjustment {
                    kind: Adjust::Deref(ty::adjustment::DerefAdjustKind::Builtin),
                    ..
                }],
            ) => (base, true),
            _ => bail!("multiple field adjustments"),
        };
        let record_ty = types.expr_ty_adjusted(base);
        let writable = if through {
            let ty::Ref(_, inner, m) = *types.expr_ty(place).kind() else {
                bail!("not a reference")
            };
            ensure!(inner == record_ty, "wrong dereference result");
            m.is_mut()
        } else {
            f.bindings.get(source.slot).context("no owner")?.mutable
        };
        let correct = match &events[issue].action {
            Action::Borrow { access, .. } => {
                access.through == through
                    && (writable || (!through && access.kind == BorrowKind::Shared))
            }
            Action::Read {
                mode: history::Mode::Share,
                ..
            } => through && !writable,
            Action::Read { .. } => !through,
            Action::Load { .. } => through,
            Action::Store { .. } => through && writable,
            Action::WriteField { .. } => !through && writable,
            _ => false,
        };
        ensure!(correct, "wrong selected operation or indirection");
        let E::Path(hir::QPath::Resolved(None, path)) = place.kind else {
            bail!("no field base")
        };
        // The expression span may include parentheses around the
        // owner. Only the sole path segment names the binding.
        let [segment] = path.segments else {
            bail!("qualified local path")
        };
        let hir::def::Res::Local(id) = path.res else {
            bail!("field of a non-local")
        };
        let hir::Node::Pat(hir::Pat {
            kind: hir::PatKind::Binding(_, _, binding, _),
            ..
        }) = tcx.hir_node(id)
        else {
            bail!("missing owner's binding")
        };
        let owner = f.bindings.get(source.slot).context("unknown field owner")?;
        ensure!(
            locate(binding.span) == Some(owner.token)
                && base.span.contains(segment.ident.span)
                && locate(segment.ident.span) == Some(source.token),
            "wrong field base"
        );
        let mut previous = source.token;
        let mut selected = record_ty;
        let mut names = vec![];
        let mut path = vec![];
        let mut sites = vec![];
        let mut last = None;
        for (link, member) in chain.into_iter().rev() {
            let packed = !through
                && link.hir_id == e.hir_id
                && path.is_empty()
                && observed.operands.contains_key(&e.hir_id);
            let component = components(tcx, selected, packed)
                .find(|c| c.name == member.name)
                .context("undeclared member")?;
            let i = component.index;
            selected = component.ty;
            let site = locate(member.span).context("missing selector")?;
            ensure!(
                site.start > previous.end
                    && !member.span.from_expansion()
                    && types.field_index(link.hir_id).index() == i
                    && types.expr_ty(link) == selected
                    && component.visible(tcx, record),
                "field type, access or order"
            );
            path.push(i);
            sites.push(site);
            names.push(fragment(file, site).context("field name")?);
            last = Some(component.id.map(|d| d.index.as_u32()));
            previous = site;
        }
        let index = if owner.members.is_empty() && path.len() == 1 {
            Some(path[0])
        } else {
            owner.members.iter().position(|m| m.path == path)
        };
        ensure!(
            at == field.token
                && field.tokens().eq(sites)
                && field.path == path
                && source.token.end - source.token.start + 1 + field.spelling.len()
                    <= history::Selection::MAX_BYTES
                && names.join(".") == field.spelling
                && index == Some(field.index)
                && last == Some(field.definition)
                && crate::steps::lowered::classify(tcx, file, selected, e.span)
                    .ok()
                    .as_ref()
                    == Some(&field.ty),
            "wrong field identity, spelling or type"
        );
    }
    ensure!(fields.is_empty(), "unspent field selection");
    Ok(())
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
                    key.test == t.fork.test
                        && match &t.trial {
                            Some(trial) => trial.choice == *key && !trial.tests.is_empty(),
                            None => key.arity == t.fork.arms.len() && key.arm == t.arm,
                        }
                }),
            "different control word"
        );
        let (outside, unstarred) = visit(
            tcx,
            file,
            types,
            &syntax,
            &path.value,
            result.as_ref(),
            &locate,
        )?;
        selections(tcx, file, record, &h.events, &outside, &unstarred, &locate)?;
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

struct PointerUse {
    name: Site,
    row: usize,
    end: usize,
    event: usize,
}

// A choice may have a closing parenthesis on a later line than
// its closing brace. Check the complete occurrence before checking
// any dates within it. An implicit else has no body at all.
fn choice<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    e: &'tcx hir::Expr<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    t: &history::Turn,
    loads: &mut BTreeMap<(usize, usize), PointerUse>,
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
    super::super::ranges::verify(tcx, types, e, t)?;
    ensure!(locate(test.span) == Some(fork.test), "incomplete test");
    // Require the decision to consume the read on its own
    // subject. A written star also owes its ordinary date check
    // when we visit the expression itself.
    let pointer = match test.kind {
        E::Unary(hir::UnOp::Deref, base)
            if matches!(fork.arms[0].label, Label::Let { .. } | Label::Case { .. }) =>
        {
            Some((base, true))
        }
        _ if types.expr_ty(test).is_ref() => Some((test, false)),
        _ => None,
    };
    if let Some((ptr, explicit)) = pointer {
        let (id, base) = if matches!(ptr.kind, E::AddrOf(hir::BorrowKind::Ref, ..)) && !explicit {
            let start = file
                .ungrouped(ptr)
                .map_err(|_| anyhow::anyhow!("borrow range"))?
                .start;
            let id = file.range(start, start + 1).context("operator")?;
            ensure!(fragment(file, id) == Some("&"), "subject without borrow");
            (id, fork.test)
        } else {
            let E::Path(hir::QPath::Resolved(None, path)) = ptr.kind else {
                bail!("unnamed subject")
            };
            let [segment] = path.segments else {
                bail!("qualified subject")
            };
            let id = locate(segment.ident.span).context("unlocated pointer")?;
            let base = if explicit {
                locate(ptr.span).context("missing pointer")?
            } else {
                id
            };
            (id, base)
        };
        let use_ = loads
            .get(&id.bounds())
            .context("missing inspection through pointer")?;
        ensure!(
            use_.name == id
                && use_.row == base.last
                && use_.end == base.end
                && t.input == Input::From(use_.event)
                && t.start == use_.event + 1,
            "wrong pointer inspection"
        );
        if !explicit {
            loads.remove(&id.bounds());
        }
    }
    result_source(types, e, selected, locate)
}

fn result_source<'tcx>(
    types: &ty::TypeckResults<'tcx>,
    e: &'tcx hir::Expr<'tcx>,
    selected: Option<&'tcx hir::Expr<'tcx>>,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<Option<(&'tcx hir::Expr<'tcx>, Site)>> {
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
    // Tie the returned read to the selected arm itself. The
    // field reader below checks all components and adjustments,
    // including the permission to obtain an immutable address.
    let (place, selected) = match e.kind {
        E::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, field) => {
            let E::Field(_, name) = field.kind else {
                bail!("missing selection at return")
            };
            let mut base = field;
            while let E::Field(p, _) = base.kind {
                base = p;
            }
            if let E::Unary(hir::UnOp::Deref, p) = base.kind {
                base = p;
            }
            (
                base,
                Some(locate(name.span).context("missing return selector")?),
            )
        }
        _ => (e, None),
    };
    let E::Path(hir::QPath::Resolved(None, path)) = place.kind else {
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
            ref field,
            ref mode,
        } if !mutable
            && matches!(
                (mode, selected.is_some()),
                (history::Mode::Copy, false) | (history::Mode::Share, true)
            )
            && selected == field.as_ref().map(|s| s.token) =>
        {
            (source, receipt)
        }
        Action::Borrow {
            source,
            receipt,
            access,
            field: None,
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
        ensure!(
            !mutable && selected.is_none() && target.slot == slot,
            "wrong binding at return"
        );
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
    proof: &crate::steps::replay::Proof,
    result: Option<&ReferenceReturn<'_, 'tcx>>,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<(Vec<Site>, Vec<usize>)> {
    let h = &proof.observed;
    let (events, turns) = (h.events.as_slice(), h.turns.as_slice());
    // Visit the HIR in preorder, suppressing exactly the bodies
    // refused by earlier choices. Tests cannot have inner choices.
    let mut choices = turns.iter();
    let mut outside = Vec::<Site>::new();
    let mut mentions = events.iter().filter_map(|e| match e.action {
        Action::Mention {
            source, pattern, ..
        } if source.token.end <= pattern.start => Some((source.token, pattern)),
        _ => None,
    });
    let mut suppliers = BTreeMap::new();
    let mut wanted = BTreeMap::new();
    let mut returns = BTreeMap::new();
    let mut loads = BTreeMap::new();
    for (index, event) in events.iter().enumerate() {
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
                field: None,
                implicit: false,
                base_end,
                ..
            } => {
                ensure!(
                    loads
                        .insert(
                            source.occurrence().bounds(),
                            PointerUse {
                                name: source.token,
                                row: event.row,
                                end: *base_end,
                                event: index
                            }
                        )
                        .is_none(),
                    "two reads at one occurrence"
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
        if let E::Unary(hir::UnOp::Deref, base) = e.kind {
            if let Some(ptr) = locate(base.span) {
                if let Some((_, &PointerUse { name, row, end, .. })) =
                    loads.range((ptr.start, 0)..(ptr.end, 0)).next()
                {
                    let (head, op) = leading(file, at)?;
                    ensure!(
                        op == "*"
                            && name.end <= ptr.end
                            && end == ptr.end
                            && end_row(file, at, head)? == row,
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
        if matches!(e.kind, E::If(..) | E::Match(..))
            && !outside
                .iter()
                .any(|s| s.start <= at.start && at.end <= s.end)
        {
            let value = if let E::Match(input, [a], hir::MatchSource::Normal) = e.kind {
                if matches!(a.pat.kind, hir::PatKind::Wild) {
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
                }
                result_source(types, e, Some(a.body), locate)?
            } else {
                let t = choices.next().context("missing written choice")?;
                ensure!(at == t.fork.extent, "incomplete choice");
                for (i, a) in t.fork.arms.iter().enumerate() {
                    if i != t.arm {
                        outside.extend(a.body);
                        if let Label::Case { pattern, .. } | Label::Let { pattern, .. } = a.label {
                            outside.push(pattern);
                        }
                    }
                }
                choice(tcx, file, e, types, t, &mut loads, locate)?
            };
            if let Some((value, s)) = value {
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
    let unstarred = loads.into_values().map(|u| u.event).collect();
    ensure!(returns.is_empty(), "missing returning call");
    ensure!(wanted.is_empty(), "missing full expression");
    Ok((outside, unstarred))
}

// The notice reports the first excess in declaration preorder.
// Keep just an iterator for each pending sibling list. A repeated
// type on two paths costs both times, even if it has no uses.
pub(super) fn over_budget<'tcx>(
    tcx: TyCtxt<'tcx>,
    root: ty::Ty<'tcx>,
    owner: usize,
) -> Option<usize> {
    charged_tree(tcx, root.peel_refs(), owner, false)
}

fn charged_tree<'tcx>(
    tcx: TyCtxt<'tcx>,
    root: ty::Ty<'tcx>,
    owner: usize,
    variants: bool,
) -> Option<usize> {
    use crate::steps::history::Member;
    let width = if variants {
        root.ty_adt_def()?.variants().len()
    } else {
        1
    };
    let mut bytes = 0usize;
    for i in 0..width {
        let mut start = 0;
        if variants {
            let v = &root.ty_adt_def()?.variants().raw[i];
            bytes += owner + Member::OVERHEAD + v.name.as_str().len();
            if bytes > Member::BYTES {
                return Some(bytes);
            }
            start = crate::steps::lowered::types::spelling(tcx, v.def_id, v.name).len() + 1;
        }
        let first = layer(tcx, root, false, variants.then_some(i));
        let unary = first.len() == 1;
        let mut pending = vec![(first, start, variants)];
        while let Some((fields, prefix, tag)) = pending.last_mut() {
            let Some(field) = fields.next() else {
                pending.pop();
                continue;
            };
            bytes += owner + Member::OVERHEAD + *prefix + field.name.as_str().len();
            if bytes > Member::BYTES {
                return Some(bytes);
            }
            let part = field.spelling(tcx);
            let extra = if *tag && !(unary && part == "0") {
                2
            } else {
                0
            };
            let width = *prefix + part.len() + 1 + extra;
            pending.push((layer(tcx, field.ty, false, None), width, false));
        }
    }
    None
}
