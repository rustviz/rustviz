//! An instantiated lifetime can carry a loan past a call even when the
//! callee never stores the supplied reference. Trace MIR writes separately.
use rustc_hir::def_id::DefId;
use rustc_middle::mir::{BasicBlock, Body, BorrowKind, Local, Location, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind, START_BLOCK};
use rustc_middle::ty::{TyCtxt, TyKind};
use rustc_span::Symbol;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::rows::real_successor_blocks;
use super::call_relationships::{Projection, project, projection};

/// An available, straight-line body can establish that the receiver
/// is untouched even when its lifetimes accept the argument's loan.
pub(super) fn no_indirect_writes(tcx: TyCtxt<'_>, def: DefId) -> bool {
    let Some(local) = def.as_local() else { return false };
    if !tcx.is_mir_available(def) || tcx.trait_of_assoc(def).is_some() { return false; }
    let body = &rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, local).body;
    let block = &body[START_BLOCK];
    matches!(block.terminator().kind, TerminatorKind::Return) && block.statements.iter().all(|st| match &st.kind {
        StatementKind::Assign(a) => !a.0.is_indirect(),
        StatementKind::StorageLive(_) | StatementKind::StorageDead(_) | StatementKind::FakeRead(_) | StatementKind::Nop => true,
        _ => false,
    })
}

/// The formal receiver type shares a lifetime or reference-carrying
/// parameter with these inputs. A receiver which already holds a loan
/// needs this independent evidence before the call can be said to keep it.
pub(super) fn receiver_ties<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    callee: Option<(DefId, rustc_middle::ty::GenericArgsRef<'tcx>)>,
) -> BTreeSet<usize> {
    use rustc_middle::ty::GenericArgKind;
    let Some((def, actual)) = callee else { return BTreeSet::new() };
    let (def, actual) = rustc_middle::ty::Instance::try_resolve(tcx, body.typing_env(tcx), def, actual)
        .ok().flatten().filter(|instance| matches!(instance.def, rustc_middle::ty::InstanceKind::Item(_))
            && matches!(tcx.def_kind(instance.def_id()), rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn))
        .map_or((def, actual), |instance| (instance.def_id(), instance.args));
    let sig = tcx.fn_sig(def).instantiate_identity().skip_norm_wip();
    let sig = tcx.liberate_late_bound_regions(def, sig);
    let Some(TyKind::Ref(_, receiver, m)) = sig.inputs().first().map(|ty| ty.kind()) else { return BTreeSet::new() };
    if !m.is_mut() { return BTreeSet::new(); }
    let mut regions = HashSet::new();
    let mut types = BTreeSet::new();
    for arg in receiver.walk() {
        match arg.kind() {
            GenericArgKind::Lifetime(region) if !region.is_static() => { regions.insert(region); }
            GenericArgKind::Type(ty) => if let TyKind::Param(index) = ty.kind() {
                if actual.get(index.index as usize).is_some_and(|arg| arg.walk().any(|arg| matches!(arg.kind(), GenericArgKind::Lifetime(_)))) {
                    types.insert(index.index);
                }
            },
            _ => {}
        }
    }
    loop {
        let before = regions.len();
        for (clause, _) in declared_bounds(tcx, def) {
            if let Some(bound) = clause.as_region_outlives_clause() {
                let rustc_middle::ty::OutlivesPredicate(from, to) = bound.skip_binder();
                if !from.is_static() && regions.contains(&to) { regions.insert(from); }
            }
        }
        if regions.len() == before { break; }
    }
    sig.inputs().iter().enumerate().skip(1).filter(|(_, input)| input.walk().any(|arg| match arg.kind() {
        GenericArgKind::Lifetime(region) => regions.contains(&region),
        GenericArgKind::Type(ty) => matches!(ty.kind(), TyKind::Param(index) if types.contains(&index.index)),
        _ => false,
    })).map(|(index, _)| index).collect()
}

