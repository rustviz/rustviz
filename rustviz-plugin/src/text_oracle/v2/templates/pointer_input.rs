//! Two proofs can coincide at an address: a use of a reference
//! and the end of a borrow. Keep the two subjects distinct.
use super::*;
use verify::pointer_input::{Conversion, Site};

pub(super) fn comparison(
    proof: &verify::Proven,
    input: &Site,
    holder: Option<&Named>,
) -> (String, String) {
    let call = input.spelling.as_ref().unwrap_or(&input.callee);
    let which = if input.argument == 1 {
        "first"
    } else {
        "second"
    };
    match (proof.fact(), holder) {
        (Fact::End { loan, .. }, holder) => {
            let p = &loan.source.name;
            let purpose = loan
                .receiver
                .as_ref()
                .map_or(String::new(), |h| format!(" created for {}", h.name));
            let from = holder.map_or(String::new(), |h| format!(" from {}", h.name));
            let what = format!("{IMMUTABLE} borrow of {p}{purpose}");
            let how = holder.map_or_else(
                || "forms".to_owned(),
                |h| format!("uses {} to form", h.name),
            );
            let explain =
                format!("The {what} ends as Rust {how} the {which} raw pointer for {call}.");
            let brief = format!("The {what} ends at the {which} raw pointer{from} for {call}.");
            (explain, brief)
        }
        (Fact::DirectLimit { .. } | Fact::LastUse { .. }, Some(h)) => {
            let name = &h.name;
            let exposed = matches!(proof.fact(), Fact::DirectLimit { exposed: true, .. });
            let current = matches!(proof.fact(), Fact::DirectLimit { exposed: false, .. });
            let target = if current {
                format!("the current reference in {name}")
            } else if exposed {
                name.clone()
            } else {
                format!("the reference in {name}")
            };
            let purpose = format!("the {which} raw pointer for {call}");
            let extra = if exposed {
                " Indirect uses count separately."
            } else {
                ""
            };
            let explain = format!("The last direct use of {target} forms {purpose}.{extra}");
            let brief = format!("Last direct use of {target} for {purpose}.{extra}");
            (explain, brief)
        }
        _ => unreachable!(),
    }
}

use verify::pointer_input::{Anchor, Origin};

fn transfer(c: &Conversion) -> (String, String) {
    let call = c.site.spelling.as_ref().unwrap_or(&c.site.callee);
    let i = c.site.argument;
    let ty = &c.pointer;
    if let (Anchor::FinalComparison { initial, .. }, Origin::Field(h)) = (&c.anchor, &c.origin) {
        let x = &h.name;
        if let Some(source) = initial {
            let written = &source.written;
            return (format!("Rust still tracks {x}’s original {written}. {x}’s last direct use forms {call}’s first {ty} to compare addresses."),
                format!("Original {written} for {x} still tracked. Last direct use of {x} as {call}’s first {ty} for comparing addresses."));
        }
        return (format!("Rust converts {x} to {call}’s first {ty} to compare addresses. This is {x}’s last direct use."),
                format!("Last direct use of {x} as {call}’s first {ty} for comparing addresses."));
    }
    if let Origin::Held(h) = &c.origin {
        let x = &h.name;
        return (
            format!("Rust passes {x} as {ty} to {call} (argument {i})."),
            format!("{x} as {ty} for argument {i} of {call}."),
        );
    }
    // This can precede the interval for the next borrow. Keep
    // both halves of that interval together under the word limit.
    if let Origin::Result { name, .. } = &c.origin {
        return (
            format!("Rust converts {name}’s returned reference to {ty} for {call} (argument {i})."),
            format!("Reference from {name} as {ty} for argument {i} of {call}."),
        );
    }
    let from = match &c.origin {
        Origin::Field(x) => x.name.clone(),
        Origin::Guard { name, .. } => name.clone(),
        Origin::Borrow {
            source, mutable, ..
        } => format!("&{}{}", if *mutable { "mut " } else { "" }, source.name),
        Origin::Index { element, .. } => format!("an {IMMUTABLE} reborrow of {element}"),
        Origin::Held(_)
        | Origin::Result { .. }
        | Origin::Static { .. }
        | Origin::StaticElement { .. } => unreachable!(),
    };
    let arg = format!("argument {i} of {call}");
    let long = format!("Rust converts {from} to {ty} for {arg}.");
    let short = match &c.origin {
        Origin::Index { element, .. } => {
            format!("An {IMMUTABLE} reborrow of {element} as {ty} for {arg}.")
        }
        _ => format!("{from} as {ty} for {arg}."),
    };
    (long, short)
}

pub(super) fn describe(c: &Conversion, explain: String, brief: String) -> (String, String) {
    if let Anchor::Together { holder, .. } = &c.anchor {
        let call = c.site.spelling.as_ref().unwrap_or(&c.site.callee);
        let ty = &c.pointer;
        let first = &holder.name;
        let other = match &c.origin {
            Origin::Static { name, .. } => format!("the reborrow &{name}"),
            Origin::StaticElement { name, .. } => name.clone(),
            _ => unreachable!(),
        };
        return (
            format!("{explain} Rust converts {first}, then {other}, to {ty} for {call}."),
            format!("{brief} First {first}, then {other}, as {ty} for {call}."),
        );
    }
    let (long, short) = transfer(c);
    match c.anchor {
        Anchor::Direct | Anchor::Producer | Anchor::Receiver => {
            (format!("{explain} {long}"), format!("{brief} {short}"))
        }
        _ => (format!("{long} {explain}"), format!("{short} {brief}")),
    }
}

