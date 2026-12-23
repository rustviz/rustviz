#[path = "alias.rs"]
pub(crate) mod alias;
use rustc_middle::mir::{visit::*, *};
use std::fmt::Write;

struct Places<'a, 'tcx>(String, &'a Body<'tcx>, rustc_middle::ty::TyCtxt<'tcx>);

impl<'tcx> Visitor<'tcx> for Places<'_, 'tcx> {
    fn visit_place(&mut self, p: &Place<'tcx>, cx: PlaceContext, at: Location) {
        let role = match cx {
            PlaceContext::NonMutatingUse(k) => format!("{k:?}"),
            PlaceContext::MutatingUse(k) => format!("{k:?}"),
            PlaceContext::NonUse(_) => return,
        };
        if matches!(role.as_str(), "Move" | "Store" | "Drop" | "Call") {
            writeln!(
                self.0,
                "PART {} {} {} {role} {}",
                at.block.index(),
                at.statement_index,
                p.local.index(),
                part_path(*p, self.1, self.2)
            )
            .unwrap();
        }
        writeln!(
            self.0,
            "P {} {} {} {role} {:?}",
            at.block.index(),
            at.statement_index,
            p.local.index(),
            p
        )
        .unwrap();
    }
}

// Only the initialization mask treats an exact array index like a
// field. A length bound on a slice is not evidence of its length.
fn part_path<'tcx>(
    place: Place<'tcx>,
    body: &Body<'tcx>,
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
) -> String {
    if !place.projection.iter().any(|p| matches!(p, ProjectionElem::ConstantIndex { .. })) {
        return projection(place);
    }
    let mut path = String::from("_");
    for (base, e) in place.iter_projections() {
        match e {
            ProjectionElem::Field(i, _) => write!(path, ".{}", i.index()).unwrap(),
            ProjectionElem::ConstantIndex { offset, from_end, .. } => {
                let rustc_middle::ty::Array(_, n) = *base.ty(body, tcx).ty.kind() else {
                    return "_?".into();
                };
                let Some(n) = n.try_to_target_usize(tcx) else { return "_?".into() };
                let i = if from_end { n.wrapping_sub(offset) } else { offset };
                if i >= n { return "_?".into() }
                write!(path, ".{i}").unwrap();
            }
            _ => return "_?".into(),
        }
    }
    path
}

// Positional operands, including constants. Keep the MIR projection and
// type of the actual argument/upvar, independently of renderer labels.
fn projection(place: Place<'_>) -> String {
    let mut path = String::from("_");
    for elem in place.projection {
        match elem {
            ProjectionElem::Field(i, _) => write!(path, ".{}", i.index()).unwrap(),
            ProjectionElem::Downcast(_, v) => write!(path, "#{}", v.index()).unwrap(),
            ProjectionElem::Deref => path.push('*'),
            ProjectionElem::Index(l) => write!(path, "[{}]", l.index()).unwrap(),
            _ => path.push('?'),
        }
    }
    path
}

