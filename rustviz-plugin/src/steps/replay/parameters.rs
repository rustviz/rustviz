//! Read the lifetime variables in the actual FnDef instance. Different
//! operand locals can feed the same formal variable. Its number has
//! meaning only within this call. Bound regions are freshly introduced.
use super::*;
use rustc_middle::ty::{self, TyCtxt};

pub(super) fn positions<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: rustc_hir::def_id::DefId,
    params: ty::GenericArgsRef<'tcx>,
    bounds: Option<usize>,
) -> Check<Vec<Vec<usize>>> {
    // Early-bound lifetimes of a local function are accounted for
    // by its declaration and constraints, not a generic type position.
    if !params.iter().any(|a| a.as_type().is_some()) {
        return Ok(vec![]);
    }
    let bound = crate::steps::call_types::signature(tcx, id, params).ok_or(Error::Operand)?;
    let mut seen = BTreeMap::new();
    let mut count = 0;
    let mut groups = vec![];
    for t in bound.skip_binder().inputs_and_output.iter() {
        let mut row = vec![];
        for r in t.walk().filter_map(|a| a.as_region()) {
            match r.kind() {
                ty::ReBound(..) => row.push(0),
                ty::ReVar(v) => {
                    let next = seen.len() + 1;
                    row.push(*seen.entry(v).or_insert(next));
                    count += 1;
                }
                _ => return Err(Error::Operand),
            }
        }
        groups.push(row);
    }
    if count == seen.len() {
        groups.clear();
    } else if let Some(count) = bounds {
        // Index has one key. The source lists its scalar bounds.
        if groups.len() != 3 || !groups[1].is_empty() || count > 2 {
            return Err(Error::Operand);
        }
        groups.splice(1..2, (0..count).map(|_| Vec::new()));
    }
    Ok(groups)
}
