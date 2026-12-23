//! A borrow, as rustc has it: the one value that a sentence with "borrow" in
//! it is made from. Its place and its kind are those of the loan in rustc's
//! borrow set; who keeps it, rustc's constraints between lifetimes say. Both
//! are filled in here and can't be set elsewhere: a maker that has no loan
//! has no such sentence.
//!
//! What rustc leaves out of its borrow set, since nothing can conflict with
//! it (a `&` through a shared reference), is taken from the MIR's own borrow
//! statement: it has the same place, kind and lifetime. What a reference
//! parameter points to is lent by the caller: its lifetime is the parameter's.
use super::claim::{Claim, How, Name};
use super::*;
use crate::facts::marks::Because;
use crate::facts::EndProjection;
use rustc_middle::mir::{BorrowKind, Local, Rvalue, StatementKind, RETURN_PLACE};
use rustc_middle::ty::{RegionVid, TyKind};
use serde::{ser::SerializeMap, Serialize, Serializer};

/// Where rustc has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Id {
    /// By its number: in the borrow set, or behind that the facts' own for a borrow statement it leaves out.
    Loan(usize),
    /// What this parameter points to.
    Caller(Local),
}

/// What is lent, by its exact place, and how.
#[derive(Clone, Debug)]
pub(crate) struct Loan { what: Name, how: How, id: Id }
// (Two are the same if a reader can't tell them apart.)
impl PartialEq for Loan { fn eq(&self, o: &Self) -> bool { self.what == o.what && self.how == o.how } }
impl Eq for Loan {}
impl GivenBack { pub fn into_loan(self) -> Loan { self.loan } }
impl Keeper { pub fn name(&self) -> Name { self.0.clone() } }
impl Loan {
    pub fn what(&self) -> &Name { &self.what }
    pub fn how(&self) -> How { self.how }
    fn number(&self) -> Option<usize> { match self.id { Id::Loan(n) => Some(n), Id::Caller(_) => None } }
    #[cfg(test)]
    pub fn of_a_test(what: &str, how: How) -> Self { Loan { what: what.into(), how, id: Id::Loan(0) } }
}

/// Several of one kind, for one sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Loans(Vec<Loan>);
impl From<Loan> for Loans { fn from(l: Loan) -> Self { Loans(vec![l]) } }
impl Loans {
    /// Those lent in this way.
    pub fn only(how: How, all: Vec<Loan>) -> Option<Self> { let all: Vec<Loan> = all.into_iter().filter(|l| l.how == how).collect(); (!all.is_empty()).then_some(Loans(all)) }
    pub fn how(&self) -> How { self.0[0].how }
    pub fn all(&self) -> &[Loan] { &self.0 }
    pub fn names(&self) -> Vec<&Name> { self.0.iter().map(|l| &l.what).collect() }
    /// Also these, if they are lent in the same way. (`false`: they aren't.)
    pub fn join(&mut self, more: &Loans) -> bool {
        if self.how() != more.how() { return false; }
        for l in &more.0 { if !self.0.contains(l) { self.0.push(l.clone()); } }
        true
    }
    /// Each only once, as a reader sees them.
    pub fn once(self) -> Self { Loans(once(&self.0)) }
    /// All of the same place and kind are among these.
    pub fn within(&self, other: &Loans) -> bool { self.0.iter().all(|l| other.0.contains(l)) }
}

/// Each of these only once, as a reader sees them.
pub(super) fn once(all: &[Loan]) -> Vec<Loan> { let mut out: Vec<Loan> = vec![]; for l in all { if !out.contains(l) { out.push(l.clone()); } } out }

