//! Projected fields of a reference binding have a storage interval of
//! their own in the model. A local borrow can end earlier. Keep the
//! storage boundaries and stop drawing access to the old referent.

use super::{BodyColumns, ColCtx, ColumnIndex, Fx, PlaceId, ResourceAccessPoint};
use crate::facts::EndProjection;

pub(super) fn release(
    cc: &ColCtx<'_>,
    columns: &BodyColumns<'_>,
    table: &crate::facts::table::StateTable,
) -> Option<usize> {
    let ResourceAccessPoint::Owner(owner) = cc.rap else {
        return None;
    };
    let via = owner.borrowed_via?;
    let model = &cc.body.model;
    let [field] = model.sites.places[cc.place.place_ix.0 as usize]
        .typed
        .as_slice()
    else {
        return None;
    };
    if !matches!(field.projection.first(), Some(EndProjection::Deref))
        || !matches!(field.projection.last(), Some(EndProjection::Field(_)))
    {
        return None;
    }
    let root = PlaceId::local(field.local);
    let reference = columns.column_for_place(cc.body.function.body, &root)?;
    if via != *reference.hash() || !reference.is_ref() || model.params.contains_key(&root) {
        return None;
    }
    let parent = model.place_at(&root)?;
    // Use all of the parent's legs, including those that this field
    // does not split into. A first use ending on one arm or a temporary
    // gap before a reassignment cannot shorten another live interval.
    let cover = &parent.plan.cover;
    let end = cover
        .iter()
        .filter(|s| s.state.reference_live == Some(true))
        .map(|s| s.to)
        .max()?;
    if !cover
        .iter()
        .any(|s| s.from == end && s.state.reference_live == Some(false))
        || cover
            .iter()
            .any(|s| s.to > end && s.state.reference_live != Some(false))
    {
        return None;
    }
    // A caller hold or the end of a nested reborrow alone does not
    // discharge the loan behind this reference. Keep any later facts.
    // For a release shared among nested reborrows, the end's named
    // holders can omit the intermediate reference. Its own exact
    // loan still records the destination of the issuing MIR store.
    if !parent.boundaries.iter().any(|b| {
        b.row == end
            && b.effects.contains(&Fx::BorrowEnd)
            && b.ends.iter().any(|&i| {
                let e = &model.ends[i];
                !e.hold_end
                    && (e.holders.iter().any(|h| h.place.id() == root)
                        || table.loan(cc.body.function, e.loan).is_some_and(|loan| {
                            loan.runs && loan.initial_holder.as_ref() == Some(&root)
                        }))
            })
    }) || parent
        .boundaries
        .iter()
        .chain(&cc.place.boundaries)
        .any(|b| {
            b.row > end
                && b.effects
                    .iter()
                    .any(|e| !matches!(e, Fx::ScopeEnd | Fx::StorageDead))
        })
    {
        return None;
    }
    Some(end)
}
