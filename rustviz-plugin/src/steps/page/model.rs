//! What belongs in a picture, before choosing coordinates. A word
//! always names its evidence and the exact tokens to underline.
use super::*;
use crate::steps::words::{Borrowing, Claim};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) enum Fact {
    Heading(Slot),
    Fixed(Slot),
    Scope(Slot),
    Event(Id),
    Element(Id, usize),
    ResultType(Id),
    /// Direct argument and its end at the same mark.
    Direct(Id, Id),
    /// Index in Shared::ends.
    Release(Id),
    /// Run of ends on an intermediate pointer’s closing dot.
    Storage(Id, usize),
    Function(Id),
    End(Slot),
    Gap(usize, Slot),
    /// Column and supporting event, never a statement answer.
    Between(Slot, Id),
    Departure(Slot),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Word {
    pub fact: Fact,
    pub claim: Claim,
    pub pieces: Vec<Site>,
}

impl Word {
    pub fn new(fact: Fact, claim: Claim, token: Site) -> Self {
        Self {
            fact,
            claim,
            pieces: vec![token],
        }
    }

    pub fn also(mut self, token: Site) -> Self {
        if !self.pieces.contains(&token) {
            self.pieces.push(token);
        }
        self
    }
}

// Ordered by event. A receipt can precede its statement's end,
// when only the fact about the assignment itself is warranted.
pub(super) struct Revision {
    pub event: Id,
    pub word: Word,
    pub early: Option<(usize, Word)>,
}

pub(super) struct Loan {
    pub issue: Id,
    pub end: Fact,
    pub word: Word,
    pub priority: bool,
}

#[derive(Default)]
pub(super) struct Inside {
    pub revisions: Vec<Revision>,
    pub initial: Option<Word>,
    pub loans: Vec<Loan>,
    pub conflict: Option<Word>,
    pub leaving: Option<(usize, Word)>,
}

pub(super) struct Column {
    pub inside: Inside,
    pub label: String,
    pub heading: Vec<Word>,
    pub scope: Option<(Site, Word)>,
    pub invalid: Option<Fact>,
    pub hidden: Vec<(Site, Option<Site>)>,
    // Rows after the first and up to the last of each pair lie
    // between a change's mark and the change itself.
    pub unsettled: Vec<(usize, usize)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Brush {
    Full,
    Double,
    Hidden,
    Missing,
}

pub(super) struct Dot {
    pub slot: Slot,
    // A new value must not merge into the previous dot.
    pub install: Option<Id>,
    // This dot is an access to the contents, not a transfer of
    // the pointer kept in this column.
    pub through: bool,
    pub words: Vec<Word>,
    pub drop: Option<Id>,
    pub after: Option<Brush>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Port {
    Column(Slot),
    Function(Id),
    Build(Id, usize),
    Caller,
    Literal,
}

pub(super) struct Arrow {
    pub from: Port,
    pub to: Port,
    pub moved: bool,
    // The final input dates these direct returns, even when it is a copy.
    pub returns: Vec<(Slot, Id)>,
    pub word: Word,
}

impl Arrow {
    pub fn loan(&self) -> Option<Borrowing> {
        match self.word.claim {
            Claim::CallBorrow { access, .. }
            | Claim::Returned { access, .. }
            | Claim::Borrow { access, .. }
            | Claim::Release { access, .. } => Some(access),
            _ => None,
        }
    }
}

pub(super) struct Sign {
    pub port: Port,
    pub words: Vec<Word>,
}

pub(super) struct Moment {
    pub row: usize,
    pub dots: Vec<Dot>,
    pub arrow: Option<Arrow>,
    pub signs: Vec<Sign>,
}

impl Moment {
    pub fn column_input(&self, call: Id, row: usize) -> Option<&Arrow> {
        self.arrow.as_ref().filter(|arrow| {
            self.row == row
                && arrow.to == Port::Function(call)
                && matches!(arrow.from, Port::Column(_))
        })
    }

    // Each payment for a construction occupies its own track. A
    // direct last payment may already contain the final receipt.
    pub fn construction(&self) -> bool {
        self.dots
            .iter()
            .flat_map(|d| &d.words)
            .chain(self.signs.iter().flat_map(|s| &s.words))
            .any(|w| {
                matches!(
                    w.claim,
                    Claim::Contribute { .. } | Claim::Fresh(..) | Claim::Finish { .. }
                )
            })
    }

    pub fn dots(row: usize, dots: Vec<Dot>) -> Self {
        Self {
            row,
            dots,
            arrow: None,
            signs: vec![],
        }
    }
}

pub(super) struct Interval {
    pub inline: Option<usize>,
    pub first: usize,
    pub last: usize,
    pub brush: Brush,
    pub word: Word,
}

/// A statement may be inserted at `byte`, after the first `before`
/// retained moments. Two such positions can even have the same cut.
pub(super) struct Divider {
    pub row: usize,
    pub byte: usize,
    pub before: usize,
}

pub(super) struct Body {
    pub dividers: Vec<Divider>,
    pub owner: u32,
    pub top: usize,
    pub bottom: usize,
    pub columns: Vec<Column>,
    // The remaining columns retain their original slot numbers.
    pub omitted: std::collections::BTreeSet<Slot>,
    pub calls: BTreeMap<Id, (String, Site)>,
    pub tokens: Vec<(Site, Port)>,
    pub moments: Vec<Moment>,
    pub intervals: Vec<Vec<Interval>>,
}
