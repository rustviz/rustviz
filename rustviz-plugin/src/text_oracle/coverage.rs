//! A passing proposition is not necessarily proof of its display range.
//! Admit only a closed vocabulary of *single* relations. A new ending,
//! qualifier, or second sentence needs its own ranged proposition. Never
//! recover credit from a pass on a containing range. The independent
//! evaluator checks the template, its arguments and the witness first.
//! These patterns can only remove credit; they never establish a fact.
use super::*;

// A metavariable cannot swallow explanatory text, even if a producer
// puts it in a slot. Complex place descriptions stay out of the census.
fn name(s: &str) -> bool {
    !s.is_empty()
        && s.split("::").all(|part| {
            part.trim_start_matches('*')
                .trim_end_matches('!')
                .split('.')
                .all(|id| !id.is_empty() && id.chars().all(|c| c.is_alphanumeric() || c == '_'))
        })
}

fn transfer(t: &str, action: &str) -> bool {
    t.strip_prefix(action)
        .and_then(|s| s.split_once(" to "))
        .is_some_and(|(from, to)| name(from) && (name(to) || to == "the caller"))
}

/// Called only for a PASS. `destination` is a separate MIR proof for
/// legacy move arrows with "to <target>" outside the source range.
pub(super) fn complete(
    c: &Claim,
    r: &surface::Record,
    slot: &str,
    destination: Option<&str>,
) -> bool {
    if !name(slot) || !r.qualifier.is_empty() {
        return false;
    }
    if !r.complete {
        return c.template == "moved"
            && r.text == format!("Move from {slot}")
            && r.destination.as_deref().is_some_and(name)
            && destination.is_some();
    }
    atomic(
        &c.template,
        r.text.strip_suffix('.').unwrap_or(&r.text),
        slot,
    )
}

fn atomic(template: &str, t: &str, x: &str) -> bool {
    let suffix = t.strip_prefix(x).unwrap_or_default();
    let passed = || {
        suffix.strip_prefix(" is passed to ").is_some_and(|rest| {
            [" by shared reference", " by mutable reference"]
                .iter()
                .any(|mode| rest.strip_suffix(mode).is_some_and(name))
        })
    };
    match template {
        "owns" => matches!(suffix, " is the owner of the resource" | " holds a value"),
        "binding.argument" => matches!(
            suffix,
            " is a copy of the caller's value"
                | " acquires ownership from the caller"
                | " is bound to a value from the caller"
        ),
        "binding.declaration" => matches!(suffix, ", immutable" | ", mutable"),
        "binding.holds" | "binding.bracket" => matches!(
            suffix,
            " holds a value"
                | " holds a copyable value"
                | " holds a mutable reference"
                | " holds an immutable reference"
                | " is the owner of the resource"
        ),
        "binding.install" => {
            matches!(
                suffix,
                " acquires ownership of a resource"
                    | " is bound to a copyable value"
                    | " holds a value"
                    | " receives the value created by vec!"
            ) || suffix
                .strip_prefix(" receives the value returned by ")
                .is_some_and(name)
        }
        "binding.fork" => {
            suffix == " has a separate timeline path for each branch of this conditional"
        }
        "binding.join" => ["a value", "a resource", "a copyable value"]
            .iter()
            .any(|what| t == format!("On every path that reaches this point, {x} holds {what}")),
        "binding.scope" | "scope_end" => suffix == " goes out of scope",
        "binding.consume" => ["'s resource is moved to ", "'s value is moved to "]
            .iter()
            .any(|prefix| {
                suffix
                    .strip_prefix(prefix)
                    .is_some_and(|s| s == "the caller" || name(s))
            }),
        "binding.format" => t == format!("A shared reference to {x} is passed to println!"),
        "binding.last" | "last_use.path" => ["reference", "value"]
            .iter()
            .any(|what| t == format!("This is the last use of this {what} in {x} on this path")),
        "borrow.parameter" => matches!(
            suffix,
            " is an immutable borrow from the caller" | " is a mutable borrow from the caller"
        ),
        "borrow.last_holder" => suffix == " uses this borrow for the last time here",
        "borrow.issue" => {
            matches!(
                suffix,
                " immutably borrows a resource"
                    | " mutably borrows a resource"
                    | " immutably borrows a value"
                    | " mutably borrows a value"
            ) || passed()
        }
        "borrow.end" => {
            matches!(
                suffix,
                "'s resource is no longer immutably borrowed"
                    | "'s resource is no longer mutably borrowed"
                    | "'s value is no longer immutably borrowed"
                    | "'s value is no longer mutably borrowed"
                    | " is no longer mutably borrowed"
                    | " is no longer immutably borrowed"
            ) || t
                .strip_prefix("This borrow ends when ")
                .and_then(|s| s.strip_suffix(" returns"))
                .is_some_and(name)
        }
        // One MIR store, with both the indirect destination and its
        // independently resolved place. A following drop needs more.
        "flow.write" => t
            .strip_prefix(&format!("Assigning to *{x} through {x} writes to "))
            .is_some_and(name),
        "flow.copied" => suffix == "'s value is copied" || transfer(t, "Copy from "),
        "flow.moved" | "flow.returned" => transfer(t, "Move from "),
        "moved" => transfer(t, "Move from ") || t == format!("Closure capture (move) from {x}"),
        "flow.passed" => passed(),
        "flow.access" => t.strip_suffix(" may read it").is_some_and(name),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::atomic;

    #[test]
    fn coverage_is_closed_over_wording() {
        for (kind, words) in [
            ("borrow.end", "This borrow ends when len returns"),
            ("borrow.end", "x's value is no longer mutably borrowed"),
            ("flow.copied", "Copy from x to t.0"),
            ("flow.write", "Assigning to *x through x writes to n"),
            ("binding.holds", "x holds an immutable reference"),
            ("owns", "x is the owner of the resource"),
        ] {
            assert!(atomic(kind, words, "x"));
            for extra in [
                ". Another loan ends",
                " because x is read",
                "; x is read",
                " and can be moved",
                " while x is in use",
            ] {
                assert!(!atomic(kind, &format!("{words}{extra}"), "x"));
            }
        }
        assert!(!atomic(
            "borrow.end",
            "This borrow ends when len returns. It ends when foo returns",
            "x"
        ));
        assert!(!atomic(
            "borrow.end",
            "The mutable borrow of s ends. The borrow checker kept s borrowed because g could refer to it",
            "g"
        ));
    }
}
