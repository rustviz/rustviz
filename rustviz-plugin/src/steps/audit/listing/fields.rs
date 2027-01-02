//! A producer and its consumer can agree on a truncated source
//! expression. Recover written inputs by their HIR occurrences,
//! including the fields for which no separate mark is needed.
use super::*;
use crate::steps::history::{Action, Constructor, Field};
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
            // The invocation can end a loan. Its generated calls
            // have separate compiler witnesses.
            self.0.push(e);
            crate::steps::expansion::visit_written_calls(e, self);
            return;
        }
        if matches!(
            e.kind,
            E::Struct(..)
                | E::Call(..)
                | E::MethodCall(..)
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

// A format address is generated but its operand is written. Collect
// all selections in the body, including when both histories say zero.
// Do not confuse a compiler tuple field or a construction label with
// a source operation. Nested items and expressions in types have
// their own body owners.
#[derive(Default)]
struct Selections<'tcx> {
    uses: Vec<&'tcx hir::Expr<'tcx>>,
    declarations: Vec<(&'tcx hir::Pat<'tcx>, Span)>,
    operands: std::collections::HashMap<hir::HirId, (Span, usize)>,
}

impl<'tcx> Visitor<'tcx> for Selections<'tcx> {
    fn visit_pat(&mut self, pat: &'tcx hir::Pat<'tcx>) {
        if let hir::PatKind::Binding(_, _, ident, _) = pat.kind {
            if !ident.span.from_expansion() {
                self.declarations.push((pat, ident.span));
            }
        }
        intravisit::walk_pat(self, pat);
    }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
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
    let count = match *t.kind() {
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
            let m = &d.non_enum_variant().fields.raw[index];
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
    for b in &f.bindings {
        let (at, pat) = declarations.remove(&b.token.start).context("no binding")?;
        ensure!(at == b.token, "wrong binding");
        let mut expected = vec![];
        // Every declaration covers exactly the children of each
        // structurally exposed node. Walk the claimed preorder with
        // the compiler's list of outstanding obligations as a stack.
        let env = ty::TypingEnv::post_analysis(tcx, record.def);
        let mut pending = vec![(
            types.pat_ty(pat).peel_refs(),
            Vec::new(),
            String::new(),
            true,
        )];
        while let Some((parent, path, prefix, visible)) = pending.pop() {
            let fields = components(tcx, parent, false);
            ensure!(fields.len() <= b.members.len(), "missing subtree");
            for field in fields.rev() {
                let t = field.ty;
                let transfer = match (
                    t.needs_drop(tcx, env),
                    tcx.type_is_copy_modulo_regions(env, t),
                ) {
                    (true, false) => Transfer::MoveWithDrop,
                    (false, true) => Transfer::Copy,
                    (false, false) => Transfer::Move,
                    _ => bail!("Copy with drop glue"),
                };
                let mut route = path.clone();
                route.push(field.index);
                let name = format!("{prefix}{}", field.spelling(tcx));
                let allowed = visible && field.visible(tcx, record);
                ensure!(expected.len() < b.members.len(), "missing child");
                expected.push(history::Member {
                    path: route.clone(),
                    definition: field.id.map(|id| id.index.as_u32()),
                    name: name.clone(),
                    visible: allowed,
                    transfer,
                });
                pending.push((t, route, format!("{name}."), allowed));
            }
        }
        expected.sort_by(|a, b| a.path.cmp(&b.path));
        ensure!(expected == b.members, "wrong list of children");
    }
    ensure!(declarations.is_empty(), "unaccounted declaration");
    Ok(())
}

