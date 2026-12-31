//! A private source scope identifies each candidate. Zero, one, or
//! several runtime Drops can bear the same scope. Erase the labels
//! and compare with plain lowering, including cleanup successors.
use super::*;
use rustc_mir_transform::run_analysis_to_runtime_passes;

#[derive(Serialize)]
pub(in crate::steps) struct Physical {
    pub candidate: usize,
    pub place: Place,
    pub fields: Vec<usize>,
}

pub(super) fn closes<'tcx>(
    tcx: TyCtxt<'tcx>,
    original: &Body<'tcx>,
    p: &Program,
    owners: &[Place],
) -> Result<(Vec<Close>, Vec<Physical>)> {
    let mut tagged = original.clone();
    let mut sources = BTreeMap::new();
    let mut order = vec![];
    for &loc in &p.path {
        let bb = loc.block;
        let block = &original[bb];
        if let Some(s) = block.statements.get(loc.statement_index) {
            if let S::StorageDead(l) = s.kind {
                if original.local_decls[l].ty.is_ref() {
                    order.push(p.slot(l)?);
                }
            }
        } else if let T::Drop { place, .. } = block.terminator().kind {
            let slot = p.slot(place.local)?;
            order.push(slot);
            let old = block.terminator().source_info.scope;
            let mut scope = original.source_scopes[old].clone();
            scope.parent_scope = Some(old);
            let tag = tagged.source_scopes.push(scope);
            tagged.basic_blocks.as_mut_preserves_cfg()[bb]
                .terminator_mut()
                .source_info
                .scope = tag;
            sources.insert(tag.index(), (bb, slot));
        }
    }
    ensure!(
        order.iter().copied().eq((0..p.roots.len()).rev()),
        "scheduled exit order"
    );
    run_analysis_to_runtime_passes(tcx, &mut tagged);
    let mut plain = original.clone();
    run_analysis_to_runtime_passes(tcx, &mut plain);
    ensure!(
        plain.local_decls.len() == original.local_decls.len()
            && tagged
                .local_decls
                .iter()
                .map(|l| l.ty)
                .eq(plain.local_decls.iter().map(|l| l.ty))
            && tagged.basic_blocks.len() == plain.basic_blocks.len(),
        "unexpected storage or block"
    );
    for (x, y) in tagged.basic_blocks.iter().zip(plain.basic_blocks.iter()) {
        ensure!(
            x.is_cleanup == y.is_cleanup
                && x.terminator().kind == y.terminator().kind
                && x.statements
                    .iter()
                    .map(|s| &s.kind)
                    .eq(y.statements.iter().map(|s| &s.kind)),
            "tag changed lowering"
        );
    }
    let mut by_slot = vec![vec![]; p.roots.len()];
    let mut drops = vec![];
    let mut unspent: BTreeSet<_> = (0..owners.len()).collect();
    let mut previous = p.roots.len();
    let mut seen = BTreeSet::new();
    let mut bb = mir::START_BLOCK;
    loop {
        let block = &tagged[bb];
        ensure!(!block.is_cleanup && seen.insert(bb), "runtime path");
        let term = block.terminator();
        bb = match term.kind {
            T::Return => break,
            T::Goto { target } => target,
            T::Drop {
                place: actual,
                target,
                ..
            } => {
                let &(source, slot) = sources
                    .get(&term.source_info.scope.index())
                    .context("unattributed drop")?;
                ensure!(
                    slot <= previous && slot == p.slot(actual.local)?,
                    "runtime slot order"
                );
                previous = slot;
                let place = match actual.projection.as_ref() {
                    [] => Place::Root(slot),
                    _ => Place::Field(projection(tcx, original, actual)?),
                };
                let fields: Vec<_> = match place {
                    Place::Root(0) => (0..owners.len()).collect(),
                    Place::Root(_) => vec![owners
                        .iter()
                        .position(|x| *x == place)
                        .context("drop without a String")?],
                    Place::Field(k) => vec![k],
                };
                for &field in &fields {
                    let path = if slot == 0 {
                        Place::Field(field)
                    } else {
                        place
                    };
                    ensure!(
                        unspent.remove(&field) && owners[field] == path,
                        "wrong runtime contents"
                    );
                    by_slot[slot].push(Destruction { place: path, field });
                }
                drops.push(Physical {
                    candidate: source.index(),
                    place,
                    fields,
                });
                target
            }
            _ => bail!("unexpected runtime successor"),
        };
    }
    ensure!(unspent.is_empty(), "missing runtime destruction");
    let closes = order
        .into_iter()
        .map(|slot| Close {
            slot,
            drops: std::mem::take(&mut by_slot[slot]),
        })
        .collect();
    Ok((closes, drops))
}
