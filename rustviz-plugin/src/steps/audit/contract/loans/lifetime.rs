//! Start at the later loan and recover the element position that
//! can connect it to an older holder. Parameter indices are local
//! to each call, so only compare them within a single signature.
use super::*;

pub(in crate::steps::audit::contract) fn via(
    h: &Facts<'_>,
    demands: &[history::Demand],
) -> Option<Slot> {
    let [d] = demands else { return None };
    let Holder::Named { receipt, .. } = d.by else {
        return None;
    };
    if d.issue <= receipt
        || !matches!(h.events[d.issue].action,
        Action::Borrow { access, .. } if access.kind==BorrowKind::Shared)
    {
        return None;
    }
    let send = h.shared.arguments.get(&d.issue)?.call;
    let Action::Call {
        ref args,
        ref parameters,
        ..
    } = h.events[send].action
    else {
        return None;
    };
    let field = args.iter().position(|v| v == &Input::From(d.issue))?;
    let [item] = parameters.get(field)?.as_slice() else {
        return None;
    };
    if *item == 0 || parameters.first()?.as_slice() != [0, *item] {
        return None;
    }
    let &Input::From(second) = args.first()? else {
        return None;
    };
    let Action::Borrow {
        receipt: list,
        access,
        source,
        ..
    } = h.events[second].action
    else {
        return None;
    };
    if access.through || access.kind == BorrowKind::Shared {
        return None;
    }
    let Action::Write {
        input: Input::From(seed),
        ..
    } = h.events[list].action
    else {
        return None;
    };
    let Action::Build { ref shape, .. } = h.events[seed].action else {
        return None;
    };
    use history::Constructor::*;
    if !matches!(shape.constructor, List | EmptyVector | Repeat { .. }) {
        return None;
    }

    let Action::Write {
        input: Input::From(call),
        ..
    } = h.events[receipt].action
    else {
        return None;
    };
    let Action::Call {
        ref args,
        ref parameters,
        ..
    } = h.events[call].action
    else {
        return None;
    };
    let [0, k] = parameters.first()?.as_slice() else {
        return None;
    };
    let &Input::From(first) = args.first()? else {
        return None;
    };
    if *k == 0 || parameters.last()?.as_slice() != [*k] {
        return None;
    }
    match h.events[first].action {
        Action::Borrow {
            receipt, access, ..
        } if receipt == list && !access.through && access.kind != BorrowKind::Shared => {
            Some(source.slot)
        }
        _ => None,
    }
}

/// Work back from the interior positions of each installation to
/// the original issues. Only count occurrences that are open and
/// actually require this installation at the given break.
pub(in crate::steps::audit::contract) fn elements(
    f: &Function,
    h: &Facts<'_>,
    gap: &history::Gap,
    owner: Slot,
    demands: &[history::Demand],
    links: &mut Vec<Site>,
) -> Result<Vec<crate::steps::words::ElementLoans>> {
    let mut found = BTreeSet::new();
    let mut groups = BTreeMap::<BTreeSet<Slot>, Vec<Slot>>::new();
    for d in demands {
        let Holder::Named { slot, receipt } = d.by else {
            continue;
        };
        let Some(r) = h.shared.references.get(&receipt) else {
            continue;
        };
        let Origin::Element(call) = r.origin else {
            continue;
        };
        if !found.insert(receipt) {
            continue;
        }
        ensure!(
            elements::copy(f, &h.events, call + 1)?.is_some(),
            "missing list selection"
        );
        let held = h
            .shared
            .enclosed
            .get(&receipt)
            .context("missing element lifetime")?;
        let mut owners = BTreeSet::new();
        for &k in &held.issues {
            if k >= gap.cut {
                continue;
            }
            let Action::Borrow { source, access, .. } = h.events[k].action else {
                bail!("missing element loan")
            };
            let Ok(j) = gap.active.binary_search(&source.slot) else {
                continue;
            };
            if access.kind == BorrowKind::Shared
                && !access.through
                && gap.slots[j].demands.contains(&history::Demand {
                    issue: k,
                    by: held.by,
                })
            {
                owners.insert(source.slot);
            }
        }
        if owners.len() >= 2 && owners.contains(&owner) {
            groups.entry(owners).or_default().push(slot);
        }
    }
    let mut items = Vec::new();
    for (owners, readers) in groups {
        links.extend(owners.iter().map(|&s| f.bindings[s].token));
        items.push(crate::steps::words::ElementLoans {
            names: readers
                .iter()
                .map(|&s| f.bindings[s].label.clone())
                .collect(),
            owners: owners
                .iter()
                .map(|&s| f.bindings[s].label.clone())
                .collect(),
        });
    }
    Ok(items)
}
