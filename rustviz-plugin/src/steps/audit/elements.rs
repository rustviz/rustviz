//! Recover the unique consumer of a private Index result. Read the
//! assignment in the evidence, independently of the value schedule.
use super::*;
use crate::steps::file::Listing as File;
use crate::steps::written::Place;
use history::{Action, Event, Input, Operator};

pub(super) fn operand(a: &Action) -> Option<Id> {
    if let Action::Compute {
        operator: Operator::CopyElement,
        args,
        ..
    } = a
    {
        if let [Input::From(call)] = args[..] {
            return Some(call);
        }
    }
    None
}

/// If this is a copy of an element, identify the address, the optional
/// direct installation, and the type at the other end of the copy.
pub(super) fn copy(f: &Function, events: &[Event], id: Id) -> Result<Option<(Id, Option<Place>)>> {
    let (call, target, ty) = match &events[id].action {
        Action::Write {
            target,
            input: Input::From(k),
            ..
        } => {
            let b = f.bindings.get(target.slot).context("element destination")?;
            let Some(Action::Call {
                result: Kind::Shared(base),
                ..
            }) = events.get(*k).map(|e| &e.action)
            else {
                return Ok(None);
            };
            if b.ty.is_reference()
                && !matches!(base, crate::steps::words::Ground::Whole(w) if w.name.starts_with('&'))
            {
                return Ok(None);
            }
            ensure!(target.token == b.token, "element at another installation");
            (*k, Some(*target), &b.ty)
        }
        a @ Action::Compute {
            operator: Operator::CopyElement,
            result,
            ..
        } => (operand(a).context("missing address to copy")?, None, result),
        _ => return Ok(None),
    };
    let Action::Call {
        result: Kind::Shared(t),
        ..
    } = &events[call].action
    else {
        bail!("no element address")
    };
    use crate::steps::words::{Ground, Transfer};
    let right_type = match (t, ty) {
        (_, Kind::Value(v)) => t == v,
        (Ground::Whole(w), Kind::Shared(v)) => {
            let defs = match v {
                Ground::Whole(item) => &item.definitions[..],
                _ => &[],
            };
            w.name == ty.spelling()
                && w.definitions == defs
                && w.transfer == Transfer::Copy
                && w.invariant.strip_prefix(&[false]) == Some(ty.inner_lifetimes())
        }
        _ => false,
    };
    ensure!(
        call < id && call + 1 == id && right_type,
        "wrong element delivery"
    );
    Ok(Some((call, target)))
}

pub(super) fn receipt(
    file: &File,
    f: &Function,
    events: &[Event],
    call: Id,
    target: Option<Place>,
) -> Result<(crate::steps::words::Receipt, Option<Site>)> {
    use crate::steps::words::{CopiedElement, Receipt};
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind::*};
    let Action::Call { ref args, path, .. } = events[call].action else {
        bail!("missing element producer")
    };
    let [Input::From(receiver), _] = args[..] else {
        bail!("invalid element inputs")
    };
    let (Action::Read { source, .. } | Action::Borrow { source, .. }) = events[receiver].action
    else {
        bail!("missing list name");
    };
    let suffix = fragment(file, path).context("missing brackets")?;
    ensure!(
        suffix.starts_with('[') && suffix.ends_with(']'),
        "copied through another call"
    );
    let mut parts = fragment(file, source.token)
        .context("missing name")?
        .to_owned();
    let mut text = suffix;
    let mut simple = true;
    for t in tokenize(suffix, FrontmatterAllowed::No) {
        let (word, tail) = text.split_at(t.len as usize);
        text = tail;
        match t.kind {
            LineComment { .. } | BlockComment { .. } | Whitespace => continue,
            Ident
            | RawIdent
            | Literal { .. }
            | OpenBracket
            | CloseBracket
            | Plus
            | Minus
            | Star
            | Slash
            | Percent
            | Dot
            | OpenParen
            | CloseParen => parts.push_str(word),
            _ => simple = false,
        }
    }
    let copy = CopiedElement {
        reference: target.is_some_and(|p| f.bindings[p.slot].ty.is_reference()),
        owner: f.bindings[source.slot].label.clone(),
        name: target.map(|b| f.bindings[b.slot].label.clone()),
        expression: simple.then_some(parts),
    };
    Ok((Receipt::Element(copy), target.map(|t| t.token)))
}