/// What a call's result can borrow from, by the callee's signature alone,
/// never its body: rustc's `fn_sig` states the lifetimes the elision rules
/// give (a single reference input, `&self`) and the explicit ones, and
/// `predicates_of` the declared outlives bounds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ResultTie {
    /// The inputs whose types carry a lifetime of the result's component
    /// at the path, or one that outlives it (`'static` does): the loans
    /// they carry can live on in the result.
    pub inputs: BTreeSet<usize>,
    /// The component is a reference, and these are the inputs it can point
    /// into: each is a reference with the component's lifetime (or one
    /// outliving it) whose referent holds no reference that could lead to
    /// a value of the component's pointee type. Empty when the signature
    /// doesn't fix that (`fn f<'a>(v: &'a Vec<&'a str>) -> &'a str` can
    /// return what an element points to).
    pub referents: BTreeSet<usize>,
    /// The resolved callee is the standard library's (`core`, `alloc`,
    /// `std`). A signature alone allows `'static` data in place of what
    /// it ties (a `DerefMut` that returns `Box::leak`ed memory): only the
    /// standard library's documented views are read as pointing into
    /// their referents, never this crate's code, whose bodies say more.
    pub library: bool,
}

/// The signature ties of the result of the call `func(args)`, written to
/// `destination`, for its component at `path` (`[]`: the whole result;
/// `Option<&T>`'s payload: `[Variant(1), Field(0)]`).
pub(crate) fn result_ties<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    func: &Operand<'tcx>,
    args: &[rustc_span::Spanned<Operand<'tcx>>],
    destination: Place<'tcx>,
    path: &[Projection],
) -> Option<ResultTie> {
    use rustc_middle::ty::{GenericArgKind, Region, Ty};
    let (def, actual) = func.const_fn_def()?;
    // (A closure's `Fn*` call: its result comes from the closure's body.)
    if super::call_relationships::kind(tcx, Some(def)).is_callable() { return None; }
    let (def, actual) = rustc_middle::ty::Instance::try_resolve(tcx, body.typing_env(tcx), def, actual)
        .ok().flatten().filter(|instance| matches!(instance.def, rustc_middle::ty::InstanceKind::Item(_))
            && matches!(tcx.def_kind(instance.def_id()), rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn))
        .map_or((def, actual), |instance| (instance.def_id(), instance.args));
    let sig = tcx.fn_sig(def).instantiate_identity().skip_norm_wip();
    let sig = tcx.liberate_late_bound_regions(def, sig);
    if sig.c_variadic() || sig.inputs().len() != args.len() { return None; }
    // The component's formal type, by the path's variant and field indices.
    let mut component = sig.output();
    let mut variant = None;
    for step in path {
        component = match (step, component.kind()) {
            (&Projection::Variant(v), TyKind::Adt(adt, _)) if adt.is_enum() => { variant = Some(v); continue }
            (&Projection::Field(f), TyKind::Adt(adt, formal)) => {
                let fields = &adt.variant(rustc_abi::VariantIdx::from_usize(variant.take().unwrap_or(0))).fields;
                fields.get(rustc_abi::FieldIdx::from_usize(f))?.ty(tcx, formal)
            }
            (&Projection::Field(f), TyKind::Tuple(fields)) => *fields.get(f)?,
            _ => return None,
        };
    }
    let actual_component = project(tcx, body, destination, path)?.ty(&body.local_decls, tcx).ty;
    // (A type parameter whose instantiation holds no lifetime carries no loan.)
    let carries_regions = |index: u32| actual.get(index as usize)
        .is_some_and(|arg| arg.walk().any(|arg| matches!(arg.kind(), GenericArgKind::Lifetime(_))));
    let predicates = declared_bounds(tcx, def);
    // The lifetimes `regions` and those the declared bounds make outlive
    // one of them; the type parameters bounded by one of them.
    let close = |mut regions: HashSet<Region<'tcx>>, mut types: BTreeSet<u32>| {
        loop {
            let before = (regions.len(), types.len());
            for (clause, _) in predicates.iter() {
                if let Some(bound) = clause.as_region_outlives_clause() {
                    let rustc_middle::ty::OutlivesPredicate(from, to) = bound.skip_binder();
                    if regions.contains(&to) { regions.insert(from); }
                }
                if let Some(bound) = clause.as_type_outlives_clause() {
                    let rustc_middle::ty::OutlivesPredicate(ty, to) = bound.skip_binder();
                    if let TyKind::Param(param) = ty.kind() {
                        if regions.contains(&to) && carries_regions(param.index) { types.insert(param.index); }
                    }
                }
            }
            if (regions.len(), types.len()) == before { break; }
        }
        (regions, types)
    };
    let mentions = |ty: Ty<'tcx>, (regions, types): &(HashSet<Region<'tcx>>, BTreeSet<u32>)| ty.walk().any(|arg| match arg.kind() {
        GenericArgKind::Lifetime(region) => region.is_static() || regions.contains(&region),
        GenericArgKind::Type(ty) => matches!(ty.kind(), TyKind::Param(p) if types.contains(&p.index)),
        _ => false,
    });
    let mut regions = HashSet::new();
    let mut types = BTreeSet::new();
    for arg in component.walk() {
        match arg.kind() {
            GenericArgKind::Lifetime(region) if !region.is_static() => { regions.insert(region); }
            GenericArgKind::Type(ty) => if let TyKind::Param(p) = ty.kind() {
                if carries_regions(p.index) { types.insert(p.index); }
            },
            _ => {}
        }
    }
    let library = !def.is_local() && matches!(tcx.crate_name(def.krate).as_str(), "core" | "alloc" | "std");
    if regions.is_empty() && types.is_empty() { return Some(ResultTie { library, ..ResultTie::default() }); }
    let all = close(regions, types);
    let inputs: BTreeSet<usize> = sig.inputs().iter().enumerate().filter(|(_, input)| mentions(**input, &all)).map(|(i, _)| i).collect();
    // Where the component reference can point: the inputs its own
    // lifetime ties, when each is a reference with that lifetime whose
    // referent can't lead to the pointee elsewhere.
    let mut referents = BTreeSet::new();
    if let (TyKind::Ref(region, _, _), TyKind::Ref(_, pointee, _)) = (component.kind(), actual_component.kind()) {
        let own = close(HashSet::from([*region]), BTreeSet::new());
        let tied: Vec<usize> = sig.inputs().iter().enumerate().filter(|(_, input)| mentions(**input, &own)).map(|(i, _)| i).collect();
        let pointee = tcx.erase_and_anonymize_regions(*pointee);
        let names = |i: usize| {
            let TyKind::Ref(outer, formal, _) = sig.inputs()[i].kind() else { return false };
            let TyKind::Ref(_, referent, _) = args[i].node.ty(&body.local_decls, tcx).kind() else { return false };
            (outer.is_static() || own.0.contains(outer)) && !mentions(*formal, &own)
                && !may_lead_to(tcx, *referent, pointee)
        };
        if !tied.is_empty() && tied.iter().all(|&i| names(i)) { referents.extend(tied); }
    }
    Some(ResultTie { inputs, referents, library })
}

