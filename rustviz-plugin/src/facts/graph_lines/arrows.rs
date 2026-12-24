//! Every arrow of a body, from its graph alone. An arrow says where a value or
//! a loan goes, from one dot to another, or from or to a call or the caller:
//!
//! - a value that is moved or copied (`through`: from where it ends up back to
//!   where it was);
//! - a loan: to who holds it, and back from who has it last (`ends`);
//! - what the caller gives and gets.
//!
//! Two arrows are one if they lead from the same end to the same end and say
//! the same. Nothing here knows a name or a pixel.
use super::ends::{End, Held};
use super::marks::Lines;
use super::through::{Flow, Goal, How, Source};
use crate::facts::effects::{EffectId, EffectKind, EffectSlot};
use crate::facts::left::is_part;
use crate::facts::marks::{Goes, Lent, Reason};
use crate::facts::schema::PlaceId;
use rustc_middle::mir::{BasicBlock, Location};
use std::collections::{BTreeMap, BTreeSet};

/// An end of an arrow: a dot (its column's place in `Lines::columns`, and its
/// own there), a call, or the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tip { Dot(usize, usize), Call(Location), Caller }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum What { Move, Copy, Lend { mutable: bool }, Back { mutable: bool } }

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Arrow {
    pub from: Tip,
    pub to: Tip,
    pub what: What,
    /// Where it leaves and where it arrives: each instruction it stands for.
    pub at: BTreeSet<(Location, Location)>,
    /// The loans it stands for, or the values that go along it.
    pub lent: BTreeSet<Lent>,
    pub goes: BTreeSet<Goes>,
    /// It stands for what arrives, not for what leaves: something on the way
    /// takes it out of that, or it arrives on every pass of a loop.
    pub arrives: bool,
    /// What of the program it stands for.
    pub events: Vec<EffectId>,
}

impl Arrow {
    /// Why it is drawn. (An arrow of a value without the value is a mistake here.)
    pub(crate) fn why(&self) -> Reason {
        let (goes, lent) = (self.goes.iter().cloned().collect(), self.lent.iter().copied().collect());
        match self.what {
            What::Move if self.from == Tip::Caller => Reason::Given,
            What::Move | What::Copy if self.arrives => Reason::Arrives { copied: self.what == What::Copy, each: goes },
            What::Move | What::Copy => Reason::Goes { copied: self.what == What::Copy, each: goes },
            What::Lend { mutable } => Reason::Lent { mutable, arrives: self.arrives, each: lent },
            What::Back { mutable } => Reason::Back { mutable, each: lent },
        }
    }
}

/// A call with a sign of its own. (`result`: whether what comes out is said to
/// come from it. `vec![1, 2]` is a value, no call.)
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sign { pub at: Location, pub result: bool }

/// The sign of a call: none if it is only machinery (a `for`'s `next`, a `?`'s
/// `branch`, the `deref` in `v.len()`). A macro's many calls have one.
pub(crate) type Called<'a> = &'a dyn Fn(Location) -> Option<Sign>;

/// What a dot does with an instruction.
#[derive(Clone, Copy)]
enum Role { Does, Gets, Back }

/// (`on`: the calls whose result goes straight into another call.)
struct List<'a> { lines: &'a Lines, places: Vec<&'a [PlaceId]>, of: BTreeMap<(Tip, Tip, What), Arrow>, on: BTreeSet<(Location, Location)> }

impl List<'_> {
    fn column(&self, p: &PlaceId) -> Option<usize> { self.places.iter().position(|all| all.contains(p)) }

    fn dot(&self, p: &PlaceId, at: Location, role: Role) -> Option<Tip> {
        let c = self.column(p)?;
        let has = |d: &super::marks::Dot| match role { Role::Does => &d.does, Role::Gets => &d.gets, Role::Back => &d.back }.contains(&at);
        self.lines.columns[c].dots.iter().position(has).map(|d| Tip::Dot(c, d))
    }

    fn row(&self, t: Tip) -> usize { if let Tip::Dot(c, d) = t { self.lines.columns[c].drawn.dots[d].row } else { 0 } }

    fn add(&mut self, from: Tip, to: Tip, what: What, at: (Location, Location)) -> &mut Arrow {
        let new = || Arrow { from, to, what, at: BTreeSet::new(), lent: BTreeSet::new(), goes: BTreeSet::new(), arrives: false, events: Vec::new() };
        let a = self.of.entry((from, to, what)).or_insert_with(new);
        a.at.insert(at);
        a
    }
}

