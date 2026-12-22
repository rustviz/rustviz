//! An owner and its direct fields use the brush of the current binding.
use super::*;
use crate::facts::EndProjection;

// A column can hold unrelated bindings in sibling arms and successive
// blocks. Select an initialization using the compiler sites of the span.
// Several alternatives of an or-pattern can initialize the same local.
fn binding(cc: &ColCtx<'_>, id: SiteId) -> Option<rustc_middle::mir::Local> {
    let model = &cc.body.model;
    let point = model.sites.resolved_point(id)?;
    let order = &model.exec_order;
    let mut possible = BTreeSet::new();
    let mut found = None;
    for b in &cc.place.boundaries {
        let Some(at) = b.at else { continue };
        if !b.effects.contains(&Fx::Init) || !order.can_reach(at, point) {
            continue;
        }
        for local in boundary_own_locals(&cc.place.locals, b) {
            possible.insert(local);
            if !order.dominates(at, point) {
                continue;
            }
            if let Some((old, previous)) = found {
                if old == at && previous != local {
                    return None;
                }
                if order.dominates(at, old) {
                    continue;
                }
                if !order.dominates(old, at) {
                    return None;
                }
            }
            found = Some((at, local));
        }
    }
    // A join after an or-pattern need not have a single dominating
    // store. Require all reaching alternatives to name one binding.
    found
        .map(|(_, local)| local)
        .or_else(|| (possible.len() == 1).then(|| *possible.first().unwrap()))
}

pub(super) fn stroke(
    cc: &ColCtx<'_>,
    sites: (Option<SiteId>, Option<SiteId>),
) -> ResourceAccessPoint {
    let mut brush = cc.rap.clone();
    // A synthetic continuation after a return or break need not
    // represent a live local, even if it starts at its final move.
    let (Some(start), Some(end)) = sites else {
        return brush;
    };
    if !crate::text_oracle::v2::enabled()
        || cc.rap.is_ref()
        || cc.place.locals.len() < 2
        || !cc.rap.is_mut()
    {
        return brush;
    }
    let declarations = &cc.body.binding_mutability;
    if !cc
        .place
        .locals
        .iter()
        .any(|l| declarations.get(l) == Some(&false))
        || !cc
            .place
            .locals
            .iter()
            .any(|l| declarations.get(l) == Some(&true))
    {
        return brush;
    }
    // An immutable binding can still allow writes through a reference.
    let typed = &cc.body.model.sites.places[cc.place.place_ix.0 as usize].typed;
    if typed
        .iter()
        .flat_map(|p| &p.projection)
        .any(|p| !matches!(p, EndProjection::Field(_)))
    {
        return brush;
    }
    let Some(local) = binding(cc, start) else {
        return brush;
    };
    if declarations.get(&local) == Some(&false) && binding(cc, end) == Some(local) {
        match &mut brush {
            ResourceAccessPoint::Owner(o) => o.is_mut = false,
            ResourceAccessPoint::Struct(s) => s.is_mut = false,
            _ => {}
        }
    }
    brush
}