pub(super) fn receipt(
    r: &verify::pointer_input::Receipt,
    full: String,
    short: String,
) -> (String, String) {
    use verify::pointer_input::Formation;
    let (long, brief) = match &r.origin {
        Formation::Address { source, mutable } => {
            let k = if *mutable { "mut" } else { "const" };
            let x = &source.name;
            (
                format!("&raw {k} {x} takes the address of {x} without borrowing it."),
                format!("&raw {k} {x} takes {x}’s address without a borrow."),
            )
        }
        Formation::ThroughReference {
            source,
            mutable,
            pointer,
            cast,
            ..
        } => {
            let s = format!("&{}{}", if *mutable { "mut " } else { "" }, source.name);
            match cast {
                Some(to) => (
                    format!("Rust converts {s} to {pointer}, then casts that pointer to {to}."),
                    format!("{s} as {pointer}, then as {to}."),
                ),
                None => (
                    format!("Rust converts {s} to {pointer}."),
                    format!("{s} as {pointer}."),
                ),
            }
        }
        Formation::Item { function, .. } => (
            format!("Rust converts the function {function} to this pointer."),
            format!("Pointer to {function}."),
        ),
    };
    (format!("{full} {long}"), format!("{short} {brief}"))
}

fn function(
    proof: &verify::Proven,
    f: &verify::pointer_input::Function,
    full: String,
    short: String,
) -> (String, String) {
    use verify::pointer_input::Callable;
    let dest = format!("argument {} of {}", f.argument, f.label);
    match &f.source {
        // The physical dot also describes creating the closure.
        // Scope each inner event independently, including the
        // existing borrow and its unchanged teaching text.
        Callable::Item { name, .. } if proof.capture().is_some() => {
            let scope = prefix(proof).expect("capture has a closure scope");
            (
                format!("{full} {scope}{name} becomes a function pointer for {dest}."),
                format!("{short} {scope}function pointer to {name} for {dest}."),
            )
        }
        Callable::Item { name, .. } => (
            format!("Rust converts {name} to a function pointer for {dest}. {full}"),
            format!("{short} Function pointer to {name} for {dest}."),
        ),
        Callable::Closure { source, .. } => (
            format!(
                "{full} Rust converts the copy of {} to a function pointer for {dest}.",
                source.name
            ),
            format!(
                "{short} Copy of {} as a function pointer for {dest}.",
                source.name
            ),
        ),
    }
}

pub(super) fn complete(
    proof: &verify::Proven,
    t: &verify::PointerInput,
    full: String,
    short: String,
) -> (String, String) {
    // The two operands belong to one call. Keep its established
    // last-use wording if the first operand already identifies it.
    if let verify::PointerInput::Conversion { conversion: c } = t {
        if let (Anchor::Together { first, holder }, Origin::Static { name, .. }) =
            (&c.anchor, &c.origin)
        {
            if first.spelling.is_none() && first.address.block == first.call.block {
                let (long, short) = comparison(proof, first, Some(holder));
                let ty = &c.pointer;
                return (
                    format!("{long} The reborrow &{name} supplies the second {ty}."),
                    format!("{short} Second {ty} from the reborrow &{name}."),
                );
            }
        }
    }
    match t {
        verify::PointerInput::Conversion { conversion } => describe(conversion, full, short),
        verify::PointerInput::Function { function: f } => function(proof, f, full, short),
        verify::PointerInput::Receipt { receipt: r } => receipt(r, full, short),
        verify::PointerInput::Members { members } => member_inputs(members, full, short),
        verify::PointerInput::Returned { returned: r } => {
            let call = &r.label;
            let ty = &r.pointer;
            (
                format!("{full} Here {call} takes a {ty} as argument 1 and returns a {ty}."),
                format!("{short} {call} takes {ty} as argument 1 and returns {ty}."),
            )
        }
        verify::PointerInput::Write { write: w } => {
            let m = &w.through.name;
            let b = &w.source.name;
            (
                format!("{full} Rust forms &raw mut *{m} and writes &{b} through that pointer."),
                format!("{short} Raw pointer &raw mut *{m} for storing &{b}."),
            )
        }
        verify::PointerInput::Comparison { .. } => (full, short),
    }
}

fn member_inputs(
    items: &[verify::pointer_input::Member],
    mut explain: String,
    mut brief: String,
) -> (String, String) {
    use verify::pointer_input::MemberSource;
    for m in items {
        let dest = match m.destination.components.last() {
            Some(Component::Variant { .. }) => "that field".to_owned(),
            Some(Component::Tuple(i)) => format!("tuple field {i}"),
            _ => m.destination.name.clone(),
        };
        let text = &m.written;
        let ty = &m.pointer;
        let (full, short) = match &m.kind {
            MemberSource::Through(_) => (
                format!("Rust converts the reference in {text} to {ty} for {dest}."),
                format!("{text} as {ty} for {dest}."),
            ),
            MemberSource::Borrow { .. } => (
                format!("Rust converts {text} to {ty} for {dest}."),
                format!("{text} as {ty} for {dest}."),
            ),
            MemberSource::Raw(_) => {
                let mut label = dest.clone();
                if matches!(
                    m.destination.components.last(),
                    Some(Component::Tuple(_) | Component::Variant { .. })
                ) {
                    label[..1].make_ascii_uppercase();
                }
                (
                    format!("{label} gets {text}."),
                    format!("{text} for {dest}."),
                )
            }
        };
        explain.push_str(&format!(" {full}"));
        brief.push_str(&format!(" {short}"));
    }
    (explain, brief)
}