/// Who keeps a loan: a variable whose type has a lifetime that rustc's constraints tie to the loan's,
/// or what of the page stands for a value without a name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub(crate) struct Keeper(Name);
impl std::ops::Deref for Keeper { type Target = Name; fn deref(&self) -> &Name { &self.0 } }
impl std::fmt::Display for Keeper { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { self.0.fmt(f) } }
impl Keeper { #[cfg(test)] pub fn of_a_test(n: &str) -> Self { Keeper(n.into()) } }

/// A loan that goes on in what the caller gets, and what stays borrowed with it out there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GivenBack { loan: Loan, root: Name }
impl GivenBack {
    pub fn loan(&self) -> &Loan { &self.loan }
    pub fn root(&self) -> &Name { &self.root }
}

/// As data: the parts of the claim it stands in.
impl Serialize for Loan {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(None)?;
        m.serialize_entry("what", &self.what)?;
        m.serialize_entry("how", &self.how)?;
        if let Some(n) = self.number() { m.serialize_entry("loan", &n)?; }
        m.end()
    }
}
impl Serialize for GivenBack {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(None)?;
        m.serialize_entry("what", &self.loan.what)?;
        m.serialize_entry("how", &self.loan.how)?;
        m.serialize_entry("root", &self.root)?;
        if let Some(n) = self.loan.number() { m.serialize_entry("loan", &n)?; }
        m.end()
    }
}
fn several<S: Serializer>(key: &'static str, how: bool, all: &[Loan], s: S) -> Result<S::Ok, S::Error> {
    let mut m = s.serialize_map(None)?;
    if how { m.serialize_entry("how", &all[0].how)?; }
    m.serialize_entry(key, &all.iter().map(|l| &l.what).collect::<Vec<_>>())?;
    m.serialize_entry("loans", &all.iter().filter_map(Loan::number).collect::<Vec<_>>())?;
    m.end()
}
impl Serialize for Loans { fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { several("of", true, &self.0, s) } }
pub(super) fn as_what<S: Serializer>(all: &[Loan], s: S) -> Result<S::Ok, S::Error> { several("what", false, all, s) }
pub(super) fn as_borrows<S: Serializer>(all: &[Loan], s: S) -> Result<S::Ok, S::Error> { several("borrows", false, all, s) }
pub(super) fn as_lender<S: Serializer>(l: &Loan, s: S) -> Result<S::Ok, S::Error> {
    let mut m = s.serialize_map(None)?;
    m.serialize_entry("lender", &l.what)?;
    m.serialize_entry("how", &l.how)?;
    if let Some(n) = l.number() { m.serialize_entry("loan", &n)?; }
    m.end()
}

/// What rustc has of a borrow.
struct Exact { place: PlaceId, how: How, region: RegionVid }

/// The words of the page for a value without a name that can keep a loan.
const OURS: [&str; 7] = ["the for loop", "the loop", "the match", "the if", "the while", "the if let", "the while let"];

