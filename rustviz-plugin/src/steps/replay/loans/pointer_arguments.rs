//! Check every transfer of the lifetime just inside a shared
//! address. The outer loan and the deeper element positions are
//! checked separately. Even an empty ancestry needs its own path.
use super::*;

fn inner(t: ty::Ty<'_>) -> Option<usize> {
    let ty::Ref(_, pointer, mir::Mutability::Not) = *t.kind() else {
        return None;
    };
    let ty::Ref(r, _, _) = *pointer.kind() else {
        return None;
    };
    let ty::ReVar(v) = r.kind() else { return None };
    Some(v.as_usize())
}

pub(super) fn transfers<'tcx>(
    w: &Walk<'_, 'tcx>,
    tcx: TyCtxt<'tcx>,
    raw: &PoloniusInput,
) -> Check<BTreeMap<Local, usize>> {
    let mut positions = BTreeMap::new();
    if w.temporaries.addresses.locals.is_empty() {
        return Ok(positions);
    }
    let table = w.facts.location_table.as_ref().ok_or(bad(0, "locations"))?;
    let edges: BTreeSet<_> = raw
        .subset_base
        .iter()
        .map(|&(a, b, p)| (a.as_usize(), b.as_usize(), p))
        .collect();
    let b = &w.facts.body;
    let ty = |l: Local| b.local_decls[l].ty;
    // The local inventory includes addresses on other ways.
    // Each private address has one assignment in the body.
    for (i, &loc) in w.path.iter().enumerate() {
        let Some(S::Assign(a)) = b[loc.block]
            .statements
            .get(loc.statement_index)
            .map(|s| &s.kind)
        else {
            continue;
        };
        let Some(local) = a.0.as_local() else {
            continue;
        };
        let Some(&base) = w.temporaries.addresses.locals.get(&local) else {
            continue;
        };
        let c = w
            .carriers
            .first(local)
            .filter(|c| c.first == i + 1)
            .ok_or(bad(i, "outer address"))?;
        let target = inner(ty(local)).ok_or(bad(i, "missing inner position"))?;
        let from = match &a.1 {
            Rvalue::Ref(_, _, p) if p.as_local().is_some() && p.as_local() == base => {
                w.carriers.first(p.local).map(|pointer| pointer.region)
            }
            Rvalue::Ref(_, _, p) if w.temporaries.addresses.locals.get(&p.local) == Some(&base) => {
                inner(ty(p.local))
            }
            Rvalue::Use(Operand::Constant(value))
                if w.temporaries.addresses.promotions.contains(&loc) && base.is_none() =>
            {
                inner(value.const_.ty())
            }
            _ => None,
        }
        .ok_or(bad(i, "inner address source"))?;
        if c.region == target || !edges.contains(&(from, target, table.mid_index(loc))) {
            return Err(bad(i, "inner address edge"));
        }
        positions.insert(local, target);
    }
    for (i, &loc) in w.path.iter().enumerate() {
        if loc != b.terminator_loc(loc.block) {
            continue;
        }
        let mir::TerminatorKind::Call { func, args, .. } = &b[loc.block].terminator().kind else {
            continue;
        };
        for (n, arg) in args.iter().enumerate() {
            let Operand::Move(p) = arg.node else { continue };
            let Some(&from) = positions.get(&p.local) else {
                continue;
            };
            let Operand::Constant(f) = func else {
                return Err(bad(i, "inner input item"));
            };
            let ty::FnDef(def, params) = *f.const_.ty().kind() else {
                return Err(bad(i, "inner signature"));
            };
            let signature = tcx
                .fn_sig(def)
                .instantiate(tcx, params)
                .skip_norm_wip()
                .skip_binder();
            let formal = *signature.inputs().get(n).ok_or(bad(i, "inner formal"))?;
            let to = inner(formal).ok_or(bad(i, "inner formal lifetime"))?;
            let at = table.mid_index(loc);
            let ty::Ref(outer, _, _) = *formal.kind() else {
                return Err(bad(i, "outer formal"));
            };
            let tied = match outer.kind() {
                // The application proof supplies the bound outer position.
                ty::ReBound(..) => true,
                // An entire type parameter can stand for the nested
                // pointer. Both positions then belong to the instance.
                ty::ReVar(v) => {
                    let actual = w.carriers.at(p.local, i).ok_or(bad(i, "outer input"))?;
                    v.as_usize() != to
                        && edges.contains(&(actual.region, v.as_usize(), at))
                        && edges.contains(&(to, v.as_usize(), at))
                }
                _ => false,
            };
            if !tied || !edges.contains(&(from, to, at)) {
                return Err(bad(i, "inner call edge"));
            }
        }
    }
    Ok(positions)
}

#[test]
fn the_inner_lifetime_must_travel_at_the_address_and_at_the_call() {
    use crate::steps::{compiler_test::with_compiler, lowered};
    for (file, names) in [
        (
            "20/comparing_titles",
            &[
                "same_title",
                "compare_titles",
                "returned",
                "yellow_cover",
                "two_addresses",
            ][..],
        ),
        (
            "84/comparing_book_titles",
            &[
                "longer",
                "same_label",
                "using_both",
                "at_the_end",
                "on_both_sides",
            ][..],
        ),
    ] {
        with_compiler(file, move |tcx, file| {
            for &name in names {
                let def = tcx
                    .hir_body_owners()
                    .find(|&d| tcx.def_path_str(d) == name)
                    .unwrap();
                let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
                let make = || Machine::from_compiler(tcx, &file, def, &chain).unwrap();
                let inspect = |input: &PoloniusInput| {
                    let mut machine = make();
                    let mut h = machine.trace().unwrap();
                    prove(&machine, input, &mut h)
                };
                let m = make();
                let raw = m.facts.input_facts.as_deref().unwrap();
                inspect(raw).unwrap();
                let mut checked = 0;
                for &local in chain.temporaries.addresses.locals.keys() {
                    let region = inner(m.body.local_decls[local].ty).unwrap();
                    for outgoing in [false, true] {
                        let mut change = raw.clone();
                        let before = change.subset_base.len();
                        change.subset_base.retain(|(a, b, _)| {
                            if outgoing {
                                a.as_usize() != region
                            } else {
                                b.as_usize() != region
                            }
                        });
                        assert!(before > change.subset_base.len());
                        let result = inspect(&change);
                        assert!(
                            matches!(
                                result,
                                Err(Error::Loan {
                                    reason: "inner address edge" | "inner call edge",
                                    ..
                                })
                            ),
                            "{name} {outgoing} {result:?}"
                        );
                        checked += 1;
                    }
                }
                assert_eq!(checked, 4);
            }
        });
    }
}
