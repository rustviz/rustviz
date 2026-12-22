//! Keep the restriction on using an initialized value together with
//! its cause, for both a stored value and a proved holding interval.
use super::*;

pub(super) fn warning(
    proof: &verify::Proven,
    p: &str,
    copy: bool,
    owned_type: Option<&String>,
) -> (String, String) {
    let words = |s: &str| s.split_whitespace().count();
    let (explain, brief) = both(proof, p, copy, owned_type);
    // Too long a caption is not shown at all.
    if words(&explain) > 25 && words(&brief) <= 25 {
        return (brief.clone(), brief);
    }
    (explain, brief)
}

fn both(
    proof: &verify::Proven,
    p: &str,
    copy: bool,
    owned_type: Option<&String>,
) -> (String, String) {
    let conflict = proof.execution.holder_conflict.as_ref().unwrap();
    let owner = &conflict.source.name;
    let how = if conflict.mutable {
        "mutably"
    } else {
        IMMUTABLY
    };
    let closure = conflict.closure && proof.execution.stroke_value.is_some();
    let held = match owned_type {
        Some(t) if !copy => format!("{p} owns its {t}."),
        Some(t)
            if matches!(conflict.action, verify::HolderAction::Borrow { .. })
                && matches!(t.as_str(), "Option" | "Result") =>
        {
            format!(
                "{p} holds {}.",
                if t == "Option" {
                    "an Option"
                } else {
                    "a Result"
                }
            )
        }
        Some(t)
            if t == "Option"
                && conflict.reassigned
                && matches!(conflict.action, verify::HolderAction::Move) =>
        {
            format!("{p} holds an Option.")
        }
        Some(t) => format!("{p} holds {}.", held_value(t)),
        None if closure => stroke_value(proof, p).0,
        None if conflict.conditional && conflict.short_name.is_none() => {
            format!("{p} holds an Option.")
        }
        None if matches!(conflict.action, verify::HolderAction::Borrow { .. }) => {
            format!("{p} stays initialized.")
        }
        None if conflict.reassigned && matches!(conflict.action, verify::HolderAction::Move) => {
            format!("{p} holds a value.")
        }
        None => format!("{p} still holds a value."),
    };
    let (event, kind) = match &conflict.action {
        verify::HolderAction::Call(method) => (method.clone(), "the call"),
        verify::HolderAction::ThroughReference(method) => {
            let brief = format!(
                "{held} You can’t use {p} after {method} on L{}.",
                conflict.row
            );
            return (
                format!("{brief} It keeps mutable access through {owner} until {p}’s last use."),
                brief,
            );
        }
        verify::HolderAction::OtherClosure => {
            let brief = format!("{held} You can’t use {p} after L{}, where another closure takes mutable access through {owner}.", conflict.row);
            return (
                format!("{brief} Two closures can’t share that access."),
                brief,
            );
        }
        verify::HolderAction::Borrow { mutable: true } => (
            format!("the mutable borrow of {owner}"),
            "that mutable borrow",
        ),
        verify::HolderAction::Borrow { mutable: false } => (
            format!("the immutable borrow of {owner}"),
            "that immutable borrow",
        ),
        verify::HolderAction::Move => ("the move".to_string(), "the move"),
        verify::HolderAction::Read(part) => (
            part.as_ref()
                .map_or_else(|| "the read".into(), |p| format!("the read of {p}")),
            "the read",
        ),
        verify::HolderAction::Assign(part) => (
            part.as_ref().map_or_else(
                || "the assignment".into(),
                |p| format!("the assignment to {p}"),
            ),
            "the assignment",
        ),
        verify::HolderAction::ScopeEnd => {
            let row = conflict.row;
            if let Some((_, fork)) = conflict.past {
                let denial = format!("{held} You can’t use {p} after the {fork}");
                return (
                    format!("{denial}. It may still borrow from {owner}, which goes out of scope on L{row}."),
                    format!("{denial}: {owner} is out of scope."),
                );
            }
            let brief = format!("{held} You can’t use {p} after {owner} goes out of scope on L{row}.");
            let may = if conflict.maybe { "may still borrow" } else { "still borrows" };
            return (format!("{brief} {p} {may} from {owner}."), brief);
        }
    };
    let which = if conflict.reassigned {
        "this value of "
    } else {
        ""
    };
    let holder = conflict.short_name.as_deref().unwrap_or(p);
    let denial = format!(
        "You can’t use {which}{holder} after {event} on L{}.",
        conflict.row
    );
    let mode = if conflict.conditional {
        "could"
    } else {
        "would"
    };
    let other = conflict
        .alternative
        .as_ref()
        .map_or(String::new(), |n| format!(" or {}", n.name));
    let reason = format!("That {mode} keep {owner}{other} {how} borrowed");
    let mut explain = format!("{held} {denial} {reason} across {kind}.");
    // With a replacement the time qualification is
    // essential. Keep it and the full reason ahead of
    // a redundant introduction to the stored value.
    let no_type = owned_type.is_none()
        && !closure
        && matches!(conflict.action, verify::HolderAction::Call(_));
    let too_long = explain.split_whitespace().count() > 25
        && matches!(
            conflict.action,
            verify::HolderAction::Borrow { .. } | verify::HolderAction::Read(_)
        );
    if conflict.reassigned && (no_type || too_long) {
        return (
            format!("{denial} {reason} across {kind}."),
            format!("{denial} {reason}."),
        );
    }
    if matches!(conflict.action, verify::HolderAction::Borrow { .. })
        && explain.split_whitespace().count() > 25
    {
        // The denial already specifies the kind of borrow.
        explain = format!("{held} {denial} {reason} across that borrow.");
    }
    (
        explain,
        if closure {
            format!("{held} {denial}")
        } else {
            format!("{held} {denial} {reason}.")
        },
    )
}