// (The tests' own MIR reader compiles this file by itself, without the crate.)
#[expect(clippy::disallowed_methods, reason = "no crate::facts::type_parts here")]
fn transfers<'tcx>(
    out: &mut String,
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    body: &Body<'tcx>,
    at: Location,
    dest: Place<'tcx>,
    rv: Option<&Rvalue<'tcx>>,
) {
    use rustc_middle::ty::{self, Ty};
    let bb = at.block.index();
    let i = at.statement_index;
    let kind = |ty: Ty<'tcx>| match ty.kind() {
        ty::Ref(_, _, m) if m.is_mut() => "mut",
        ty::Ref(..) => "shared",
        ty::Closure(..) => "closure",
        ty::Adt(adt, _) if Some(adt.did()) == tcx.lang_items().option_type() => "option",
        ty::Adt(adt, _) if adt.is_enum() => "enum",
        _ => "value",
    };
    if let [ProjectionElem::Deref, ProjectionElem::Field(field, _)] = &dest.projection[..] {
        if let Some(adt) = body.local_decls[dest.local]
            .ty
            .builtin_deref(true)
            .and_then(|ty| ty.ty_adt_def())
        {
            if adt.is_struct() {
                writeln!(
                    out,
                    "FIELD {bb} {i} {}",
                    adt.non_enum_variant().fields[*field].name
                )
                .unwrap();
            }
        }
    }
    let mut operation = String::from("other");
    let mut operand = |n: usize, op: &Operand<'tcx>, upvar: Option<Ty<'tcx>>| {
        let mode = match op {
            Operand::Copy(_) => "copy",
            Operand::Move(_) => "move",
            _ => "constant",
        };
        if let Operand::Constant(c) = op {
            if c.const_.ty().is_integral() {
                if let Some(v) = c.const_.try_to_scalar_int() {
                    // Unsigned bits cannot identify a negative literal.
                    let bits = v.to_bits_unchecked();
                    if !c.const_.ty().is_signed() || bits >> (v.size().bits() - 1) == 0 {
                        writeln!(out, "INT {bb} {i} {n} {bits}").unwrap();
                    }
                }
            }
        }
        let (l, path) = op
            .place()
            .map(|p| (p.local.index(), projection(p)))
            .unwrap_or((0, String::from("-")));
        writeln!(
            out,
            "O {bb} {i} {n} {mode} {l} {path} {}",
            kind(upvar.unwrap_or_else(|| op.ty(body, tcx)))
        )
        .unwrap();
    };
    match rv {
        Some(Rvalue::Use(op)) => {
            operation = "use".into();
            operand(0, op, None);
        }
        Some(Rvalue::Ref(_, k, p)) => {
            operation = "ref".into();
            if matches!(k, BorrowKind::Shared | BorrowKind::Mut { kind: MutBorrowKind::Default }) {
                writeln!(out, "DIRECT_REF {bb} {i}").unwrap();
            }
            if matches!(k, BorrowKind::Shared) && tcx
                .erase_and_anonymize_regions(p.ty(body, tcx).ty)
                .is_freeze(tcx, body.typing_env(tcx)) {
                writeln!(out, "FROZEN_REF {bb} {i}").unwrap();
            }
            let mode = if matches!(k, BorrowKind::Mut { .. }) {
                "mut"
            } else {
                "shared"
            };
            writeln!(
                out,
                "O {bb} {i} 0 {mode} {} {} {}",
                p.local.index(),
                projection(*p),
                kind(p.ty(body, tcx).ty)
            )
            .unwrap();
        }
        Some(Rvalue::Aggregate(k, ops)) => {
            let mut upvars = Vec::new();
            operation = match **k {
                AggregateKind::Closure(_, args) => {
                    upvars.extend(args.as_closure().upvar_tys().iter());
                    "closure".into()
                }
                AggregateKind::Adt(id, v, ..) if tcx.adt_def(id).is_enum() => {
                    format!("variant#{}", v.index())
                }
                AggregateKind::Array(..) => "array".into(),
                _ => "aggregate".into(),
            };
            for (n, op) in ops.iter().enumerate() {
                operand(n, op, upvars.get(n).copied());
            }
            if matches!(**k, AggregateKind::Tuple) {
                writeln!(out, "TUPLE {bb} {i}").unwrap();
            }
            if matches!(**k, AggregateKind::Tuple)
                || matches!(**k,AggregateKind::Adt(id,..) if id.is_local() && tcx.adt_def(id).is_struct())
            {
                writeln!(out, "PRODUCT {bb} {i}").unwrap();
            }
        }
        Some(Rvalue::BinaryOp(_, ops)) => {
            operand(0, &ops.0, None);
            operand(1, &ops.1, None);
        }
        Some(Rvalue::Cast(_, op, _)) => {
            operation = "cast".into();
            operand(0, op, None);
        }
        None => {
            let TerminatorKind::Call { func, args, .. } = &body[at.block].terminator().kind else {
                return;
            };
            for (n, arg) in args.iter().enumerate() {
                operand(n, &arg.node, None);
            }
            if let Some((id, args)) = func.const_fn_def() {
                if let Some(local) = id.as_local() {
                    writeln!(out, "LOCAL {bb} {i} {}", local.local_def_index.as_u32()).unwrap();
                }
                // Require both a standard macro expansion and its actual
                // builder. A nested user call in the expansion is not vec!.
                let diagnostic = |name| tcx.is_diagnostic_item(rustc_span::Symbol::intern(name), id);
                if tcx.is_diagnostic_item(rustc_span::sym::mem_drop, id) {
                    writeln!(out, "MEM_DROP {bb} {i}").unwrap();
                }
                if ["vec_new", "vec_from_elem", "box_assume_init_into_vec_unsafe"].into_iter().any(diagnostic)
                    && body[at.block].terminator().source_info.span.macro_backtrace().any(|e|
                        e.macro_def_id.is_some_and(|mac| tcx.is_diagnostic_item(rustc_span::Symbol::intern("vec_macro"), mac)))
                {
                    writeln!(out, "VEC_MACRO {bb} {i}").unwrap();
                    if diagnostic("box_assume_init_into_vec_unsafe") {
                        writeln!(out, "VEC_LIST {bb} {i}").unwrap();
                    }
                }
                if tcx.trait_of_assoc(id).is_some_and(|d| tcx.is_diagnostic_item(rustc_span::sym::From, d))
                    && args.type_at(0).ty_adt_def().is_some_and(|d| tcx.is_lang_item(d.did(), rustc_hir::LangItem::String))
                {
                    writeln!(out, "CONSTRUCTOR {bb} {i} String::from").unwrap();
                } else if let Some(adt) = tcx.inherent_impl_of_assoc(id)
                    .filter(|_| tcx.opt_associated_item(id).is_some_and(|item| !item.is_method()))
                    .and_then(|imp| tcx.type_of(imp).skip_binder().ty_adt_def())
                {
                    writeln!(out, "CONSTRUCTOR {bb} {i} {}::{}", tcx.item_name(adt.did()), tcx.item_name(id)).unwrap();
                } else if id.is_local() && matches!(tcx.def_kind(id), rustc_hir::def::DefKind::Fn) {
                    writeln!(out, "CONSTRUCTOR {bb} {i} {}", tcx.def_path_str(id)).unwrap();
                }
                if tcx.trait_of_assoc(id).is_some_and(|d| Some(d) == tcx.lang_items().deref_trait())
                    && args.type_at(0).ty_adt_def().is_some_and(|d| tcx.is_lang_item(d.did(), rustc_hir::LangItem::String))
                {
                    writeln!(out, "STRING_DEREF {bb} {i}").unwrap();
                }
                if tcx.is_lang_item(id, rustc_hir::LangItem::IteratorNext) {
                    if body[at.block].terminator().source_info.span.desugaring_kind() == Some(rustc_span::DesugaringKind::ForLoop) {
                        writeln!(out, "FOR_NEXT {bb} {i}").unwrap();
                    }
                    writeln!(out, "NEXT {bb} {i}").unwrap();
                }
                if tcx.is_lang_item(id, rustc_hir::LangItem::IntoIterIntoIter) {
                    if matches!(args.type_at(0).kind(), ty::Ref(_, t, _) if t.is_slice()) {
                        writeln!(out, "SLICE {bb} {i}").unwrap();
                    }
                    let local = ty::Instance::try_resolve(
                        tcx,
                        body.typing_env(tcx),
                        id,
                        tcx.erase_and_anonymize_regions(args),
                    )
                    .ok()
                    .flatten()
                    .and_then(|i| i.def_id().as_local());
                    let result =
                        args.type_at(0).peel_refs().ty_adt_def().is_some_and(|d| {
                            tcx.is_diagnostic_item(rustc_span::sym::Result, d.did())
                        });
                    writeln!(
                        out,
                        "ITER {bb} {i} {} {}",
                        local.map_or(0, |d| d.local_def_index.as_u32()),
                        result as u8
                    )
                    .unwrap();
                }
            }
            operation = format!(
                "call:{}",
                func.const_fn_def()
                    .map(|(id, _)| tcx.def_path_str(id))
                    .unwrap_or_default()
            );
        }
        _ => (),
    }
    writeln!(
        out,
        "G {bb} {i} {} {} {} {operation}",
        dest.local.index(),
        projection(dest),
        kind(dest.ty(body, tcx).ty)
    )
    .unwrap();
}

