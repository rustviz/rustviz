//! Extra relations in a single displayed range. The emitter asks for
//! these independently numbered claims before verdicts are known. The
//! test driver reconstructs the exact list from the SVG text and checks
//! each one against its own rustc run. No pass implies another pass.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Relation {
    Read,
    Write,
    Reference,
    Initial,
    Source,
    Release,
    Preserved,
    Holder,
    Exclusive,
    Receiver,
    Auto,
    CanRead,
    CanWrite,
    Through,
    Method,
    Duration,
    Contents,
    Member,
    Destruction,
    Payload,
    Restriction,
    Formatting,
    Retained,
    Destination,
    Scope,
    Flag,
    StagedSource,
    SecondSource,
    JoinAssignment,
    WriteAccess,
    Returned,
    Producer,
}

impl Relation {
    pub(crate) fn metadata(self) -> (&'static str, &'static str, &'static str) {
        use Relation::*;
        match self {
            Read => ("binding.read", "State", "State(Read)"),
            Write => ("binding.write", "State", "State(Write)"),
            Reference => ("binding.referent", "State", "State(Referent)"),
            Initial => ("binding.initial", "State", "State(InitialReferent)"),
            Source => ("borrow.source", "Borrow", "Borrow(Source)"),
            Release => ("borrow.release", "Borrow", "Borrow(Release)"),
            Preserved => ("borrow.preserved", "Borrow", "Borrow(Preserved)"),
            Holder => ("binding.sharer", "State", "State(Sharer)"),
            Exclusive => ("binding.restricted", "State", "State(Restricted)"),
            Receiver => ("borrow.receiver", "Borrow", "Borrow(Receiver)"),
            Auto => ("borrow.autoref", "Borrow", "Borrow(AutoRef)"),
            CanRead => ("borrow.read", "Borrow", "Borrow(Read)"),
            CanWrite => ("borrow.write", "Borrow", "Borrow(Write)"),
            Through => ("borrow.projection", "Borrow", "Borrow(Projection)"),
            Method => ("borrow.method", "Borrow", "Borrow(Method)"),
            Duration => ("borrow.duration", "Borrow", "Borrow(Duration)"),
            Contents => ("binding.contents", "Drop", "Drop(Contents)"),
            Member => ("binding.member", "Drop", "Drop(Member)"),
            Destruction => ("binding.destruction", "Drop", "Drop(Consumed)"),
            Payload => ("transfer.payload", "Transfer", "Transfer(Payload)"),
            Restriction => ("borrow.restriction", "Borrow", "Borrow(Restriction)"),
            Formatting => ("format.implicit", "Transfer", "Transfer(ImplicitFormat)"),
            Retained => ("format.retained", "Transfer", "Transfer(Retained)"),
            Destination => ("borrow.target", "Borrow", "Borrow(Target)"),
            Scope => ("binding.scope", "Drop", "Drop(ScopeEnd)"),
            Flag => ("binding.flag", "Drop", "Drop(Flag)"),
            StagedSource => ("init.source", "Staging", "Staging(Source)"),
            SecondSource => ("init.second", "Staging", "Staging(SecondSource)"),
            JoinAssignment => ("binding.assignment", "State", "State(Assignment)"),
            WriteAccess => ("transfer.write", "Transfer", "Transfer(WriteAccess)"),
            Returned => ("transfer.result", "Transfer", "Transfer(Result)"),
            Producer => ("init.producer", "Staging", "Staging(Producer)"),
        }
    }
}

