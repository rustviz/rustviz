//! The approved sentences of a RustViz page. Inputs are the reasons attached
//! to a mark. This crate can neither ask the compiler nor inspect the drawing.
#![forbid(unsafe_code)]

mod wording;
mod callee;
pub use callee::Callee;
pub use wording::Wording;
mod claim;
pub use claim::{Environment,Name,How,To,By,Then,Declaration,macro_written_functions};
mod type_name;
pub use type_name::{RustType,TypeName,TypeForm,Parameter,ConstExpr,Bounds,Refinement,Binder};
mod fact;
pub use fact::*;
mod say;
pub use say::{caption,with_limits,with_steps,Bullet,Caption};
use serde::{Serialize, Serializer, ser::SerializeMap};

use std::num::NonZeroUsize;

/// `x`, `x₂`, `x₃`, …: the display name of the `n`th (1-based) variable
/// called `ident` in a fn body.
pub fn numbered_name(ident: &str, n: usize) -> String {
    if n <= 1 {
        return ident.to_owned();
    }
    const SUB: [char; 10] = ['₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉'];
    let digits: String = n
        .to_string()
        .chars()
        .map(|d| SUB[d.to_digit(10).unwrap() as usize])
        .collect();
    format!("{}{}", ident, digits)
}

/// The same selection numbers the code and every reference to it.
/// File rows hidden by the author have no number on this panel.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Panel {
    hidden: std::sync::Arc<[NonZeroUsize]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Row(NonZeroUsize);

impl Panel {
    pub fn hiding(lines: impl IntoIterator<Item=NonZeroUsize>) -> Self {
        let mut hidden: Vec<_> = lines.into_iter().collect();
        hidden.sort_unstable();
        hidden.dedup();
        Self { hidden: hidden.into() }
    }

    pub fn is_complete(&self) -> bool { self.hidden.is_empty() }

    pub fn row(&self, file: NonZeroUsize) -> Option<Row> {
        let skipped = self.hidden.binary_search(&file).err()?;
        NonZeroUsize::new(file.get() - skipped).map(Row)
    }
}

impl Row {
    pub fn number(self) -> NonZeroUsize { self.0 }
}

/// The constructor is given the common marked end of the restriction.
/// An end on the entrance itself cannot be a deadline for the next gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct Deadline(Row);

impl Deadline {
    pub fn after(here: Row, end: Row) -> Option<Self> {
        (end > here).then_some(Self(end))
    }

    pub fn row(self) -> Row { self.0 }
}

#[cfg(test)]
fn printed(n: usize) -> Row {
    Panel::default().row(NonZeroUsize::new(n).unwrap()).unwrap()
}

#[cfg(test)]
#[test]
fn deadlines_are_strictly_ahead_on_the_visible_panel() {
    let panel=Panel::hiding([6, 1, 6, 3].map(|r|NonZeroUsize::new(r).unwrap()));
    let at=|n|panel.row(NonZeroUsize::new(n).unwrap());
    assert_eq!(at(1),None);
    assert_eq!(at(2),Some(printed(1)));
    assert_eq!(at(6),None);
    let here=at(5).unwrap();
    assert_eq!(Deadline::after(here,at(2).unwrap()),None);
    assert_eq!(Deadline::after(here,here),None);
    assert_eq!(Deadline::after(here,at(7).unwrap()).unwrap().row(),printed(4));
}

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

/// Fixed introductions for the two exits of ? and the two paths of for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Case {
    Success,
    Early,
    LastPass,
    EachPass,
}

impl Case {
    fn words(&self) -> &'static str {
        match self {
            Self::Success => "When ? succeeds, ",
            Self::Early => "When ? returns early, ",
            Self::LastPass => "After the last pass, ",
            Self::EachPass => "On each pass, ",
        }
    }
}

/// The issuer supplies the identity even when a place is borrowed twice.
/// Loans of the caller have no index in this body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loan {
    what: Name,
    also: Vec<Name>,
    how: How,
    number: Option<usize>,
}
impl Loan {
    pub fn record(what: Name, how: How, number: Option<usize>) -> Self {
        Self { what, how, number, also:vec![] }
    }
    /// Several written reborrows can share one captured prefix and
    /// one loan. Issue and restriction have a sentence per subject.
    pub fn with_others(mut self,rest:impl Iterator<Item=Name>)->Self {
        self.also.extend(rest);
        self
    }
    pub fn others(&self)->&[Name] { &self.also }
    fn subjects(&self)->impl Iterator<Item=&Name> {
        std::iter::once(&self.what).chain(&self.also)
    }
    pub fn what(&self) -> &Name { &self.what }
    pub fn how(&self) -> How { self.how }
    pub fn number(&self) -> Option<usize> { self.number }
    #[cfg(test)]
    fn of_a_test(what: &str, how: How) -> Self { Self::record(what.into(), how, Some(0)) }

    fn fields<S: Serializer>(&self, key: &str, s: S) -> Result<S::Ok, S::Error> {
        let mut fields = s.serialize_map(None)?;
        fields.serialize_entry(key, &self.what)?;
        if !self.also.is_empty() { fields.serialize_entry("also", &self.also)?; }
        fields.serialize_entry("how", &self.how)?;
        if let Some(n) = self.number { fields.serialize_entry("loan", &n)?; }
        fields.end()
    }
}
impl Serialize for Loan {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { self.fields("what", s) }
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
    fn how(&self) -> How { self.0[0].how }
    fn iter(&self) -> impl Iterator<Item=&Loan> { self.0.iter() }
    // Several loan identities can end in one place. Only the list of
    // subjects in the sentence coalesces equal names.
    fn names(&self) -> Vec<&Name> {
        let mut names = Vec::new();
        for name in self.iter().flat_map(Loan::subjects) {
            if !names.contains(&name) { names.push(name); }
        }
        names
    }
    fn push(&mut self, loan: Loan) {
        assert_eq!(loan.how, self.how());
        if !self.0.contains(&loan) { self.0.push(loan); }
    }
}
fn group<S: Serializer>(key: &str, names: Vec<&Name>, loans: &[Loan], how: Option<How>, s: S) -> Result<S::Ok, S::Error> {
    let mut fields = s.serialize_map(None)?;
    if let Some(h) = how { fields.serialize_entry("how", &h)?; }
    fields.serialize_entry(key, &names)?;
    fields.serialize_entry("loans", &loans.iter().filter_map(|l| l.number).collect::<Vec<_>>())?;
    fields.end()
}
impl Serialize for Loans {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { group("of", self.names(), &self.0, Some(self.how()), s) }
}
fn as_borrows<S: Serializer>(loans: &[Loan], s: S) -> Result<S::Ok, S::Error> { group("borrows", loans.iter().flat_map(Loan::subjects).collect(), loans, None, s) }