/// `places`: each column's. `loan`: the one made at an instruction. `given`: the
/// parameters that aren't references.
pub(super) fn arrows(lines: &Lines, places: Vec<&[PlaceId]>, flows: &[Flow], held: &[Held], back: &[End], called: Called<'_>, loan: &dyn Fn(Location) -> Option<usize>, given: &[PlaceId]) -> Vec<Arrow> {
    let mut list = List { lines, places, of: BTreeMap::new(), on: BTreeSet::new() };
    for p in given {
        let Some(c) = list.column(p) else { continue };
        let first = lines.columns[c].drawn.dots.iter().position(|d| d.what.contains("param"));
        if let Some(d) = first { list.add(Tip::Caller, Tip::Dot(c, d), What::Move, (Location::START, Location::START)); }
    }
    for f in flows {
        // (From the last dot of its column that borrows it on.)
        let again = if let Source::Column(p) = &f.from { f.on.iter().find_map(|&l| Some((list.dot(p, l, Role::Does)?, l))) } else { None };
        let out = again.map_or(f.out, |a| a.1);
        let from = match &f.from {
            Source::Column(p) => list.dot(p, out, Role::Does),
            Source::Call => called(f.out).filter(|s| s.result).map(|s| Tip::Call(s.at)),
            Source::Listed => continue,
        };
        let to = match &f.to {
            Goal::Column(p) => list.dot(p, f.into, Role::Gets).or_else(|| list.dot(p, f.lent?, Role::Does)),
            Goal::Call(l) => called(*l).map(|s| Tip::Call(s.at)),
            Goal::Caller => Some(Tip::Caller),
        };
        let (Some(from), Some(to)) = (from, to) else { continue };
        if let (Tip::Call(a), Tip::Call(b)) = (from, to) { list.on.insert((a, b)); continue; }
        if let (Tip::Dot(a, _), Tip::Dot(b, _)) = (from, to) { if a == b { continue; } }
        let what = match f.how { How::Move => What::Move, How::Copy => What::Copy, How::Shared => What::Lend { mutable: false }, How::Mut => What::Lend { mutable: true } };
        let a = list.add(from, to, what, (out, f.into));
        if f.how.lends() { a.lent.insert(Lent { loan: loan(f.out), out: f.out, into: f.into }); } else { a.goes.insert(f.goes.clone()); }
        a.arrives |= f.taken_out && !f.how.lends() && matches!((from, to), (Tip::Dot(..), Tip::Dot(..)));
    }
    // A loan goes back from who has it last: not from one that passes it on
    // there, to one that gives it back.
    let passes_on = |e: &End| flows.iter().filter(|f| f.out == e.by && matches!(&f.from, Source::Column(p) if *p == e.holder))
        .any(|f| matches!(&f.to, Goal::Column(to) if back.iter().any(|o| o.loan == e.loan && o.at == e.at && o.holder == *to && *to != e.holder)));
    for e in back.iter().filter(|e| !passes_on(e)) {
        let (Some(from), Some(to)) = (list.dot(&e.holder, e.by, Role::Does), list.dot(&e.lender, e.at, Role::Back)) else { continue };
        list.add(from, to, What::Back { mutable: e.mutable }, (e.by, e.at)).lent.insert(Lent { loan: Some(e.loan), out: e.by, into: e.at });
    }
    lent(&mut list, held);
    list.of.into_values().collect()
}

