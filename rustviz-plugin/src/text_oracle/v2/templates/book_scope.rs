//! Adjacent fragments keep the byte range of each proof in both styles.
use super::*;
use verify::book_scope::{Detail, Handle};

pub(super) fn words(proof: &Detail, fact: &Fact) -> (String, String) {
    match (proof, fact) {
        (Detail::Handle(h), Fact::Drop { place, .. }) => {
            let name = &place.name;
            let kind = match h {
                Handle::Rc => "Rc",
                Handle::Arc => "Arc",
            };
            (
                format!("{name} goes out of scope. Its {kind} is dropped."),
                format!("{name} goes out of scope. {kind} dropped."),
            )
        }
        (
            Detail::Sibling {
                moved,
                destination,
                sibling,
                scalar,
            },
            Fact::NoPayload { place, .. },
        ) => {
            let name = &place.name;
            let article = if scalar.starts_with(['i', 'f']) {
                "an"
            } else {
                "a"
            };
            (
                format!(
                    "{name} goes out of scope. Nothing is left to drop: {} moved to {}, \
                     and {} is {article} {scalar}.",
                    moved.name, destination.name, sibling.name
                ),
                format!("{name} leaves scope. Nothing dropped."),
            )
        }
        (Detail::End, Fact::StorageEnd { place, .. }) => {
            let text = format!("{} goes out of scope.", place.name);
            (text.clone(), text)
        }
        (
            Detail::Remaining,
            Fact::Drop {
                decision: DropDecision::Partial { parts },
                ..
            },
        ) => {
            let (skipped, kept) = (&parts.skipped.name, &parts.retained.name);
            (
                format!("{skipped} was moved out, so only {kept} is dropped."),
                format!("{kept} dropped ({skipped} moved out)."),
            )
        }
        (Detail::Receiver { field }, Fact::FieldsMoved { place, .. }) => {
            let (who, part) = (&place.name, &field.name);
            (
                format!("{part} moved out, so you can’t use {who} after this."),
                format!("{part} moved out. {who} can’t be used."),
            )
        }
        (Detail::First { part, destination }, Fact::PartTaken { .. }) => (
            format!(
                "Both fields moved out: {} to {},",
                part.name, destination.name
            ),
            format!("{} and", part.name),
        ),
        (Detail::Last { part, destination }, Fact::FieldsMoved { place, .. }) => {
            let who = &place.name;
            (
                format!(
                    "{} to {}. You can’t use {who} or either field after this.",
                    part.name, destination.name
                ),
                format!(
                    "{} moved out. {who} and its fields can’t be used.",
                    part.name
                ),
            )
        }
        (Detail::Present { binding }, Fact::NoPayload { place, .. }) => {
            let (owner, x) = (&place.name, &binding.name);
            (
                format!(
                    "Nothing is left to drop. If {owner} matches Some({x}), its String moved to {x}."
                ),
                format!("Nothing to drop. Some’s String moved to {x}."),
            )
        }
        (Detail::Absent { line }, Fact::NoPayload { place, .. }) => (
            format!(
                "If {} was None, it held no String and the function returned at L{line}.",
                place.name
            ),
            format!("On None, the function returned at L{line}."),
        ),
        _ => unreachable!(),
    }
}
