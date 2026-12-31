//! A fresh shared address on each of the two legs. In particular
//! neither arm can forward an address already present at dispatch.
use super::*;

const HOLDER: Slot = 3;

fn passes(e: &Expr, slot: Slot) -> bool {
    matches!(&e.form, Form::Call{args,..} if e.ty==Kind::UNIT &&
        matches!(args.as_slice(), [x] if matches!(x.form, Form::Read(p) if p.slot==slot)))
}

fn owner(e: &Expr) -> Option<Slot> {
    match e.form {
        Form::Borrow {
            source,
            access,
            forward: None,
        } if access.direct_shared() && matches!(source.slot, 1 | 2) => Some(source.slot),
        _ => None,
    }
}

fn install(e: &Expr) -> Option<Slot> {
    match &e.form {
        Form::Assign { target, value } if target.slot == HOLDER => owner(value),
        _ => None,
    }
}

fn operation(s: &Statement) -> Option<&Expr> {
    match &s.action {
        Action::Evaluate(e) => Some(e),
        _ => None,
    }
}

fn arm(e: &Expr, initializer: bool) -> bool {
    let supplies = |expr: &Expr| {
        if initializer {
            owner(expr)
        } else {
            install(expr)
        }
    };
    let Form::Block(b) = &e.form else {
        return supplies(e).is_some();
    };
    if b.statements.len() + usize::from(b.tail.is_some()) > 2 {
        return false;
    }
    let Some(mut operations) = b
        .statements
        .iter()
        .map(operation)
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    if let Some(t) = &b.tail {
        operations.push(t);
    }
    // A move of the other String can precede a delivery or
    // follow a completed assignment. No call receives a choice.
    let also = |e, call| supplies(e).is_some_and(|s| passes(call, if s == 1 { 2 } else { 1 }));
    match operations.as_slice() {
        [one] => supplies(one).is_some(),
        [first, last] => also(last, first) || (!initializer && also(first, last)),
        _ => false,
    }
}

pub(super) fn pair(body: &Scope, slots: &[Binding]) -> bool {
    let [c, a, b, r] = slots else { return false };
    if c.ty != Kind::Value(Ground::Bool)
        || a.ty != Kind::STRING
        || b.ty != Kind::STRING
        || r.ty != Kind::Shared(Ground::String)
        || r.mutable
        || body.ends_in_return()
    {
        return false;
    }
    let statements = &body.statements[..];
    let (end, prefix) = match &body.tail {
        Some(t) => (t, statements),
        None => {
            let Some((s, rest)) = statements.split_last() else {
                return false;
            };
            let Some(e) = operation(s) else { return false };
            (e, rest)
        }
    };
    if !passes(end, HOLDER) {
        return false;
    }
    let Some((let_r, rest)) = prefix.split_first() else {
        return false;
    };
    let Action::Let {
        slot: HOLDER,
        value,
    } = &let_r.action
    else {
        return false;
    };
    let (choice, initializer) = match (value, rest) {
        (Some(e), []) => (e, true),
        (None, [one]) => {
            let Some(e) = operation(one) else {
                return false;
            };
            (e, false)
        }
        _ => return false,
    };
    let Form::Choose { test, arms } = &choice.form else {
        return false;
    };
    matches!(test.form, Form::Read(Place { slot: 0, .. }))
        && arms.len() == 2
        && arms
            .iter()
            .all(|a| a.body.as_ref().is_some_and(|e| arm(e, initializer)))
}