/// The bounds declared on `def` and on the items around it: a method's
/// own `where` clauses and its impl's or trait's (`impl<'a, 'b: 'a> S<'a,
/// 'b> { fn f(..) }`), which `predicates_of(def).predicates` leaves out.
fn declared_bounds<'tcx>(tcx: TyCtxt<'tcx>, def: rustc_hir::def_id::DefId) -> Vec<(rustc_middle::ty::Clause<'tcx>, rustc_span::Span)> {
    let mut out = Vec::new();
    let mut next = Some(def);
    while let Some(id) = next {
        let predicates = tcx.predicates_of(id);
        out.extend(predicates.predicates.iter().copied());
        next = predicates.parent;
    }
    out
}

/// Whether a place of type `pointee` might be reached from a value of type
/// `ty` by following a reference (or a pointer) in it, rather than lie in
/// its own data (a `Vec`'s or `Box`'s heap data is its own). A type that
/// could hide a reference (a type parameter, an alias, a trait object, a
/// closure, an ADT with lifetime parameters) might lead anywhere.
fn may_lead_to<'tcx>(tcx: TyCtxt<'tcx>, ty: rustc_middle::ty::Ty<'tcx>, pointee: rustc_middle::ty::Ty<'tcx>) -> bool {
    match *ty.kind() {
        TyKind::Ref(_, inner, _) => owns(tcx, inner, pointee, &mut Vec::new()) || may_lead_to(tcx, inner, pointee),
        TyKind::Bool | TyKind::Char | TyKind::Int(_) | TyKind::Uint(_) | TyKind::Float(_) | TyKind::Str | TyKind::Never => false,
        TyKind::Array(elem, _) | TyKind::Slice(elem) => may_lead_to(tcx, elem, pointee),
        TyKind::Tuple(fields) => fields.iter().any(|f| may_lead_to(tcx, f, pointee)),
        TyKind::Adt(adt, args) => tcx.generics_of(adt.did()).own_params.iter()
            .any(|p| matches!(p.kind, rustc_middle::ty::GenericParamDefKind::Lifetime))
            || args.types().any(|t| may_lead_to(tcx, t, pointee)),
        _ => true,
    }
}

