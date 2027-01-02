//! What belongs in a picture, before choosing coordinates. A word
//! always names its evidence and the exact tokens to underline.
use super::*;
use crate::steps::words::{Borrowing, Claim};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) enum Fact {
    Heading(Slot),
    ResultColumn(usize),
    TestColumn(usize),
    /// The same call can have two alternative ends at one brace.
    TestEnd(usize, Option<usize>),
    Fixed(Slot),
    Scope(Slot),
    Event(Id),
    /// A local instruction on each participating visit. Keep
    /// the entire first linked occurrence and the action kind,
    /// even for an operand, a literal or a single identifier.
    At(usize, usize, history::Op),
    /// Installation after a saved copy or through a pointer.
    /// A compound update has two actions on its one written name.
    StoreAt(usize),
    /// The borrow occurrence, with its return on the same mark.
    DirectAt(usize),
    /// The borrowing occurrence and the anchor of this return.
    ReleaseAt(usize, usize),
    /// The first paying issue, common anchor and first paying bit.
    /// One original list of links per paying visit, in bit order.
    ReleaseOn(usize, usize, u64),
    /// One returning call, followed by its two possible issue sites.
    OneEnd(usize, usize, usize),
    Prior(usize),
    Way(usize, usize),
    Remaining(Id),
    RemainingAt(usize),
    Element(Id, usize),
    ResultType(Id),
    /// Direct argument and its end at the same mark.
    Direct(Id, Id),
    /// Index in Shared::ends.
    Release(Id),
    /// Run of ends on an intermediate pointer’s closing dot.
    Storage(Id, usize),
    /// On a forked page each local run belongs to one closing column.
    StorageAt(Slot, usize),
    StorageOn(Slot, usize, u64),
    /// A run on fewer arrivals than the surviving restriction.
    StorageAcross(Slot, usize, u64, u64),
    /// A subset of the payment with its own readers. Does not
    /// count any of the same ends a second time.
    StorageFor(Slot, u64),
    Function(Id),
    End(Slot),
    Gap(usize, Slot),
    Inline(usize, Slot),
    /// Column and supporting event, never a statement answer.
    Between(Slot, Id),
    Spelling(Slot),
    /// Column and the visitors supporting this particular sentence.
    Along(Slot, u64),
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
    pub conflicts: BTreeMap<Id, (Fact, Word)>,
    pub leaving: Option<(usize, Word)>,
}

pub(super) struct Column {
    pub inside: Inside,
    pub label: String,
    pub heading: Vec<Word>,
    pub scope: Option<(Site, Word)>,
    // Receipt -> point at which this value ceases to be usable.
    pub invalid: BTreeMap<Id, Fact>,
    // Start, restoration and the visits entering the new binding.
    pub hidden: Vec<(Site, Option<Site>, branch::Ways)>,
    pub spelling: Option<Box<Word>>,
    // Rows after the first and up to the last of each pair lie
    // between a change's mark and the change itself.
    pub unsettled: Vec<(usize, usize)>,
}