/// These are complete sentences, including their punctuation and the
/// repeated operands. A semicolon or an additional sentence is not an
/// optional suffix. Never match by searching for a phrase in the range.
pub(crate) fn relations(template: &str, text: &str, x: &str) -> &'static [Relation] {
    use Relation::*;
    if !coverage::name(x) {
        return &[];
    }
    let t = text.strip_suffix('.').unwrap_or(text);
    match template {
        "binding.holds" | "binding.bracket" => {
            let bracket = template == "binding.bracket";
            if !bracket {
                let shared_slot = format!(
                    "{x} mutably borrows a shared reference. You can replace *{x}, but direct assignment to **{x} is forbidden"
                );
                if t == shared_slot {
                    return &[Read, Write];
                }
                if let Some(tail) = t.strip_prefix(&format!("{shared_slot}. ")) {
                    if let Some(referent) = tail.strip_prefix(&format!("{x} is a mutable reference to ")) {
                        let input = format!("the caller's value (initially *{x})");
                        let caller = referent == input;
                        if caller || coverage::name(referent) {
                            return if caller {
                                &[Read, Write, Reference, Initial]
                            } else {
                                &[Read, Write, Reference]
                            };
                        }
                    }
                    return &[];
                }
            }
            let (head, tail) = t.split_once(". ").map_or((t, None), |(a, b)| (a, Some(b)));
            for (hold, mode, access) in [
                ("an immutable", "shared", "read"),
                ("a mutable", "mutable", "read and write"),
            ] {
                let prefix = format!("{x} holds {hold} reference");
                let matches = if bracket {
                    head == prefix
                } else {
                    ["resource", "value"].iter().any(|thing| {
                        head == format!("{prefix}; it can {access} the borrowed {thing}")
                    })
                };
                if !matches {
                    continue;
                }
                let write = mode == "mutable";
                let input = format!("the caller's value (initially *{x})");
                let Some(tail) = tail else {
                    return if bracket {
                        &[]
                    } else if write {
                        &[Read, Write]
                    } else {
                        &[Read]
                    };
                };
                let Some(referent) = tail.strip_prefix(&format!("{x} is a {mode} reference to "))
                else {
                    return &[];
                };
                let caller = referent == input;
                if !caller && !coverage::name(referent) {
                    return &[];
                }
                return match (bracket, write, caller) {
                    (true, _, false) => &[Reference],
                    (true, _, true) => &[Reference, Initial],
                    (false, false, false) => &[Read, Reference],
                    (false, true, false) => &[Read, Write, Reference],
                    (false, false, true) => &[Read, Reference, Initial],
                    (false, true, true) => &[Read, Write, Reference, Initial],
                };
            }
        }
        "borrow.end" => {
            if ["shared", "mutable"].iter().any(|mode| {
                t.strip_prefix(&format!("The {mode} borrow of "))
                    .and_then(|s| {
                        s.strip_suffix(" ends here; that loan no longer restricts access")
                    })
                    .is_some_and(coverage::name)
            }) {
                return &[Source, Release];
            }
            if ["value", "resource"].iter().any(|noun| {
                t.strip_suffix(&format!(" no longer borrows the {noun} {x} points to"))
                    .is_some_and(coverage::name)
            }) {
                return &[Through, Method];
            }
            if ["immutable", "mutable"].iter().any(|mode| {
                t.strip_prefix(&format!("{x}'s {mode} borrow ends; this is the borrow of "))
                    .is_some_and(coverage::name)
            }) {
                return &[Source];
            }
            if ["shared", "mutable"].iter().any(|mode| {
                t == format!("This {mode} borrow ends here; that loan no longer restricts access")
            }) {
                return &[Release];
            }
            for mode in ["shared", "mutable"] {
                if let Some((owner, tail)) = t
                    .strip_prefix(&format!("{x}'s {mode} borrow of "))
                    .and_then(|s| s.split_once(" ends. This borrow no longer restricts access to "))
                {
                    if !coverage::name(owner) {
                        return &[];
                    }
                    if tail == owner {
                        return &[Source, Release];
                    }
                    if ["value", "resource"].iter().any(|noun| {
                        tail == format!("{owner}. Ending the borrow doesn't move the {noun}")
                    }) {
                        return &[Source, Release, Preserved];
                    }
                }
            }
        }
        "binding.lent" => {
            for noun in ["value", "resource"] {
                if t.strip_prefix(&format!(
                    "{x}'s {noun} is being shared by one or more variables. "
                ))
                .and_then(|r| r.strip_suffix(" holds a shared borrow"))
                .is_some_and(coverage::name)
                {
                    return &[Holder];
                }
                if t.strip_prefix(&format!("{x}'s {noun} is mutably borrowed by "))
                    .and_then(|r| {
                        r.strip_suffix(&format!("; {x} can't be used until the borrow ends"))
                    })
                    .is_some_and(coverage::name)
                {
                    return &[Exclusive];
                }
            }
        }
        "borrow.origin" => {
            for noun in ["value", "resource"] {
                if let Some(by) = t.strip_prefix(&format!(
                    "The {noun} {x} points to is immutably borrowed by "
                )) {
                    if coverage::name(by)
                        || by
                            .strip_suffix(&format!(" through {x}"))
                            .is_some_and(coverage::name)
                    {
                        return &[Through, Method];
                    }
                }
                if let Some(by) = t
                    .strip_prefix(&format!(
                        "The {noun} {x} points to is mutably borrowed by "
                    ))
                    .and_then(|s| {
                        s.strip_suffix(&format!(
                            " through {x}; {x} can't be used while the borrow is live"
                        ))
                    })
                {
                    if coverage::name(by) {
                        return &[Through, Method, Restriction];
                    }
                }
            }
            let Some((lend, restriction)) = t.split_once("; ") else {
                return &[];
            };
            let mode = if restriction == format!("{x} is read-only while the borrow is live") {
                "immutably"
            } else if restriction == format!("{x} can't be used while the borrow is live") {
                "mutably"
            } else {
                return &[];
            };
            let Some((subject, by)) = lend.split_once(&format!(" is {mode} borrowed by ")) else {
                return &[];
            };
            if coverage::name(by)
                && (subject == x
                    || subject == format!("{x}'s resource")
                    || subject == format!("{x}'s value"))
            {
                return &[Restriction];
            }
        }
        "borrow.issue" | "flow.passed" => {
            if template == "borrow.issue"
                && t.strip_prefix("The borrow checker keeps ")
                    .and_then(|t| t.strip_suffix(&format!(" borrowed while {x} is in use")))
                    .is_some_and(coverage::name)
            {
                return &[Source, Duration];
            }
            for mode in ["shared", "mutable"] {
                let through = format!("A {mode} reference through {x} is passed to ");
                let call = format!("{x} is passed to ");
                let (prefix, suffix, implicit) = if t.starts_with(&through) {
                    (through, " (as self)".to_string(), false)
                } else {
                    (
                        call,
                        format!(" by {mode} reference (as self, implicitly borrowed)"),
                        true,
                    )
                };
                if let Some((name, tail)) =
                    t.strip_prefix(&prefix).and_then(|r| r.split_once(&suffix))
                {
                    if !coverage::name(name) {
                        return &[];
                    }
                    if tail.is_empty() {
                        return if implicit {
                            &[Receiver, Auto]
                        } else {
                            &[Receiver]
                        };
                    }
                    let permission = if mode == "shared" {
                        "read"
                    } else {
                        "read or write"
                    };
                    let object = if implicit { "it" } else { "through it" };
                    if tail == format!(". {name} may {permission} {object}") {
                        return match (mode == "mutable", implicit) {
                            (true, true) => &[Receiver, Auto, CanRead, CanWrite],
                            (true, false) => &[Receiver, CanRead, CanWrite],
                            (false, true) => &[Receiver, Auto, CanRead],
                            (false, false) => &[Receiver, CanRead],
                        };
                    }
                }
            }
            if template == "borrow.issue"
                && ["shared", "mutable"].iter().any(|mode| {
                    t.strip_prefix(&format!("{x} is a {mode} reference to "))
                        .is_some_and(coverage::name)
                })
            {
                return &[Source];
            }
            if let Some((mac, rest)) = t.split_once(" borrows ") {
                if mac.ends_with('!') && coverage::name(mac) {
                    let stem = format!("{x} for formatting through an implicit shared reference");
                    if rest == stem {
                        return &[Formatting];
                    }
                    if rest == format!("{stem}, so {x} isn't moved") {
                        return &[Formatting, Retained];
                    }
                }
            }
            if template == "borrow.issue"
                && ["Immutable", "Mutable"].iter().any(|mode| {
                    t.strip_prefix(&format!("{mode} borrow from {x} to "))
                        .is_some_and(coverage::name)
                })
            {
                return &[Destination];
            }
        }
        "flow.access" => {
            if [" may read or write it", " may read or write through it"]
                .iter()
                .any(|suffix| t.strip_suffix(suffix).is_some_and(coverage::name))
            {
                return &[WriteAccess];
            }
        }
        "flow.returned" => {
            if t.strip_prefix("Move from the value returned by ")
                .and_then(|rest| rest.strip_suffix(&format!(" to {x}")))
                .is_some_and(coverage::name)
            {
                return &[Returned];
            }
        }
        "binding.join" => {
            if assigned(t, x).is_some() {
                return &[JoinAssignment];
            }
        }
        "binding.consume" => {
            if [
                format!("Part of {x} (the Some payload) moves to "),
                format!("Part of {x}'s value (the Some payload of {x}) is moved to "),
            ]
            .iter()
            .any(|prefix| t.strip_prefix(prefix).is_some_and(coverage::name))
            {
                return &[Payload];
            }
            if ["value", "resource"]
                .iter()
                .any(|noun| t == format!("{x}'s {noun} is moved into drop, which drops it"))
            {
                return &[Destruction];
            }
        }
        "flow.moved" | "flow.copied" | "binding.install" => {
            if ["Move", "Copy"].iter().any(|action| {
                t.strip_prefix(&format!("{action} from the Some payload of "))
                    .and_then(|rest| rest.split_once(" to "))
                    .is_some_and(|(a, b)| coverage::name(a) && coverage::name(b))
            }) {
                return &[Payload];
            }
        }
        "binding.drop" => {
            if t == format!("On this path, any initialized value still held by {x} is dropped here")
            {
                return &[Flag];
            }
            for noun in ["resource", "value"] {
                let head = format!("{x} goes out of scope. Its {noun} is dropped");
                if let Some(tail) = t.strip_prefix(&head) {
                    if matches!(
                        tail,
                        " (including the String it holds, if any)"
                            | " (including every String it holds)"
                    ) {
                        return &[Scope, Contents];
                    }
                    if tail
                        .strip_prefix(" as part of ")
                        .is_some_and(coverage::name)
                    {
                        return &[Scope, Member];
                    }
                }
            }
            if t == format!("{x} goes out of scope. Its resource is dropped")
                || t == format!("{x} goes out of scope. Its value is dropped")
            {
                return &[Scope];
            }
            if t == format!(
                "{x} goes out of scope. Any initialized resource still held here is dropped; a runtime drop flag allows the drop only if a value remains initialized"
            ) {
                return &[Scope, Flag];
            }
        }
        "init.staged" => {
            if let Some((_, other)) = staged_sources(t, x) {
                return if other.is_some() {
                    &[Producer, StagedSource, SecondSource]
                } else {
                    &[Producer, StagedSource]
                };
            }
            if [
                "is a copyable value",
                "is computed here",
                "owns a resource",
                "is a shared reference",
                "is a mutable reference",
            ]
            .iter()
            .any(|value| {
                t == format!(
                    "This branch's value {value}. After the branches join, {x} holds this value"
                )
            }) {
                return &[Producer];
            }
        }
        _ => {}
    }
    &[]
}