impl<'tcx> Account<'_, 'tcx> {
    /// The borrow itself: in the borrow set, or its statement.
    fn exact_loan(&self, id: usize) -> Option<Exact> {
        let how = |k: &BorrowKind| match k { BorrowKind::Fake(_) => None, BorrowKind::Shared => Some(How::Shared), BorrowKind::Mut { .. } => Some(How::Mutable) };
        if let Some((_, b)) = self.borrows.location_map().get_index(id) { return Some(Exact { place: PlaceId::new(self.tcx, b.borrowed_place()), how: how(&b.kind())?, region: b.region() }); }
        let at = self.loan(id)?.issue?;
        let StatementKind::Assign(a) = &self.body[at.block].statements.get(at.statement_index)?.kind else { return None };
        let Rvalue::Ref(region, kind, place) = &a.1 else { return None };
        Some(Exact { place: PlaceId::new(self.tcx, *place), how: how(kind)?, region: region.as_var() })
    }
    /// The place in the words of the page. (What rustc reaches through a value of its own, a deref's
    /// result or a guard's reference, the facts have followed to the place the source writes.)
    fn lent_name(&self, id: usize, exact: &Exact) -> Option<(PlaceId, Name)> {
        let l = self.loan(id)?;
        let at = l.issue?;
        let mine = self.facts.bindings.locals.contains_key(&exact.place.local) && !self.hidden(exact.place.local);
        let written = l.lender_place.clone();
        // (`cur = next`: the source writes the reference, rustc lends what lies behind it.)
        let place = if mine { exact.place.clone() } else { written? };
        let name = self.place(Some(&place), &l.lender, at);
        if super::why() && l.lender_place.as_ref() != Some(&place) { eprintln!("ACCOUNT lent {id} {:?} written {:?} {}", exact.place, l.lender_place, name.text); }
        Some((place, name))
    }

    /// The loan with this number.
    pub(super) fn the_loan(&self, id: usize) -> Option<Loan> {
        let exact = self.exact_loan(id)?;
        let (_, what) = self.lent_name(id, &exact)?;
        Some(Loan { what, how: exact.how, id: Id::Loan(id) })
    }
    /// The same, told of a column: by the column's name if all of it is lent, "any element of v" of a list.
    pub(super) fn lent_on(&self, id: usize, p: &PlaceId, column: &Name) -> Option<Loan> {
        let exact = self.exact_loan(id)?;
        let (place, name) = self.lent_name(id, &exact)?;
        let at = self.loan(id)?.issue?;
        let what = if self.exact(place.clone()).contains(p) { column.clone() } else { self.all_elements(&place, at).unwrap_or(name) };
        Some(Loan { what, how: exact.how, id: Id::Loan(id) })
    }
    /// The loans that a piece of the drawing shows, told of its column.
    pub(super) fn lent_because(&self, because: &[Because], p: &PlaceId, column: &Name) -> Vec<Loan> {
        let mut out: Vec<Loan> = vec![];
        for l in because.iter().filter_map(|b| self.lent_on(b.loan, p, column)) { if !out.contains(&l) { out.push(l); } }
        out
    }
    /// What a loop's variable has of it: one element.
    pub(super) fn lent_element(&self, id: usize) -> Option<Loan> {
        let l = self.the_loan(id)?;
        Some(Loan { what: Name { text: format!("an element of {}", l.what), place: l.what.place.clone() }, ..l })
    }
    /// A value without a name that this statement borrows.
    pub(super) fn lent_temp(&self, p: &PlaceId, at: Location) -> Option<Loan> {
        let id = self.borrows.location_map().get_index_of(&at)?;
        let exact = self.exact_loan(id).filter(|e| e.place == *p)?;
        Some(Loan { what: Name::of(p, format!("the temporary {}", self.noun(p).unwrap_or_else(|| "value".into()))), how: exact.how, id: Id::Loan(id) })
    }
    /// What the caller lent with this parameter: it lies behind the reference.
    pub(super) fn lent_by_caller(&self, v: Local) -> Option<Loan> {
        let m = self.body.local_decls[v].ty.ref_mutability().filter(|_| (1..=self.body.arg_count).contains(&v.as_usize()))?;
        let p = PlaceId::local(v);
        Some(Loan { what: self.behind_it(&self.root(&p), &p), how: if m.is_mut() { How::Mutable } else { How::Shared }, id: Id::Caller(v) })
    }

    fn region_of(&self, id: Id) -> Option<RegionVid> {
        match id {
            Id::Loan(n) => self.exact_loan(n).map(|e| e.region),
            Id::Caller(v) => match self.body.local_decls[v].ty.kind() { TyKind::Ref(r, ..) => Some(r.as_var()), _ => None },
        }
    }
    /// rustc ties this variable to the loan: a lifetime in its type has to be one the loan's outlives.
    pub(super) fn tied(&self, id: Id, v: Local) -> bool {
        let Some(from) = self.region_of(id) else { return false };
        self.alive.as_ref().is_some_and(|a| a.has_from(from, v))
    }
    /// One who keeps it, if rustc says so. (Without a place: one of our words for what has no name.)
    pub(super) fn keeper_of(&self, l: &Loan, who: Name) -> Option<Keeper> {
        let is = match &who.place { Some(p) => self.tied(l.id, p.local), None => OURS.contains(&who.text.as_str()) };
        if super::why() && !is { eprintln!("ACCOUNT not tied: {} to {:?}", who.text, l); }
        is.then_some(Keeper(who))
    }
    pub(super) fn keepers_of(&self, l: &Loan, who: impl IntoIterator<Item = Name>) -> Vec<Keeper> { who.into_iter().filter_map(|n| self.keeper_of(l, n)).collect() }

    /// Of several loans that read the same: who keeps one of them.
    pub(super) fn keepers_among(&self, all: &[Loan], one: &Loan, who: Vec<Name>) -> Vec<Keeper> {
        who.into_iter().filter_map(|n| all.iter().filter(|l| *l == one).find_map(|l| self.keeper_of(l, n.clone()))).collect()
    }
    /// These have ended here: told by the column's name if rustc has no other loan of it at `at` either.
    pub(super) fn over_on(&self, ended: Loans, p: &PlaceId, column: &Name, at: Option<ways::Spot>) -> Loans {
        let still = |s: ways::Spot| self.loans_from(Some(p.local)).any(|l| l.lender_place.as_ref().is_some_and(|q| q.contains(p) || p.contains(q)) && self.loan(l.loan).is_some() && !ended.0.iter().any(|e| e.id == Id::Loan(l.loan)) && if self.is_tracked(l.loan) { self.in_force(l.loan, s) } else { self.span(l).is_none_or(|span| self.somewhere(&[span], s)) });
        match at { Some(s) if !still(s) => Loans(vec![Loan { what: column.clone(), ..ended.0[0].clone() }]), _ => ended.once() }
    }
    /// "It borrows a, so that stays borrowed while who is used."
    pub(super) fn it_borrows(&self, who: &Name, what: Vec<Loan>) -> Option<Claim> {
        let what: Vec<Loan> = what.into_iter().filter(|l| self.keeper_of(l, who.clone()).is_some()).collect();
        Some(Claim::ItBorrows { who: self.keeper_of(what.first()?, who.clone())?, what })
    }
    /// "who is a Parser that borrows a."
    pub(super) fn is_borrowing(&self, who: &Name, noun: &str, borrows: Vec<Loan>) -> Option<Claim> {
        let borrows: Vec<Loan> = borrows.into_iter().filter(|l| self.keeper_of(l, who.clone()).is_some()).collect();
        Some(Claim::IsBorrowing { what: self.keeper_of(borrows.first()?, who.clone())?, noun: noun.to_owned(), borrows })
    }

    /// The loan goes back to the caller in the function's result.
    pub(super) fn given_back(&self, id: usize) -> Option<GivenBack> {
        let mut loan = self.the_loan(id)?;
        let place = self.loan(id)?.lender_place.clone();
        let at = self.loan(id)?.issue?;
        let root = place.as_ref().map_or(loan.what.clone(), |p| {
            // (Behind a shared reference in it, only what that one points to: `&self.labels[0]`.)
            let own = (1..p.projection.len()).rev().filter(|n| p.projection[*n] == EndProjection::Deref).map(|n| PlaceId { local: p.local, projection: p.projection[..n].to_vec() })
                .find(|q| self.ty(q).is_some_and(|t| matches!(t.kind(), TyKind::Ref(_, _, m) if m.is_not())));
            match own { Some(q) => Name { text: format!("what {} points to", self.place(Some(&q), "", at)), place: None }, None => self.behind_it(&self.root(p), p) }
        });
        if self.is_ref(&PlaceId::local(RETURN_PLACE)) { loan.what = loan.what.front(); }
        Some(GivenBack { loan, root })
    }
    /// The same of a shared reference that is handed back as it is: what lies behind it stays borrowed.
    pub(super) fn handed_on(&self, r: &PlaceId, id: Option<usize>, at: Location) -> Option<GivenBack> {
        let what = self.goes_out_from(r, at);
        let loan = match id {
            Some(id) => Loan { what: what.clone(), how: self.exact_loan(id)?.how, id: Id::Loan(id) },
            None => {
                // The loans it keeps here; none of rustc's: the caller's own, if a parameter brought it.
                let kept = self.kept_by(r.local, (at, None));
                match kept.first() {
                    Some(id) if kept.len() == 1 => return self.given_back(*id),
                    Some(_) => return None,
                    None => {
                        let own = (1..=self.body.arg_count).map(Local::from_usize).filter(|v| *v == r.local || self.tied(Id::Caller(*v), r.local)).filter_map(|v| self.lent_by_caller(v)).collect::<Vec<_>>();
                        let first = own.first().filter(|f| own.iter().all(|o| o.how == f.how))?;
                        Loan { what: what.clone(), ..first.clone() }
                    }
                }
            }
        };
        Some(GivenBack { loan, root: what })
    }
}
