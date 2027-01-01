//! Start at the later loan and recover the element position that
//! can connect it to an older holder. Parameter indices are local
//! to each call, so only compare them within a single signature.
use super::*;

pub(super) fn via(h: &Facts<'_>, demands: &[history::Demand]) -> Option<Slot> {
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