pub fn operands<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    id: rustc_hir::def_id::LocalDefId,
    body: &Body<'tcx>,
) -> String {
    extract(tcx, id, body, false)
}

// Only the in-process checker requests this after rustc's analysis
// callback. The standalone extractor may itself be in mir_promoted.
pub(super) fn extract<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    id: rustc_hir::def_id::LocalDefId,
    body: &Body<'tcx>,
    after_analysis: bool,
) -> String {
    let mut p = Places(format!(
        "H {} {} {}\n",
        id.local_def_index.as_u32(),
        body.arg_count,
        tcx.def_path_str(id)
    ), body, tcx);
    let mut receivers = std::collections::HashMap::new();
    if matches!(
        tcx.def_kind(id),
        rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn
    ) {
        rustc_hir::intravisit::Visitor::visit_expr(
            &mut Expressions(tcx, &mut p.0, &mut receivers),
            tcx.hir_body_owned_by(id).value,
        );
    }
    for (l, d) in body.local_decls.iter_enumerated() {
        let Some(ty) = d.ty.builtin_deref(true) else {
            continue;
        };
        if ty.is_slice() {
            writeln!(p.0, "SLICE_REF {} 1", l.index()).unwrap();
        }
        if let Some(adt) = ty.ty_adt_def().filter(|adt| adt.is_struct()) {
            for (f, field) in adt.non_enum_variant().fields.iter_enumerated() {
                writeln!(
                    p.0,
                    "REFERENT_FIELD {} {} {}",
                    l.index(),
                    f.index(),
                    field.name
                )
                .unwrap();
            }
        }
    }
    if matches!(tcx.def_kind(id), rustc_hir::def::DefKind::Closure) {
        writeln!(p.0, "CLOSURE_BODY 0 0").unwrap();
        if let [cap] = tcx.closure_captures(id) {
            if cap.place.projections.is_empty() {
                writeln!(
                    p.0,
                    "CAPTURE_NAME 0 0 {}",
                    tcx.hir_name(cap.get_root_variable())
                )
                .unwrap();
            }
        }
    }
    // Read the declared regions before MIR erasure. Only a reference
    // parameter tied to a non-static output lifetime can be a root.
    use rustc_hir::def::DefKind;
    use rustc_middle::ty;
    if matches!(tcx.def_kind(id), DefKind::Fn | DefKind::AssocFn) {
        let sig = tcx
            .fn_sig(id)
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder();
        let mut output: Vec<_> = sig
            .output()
            .walk()
            .filter_map(|a| a.as_region())
            .filter(|r| !r.is_static() && !r.is_erased())
            .collect();
        loop {
            let n = output.len();
            for (clause, _) in tcx.predicates_of(id).predicates {
                if let Some(bound) = clause.as_region_outlives_clause() {
                    let ty::OutlivesPredicate(long, short) = bound.skip_binder();
                    if output.contains(&short) && !output.contains(&long) {
                        output.push(long);
                    }
                }
            }
            if output.len() == n {
                break;
            }
        }
        for (i, input) in sig.inputs().iter().enumerate() {
            let mut fields = vec![(*input, "_".to_owned())];
            while let Some((ty, path)) = fields.pop() {
                match ty.kind() {
                    ty::Ref(r, ..) if !r.is_static() && output.contains(r) => {
                        writeln!(p.0, "TIED {} 1 {path}", i + 1).unwrap();
                    }
                    ty::Tuple(ts) => {
                        fields.extend(
                            ts.iter()
                                .enumerate()
                                .map(|(n, t)| (t, format!("{path}.{n}"))),
                        );
                    }
                    ty::Adt(adt, args) if Some(adt.did()) == tcx.lang_items().option_type() => {
                        fields.push((args.type_at(0), format!("{path}#1.0")));
                    }
                    _ => {}
                }
            }
        }
    }
    let exposure = alias::Exposures::collect(tcx, body);
    for local in &exposure.identity.inputs {
        writeln!(p.0, "INPUT_REF {} 1", local.index()).unwrap();
    }
    for (local, issues) in &exposure.identity.origins {
        for issue in issues {
            writeln!(p.0, "DERIVED {} {} {}", issue.block.index(), issue.statement_index, local.index()).unwrap();
        }
    }
    for at in exposure.indirect.keys() {
        writeln!(p.0, "Y {} {}", at.block.index(), at.statement_index).unwrap();
    }
    for (l, sites) in exposure.at {
        for at in sites {
            writeln!(p.0, "X {} {} {}", at.block.index(), at.statement_index, l.index()).unwrap();
        }
    }
    for (l, d) in body.local_decls.iter_enumerated() {
        // The binding's mutability is distinct from the type of the
        // referent. Exclude compiler scratch slots and guard mirrors.
        if crate::text_oracle::v2::enabled() && body.is_custom_mir() && body.spread_arg.is_none() &&
            l.index()>0 && l.index()<=body.arg_count && !body.var_debug_info.iter().any(|v|
                matches!(v.value,VarDebugInfoContents::Place(q) if q.local==l)) &&
            tcx.hir_body_owned_by(body.source.def_id().expect_local()).params.len()==body.arg_count{
            let params=tcx.hir_body_owned_by(body.source.def_id().expect_local()).params;
            if let rustc_hir::PatKind::Binding(mode,_,ident,None)=params[l.index()-1].pat.kind {
                // Custom MIR declares the slots mutable internally.
                // The parameter binding mode is the one written in HIR.
                if matches!(mode.0,rustc_hir::ByRef::No) && !ident.span.from_expansion() &&
                    ident.span==d.source_info.span{
                    writeln!(p.0,"N {} {} 1",l.index(),ident.name).unwrap();
                    if !d.is_user_variable(){
                        binding_types(&mut p.0,tcx,body.typing_env(tcx),l,tcx.erase_and_anonymize_regions(d.ty),mode.1.is_mut());
                    }
                }
            }
        }
        if d.is_user_variable() && !d.is_ref_for_guard() {
            let env = body.typing_env(tcx);
            let ty = tcx.erase_and_anonymize_regions(d.ty);
            binding_types(&mut p.0, tcx, env, l, ty, d.mutability.is_mut());
        }
        // G2 calls a local a resource only if its own type needs drop.
        // REF below describes a different type, the referent.
        if d.ty.needs_drop(tcx, body.typing_env(tcx)) {
            writeln!(p.0, "NEEDS_DROP {} 0", l.index()).unwrap();
            // A parameter destructured by a pattern can have a drawn
            // column but no user-variable declaration of its own.
            if l.index() > 0 && l.index() <= body.arg_count && owns_payload(tcx, d.ty, &mut 64) {
                writeln!(p.0, "PARAM_DROP {} 1", l.index()).unwrap();
            }
        }
        if let ty::Ref(_, target, mutability) = d.ty.kind() {
            let ty = tcx.erase_and_anonymize_regions(*target);
            let resource = ty.needs_drop(tcx, body.typing_env(tcx))
                && owns_payload(tcx, ty, &mut 64);
            if d.is_user_variable() {
                writeln!(p.0, "TARGET {} {}", l.index(), resource as u8).unwrap();
            }
            writeln!(
                p.0,
                "REF {} {} {} {}",
                l.index(),
                mutability.is_mut() as u8,
                resource as u8,
                tcx.erase_and_anonymize_regions(d.ty)
            )
            .unwrap();
        }
        writeln!(
            p.0,
            "T {} {} {} {}",
            l.index(),
            d.ty.is_ref() as u8,
            d.ty.is_bool() as u8,
            d.ty.ty_adt_def()
                .is_some_and(|d| tcx
                    .is_diagnostic_item(rustc_span::Symbol::intern("RefCellRefMut"), d.did()))
                as u8
        )
        .unwrap();
    }
    for info in &body.var_debug_info {
        if let VarDebugInfoContents::Place(place) = info.value {
            if place.projection.is_empty() {
                // The display subscript counts lexical shadows, not MIR
                // local numbers. A sibling arm is not an enclosing scope.
                let mut depth = 1;
                let mut parent = body.source_scopes[info.source_info.scope].parent_scope;
                while let Some(scope) = parent {
                    if body.var_debug_info.iter().any(|outer| {
                        outer.name == info.name && outer.source_info.scope == scope
                            && matches!(outer.value, VarDebugInfoContents::Place(p)
                                if p.projection.is_empty() && p.local != place.local)
                    }) {
                        depth += 1;
                    }
                    parent = body.source_scopes[scope].parent_scope;
                }
                writeln!(p.0, "N {} {} {depth}", place.local.index(), info.name).unwrap();
            }
        }
    }
    for (bb, block) in body.basic_blocks.iter_enumerated() {
        for (i, stmt) in block.statements.iter().enumerate() {
            if let StatementKind::Assign(boxed) = &stmt.kind {
                transfers(
                    &mut p.0,
                    tcx,
                    body,
                    Location {
                        block: bb,
                        statement_index: i,
                    },
                    boxed.0,
                    Some(&boxed.1),
                );
                if matches!(boxed.1, Rvalue::Ref(..)) && !stmt.source_info.span.from_expansion() {
                    let start = tcx
                        .sess
                        .source_map()
                        .lookup_char_pos(stmt.source_info.span.lo());
                    writeln!(
                        p.0,
                        "L {} {i} L{}:C{}",
                        bb.index(),
                        start.line,
                        start.col.0 + 1
                    )
                    .unwrap();
                }
                // Field numbers are MIR indices. Preserve them even
                // when another operand is a literal with no Place.
                match &boxed.1 {
                    Rvalue::Aggregate(kind, items)
                        if matches!(**kind, AggregateKind::Tuple)
                            || matches!(**kind, AggregateKind::Adt(id, ..) if tcx.adt_def(id).is_struct()) =>
                    {
                        for (field, op) in items.iter_enumerated() {
                            if let Some(l) = op.place().and_then(|p| p.as_local()) {
                                writeln!(
                                    p.0,
                                    "A {} {i} {} {}",
                                    bb.index(),
                                    field.index(),
                                    l.index()
                                )
                                .unwrap();
                            }
                        }
                    }
                    Rvalue::Discriminant(place) | Rvalue::Ref(_, _, place) => {
                        if let [ProjectionElem::Field(field, _)] = &place.projection[..] {
                            let name = body.local_decls[place.local]
                                .ty
                                .ty_adt_def()
                                .filter(|adt| adt.is_struct())
                                .map(|adt| adt.non_enum_variant().fields[*field].name.to_string())
                                .unwrap_or_else(|| field.index().to_string());
                            writeln!(p.0, "J {} {i} {} {name}", bb.index(), field.index()).unwrap();
                        }
                    }
                    _ => {}
                }
                // Scalar assignments and enum constructors. Record
                // the actual discriminant, not the variant ordinal.
                let value = match &boxed.1 {
                    Rvalue::Use(Operand::Constant(c), ..) => {
                        c.const_.try_to_scalar_int().map(|n| n.to_bits_unchecked())
                    }
                    Rvalue::Aggregate(kind, _) => match **kind {
                        AggregateKind::Adt(def, variant, ..) if tcx.adt_def(def).is_enum() => {
                            Some(tcx.adt_def(def).discriminant_for_variant(tcx, variant).val)
                        }
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(v) = value {
                    writeln!(p.0, "C {} {i} {v}", bb.index()).unwrap();
                }
                let flag = match &boxed.1 {
                    Rvalue::Aggregate(..) => "aggregate",
                    Rvalue::Discriminant(place)
                        if place.ty(body, tcx).ty.ty_adt_def().is_some_and(|adt| {
                            Some(adt.did()) == tcx.lang_items().option_type()
                        }) =>
                    {
                        "option"
                    }
                    _ => "",
                };
                if !flag.is_empty() {
                    writeln!(p.0, "F {} {i} {flag}", bb.index()).unwrap();
                }
            }
            p.visit_statement(
                stmt,
                Location {
                    block: bb,
                    statement_index: i,
                },
            );
        }
        // Keep unwind independent of the other metadata. A
        // replacement Drop, for example, has both properties.
        let term = &block.terminator().kind;
        if matches!(
            term.unwind(),
            Some(UnwindAction::Cleanup(_) | UnwindAction::Continue | UnwindAction::Terminate(_))
        ) {
            writeln!(p.0, "W {} {}", bb.index(), block.statements.len()).unwrap();
        }
        if let TerminatorKind::Call { destination, func, .. } = term {
            let at = block.statements.len();
            if let Some((def, _)) = func.const_fn_def().filter(|(id, _)| {
                tcx.opt_associated_item(*id).is_some_and(|item| item.is_method())
            }) {
                writeln!(p.0, "METHOD {} {at}", bb.index()).unwrap();
                let span = block.terminator().source_info.span;
                if receivers.get(&span) == Some(&Some(def)) {
                    writeln!(p.0, "AUTO_RECEIVER {} {at}", bb.index()).unwrap();
                }
            }
            let trace = block.terminator().source_info.span.macro_backtrace();
            for id in trace.filter_map(|e| e.macro_def_id) {
                if let Some(name) = ["print", "println", "eprint", "eprintln", "format"]
                    .into_iter()
                    .find(|name| {
                        tcx.is_diagnostic_item(
                            rustc_span::Symbol::intern(&format!("{name}_macro")),
                            id,
                        )
                    })
                {
                    writeln!(p.0, "FORMAT {} {at} {name}", bb.index()).unwrap();
                    break;
                }
            }
            transfers(
                &mut p.0,
                tcx,
                body,
                body.terminator_loc(bb),
                *destination,
                None,
            );
        }
        if matches!(term, TerminatorKind::SwitchInt { .. }) {
            // Identify the enclosing binary conditional independently
            // of the producer's edge inventory. Stop at the first fork.
            let hir = body.source_scopes[block.terminator().source_info.scope].local_data.as_ref().unwrap_crate_local().lint_root;
            for (h, node) in std::iter::once((hir, tcx.hir_node(hir))).chain(tcx.hir_parent_iter(hir)) {
                use rustc_hir::{ExprKind, Node};
                let Node::Expr(expr) = node else { continue };
                match expr.kind {
                    ExprKind::If(..) => (),
                    ExprKind::Match(_, arms, _) if arms.len() == 2 && arms.iter().all(|arm| arm.guard.is_none()) => (),
                    ExprKind::Match(..) | ExprKind::Loop(..) | ExprKind::Closure(..) => break,
                    _ => continue,
                }
                if h.owner.def_id == id {
                    writeln!(p.0, "FORK {} {} {}", bb.index(), block.statements.len(), h.local_id.as_u32()).unwrap();
                }
                break;
            }
        }
        if let TerminatorKind::SwitchInt {
            discr: Operand::Copy(place),
            ..
        } = term
        {
            writeln!(
                p.0,
                "TEST {} {} {} {}",
                bb.index(),
                block.statements.len(),
                place.local.index(),
                projection(*place)
            )
            .unwrap();
        }
        let flag = match term {
            TerminatorKind::Drop { replace: true, .. } => "replace",
            TerminatorKind::Return => "return",
            TerminatorKind::Call { target: None, .. } => "diverges",
            TerminatorKind::InlineAsm { options, .. }
                if options.contains(rustc_ast::InlineAsmOptions::NORETURN) =>
            {
                "diverges"
            }
            TerminatorKind::Assert { .. } => "",
            TerminatorKind::TailCall { .. } if body.return_ty().is_never() => "diverges",
            TerminatorKind::TailCall { .. }
                if !tcx
                    .erase_and_anonymize_regions(body.return_ty())
                    .is_privately_uninhabited(tcx, body.typing_env(tcx)) =>
            {
                "return"
            }
            TerminatorKind::FalseEdge {
                imaginary_target, ..
            } => {
                writeln!(p.0, "I {} {}", bb.index(), imaginary_target.index()).unwrap();
                ""
            }
            TerminatorKind::Goto { .. }
            | TerminatorKind::SwitchInt { .. }
            | TerminatorKind::UnwindResume
            | TerminatorKind::UnwindTerminate(_)
            | TerminatorKind::Unreachable
            | TerminatorKind::Drop { .. }
            | TerminatorKind::Call { .. }
            | TerminatorKind::TailCall { .. }
            | TerminatorKind::Yield { .. }
            | TerminatorKind::CoroutineDrop
            | TerminatorKind::FalseUnwind { .. }
            | TerminatorKind::InlineAsm { .. } => "",
        };
        if !flag.is_empty() {
            writeln!(p.0, "F {} {} {flag}", bb.index(), block.statements.len()).unwrap();
        }
        p.visit_terminator(block.terminator(), body.terminator_loc(bb));
        for i in 0..=block.statements.len() {
            let at = Location {
                block: bb,
                statement_index: i,
            };
            let span = body.source_info(at).span;
            let call = span.source_callsite();
            let snippet = if i == block.statements.len()
                && matches!(block.terminator().kind, TerminatorKind::SwitchInt { .. })
            {
                tcx.sess
                    .source_map()
                    .span_to_snippet(span)
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                String::new()
            };
            writeln!(
                p.0,
                "S {} {i} {} {} {} {} {} {snippet}",
                bb.index(),
                span.lo().0,
                span.hi().0,
                call.lo().0,
                call.hi().0,
                span.from_expansion() as u8
            )
            .unwrap();
        }
    }
    if matches!(tcx.def_kind(id), DefKind::Fn | DefKind::AssocFn)
        || after_analysis && tcx.def_kind(id) == DefKind::Closure && !tcx.is_coroutine(id.to_def_id())
    {
        runtime_drops(tcx, body, &mut p.0, after_analysis);
    }
    p.0
}

// Only expose unconditional components of local structs, arrays and tuples.
// Even when glue is present an enum may be empty at run time. Resource
// evidence is positive, bounded and independent of renderer type tags.
// (The tests' own MIR reader compiles this file by itself, without the crate.)
#[expect(clippy::disallowed_methods, reason = "no crate::facts::type_parts here")]
fn binding_types<'tcx>(
    out: &mut String,
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    env: rustc_middle::ty::TypingEnv<'tcx>,
    local: Local,
    ty: rustc_middle::ty::Ty<'tcx>,
    mutable: bool,
) {
    use rustc_middle::ty;
    let mut todo = vec![(ty, String::new(), String::new(), 0)];
    let mut budget = 64usize;
    while let Some((ty, path, suffix, depth)) = todo.pop() {
        // Include only statically identified standard drop-glue notes.
        if depth == 0 {
            if let ty::Adt(a, args) = *ty.kind() {
                let kind = if Some(a.did()) == tcx.lang_items().option_type() {
                    writeln!(out, "OPTION {} 1", local.index()).unwrap();
                    Some("optional")
                } else if tcx.is_diagnostic_item(rustc_span::sym::Vec, a.did()) {
                    Some("all")
                } else {
                    None
                };
                if let Some(kind) = kind {
                    if args.type_at(0).ty_adt_def().is_some_and(|d|
                        tcx.is_lang_item(d.did(), rustc_hir::LangItem::String)) {
                        writeln!(out, "STRINGS {} 1 {kind}", local.index()).unwrap();
                    }
                }
            }
        }
        let copy = tcx.type_is_copy_modulo_regions(env, ty);
        let resource = ty.needs_drop(tcx, env) && owns_payload(tcx, ty, &mut 64);
        if depth == 0 {
            // Naming a field of a Drop type for a conditional loan
            // doesn't permit disassembling it into independent owners.
            if let ty::Adt(a, _) = *ty.kind() {
                if a.did().is_local() && a.is_struct() && a.has_dtor(tcx) {
                    for (i, f) in a.non_enum_variant().fields.iter_enumerated() {
                        writeln!(out, "DROP_FIELD {} {} {}", local.index(), i.index(), f.name)
                            .unwrap();
                    }
                }
            }
            writeln!(
                out,
                "BIND {} {} {} {}",
                local.index(),
                mutable as u8,
                copy as u8,
                resource as u8
            )
            .unwrap();
        } else {
            writeln!(
                out,
                "COMPONENT {} {} {} {path} {suffix}",
                local.index(),
                copy as u8,
                resource as u8
            )
            .unwrap();
        }
        if depth == 3 || budget == 0 {
            continue;
        }
        let remaining = budget;
        let mut push = |i, name: String, child| {
            todo.push((child, format!("{path}.{i}"), format!("{suffix}.{name}"), depth + 1));
            budget -= 1;
        };
        match *ty.kind() {
            ty::Array(child, n) => {
                if let Some(length @ 1..=16) = n.try_to_target_usize(tcx) {
                    for i in (0..length).take(remaining) {
                        todo.push((child, format!("{path}.{i}"), format!("{suffix}[{i}]"), depth + 1));
                        budget -= 1;
                    }
                }
            }
            ty::Tuple(ts) => {
                for (i, child) in ts.iter().enumerate().take(remaining) {
                    push(i, i.to_string(), child);
                }
            }
            ty::Adt(a, args) if a.did().is_local() && a.is_struct() && !a.has_dtor(tcx) => {
                for (i, field) in a.non_enum_variant().fields.iter().enumerate().take(remaining) {
                    push(i, field.name.to_string(), field.ty(tcx, args));
                }
            }
            _ => {}
        }
    }
    // A truncated sibling set cannot reconstitute the parent.
    if budget > 0 && budget < 64 {
        writeln!(out, "LAYOUT {} 1", local.index()).unwrap();
    }
}

// (The tests' own MIR reader compiles this file by itself, without the crate.)
#[expect(clippy::disallowed_methods, reason = "no crate::facts::type_parts here")]
fn owns_payload<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    ty: rustc_middle::ty::Ty<'tcx>,
    budget: &mut usize,
) -> bool {
    use rustc_middle::ty;
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    match *ty.kind() {
        // A union's fields supply no automatic destructor, but
        // a Drop impl on the union itself still runs.
        ty::Adt(a, _) if a.has_dtor(tcx) => true,
        ty::Adt(a, args) if !a.is_manually_drop() && !a.is_union() => {
            tcx.is_lang_item(a.did(), rustc_hir::LangItem::String)
                || (!a.variants().is_empty()
                    && a.variants()
                        .iter()
                        .all(|v| v.fields.iter().any(|f| owns_payload(tcx, f.ty(tcx, args), budget))))
        }
        ty::Closure(_, args) => owns_payload(tcx, args.as_closure().tupled_upvars_ty(), budget),
        ty::Tuple(ts) => ts.iter().any(|t| owns_payload(tcx, t, budget)),
        ty::Array(elem, n) => n.try_to_target_usize(tcx).is_some_and(|n| n > 0) && owns_payload(tcx, elem, budget),
        _ => false,
    }
}

