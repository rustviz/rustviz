//! MIR identities and effects for temporary columns, including places with no column.

use crate::row_space::RowOf;
use super::*;
use rustc_hir::{intravisit, Expr, ExprKind, HirId, Node, StmtKind};
use rustc_middle::middle::region::ScopeData;

/// The owned fields for which the renderer can register a column.
/// The parts of a value, each before its own; `false` when there are more
/// than `MAX_PARTS` (a few nested types can name more than memory holds).
fn member_places<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: Place<'tcx>, out: &mut Vec<Place<'tcx>>) -> bool {
    const MAX_PARTS: usize = 512;
    let ty = place.ty(body, tcx).ty;
    let fields = match *ty.kind() {
        TyKind::Tuple(fields) => fields.iter().collect::<Vec<_>>(),
        TyKind::Adt(def, args) if def.is_struct() && !crate::expr_visitor_utils::ty_is_special_owner(&ty) =>
            def.non_enum_variant().fields.iter().map(|field| crate::portable::field_ty(tcx, body, field, args)).collect(),
        _ => return true,
    };
    fields.into_iter().enumerate().all(|(index, ty)| {
        let field = tcx.mk_place_field(place, index.into(), ty);
        out.push(field);
        out.len() <= MAX_PARTS && member_places(tcx, body, field, out)
    })
}

pub(super) fn synthetic_places<'tcx>(cx: &Cx<'_, 'tcx>, temps: &BTreeMap<Local, TempInfo>,
    borrows: impl Iterator<Item = Place<'tcx>>,
) -> BTreeMap<PlaceId, Place<'tcx>> {
    let args: BTreeSet<_> = cx.body.args_iter().filter(|arg| !cx.names.locals.contains_key(arg)).collect();
    let mut places: Vec<_> = args.iter().copied().map(Place::from).collect();
    places.extend(borrows.filter(|place| args.contains(&place.local) && !place.is_indirect()));
    for temp in temps.values().filter(|temp| temp.has_cells()) {
        let root = Place::from(temp.local);
        places.push(root);
        if temp.extended {
            // (Above the bound the value is one, without parts.)
            let mut members = Vec::new();
            if member_places(cx.tcx, cx.body, root, &mut members) { places.append(&mut members); }
        }
    }
    places.into_iter().map(|place| (PlaceId::new(cx.tcx, place), place)).collect()
}

/// A field without its own move path inherits its nearest tracked parent's
/// shallow initialization. A moved sibling does not move this field.
/// `moved` says whether a move out of a move path can reach the sites:
/// borrowck also counts an inactive variant's payload uninitialized.
pub(super) fn synthetic_cell<'tcx>(tcx: TyCtxt<'tcx>, flow: &mut Flow<'_, '_, 'tcx>,
    place: Place<'tcx>, sites: &[Location], after: bool, moved: &mut dyn FnMut(MovePathIndex) -> bool,
) -> Option<SyntheticCell> {
    let (path, exact) = match flow.md.rev_lookup.find(place.as_ref()) {
        LookupResult::Exact(path) => (path, true),
        LookupResult::Parent(Some(path)) => (path, false),
        LookupResult::Parent(None) => return None,
    };
    let mut state = flow.state(sites, after, path);
    if !exact {
        state.sub_moved.clear();
        state.sub_maybe.clear();
    }
    let ty = place.ty(flow.body, tcx).ty;
    let reference_type = match *ty.kind() {
        TyKind::Ref(_, referent, mutability) => Some(ReferenceType {
            mutable: mutability.is_mut(),
            referent_needs_drop: referent.needs_drop(tcx, TypingEnv::post_analysis(tcx, flow.body.source.def_id())),
        }),
        _ => None,
    };
    let variant_rest = exact.then(|| variant_rest(tcx, flow, place, &state, moved)).flatten();
    let places = |paths: Vec<MovePathIndex>| paths.into_iter()
        .map(|p| PlaceId::new(tcx, flow.md.move_paths[p].place)).collect();
    Some(SyntheticCell {
        init: state.history(),
        reference_type,
        absent: places(state.sub_moved),
        maybe_absent: places(state.sub_maybe),
        lent: Vec::new(),
        may_lend: false,
        holds: BTreeSet::new(),
        live: Default::default(),
        variant_rest,
    })
}

/// Per variant of an enum place: the fields moves reaching here took out
/// of it, and whether any field that needs drop is still left.
fn variant_rest<'tcx>(tcx: TyCtxt<'tcx>, flow: &Flow<'_, '_, 'tcx>, place: Place<'tcx>, state: &InitState,
    moved: &mut dyn FnMut(MovePathIndex) -> bool,
) -> Option<VariantRest> {
    let ty = place.ty(flow.body, tcx).ty;
    let TyKind::Adt(def, args) = *ty.kind() else { return None };
    if !def.is_enum() { return None; }
    let typing_env = TypingEnv::post_analysis(tcx, flow.body.source.def_id());
    let depth = place.projection.len();
    let mut taken = BTreeMap::<rustc_abi::VariantIdx, BTreeSet<usize>>::new();
    for &m in state.sub_moved.iter().chain(&state.sub_maybe) {
        let projection = flow.md.move_paths[m].place.projection;
        let (Some(ProjectionElem::Downcast(_, variant)), Some(ProjectionElem::Field(field, _))) =
            (projection.get(depth), projection.get(depth + 1)) else { continue };
        if projection.len() != depth + 2 || !moved(m) { continue; }
        taken.entry(*variant).or_default().insert(field.index());
    }
    if taken.is_empty() { return None; }
    let mut rest = VariantRest { emptied: false, kept: false };
    for (variant, fields) in taken {
        let left = def.variant(variant).fields.iter().enumerate().any(|(i, field)|
            !fields.contains(&i) && field.ty(tcx, args).needs_drop(tcx, typing_env));
        if left { rest.kept = true; } else { rest.emptied = true; }
    }
    Some(rest)
}