/// Whether a value of type `ty` holds another value of its own type in its
/// own data (`struct Node { children: Vec<Node> }`): a place of that type
/// inside it need not be the value itself.
pub(crate) fn nests_itself<'tcx>(tcx: TyCtxt<'tcx>, ty: rustc_middle::ty::Ty<'tcx>) -> bool {
    let ty = tcx.erase_and_anonymize_regions(ty);
    let mut seen = vec![ty];
    match *ty.kind() {
        TyKind::Array(elem, _) | TyKind::Slice(elem) => owns(tcx, elem, ty, &mut seen),
        TyKind::Tuple(fields) => fields.iter().any(|f| owns(tcx, f, ty, &mut seen)),
        TyKind::Adt(adt, args) if adt.did().is_local() => adt.all_fields().any(|f| owns(tcx, f.ty(tcx, args), ty, &mut seen)),
        TyKind::Adt(_, args) => args.types().any(|t| owns(tcx, t, ty, &mut seen)),
        _ => false,
    }
}

/// Whether a value of type `ty` holds a place of type `pointee` in its own
/// data: itself, a field (of this crate's types; a library type's by its
/// type arguments), an element.
fn owns<'tcx>(tcx: TyCtxt<'tcx>, ty: rustc_middle::ty::Ty<'tcx>, pointee: rustc_middle::ty::Ty<'tcx>,
    seen: &mut Vec<rustc_middle::ty::Ty<'tcx>>) -> bool {
    let ty = tcx.erase_and_anonymize_regions(ty);
    if ty == pointee { return true; }
    if seen.contains(&ty) { return false; }
    seen.push(ty);
    let found = match *ty.kind() {
        TyKind::Array(elem, _) | TyKind::Slice(elem) => owns(tcx, elem, pointee, seen),
        TyKind::Tuple(fields) => fields.iter().any(|f| owns(tcx, f, pointee, seen)),
        TyKind::Adt(adt, args) if adt.did().is_local() => adt.all_fields().any(|f| owns(tcx, f.ty(tcx, args), pointee, seen)),
        TyKind::Adt(_, args) => args.types().any(|t| owns(tcx, t, pointee, seen)),
        _ => false,
    };
    seen.pop();
    found
}

/// A source argument whose value may be written behind a destination argument.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Store {
    pub destination: usize,
    pub projection: Vec<Projection>,
    pub source: usize,
    pub through_source: Option<Vec<Projection>>,
    /// This effect replaces the complete destination on every normal return.
    pub replaces: bool,
    /// This input is installed on every normal return (including appends).
    pub guaranteed: bool,
    /// Installation is through Vec::extend, so the input has to yield items.
    pub iterator: bool,
}

pub(super) fn argument_stores(tcx: TyCtxt<'_>, def: DefId) -> BTreeSet<Store> {
    stores(tcx, def, &mut std::collections::HashSet::new())
}

pub(super) fn resolved_callee<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>,
    callee: Option<(DefId, rustc_middle::ty::GenericArgsRef<'tcx>)>,
) -> Option<DefId> {
    let (def, args) = callee?;
    if tcx.trait_of_assoc(def).is_none() { return Some(def); }
    let instance = rustc_middle::ty::Instance::try_resolve(tcx, body.typing_env(tcx), def, args).ok().flatten()?;
    matches!(instance.def, rustc_middle::ty::InstanceKind::Item(_)).then(|| instance.def_id())
}

/// Recognize the resolved standard Vec operation. A call on an arbitrary
/// type with the same method name or lifetime signature proves no write.
pub(super) fn vec_method<'tcx>(tcx: TyCtxt<'tcx>, def: DefId) -> Option<Symbol> {
    let imp = tcx.impl_of_assoc(def)?;
    if tcx.type_of(imp).instantiate_identity().skip_norm_wip().ty_adt_def()
        .is_none_or(|adt| adt.did().krate != imp.krate || !tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did())) {
        return None;
    }
    Some(tcx.item_name(def))
}

