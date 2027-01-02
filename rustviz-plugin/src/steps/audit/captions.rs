//! Read the hover's two projections. Even equal sentences may
//! require different events and different numbered text ranges.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub(super) enum Fact {
    Heading(Slot),
    ResultColumn(usize),
    TestColumn(usize),
    TestEnd(usize, Option<usize>),
    Fixed(Slot),
    Scope(Slot),
    Event(Id),
    /// A branching page identifies the marked occurrence in each
    /// participating visit, never a receipt taken from another visit.
    At(usize),
    Calculated(usize, usize),
    // A receiver and its producer can start at the same byte.
    // Several loans can have a common destruction site.
    StartAt(usize),
    LentAt(usize),
    EndAt(usize, usize, Option<usize>),
    StoreAt(usize),
    /// The borrow occurrence, with its return on the same mark.
    DirectAt(usize),
    /// The borrowing occurrence and the anchor of this return.
    ReleaseAt(usize, usize),
    ReleaseOn(usize, usize, u64),
    OneEnd(usize, usize, usize),
    Prior(usize),
    Way(usize, usize),
    Element(Id, usize),
    ResultType(Id),
    /// Issue and loan end, both checked against the observed call.
    Direct(Id, Id),
    /// Index in the observed sequence of loan ends.
    Release(Id),
    /// Consecutive ends at the storage death on this same dot.
    Storage(Id, usize),
    StorageAt(Slot, usize),
    StorageOn(Slot, usize, u64),
    StorageAcross(Slot, usize, u64, u64),
    StorageFor(Slot, u64),
    Function(Id),
    End(Slot),
    Gap(usize, Slot),
    Inline(usize, Slot),
    Between(Slot, Id),
    /// Column and the visitors supporting this particular sentence.
    Along(Slot, u64),
    Departure(Slot),
}