/// Interpret the extra sentence only on its exact join observation.
pub(super) fn assigned<'a>(text: &'a str, slot: &str) -> Option<&'a str> {
    let state = text.strip_suffix(&format!(
        ". An assignment initializes {slot} on every path that reaches this point"
    ))?;
    let what = state.strip_prefix(&format!(
        "On every path that reaches this point, {slot} holds "
    ))?;
    matches!(
        what,
        "a value" | "a resource" | "a shared reference" | "a mutable reference"
    )
    .then_some(state)
}

pub(super) fn staged_sources<'a>(text: &'a str, slot: &str) -> Option<(&'a str, Option<&'a str>)> {
    let value = text
        .strip_prefix("This branch's value ")?
        .strip_suffix(&format!(
            ". After the branches join, {slot} holds this value"
        ))?;
    for prefix in ["is a shared reference to ", "is a mutable reference to "] {
        if let Some(name) = value.strip_prefix(prefix) {
            return coverage::name(name).then_some((name, None));
        }
    }
    let sources = value.strip_prefix("holds references to ")?;
    if let Some((first, second)) = sources.split_once(" and ") {
        return (first != second && coverage::name(first) && coverage::name(second))
            .then_some((first, Some(second)));
    }
    coverage::name(sources).then_some((sources, None))
}