fn vec_append(tcx: TyCtxt<'_>, def: DefId) -> Option<bool> {
    match vec_method(tcx, def)?.as_str() {
        "push" => Some(false),
        "extend" => Some(true),
        _ => None,
    }
}

fn stores<'tcx>(tcx: TyCtxt<'tcx>, def: DefId, active: &mut std::collections::HashSet<DefId>) -> BTreeSet<Store> {
    if tcx.is_diagnostic_item(Symbol::intern("mem_replace"), def) {
        return BTreeSet::from([Store { destination: 0, projection: Vec::new(), source: 1, through_source: None, replaces: true, guaranteed: true, iterator: false }]);
    }
    if tcx.is_diagnostic_item(Symbol::intern("mem_swap"), def) {
        return BTreeSet::from([
            Store { destination: 0, projection: Vec::new(), source: 1, through_source: Some(Vec::new()), replaces: true, guaranteed: true, iterator: false },
            Store { destination: 1, projection: Vec::new(), source: 0, through_source: Some(Vec::new()), replaces: true, guaranteed: true, iterator: false },
        ]);
    }
    if let Some(iterator) = vec_append(tcx, def) {
        return BTreeSet::from([Store { destination: 0, projection: Vec::new(), source: 1, through_source: None, replaces: false, guaranteed: true, iterator }]);
    }
    let Some(local) = def.as_local() else { return BTreeSet::new() };
    if !tcx.is_mir_available(def) || !active.insert(def) {
        return BTreeSet::new();
    }
    let body = &rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, local).body;
    let mut seen = BTreeSet::new();
    let mut work = vec![START_BLOCK];
    while let Some(bb) = work.pop() {
        if seen.insert(bb) {
            work.extend(real_successor_blocks(body, bb));
        }
    }

    // Only follow direct locals with one definition. Indirect writes and
    // projected reads carry more information than this summary tracks.
    let mut defs = vec![None; body.local_decls.len()];
    let mut written = BTreeSet::new();
    let mut record = |dest: Place<'tcx>, rhs: Option<&'tcx Rvalue<'tcx>>| {
        if !dest.is_indirect() {
            let first = written.insert(dest.local);
            defs[dest.local.index()] = rhs.filter(|_| first && dest.projection.is_empty());
        }
    };
    for &bb in &seen {
        let data = &body.basic_blocks[bb];
        for stmt in &data.statements {
            if let StatementKind::Assign(a) = &stmt.kind {
                record(a.0, Some(&a.1));
            }
        }
        if let TerminatorKind::Call { destination, .. } = data.terminator().kind {
            record(destination, None);
        }
    }

    let source = |p| source_parameter(tcx, body, &defs, &written, p);
    let target = |p| {
        let dest = super::body::resolve_write_deref(tcx, body, p);
        let [ProjectionElem::Deref, rest @ ..] = dest.projection.as_slice() else { return None };
        let ty = body.local_decls[dest.local].ty;
        let TyKind::Ref(_, pointee, m) = ty.kind() else { return None };
        if !m.is_mut() || !rest.is_empty() && pointee.is_ref() || rest.contains(&ProjectionElem::Deref)
            || !(1..=body.arg_count).contains(&dest.local.index()) || written.contains(&dest.local) {
            return None;
        }
        Some((dest.local.index() - 1, projection(rest)?))
    };
    // A single straight-line write of a parameter's value is a strong
    // update. Otherwise this summary only establishes possible writes.
    let one_write = seen.len() == 1 && matches!(body[START_BLOCK].terminator().kind, TerminatorKind::Return)
        && body[START_BLOCK].statements.iter().filter(|st| matches!(&st.kind,
            StatementKind::Assign(a) if a.0.is_indirect())).count() == 1
        && body[START_BLOCK].statements.iter().all(|st| !matches!(&st.kind,
            StatementKind::Assign(a) if matches!(a.1, Rvalue::RawPtr(..))));
    // A linear forwarding body can append several arguments in sequence.
    // Follow its normal path through Vec appends and no other side effects.
    let only_appends = seen.iter().any(|&bb| matches!(body[bb].terminator().kind, TerminatorKind::Return))
        && seen.iter().all(|&bb| {
        let data = &body[bb];
        data.statements.iter().all(|st| !matches!(&st.kind,
            StatementKind::Assign(a) if a.0.is_indirect() || matches!(a.1, Rvalue::RawPtr(..))))
            && match &data.terminator().kind {
                TerminatorKind::Call { func, target: Some(_), .. } =>
                    resolved_callee(tcx, body, func.const_fn_def()).and_then(|def| vec_append(tcx, def)).is_some(),
                TerminatorKind::Goto { .. } | TerminatorKind::Return => true,
                // Before drop elaboration a moved argument can still
                // have a syntactic Drop terminator on the normal path.
                TerminatorKind::Drop { place, .. } if place.as_local().is_some_and(|local| !written.contains(&local)) =>
                    seen.iter().any(|&pred| body.basic_blocks.dominators().dominates(pred, bb)
                        && body[pred].statements.iter().any(|st| matches!(&st.kind,
                            StatementKind::Assign(a) if matches!(a.1, Rvalue::Use(Operand::Move(src)) if src == *place)))),
                _ => false,
            }
    });
    let mut result = BTreeSet::new();
    for &bb in &seen {
        let data = &body.basic_blocks[bb];
        for stmt in &data.statements {
            if let StatementKind::Assign(a) = &stmt.kind {
                if let Some((destination, projection)) = target(a.0) {
                    let dest_ty = tcx.erase_and_anonymize_regions(a.0.ty(&body.local_decls, tcx).ty);
                    result.extend(value_places(tcx, body, &a.1).into_iter().filter_map(source)
                        .map(|src| {
                            let param_ty = tcx.erase_and_anonymize_regions(body.local_decls[Local::from_usize(src + 1)].ty);
                            let replaces = one_write && matches!(&a.1, Rvalue::Use(_)) && param_ty == dest_ty;
                            Store { destination, projection: projection.clone(), source: src, through_source: None, replaces, guaranteed: replaces, iterator: false }
                        }));
                }
            }
        }
        if let TerminatorKind::Call { func, args, target: Some(_), .. } = &data.terminator().kind {
            let Some(callee) = resolved_callee(tcx, body, func.const_fn_def()) else { continue };
            for Store { destination, projection, source: argument, through_source, guaranteed, iterator, .. } in stores(tcx, callee, active) {
                let operand = |index: usize| args.get(index).and_then(|a| a.node.place());
                let Some((destination, projection)) = operand(destination)
                    .and_then(|p| project(tcx, body, tcx.mk_place_deref(p), &projection)).and_then(target) else { continue };
                let Some(arg) = operand(argument) else { continue };
                let src = match through_source {
                    Some(path) => project(tcx, body, tcx.mk_place_deref(arg), &path)
                        .and_then(target).map(|(index, path)| (index, Some(path))),
                    None => source(arg).map(|index| (index, None)),
                };
                let Some((source, through_source)) = src else { continue };
                let preserves_iterator = !iterator || tcx.erase_and_anonymize_regions(arg.ty(&body.local_decls, tcx).ty)
                    == tcx.erase_and_anonymize_regions(body.local_decls[Local::from_usize(source + 1)].ty);
                result.insert(Store { destination, projection, source, through_source, replaces: false,
                    guaranteed: guaranteed && only_appends && preserves_iterator, iterator });
            }
        }
    }
    active.remove(&def);
    result
}

