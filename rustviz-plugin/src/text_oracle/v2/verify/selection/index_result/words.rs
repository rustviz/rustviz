//! Keep the borrow, write and replacement clauses on the original mark.
//! The path prefix qualifies the entire explanation in both styles.
use super::{IndexResult, Recipient};

impl IndexResult {
    pub(in super::super::super::super) fn describe(
        &self,
        heading: usize,
        full: &mut String,
        short: &mut String,
    ) {
        let (explain, brief) = match self {
            Self::Write(place) => (
                format!("Indexing returns a mutable reference to {place}. {full}"),
                format!("Mutable reference to {place} from indexing. {short}"),
            ),
            Self::Copy { element, to } => {
                let result = immutable!("Indexing returns an ", " reference.");
                let source = element.as_deref().unwrap_or("the selected value");
                let purpose = match to {
                    Recipient::Argument { callee, number } => {
                        format!("for argument {number} of {callee}")
                    }
                    Recipient::Store(place) => format!("into {place}"),
                    Recipient::Update(place) => format!("to update {place}"),
                };
                (
                    format!("{full} {result} Rust copies {source} {purpose}."),
                    format!("{short} {result} Copy of {source} {purpose}."),
                )
            }
        };
        if [explain.as_str(), brief.as_str()]
            .into_iter()
            .all(|s| heading + s.split_whitespace().count() <= 25)
        {
            *full = explain;
            *short = brief;
        }
    }
}
