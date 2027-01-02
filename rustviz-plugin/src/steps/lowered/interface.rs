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
    file: &File,
    id: DefId,
    at: Span,
) -> Check<Signature> {
    if !id.is_local() {
        return Err((FunctionItem, at));
    }
    let receiver = match tcx.def_kind(id) {
        DefKind::Fn => None,
        DefKind::AssocFn => {
            let parent = tcx.inherent_impl_of_assoc(id).ok_or((FunctionItem, at))?;
            let ty = tcx.type_of(parent).instantiate_identity().skip_norm_wip();
            if !matches!(ty.kind(),ty::Adt(def,args) if def.did().is_local() && args.is_empty()) {
                return Err((Type, at));
            }
            classify(tcx, file, ty, at)?;
            tcx.associated_item(id).is_method().then_some(ty)
        }
        _ => return Err((FunctionItem, at)),
    };
    // count and param_at include all parent parameters. In the
    // same order instantiate_identity visits the parent predicates
    // before the item's own clauses.
    let g = tcx.generics_of(id);
    if (0..g.count()).any(|index| {
        !matches!(
            g.param_at(index, tcx).kind,
            ty::GenericParamDefKind::Lifetime
        )
    }) {
        return Err((Generic, at));
    }
    let binder = tcx.fn_sig(id).instantiate_identity().skip_norm_wip();
    let sig = binder.skip_binder();
    if let Some(owner) = receiver {
        if !matches!(sig.inputs().first().map(|t| *t.kind()),
            Some(ty::Ref(_,base,mir::Mutability::Not)) if base==owner)
        {
            return Err((FunctionItem, at));
        }
    }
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
    // Keep names for the formal graph. A type query must not see
    // the late-bound regions outside the signature's binder.
    let erased = tcx.instantiate_bound_regions_with_erased(binder);
    let lifetime = |t: Ty<'tcx>, shape: Ty<'tcx>| {
        if !classify(tcx, file, shape, at)?.is_reference() {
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
        .zip(erased.inputs())
        .map(|(&t, &shape)| lifetime(t, shape))
        .collect::<Check<Vec<_>>>()?;
    let output = lifetime(sig.output(), erased.output())?;
    if sig.output().walk().filter_map(|a| a.as_region()).count() > usize::from(output.is_some()) {
        return Err((Type, at));
    }
    let mutable = sig
        .inputs()
        .iter()
        .any(|t| matches!(t.kind(), ty::Ref(_, _, mir::Mutability::Mut)));
    if matches!(sig.output().kind(), ty::Ref(_, _, mir::Mutability::Mut))
        || (mutable && sig.output().is_ref())
    {
        // Each reference input has the same late-bound lifetime as
        // the result. Keep the single receiver rule for a shared view.
        let mut pointers = sig.inputs().iter().filter(|t| t.is_ref());
        if !matches!(output, Some(Formal::Late(_)))
            || !incoming.is_empty()
            || !mutable
            || (matches!(sig.output().kind(), ty::Ref(_, _, mir::Mutability::Not))
                && pointers.clone().count() != 1)
            || !pointers.all(|t| {
                matches!(*t.kind(),
                ty::Ref(r, _, mir::Mutability::Mut) if formal(r, at).ok() == output)
            })
        {
            return Err((Type, at));
        }
    } else if mutable {
        let mut seen = BTreeSet::new();
        if g.count() != 0
            || !incoming.is_empty()
            || inputs
                .iter()
                .flatten()
                .any(|&r| !matches!(r, Formal::Late(_)) || !seen.insert(r))
        {
            return Err((Generic, at));
        }
    }
    let mut selected = vec![];
    if let Some(output) = output {
        let permanent = suppliers(&incoming, Formal::Static);
        let demand = suppliers(&incoming, output);
        for (index, r) in inputs.iter().enumerate() {
            if r.is_some_and(|r| demand.contains(&r) && !permanent.contains(&r)) {
                selected.push(index);
            }
        }
    }

    // Read the declaration index from the item arguments and from
    // the binder. No compiler region number is a declaration index.
    let mut names = BTreeMap::from([(Formal::Static, Lifetime::Static)]);
    let mut parameters = BTreeSet::new();
    let mut declare = |key, id: DefId| {
        let name = Lifetime::Parameter(id.index.as_u32());
        if !id.is_local() || !parameters.insert(name) {
            return Err((Generic, at));
        }
        names.insert(key, name);
        Ok(())
    };
    for i in 0..g.count() {
        declare(Formal::Early(i as u32), g.param_at(i, tcx).def_id)?;
    }
    for (i, var) in binder.bound_vars().iter().enumerate() {
        let ty::BoundVariableKind::Region(ty::BoundRegionKind::Named(def)) = var else {
            return Err((Generic, at));
        };
        declare(Formal::Late(i as u32), def)?;
    }
    let name = |v| names.get(&v).copied().ok_or((Generic, at));
    let mut bounds = BTreeSet::new();
    for (to, longer) in incoming {
        for from in longer {
            bounds.insert([name(from)?, name(to)?]);
        }
    }
    Ok(Signature {
        inputs: inputs
            .into_iter()
            .map(|v| v.map(name).transpose())
            .collect::<Check<_>>()?,
        output: output.map(name).transpose()?,
        parameters,
        bounds,
        selected,
    })
}