fn value_places<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, value: &Rvalue<'tcx>) -> Vec<Place<'tcx>> {
    match value {
        Rvalue::Use(o) | Rvalue::Cast(_, o, _) => o.place().into_iter().collect(),
        Rvalue::Ref(_, _, place) => {
            let place = super::body::resolve_write_deref(tcx, body, *place);
            if place.projection.as_slice() == [ProjectionElem::Deref] {
                vec![Place::from(place.local)]
            } else {
                Vec::new()
            }
        }
        Rvalue::Aggregate(_, ops) => ops.iter().filter_map(Operand::place).collect(),
        _ => Vec::new(),
    }
}

fn source_parameter<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, defs: &[Option<&Rvalue<'tcx>>], written: &BTreeSet<Local>, place: Place<'tcx>,
) -> Option<usize> {
    let mut current = place;
    let mut seen = BTreeSet::new();
    loop {
        if current.is_indirect() {
            current = super::body::resolve_write_deref(tcx, body, current);
        }
        if !current.projection.is_empty() || !seen.insert(current.local) { return None; }
        let index = current.local.index();
        if index > 0 && index <= body.arg_count && !written.contains(&current.local) {
            return Some(index - 1);
        }
        let sources = value_places(tcx, body, defs[index]?);
        let [source] = sources.as_slice() else { return None };
        current = *source;
    }
}

