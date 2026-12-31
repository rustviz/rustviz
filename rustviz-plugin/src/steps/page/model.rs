//! What belongs in a picture, before choosing coordinates. A word
//! always names its evidence and the exact tokens to underline.
use super::*;
use crate::steps::words::{Borrowing, Claim};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) enum Fact {
    Heading(Slot),
    Fixed(Slot),
    Event(Id),
    /// The transfer into this binding. Distinct from its close.
    Receipt(Slot),
    /// A branching page identifies the marked occurrence in each
    /// participating visit, never a receipt taken from another visit.
    At(usize),
    Prior(usize),
    Way(usize, usize),
    Element(Id, usize),
    ResultType(Id),
    /// Direct argument and its end at the same mark.
    Direct(Id, Id),
    /// Index in Shared::ends.
    Release(Id),
    Function(Id),
    End(Slot),
    Gap(usize, Slot),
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

pub(super) struct Column {
    pub label: String,
    pub heading: Vec<Word>,
    pub invalid: Option<Fact>,
    pub hidden: Vec<(usize, Option<usize>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Brush {
    Full,
    Double,
    Hidden,
    Missing,
    /// Only the ways, with no associated binding or permission.
    Control,
}

pub(super) struct Dot {
    pub slot: Slot,
    // A new value must not merge into the previous dot.
    pub installs: bool,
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
    pub returns: Vec<Slot>,
    pub word: Word,
}

impl Arrow {
    pub fn field(&self) -> Option<&str> {
        match &self.word.claim {
            Claim::Part(p) => p.arrow_label(),
            _ => None,
        }
    }

    pub fn loan(&self) -> Option<Borrowing> {
        match self.word.claim {
            Claim::CallBorrow { access, .. } | Claim::Returned { access, .. } => Some(access),
            Claim::Part(ref p)
                if matches!(
                    **p,
                    crate::steps::words::Part::Borrow { .. }
                        | crate::steps::words::Part::Release { .. }
                ) =>
            {
                Some(Borrowing::SHARED)
            }
            Claim::FieldBorrow(_) | Claim::Borrow { .. } | Claim::Release { .. } => {
                Some(Borrowing::SHARED)
            }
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
    pub first: usize,
    pub last: usize,
    pub brush: Brush,
    pub word: Word,
    pub more: Vec<Word>,
}

pub(super) struct Body {
    pub owner: u32,
    pub instance: Option<String>,
    pub top: usize,
    pub bottom: usize,
    pub columns: Vec<Column>,
    pub calls: BTreeMap<Id, (String, Site)>,
    pub tokens: Vec<(Site, Port)>,
    pub moments: Vec<Moment>,
    pub intervals: Vec<Vec<Interval>>,
    pub branches: Option<branch::Branches>,
}