/// Who holds a loan has got it: to each dot where a column gets it leads an
/// arrow from one that had it. Where none does, one goes there from where the
/// loan starts, if that is on the same row; then from the column that had it
/// last before.
fn lent(list: &mut List<'_>, all: &[Held]) {
    let lines = list.lines;
    let dots = |c: usize, role: Role| lines.columns[c].dots.iter().enumerate()
        .flat_map(move |(d, dot)| match role { Role::Does => &dot.does, Role::Gets => &dot.gets, Role::Back => &dot.back }.iter().map(move |&l| (d, l)));
    let row = |c: usize, d: usize| lines.columns[c].drawn.dots[d].row;
    for own_row in [true, false] {
        for e in all {
            let Some(tail) = list.dot(&e.lender, e.made, Role::Does) else { continue };
            let Tip::Dot(lender, start) = tail else { continue };
            // (Where a call puts it into what it has by `&mut`, that is used there.)
            let mut heads: Vec<(usize, usize, Location)> = e.puts.iter().filter(|(_, l)| lines.onward.leads(e.made, *l)).filter_map(|(h, l)| {
                let c = list.column(h)?;
                let by_call = || list.of.keys().find_map(|k| match *k { (Tip::Dot(a, d), Tip::Call(at), _) if a == c && at == *l => Some(d), _ => None });
                let d = dots(c, Role::Gets).chain(dots(c, Role::Does)).find(|x| x.1 == *l).map(|x| x.0).or_else(by_call)?;
                (c != lender && if own_row { row(c, d) == row(lender, start) } else { row(c, d) > row(lender, start) }).then_some((c, d, *l))
            }).collect();
            heads.sort_by_key(|&(c, d, l)| (row(c, d), l, c));
            heads.dedup();
            for (to, d, into) in heads {
                let head = Tip::Dot(to, d);
                if arrives(list, lender, tail, head) { continue; }
                // (Not one that got it together with it.)
                let before = e.by.iter().filter(|_| !own_row).filter_map(|p| list.column(p)).filter(|&c| c != to && c != lender)
                    .filter(|&c| e.on.iter().any(|(h, by, l)| *l == into && list.column(h) == Some(c) && list.column(by) == Some(to)) && e.puts.iter().any(|(h, l)| *l != into && list.column(h) == Some(c) && lines.onward.leads(e.made, *l) && lines.onward.leads(*l, into)))
                    .filter_map(|c| dots(c, Role::Does).filter(|&(d2, l)| row(c, d2) <= row(to, d) && lines.onward.leads(l, into)).map(|(d2, l)| (row(c, d2), l, Tip::Dot(c, d2))).max()).max();
                // (Or it had it itself.)
                if !own_row && before.is_none() && dots(to, Role::Gets).any(|(d2, l)| row(to, d2) < row(to, d) && lines.onward.leads(e.made, l) && lines.onward.leads(l, into)) { continue; }
                let (made, from) = before.map_or((e.made, tail), |(_, l, t)| (l, t));
                if from != tail && arrives(list, lender, from, head) { continue; }
                list.add(from, head, What::Lend { mutable: e.mutable }, (made, into)).lent.insert(Lent { loan: e.loan, out: made, into });
            }
        }
    }
}

/// Whether a way of arrows leads from one dot, or one further down in its
/// column, to another. (A call is one step.
/// What it borrows mutably it can put something into: `list.push(x)`. What it
/// makes from a holder has the loan from there; what it borrows from the
/// `lender` itself gets an arrow of its own.)
fn arrives(list: &List<'_>, lender: usize, tail: Tip, head: Tip) -> bool {
    #[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
    enum Step { Column(usize), Call(Location) }
    // (What goes into a variable goes into its parts.)
    let meets = |a: Step, b: Step| a == b || matches!((a, b), (Step::Column(a), Step::Column(b)) if list.places[a].iter().any(|p| list.places[b].iter().any(|q| is_part(p, q) || is_part(q, p))));
    let step = |t: Tip| match t { Tip::Dot(c, _) => Some(Step::Column(c)), Tip::Call(l) => Some(Step::Call(l)), Tip::Caller => None };
    let mut on: Vec<(Step, Tip, Tip)> = Vec::new();
    for (from, to, what) in list.of.keys() {
        let (Some(a), Some(b)) = (step(*from), step(*to)) else { continue };
        match (what, b) {
            (What::Back { .. }, _) => {}
            (What::Lend { mutable }, Step::Call(_)) => {
                if *mutable { on.push((b, *to, *from)); }
                if !meets(a, Step::Column(lender)) { on.push((a, *from, *to)); }
            }
            _ => on.push((a, *from, *to)),
        }
    }
    on.extend(list.on.iter().map(|&(a, b)| (Step::Call(a), Tip::Call(a), Tip::Call(b))));
    let mut met: BTreeSet<Step> = BTreeSet::new();
    let mut open: Vec<Tip> = on.iter().filter(|x| step(tail).is_some_and(|s| meets(s, x.0)) && list.row(x.1) >= list.row(tail)).map(|x| x.2).collect();
    while let Some(t) = open.pop() {
        if t == head { return true; }
        let Some(s) = step(t).filter(|s| met.insert(*s)) else { continue };
        open.extend(on.iter().filter(|x| meets(s, x.0)).map(|x| x.2));
    }
    false
}