/// Resolve the mutable operand of a swap to its caller storage. Follow
/// reaching pointer definitions, including a borrow staged in a tuple.
pub(super) fn swap_slot<'tcx>(
    stores: &super::repoints::IncomingStores<'_, 'tcx>,
    paths: &super::holder_path::HolderPath<'_, 'tcx>,
    mut at: Location,
    mut place: Place<'tcx>,
) -> Option<Place<'tcx>> {
    let mut seen = HashSet::new();
    while seen.insert((at, place)) {
        let Some(i) = place.projection.iter().position(|step| step == ProjectionElem::Deref) else {
            return stores.slot_before(at, place);
        };
        let tcx = stores.tcx;
        let pointer = Place { local: place.local, projection: tcx.mk_place_elems(&place.projection[..i]) };
        let incoming = stores.definitions(at, pointer);
        if incoming.unknown || incoming.argument || incoming.uninitialized || incoming.sites.len() != 1 {
            return None;
        }
        at = incoming.sites.first()?.at;
        let StatementKind::Assign(write) = &stores.body[at.block].statements.get(at.statement_index)?.kind else { return None };
        let rest = &place.projection[i + 1..];
        place = match write.1 {
            Rvalue::Ref(_, BorrowKind::Mut { .. }, borrowed) if write.0.projection.len() == i =>
                borrowed.project_deeper(rest, tcx),
            _ => paths.direct_source(&write.1, &place.projection[write.0.projection.len()..])?,
        };
    }
    None
}

pub(super) fn writable_addresses<'tcx>(body: &Body<'tcx>) -> Vec<(Location, Place<'tcx>)> {
    body.basic_blocks.iter_enumerated().flat_map(|(block, data)| {
        data.statements.iter().enumerate().filter_map(move |(statement_index, stmt)| {
            let StatementKind::Assign(assign) = &stmt.kind else { return None };
            match assign.1 {
                Rvalue::Ref(_, BorrowKind::Mut { .. }, place) | Rvalue::RawPtr(_, place) =>
                    Some((Location { block, statement_index }, place)),
                _ => None,
            }
        })
    }).collect()
}