// A Drop in NLL MIR can be unconditional, guarded or entirely removed.
// Identify a specific Drop by a private source scope, then require
// rustc's normal drop elaboration to retain a Drop of the very same place.
// Accept simple conditional drops only if the false edge bypasses that
// Drop and both normal routes rejoin immediately.
fn runtime_drops<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    original: &Body<'tcx>,
    out: &mut String,
    after_analysis: bool,
) {
    if !original.basic_blocks.iter().any(|b| {
        (after_analysis || !b.is_cleanup)
            && matches!(
                b.terminator().kind,
                TerminatorKind::Drop { place, replace, .. } if after_analysis || replace || original.local_decls[place.local].is_user_variable()
            )
    }) {
        return;
    }
    // Extraction can be running inside mir_promoted. Its own
    // promoted constants or nested closure queries could re-enter
    // borrowck during the runtime passes. Decline those bodies.
    struct Promoted(bool);
    impl<'tcx> Visitor<'tcx> for Promoted {
        fn visit_const_operand(&mut self, c: &ConstOperand<'tcx>, _: Location) {
            self.0 |= matches!(c.const_,Const::Unevaluated(u,_) if u.promoted.is_some());
        }
    }
    let mut promoted = Promoted(false);
    promoted.visit_body(original);
    // Layout of a coroutine or a closure (including a returned
    // opaque type) may itself depend on the enclosing function's
    // borrowck results. Check nested generic arguments as well.
    use rustc_middle::ty;
    // Retain the previous narrow case for closure reassignment:
    // normal replacement, no calls and no opaque or coroutine types.
    let simple_replacement = original.basic_blocks.iter().any(|b|
        !b.is_cleanup && matches!(b.terminator().kind, TerminatorKind::Drop { replace: true, .. }))
        && !original.basic_blocks.iter().any(|b| matches!(b.terminator().kind, TerminatorKind::Call { .. }));
    if !after_analysis && (promoted.0 || original.local_decls.iter().any(|d| {
        d.ty.walk().filter_map(|a| a.as_type()).any(|ty|
            !simple_replacement && ty.is_closure()
            || matches!(ty.kind(), ty::Coroutine(..) | ty::CoroutineClosure(..)
                | ty::CoroutineWitness(..) | ty::Alias(..)))
    })) {
        return;
    }
    let mut body = original.clone();
    let mut sites = std::collections::BTreeMap::new();
    let mut calls = std::collections::BTreeMap::new();
    let mut cleanup = std::collections::BTreeMap::new();
    for (bb, data) in body
        .basic_blocks
        .as_mut_preserves_cfg()
        .iter_enumerated_mut()
    {
        let is_cleanup = data.is_cleanup;
        if is_cleanup && !after_analysis {
            continue;
        }
        let t = data.terminator_mut();
        let place = match t.kind {
            TerminatorKind::Drop { place, .. } => Some(place),
            TerminatorKind::Call { target: None, unwind: UnwindAction::Cleanup(_), .. }
                if after_analysis && !is_cleanup => None,
            _ => continue,
        };
        let parent = t.source_info.scope;
        let mut marker = body.source_scopes[parent].clone();
        marker.parent_scope = Some(parent);
        let scope = body.source_scopes.push(marker);
        t.source_info.scope = scope;
        let at = original.terminator_loc(bb);
        match place {
            Some(p) if is_cleanup => { cleanup.insert(scope.index(), (at, p)); }
            Some(p) => { sites.insert(scope.index(), (at, p)); }
            None => { calls.insert(scope.index(), at); }
        }
    }
    rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut body);
    // A diverging call can have a destructor only on unwind. Follow
    // its *retained* cleanup edge through unconditional landing pads.
    // Never generalize a drop surviving on some other call's cleanup.
    if !calls.is_empty() {
        for (bb, data) in body.basic_blocks.iter_enumerated() {
            let t = data.terminator();
            let Some(&exit) = calls.get(&t.source_info.scope.index()) else { continue };
            let TerminatorKind::Call { target: None, unwind: UnwindAction::Cleanup(mut pad), .. } = t.kind
                else { continue };
            if data.is_cleanup { continue; }
            let mut seen = std::collections::BTreeSet::new();
            while body[pad].is_cleanup && seen.insert(pad) {
                let end = body[pad].terminator();
                pad = match end.kind {
                    TerminatorKind::Goto { target } => target,
                    TerminatorKind::Drop { place, target, .. } => {
                        if let Some(&(at, expected)) = cleanup.get(&end.source_info.scope.index()) {
                            if place == expected && place.as_local().is_some() {
                                writeln!(out, "UNWIND_DROP {} {} {} {} {} {}",
                                    at.block.index(), at.statement_index,
                                    exit.block.index(), exit.statement_index, bb.index(), pad.index()).unwrap();
                            }
                        }
                        target
                    }
                    _ => break,
                };
            }
        }
    }
    // Open Box drops obtain a new pointer from Box.0.0. Require
    // the exact cast rustc introduced for this marked Drop. A pointer
    // with a compatible type in user code is not sufficient.
    let mut pointers = std::collections::BTreeMap::new();
    if after_analysis {
        for data in body.basic_blocks.iter().filter(|b| !b.is_cleanup) {
            for s in &data.statements {
                let Some(&(_, owner)) = sites.get(&s.source_info.scope.index()) else { continue };
                let StatementKind::Assign(a) = &s.kind else { continue };
                let (dest, Rvalue::Cast(CastKind::Transmute, Operand::Copy(nonnull), ty)) = &**a else { continue };
                let Some(tmp) = dest.as_local() else { continue };
                let Some(inner) = body.local_decls[owner.local].ty.boxed_ty() else { continue };
                if tmp.index() < original.local_decls.len() || owner.local != nonnull.local
                    || !matches!(nonnull.projection[..], [ProjectionElem::Field(i,_),ProjectionElem::Field(j,_)]
                        if i.index()==0 && j.index()==0)
                    || *ty != rustc_middle::ty::Ty::new_imm_ptr(tcx, inner)
                    || *ty != body.local_decls[tmp].ty { continue; }
                pointers.insert(tmp, s.source_info.scope);
            }
        }
    }
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup {
            continue;
        }
        let t = data.terminator();
        let Some(&(at, p)) = sites.get(&t.source_info.scope.index()) else {
            continue;
        };
        if after_analysis && p.as_local().is_some() && p.ty(&body,tcx).ty.is_box() {
            // The destructor for the box itself is distinct from any
            // drop of the contents. Check both the trait method and the
            // exact mutable receiver created for that call.
            let destructor = || {
                let TerminatorKind::Call { func, args, target: Some(_), .. } = &t.kind else { return None };
                let [arg] = &args[..] else { return None };
                let Operand::Move(receiver) = arg.node else { return None };
                let (method, _) = func.const_fn_def()?;
                let last = data.statements.last()?;
                let StatementKind::Assign(a) = &last.kind else { return None };
                (tcx.is_lang_item(tcx.trait_of_assoc(method)?, rustc_hir::LangItem::Drop)
                    && last.source_info.scope == t.source_info.scope
                    && matches!(a.1, Rvalue::Ref(_, BorrowKind::Mut { .. }, owner) if owner == p)
                    && a.0 == receiver && receiver.as_local()?.index() >= original.local_decls.len())
                    .then_some(())
            };
            if destructor().is_some() {
                writeln!(out, "BOX_DESTRUCTOR {} {} {}", at.block.index(), at.statement_index, bb.index()).unwrap();
            }
        }
        let TerminatorKind::Drop { place, target, .. } = t.kind else {
            continue;
        };
        let interior = pointers.get(&place.local)==Some(&t.source_info.scope)
            && matches!(&place.projection[..], [ProjectionElem::Deref, fields @ ..]
                if fields.iter().all(|e| matches!(e,ProjectionElem::Field(..))));
        let payload = after_analysis && p.as_local()==Some(place.local)
            && matches!(place.projection[..],[ProjectionElem::Downcast(..),ProjectionElem::Field(..)]);
        if !interior && !payload && p != place && (p.local != place.local || !p.projection.is_empty()
            || !place.projection.iter().all(|e| matches!(e, ProjectionElem::Field(..)))) {
            continue;
        }
        let guard = body
            .basic_blocks
            .iter_enumerated()
            .filter(|(_, b)| !b.is_cleanup)
            .find(|(_,pred)| {
                let test = pred.terminator();
                let TerminatorKind::SwitchInt {
                    discr: Operand::Copy(f),
                    ref targets,
                } = test.kind
                else {
                    return false;
                };
                test.source_info.scope == t.source_info.scope
                    && f.local.index() >= original.local_decls.len()
                    && f.projection.is_empty()
                    && body.local_decls[f.local].ty.is_bool()
                    && targets.target_for_value(1) == bb
                    && targets.target_for_value(0) == target
                    && bb != target
            });
        let flag = guard.is_some();
        if payload {
            // An enum field lives behind two different tests. Follow
            // the matching discriminant arm to this flag, which in turn
            // selects this exact field drop. Do not infer the active
            // variant from the source match or any supplied value.
            let Some((guard,_))=guard else{ continue };
            let [ProjectionElem::Downcast(_,v),ProjectionElem::Field(i,_)]=place.projection[..] else{continue};
            let ty::Adt(adt,_)=p.ty(&body,tcx).ty.kind() else{continue};
            let value=adt.discriminant_for_variant(tcx,v).val;
            for (split,choice) in body.basic_blocks.iter_enumerated() {
                let test=choice.terminator();
                if choice.is_cleanup || test.source_info.scope!=t.source_info.scope {continue}
                let TerminatorKind::SwitchInt{ref discr,ref targets}=test.kind else{continue};
                let Some(last)=choice.statements.last() else{continue};
                let StatementKind::Assign(a)=&last.kind else{continue};
                if !matches!(a.1,Rvalue::Discriminant(q) if q==p) || discr.place()!=Some(a.0)
                    || a.0.as_local().is_none_or(|l|l.index()<original.local_decls.len()){continue}
                let mut next=targets.target_for_value(value);
                if adt.variants().indices().any(|other|other!=v &&
                    targets.target_for_value(adt.discriminant_for_variant(tcx,other).val)==next){continue}
                for _ in 0..body.basic_blocks.len(){
                    if next==guard {
                        writeln!(out,"VARIANT_DROP {} {} {} {} {} {} {}",at.block.index(),
                            at.statement_index,v.index(),i.index(),split.index(),guard.index(),bb.index()).unwrap();
                        break
                    }
                    if body[next].is_cleanup || !body[next].statements.is_empty(){break}
                    let TerminatorKind::Goto{target}=body[next].terminator().kind else{break};
                    next=target;
                }
            }
            continue;
        }
        if interior && !p.projection.is_empty() {
            if p.projection == place.projection {
                writeln!(out, "ELABORATED {} {} {} {}", at.block.index(),
                    at.statement_index, bb.index(), u8::from(flag)).unwrap();
            }
            continue;
        }
        if interior {
            writeln!(out, "BOX_FIELD {} {} {} {} {} {}", at.block.index(), at.statement_index,
                bb.index(), place.local.index(), u8::from(flag), projection(place)).unwrap();
            continue;
        }
        if p != place {
            if flag {
                writeln!(out, "GUARDED_FIELD {} {} {} {}", at.block.index(),
                    at.statement_index, bb.index(), projection(place)).unwrap();
            } else if after_analysis {
                // This file is also compiled by the standalone oracle driver.
                // Absence of this particular flag pattern isn't proof of
                // an unconditional drop. V2 also checks initialization.
                writeln!(out, "ELABORATED_FIELD {} {} {} {}", at.block.index(),
                    at.statement_index, bb.index(), projection(place)).unwrap();
            }
            continue;
        }
        writeln!(
            out,
            "ELABORATED {} {} {} {}",
            at.block.index(),
            at.statement_index,
            bb.index(),
            u8::from(flag)
        )
        .unwrap();
    }
}

