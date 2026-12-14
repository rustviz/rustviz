//! The first next on a fresh nonempty std Range of integers returns Some.
//! Subsequent calls can return None. Don't infer a trip count or assume
//! that the body runs to completion.
use super::*;

// Map a conversion's normal return to (discriminant switch, Some).
pub(super) fn first(g: &Graph<'_>, test: Loc) -> Option<(Loc, u32)> {
    let m = &g.b.mir;
    let sw = g.switches.get(&test)?;
    if !sw.option {
        return None;
    }
    let definition = |local: u32| {
        if local <= m.args {
            return None;
        }
        let mut defs = m.steps.iter().filter(|(_, s)| {
            s.operands.iter().any(|(l, k, _)| {
                *l == local
                    && matches!(
                        k.as_str(),
                        "Store" | "Call" | "AsmOutput" | "SetDiscriminant"
                    )
            })
        });
        let (&at, s) = defs.next()?;
        (defs.next().is_none()
            && (operand(s, "Store") == Some(local) || operand(s, "Call") == Some(local)))
        .then_some((at, s))
    };
    let tag = operand(&m.steps[&test], "Move")?;
    let (read, discr) = definition(tag)?;
    let result = operand(discr, "Inspect")?;
    let (next, call) = definition(result)?;
    if read.0 != test.0
        || !call.stmt.contains(" as std::iter::Iterator>::next(")
        || g.edges.get(&next.0)?.1.as_slice() != [(test.0, 0)]
    {
        return None;
    }
    let arg = operand(call, "Move")?;
    let (reborrow, r) = definition(arg)?;
    let receiver = r
        .operands
        .iter()
        .find_map(|(l, k, p)| (k == "Borrow" && *p == format!("(*_{l})")).then_some(*l))?;
    let (take, s) = definition(receiver)?;
    let iterator = operand(s, "Borrow")?;
    if take.0 != next.0 || reborrow.0 != next.0 {
        return None;
    }
    let (installation, install) = definition(iterator)?;
    let converted = operand(install, "Move")?;
    let (into, convert) = definition(converted)?;
    convert.into_iter?;
    let range = operand(convert, "Move")?;
    let (_, literal) = definition(range)?;
    // Nonnegative, same-type scalar bounds. Negative signed literals have
    // unsigned bit patterns, so never use their raw order.
    let (lo, hi) = literal.range?;
    if lo >= hi || literal.stmt.contains("const -") {
        return None;
    }
    // No other borrow, escape or mutation of any intermediate place.
    for (&at, s) in &m.steps {
        for &(l, ref k, _) in &s.operands {
            if [tag, arg, receiver, iterator, converted, range].contains(&l)
                && matches!(
                    k.as_str(),
                    "Borrow" | "RawBorrow" | "SharedBorrow" | "Copy" | "Move"
                )
                && !matches!((l,k.as_str()), (x,"Borrow") if (x,at)==(iterator,take) || (x,at)==(receiver,reborrow))
                && !(k == "Move"
                    && [
                        (tag, test),
                        (arg, next),
                        (converted, installation),
                        (range, into),
                    ]
                    .contains(&(l, at)))
            {
                return None;
            }
        }
    }
    Some((into, sw.target(1)?))
}
