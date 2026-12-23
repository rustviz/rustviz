//! The approved sentences of a RustViz page. Inputs are the reasons attached
//! to a mark. This crate can neither ask the compiler nor inspect the drawing.
#![forbid(unsafe_code)]

mod claim;
pub use claim::*;
use serde::{Serialize, Serializer, ser::SerializeMap};

/// Source identities for independent checks. They have no part in wording.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Place {
    pub local: usize,
    pub projection: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Deref,
    Field(usize),
    Index(usize),
    ConstantIndex { offset: u64, min_length: u64, from_end: bool },
    Subslice { from: u64, to: u64, from_end: bool },
    Downcast(usize),
    OpaqueCast(String),
    UnwrapUnsafeBinder(String),
}

/// The condition of one sentence. An arm is named only before the join.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Case {
    When { test: String, yes: bool },
    Arm(String),
    InArm,
    Success,
    Early,
    On(usize),
    LastPass,
    EachPass,
}

impl Case {
    fn words(&self) -> String {
        match self {
            Self::When { test, yes } => format!("When {test} is {yes}, "),
            Self::Arm(arm) => format!("In the {arm} arm, "),
            Self::InArm => "In this arm, ".into(),
            Self::Success => "When ? succeeds, ".into(),
            Self::Early => "When ? returns early, ".into(),
            Self::On(n) => format!("On L{n}, "),
            Self::LastPass => "After the last pass, ".into(),
            Self::EachPass => "On each pass, ".into(),
        }
    }
}

/// The issuer supplies the identity even when a place is borrowed twice.
/// Loans of the caller have no index in this body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loan {
    what: Name,
    how: How,
    number: Option<usize>,
}
impl Loan {
    pub fn record(what: Name, how: How, number: Option<usize>) -> Self {
        Self { what, how, number }
    }
    pub fn what(&self) -> &Name { &self.what }
    pub fn how(&self) -> How { self.how }
    #[cfg(test)]
    fn of_a_test(what: &str, how: How) -> Self { Self::record(what.into(), how, Some(0)) }

    fn fields<S: Serializer>(&self, key: &str, s: S) -> Result<S::Ok, S::Error> {
        let mut fields = s.serialize_map(None)?;
        fields.serialize_entry(key, &self.what)?;
        fields.serialize_entry("how", &self.how)?;
        if let Some(n) = self.number { fields.serialize_entry("loan", &n)?; }
        fields.end()
    }
}
impl Serialize for Loan {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { self.fields("what", s) }
}
fn as_lender<S: Serializer>(loan: &Loan, s: S) -> Result<S::Ok, S::Error> { loan.fields("lender", s) }

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GivenBack {
    #[serde(flatten)] pub loan: Loan,
    pub root: Name,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Keeper(pub Name);
impl std::fmt::Display for Keeper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { self.0.fmt(f) }
}
#[cfg(test)]
impl Keeper { fn of_a_test(n: &str) -> Self { Self(n.into()) } }

/// At least one loan. Only loans of the same kind can share one ending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loans(Vec<Loan>);
impl From<Loan> for Loans { fn from(l: Loan) -> Self { Self(vec![l]) } }
impl Loans {
    pub fn how(&self) -> How { self.0[0].how }
    pub fn names(&self) -> Vec<&Name> { self.0.iter().map(Loan::what).collect() }
    pub fn push(&mut self, loan: Loan) {
        assert_eq!(loan.how, self.how());
        self.0.push(loan);
    }
}
fn group<S: Serializer>(key: &str, loans: &[Loan], how: Option<How>, s: S) -> Result<S::Ok, S::Error> {
    let mut fields = s.serialize_map(None)?;
    if let Some(h) = how { fields.serialize_entry("how", &h)?; }
    fields.serialize_entry(key, &loans.iter().map(Loan::what).collect::<Vec<_>>())?;
    fields.serialize_entry("loans", &loans.iter().filter_map(|l| l.number).collect::<Vec<_>>())?;
    fields.end()
}
impl Serialize for Loans {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { group("of", &self.0, Some(self.how()), s) }
}
fn as_what<S: Serializer>(loans: &[Loan], s: S) -> Result<S::Ok, S::Error> { group("what", loans, None, s) }
fn as_borrows<S: Serializer>(loans: &[Loan], s: S) -> Result<S::Ok, S::Error> { group("borrows", loans, None, s) }
