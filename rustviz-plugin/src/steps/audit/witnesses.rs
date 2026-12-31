//! Check the claims about references against the compiler witnesses
//! retained before the drawing. Read each operand by position, even
//! when several actuals have the very same origin.
mod holders;

use super::*;
use crate::steps::{
    history::{Action::*, BorrowKind, Cause, Input, Loss, Mode, Origin, State, Waiting},
    replay::Proof,
};
use std::cmp::Reverse;

// Outlives edges are instantiated at this one application. Start with
// the destination itself and repeatedly close under the declarations.
fn sources(bounds: &[[usize; 2]], destination: usize) -> BTreeSet<usize> {
    let mut set = BTreeSet::from([destination]);
    loop {
        let n = set.len();
        for &[longer, shorter] in bounds {
            if set.contains(&shorter) {
                set.insert(longer);
            }
        }
        if n == set.len() {
            return set;
        }
    }
}

fn results(file: &File, proof: &Proof) -> Result<()> {
    let h = &proof.observed;
    ensure!(
        proof
            .loans
            .conversions()
            .eq(h.shared.slices.iter().copied()),
        "wrong implicit conversions"
    );
    let mut calls = BTreeSet::new();
    let mut inputs = proof.loans.formals.iter().peekable();
    for a in &proof.loans.instances {
        let event = h.events.get(a.call).context("missing applied function")?;
        let Call {
            result,
            slice_of,
            requires,
            args,
            ..
        } = &event.action
        else {
            bail!("application without a call")
        };
        ensure!(!matches!(result, Kind::Mutable(_)), "mutable result");
        ensure!(
            a.result.is_some() == result.is_reference(),
            "missing result or wrong signature"
        );
        let mut expected = requires.iter();
        let needed = a.result.map(|r| {
            // A formal forced to be static cannot require a local loan.
            let mut set = sources(&a.outlives, r);
            for permanent in sources(&a.outlives, 0) {
                set.remove(&permanent);
            }
            set
        });
        while let Some(input) = inputs.next_if(|v| v.call == a.call) {
            if needed.as_ref().is_some_and(|s| s.contains(&input.region)) {
                let link = expected.next().context("missing required argument")?;
                ensure!(
                    link.position == input.argument && file.exact(link.site, input.span),
                    "wrong required argument or extent"
                );
            }
        }
        ensure!(expected.next().is_none(), "extra required argument");
        if needed.is_some() {
            ensure!(calls.insert(a.call), "repeated result");
            // The callee's definition on the terminator, independently
            // of its display name or an inferred origin.
            let standard = !a.definition.is_local() && Some(a.definition) == proof.string_view;
            ensure!(
                a.definition.is_local() || standard,
                "unexpected reference operation"
            );
            let supplier = if standard {
                let [Input::From(k)] = args[..] else {
                    bail!("string argument")
                };
                let (Read { source, .. } | Borrow { source, .. }) = &h.events[k].action else {
                    bail!("missing String receiver")
                };
                Some(source.slot)
            } else {
                None
            };
            ensure!(*slice_of == supplier, "wrong String guarantee");
        }
    }
    ensure!(inputs.next().is_none(), "unmatched formal");
    for (k, e) in h.events.iter().enumerate() {
        if let Call {
            result,
            requires,
            slice_of,
            ..
        } = &e.action
        {
            ensure!(
                calls.contains(&k) == result.is_reference(),
                "result without signature"
            );
            if !result.is_reference() {
                ensure!(
                    requires.is_empty() && slice_of.is_none(),
                    "claim on a ground result"
                );
            }
        }
    }
    Ok(())
}

// Build the complete list for each saved operand. The formatting
// address also guards any loans required by the value it prints.
fn arguments(h: &History) -> Result<()> {
    let shared = &h.shared;
    let mut saved = BTreeMap::new();
    for (call, e) in h.events.iter().enumerate() {
        let Call { args, format, .. } = &e.action else {
            continue;
        };
        for input in args {
            let Input::From(k) = *input else { continue };
            let mut issues = Vec::new();
            let origin = match h.events[k].action {
                Borrow { receipt, .. } => {
                    issues.push(k);
                    if format.is_some() {
                        shared.references.get(&receipt).map(|v| v.origin)
                    } else {
                        None
                    }
                }
                Read { receipt, .. } => shared.references.get(&receipt).map(|v| v.origin),
                Call { ref result, .. } if result.is_reference() => Some(Origin::Result(k)),
                _ => None,
            };
            if let Some(value) = origin {
                issues.extend(self::issues(h, &value)?);
            }
            if !issues.is_empty() {
                ensure!(
                    saved.insert(k, Waiting { call, issues }).is_none(),
                    "reused operand"
                );
            }
        }
    }
    ensure!(saved == shared.arguments, "incomplete saved arguments");
    Ok(())
}

