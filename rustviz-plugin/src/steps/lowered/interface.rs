//! The instruction-side interface uses the compiler's declared type
//! and the predicates on the function item, without consulting HIR.
use super::*;

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Formal {
    Static,
    Early(u32),
    Late(u32),
}

fn formal(r: ty::Region<'_>, at: Span) -> Check<Formal> {
    match r.kind() {
        ty::ReStatic => Ok(Formal::Static),
        ty::ReEarlyParam(p) => Ok(Formal::Early(p.index)),
        ty::ReBound(ty::BoundVarIndexKind::Bound(ty::INNERMOST), b) => {
            Ok(Formal::Late(b.var.as_u32()))
        }
        _ => Err((Generic, at)),
    }
}

// Find all the formal regions forced to include a use of the given
// region. Walk towards the longer lifetime, including through bounds
// on parameters that do not occur in an input type.
fn suppliers(incoming: &BTreeMap<Formal, Vec<Formal>>, root: Formal) -> BTreeSet<Formal> {
    let mut reached = BTreeSet::new();
    let mut pending = vec![root];
    while let Some(v) = pending.pop() {
        if reached.insert(v) {
            pending.extend(incoming.get(&v).into_iter().flatten());
        }
    }
    reached
}

pub(in crate::steps) fn signature<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: DefId,
    at: Span,
) -> Check<Vec<usize>> {
    if !id.is_local() {
        return Err((FunctionItem, at));
    }
    match tcx.def_kind(id) {
        DefKind::Fn => {}
        DefKind::AssocFn if !tcx.associated_item(id).is_method() => {
            let parent = tcx.inherent_impl_of_assoc(id).ok_or((FunctionItem, at))?;
            if tcx.generics_of(parent).count() != 0
                || !tcx
                    .predicates_of(parent)
                    .instantiate_identity(tcx)
                    .predicates
                    .is_empty()
            {
                return Err((Generic, at));
            }
            let ty = tcx.type_of(parent).instantiate_identity().skip_norm_wip();
            if !matches!(ty.kind(),ty::Adt(def,args) if def.did().is_local() && args.is_empty()) {
                return Err((Type, at));
            }
            classify(tcx, ty, at)?;
        }
        _ => return Err((FunctionItem, at)),
    }
    let g = tcx.generics_of(id);
    if (0..g.count()).any(|index| {
        !matches!(
            g.param_at(index, tcx).kind,
            ty::GenericParamDefKind::Lifetime
        )
    }) {
        return Err((Generic, at));
    }
    let sig = tcx
        .fn_sig(id)
        .instantiate_identity()
        .skip_norm_wip()
        .skip_binder();
    if !sig.is_fn_trait_compatible() || tcx.is_const_fn(id) {
        return Err((Header, at));
    }
    let mut incoming = BTreeMap::<_, Vec<_>>::new();
    for predicate in tcx.predicates_of(id).instantiate_identity(tcx).predicates {
        let Some(ty::ClauseKind::RegionOutlives(ty::OutlivesPredicate(a, b))) =
            predicate.skip_norm_wip().kind().no_bound_vars()
        else {
            return Err((Generic, at));
        };
        incoming
            .entry(formal(b, at)?)
            .or_default()
            .push(formal(a, at)?);
    }
    let lifetime = |t: Ty<'tcx>| {
        if !classify(tcx, t, at)?.is_reference() {
            return Ok(None);
        }
        let ty::Ref(r, _, _) = *t.kind() else {
            return Err((Type, at));
        };
        formal(r, at).map(Some)
    };
    let inputs = sig
        .inputs()
        .iter()
        .map(|&t| lifetime(t))
        .collect::<Check<Vec<_>>>()?;
    if matches!(sig.output().kind(), ty::Ref(_, _, mir::Mutability::Mut)) {
        return Err((Type, at));
    }
    if sig
        .inputs()
        .iter()
        .any(|t| matches!(t.kind(), ty::Ref(_, _, mir::Mutability::Mut)))
    {
        let mut seen = BTreeSet::new();
        if sig.output().is_ref()
            || !incoming.is_empty()
            || inputs
                .iter()
                .flatten()
                .any(|&r| !matches!(r, Formal::Late(_)) || !seen.insert(r))
        {
            return Err((Generic, at));
        }
    }
    let Some(output) = lifetime(sig.output())? else {
        return Ok(vec![]);
    };
    let permanent = suppliers(&incoming, Formal::Static);
    let demand = suppliers(&incoming, output);
    Ok(inputs
        .into_iter()
        .enumerate()
        .filter_map(|(index, r)| {
            let r = r?;
            (demand.contains(&r) && !permanent.contains(&r)).then_some(index)
        })
        .collect())
}