/// Locate the nearest merge feeding this drop through a suffix that cannot
/// change the dropped place or issue a loan. Cross earlier destructors of
/// other locals on their normal edges only.
pub(super) fn shared_cleanup_edges(body: &Body<'_>, place: Place<'_>, drop: Location,
    reaches: impl Fn(BasicBlock, BasicBlock) -> bool,
) -> Vec<(Location, Location)> {
    let mut at = drop;
    let mut seen = BTreeSet::new();
    while seen.insert(at) {
        if let Some(index) = at.statement_index.checked_sub(1) {
            let stmt = &body[at.block].statements[index];
            if crate::facts::legs::preserves_place(&stmt.kind, place.local) {
                at.statement_index = index;
                continue;
            }
            break;
        }
        let mut incoming = crate::facts::graph::incoming(body, at.block).iter().copied()
            .filter(|p| reaches(*p, at.block));
        let Some(first) = incoming.next() else { break };
        if let Some(second) = incoming.next() {
            return [first, second].into_iter().chain(incoming)
                .map(|p| (body.terminator_loc(p), at)).collect();
        }
        if !matches!(body[first].terminator().kind, TerminatorKind::Goto { .. })
            && !matches!(body[first].terminator().kind, TerminatorKind::Drop { place: prior, target, .. }
                if prior.local != place.local && target == at.block)
        {
            break;
        }
        at = body.terminator_loc(first);
    }
    Vec::new()
}

pub(super) fn shared_cleanup<'a, 'tcx>(tcx: TyCtxt<'tcx>, rt: &mut Flow<'_, '_, 'tcx>,
    dropped: Place<'tcx>, places: impl Iterator<Item = (&'a PlaceId, Place<'tcx>)>,
    drops: &[Location], executes: &BTreeSet<BasicBlock>,
    original: impl Fn(Location) -> Location,
) -> Vec<(PlaceId, BTreeMap<SegmentPoint, TempRemainder>)> {
    let mut inputs = BTreeMap::<_, Vec<_>>::new();
    for &drop in drops {
        let edges = shared_cleanup_edges(rt.body, dropped, drop,
            |from, to| executes.contains(&from) && real_successor_blocks(rt.body, from).contains(&to));
        if edges.is_empty() { return Vec::new(); }
        for (from, to) in edges {
            let point = SegmentPoint::Edge { from: original(from), to: original(to) };
            inputs.entry(point).or_default().push(from);
        }
    }
    let env = TypingEnv::post_analysis(tcx, rt.body.source.def_id());
    places.filter_map(|(key, place)| {
        let ty = place.ty(rt.body, tcx).ty;
        if !ty.needs_drop(tcx, env) { return None; }
        let path = rt.md.rev_lookup.find(place.as_ref());
        let legs = inputs.iter().map(|(&point, sites)| {
            let remainder = match path {
                LookupResult::Exact(path) => remainder(tcx, rt, sites, true, path, None),
                LookupResult::Parent(Some(path)) => {
                    let state = rt.state(sites, true, path);
                    let value = match (state.may_init, state.may_uninit) {
                        (false, _) => TempValue::Empty,
                        (true, true) => TempValue::Conditional,
                        (true, false) => TempValue::Whole,
                    };
                    TempRemainder { value, absent: Vec::new(), maybe_absent: Vec::new() }
                }
                LookupResult::Parent(None) => return None,
            };
            Some((point, remainder))
        }).collect::<Option<_>>()?;
        Some((key.clone(), legs))
    }).collect()
}

#[derive(Default)]
struct Expressions<'tcx> {
    at: BTreeMap<Span, Vec<&'tcx Expr<'tcx>>>,
    iterator_scopes: BTreeMap<Span, Option<Span>>,
}

impl<'tcx> intravisit::Visitor<'tcx> for Expressions<'tcx> {
    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        if let ExprKind::Match(_, [arm], rustc_hir::MatchSource::ForLoopDesugar) = expr.kind {
            if matches!(arm.pat.kind, rustc_hir::PatKind::Binding(..)) {
                self.iterator_scopes.entry(arm.pat.span.with_parent(None))
                    .and_modify(|scope| *scope = None).or_insert(Some(expr.span.source_callsite()));
            }
        }
        self.at.entry(expr.span.with_parent(None)).or_default().push(expr);
        intravisit::walk_expr(self, expr);
    }
}

fn extension(cx: &Cx<'_, '_>, scope: rustc_middle::middle::region::Scope) -> Option<TempExtension> {
    let tree = cx.tcx.region_scope_tree(cx.body.source.def_id().expect_local());
    let ScopeData::Remainder(first) = scope.data else { return None };
    let Node::Block(block) = cx.tcx.hir_node(scope.hir_id(tree)?) else { return None };
    let StmtKind::Let(binding) = block.stmts.get(first.index())?.kind else { return None };
    Some(TempExtension {
        initializer: binding.init?.hir_id,
        borrow: None,
        fields: String::new(),
        end: cx.r.line_hi(scope.span(cx.tcx, tree)),
    })
}