/// The replacement dot can carry two independent observations. One
/// marks the incoming operand and the other the actual installation
/// after destruction. Both must refer to precisely the same place.
pub(super) fn replacement_pair(r: &surface::Record, slot: &str) -> bool {
    let [a, b] = r.claims.as_slice() else {
        return false;
    };
    a.template == "binding.install"
        && b.template == a.template
        && a.witness != b.witness
        && a.body == b.body
        && a.subject == b.subject
        && r.slots
            .as_ref()
            .is_some_and(|slots| slots.len() == 2 && slots.iter().all(|s| s.text == slot))
        && r.text.strip_suffix('.').unwrap_or(&r.text)
            == format!(
                "{slot} acquires ownership of a new resource; its previous resource is dropped"
            )
}

/// A combined caption already has one install per array element. The
/// evidence identifies the element by ordinal in this list. Require a
/// bijection with the printed literal/index pairs, with no unused text.
/// movement::component independently matches the whole operand list
/// against the MIR array before any individual install can pass.
pub(super) fn literal_elements(r: &surface::Record, slot: &str) -> bool {
    let Some(first) = r.claims.first() else {
        return false;
    };
    if r.claims.len() < 2
        || first.template != "binding.install"
        || !r.text.starts_with("Copy from ")
        || !r.slots.as_ref().is_some_and(|slots| {
            slots.len() == r.claims.len() && slots.iter().all(|s| s.text == slot)
        })
    {
        return false;
    }
    let mut rest = r.text.strip_suffix('.').unwrap_or(&r.text);
    for (i, c) in r.claims.iter().enumerate() {
        if c.template != first.template
            || c.body != first.body
            || c.subject != first.subject
            || c.witness != first.witness
            || c.marks != first.marks
            || !c.subject.fields.is_empty()
        {
            return false;
        }
        let sep = if i == 0 {
            "Copy from "
        } else if i + 1 == r.claims.len() {
            " and "
        } else {
            ", "
        };
        let Some((literal, tail)) = rest
            .strip_prefix(sep)
            .and_then(|s| s.split_once(" to element "))
        else {
            return false;
        };
        if literal.is_empty() || !literal.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let Some(next) = tail.strip_prefix(&format!("{i} of {slot}")) else {
            return false;
        };
        rest = next;
    }
    rest.is_empty()
}