/// Gives each arrow the events it stands for. (`all`: a body's, each with its
/// place.)
pub(super) fn events(list: &mut [Arrow], places: &[&[PlaceId]], all: &[(EffectId, Option<PlaceId>)], next: &dyn Fn(BasicBlock) -> Vec<BasicBlock>) {
    // Whether a way leads around to an instruction again, and not by another.
    let again = |at: Location, by: Location| {
        let (mut met, mut open) = (BTreeSet::from([by.block]), next(at.block));
        while let Some(b) = open.pop() { if b == at.block { return b != by.block; } if met.insert(b) { open.extend(next(b)); } }
        false
    };
    for a in list {
        a.arrives |= matches!((a.what, a.to), (What::Lend { .. } | What::Copy | What::Move, Tip::Dot(..))) && matches!(a.from, Tip::Dot(..)) && a.at.iter().all(|&(from, to)| again(to, from));
        let of = |t: Tip, p: &Option<PlaceId>| match (t, p) { (Tip::Dot(c, _), Some(p)) => places[c].iter().any(|q| is_part(p, q) || is_part(q, p)), _ => false };
        let gets = |p: &Option<PlaceId>| match (a.to, p) { (Tip::Dot(c, _), Some(p)) => places[c].iter().any(|q| is_part(p, q)), _ => false };
        let lent = |e: &EffectId| matches!(&e.slot, EffectSlot::Loan(l) if a.lent.iter().any(|x| x.loan == Some(l.loan)));
        let (from, to): (BTreeSet<Location>, BTreeSet<Location>) = a.at.iter().copied().unzip();
        a.events = all.iter().filter(|(e, p)| match a.what {
            What::Move | What::Copy | What::Lend { .. } if a.arrives => e.role == EffectKind::Init && to.contains(&e.occurrence.at) && gets(p),
            What::Move | What::Copy if matches!(a.from, Tip::Dot(..)) => matches!(e.role, EffectKind::Move | EffectKind::Copy) && from.contains(&e.occurrence.at) && of(a.from, p),
            What::Move | What::Copy => e.role == EffectKind::Init && to.contains(&e.occurrence.at) && gets(p),
            What::Lend { .. } => e.role == EffectKind::Borrow && (lent(e) || a.lent.iter().all(|x| x.loan.is_none()) && from.contains(&e.occurrence.at) && of(a.from, p)),
            What::Back { .. } => matches!(e.role, EffectKind::BorrowEnd | EffectKind::HoldEnd) && to.contains(&e.occurrence.at) && lent(e),
        }).map(|(e, _)| e.clone()).collect();
        // (What goes through a place without a column: by its instruction alone.)
        if a.events.is_empty() && matches!((a.what, a.from), (What::Move | What::Copy | What::Lend { .. }, Tip::Dot(..))) {
            a.events = all.iter().filter(|(e, _)| matches!(e.role, EffectKind::Move | EffectKind::Copy | EffectKind::Borrow) && from.contains(&e.occurrence.at)).map(|(e, _)| e.clone()).collect();
        }
    }
}

/// One line for each, for `NAME.arrows`: what, from, to, the rows of both.
pub(super) fn to_text(lines: &Lines, all: &[Arrow], name: &dyn Fn(Location) -> String) -> String {
    let tip = |t: Tip, at: Location| match t {
        Tip::Dot(c, d) => (lines.columns[c].drawn.name.clone(), lines.columns[c].drawn.dots[d].row),
        Tip::Call(l) => (name(l), lines.rows.get(&l).copied().unwrap_or(0)),
        Tip::Caller => ("caller".to_owned(), lines.rows.get(&at).copied().unwrap_or(0)),
    };
    all.iter().filter_map(|a| a.at.first().map(|at| (a, *at))).map(|(a, at)| {
        let ((from, r), (to, q)) = (tip(a.from, at.0), tip(a.to, at.1));
        let what = match a.what { What::Move => "move", What::Copy => "copy", What::Lend { mutable: false } => "lend", What::Lend { .. } => "lend-mut", What::Back { mutable: false } => "back", What::Back { .. } => "back-mut" };
        format!("{what}\t{from}\t{to}\t{r}\t{q}\t{at:?}\n")
    }).collect()
}