pub(super) fn collect<'tcx>(
    cx: &Cx<'_, 'tcx>, rt: &mut Flow<'_, '_, 'tcx>, runtime_sites: impl Fn(Location) -> Vec<Location>,
    conditional_creation: impl Fn(HirId, &[Location]) -> bool,
    mut holders: BTreeMap<Local, Vec<String>>, for_iter: impl Fn(Local) -> bool,
) -> BTreeMap<Local, TempInfo> {
    let body = cx.body;
    let tcx = cx.tcx;
    let mut expressions = Expressions::default();
    if let Some(hir) = tcx.hir_maybe_body_owned_by(body.source.def_id().expect_local()) {
        intravisit::Visitor::visit_expr(&mut expressions, hir.value);
    }
    let env = rustc_middle::ty::TypingEnv::post_analysis(tcx, body.source.def_id());
    let for_results: BTreeSet<_> = body.basic_blocks.iter().filter_map(|block| {
        let term = block.terminator();
        if term.source_info.span.desugaring_kind() != Some(rustc_span::DesugaringKind::ForLoop) { return None; }
        let TerminatorKind::Call { func, destination, .. } = &term.kind else { return None };
        let (def, _) = func.const_fn_def()?;
        tcx.is_lang_item(def, rustc_hir::LangItem::IteratorNext).then(|| destination.as_local()).flatten()
    }).collect();
    // The format macro's outer expression is the call that returns its
    // String (currently through hint::must_use). Identify that expression
    // by expansion identity and its MIR call, not the helper's spelling.
    let format_outputs: BTreeSet<_> = body.basic_blocks.iter().filter_map(|block| {
        let term = block.terminator();
        let TerminatorKind::Call { destination, .. } = term.kind else { return None };
        let span = term.source_info.span.with_parent(None);
        let expansion = span.ctxt().outer_expn();
        if !expansion.expn_data().macro_def_id.is_some_and(|id|
            tcx.is_diagnostic_item(rustc_span::Symbol::intern("format_macro"), id)) { return None; }
        let outer = expressions.at.get(&span).into_iter().flatten().any(|expr|
            !tcx.hir_parent_iter(expr.hir_id).any(|(_, node)| matches!(node, Node::Expr(parent)
                if parent.span.ctxt().outer_expn() == expansion)));
        outer.then(|| destination.as_local()).flatten()
    }).collect();
    // An unnamed macro result that crosses the expansion boundary
    // into a written borrow can own a resource even if the HIR call
    // constructing it is hidden. Check the precise place, expansion
    // and normal destruction in the student's own code. No column
    // is created for the macro's internal operands.
    let mut borrowed_outputs=BTreeSet::new();
    if crate::text_oracle::v2::enabled(){
        let visible_drops=body.basic_blocks.iter().filter_map(|bb|{
            let t=bb.terminator();
            let TerminatorKind::Drop{place,replace:false,..}=t.kind else{return None};
            (!bb.is_cleanup && !t.source_info.span.from_expansion()).then(||place.as_local()).flatten()
        }).collect::<BTreeSet<_>>();
        for bb in body.basic_blocks.iter().filter(|bb|!bb.is_cleanup){
            for stmt in &bb.statements{
                let rustc_middle::mir::StatementKind::Assign(a)=&stmt.kind else{continue};
                let rustc_middle::mir::Rvalue::Ref(_,_,source)=a.1 else{continue};
                let Some(local)=source.as_local() else{continue};
                if !visible_drops.contains(&local){continue}
                let decl=&body.local_decls[local];
                let owner=decl.source_info.span;
                let at=stmt.source_info.span;
                if !at.from_expansion() && !at.is_dummy() && owner.from_expansion() &&
                    owner.ctxt().outer_expn().expn_data().macro_def_id.is_some() &&
                    at.contains(owner.source_callsite()) &&
                    tcx.erase_and_anonymize_regions(decl.ty).needs_drop(tcx,env){
                    borrowed_outputs.insert(local);
                }
            }
        }
    }
    // More than one staging local can have precisely the same span and
    // type. Such locals still have effects, but neither identifies a column.
    let mut declarations = std::collections::HashMap::<_, Vec<Local>>::new();
    for (local, decl) in body.local_decls.iter_enumerated() {
        let span = decl.source_info.span;
        let vec_result = cx.vec_results.get(&span.ctxt().outer_expn()).is_some_and(|(_, place)| place.as_local() == Some(local));
        if local.index() > body.arg_count && !cx.is_user(Place::from(local))
            && (for_iter(local) || for_results.contains(&local) || (!span.from_expansion() || vec_result || format_outputs.contains(&local) || borrowed_outputs.contains(&local)) && !decl.is_user_variable())
            && !tcx.type_is_copy_modulo_regions(env, tcx.erase_and_anonymize_regions(decl.ty))
        {
            let ty = tcx.erase_and_anonymize_regions(decl.ty);
            declarations.entry((decl.source_info.span.with_parent(None), ty)).or_default().push(local);
        }
    }

    let mut temps = BTreeMap::new();
    for (local, decl) in body.local_decls.iter_enumerated() {
        let span = decl.source_info.span.with_parent(None);
        let ty = tcx.erase_and_anonymize_regions(decl.ty);
        let Some(locals) = declarations.get(&(span, ty)) else { continue };
        if !locals.contains(&local) { continue; }
        let expression = if locals.len() == 1 {
            let mut matching = expressions.at.get(&span).into_iter().flatten().filter(|e| {
                tcx.typeck(e.hir_id.owner).expr_ty_opt(e).is_some_and(|expr_ty|
                    tcx.erase_and_anonymize_regions(expr_ty) == ty)
            });
            matching.next().map(|e| e.hir_id).filter(|_| matching.next().is_none())
        } else { None };
        let tree = tcx.region_scope_tree(body.source.def_id().expect_local());
        let lifetime = expression.and_then(|id| tree.temporary_scope(id.local_id).temp_lifetime);
        let scope = lifetime.map(|s| s.span(tcx, tree))
            .or_else(|| expressions.iterator_scopes.get(&span).copied().flatten());
        let extension = lifetime.and_then(|s| extension(cx, s));
        let sm = tcx.sess.source_map();
        let source = if for_iter(local) { span } else { span.source_callsite() };
        let text = sm.span_to_snippet(source).unwrap_or_else(|_| "?".into());
        let what = if for_iter(local) { format!("into_iter({})", text.trim()) } else { text };
        let created_line = sm.end_row_of(source).0;
        let mut held_by = holders.remove(&local).unwrap_or_default();
        held_by.sort();
        held_by.dedup();
        let macro_output = format_outputs.contains(&local) || borrowed_outputs.contains(&local)
            || cx.vec_results.get(&span.ctxt().outer_expn()).is_some_and(|(_, place)| place.as_local() == Some(local));
        temps.insert(local, TempInfo {
            macro_output, local, expression, scope, iterator_binding: for_iter(local).then_some(span), extended: extension.is_some(), extension, conditional: false,
            root_flags: BTreeMap::new(), root_ends: BTreeMap::new(), has_root_drop: false,
            created_at: Vec::new(), moves: Vec::new(), drop_lines: Vec::new(),
            what: shorten_expression(&what), ty: crate::expr_visitor_utils::without_closure_paths(tcx, ty, ty.to_string()), created_line, held_by,
            needs_drop: ty.needs_drop(tcx, env), returned_by: None, returned_by_call: None,
            statement_scope: lifetime.and_then(|s| s.hir_id(tree)).is_some_and(|id| matches!(tcx.hir_node(id), Node::Stmt(_))),
            assign_desugar: lifetime.and_then(|s| s.hir_id(tree)).is_some_and(|id| matches!(tcx.hir_node(id),
                Node::Stmt(rustc_hir::Stmt { kind: rustc_hir::StmtKind::Let(l), .. }) if matches!(l.source, rustc_hir::LocalSource::AssignDesugar))),
        });
    }
    // The callee whose result each local receives from a call's return.
    let mut call_results = BTreeMap::<Local, Vec<(Location, String)>>::new();
    for (bb, block) in body.basic_blocks.iter_enumerated() {
        if let TerminatorKind::Call { destination, func, fn_span, .. } = &block.terminator().kind {
            if let Some(local) = destination.as_local() {
                let loc = body.terminator_loc(bb);
                // (A `for` loop's `into_iter` call has the iterator expression's span:
                // its HIR node is a call inside that expression, not the call itself.)
                let name = match func.const_fn_def() {
                    Some((def, _)) if tcx.lang_items().into_iter_fn() == Some(def) => "into_iter".to_owned(),
                    _ => cx.call_name(*fn_span, func, loc),
                };
                call_results.entry(local).or_default().push((loc, name));
            }
        }
    }
    // What each creating assignment stores: a call's result, stored by the
    // call itself or moved from its destination (a `for` loop's iterator).
    let mut sources = BTreeMap::<Local, Vec<Option<(Location, String)>>>::new();
    let single_call = |local: Local| match call_results.get(&local).map(Vec::as_slice) {
        Some([(loc, name)]) => Some((*loc, name.clone())),
        _ => None,
    };

    // MoveData also contains synthetic StorageDead moves. Only MIR operands transfer values.
    struct Moves<'tcx>(Vec<Place<'tcx>>);
    impl<'tcx> rustc_middle::mir::visit::Visitor<'tcx> for Moves<'tcx> {
        fn visit_operand(&mut self, operand: &Operand<'tcx>, _: Location) {
            if let Operand::Move(p) = operand { self.0.push(*p); }
        }
    }
    use rustc_middle::mir::visit::Visitor;
    let mut borrows = BTreeMap::<Local, Vec<(HirId, String)>>::new();
    for (bb, block) in body.basic_blocks.iter_enumerated() {
        if block.is_cleanup || runtime_sites(bb.start_location()).is_empty() { continue; }
        for i in 0..=block.statements.len() {
            let at = Location { block: bb, statement_index: i };
            let mut moves = Moves(Vec::new());
            let assignment = if let Some(stmt) = block.statements.get(i) {
                moves.visit_statement(stmt, at);
                let StatementKind::Assign(a) = &stmt.kind else { continue };
                if let Some(t) = a.0.as_local().and_then(|l| temps.get_mut(&l)) {
                    t.created_at.push(at);
                    let source = match &a.1 {
                        Rvalue::Use(Operand::Move(p)) => p.as_local().and_then(single_call),
                        _ => None,
                    };
                    sources.entry(t.local).or_default().push(source);
                }
                if let Rvalue::Ref(_, kind, p) = a.1 {
                    if matches!(kind, BorrowKind::Fake(_)) || !temps.get(&p.local).is_some_and(|t| t.extended) { continue; }
                    // The source borrow anchors the drawing. The MIR operand identifies the lender.
                    for e in expressions.at.get(&stmt.source_info.span.with_parent(None)).into_iter().flatten() {
                        let anchor = if matches!(e.kind, ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, ..)) {
                            Some(e.hir_id)
                        } else if temps[&p.local].expression == Some(e.hir_id) {
                            // The outer & pictures an overloaded index's receiver borrow.
                            let mut parents = tcx.hir_parent_iter(e.hir_id);
                            match (parents.next(), parents.next()) {
                                (Some((id, Node::Expr(index))), Some((_, Node::Expr(addr))))
                                    if matches!(index.kind, ExprKind::Index(base, ..) if base.hir_id == e.hir_id)
                                        && matches!(addr.kind, ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, _, part) if part.hir_id == id) => Some(addr.hir_id),
                                _ => None,
                            }
                        } else { None };
                        if let Some(id) = anchor {
                            let fields = if p.projection.iter().all(|s| matches!(s, ProjectionElem::Field(..))) {
                                cx.names.name_in_temp(body, p, String::new())
                            } else { String::new() };
                            let anchor = (id, fields);
                            let candidates = borrows.entry(p.local).or_default();
                            if !candidates.contains(&anchor) { candidates.push(anchor); }
                        }
                    }
                }
                Some(&**a)
            } else {
                if let TerminatorKind::Call { destination, target: Some(_), func, fn_span, .. } = &block.terminator().kind {
                    if let Some(t) = destination.as_local().and_then(|l| temps.get_mut(&l)) {
                        let call_loc = body.terminator_loc(bb);
                        t.created_at.push(call_loc);
                        sources.entry(t.local).or_default().push(Some((call_loc, cx.call_name(*fn_span, func, at))));
                    }
                }
                moves.visit_terminator(block.terminator(), at);
                None
            };
            for p in moves.0 {
                let Some(t) = temps.get_mut(&p.local) else { continue };
                let transfer = assignment.and_then(|(lhs, rv)| match rv {
                    Rvalue::Use(Operand::Move(_)) => Some(*lhs),
                    Rvalue::Aggregate(kind, ops) => {
                        let (field, _) = ops.iter_enumerated().find(|(_, op)| matches!(op, Operand::Move(src) if *src == p))?;
                        crate::facts::direct_holders::operand_place(tcx, body, *lhs, kind, field)
                    }
                    _ => None,
                });
                // (Named as `Fact::Move` names a destination: a user place, or the call.)
                let to = match assignment {
                    Some((lhs, Rvalue::Use(Operand::Move(_)))) => cx.name(*lhs),
                    Some(_) => None,
                    None => match &block.terminator().kind {
                        TerminatorKind::Call { func, fn_span, args, .. }
                            if args.iter().any(|arg| matches!(arg.node, Operand::Move(src) if src == p)) =>
                            Some(format!("{}()", cx.call_name(*fn_span, func, at))),
                        _ => None,
                    },
                };
                if tcx.type_is_copy_modulo_regions(env, tcx.erase_and_anonymize_regions(p.ty(body, tcx).ty)) { continue; }
                let LookupResult::Exact(root) = rt.md.rev_lookup.find(Place::from(p.local).as_ref()) else { continue };
                let sites = runtime_sites(at);
                let after = remainder(tcx, rt, &sites, true, root, Some(p)).value;
                let mut enclosing = Vec::new();
                for depth in 1..p.projection.len() {
                    let prefix = &p.projection[..depth];
                    if !matches!(prefix.last(), Some(ProjectionElem::Field(..) | ProjectionElem::ConstantIndex { .. })) { continue; }
                    let field = Place { local: p.local, projection: tcx.mk_place_elems(prefix) };
                    if let LookupResult::Exact(path) = rt.md.rev_lookup.find(field.as_ref()) {
                        enclosing.push((PlaceId::new(tcx, field), remainder(tcx, rt, &sites, true, path, Some(p)).value));
                    }
                }
                t.moves.push(TempMove {
                    field: p.projection.iter().all(|step| matches!(step, ProjectionElem::Field(..)))
                        .then(|| cx.names.name_in_temp(body, p, String::new())),
                    at, from: PlaceId::new(tcx, p), into: transfer.map(|p| PlaceId::new(tcx, p)), after, to, enclosing,
                });
            }
        }
    }
    for (local, borrows) in borrows {
        let [(id, fields)] = borrows.as_slice() else { continue };
        if let Some(ext) = temps.get_mut(&local).and_then(|t| t.extension.as_mut()) {
            ext.borrow = Some(*id);
            ext.fields = fields.clone();
        }
    }
    for temp in temps.values_mut() {
        if let Some(ext) = &temp.extension {
            temp.conditional = conditional_creation(ext.initializer, &temp.created_at);
        }
        let stored = sources.remove(&temp.local).unwrap_or_default();
        let first = stored.first().and_then(|s| s.as_ref());
        if let Some((first_loc, first_name)) = first {
            if stored.iter().skip(1).all(|other| other.as_ref().is_some_and(|(_, name)| name == first_name)) {
                temp.returned_by = Some(first_name.clone());
                temp.returned_by_call = Some(*first_loc);
            }
        }
    }
    temps.retain(|_, t| !t.created_at.is_empty() || !t.moves.is_empty());
    temps
}