impl Column {
    pub fn result(&self) -> bool {
        self.heading
            .first()
            .is_some_and(|word| matches!(word.fact, Fact::ResultColumn(_) | Fact::TestColumn(_)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Brush {
    Full,
    Double,
    Hidden,
    Missing,
    /// A result between supply and consumption, with no editable name.
    Waiting,
    /// Only the ways, with no associated binding or permission.
    Control,
}

impl Brush {
    /// A common stroke answers for all the visits it carries. This
    /// also applies after a dot which leaves the place untouched.
    pub fn meet(self, other: Self) -> Self {
        match (self, other) {
            (a, b) if a == b => a,
            (Self::Full, Self::Double) | (Self::Double, Self::Full) => Self::Double,
            (Self::Missing, Self::Full | Self::Double | Self::Hidden)
            | (Self::Full | Self::Double | Self::Hidden, Self::Missing) => Self::Missing,
            _ => unreachable!("different kinds of column"),
        }
    }
}

pub(super) struct Dot {
    pub slot: Slot,
    pub label: Option<String>,
    pub own_track: bool,
    // The receipt can share the supplier's caption. Its own event
    // still dates the installation and prevents a merge backwards.
    pub install: Option<Id>,
    // The release on its owner can also be due for a lifetime
    // on visits which owe no returning arrow.
    pub paid: Option<u64>,
    // For each arrival owing this dot, keep the local revisions,
    // costs and returns dated by this level. Never infer the
    // correspondence from a column's vertical order.
    pub witnesses: Vec<(usize, Vec<Fact>)>,
    // This dot is an access to the contents, not a transfer of
    // the pointer kept in this column.
    pub through: bool,
    pub words: Vec<Word>,
    pub drop: Option<Id>,
    pub after: Option<Brush>,
}

impl Dot {
    pub fn payment(&self) -> Fact {
        // Balance and survival clauses qualify an existing change.
        // They never introduce an extra level.
        self.words
            .iter()
            .rev()
            .find_map(|w| match w.fact {
                Fact::Storage(..)
                | Fact::StorageAt(..)
                | Fact::StorageOn(..)
                | Fact::StorageAcross(..)
                | Fact::StorageFor(..)
                | Fact::Remaining(_)
                | Fact::RemainingAt(_) => None,
                payment => Some(payment),
            })
            .expect("dot without an action")
    }

    // All the dates paid by this dot, before merging visits or tracks.
    // A single fact can cover several operations. Conversely the
    // supplier of a saved value need not share its installation.
    pub fn dates(&self) -> impl Iterator<Item = Fact> + '_ {
        self.install
            .into_iter()
            .chain(self.drop)
            .map(Fact::Event)
            .chain(self.words.iter().flat_map(|w| {
                let (issue, end) = match w.fact {
                    Fact::Direct(i, r) => (Some(Fact::Event(i)), Some(Fact::Release(r))),
                    _ => (None, None),
                };
                std::iter::once(w.fact).chain(issue).chain(end)
            }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Port {
    Column(Slot),
    Function(Id),
    Build(Id, usize),
    Caller,
    Literal,
}

#[derive(PartialEq, Eq)]
pub(super) struct Arrow {
    pub fields: [Option<String>; 2],
    pub from: Port,
    pub to: Port,
    pub moved: bool,
    // The final input dates these direct returns, even when it is a copy.
    pub returns: Vec<(Slot, Id)>,
    pub continuation: bool,
    pub word: Word,
}

impl Arrow {
    pub fn field(&self) -> Option<&str> {
        self.fields.iter().flatten().next().map(String::as_str)
    }

    pub fn loan(&self) -> Option<Borrowing> {
        match self.word.claim {
            Claim::CallBorrow { access, .. }
            | Claim::Borrow { access, .. }
            | Claim::Release { access, .. } => Some(access),
            Claim::ReturnBorrow(_) => Some(Borrowing {
                kind: super::super::words::BorrowKind::Mutable,
                through: true,
            }),
            Claim::FieldBorrow { .. } | Claim::SelectedEnd(_) => Some(Borrowing::SHARED),
            _ => None,
        }
    }
}

#[derive(PartialEq, Eq)]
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
    pub inline: Option<usize>,
    pub first: usize,
    pub last: usize,
    pub brush: Brush,
    pub actual: Option<Brush>,
    pub word: Word,
}

impl Interval {
    pub fn key(&self) -> history::Position {
        (self.first, self.inline)
    }

    // Add the left terminator once, after all reasons and witnesses
    // for this position have been assembled.
    pub fn anchor(&mut self) {
        if let Some(end) = self.inline {
            let left = Site {
                first: self.first,
                last: self.last,
                start: end - 1,
                end,
            };
            if !self.word.pieces.contains(&left) {
                self.word.pieces.push(left);
            }
        }
    }
}

/// A statement may be inserted at `byte`, after the first `before`
/// retained moments. Two such positions can even have the same cut.
pub(super) struct Divider {
    pub row: usize,
    pub byte: usize,
    pub before: usize,
}

// The projected lines can change at another column's mark.
// Keep the changes themselves until every mark has a height.
#[derive(Clone, Copy)]
pub(super) enum Bend {
    Occupancy(Brush),
    Loan { entering: bool, exclusive: bool },
}

pub(super) struct Body {
    pub dividers: Vec<Divider>,
    pub owner: u32,
    pub top: usize,
    pub bottom: usize,
    pub groups: crate::steps::groups::Groups,
    pub bends: BTreeMap<Slot, Vec<(Fact, Bend)>>,
    pub columns: Vec<Column>,
    // The remaining columns retain their original slot numbers.
    pub omitted: std::collections::BTreeSet<Slot>,
    pub calls: BTreeMap<Id, (String, Site)>,
    pub tokens: Vec<(Site, Port)>,
    // A field link has one logical number. Each selector on
    // the way to the final token has its own source range.
    pub prefixes: BTreeMap<(usize, usize), Vec<Site>>,
    pub moments: Vec<Moment>,
    pub intervals: Vec<Vec<Interval>>,
    pub branches: Option<branch::Branches>,
}