// Record the compiler-resolved target of a value-producing break.
// The printed line is a separate obligation, never a selector for a MIR path.
// Record only compiler-inserted argument borrows. An associated
// function invoked with an explicit &x is not an implicit borrow.
type Receivers = std::collections::HashMap<rustc_span::Span, Option<rustc_hir::def_id::DefId>>;
struct Expressions<'a, 'tcx>(rustc_middle::ty::TyCtxt<'tcx>, &'a mut String, &'a mut Receivers);
impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Expressions<'_, 'tcx> {
    fn visit_expr(&mut self, expr: &'tcx rustc_hir::Expr<'tcx>) {
        use rustc_hir::{ExprKind, Node};
        if let ExprKind::MethodCall(_, receiver, _, _) = expr.kind {
            use rustc_middle::ty::adjustment::{Adjust, AutoBorrow};
            let results = self.0.typeck(expr.hir_id.owner.def_id);
            let def = results.type_dependent_def_id(expr.hir_id).filter(|_| {
                results.expr_adjustments(receiver).last().is_some_and(|adj|
                    matches!(adj.kind, Adjust::Borrow(AutoBorrow::Ref(..))))
            });
            self.2.entry(expr.span).and_modify(|old| *old = None).or_insert(def);
        }
        if let ExprKind::Break(dest, Some(value)) = expr.kind {
            if let Ok(id) = dest.target_id {
                let kind = match self.0.hir_node(id) {
                    Node::Block(_) => "block",
                    Node::Expr(e) if matches!(e.kind, ExprKind::Loop(..)) => "loop",
                    _ => "unknown",
                };
                let span = value.span.source_callsite();
                let line = self
                    .0
                    .sess
                    .source_map()
                    .lookup_char_pos(expr.span.source_callsite().lo())
                    .line;
                writeln!(
                    self.1,
                    "BREAK {line} {} {} {kind}",
                    span.lo().0,
                    span.hi().0
                )
                .unwrap();
            }
        }
        rustc_hir::intravisit::walk_expr(self, expr)
    }
}