/// A downcast move selects its active variant. Untracked siblings inherit the parent's init bit.
pub(super) fn has_glue<'tcx>(
    tcx: TyCtxt<'tcx>, rt: &mut Flow<'_, '_, 'tcx>, sites: &[Location], after: bool,
    place: Place<'tcx>, moved: Option<Place<'tcx>>,
) -> bool {
    let body = rt.body;
    let ty = place.ty(body, tcx).ty;
    let env = rustc_middle::ty::TypingEnv::post_analysis(tcx, body.source.def_id());
    if !ty.needs_drop(tcx, env) { return false; }
    let LookupResult::Exact(path) = rt.md.rev_lookup.find(place.as_ref()) else { return true };
    let state = rt.state(sites, after, path);
    if !state.may_init { return false; }
    if state.sub_moved.is_empty() && state.sub_maybe.is_empty() { return true; }
    match *ty.kind() {
        TyKind::Tuple(fields) => fields.iter().enumerate().any(|(i, ty)|
            has_glue(tcx, rt, sites, after, tcx.mk_place_field(place, i.into(), ty), moved)),
        TyKind::Adt(def, args) if !def.has_dtor(tcx) && !def.is_box() && !def.is_union() => {
            let active = moved.and_then(|p| p.projection.strip_prefix(&place.projection[..]))
                .and_then(|tail| match tail.first() {
                    Some(ProjectionElem::Downcast(_, v)) => Some(*v),
                    _ => None,
                }).or_else(|| def.is_enum().then(|| def.variants().indices().find(|&v| {
                    let down = tcx.mk_place_downcast(place, def, v);
                    let LookupResult::Exact(path) = rt.md.rev_lookup.find(down.as_ref()) else { return false };
                    let st = rt.state(sites, after, path);
                    st.may_init && !st.may_uninit
                })).flatten());
            def.variants().iter_enumerated().filter(|(v, _)| active.is_none_or(|a| a == *v)).any(|(v, variant)| {
                let base = if def.is_enum() { tcx.mk_place_downcast(place, def, v) } else { place };
                variant.fields.iter_enumerated().any(|(i, f)|
                    has_glue(tcx, rt, sites, after, tcx.mk_place_field(base, i, crate::portable::field_ty(tcx, rt.body, f, args)), moved))
            })
        }
        TyKind::Array(_, n) => {
            let mut parts = BTreeSet::new();
            let mut next = rt.md.move_paths[path].first_child;
            while let Some(i) = next {
                let child = &rt.md.move_paths[i];
                next = child.next_sibling;
                let Some(ProjectionElem::ConstantIndex { offset, from_end: false, .. }) = child.place.projection.last() else { return true };
                parts.insert(*offset);
                if has_glue(tcx, rt, sites, after, child.place, moved) { return true; }
            }
            n.try_to_target_usize(tcx) != Some(parts.len() as u64)
        }
        // A Box can still free its allocation.
        _ => true,
    }
}

