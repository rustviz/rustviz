//! A reason for a later borrow reaching an earlier value. Follow
//! the result to its mutable receiver, then to the new argument.
use super::*;

fn product(h: &History, receipt: Id) -> Option<Id> {
    match h.events[receipt].action {
        Write {
            input: Input::From(id),
            ..
        } => Some(id),
        _ => None,
    }
}

fn receiver(h: &History, call: Id, part: Option<Id>) -> Option<Id> {
    let Call {
        args, parameters, ..
    } = &h.events[call].action
    else {
        return None;
    };
    let &Input::From(receiver) = args.first()? else {
        return None;
    };
    let Borrow {
        receipt, access, ..
    } = h.events[receiver].action
    else {
        return None;
    };
    let [0, element] = parameters.first()?.as_slice() else {
        return None;
    };
    let tied = match part {
        None => parameters.last()?,
        Some(k) => parameters.get(args.iter().position(|arg| *arg == Input::From(k))?)?,
    };
    (!access.through
        && access.kind != BorrowKind::Shared
        && *element != 0
        && tied.as_slice() == [*element])
    .then_some(receipt)
}

pub(super) fn via(h: &History, demands: &[history::Demand]) -> Option<Slot> {
    let &[history::Demand {
        by: Holder::Named { receipt, .. },
        issue,
    }] = demands
    else {
        return None;
    };
    if receipt >= issue
        || !matches!(h.events[issue].action,Borrow{access,..} if access.kind==BorrowKind::Shared)
    {
        return None;
    }
    let earlier = product(h, receipt)?;
    let list = receiver(h, earlier, None)?;
    let later = h.shared.arguments.get(&issue)?.call;
    if receiver(h, later, Some(issue))? != list {
        return None;
    }
    let Build { ref shape, .. } = h.events[product(h, list)?].action else {
        return None;
    };
    let Write { target, .. } = h.events[list].action else {
        return None;
    };
    use history::Constructor::*;
    matches!(shape.constructor, List | Repeat { .. } | EmptyVector).then_some(target.slot)
}