fn selections(
    tcx: TyCtxt<'_>,
    file: &File,
    record: &Record,
    events: &[crate::steps::history::Event],
    locate: &impl Fn(Span) -> Option<Site>,
) -> Result<()> {
    let mut observed = Selections::default();
    observed.visit_body(tcx.hir_body_owned_by(record.def));
    families(tcx, record, &observed, locate)?;
    // A prefix has exactly one consumer, its immediate containing
    // selection. The outermost expression pays for all these tokens.
    observed.uses.retain(|e| {
        !matches!(tcx.parent_hir_node(e.hir_id),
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
                    matches!(mode, history::Mode::Move | history::Mode::Copy),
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
    let proof = proof
        .single()
        .context("input check needs a straight history")?;
    selections(tcx, file, record, &proof.observed.events, &locate)?;
    let mut wanted = BTreeMap::new();
    let mut returns = BTreeMap::new();
    let mut loads = BTreeMap::new();
    for event in &proof.observed.events {
        let span = match &event.action {
            Action::Build { shape, site, .. } if shape.constructor != Constructor::EmptyVector => {
                *site
            }
            Action::Compute { site, .. } => *site,
            Action::Load {
                source,
                field: None,
                implicit: false,
                ..
            } => {
                ensure!(
                    loads
                        .insert(source.token.start, (source.token, event.row))
                        .is_none(),
                    "two reads through one star"
                );
                continue;
            }
            Action::Complete { call } => {
                let call = proof.observed.events.get(*call).context("missing call")?;
                let Action::Call { path, .. } = call.action else {
                    bail!("completion without a call")
                };
                ensure!(
                    returns.insert(path.start, (path, event.row)).is_none(),
                    "two returns from one call"
                );
                continue;
            }
            _ => continue,
        };
        ensure!(
            wanted
                .insert((span.start, span.end), (span, &event.action))
                .is_none(),
            "two producers at one expression"
        );
    }
    if wanted.is_empty() && returns.is_empty() && loads.is_empty() {
        return Ok(());
    }
    let types = tcx.typeck(record.def);
    let mut syntax = Expressions::default();
    syntax.visit_body(tcx.hir_body_owned_by(record.def));
    for e in syntax.0 {
        let Some(at) = locate(e.span.source_callsite()) else {
            continue;
        };
        if let E::Unary(hir::UnOp::Deref, base) = e.kind {
            if let Some(ptr) = locate(base.span) {
                if let Some((_, &(name, row))) = loads.range(ptr.start..ptr.end).next() {
                    let (head, op) = leading(file, at)?;
                    ensure!(
                        op == "*" && name.end <= ptr.end && end_row(file, at, head)? == row,
                        "wrong date of copy through a pointer"
                    );
                    loads.remove(&name.start);
                }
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
            if let Some((_, &(path, row))) = returns.range(head.start..head.end).next() {
                ensure!(
                    path.end <= head.end && end_row(file, at, path.start)? == row,
                    "wrong call completion"
                );
                returns.remove(&path.start);
            }
        }
        if e.span.from_expansion() {
            continue;
        }
        let Some((claimed, action)) = wanted.remove(&(at.start, at.end)) else {
            continue;
        };
        ensure!(at == claimed, "expression rows");
        let Action::Build { fields, .. } = action else {
            ensure!(
                matches!(
                    e.kind,
                    E::Binary(..) | E::AssignOp(..) | E::Unary(hir::UnOp::Neg, _)
                ),
                "calculation without an operator"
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
    ensure!(loads.is_empty(), "missing copy through a pointer");
    ensure!(returns.is_empty(), "missing returning call");
    ensure!(wanted.is_empty(), "missing full expression");
    Ok(())
}

// The notice reports the first excess in declaration preorder.
// Keep just an iterator for each pending sibling list. A repeated
// type on two paths costs both times, even if it has no uses.
pub(super) fn over_budget<'tcx>(
    tcx: TyCtxt<'tcx>,
    root: ty::Ty<'tcx>,
    owner: usize,
) -> Option<usize> {
    use crate::steps::history::Member;
    let mut pending = vec![(components(tcx, root.peel_refs(), false), 0)];
    let mut bytes = 0usize;
    while let Some((fields, prefix)) = pending.last_mut() {
        let Some(field) = fields.next() else {
            pending.pop();
            continue;
        };
        bytes += owner + Member::OVERHEAD + *prefix + field.name.as_str().len();
        if bytes > Member::BYTES {
            return Some(bytes);
        }
        let width = *prefix + field.spelling(tcx).len() + 1;
        pending.push((components(tcx, field.ty, false), width));
    }
    None
}