/// A source expression for a note, whole: its whitespace collapsed, and
/// when it is long, its callee with the arguments elided (`f(…)`), never
/// cut inside a token or a string literal.
fn shorten_expression(text: &str) -> String {
    let text = crate::utils::one_line(&text).replace(" .", ".").replace("( ", "(").replace(" )", ")");
    if text.chars().count() <= 60 { return text; }
    match text.find('(') {
        Some(open) if text[..open].chars().count() <= 55
            && text[..open].chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '.')) => format!("{}(…)", &text[..open]),
        _ => format!("{}…", text.chars().take(57).collect::<String>()),
    }
}

pub(super) fn remainder<'tcx>(
    tcx: TyCtxt<'tcx>, rt: &mut Flow<'_, '_, 'tcx>, sites: &[Location], after: bool,
    path: MovePathIndex, moved: Option<Place<'tcx>>,
) -> TempRemainder {
    let state = rt.state(sites, after, path);
    let place = rt.md.move_paths[path].place;
    let value = if !state.may_init || !has_glue(tcx, rt, sites, after, place, moved) {
        TempValue::Empty
    } else if state.may_uninit {
        TempValue::Conditional
    } else if state.sub_moved.is_empty() && state.sub_maybe.is_empty() {
        TempValue::Whole
    } else {
        TempValue::Remaining
    };
    let places = |paths: Vec<MovePathIndex>| paths.into_iter()
        .map(|p| PlaceId::new(tcx, rt.md.move_paths[p].place)).collect();
    TempRemainder { value, absent: places(state.sub_moved), maybe_absent: places(state.sub_maybe) }
}

