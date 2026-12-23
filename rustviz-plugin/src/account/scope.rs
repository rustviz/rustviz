//! What the page tells of all that is known: the checker's view of the code
//! (who owns, what moves, is copied, borrowed and dropped, what one may do with
//! a variable here and why not), not what the program does. Decided once, on
//! the claims, after all of them are made.
use super::claim::{Claim, Next, Text};
use super::ways::Case;

/// It tells what the code does or computes: which value there is, which lines
/// run, that something is read, or a guess beyond the fact beside it.
fn beside_the_point(c: &Claim) -> bool {
    match c {
        Claim::When { claim, .. } | Claim::FromLine { claim, .. } => beside_the_point(claim),
        Claim::Next { does, .. } => *does == Next::Read,
        Claim::Holds { owns, .. } | Claim::HoldsNow { owns, .. } => !owns,
        Claim::Reads { .. } | Claim::Tested { .. } | Claim::Is { .. } | Claim::ThisIs { .. } | Claim::LoopItems | Claim::Indexes { .. } | Claim::RunsWhenCalled { .. }
        | Claim::PathsMeet | Claim::PathsPart | Claim::PathEnds | Claim::OneSkips { .. } | Claim::Skips { .. } | Claim::CanKeep { .. } | Claim::OnlyTheReference | Claim::CallerGetsThis { .. } => true,
        _ => false,
    }
}
/// Its way has no name a reader could look for.
fn unnamed(when: &Case) -> bool { ["On some of the paths here, ", "On one of them, ", "On this path, "].contains(&when.0.as_str()) }

/// A condition never goes alone: what is true on a way without a name goes
/// with it. What is beside the point stays only where nothing else is said, and
/// then one sentence of it: a mark raises a question.
pub(super) fn keep(texts: &mut [Text]) {
    for text in texts {
        text.retain(|s| !s.when.as_ref().is_some_and(unnamed) && !matches!(&s.claim, Claim::When { when, .. } if unnamed(when)));
        if text.iter().any(|s| !beside_the_point(&s.claim)) { text.retain(|s| !beside_the_point(&s.claim)); } else { text.truncate(1); }
    }
}