/// Is an address of this slot available on a path to the instruction?
/// A later borrow made for the swap itself is irrelevant on acyclic paths.
fn previously_exposed(
    body: &Body<'_>, runs: &BTreeSet<BasicBlock>, at: Location, place: Place<'_>,
    addresses: &[(Location, Place<'_>)],
) -> bool {
    let sites: Vec<_> = addresses.iter().filter(|(loc, p)| runs.contains(&loc.block) && overlaps(place, *p))
        .map(|(loc, _)| *loc).collect();
    if sites.is_empty() { return false; }
    let mut work = vec![at];
    let mut seen = BTreeSet::new();
    while let Some(point) = work.pop() {
        if !seen.insert(point) { continue; }
        if sites.iter().any(|loc| loc.block == point.block && loc.statement_index < point.statement_index) {
            return true;
        }
        work.extend(body.basic_blocks.predecessors()[point.block].iter().copied()
            .filter(|bb| runs.contains(bb) && real_successor_blocks(body, *bb).contains(&point.block))
            .map(|bb| body.terminator_loc(bb)));
    }
    false
}

fn overlaps(a: Place<'_>, b: Place<'_>) -> bool {
    a.local == b.local && !a.projection.iter().zip(b.projection.iter()).any(|(a, b)| match (a, b) {
        (ProjectionElem::Field(a, _), ProjectionElem::Field(b, _)) => a != b,
        (ProjectionElem::Downcast(_, a), ProjectionElem::Downcast(_, b)) => a != b,
        _ => false,
    })
}

/// Prove a prefix of a place. An index local can hold a different value
/// at the read and the write, even when both use the same MIR local.
fn definite_prefix<'tcx>(place: Place<'tcx>, prefix: Place<'tcx>) -> bool {
    place.local == prefix.local && place.projection.len() >= prefix.projection.len()
        && place.projection.iter().zip(prefix.projection.iter()).all(|(a, b)| match (a, b) {
            (ProjectionElem::Field(a, _), ProjectionElem::Field(b, _)) => a == b,
            (ProjectionElem::Downcast(_, a), ProjectionElem::Downcast(_, b)) => a == b,
            (ProjectionElem::ConstantIndex { .. }, ProjectionElem::ConstantIndex { .. }) => a == b,
            _ => false,
        })
}

/// Trace a concrete reference back through the caller's assignments and
/// strong call writes. Borrowck origins can include a loan from a value
/// that an earlier call replaced. Keep that loan as a constraint, but
/// never use it to identify the reference stored by this call.
pub(super) fn reaching_issue<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    runs: &BTreeSet<BasicBlock>,
    mut at: Location,
    mut place: Place<'tcx>,
    stores: &BTreeMap<Location, Vec<(Place<'tcx>, Place<'tcx>)>>,
    addresses: &[(Location, Place<'tcx>)],
) -> Option<Location> {
    let mut seen = HashSet::new();
    while seen.insert((at, place)) && !place.is_indirect() {
        let block = &body[at.block];
        for (index, stmt) in block.statements[..at.statement_index].iter().enumerate().rev() {
            let StatementKind::Assign(a) = &stmt.kind else {
                if matches!(stmt.kind, StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if l == place.local) {
                    return None;
                }
                continue;
            };
            let destination = super::body::resolve_write_deref(tcx, body, a.0);
            if destination.is_indirect() { return None; }
            if !overlaps(place, destination) { continue; }
            if !definite_prefix(place, destination) {
                return None;
            }
            let suffix = &place.projection[destination.projection.len()..];
            match &a.1 {
                Rvalue::Use(operand) => place = operand.place()?.project_deeper(suffix, tcx),
                Rvalue::Ref(_, _, borrowed) if suffix.is_empty() => {
                    if borrowed.projection.as_slice() == [ProjectionElem::Deref] && body.local_decls[borrowed.local].ty.is_ref() {
                        place = Place::from(borrowed.local);
                    } else {
                        return Some(Location { statement_index: index, ..at });
                    }
                }
                _ => return None,
            }
        }
        let mut predecessors = body.basic_blocks.predecessors()[at.block].iter().copied()
            .filter(|&bb| runs.contains(&bb) && real_successor_blocks(body, bb).contains(&at.block));
        let prev = predecessors.next()?;
        if predecessors.next().is_some() { return None; }
        at = body.terminator_loc(prev);
        let exposed = || previously_exposed(body, runs, at, place, addresses);
        match &body[prev].terminator().kind {
            TerminatorKind::Call { destination, args, .. } => {
                if destination.is_indirect() || overlaps(place, *destination) { return None; }
                let mut writes = stores.get(&at).into_iter().flatten().filter(|(dest, _)| overlaps(place, *dest));
                if let Some((dest, source)) = writes.next() {
                    if writes.next().is_some() || !definite_prefix(place, *dest) { return None; }
                    place = source.project_deeper(&place.projection[dest.projection.len()..], tcx);
                } else if (args.is_empty() || args.iter().any(|arg| {
                    let ty = arg.node.ty(&body.local_decls, tcx);
                    // A writable pointer can travel inside an aggregate.
                    // Only a resolved, disjoint top-level pointer rules
                    // out a write through that operand.
                    if ty.is_mutable_ptr() && ty.builtin_deref(true).is_some_and(|ty| ty.is_primitive() || ty.is_ref()) {
                        let Some(arg) = arg.node.place() else { return true };
                        let written = super::body::resolve_write_deref(tcx, body, tcx.mk_place_deref(arg));
                        written.is_indirect() || overlaps(place, written)
                    } else {
                        !ty.is_primitive()
                    }
                })) && exposed() {
                    return None;
                }
            }
            TerminatorKind::Drop { place: dropped, .. }
                if overlaps(place, *dropped) || exposed() && dropped.ty(&body.local_decls, tcx).ty.needs_drop(tcx, body.typing_env(tcx)) =>
                return None,
            _ => {}
        }
    }
    None
}