/// Read a destructor on its particular exit, cleanup or normal CFG inputs.
pub(super) fn drop_event<'tcx>(
    cx: &Cx<'_, 'tcx>, rt: &mut Flow<'_, '_, 'tcx>, temp: &mut TempInfo,
    loc: Location, place: Place<'tcx>, sites: &[Location], after: bool,
    exit: Option<(Span, Location, Option<Location>)>, route: DropRoute, flag: bool,
    scope_end: bool,

) -> Option<(usize, Ev)> {
    let LookupResult::Exact(path) = rt.md.rev_lookup.find(place.as_ref()) else { return None };
    let mut remainder = remainder(cx.tcx, rt, sites, after, path, None);
    // Variant refinement marks inactive payloads uninitialized without
    // moving them (including enum fields inside a struct/tuple temporary).
    // Keep only absences with a reaching move on this edge.
    let has_downcast = remainder.absent.iter().chain(&remainder.maybe_absent)
        .any(|p| p.projection.iter().any(|e| matches!(e, EndProjection::Downcast(_))));
    if (place.ty(cx.body, cx.tcx).ty.ty_adt_def().is_some_and(|d| d.is_enum()) || has_downcast)
        && (!remainder.absent.is_empty() || !remainder.maybe_absent.is_empty()) {
        let moved: BTreeSet<_> = sites.iter().flat_map(|&at|
            rt.causes(at, after).moved
        ).map(|p| PlaceId::new(cx.tcx, rt.md.move_paths[p].place)).collect();
        remainder.absent.retain(|p| moved.contains(p));
        remainder.maybe_absent.retain(|p| moved.contains(p));
        if remainder.value == TempValue::Remaining && remainder.absent.is_empty() && remainder.maybe_absent.is_empty() {
            remainder.value = TempValue::Whole;
        }
    }
    let occurrence = Occurrence { at: loc, exit: exit.map(|(_, at, _)| at), successor: exit.and_then(|e| e.2) };
    if scope_end && temp.extended && place.projection.is_empty() {
        let site = exit.map(|e| e.0.with_parent(None));
        temp.root_ends.entry(site).or_default().insert(occurrence, remainder.value);
    }
    if remainder.value == TempValue::Empty { return None; }
    let iterator_rest = iterator_remainder(cx, rt, temp, place, sites, after);
    temp.has_root_drop |= place.projection.is_empty() && route != DropRoute::Unwind;
    let (mut row, mut ev) = cx.place_ev(exit.map_or(loc, |(_, at, _)| at), place, Fact::TempDrop {
        what: temp.what.clone(), created_line: temp.created_line, extended: temp.extended,
        early_exit: exit.filter(|_| route != DropRoute::Unwind).map(|(site, _, _)| cx.r.line_lo(site)),
        place: PlaceId::new(cx.tcx, place), remainder, flag, iterator_rest,
    });
    ev.occurrence = occurrence;
    ev.order = cx.rows.order(loc);
    ev.drop_route = route;
    if place.projection.is_empty() {
        let site = exit.map(|e| e.0.with_parent(None));
        temp.root_flags.entry(site).and_modify(|guarded| *guarded &= flag).or_insert(flag);
    }
    if let Some((site, at, _)) = exit {
        row = cx.r.line_lo(site);
        ev.display_location = at;
        ev.col = cx.rows.col.get(&at).copied().unwrap_or(0);
        ev.arm = cx.rows.arm_of(at);
    }
    if route != DropRoute::Unwind { temp.drop_lines.push(row); }
    Some((row, ev))
}