/// Keep every companion on the originating mark, value, path and slot.
/// A missing, duplicate or differently bound companion invalidates the
/// range even if each surviving individual predicate passed.
pub(super) fn bundle(r: &surface::Record, slot: &str) -> bool {
    let Some((source, others)) = r.claims.split_first() else {
        return false;
    };
    if others.is_empty() {
        return false;
    }
    let needs = relations(&source.template, &r.text, slot);
    let qual_ok = if r.qualifier.is_empty() {
        source.stated.force == "Universal" && source.stated.asserted.is_empty()
    } else {
        r.qualifier_range.is_some()
            && !r.text.starts_with(&r.qualifier)
            && source.stated.force == "Conditional"
            && !source.stated.asserted.is_empty()
    };
    !needs.is_empty()
        && needs.len() == others.len()
        && qual_ok
        && r.slots
            .as_ref()
            .is_some_and(|slots| slots.iter().all(|s| s.text == slot))
        && needs.iter().zip(others).all(|(relation, c)| {
            let (tag, family, predicate) = relation.metadata();
            c.template == tag
                && c.family == family
                && c.predicate == predicate
                && c.body == source.body
                && c.function == source.function
                && c.subject == source.subject
                && c.witness == source.witness
                && c.marks == source.marks
                && c.completion == source.completion
                && c.segment == source.segment
                && c.kind == source.kind
                && c.window == source.window
                && c.view == source.view
                && c.stated.force == source.stated.force
                && c.stated.asserted == source.stated.asserted
        })
}