// Read a receipt without using the lookup shared by the two walks.
pub(super) fn issues<'a>(h: &'a History, origin: &'a Origin) -> Result<&'a [Id]> {
    Ok(match origin {
        Origin::Issue(id) => std::slice::from_ref(id),
        Origin::Literal | Origin::Parameter(_) => &[],
        Origin::Result(call) => h
            .shared
            .results
            .get(call)
            .context("missing result issues")?,
    })
}

// Walk backwards. At a shared issue the entry for its owner is the
// first later instruction incompatible with a longer shared loan.
// A reservation counts at the enclosing call, a replacing drop at
// its own event even when a later store overwrites the same slot.
fn effects(h: &History) -> BTreeMap<Id, (Id, Loss)> {
    let mut next = BTreeMap::new();
    let mut conflicts = BTreeMap::new();
    for (i, e) in h.events.iter().enumerate().rev() {
        match &e.action {
            Borrow { source, access, .. } => match access.kind {
                BorrowKind::Shared => {
                    if let Some(&v) = next.get(&source.slot) {
                        conflicts.insert(i, v);
                    }
                }
                BorrowKind::Mutable => {
                    next.insert(source.slot, (i, Loss::Borrow(i)));
                }
                BorrowKind::Reserved => {}
            },
            Call { args, .. } => {
                for input in args {
                    let Input::From(k) = *input else { continue };
                    let Borrow { source, access, .. } = h.events[k].action else {
                        continue;
                    };
                    if access.kind == BorrowKind::Reserved {
                        next.insert(source.slot, (i, Loss::Activation(i)));
                    }
                }
            }
            Read {
                source,
                mode: Mode::Move,
                ..
            } => {
                next.insert(source.slot, (i, Loss::Move(i)));
            }
            Drop {
                cause: Cause::Replace(slot),
                ..
            } => {
                next.insert(*slot, (i, Loss::Replace(i)));
            }
            Write { target, .. } => {
                next.insert(target.slot, (i, Loss::Replace(i)));
            }
            _ => {}
        }
    }
    conflicts
}

// A cut is before the event at its index. Within one closing brace
// storage ends in reverse declaration order. Compare all causes in
// this order, including changes with identical printed line numbers.
fn losses(h: &History) -> Result<()> {
    if h.shared.references.is_empty() {
        return Ok(());
    }
    let mut closes = BTreeMap::new();
    for c in &h.closes {
        for &slot in &c.slots {
            ensure!(closes.insert(slot, c).is_none(), "repeated close");
        }
    }
    let changes = effects(h);
    for value in h.shared.references.values() {
        let mut first = None;
        let mut conflicts = Vec::new();
        let stop = closes.get(&value.slot).context("missing reference close")?;
        for &issue in issues(h, &value.origin)? {
            let owner = h
                .shared
                .loans
                .get(&issue)
                .context("loss without loan")?
                .owner;
            let end = closes.get(&owner).context("missing owner close")?;
            let (order, loss) = match changes.get(&issue) {
                Some(&(i, reason)) if i < stop.cut => ((i, usize::MAX, Reverse(0)), reason),
                _ if end.block.end < stop.block.end => {
                    ((end.cut, end.block.end, Reverse(owner)), Loss::Close(owner))
                }
                _ => continue,
            };
            conflicts.push((issue, loss));
            if first.is_none_or(|(k, _)| order < k) {
                first = Some((order, loss));
            }
        }
        ensure!(value.conflicts == conflicts, "wrong conflicts");
        ensure!(
            value.lost == first.map(|(_, loss)| loss),
            "wrong first loss"
        );
    }
    for gap in &h.gaps {
        for answer in &gap.slots {
            let lost = match answer.state {
                State::Full(k) => h.shared.references.get(&k).and_then(|v| v.lost),
                _ => None,
            };
            let past = lost.filter(|loss| match *loss {
                Loss::Close(owner) => closes[&owner].block.last < gap.first,
                Loss::Activation(k) | Loss::Move(k) | Loss::Replace(k) | Loss::Borrow(k) => {
                    k < gap.cut
                }
            });
            ensure!(answer.invalid == past, "wrong loss at gap");
        }
    }
    Ok(())
}

// Read the field projection retained on the MIR Ref. Check both
// underlined tokens, ignoring grouping and comments inside its span.
// A later shared reborrow has only Deref, so it cannot provide a
// second instance of this projection.
fn returned_field(file: &File, proof: &Proof) -> Result<()> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};

    let mut actual = proof.loans.fields();
    for e in &proof.observed.events {
        let Read {
            source,
            mode: Mode::Field(field),
            ..
        } = &e.action
        else {
            continue;
        };
        let (index, span) = actual.next().context("missing field instruction")?;
        ensure!(
            index == field.index && source.slot == 0,
            "wrong projected field"
        );
        let outer = file.site(span).context("missing address span")?;
        let mut offset = outer.start;
        let mut parts = Vec::new();
        for t in tokenize(file.snippet(outer), FrontmatterAllowed::No) {
            let start = offset;
            offset += t.len as usize;
            if matches!(
                t.kind,
                K::Whitespace
                    | K::BlockComment { .. }
                    | K::LineComment { .. }
                    | K::OpenParen
                    | K::CloseParen
            ) {
                continue;
            }
            parts.push(file.range(start, offset).context("missing address token")?);
        }
        let [ampersand, base, dot, last] = parts[..] else {
            bail!("expected shared field address")
        };
        ensure!(
            file.snippet(ampersand) == "&"
                && base == source.token
                && last == field.token
                && file.snippet(dot) == "."
                && file.snippet(base) == "self"
                && file.snippet(last) == field.name,
            "wrong field tokens"
        );
    }
    ensure!(actual.next().is_none(), "unexplained field instruction");
    Ok(())
}