/// The still initialized, drop-bearing fields of the active Some payload
/// returned by a lowered for-loop's next call. Inspect the runtime move
/// paths at this destructor, not the pattern's spelling.
fn iterator_remainder<'tcx>(cx: &Cx<'_, 'tcx>, rt: &mut Flow<'_, '_, 'tcx>,
    temp: &TempInfo, place: Place<'tcx>, sites: &[Location], after: bool,
) -> Option<Vec<String>> {
    if !place.projection.is_empty() || temp.created_at.is_empty() { return None; }
    if !temp.created_at.iter().all(|at| {
        let term = cx.body[at.block].terminator();
        term.source_info.span.desugaring_kind() == Some(rustc_span::DesugaringKind::ForLoop)
            && matches!(&term.kind, TerminatorKind::Call { func, destination, .. }
                if *destination == place && func.const_fn_def().is_some_and(|(id, _)|
                    cx.tcx.is_lang_item(id, rustc_hir::LangItem::IteratorNext)))
    }) { return None; }
    let tcx = cx.tcx;
    let TyKind::Adt(option, args) = *place.ty(cx.body, tcx).ty.kind() else { return None };
    if !tcx.is_lang_item(option.did(), rustc_hir::LangItem::Option) { return None; }
    let (index, variant) = option.variants().iter_enumerated()
        .find(|(_, v)| tcx.is_lang_item(v.def_id, rustc_hir::LangItem::OptionSome))?;
    let ty = crate::portable::field_ty(tcx, cx.body, &variant.fields[rustc_abi::FieldIdx::from_usize(0)], args);
    let payload = tcx.mk_place_field(tcx.mk_place_downcast(place, option, index), 0usize.into(), ty);
    let fields: Vec<_> = match *ty.kind() {
        TyKind::Tuple(fields) => fields.iter().enumerate().map(|(i, ty)| (i.to_string(), ty)).collect(),
        TyKind::Adt(def, args) if def.is_struct() && !def.has_dtor(tcx)
            && !crate::expr_visitor_utils::ty_is_special_owner(&ty) =>
            def.non_enum_variant().fields.iter().map(|f| (f.name.to_string(), crate::portable::field_ty(tcx, cx.body, f, args))).collect(),
        _ => return None,
    };
    let mut left = Vec::new();
    for (i, (name, ty)) in fields.into_iter().enumerate() {
        if !ty.needs_drop(tcx, rt.body.typing_env(tcx)) { continue; }
        let field = tcx.mk_place_field(payload, i.into(), ty);
        let (path, exact) = match rt.md.rev_lookup.find(field.as_ref()) {
            LookupResult::Exact(path) => (path, true),
            LookupResult::Parent(Some(path)) => (path, false),
            _ => return None,
        };
        let state = rt.state(sites, after, path);
        if !state.may_init { continue; }
        if state.may_uninit || exact && (!state.sub_moved.is_empty() || !state.sub_maybe.is_empty()) { return None; }
        left.push(format!(".{name}"));
    }
    (!left.is_empty()).then_some(left)
}

/// F3 (cn2): one part of an operand moved into a temporary aggregate
/// (`match (s, u) { (p, (x, _)) => .. }`, `let (a, (b, _)) = (m, n)`): the
/// bindings that take exactly this part on a path that runs, or, where no
/// binding takes it or anything around it, the aggregate's drop that
/// disposes of it with the temporary. From MIR: the aggregate's assignment,
/// the bindings' moves out of its fields (`x = move (_t.1.0)`), the blocks
/// that run (an or-pattern's alternative after an irrefutable one never
/// does) and the temporary's drop.
#[derive(Clone, Debug)]
pub(crate) struct ComponentDest {
    /// The operand's move into the aggregate.
    pub at: Location,
    /// The operand's column and this part's (`u`, `u.0`).
    pub source: String,
    pub part: String,
    /// The aggregate as written (`(s, u)`) and whether it is a tuple.
    pub what: String,
    pub tuple: bool,
    /// The bindings that take this part, at runtime.
    pub dests: Vec<String>,
    /// A binding takes a part inside this one (not it whole).
    pub through_part: bool,
    /// No binding takes it, an ancestor or a part of it: the row where it
    /// is dropped with the temporary (only for a part with drop glue).
    pub residue_line: Option<usize>,
    /// A binding takes a part around this one (`y` takes `a` on another
    /// alternative): where this part goes depends on the path.
    pub around: bool,
}

