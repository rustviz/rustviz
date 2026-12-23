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
        Claim::FromLine { claim, .. } => beside_the_point(claim),
        Claim::Next { does, .. } => *does == Next::Read,
        Claim::Holds { owns, .. } => !owns,
        Claim::Reads { .. } | Claim::Tested { .. } | Claim::Is { .. } | Claim::ThisIs { .. } | Claim::LoopItems | Claim::Indexes { .. } | Claim::RunsWhenCalled { .. }
        | Claim::PathEnds | Claim::OnlyTheReference | Claim::CallerGetsThis { .. } => true,
        _ => false,
    }
}
/// It speaks of "it": of what the sentence before named.
fn says_it(c: &Claim) -> bool {
    matches!(c, Claim::ItBorrows { .. } | Claim::StillBorrows { .. } | Claim::KeepsBorrowed { .. } | Claim::CanChange { .. } | Claim::OnlyReads { .. } | Claim::ItCatches { .. } | Claim::NotCloned)
}
/// Its way has no name a reader could look for.
fn unnamed(when: &Case) -> bool { ["On some of the paths here, ", "On one of them, ", "On this path, "].contains(&when.0.as_str()) }

/// A condition never goes alone: what is true on a way without a name goes
/// with it. What is beside the point stays only where nothing else is said, and
/// then one sentence of it: a mark raises a question.
pub(super) fn keep(texts: &mut [Text]) {
    for text in texts {
        // (That ways meet or part says nothing about the variable: such a dot can stay silent.)
        text.retain(|s| !s.when.as_ref().is_some_and(unnamed) && !matches!(s.claim, Claim::PathsMeet | Claim::PathsPart));
        // (Why a line is dashed comes before what holds on it, and is no part of that.)
        let lead = text.first().filter(|s| s.claim == Claim::OtherPathBeside).cloned();
        if lead.is_some() { text.remove(0); }
        said(text);
        if let Some(l) = lead { text.insert(0, l); }
    }
}
fn said(text: &mut Text) {
    if !text.iter().any(|s| !beside_the_point(&s.claim)) { text.truncate(1); return; }
    // (What a later "it" stands for stays.)
    let stays: Vec<bool> = (0..text.len()).map(|n| !beside_the_point(&text[n].claim) || text.get(n + 1).is_some_and(|s| says_it(&s.claim))).collect();
    let mut n = stays.iter();
    text.retain(|_| *n.next().unwrap());
}