// An unnamed owner has exactly one use by address. Recover the
// complete link from the Ref and the actual argument span. Number
// the columns afresh from the drops, including unused whole values.
fn temporary_borrows(file: &File, f: &Function, proof: &Proof) -> Result<()> {
    use history::Holder;
    let h = &proof.observed;
    let mut loans = proof.loans.temporaries();
    let mut slot = f.bindings.len();
    let mut statements = f.discards.iter().peekable();
    for (k, e) in h.events.iter().enumerate() {
        match e.action {
            Drop {
                cause: Cause::Discard,
                ..
            } => {
                statements.next();
                slot += 1;
            }
            Unused { .. } => {
                statements.next();
            }
            _ => {}
        }
        let Borrow {
            source,
            receipt,
            access,
        } = e.action
        else {
            continue;
        };
        if source.slot < f.bindings.len() {
            continue;
        }
        let (issue, span, drop_span) = loans.next().context("missing temporary")?;
        let stmt = statements.peek().context("missing temporary statement")?;
        let semicolon = file
            .range(stmt.end - 1, stmt.end)
            .context("missing terminator")?;
        ensure!(
            file.exact(semicolon, drop_span)
                && file.snippet(semicolon) == ";"
                && stmt.start <= source.token.start
                && source.token.end <= semicolon.start,
            "wrong temporary statement"
        );
        let loan = h.shared.loans.get(&k).context("missing temporary loan")?;
        ensure!(
            k == issue
                && source.slot == slot
                && loan.owner == slot
                && access.direct_shared()
                && h.shared.slices.contains(&issue)
                && loan.receipt == receipt
                && receipt < k
                && file.exact(source.token, span),
            "wrong temporary"
        );
        let owner = &h.events[receipt];
        let Call {
            args,
            result: Kind::STRING,
            ..
        } = &owner.action
        else {
            bail!("wrong temporary source")
        };
        let [Input::From(read)] = args[..] else {
            bail!("missing clone receiver")
        };
        ensure!(
            owner.row == e.row
                && receipt + 1 == k
                && read < receipt
                && matches!(h.events[read].action,Borrow {access,..} if access.kind == BorrowKind::Shared)
                && matches!(h.events[receipt-1].action, Complete {call} if call==receipt),
            "wrong temporary source"
        );
        let call = h.shared.arguments.get(&k).context("missing argument")?.call;
        let Some(history::Event {
            action:
                Call {
                    args,
                    result: Kind::UNIT,
                    ..
                },
            ..
        }) = h.events.get(call)
        else {
            bail!("missing slice consumer")
        };
        let [Input::From(receiver), Input::From(slice)] = args[..] else {
            bail!("expected two inputs")
        };
        ensure!(
            receiver < read
                && slice == k
                && k + 2 == call
                && matches!(h.events[receiver].action, Borrow { access, .. } if access.kind==BorrowKind::Reserved)
                && matches!(h.events[k+1].action, Complete { call:c } if c==call),
            "slice and receiver order"
        );
        let input = proof
            .loans
            .formals
            .iter()
            .find(|v| v.call == call && v.argument == 1)
            .context("missing slice input")?;
        ensure!(file.exact(source.token, input.span), "wrong slice link");
        for (operand, consumer) in [(read, receipt), (receiver, call), (k, call)] {
            let end = h
                .shared
                .ends
                .iter()
                .find(|d| d.issue == operand)
                .context("missing call end")?;
            ensure!(
                end.after == consumer - 1
                    && end.by
                        == (Holder::Argument {
                            operand,
                            call: consumer
                        }),
                "wrong end at clone or push_str"
            );
        }
        let end = h.events.get(call + 1).context("missing temporary drop")?;
        ensure!(
            end.row == semicolon.last
                && matches!(end.action, Drop { cause:Cause::Discard, value } if value==receipt)
                && !h.gaps.iter().any(|g| receipt < g.cut && g.cut <= call + 1),
            "wrong temporary disposal"
        );
    }
    ensure!(loans.next().is_none(), "unaccounted temporary");
    Ok(())
}

pub(super) fn verify(file: &File, f: &Function, proof: &Proof) -> Result<()> {
    temporary_borrows(file, f, proof)?;
    returned_field(file, proof)?;
    results(file, proof)?;
    arguments(&proof.observed)?;
    holders::verify(file, proof)?;
    losses(&proof.observed)
}