impl Fact {
    pub fn branch_end(self) -> bool {
        matches!(self, Self::ReleaseAt(..) | Self::ReleaseOn(..))
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Sentence {
    pub fact: Fact,
    pub claim: Claim,
    pub(super) sites: Vec<Site>,
}

impl Sentence {
    // On a forked page the event at this mark is resolved separately
    // in each specified visit. These keys occur only in the SVG.
    pub fn printed(&self, h: &Facts<'_>) -> Self {
        use history::{Action, Input};
        // A transfer of the calculation has a different identity
        // from the receiver (or any other operand) at its start.
        let calculation = |id: Id| {
            let result = match h.events[id].action {
                Action::Return {
                    input: Input::Computed(k),
                }
                | Action::Save {
                    input: Input::Computed(k),
                    ..
                }
                | Action::Write {
                    input: Input::Computed(k),
                    ..
                } => k,
                _ => id,
            };
            matches!(h.events[result].action, Action::Compute { site, .. } if site == self.sites[0])
        };
        let mut w = self.clone();
        w.fact = match self.fact {
            Fact::Event(_) if matches!(self.claim, Claim::Replaced(..)) => {
                Fact::Prior(self.sites[0].start)
            }
            Fact::Event(k) if calculation(k) => {
                Fact::Calculated(self.sites[0].start, self.sites[0].end)
            }
            Fact::Event(id) => match h.events[id].action {
                Action::Complete { .. } => Fact::StartAt(self.sites[0].start),
                Action::Lend { .. } => Fact::LentAt(self.sites[0].end),
                Action::EndTemporary { value, .. } => {
                    let Action::Lend { site, .. } = h.events[value + 1].action else {
                        unreachable!("checked loan")
                    };
                    let at = self.sites[0].end;
                    let leg = h
                        .turns
                        .iter()
                        .find(|t| {
                            let a = t.fork.arms[0];
                            matches!(a.label, history::Label::Let { .. })
                                && a.body.is_some_and(|s| s.end == at)
                                && t.fork.test.start <= site.start
                                && site.end <= t.fork.test.end
                        })
                        .map(|t| t.arm);
                    Fact::EndAt(site.end, at, leg)
                }
                Action::Store { target, .. } => Fact::StoreAt(target.token.start),
                Action::Write {
                    target,
                    input: history::Input::From(k),
                    ..
                } if matches!(
                    h.events[k].action,
                    Action::Load { .. }
                        | Action::Read { .. }
                        | Action::Borrow { .. }
                        | Action::Call {
                            result: crate::steps::Kind::UNIT,
                            ..
                        }
                ) =>
                {
                    Fact::StoreAt(target.token.start)
                }
                _ => Fact::At(self.sites[0].start),
            },
            Fact::Direct(..) => Fact::DirectAt(self.sites[0].start),
            // The first link is the return. The next one identifies
            // which issue it ends, including repeated call inputs.
            Fact::Release(_) => Fact::ReleaseAt(self.sites[1].start, self.sites[0].start),
            Fact::Storage(i, n) => {
                let history::End::Use(u) = &h.shared.ends[i].point else {
                    unreachable!()
                };
                let history::Holder::Storage { slot, .. } = u.by else {
                    unreachable!()
                };
                Fact::StorageAt(slot, n)
            }
            Fact::Function(_) => Fact::Function(self.sites[0].start),
            Fact::Element(id, n) => {
                let Action::Build { shape, .. } = &h.events[id].action else {
                    unreachable!()
                };
                Fact::Element(shape.head.start, n)
            }
            Fact::ResultType(_) => Fact::ResultType(self.sites[0].start),
            other => other,
        };
        w
    }

    pub fn at(fact: Fact, claim: Claim, site: Site) -> Self {
        Self {
            fact,
            claim,
            sites: vec![site],
        }
    }

    pub fn event(id: Id, claim: Claim, site: Site) -> Self {
        Self::at(Fact::Event(id), claim, site)
    }

    pub fn with_sites(self, sites: &[Site]) -> Self {
        sites.iter().fold(self, |s, &link| s.to(Some(link)))
    }

    pub fn to(mut self, site: Option<Site>) -> Self {
        if let Some(s) = site {
            if !self.sites.contains(&s) {
                self.sites.push(s);
            }
        }
        self
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Item {
    pub(super) text: String,
    pub fact: Fact,
    pieces: Vec<usize>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Caption {
    pub items: Vec<Item>,
    pieces: Vec<Vec<[usize; 3]>>,
}

impl Caption {
    pub fn read(tag: &mut Tag<'_>) -> Result<Self> {
        let cap: Caption = serde_json::from_str(tag.read("data-rv-details")?)?;
        ensure!(!cap.items.is_empty(), "empty hover");
        let title = cap
            .items
            .iter()
            .map(|i| i.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        tag.expect("data-tooltip-text", title)?;
        Ok(cap)
    }

    // First occurrence gives a range its number. Every later
    // occurrence must refer to that very entry, in either order.
    pub fn verify<'a>(
        &self,
        grid: &Grid,
        expected: impl IntoIterator<Item = &'a Sentence>,
    ) -> Result<()> {
        let mut numbers = BTreeMap::new();
        let mut actual = self.items.iter();
        for sentence in expected {
            let item = actual.next().context("missing sentence")?;
            ensure!(
                item.fact == sentence.fact,
                "wrong fact for {:?}",
                sentence.fact
            );
            ensure!(
                matches!(item.fact, Fact::Gap(..) | Fact::Inline(..))
                    == matches!(sentence.claim, Claim::AtBreak(..)),
                "statement explanation on the wrong mark"
            );
            ensure!(
                matches!(
                    item.fact,
                    Fact::Between(..) | Fact::Departure(_) | Fact::Along(..)
                ) == matches!(sentence.claim, Claim::Between(..) | Claim::Possible(..)),
                "expression fact on the wrong mark"
            );
            speech::check(&sentence.claim, &item.text)
                .with_context(|| format!("wrong sentence for {:?}", sentence.fact))?;
            ensure!(item.pieces.len() == sentence.sites.len(), "link count");
            for (&n, &site) in item.pieces.iter().zip(&sentence.sites) {
                let next = numbers.len() + 1;
                let known = numbers.entry((site.start, site.end)).or_insert(next);
                ensure!(*known == n, "wrong range number");
                if n == next {
                    ensure!(
                        self.pieces.get(n - 1) == Some(&grid.ranges(site)?),
                        "wrong source range"
                    );
                }
            }
        }
        ensure!(
            actual.next().is_none() && numbers.len() == self.pieces.len(),
            "extra text or range"
        );
        Ok(())
    }
}

#[test]
fn arm_names_can_be_checked_without_the_writer() {
    let labels = [
        (Claim::Then, "The if block."),
        (Claim::Else, "The else branch."),
        (Claim::Skip, "Skip the block."),
        (Claim::Arm(1), "Arm 1."),
        (Claim::Arm(8), "Arm 8."),
    ];
    for (claim, want) in &labels {
        for (_, text) in &labels {
            assert_eq!(speech::check(claim, text).is_ok(), want == text);
        }
        assert!(speech::check(claim, "Move x.").is_err());
    }
    assert!(speech::check(&Claim::Arm(0), "Arm 0.").is_err());
}

#[test]
fn a_literal_and_a_copied_reference_cannot_be_described_as_mutable_or_moved() {
    use crate::steps::words::To;
    let claims = [
        Claim::Return(Kind::STR),
        Claim::Copy("x".into(), To::Caller),
        Claim::Move("x".into(), To::Caller),
        Claim::Copy("x".into(), To::Named("y".into())),
        Claim::Move("x".into(), To::Named("y".into())),
    ];
    for (i, line) in [
        "An immutable reference to a string slice is returned to the caller.",
        "x is copied to the caller.",
        "x moves to the caller.",
        "x is copied into y.",
        "x moves into y.",
        "A mutable reference to a string slice is returned to the caller.",
        "x is copied into x.",
        "y moves into x.",
    ]
    .iter()
    .enumerate()
    {
        for (j, claim) in claims.iter().enumerate() {
            assert_eq!(
                speech::check(claim, line).is_ok(),
                i == j,
                "{claim:?} / {line}"
            );
        }
    }
}

#[test]
fn read_parameter_and_referent_without_using_the_writer() {
    use crate::steps::words::{examples::readable, Ground, Line, Referent};
    let x = "x".to_string();
    let claims = [
        Claim::Parameter(x.clone(), Kind::Shared(Ground::String)),
        readable(Line::Reference(
            x.clone(),
            Referent::External(Ground::String, x.clone()),
        )),
        readable(Line::Reference(
            x.clone(),
            Referent::External(Ground::Str, x.clone()),
        )),
        readable(Line::Reference(x, Referent::Literal)),
    ];
    for (i, line) in [
        "The caller copies an immutable reference to a String into x.",
        "x is an immutable reference to a String.",
        "x is an immutable reference to a string slice.",
        "x is an immutable reference to a string literal.",
        "The caller moves an immutable reference to a String into x.",
        "The caller copies an immutable reference to a String into y.",
        "The caller copies an immutable reference to a string literal into x.",
    ]
    .iter()
    .enumerate()
    {
        for (j, claim) in claims.iter().enumerate() {
            assert_eq!(
                speech::check(claim, line).is_ok(),
                i == j,
                "{claim:?} / {line}"
            );
        }
    }
}