pub(crate) fn component_dests<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts) -> Vec<ComponentDest> {
    let running = crate::facts::draw_model::running_blocks(tcx, body);
    let sm = tcx.sess.source_map();
    let user = |l: Local| facts.bindings.locals.get(&l);
    // Every binding's move or copy out of a field path of a temporary, at
    // runtime. A path into an enum temporary's payload starts with its
    // variant (`((tmp as Some).0).a` for `Some(Pair { a, .. }) = Some(p)`).
    let mut takes: Vec<(Local, Option<rustc_abi::VariantIdx>, Vec<rustc_abi::FieldIdx>, String)> = Vec::new();
    for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(bb, d)| !d.is_cleanup && running.contains(bb)) {
        let _ = bb;
        for st in &data.statements {
            let StatementKind::Assign(asg) = &st.kind else { continue };
            // (A `ref` binding's borrow of a field counts too: the part
            // isn't left unbound, only not moved.)
            let (lhs, Rvalue::Use(Operand::Move(q) | Operand::Copy(q)) | Rvalue::Ref(_, _, q)) = &**asg else { continue };
            let Some(name) = lhs.as_local().and_then(user) else { continue };
            let name = if matches!(asg.1, Rvalue::Ref(..)) { format!("&{name}") } else { name.clone() };
            if user(q.local).is_some() || q.projection.is_empty() { continue; }
            let (variant, fields) = match q.projection.as_slice() {
                [ProjectionElem::Downcast(_, v), rest @ ..] => (Some(*v), rest),
                all => (None, all),
            };
            let Some(path) = fields.iter().map(|e| match e { ProjectionElem::Field(f, _) => Some(*f), _ => None }).collect::<Option<Vec<_>>>() else { continue };
            takes.push((q.local, variant, path, name));
        }
    }
    let mut out = Vec::new();
    for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(bb, d)| !d.is_cleanup && running.contains(bb)) {
        for (i, st) in data.statements.iter().enumerate() {
            let StatementKind::Assign(asg) = &st.kind else { continue };
            let (lhs, Rvalue::Aggregate(kind, ops)) = &**asg else { continue };
            let Some(tmp) = lhs.as_local().filter(|l| user(*l).is_none()) else { continue };
            let tuple = matches!(**kind, rustc_middle::mir::AggregateKind::Tuple);
            if !tuple && !matches!(**kind, rustc_middle::mir::AggregateKind::Adt(..)) { continue; }
            // The variant an enum aggregate builds: the takes out of its payload.
            let variant = match **kind {
                rustc_middle::mir::AggregateKind::Adt(def, v, ..) if tcx.adt_def(def).is_enum() => Some(v),
                _ => None,
            };
            let takes: Vec<(Local, &Vec<rustc_abi::FieldIdx>, &String)> = takes.iter()
                .filter(|(l, v, ..)| *l == tmp && *v == variant).map(|(l, _, p, b)| (*l, p, b)).collect();
            let temp = facts.temps.iter().find(|t| t.local == tmp);
            let what = temp.map(|t| t.what.clone()).unwrap_or_else(|| sm.span_to_snippet(st.source_info.span).unwrap_or_default());
            let residue_line = temp.and_then(|t| t.drop_lines.first().copied());
            for (field, op) in ops.iter_enumerated() {
                let Operand::Move(operand) = op else { continue };
                if !operand.projection.is_empty() { continue; }
                // (The operand is staged in a temporary first, `_5 = move u;
                // _3 = (move _4, move _5)`: the user's place and its move.)
                let staged = (user(operand.local).is_none()).then(|| data.statements[..i].iter().enumerate().rev().find_map(|(j, st)| match &st.kind {
                    StatementKind::Assign(a) if a.0.as_local() == Some(operand.local) => match &a.1 {
                        Rvalue::Use(Operand::Move(x)) if x.projection.is_empty() && user(x.local).is_some() => Some((*x, j)),
                        _ => None,
                    },
                    _ => None,
                })).flatten();
                let (src, at) = match staged { Some((x, j)) => (x, j), None => (*operand, i) };
                let Some(root) = user(src.local) else { continue };
                // The operand and its parts, by type (the columns `u.0`, `u.1`).
                let mut parts: Vec<(Vec<rustc_abi::FieldIdx>, String)> = vec![(vec![field], root.clone())];
                let mut glue: Vec<bool> = Vec::new();
                let mut k = 0;
                while k < parts.len() {
                    let (path, name) = parts[k].clone();
                    let place = path[1..].iter().fold(Place::from(src.local), |p, f| {
                        let ty = p.ty(body, tcx).ty;
                        let fty = match ty.kind() {
                            TyKind::Tuple(fs) => fs[f.index()],
                            TyKind::Adt(def, args) if def.is_struct() => crate::portable::field_ty(tcx, body, &def.non_enum_variant().fields[*f], args),
                            _ => ty,
                        };
                        tcx.mk_place_field(p, *f, fty)
                    });
                    let ty = place.ty(body, tcx).ty;
                    glue.push(ty.needs_drop(tcx, body.typing_env(tcx)));
                    let fields: Vec<String> = match ty.kind() {
                        TyKind::Tuple(fs) => (0..fs.len()).map(|i| i.to_string()).collect(),
                        TyKind::Adt(def, _) if def.is_struct() && !crate::expr_visitor_utils::ty_is_special_owner(&ty) =>
                            def.non_enum_variant().fields.iter().map(|f| f.name.to_string()).collect(),
                        _ => Vec::new(),
                    };
                    for (j, f) in fields.into_iter().enumerate() {
                        let mut sub = path.clone();
                        sub.push(rustc_abi::FieldIdx::from_usize(j));
                        parts.push((sub, format!("{name}.{f}")));
                    }
                    k += 1;
                }
                for ((path, name), glue) in parts.iter().zip(glue) {
                    let mut exact: Vec<String> = takes.iter().filter(|(l, p, b)| *l == tmp && *p == path && !b.starts_with('&')).map(|(_, _, b)| (*b).clone()).collect();
                    exact.dedup();
                    let borrowed = takes.iter().any(|(l, p, b)| *l == tmp && b.starts_with('&') && (p.starts_with(path) || path.starts_with(p)));
                    let around = takes.iter().any(|(l, p, b)| *l == tmp && !b.starts_with('&') && p.len() < path.len() && path.starts_with(p));
                    let inside = takes.iter().any(|(l, p, b)| *l == tmp && !b.starts_with('&') && p.len() > path.len() && p.starts_with(path));
                    out.push(ComponentDest {
                        at: Location { block: bb, statement_index: at }, source: root.clone(), part: name.clone(),
                        what: what.clone(), tuple, dests: exact.clone(), through_part: inside,
                        residue_line: (glue && exact.is_empty() && !around && !inside && !borrowed).then_some(residue_line).flatten(),
                        around,
                    });
                }
            }
        }
    }
    out
}
