//! The grammar. Every sentence of the trial is made here, one form per
//! kind of event (`event`) or state (`state`).
use super::*;
use super::paths::Point;
use super::ways::{Case, Content, Span, Spot, Told};
use super::points::To;
use crate::facts::{table::Init, DropHow, EndProjection, Fact, FactBorrowKind, FactDest, LentKind, LoanInfo, LoanSource};
use rustc_middle::ty::TyKind;
use std::collections::BTreeSet;

/// One event's words. Loan ends stay in parts until the text is put
/// together: several with one cause are one sentence.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Said {
    Plain(String),
    End { because: String, kind: &'static str, of: Vec<String>, still: String, when: When },
}
impl Said {
    pub fn text(&self) -> String {
        match self {
            Said::Plain(s) => up(s),
            // Only some of the ways here have this borrow.
            Said::End { because, of, still, when: When::Some, .. } => {
                let what = if still.is_empty() { format!("{} {} borrowed any more after this.", list(of, "and"), if of.len() == 1 { "isn’t" } else { "aren’t" }) } else { still.trim_start().to_owned() };
                if because.is_empty() { what } else { format!("{because}. {what}") }
            }
            Said::End { because, kind, of, still, .. } => {
                let kind = if *kind == "mutably" { "mutable" } else { "immutable" };
                let (s, v) = if of.len() == 1 { ("", "ends") } else { ("s", "end") };
                let what = format!("he {kind} borrow{s} of {} {v} here.{still}", list(of, "and"));
                if because.is_empty() { format!("T{what}") } else { format!("{because}, so t{what}") }
            }
        }
    }
}

/// How the event's place lies to the column.
/// What happens to the variable that kept a borrow last, so that it ends.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Fate {
    /// Not read again. `anew`: it gets another value later.
    LastUse { anew: bool },
    /// This place in it gets a new value.
    NewValue(String),
    /// The new value brought this borrow, and nobody reads it.
    NewUnused,
    /// `old`: at a new value. `unsure`: only if it still has one.
    Dropped { old: bool, unsure: bool },
    Scope,
    /// It exists only on other ways than this one.
    Elsewhere,
}

/// On which of its paths an end ends a borrow.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum When { Every, Case(Case), Some }

/// How the event's place lies to the column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Rel { Is, Part, Whole, Behind }

fn list(items: &[String], word: &str) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} {word} {b}"),
        [rest @ .., last] => format!("{} {word} {last}", rest.join(", ")),
    }
}
fn whole_noun(t: &str) -> bool { !matches!(t, "value" | "tuple" | "array" | "closure") }
fn article(noun: &str) -> String {
    let an = noun.starts_with(['A', 'E', 'I', 'O', 'a', 'e', 'i', 'o']) || noun == "H" || noun.starts_with("Rc") || noun.starts_with("Rw") || noun.starts_with("Rng");
    format!("{} {noun}", if an { "an" } else { "a" })
}
fn call(name: &str) -> Option<&str> { name.strip_suffix("()").filter(|n| !n.starts_with('<')) }
fn cap(s: &str) -> String { if ["the ", "this ", "indexing "].iter().any(|w| s.starts_with(w)) { format!("{}{}", s[..1].to_uppercase(), &s[1..]) } else { s.to_owned() } }
fn up(s: &str) -> String {
    let ours = ["the value inside ", "the field ", "the last element of ", "an element of ", "a slice of ", "one of the values inside ", "what ", "the temporary ", "a temporary value", "the function’s "];
    if ours.iter().any(|w| s.starts_with(w)) { format!("{}{}", s[..1].to_uppercase(), &s[1..]) } else { s.to_owned() }
}
/// The reference that a place lies behind.
fn how_holder(p: &PlaceId) -> Option<PlaceId> {
    let i = p.projection.iter().rposition(|s| *s == EndProjection::Deref)?;
    Some(PlaceId { local: p.local, projection: p.projection[..i].to_vec() })
}
fn adverb(k: FactBorrowKind) -> &'static str { if k == FactBorrowKind::Shared { "immutably" } else { "mutably" } }

impl<'a, 'tcx> Account<'a, 'tcx> {
    // ---- names -------------------------------------------------------

    /// A variable's name; with its line if another one has the same name.
    pub fn shown(&self, name: &str) -> String {
        let end = name.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(name.len());
        let (root, rest) = name.split_at(end);
        let sub = |c: char| ('₀'..='₉').contains(&c);
        // (The model numbers shadowing variables: `s`, `s₂`.)
        let base = |n: &str| n.trim_end_matches(|c: char| sub(c) || c == '\u{e000}').to_owned();
        let (root, rest) = match name.find(sub) {
            Some(i) if name[..i].chars().all(|c| c.is_alphanumeric() || c == '_') => {
                let j = name[i..].find(|c: char| !sub(c)).map_or(name.len(), |j| i + j);
                name.split_at(j)
            }
            _ => (root, rest),
        };
        let Some(var) = self.facts.vars.iter().find(|v| v.name == root) else { return name.to_owned() };
        let twin = self.facts.vars.iter().any(|v| v.name != root && base(&v.name) == base(root));
        let plain = format!("{}{rest}", base(root));
        match self.line(var.decl_line).filter(|_| twin) {
            Some(l) => format!("{plain} from L{l}"),
            None => plain,
        }
    }

    /// An event's place in words. (`written`: for a loan without a place.)
    fn place(&self, p: Option<&PlaceId>, written: &str, at: Location) -> String {
        let Some(p) = p else { return self.shown(written) };
        // (Behind a reference without a name: the place it points to.)
        if !self.facts.bindings.locals.contains_key(&p.local) && self.facts.column(p).is_none() {
            if let Some(i) = p.projection.iter().position(|s| *s == EndProjection::Deref) {
                let front = PlaceId { local: p.local, projection: p.projection[..i].to_vec() };
                if let Some(Told::One(sets)) = self.points(&front, (at, None), 0) {
                    if let [To::At(q)] = &sets.iter().flatten().cloned().collect::<Vec<_>>()[..] {
                        let mut q = q.clone();
                        q.projection.extend(p.projection[i + 1..].iter().cloned());
                        if self.facts.bindings.locals.contains_key(&q.local) { return super::place::name(&self.exact_place(&q, at)); }
                    }
                }
            }
        }
        super::place::name(&self.exact_place(p, at))
    }

    pub(super) fn noun(&self, p: &PlaceId) -> Option<String> {
        let ty = self.ty(p)?;
        Some(match ty.kind() {
            TyKind::Ref(_, to, m) => match to.kind() {
                TyKind::Str if m.is_not() => "&str".into(),
                _ if m.is_mut() => "mutable reference".into(),
                _ => "immutable reference".into(),
            },
            TyKind::Adt(d, _) => {
                let name = self.tcx.item_name(d.did()).to_string();
                // The program's own `String` must not read like the standard one.
                if d.did().is_local() && matches!(name.as_str(), "String" | "Vec" | "Option" | "Result" | "Box" | "Rc" | "Arc" | "Cell" | "RefCell" | "HashMap") { self.tcx.def_path_str(d.did()) } else { name }
            }
            TyKind::Closure(..) => "closure".into(),
            TyKind::Array(..) => "array".into(),
            TyKind::Tuple(f) if !f.is_empty() => "tuple".into(),
            TyKind::Bool | TyKind::Char | TyKind::Int(_) | TyKind::Uint(_) | TyKind::Float(_) => ty.to_string(),
            _ => "value".into(),
        })
    }
    fn needs_drop(&self, p: &PlaceId) -> bool {
        self.ty(p).is_some_and(|t| t.needs_drop(self.tcx, self.body.typing_env(self.tcx)))
    }
    fn generic(&self, p: &PlaceId) -> bool {
        self.ty(p).is_some_and(|t| matches!(t.kind(), TyKind::Param(_) | TyKind::Alias(..)))
    }
    /// The type is known to have a cell inside. (A type parameter isn't.)
    fn has_cell(&self, p: &PlaceId) -> bool {
        fn look<'t>(tcx: TyCtxt<'t>, t: rustc_middle::ty::Ty<'t>, deep: usize) -> bool {
            match t.kind() {
                _ if deep > 6 => true,
                TyKind::Adt(d, args) => d.is_unsafe_cell() || !d.is_box() && !d.is_phantom_data() && d.all_fields().any(|f| look(tcx, tcx.erase_and_anonymize_regions(f.ty(tcx, args)), deep + 1)),
                TyKind::Tuple(f) => f.iter().any(|t| look(tcx, t, deep + 1)),
                TyKind::Array(t, _) => look(tcx, *t, deep + 1),
                TyKind::Closure(_, args) => args.as_closure().upvar_tys().iter().any(|t| look(tcx, t, deep + 1)),
                _ => false,
            }
        }
        self.cell(p) && self.ty(p).is_some_and(|t| look(self.tcx, t, 0))
    }
    /// The reference a place lies behind, and whether it is mutable.
    fn through(&self, p: &PlaceId) -> Option<(String, bool)> {
        let mut mutable = true;
        let mut name = None;
        for (i, s) in p.projection.iter().enumerate().filter(|(_, s)| **s == EndProjection::Deref) {
            let _ = s;
            let r = PlaceId { local: p.local, projection: p.projection[..i].to_vec() };
            let Some(m) = self.ty(&r)?.ref_mutability() else { continue };
            mutable &= m.is_mut();
            name = Some(self.facts.column(&r).map_or_else(|| self.root(p), |c| self.shown(&c.name)));
        }
        Some((name?, mutable))
    }
    /// `Rc` and `Arc`: a clone shares the value.
    fn shares(&self, p: &PlaceId) -> bool {
        self.ty(p).and_then(|t| t.ty_adt_def()).is_some_and(|d| [rustc_span::sym::Rc, rustc_span::sym::Arc].iter().any(|s| self.tcx.is_diagnostic_item(*s, d.did())))
    }
    /// "The String inside Ok moves to n." The value of a plain assignment, by
    /// what rustc does with its operand.
    fn arrival(&self, e: &Event<'_>, p: &PlaceId, x: &str, t: &str) -> Option<String> {
        use rustc_middle::mir::{Operand, Rvalue, StatementKind};
        let at = e.ev.occurrence.at;
        let st = self.body[at.block].statements.get(at.statement_index)?;
        let StatementKind::Assign(a) = &st.kind else { return None };
        let Rvalue::Use(op) = &a.1 else { return None };
        let (moves, q) = match op { Operand::Move(q) => (true, PlaceId::new(self.tcx, *q)), Operand::Copy(q) => (false, PlaceId::new(self.tcx, *q)), _ => return None };
        let how = if moves && !self.is_copy(p) { "moves" } else { "is copied" };
        let the = if t == "value" { "The value".to_owned() } else { format!("The {t}") };
        if let Some(v) = self.unwrapped(e.ev, &q) { return Some(format!("{the} inside {v} {how} to {x}.")); }
        if self.hidden(q.local) { return Some(format!("{x} gets {}.", super::place::name(&self.exact_place(&q, at)))); }
        let named = self.facts.bindings.locals.get(&q.local);
        // A `for` loop hands out its next element.
        if named.is_none() && self.facts.iterators.iter().any(|i| i.bindings.iter().any(|b| b.local == p.local)) {
            let to = if self.is_ref(p) { self.targets(p, self.behind(e), e.row) } else { vec![] };
            return Some(match to.first() {
                Some((_, w)) if w.starts_with("an element of ") => format!("{x} points to the next element of {}.", w.trim_start_matches("an element of ")),
                _ if how == "moves" && self.needs_drop(p) => format!("The next {t} moves to {x}."),
                _ => format!("{x} gets the next {}.", if t == "value" { "value" } else { t }),
            });
        }
        if named.is_none() && self.is_copy(p) && q.projection.last() == Some(&EndProjection::Deref) {
            // `let first = v[0]`: what indexing gave a reference to.
            let front = PlaceId { local: q.local, projection: q.projection[..q.projection.len() - 1].to_vec() };
            if let Some(Told::One(sets)) = self.points(&front, (at, None), e.row) {
                if let [To::In(v)] = &sets.iter().flatten().cloned().collect::<Vec<_>>()[..] {
                    if self.facts.bindings.locals.contains_key(&v.local) { return Some(format!("A value inside {} is copied to {x}.", self.place(Some(v), "", at))); }
                }
            }
        }
        if named.is_none() {
            // Out of a value without a name: `Some(top) = stack.pop()`.
            let i = q.projection.iter().rposition(|s| matches!(s, EndProjection::Downcast(_)))?;
            let EndProjection::Downcast(v) = q.projection[i] else { return None };
            let of = self.ty(&PlaceId { local: q.local, projection: q.projection[..i].to_vec() })?;
            let name = of.ty_adt_def()?.variants().get(rustc_abi::VariantIdx::from_usize(v))?.name;
            return Some(format!("{the} inside {name} {how} to {x}."));
        }
        let label = self.facts.column(&q).filter(|c| c.place == q).map(|c| c.name.clone()).or_else(|| {
            self.events.iter().find(|m| m.ev.place.as_ref() == Some(&q)).and_then(|m| match &m.ev.fact { Fact::Move { path, .. } | Fact::Copy { path, .. } => Some(path.clone()), _ => None })
        })?;
        let y = self.place(Some(&q), &label, at);
        Some(if how == "moves" && self.needs_drop(p) { format!("{} moves to {x}. {x} owns the {t} now.", up(&y)) } else { format!("{} {how} to {x}.", up(&y)) })
    }
    /// The place a plain assignment takes its value from.
    fn assigned_from(&self, at: Location) -> Option<PlaceId> {
        use rustc_middle::mir::{Operand, Rvalue, StatementKind};
        let st = self.body[at.block].statements.get(at.statement_index)?;
        let StatementKind::Assign(a) = &st.kind else { return None };
        let Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) = &a.1 else { return None };
        Some(PlaceId::new(self.tcx, *p))
    }
    fn is_copy(&self, p: &PlaceId) -> bool {
        self.ty(p).is_some_and(|t| self.tcx.type_is_copy_modulo_regions(self.body.typing_env(self.tcx), t))
    }
    /// Its content can change behind an immutable reference (`Cell`, `RefCell`).
    fn cell(&self, p: &PlaceId) -> bool {
        !self.ty(p).is_some_and(|t| self.tcx.erase_and_anonymize_regions(t).is_freeze(self.tcx, self.body.typing_env(self.tcx)))
    }
    pub(super) fn is_ref(&self, p: &PlaceId) -> bool { self.ty(p).is_some_and(|t| t.is_ref()) }
    fn thing(&self, p: &PlaceId) -> String {
        match self.noun(p) { Some(n) if n != "value" => n, _ => "value".into() }
    }

    // ---- loans -------------------------------------------------------

    pub fn loan(&self, id: usize) -> Option<&'a LoanInfo> {
        self.facts.loans.iter().find(|l| l.loan == id && matches!(l.source, LoanSource::Borrow | LoanSource::Temporary | LoanSource::Untracked))
    }
    /// The one row where every way ends the loan.
    fn end_row(&self, id: usize) -> Option<usize> {
        let rows: BTreeSet<usize> = self.events.iter()
            .filter(|e| matches!(e.ev.fact, Fact::BorrowEnd { loan, .. } if loan == id)).map(|e| e.row).collect();
        (rows.len() == 1).then(|| rows.into_iter().next()).flatten()
    }
    pub(super) fn is_var(&self, name: &str) -> bool {
        let root = name.trim_start_matches(['*', '(']);
        if self.facts.vars.iter().any(|v| root == v.name && self.hidden(rustc_middle::mir::Local::from_usize(v.local))) { return false; }
        self.facts.columns.iter().any(|c| c.name == name) ||
            self.facts.vars.iter().any(|v| root == v.name || root.strip_prefix(v.name.as_str()).is_some_and(|r| r.starts_with(['.', '['])))
    }
    /// The columns of the variables that keep one of these loans alive here.
    fn holders_of(&self, loans: &[usize], not: rustc_middle::mir::Local, spot: Spot) -> Vec<PlaceId> {
        let mut out: Vec<PlaceId> = vec![];
        for l in loans {
            for v in self.named_keepers(*l, spot) { let p = PlaceId::local(v); if v != not && !out.contains(&p) { out.push(p); } }
        }
        out
    }
    fn var(&self, v: rustc_middle::mir::Local) -> String { self.root(&PlaceId::local(v)) }
    pub(super) fn issue_point(&self, l: &LoanInfo) -> Option<Point> {
        self.events.iter().find(|e| matches!(e.ev.fact, Fact::Borrow { loan, .. } if loan == l.loan)).map(|e| self.point(e.ev)).or(l.issue.map(|i| (i, None)))
    }
    pub(super) fn end_points(&self, id: usize) -> Vec<Point> {
        self.events.iter().filter(|e| matches!(e.ev.fact, Fact::BorrowEnd { loan, .. } if loan == id)).map(|e| self.point(e.ev)).collect()
    }
    fn span(&self, l: &LoanInfo) -> Option<Span> { Some(Span { made: self.issue_point(l)?, ends: self.end_points(l.loan) }) }
    /// The loans of the same place and kind that end with this one.
    fn ending(&self, l: &LoanInfo, e: &Event<'_>) -> Vec<Span> {
        let by = |e: &Event<'_>| match &e.ev.fact { Fact::BorrowEnd { holder, .. } => holder.split('.').next().unwrap_or(holder).to_owned(), _ => String::new() };
        // (Another borrow of this very line is another end.)
        let with = |id: usize| self.events.iter().any(|o| matches!(o.ev.fact, Fact::BorrowEnd { loan, .. } if loan == id) && self.point(o.ev) == self.point(e.ev) && by(o) == by(e));
        self.facts.loans.iter().filter(|o| o.loan == l.loan || o.source == l.source && o.kind == l.kind && o.lender_place.is_some() && o.lender_place == l.lender_place)
            .filter_map(|o| self.span(o).filter(|_| o.loan == l.loan || with(o.loan))).collect()
    }
    /// All loans of a place.
    fn lender_spans(&self, q: &PlaceId) -> Vec<Span> {
        self.facts.loans.iter().filter(|l| l.lender_place.clone().map(|p| self.exact(p)).as_ref() == Some(q) && self.loan(l.loan).is_some()).filter_map(|l| self.span(l)).collect()
    }
    /// Another loan of this place goes on behind this event, on some path.
    fn others_left(&self, l: &LoanInfo, e: &Event<'_>) -> bool {
        let of: Vec<Span> = self.facts.loans.iter().filter(|o| o.lender_place.is_some() && o.lender_place == l.lender_place && self.loan(o.loan).is_some()).filter_map(|o| self.span(o)).collect();
        self.behind(e).and_then(|s| self.lent(&of, s, e.row)).is_none_or(|t| t.any().into_iter().any(|x| *x))
    }
    /// "borrows a", "borrows c and either a or b", "may borrow a": what a
    /// value points to, on every path here. The flag: nothing is left open.
    fn borrows(&self, holder: &PlaceId, of: &[(PlaceId, String)], spot: Option<Spot>, row: usize) -> Option<(String, bool)> {
        if of.is_empty() { return None; }
        let spans: Vec<Vec<Span>> = of.iter().map(|(q, _)| self.lender_spans(q)).collect();
        let told = self.points_lent(holder, &spans, spot?, row)?;
        let one = of.len() > 1 && self.ty(holder).is_some_and(|t| self.single(t));
        let hit = |i: usize, t: &To| matches!(t, To::At(q) | To::In(q) if q.contains(&of[i].0) || of[i].0.contains(q));
        // Per path: what it surely borrows, and sets of which it borrows one.
        let ways: Vec<(BTreeSet<usize>, BTreeSet<BTreeSet<usize>>, BTreeSet<usize>)> = told.any().into_iter().map(|(lent, sets)| {
            let (mut sure, mut open, mut perhaps) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
            for s in sets {
                // A result of a call: one of the arguments its signature ties it to.
                if s.iter().all(|t| matches!(t, To::Via(_))) {
                    let mut may: BTreeSet<usize> = lent.iter().copied().filter(|i| s.iter().any(|t| matches!(t, To::Via(q) if q.contains(&of[*i].0) || of[*i].0.contains(q)))).collect();
                    if may.is_empty() { may = lent.clone(); }
                    if may.len() == 1 { sure.extend(may); } else if one { open.insert(may); } else { perhaps.extend(may); }
                    continue;
                }
                if s.iter().all(|t| *t == To::Tied) && lent.len() > 1 { if one { open.insert(lent.clone()); } else { perhaps.extend(lent.iter().copied()); } continue; }
                if s.contains(&To::Tied) && s.len() > 1 { perhaps.extend(lent.iter().copied().filter(|i| s.iter().any(|t| hit(*i, t)))); continue; }
                if s.contains(&To::Unknown) || s.contains(&To::Tied) { if one && lent.len() > 1 { open.insert(lent.clone()); } else { sure.extend(lent); } continue; }
                let hits: BTreeSet<usize> = lent.iter().copied().filter(|i| s.iter().any(|t| hit(*i, t))).collect();
                if hits.len() == 1 { sure.extend(hits); } else if !hits.is_empty() { open.insert(hits); }
            }
            perhaps.retain(|i| !sure.contains(i));
            (sure, open, perhaps)
        }).collect();
        let all: BTreeSet<usize> = (0..of.len()).filter(|i| ways.iter().all(|w| w.0.contains(i))).collect();
        let some: BTreeSet<usize> = ways.iter().flat_map(|w| w.0.iter().chain(w.1.iter().flatten()).chain(&w.2)).copied().filter(|i| !all.contains(i)).collect();
        let either = some.len() > 1 && ways.iter().all(|(s, o, p)| p.is_empty() && match (s.difference(&all).count(), o.len()) { (1, 0) => true, (0, 1) => o.iter().all(|x| x.is_disjoint(&all)), _ => false });
        let names = |v: &BTreeSet<usize>| v.iter().map(|i| of[*i].1.clone()).collect::<Vec<_>>();
        let rest = if either { format!("either {}", list(&names(&some), "or")) } else { list(&names(&some), "or") };
        Some((match (all.is_empty(), some.is_empty()) {
            (true, true) => return None,
            (_, true) => format!("borrows {}", list(&names(&all), "and")),
            (true, _) if either => format!("borrows {rest}"),
            (true, _) => format!("may borrow {rest}"),
            (_, _) if either => format!("borrows {} and {rest}", list(&names(&all), "and")),
            _ => format!("borrows {} and may borrow {rest}", list(&names(&all), "and")),
        }, some.is_empty()))
    }
    /// Where a reference points: "to a or b", "into v". Nothing if some way
    /// here gave it a value nobody can name.
    fn aims(&self, p: &PlaceId, spot: Spot, row: usize, lenders: &[(PlaceId, String)]) -> Option<(Vec<(PlaceId, String)>, bool)> {
        let told = self.points(p, spot, row)?;
        let mut out = vec![];
        let mut inside = false;
        let own = { let mut q = p.clone(); q.projection.push(EndProjection::Deref); q };
        for t in told.any().into_iter().flatten().flatten() {
            let (q, within) = match t { To::At(q) => (q.clone(), false), To::In(q) => (q.clone(), true), To::Unknown | To::Tied | To::Via(_) => return None };
            if q == own { return None; }
            // (What a library call hands out: only what its lifetime names.)
            if within && !lenders.iter().any(|(l, _)| l.local == q.local) { return None; }
            let near = |l: &&LoanInfo| l.lender_place.as_ref().is_some_and(|p| *p == q || p.projection.len() == q.projection.len() && p.local == q.local
                && p.projection.iter().zip(&q.projection).all(|(a, b)| a == b || matches!((a, b), (EndProjection::Index(_), EndProjection::ConstantIndex { .. }))));
            let made = self.facts.loans.iter().find(near);
            let label = self.facts.column(&q).map(|c| c.name.clone()).or_else(|| made.map(|l| l.lender.clone()))?;
            let w = self.place(Some(&q), &label, made.and_then(|l| l.issue).unwrap_or(spot.0));
            inside |= within;
            if !out.iter().any(|(_, o)| *o == w) { out.push((q, w)); }
        }
        (!out.is_empty()).then_some((out, inside))
    }
    /// The end can follow from here.
    fn goes_on_to(&self, spot: Spot, e: &Event<'_>) -> bool {
        let from = spot.1.map_or(spot.0, |b| b.start_location());
        self.slips(from, self.point(e.ev).0, &[])
    }
    /// Just behind an event, on its own way on.
    fn behind(&self, e: &Event<'_>) -> Option<Spot> {
        let at = e.ev.occurrence.at;
        if at.statement_index < self.body[at.block].statements.len() { return Some((at.successor_within_block(), None)); }
        let to = e.ev.occurrence.successor.map(|s| s.block).or_else(|| crate::facts::graph::executable(self.body, at.block).first().copied())?;
        Some((at, Some(to)))
    }
    /// The rows of a closure's own code, if this loan is its capture.
    fn captured_in(&self, l: &LoanInfo) -> Option<(usize, usize)> {
        use crate::row_space::RowOf;
        let e = self.events.iter().find(|e| matches!(e.ev.fact, Fact::Borrow { loan, .. } if loan == l.loan))?;
        let span = self.body.source_info(l.issue?).span;
        let closure = matches!(e.ev.dest, Some(FactDest::ClosurePlace(_) | FactDest::ClosureCall(_)))
            || self.tcx.sess.source_map().span_to_snippet(span).is_ok_and(|s| s.starts_with('|') || s.starts_with("move |"));
        closure.then(|| (self.tcx.row_of(span.source_callsite()).0, self.tcx.end_row_of(span.source_callsite()).0))
    }
    /// What else still borrows this column behind the event.
    fn still(&self, e: &Event<'_>, l: &LoanInfo) -> String {
        // (Behind all this row still does: `h.r = f(&s)` can end the old one.)
        let end = self.points.get(&e.row).into_iter().flatten().filter(|l| self.goes_on(self.point(e.ev), **l, &[]) && !self.goes_on((**l, None), e.ev.occurrence.at, &[])).last().and_then(|l| self.next_of((*l, None)).first().map(|l| (*l, None)));
        let (Some(p), Some(spot)) = (&l.lender_place, end.or(self.behind(e))) else { return String::new() };
        let mut names: Vec<String> = vec![];
        for o in self.facts.loans.iter().filter(|o| o.loan != l.loan && self.loan(o.loan).is_some() && o.lender_place.as_ref().is_some_and(|q| p.contains(q) || q.contains(p))) {
            // (A two-phase borrow counts from its call on.)
            let Some(mut s) = self.span(o) else { continue };
            if let Some(at) = self.facts.activation_sites.get(&o.loan) { s.made = (*at, None); }
            if !matches!(self.lent(&[s], spot, e.row), Some(Told::One(true))) { continue; }
            // (Whoever gets it only later on this row doesn't have it yet.)
            let now = self.behind(e).map(|s| self.named_keepers(o.loan, s)).unwrap_or_default();
            for v in self.named_keepers(o.loan, spot).intersection(&now).copied().collect::<Vec<_>>() { let n = self.var(v); if v != p.local && !names.contains(&n) && self.declared_before(v, e) { names.push(n); } }
        }
        if names.is_empty() { String::new() } else { format!(" {} stays borrowed through {}.", self.root(p), list(&names, "and")) }
    }
    /// The variable has a value when this event happens.
    fn declared_before(&self, v: rustc_middle::mir::Local, e: &Event<'_>) -> bool {
        matches!(self.content(&PlaceId::local(v), (self.point(e.ev).0, None), e.row), Some(Told::One(Content::Has | Content::Parts(_)) | Told::Split(_) | Told::Mixed(_)))
    }
    /// What a value borrows here: the lenders of the loans that its
    /// variable keeps alive. A reference made through another one counts
    /// for what that one points to.
    fn targets(&self, p: &PlaceId, spot: Option<Spot>, row: usize) -> Vec<(PlaceId, String)> {
        let Some(spot) = spot else { return vec![] };
        let mine: Vec<&LoanInfo> = self.facts.loans.iter().filter(|l| l.source == LoanSource::Borrow && self.copied(l).is_none() && self.named_keepers(l.loan, spot).contains(&p.local))
            .filter(|l| self.span(l).and_then(|s| self.lent(&[s], spot, row)).is_some_and(|t| t.any().into_iter().any(|x| *x))).collect();
        // (A field: only what its own references can point to, and not what
        // surely belongs to another part.)
        let whole = if p.projection.is_empty() { None } else { self.points(&PlaceId::local(p.local), spot, row) };
        let sets = if p.projection.is_empty() { None } else { self.points(p, spot, row) };
        let mut out: Vec<(PlaceId, String)> = vec![];
        for l in &mine {
            if l.made_through.iter().any(|i| mine.iter().any(|m| m.loan == *i)) { continue; }
            let (Some(q), Some(at)) = (l.lender_place.clone(), l.issue) else { continue };
            let mut w = self.place(Some(&q), &l.lender, at);
            let q = self.exact(q);
            if self.facts.column(&q).is_none() || out.iter().any(|(o, _)| *o == q) { continue; }
            if let Some(t) = &sets { if !t.any().into_iter().flatten().flatten().any(|t| match t { To::At(o) | To::In(o) => o.contains(&q) || q.contains(o), _ => true }) { continue; } }
            if let (Some(t), Some(w)) = (&sets, &whole) {
                let hits = |s: &BTreeSet<To>| s.iter().all(|t| matches!(t, To::At(o) | To::In(o) if o.contains(&q) || q.contains(o))) && !s.is_empty();
                let own = t.any().into_iter().flatten().any(|s| s.iter().any(|t| matches!(t, To::At(o) | To::In(o) | To::Via(o) if o.contains(&q) || q.contains(o))));
                if !own && w.any().into_iter().flatten().any(hits) { continue; }
            }
            // A loop's variable points to one element of what the loop goes over.
            if self.is_ref(p) && self.facts.iterators.iter().any(|i| (i.direct_items || i.slice_iter) && i.bindings.iter().any(|b| b.local == p.local && (b.loans.contains(&l.loan) || i.loans.contains(&l.loan)))) { w = format!("an element of {w}"); }
            out.push((q, w));
        }
        out
    }
    /// A write through a reference: the variables it may change.
    pub fn written_through(&self, e: &Event<'_>) -> Option<(String, Vec<(PlaceId, String)>, &'static str)> {
        let (Fact::Init { .. }, Some(p)) = (&e.ev.fact, &e.ev.place) else { return None };
        let base = PlaceId::local(p.local);
        let deref = p.projection.iter().rposition(|s| *s == EndProjection::Deref)?;
        if !self.is_ref(&PlaceId { local: p.local, projection: p.projection[..p.projection.iter().position(|s| *s == EndProjection::Deref)?].to_vec() }) { return None; }
        let holder = PlaceId { local: p.local, projection: p.projection[..deref].to_vec() };
        if !self.is_ref(&holder) { return None; }
        let root = self.column_name(base.local)?;
        let name = self.place(Some(&holder), root, e.ev.occurrence.at);
        let lenders = self.targets(&holder, Some((e.ev.occurrence.at, None)), e.row);
        let sure = self.aims(&holder, (e.ev.occurrence.at, None), e.row, &lenders);
        Some(match sure {
            Some((to, true)) => (name, to, "inside"),
            Some((to, false)) => (name, to, "exact"),
            None => (name, lenders, "borrowed"),
        })
    }

    // ---- events ------------------------------------------------------

    pub fn rel(&self, column: &[PlaceId], p: &PlaceId) -> Option<Rel> {
        column.iter().find_map(|c| {
            if c == p { return Some(Rel::Is); }
            if c.contains(p) {
                let mut at = c.clone();
                for s in &p.projection[c.projection.len()..] {
                    if *s == EndProjection::Deref && self.is_ref(&at) { return Some(Rel::Behind); }
                    at.projection.push(s.clone());
                }
                return Some(Rel::Part);
            }
            p.contains(c).then_some(Rel::Whole)
        })
    }
    /// The row of the move that emptied this place on every way here.
    fn moved_on(&self, p: &PlaceId, at: Location) -> Option<usize> {
        match self.content(p, (at, None), 0)? { Told::One(Content::Moved(row)) => Some(row), _ => None }
    }
    /// Something later gives this variable a new value.
    fn refilled(&self, e: &Event<'_>, p: &PlaceId) -> bool {
        let from = e.ev.occurrence.successor.unwrap_or(e.ev.occurrence.at);
        // (On the next pass of a loop it is a new variable.)
        let gone: Vec<Point> = self.body.basic_blocks.iter_enumerated().flat_map(|(b, d)| d.statements.iter().enumerate()
            .filter(|(_, s)| matches!(s.kind, rustc_middle::mir::StatementKind::StorageDead(l) | rustc_middle::mir::StatementKind::StorageLive(l) if l == p.local))
            .map(move |(i, _)| (Location { block: b, statement_index: i }, None))).collect();
        self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.occurrence.at != e.ev.occurrence.at
            && i.ev.place.as_ref().is_some_and(|q| q.contains(p)) && self.slips(from, i.ev.occurrence.at, &gone))
    }
    /// A shared reborrow (`&*r`) keeps nothing borrowed that `r` didn’t: the reference it comes from.
    pub(super) fn copied(&self, l: &LoanInfo) -> Option<PlaceId> {
        let p = l.lender_place.as_ref()?;
        let (last, front) = p.projection.split_last()?;
        // (A closure reaches what it captured through a reference nobody wrote.)
        if self.facts.kind == crate::facts::BodyKind::Closure && p.local.as_usize() == 1 { return None; }
        let r = PlaceId { local: p.local, projection: front.to_vec() };
        (*last == EndProjection::Deref && l.kind == FactBorrowKind::Shared && self.ty(&r).is_some_and(|t| t.ref_mutability().is_some_and(|m| m.is_not()))).then_some(r)
    }
    /// The function's name, if the source shows it at this call.
    fn called<'n>(&self, name: &'n str, at: Location) -> Option<&'n str> {
        let span = self.body.source_info(at).span.source_callsite();
        let text = self.tcx.sess.source_map().span_to_snippet(span).unwrap_or_default();
        text.contains(name).then_some(name)
    }
    fn on(&self, row: Option<usize>) -> String {
        row.and_then(|r| self.line(r)).map_or(String::new(), |l| format!(" on L{l}"))
    }
    /// A replacement drop that belongs to this write.
    fn replaced(&self, e: &Event<'_>) -> Option<DropHow> {
        let p = e.ev.place.as_ref()?;
        self.events.iter().find_map(|d| match d.ev.fact {
            Fact::Drop { how, at_reassign: true, .. } if d.row == e.row && d.ev.place.as_ref() == Some(p) => Some(how),
            _ => None,
        })
    }

    /// The sentence for one event on one column, or nothing if another
    /// event's sentence already says it.
    pub fn event(&self, e: &Event<'_>, column: &[PlaceId], label: &str, rel: Rel) -> Option<Said> {
        let at = e.ev.occurrence.at;
        let place = e.ev.place.as_ref();
        let me = place.and_then(|p| column.iter().find(|c| c.local == p.local)).map_or_else(|| self.shown(label), |c| self.told_as(c.local, label));
        if rel == Rel::Whole { return self.with_whole(e, column.first()?, &me); }
        Some(Said::Plain(match &e.ev.fact {
            Fact::Init { path, from, reassign, .. } => match self.waits(e, place?.local) {
                Some((arm, l)) => format!("This {} goes into {} when the let ends on L{l}.", if arm { "arm’s value" } else { "value" }, self.root(place?)),
                None => self.gets(e, place?, path, from, *reassign)?,
            },
            // (What `?` unwraps is told where it arrives.)
            Fact::Move { .. } | Fact::Copy { .. } if place.is_some_and(|q| self.unwrapped(e.ev, q).is_some()) => return None,
            Fact::Move { path, to, .. } => {
                let p = place?;
                let x = self.place(Some(p), path, at);
                let (goes, last) = self.goes(e, to, &x);
                // The same statement gives it a new value (`x = f(x)`).
                let same_line = self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q == p || q.contains(p))
                    && i.row == e.row && i.order > e.order);
                let tail = if same_line || last { String::new() }
                    else if !self.facts.bindings.locals.contains_key(&p.local) { String::new() }
                    else if !p.projection.is_empty() { format!(" You can’t use {} as a whole after this.", self.root(p)) }
                    else { format!(" You can’t use {x} after this{}.", if self.refilled(e, p) { " until it gets a new value" } else { "" }) };
                format!("{goes}{tail}")
            }
            Fact::Copy { path, to, .. } => {
                // (`x += 1` reads and writes x: the write tells it.)
                if self.events.iter().any(|i| i.row == e.row && i.order > e.order && i.ev.place == e.ev.place && matches!(i.ev.fact, Fact::Init { reassign: true, .. })) { return None; }
                let x = self.place(place, path, at);
                match self.target(e, to) {
                    Some(t) if to != "<return>" => cap(&format!("{x} is copied {} {t}.", if call(to).is_some() || self.into_call(at).is_some() { "into" } else { "to" })),
                    Some(_) if place.is_some_and(|p| self.is_ref(p)) => format!("{x} is copied to the caller, so what {x} points to stays borrowed while the result is used."),
                    Some(_) => format!("{x} is copied to the caller."),
                    None if self.body[at.block].statements.get(at.statement_index).is_some_and(|s| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if matches!(a.1, rustc_middle::mir::Rvalue::Aggregate(..)))) => format!("{x} is copied into a new value."),
                    None if self.events.iter().any(|i| i.row == e.row && matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place == e.ev.place) => format!("This line also reads {x}."),
                    None => format!("This only reads {x}."),
                }
            }
            Fact::Borrow { loan, .. } => self.borrow(e, *loan)?,
            Fact::BorrowEnd { loan, holder, why, .. } => {
                // The caller's own loan in a reference parameter: only its last use.
                if self.facts.loans.iter().any(|l| l.loan == *loan && l.source == LoanSource::Caller) {
                    let v = column.first()?.local;
                    return (why == "no further use" && self.is_var(holder) && self.shown(holder) == me && !self.read_again(v, self.behind(e)?)).then(|| Said::Plain(format!("{me} isn’t used after this.")));
                }
                let l = self.loan(*loan)?;
                if self.one_line(l) || self.copied(l).is_some() || why == "non-returning call" { return None; }
                let x = self.place(l.lender_place.as_ref(), &l.lender, l.issue?);
                if self.outlived(e, l) { return None; }
                let because = match self.ending_by(e, l) {
                    Some((v, f)) => self.fate_words(v, &f),
                    None if self.loop_over(l, e) => "The loop is over".into(),
                    None => String::new(),
                };
                let when = match self.lent(&self.ending(l, e), (self.point(e.ev).0, None), e.row) {
                    Some(Told::One(true)) | None => When::Every,
                    Some(Told::One(false)) => return None,
                    Some(Told::Split(cases)) => cases.into_iter().find(|c| c.1).map_or(When::Some, |c| When::Case(c.0)),
                    Some(Told::Mixed(_)) => When::Some,
                };
                // (The condition says whether the old value is still there.)
                let because = if matches!(when, When::Case(_)) { match because.strip_prefix("If ").and_then(|b| b.strip_suffix(", that is dropped")) {
                    Some(b) => match b.split_once(" still has its ") { Some((h, "old value")) => format!("The old value of {h} is dropped"), Some((h, _)) => format!("{h} is dropped"), None => because },
                    None => because,
                } } else { because };
                if when == When::Some && self.others_left(l, e) { return (!because.is_empty()).then(|| Said::Plain(format!("{because}."))); }
                return Some(Said::End { because, kind: adverb(l.kind), of: vec![x], still: if when == When::Some { String::new() } else { self.still(e, l) }, when });
            }
            Fact::HoldEnd { holder, .. } => {
                if !self.is_var(holder) || self.shown(holder) != me || !column.iter().any(|c| self.is_ref(c)) { return None; }
                let v = column.first()?.local;
                // (Only if it's true on every way on from here.)
                if self.next_of(self.point(e.ev)).into_iter().any(|l| self.read_again(v, (l, None))) { return None; }
                format!("{}.", self.fate_words(v, &Fate::LastUse { anew: self.refilled(e, &PlaceId::local(v)) }))
            }
            Fact::Repoint { .. } | Fact::Drop { at_reassign: true, .. } => return None,
            Fact::Drop { path, how, .. } => {
                let p = place?;
                let x = self.place(Some(p), path, at);
                let t = self.thing(p);
                // (A part can be gone on some way.)
                let how = if *how == DropHow::Drops && self.content(p, (at, None), e.row).is_some_and(|t| t.any().into_iter().any(|c| matches!(c, Content::Parts(_)))) { &DropHow::DropsRest } else { how };
                match how {
                    DropHow::Drops if self.generic(p) => format!("{x} goes out of scope. If its value needs a drop, it is dropped here."),
                    DropHow::Drops if !whole_noun(&t) => format!("{x} goes out of scope and is dropped."),
                    DropHow::Drops => format!("{x} goes out of scope and its {t} is dropped."),
                    DropHow::DropsIfInit if whole_noun(&t) => match self.content(p, (at, None), e.row) {
                        // One test decides whether it still has its value.
                        Some(Told::Split(c)) if c.iter().filter(|c| c.1 == Content::Has).count() == 1 => {
                            let has = c.iter().find(|c| c.1 == Content::Has).map(|c| c.0.clause())?;
                            format!("{x} goes out of scope. Its {t} is dropped here {has}.")
                        }
                        _ => format!("{x} goes out of scope. If it still has its value, that is dropped here."),
                    },
                    DropHow::DropsIfInit => format!("{x} goes out of scope. If it still has its value, that is dropped here."),
                    DropHow::DropsRest => {
                        let gone = self.gone(p, at);
                        let boxed = self.ty(p).is_some_and(|t| t.is_box()) && self.emptied(p, at) > 0;
                        match gone {
                            Some(g) if boxed => format!("{x} goes out of scope. {} moved out before, so only the empty {} dropped.", list(&g, "and"), if self.emptied(p, at) > 1 { "Boxes are" } else { "Box is" }),
                            Some(g) => format!("{x} goes out of scope. {} moved out before. The rest of {x} is dropped.", list(&g, "and")),
                            None => format!("{x} goes out of scope. What is left of it is dropped."),
                        }
                    }
                    DropHow::NothingToDrop => self.empty_end(&x, p, at),
                }
            }
            Fact::ScopeEnd { path, .. } => {
                let p = place?;
                let x = self.place(Some(p), path, at);
                // An early way out before the variable got its value.
                let given = self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.local == p.local) && self.can_reach(i.ev.occurrence.at, Self::site(e.ev)));
                if !given && p.local.as_usize() > self.body.arg_count { return e.ev.occurrence.exit.is_some().then(|| Said::Plain(format!("{x} never gets a value."))); }
                match self.moved_on(p, at).filter(|_| !self.is_copy(p)) {
                    Some(r) => format!("{x} goes out of scope. Its value moved out{}.", self.on(Some(r))),
                    None => format!("{x} goes out of scope."),
                }
            }
            Fact::TempDrop { place, .. } => {
                let t = self.thing(place);
                let t = if whole_noun(&t) { t.as_str() } else { "value" };
                match self.made(place.local, self.point(e.ev).0, e.row) {
                    Some(Told::Split(c)) => { let c = c.into_iter().find(|c| c.1)?.0; format!("The temporary {t} is dropped here {}.", c.clause()) }
                    Some(Told::Mixed(_)) => format!("If this line has a temporary {t}, that is dropped here."),
                    _ => format!("The temporary {t} is dropped here."),
                }
            }
        }))
    }

    /// The variable that kept this borrow last, and what happens to it: the
    /// reason for the end. Nothing if the ways here differ or no variable did.
    fn ending_by(&self, e: &Event<'_>, l: &LoanInfo) -> Option<(rustc_middle::mir::Local, Fate)> {
        let mut last = self.last_keepers(e, l.loan, &self.span(l)?)?;
        // (Nobody ever read the variable it went to.)
        if last.is_empty() {
            let v = self.given_to(l)?.local;
            let read = self.events.iter().filter(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.row == self.issue_row(l) && i.ev.place.as_ref().is_some_and(|p| p.local == v))
                .any(|i| self.next_of(self.point(i.ev)).into_iter().any(|s| self.read_again(v, (s, None))));
            if read { return None; }
            last.insert(v);
        }
        // Several at once: the one this row does something with.
        let here: Vec<&Event<'_>> = self.events.iter().filter(|i| i.ev.occurrence.at == e.ev.occurrence.at || i.row == e.row).collect();
        let v = *last.iter().find(|v| here.iter().any(|i| i.ev.place.as_ref().is_some_and(|p| p.local == **v) && !matches!(i.ev.fact, Fact::BorrowEnd { .. } | Fact::HoldEnd { .. }))).or(last.first())?;
        Some((v, self.fate(v, e, Some(l))?))
    }
    fn fate(&self, v: rustc_middle::mir::Local, e: &Event<'_>, l: Option<&LoanInfo>) -> Option<Fate> {
        if !self.exists_at(v, e.ev) { return Some(Fate::Elsewhere); }
        let at = e.ev.occurrence.at;
        let same = |f: &dyn Fn(&Event<'_>) -> bool| self.events.iter().find(|i| i.ev.occurrence.at == at && f(i));
        // The borrowed place lies behind a reference that now points elsewhere.
        if let Some(q) = l.and_then(|l| l.lender_place.as_ref()).filter(|q| q.projection.contains(&EndProjection::Deref) && q.local != v) {
            if let Some(i) = same(&|i| matches!(i.ev.fact, Fact::Init { reassign: true, .. }) && i.ev.place.as_ref().is_some_and(|w| w != q && w.contains(q))) {
                return Some(Fate::NewValue(self.place(i.ev.place.as_ref(), "", at)));
            }
        }
        if let Some(d) = same(&|i| matches!(i.ev.fact, Fact::Drop { .. }) && i.ev.place.as_ref().is_some_and(|p| p.local == v)) {
            let Fact::Drop { how, at_reassign, .. } = d.ev.fact else { return None };
            return Some(Fate::Dropped { old: at_reassign, unsure: how == DropHow::DropsIfInit });
        }
        // Its own place, not one behind a reference in it.
        let own = |p: &PlaceId| p.local == v && (0..p.projection.len()).all(|i| p.projection[i] != EndProjection::Deref || !self.is_ref(&PlaceId { local: v, projection: p.projection[..i].to_vec() }));
        let brought = l.and_then(|l| self.issue_point(l)).is_some_and(|i| self.events.iter().any(|n| matches!(n.ev.fact, Fact::Init { reassign: true, .. }) && n.row == e.row && n.ev.place.as_ref().is_some_and(own)
            && self.goes_on(i, n.ev.occurrence.at, &[]) && (n.ev.occurrence.at == at || self.goes_on(self.point(n.ev), at, &[i])) && self.row_of_point(i) == Some(e.row)));
        if brought && !self.next_of(self.point(e.ev)).into_iter().any(|l| self.read_again(v, (l, None))) { return Some(Fate::NewUnused); }
        if let Some(i) = same(&|i| matches!(i.ev.fact, Fact::Init { reassign: true, .. }) && i.ev.place.as_ref().is_some_and(own)) { return Some(Fate::NewValue(self.place(i.ev.place.as_ref(), "", at))); }
        if self.next_of(self.point(e.ev)).into_iter().any(|l| self.read_again(v, (l, None))) { return None; }
        if same(&|i| matches!(i.ev.fact, Fact::ScopeEnd { .. }) && i.ev.place.as_ref().is_some_and(|p| p.local == v)).is_some() { return Some(Fate::Scope); }
        Some(Fate::LastUse { anew: self.refilled(e, &PlaceId::local(v)) })
    }
    /// The borrowed place goes out of scope, and what was borrowed through it
    /// goes on in another variable (`cur = next` in a list).
    fn outlived(&self, e: &Event<'_>, l: &LoanInfo) -> bool {
        let Some(q) = l.lender_place.as_ref().filter(|q| q.projection.contains(&EndProjection::Deref) || self.is_ref(q)) else { return false };
        let at = self.point(e.ev).0;
        let gone = self.events.iter().any(|i| matches!(i.ev.fact, Fact::ScopeEnd { .. }) && i.row == e.row && i.ev.place.as_ref().is_some_and(|p| p.local == q.local))
            || matches!(self.body[at.block].statements.get(at.statement_index).map(|s| &s.kind), Some(rustc_middle::mir::StatementKind::StorageDead(l)) if *l == q.local);
        gone && self.named_keepers(l.loan, (at, None)).iter().any(|v| *v != q.local && self.next_of(self.point(e.ev)).into_iter().any(|s| self.read_again(*v, (s, None))))
    }
    fn row_of_point(&self, p: Point) -> Option<usize> { self.events.iter().find(|e| self.point(e.ev) == p).map(|e| e.row) }
    fn fate_words(&self, v: rustc_middle::mir::Local, f: &Fate) -> String {
        let h = self.var(v);
        match f {
            Fate::LastUse { anew: true } => format!("{h} isn’t used again with this value"),
            Fate::LastUse { anew: false } => format!("{h} isn’t used after this"),
            Fate::NewValue(p) => format!("{p} gets a new value"),
            Fate::NewUnused => format!("The new value of {h} isn’t used"),
            Fate::Dropped { old: true, unsure: true } => format!("If {h} still has its old value, that is dropped"),
            Fate::Dropped { old: true, unsure: false } => format!("The old value of {h} is dropped"),
            Fate::Dropped { old: false, unsure: true } => format!("If {h} still has its value, that is dropped"),
            Fate::Dropped { old: false, unsure: false } => format!("{h} is dropped"),
            Fate::Scope => format!("{h} goes out of scope"),
            Fate::Elsewhere => "Nothing uses it after this".into(),
        }
    }

    /// A variable's own name, told apart from others of that name (`s₂`).
    pub(super) fn column_name(&self, l: rustc_middle::mir::Local) -> Option<&'a str> {
        self.facts.vars.iter().find(|v| v.local == l.as_usize()).map(|v| v.name.as_str()).or_else(|| self.facts.bindings.locals.get(&l).map(String::as_str))
    }
    /// A column's name for this variable: two of one name can share a column.
    pub(super) fn told_as(&self, l: rustc_middle::mir::Local, column: &str) -> String {
        let base = |n: &str| n.trim_end_matches(|c: char| ('₀'..='₉').contains(&c) || c == '\u{e000}').to_owned();
        let (Some(own), Some(at)) = (self.facts.bindings.locals.get(&l).map(|n| base(n)), self.declared_on(l)) else { return self.shown(column) };
        let twins: Vec<_> = self.facts.bindings.declarations.values().filter(|o| **o != l && self.facts.bindings.locals.get(*o).is_some_and(|n| base(n) == own)).filter_map(|o| self.declared_on(*o)).collect();
        if twins.is_empty() { return self.shown(column); }
        let Some(line) = self.line(at) else { return self.shown(column) };
        let rest = column.find(['.', '[']).map_or("", |i| &column[i..]);
        // (Two on one line: the page's own labels tell them apart.)
        let name = if twins.contains(&at) { self.column_name(l).map_or(own, str::to_owned) } else { own };
        format!("{name}{rest} from L{line}")
    }
    fn declared_on(&self, l: rustc_middle::mir::Local) -> Option<usize> {
        use crate::row_space::RowOf;
        self.facts.bindings.declarations.iter().find(|(_, o)| **o == l).map(|(id, _)| self.tcx.row_of(self.tcx.hir_span(*id)).0)
    }
    fn root(&self, p: &PlaceId) -> String {
        self.column_name(p.local).map_or("it".into(), |n| self.told_as(p.local, n))
    }
    fn empty_end(&self, x: &str, p: &PlaceId, at: Location) -> String {
        match self.moved_on(p, at) {
            Some(r) => format!("{x} goes out of scope. Its value moved out{}, so nothing is dropped here.", self.on(Some(r))),
            None => format!("{x} goes out of scope. Nothing is left to drop."),
        }
    }
    /// The parts of `p` that moved out on every way here.
    fn gone(&self, p: &PlaceId, at: Location) -> Option<Vec<String>> {
        match self.content(p, (at, None), 0)? { Told::One(Content::Parts(q)) => Some(self.parts(&q, at)), _ => None }
    }
    /// How many Boxes stay behind empty.
    fn emptied(&self, p: &PlaceId, at: Location) -> usize {
        match self.content(p, (at, None), 0) { Some(Told::One(Content::Parts(q))) if q.iter().all(|(q, _)| q.projection[p.projection.len()..].iter().all(|s| *s == EndProjection::Deref)) => q.iter().map(|(q, _)| (0..q.projection.len()).rev().take_while(|i| q.projection[*i] == EndProjection::Deref && self.ty(&PlaceId { local: q.local, projection: q.projection[..*i].to_vec() }).is_some_and(|t| t.is_box())).count()).max().unwrap_or(0), _ => 0 }
    }
    fn parts(&self, q: &BTreeSet<(PlaceId, String)>, at: Location) -> Vec<String> {
        let mut out = vec![];
        for (q, path) in q { let w = self.place(Some(q), path, at); if !out.contains(&w) { out.push(w); } }
        out
    }

    /// A field's column where the whole value is acted on.
    fn with_whole(&self, e: &Event<'_>, c: &PlaceId, me: &str) -> Option<Said> {
        let p = e.ev.place.as_ref()?;
        let at = e.ev.occurrence.at;
        let whole = self.facts.column(p).map_or_else(|| self.root(p), |c| self.shown(&c.name));
        let behind = (p.projection.len()..c.projection.len()).any(|i| c.projection[i] == EndProjection::Deref && self.is_ref(&PlaceId { local: c.local, projection: c.projection[..i].to_vec() }));
        if behind {
            return match &e.ev.fact {
                Fact::Init { .. } if self.waits(e, p.local).is_none() => Some(Said::Plain(format!("{me} belongs to the value that {whole} points to now."))),
                Fact::ScopeEnd { .. } => Some(Said::Plain(format!("Only {whole} goes out of scope. {me} belongs to the value it points to."))),
                _ => None,
            };
        }
        // (An early way out before it has a value.)
        if matches!(e.ev.fact, Fact::Drop { .. } | Fact::ScopeEnd { .. }) && matches!(self.content(c, (at, None), e.row), Some(Told::One(Content::Empty))) { return None; }
        Some(Said::Plain(match &e.ev.fact {
            Fact::Init { .. } if self.waits(e, p.local).is_some() => return self.event(e, std::slice::from_ref(p), self.facts.column(p).map_or("", |c| &c.name), Rel::Is),
            Fact::Init { reassign, from, .. } => match self.assigned_from(at).filter(|q| self.is_var(from) && self.facts.bindings.locals.contains_key(&q.local)) {
                Some(q) => format!("{} {} to {whole}, and {me} with it.", self.shown(from), if self.is_copy(&q) { "is copied" } else { "moves" }),
                None => format!("{me} gets {} value as part of {whole}.", if *reassign { "a new" } else { "its" }),
            },
            Fact::Move { to, .. } => format!("{} {me} goes with it.", self.goes(e, to, &whole).0),
            Fact::Borrow { .. } | Fact::BorrowEnd { .. } => return self.event(e, std::slice::from_ref(p), self.facts.column(p).map_or("", |c| &c.name), Rel::Is),
            Fact::Drop { at_reassign: false, how, .. } => match self.moved_on(c, at) {
                Some(r) => format!("{whole} goes out of scope. {me} moved out{} before, so it isn’t dropped here.", self.on(Some(r))),
                None if matches!(how, DropHow::Drops) && self.needs_drop(c) => format!("{whole} goes out of scope and {me} is dropped with it."),
                None => format!("{me} goes out of scope with {whole}."),
            },
            Fact::ScopeEnd { .. } => format!("{me} goes out of scope with {whole}."),
            _ => return None,
        }))
    }

    /// Who takes a value at this call, in the source's words.
    fn callee(&self, name: &str, at: Location) -> Option<String> {
        let f = call(name)?;
        // (Only the function that is really called here.)
        if let Some(rustc_middle::mir::TerminatorKind::Call { func, .. }) = self.body[at.block].terminator.as_ref().map(|t| &t.kind).filter(|_| at == self.body.terminator_loc(at.block)) {
            if let Some((d, _)) = func.const_fn_def() {
                let real = self.tcx.item_name(d).to_string();
                let last = f.rsplit("::").next().unwrap_or(f);
                if !real.starts_with("call") && !last.ends_with('!') && last != real && last.chars().all(|c| c.is_alphanumeric() || c == '_') { return self.callee(&format!("{real}()"), at); }
            }
        }
        // (`adder(t)(1)`: the function is a value without a name.)
        if f.contains('(') && f.ends_with(')') && !f.starts_with('(') { return None; }
        if self.called(f, at).is_some() { return Some(f.to_owned()); }
        match self.body.source_info(at).span.desugaring_kind() {
            Some(rustc_span::DesugaringKind::QuestionMark) => Some("the ?".into()),
            Some(rustc_span::DesugaringKind::ForLoop) => Some("the for loop".into()),
            // An operator calls a function the source doesn't name.
            None => ["add +", "sub -", "mul *", "div /", "rem %", "neg -", "not !", "add_assign +="].iter()
                .filter_map(|p| p.split_once(' ')).find(|(n, _)| *n == f).map(|(_, op)| format!("the {op} operator")),
            _ => None,
        }
    }
    /// Where a value goes, if every way on gets it there.
    fn target(&self, e: &Event<'_>, to: &str) -> Option<String> {
        let at = e.ev.occurrence.at;
        match e.ev.dest.as_ref() {
            Some(FactDest::Call(c)) => self.reaches_always(at, &[(*c, None)]).then(|| self.callee(to, *c)).flatten(),
            Some(FactDest::Place(_)) if self.into_call(at).is_some() => self.into_call(at),
            Some(FactDest::Place(p) | FactDest::ClosurePlace(p)) if self.is_var(to) => {
                let sites: Vec<_> = self.events.iter().filter(|i| matches!(i.ev.fact, Fact::Init { .. })
                    && i.ev.place.as_ref().is_some_and(|q| q.contains(p) || p.contains(q))).map(|i| (i.ev.occurrence.at, None)).collect();
                self.reaches_always(at, &sites).then(|| self.place(Some(p), "", at))
            }
            Some(FactDest::Return) => Some("the caller".into()),
            _ => None,
        }
    }
    /// "x moves to y." The flag: nothing about x is left to say.
    fn goes(&self, e: &Event<'_>, to: &str, x: &str) -> (String, bool) {
        // What MIR does with it here: it can go into a closure or a larger value first.
        let into = self.body[e.ev.occurrence.at.block].statements.get(e.ev.occurrence.at.statement_index).and_then(|s| match &s.kind {
            rustc_middle::mir::StatementKind::Assign(a) => match &a.1 { rustc_middle::mir::Rvalue::Aggregate(k, _) => Some((matches!(**k, rustc_middle::mir::AggregateKind::Closure(..)), a.0.local == rustc_middle::mir::RETURN_PLACE)), _ => None },
            _ => None,
        });
        if to == "<return>" {
            return match into {
                Some((true, _)) => (format!("{x} moves into the closure that the caller gets."), true),
                Some(_) => (format!("{x} moves into the value that the caller gets."), true),
                None => (format!("{x} moves to the caller."), true),
            };
        }
        let target = self.target(e, to);
        match (&e.ev.dest, target) {
            (Some(FactDest::ClosurePlace(_)), Some(t)) => (format!("{x} moves into the closure {t}."), false),
            (Some(FactDest::ClosureCall(_)), _) => (format!("{x} moves into the closure."), false),
            (Some(FactDest::Scrutinee(_)), _) => (format!("The match takes the value of {x}."), false),
            (Some(FactDest::Call(_)), Some(t)) if into.is_some_and(|i| i.0) => (format!("{x} moves into the closure, and {t} gets the closure."), false),
            (Some(FactDest::Call(_)), Some(t)) if self.wrapped(e.ev.occurrence.at) => (format!("{x} moves into the argument for {t}."), false),
            (Some(FactDest::Call(c)), Some(t)) => {
                if t.trim_matches(['(', ')']) == x { return (format!("{x} moves into this call."), false); }
                if self.drops_argument(*c) && e.ev.place.as_ref().is_some_and(|p| self.is_ref(p)) { return (format!("{x} moves into drop. That ends only the reference, not the value it points to."), false); }
                if self.drops_argument(*c) { return (format!("{x} moves into drop and is dropped here."), false); }
                (format!("{x} moves into {t}."), false)
            }
            (_, Some(t)) => (format!("{x} moves to {t}."), false),
            // A way on can skip the place it is meant for.
            (Some(FactDest::Call(c)), None) if self.callee(to, *c).is_some() => (format!("{x} moves into the argument for {}.", self.callee(to, *c).unwrap_or_default()), false),
            _ if self.wrapped(e.ev.occurrence.at) || !matches!(e.ev.dest, Some(FactDest::Call(_) | FactDest::Operand(_) | FactDest::Temporary(_))) => (format!("{x} moves out here, into a value that is being built."), false),
            _ => (format!("{x} moves into this call."), false),
        }
    }
    /// The value is an argument of a call the source names, on its way to
    /// where the call's result goes.
    fn into_call(&self, at: Location) -> Option<String> {
        use rustc_middle::mir::{Rvalue, StatementKind, TerminatorKind};
        let StatementKind::Assign(a) = &self.body[at.block].statements.get(at.statement_index)?.kind else { return None };
        let l = a.0.as_local().filter(|l| matches!(a.1, Rvalue::Use(..)) && !self.facts.bindings.locals.contains_key(l))?;
        let mut b = at.block;
        for _ in 0..12 {
            let from = if b == at.block { at.statement_index + 1 } else { 0 };
            if self.body[b].statements.iter().skip(from).any(|s| matches!(&s.kind, StatementKind::Assign(x) if match &x.1 { Rvalue::Aggregate(_, o) => o.iter().any(|o| o.place().is_some_and(|p| p.local == l)), Rvalue::Use(o, ..) | Rvalue::Cast(_, o, _) => o.place().is_some_and(|p| p.local == l), _ => false })) { return None; }
            if let TerminatorKind::Call { args, .. } = &self.body[b].terminator().kind { if args.iter().any(|a| a.node.place().is_some_and(|p| p.local == l)) { return self.written_call(self.body.terminator_loc(b)); } }
            let [next] = crate::facts::graph::executable(self.body, b)[..] else { return None };
            b = next;
        }
        None
    }
    /// The value goes into a tuple, struct or variant before the call.
    fn wrapped(&self, at: Location) -> bool {
        use rustc_middle::mir::{Rvalue, StatementKind, TerminatorKind};
        let (mut b, mut i) = (at.block, at.statement_index);
        let mut mine: Option<rustc_middle::mir::Local> = None;
        for _ in 0..20 {
            for (n, s) in self.body[b].statements.iter().enumerate().skip(i) {
                let StatementKind::Assign(a) = &s.kind else { continue };
                let here = b == at.block && n == at.statement_index;
                match &a.1 {
                    Rvalue::Aggregate(k, ops) if here || ops.iter().any(|o| o.place().is_some_and(|p| Some(p.local) == mine)) => return !matches!(**k, rustc_middle::mir::AggregateKind::Closure(..)),
                    Rvalue::Use(o, ..) if here || o.place().is_some_and(|p| Some(p.local) == mine) => mine = Some(a.0.local),
                    _ if here => return false,
                    _ => {}
                }
            }
            if let TerminatorKind::Call { args, .. } = &self.body[b].terminator().kind { if args.iter().any(|a| a.node.place().is_some_and(|p| Some(p.local) == mine)) || mine.is_none() { return false; } }
            let [next] = crate::facts::graph::executable(self.body, b)[..] else { return false };
            (b, i) = (next, 0);
        }
        false
    }
    fn drops_argument(&self, at: Location) -> bool {
        let rustc_middle::mir::TerminatorKind::Call { func, .. } = &self.body[at.block].terminator().kind else { return false };
        func.const_fn_def().is_some_and(|(d, _)| self.tcx.is_diagnostic_item(rustc_span::sym::mem_drop, d))
    }

    /// The loop that kept this loan can't ask for another element any more.
    fn loop_over(&self, l: &LoanInfo, e: &Event<'_>) -> bool {
        let from = e.ev.occurrence.successor.unwrap_or(e.ev.occurrence.at);
        self.facts.iterators.iter().any(|i| (i.loans.contains(&l.loan) || i.bindings.iter().any(|b| b.loans.contains(&l.loan))) && !self.can_reach(from, i.next))
    }
    /// A `for` loop's hidden iterator keeps this loan until the loop ends.
    pub(super) fn looped(&self, l: &LoanInfo) -> bool {
        // (Not while a variable has it: `let it = v.iter(); for x in it`.)
        if self.span(l).is_some_and(|s| !self.first_keepers(l.loan, &s).0.iter().all(|v| self.facts.iterators.iter().any(|i| i.bindings.iter().any(|b| b.local == *v)))) { return false; }
        self.facts.iterators.iter().any(|i| i.loans.contains(&l.loan) || i.bindings.iter().any(|b| b.loans.contains(&l.loan)))
            || self.events.iter().any(|e| matches!(e.ev.fact, Fact::BorrowEnd { loan, .. } if loan == l.loan) && self.exhausted(e.ev))
    }
    /// A borrow that no variable keeps and that ends on its own row.
    fn one_line(&self, l: &LoanInfo) -> bool {
        !self.looped(l) && self.keeper(l).is_none() && self.end_row(l.loan) == Some(self.issue_row(l))
    }
    fn issue_row(&self, l: &LoanInfo) -> usize {
        self.events.iter().find(|e| matches!(e.ev.fact, Fact::Borrow { loan, .. } if loan == l.loan)).map_or(l.line, |e| e.row)
    }
    /// The variable that keeps the loan first, with the part of it that the
    /// borrow goes to. Nothing if no variable gets it.
    pub(super) fn keeper(&self, l: &LoanInfo) -> Option<PlaceId> {
        let issue = self.events.iter().find(|e| matches!(e.ev.fact, Fact::Borrow { loan, .. } if loan == l.loan))?;
        let named = match &issue.ev.dest { Some(FactDest::Place(p) | FactDest::ClosurePlace(p)) => Some(p), _ => None };
        if !self.is_tracked(l.loan) { return named.filter(|p| self.facts.bindings.locals.contains_key(&p.local)).cloned(); }
        let (first, _, _) = self.first_keepers(l.loan, &self.span(l)?);
        let Some(v) = named.map(|p| p.local).filter(|v| first.contains(v)).or(first.first().copied()) else { return self.given_to(l) };
        named.into_iter().chain(&l.direct_holders).chain(&l.via_call).find(|p| p.local == v).cloned().or(Some(PlaceId::local(v)))
    }
    /// The variable that the borrow is assigned to, read later or not.
    fn given_to(&self, l: &LoanInfo) -> Option<PlaceId> {
        let issue = self.events.iter().find(|e| matches!(e.ev.fact, Fact::Borrow { loan, .. } if loan == l.loan))?;
        match &issue.ev.dest { Some(FactDest::Place(p) | FactDest::ClosurePlace(p)) if self.facts.bindings.locals.contains_key(&p.local) && !self.hidden(p.local) => Some(p.clone()), _ => None }
    }
    fn keeper_name(&self, p: &PlaceId, at: Location) -> String { self.place(Some(p), "", at) }
    /// How long the borrow lasts: words that go on after "h borrows x", and
    /// a sentence of its own where another variable has it at the end.
    fn lasting(&self, l: &LoanInfo, h: rustc_middle::mir::Local, from: usize) -> (String, String) {
        if self.in_the_caller(l.loan) { return (String::new(), " The borrow goes on in the caller.".into()); }
        let ends: Vec<(usize, Option<(rustc_middle::mir::Local, Fate)>)> = self.events.iter().filter(|e| matches!(e.ev.fact, Fact::BorrowEnd { loan, .. } if loan == l.loan) && !self.outlived(e, l))
            .map(|e| (e.row, self.ending_by(e, l))).collect();
        if ends.is_empty() || !self.is_tracked(l.loan) { return Default::default(); }
        let rows: BTreeSet<usize> = ends.iter().map(|e| e.0).collect();
        let by: BTreeSet<&Option<(rustc_middle::mir::Local, Fate)>> = ends.iter().map(|e| &e.1).collect();
        let one = match by.first() { Some(Some(x)) if by.len() == 1 => Some(x), _ => None };
        let below = self.span(l).is_none_or(|s| self.alive_below(&s, *rows.last().unwrap_or(&0)));
        if let ([row], false) = (&rows.iter().copied().collect::<Vec<_>>()[..], below) {
            if *row == from { return Default::default(); }
            let Some(n) = self.line(*row).filter(|_| *row > from) else { return Default::default() };
            let until = match one {
                Some((v, Fate::LastUse { .. })) => format!(" until {}’s last use on L{n}", self.var(*v)),
                Some((_, Fate::NewValue(p))) => format!(" until {p} gets a new value on L{n}"),
                Some((v, Fate::Dropped { old: true, .. })) => format!(" until {} gets a new value on L{n}", self.var(*v)),
                Some((v, Fate::Dropped { .. })) => format!(" until {} is dropped on L{n}", self.var(*v)),
                _ => format!(" until L{n}"),
            };
            return match one { Some((v, _)) if *v != h => (String::new(), format!(" The borrow lasts{until}.")), _ => (until, String::new()) };
        }
        // Several ends: only the variables they all belong to.
        let vars: Option<BTreeSet<rustc_middle::mir::Local>> = ends.iter().map(|e| match &e.1 { Some((v, Fate::LastUse { .. } | Fate::Elsewhere)) => Some(*v), _ => None }).collect();
        match vars {
            Some(v) if v.len() == 1 && v.contains(&h) => (format!(" for as long as {} uses it", self.var(h)), String::new()),
            Some(v) if !v.is_empty() => { let n: Vec<String> = v.iter().map(|v| self.var(*v)).collect(); (String::new(), format!(" The borrow lasts for as long as {} {} it.", list(&n, "or"), if n.len() == 1 { "uses" } else { "uses" })) }
            _ => Default::default(),
        }
    }
    /// Follows a borrow through steps the source doesn't write (`deref`,
    /// `index_mut`, a guard): the written call that gets it, and whether this
    /// very statement assigns through it (`*c.borrow_mut() += 1`).
    fn follow(&self, e: &Event<'_>, l: &LoanInfo) -> (Option<String>, bool) {
        use rustc_middle::mir::{Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
        let from = e.ev.occurrence.at;
        let mut carried: Vec<rustc_middle::mir::Local> = vec![];
        let mut reader = None;
        let has = |c: &[rustc_middle::mir::Local], o: &Operand<'_>| o.place().is_some_and(|p| c.contains(&p.local));
        let user = |x: rustc_middle::mir::Local| self.facts.bindings.locals.contains_key(&x);
        let (mut b, mut i) = (from.block, from.statement_index);
        for _ in 0..30 {
            for (n, st) in self.body[b].statements.iter().enumerate().skip(i) {
                let StatementKind::Assign(a) = &st.kind else { continue };
                if carried.contains(&a.0.local) && a.0.projection.iter().any(|s| s == ProjectionElem::Deref) {
                    let at = Location { block: b, statement_index: n };
                    let live = !self.events.iter().any(|x| matches!(x.ev.fact, Fact::BorrowEnd { loan, .. } if loan == l.loan) && !self.can_reach(at, x.ev.occurrence.at));
                    return (reader, live && self.events.iter().all(|x| x.row != e.row || x.ev.occurrence.at != at));
                }
                let uses = b == from.block && n == from.statement_index || match &a.1 {
                    Rvalue::Use(o) | Rvalue::Cast(_, o, _) => has(&carried, o),
                    Rvalue::Ref(_, _, p) => carried.contains(&p.local),
                    _ => false,
                };
                // (`v[0]` read by value: what goes on is no borrow.)
                if uses && !matches!(&a.1, Rvalue::Use(..)) || uses && a.0.ty(&self.body.local_decls, self.tcx).ty.is_any_ptr() || uses && user(a.0.local) || uses && self.is_ref(&PlaceId::local(a.0.local)) { if user(a.0.local) { return (reader, false); } carried.push(a.0.local); }
            }
            let at = self.body.terminator_loc(b);
            if let TerminatorKind::Call { args, destination, .. } = &self.body[b].terminator().kind {
                if args.iter().any(|a| has(&carried, &a.node)) {
                    let other = args.iter().any(|a| !has(&carried, &a.node) && a.node.ty(&self.body.local_decls, self.tcx).is_ref());
                    if reader.is_none() { reader = self.written_call(at).or_else(|| self.indexes(at).then(|| "indexing".to_owned())); }
                    if other || user(destination.local) { return (reader, false); }
                    carried.push(destination.local);
                }
            }
            let [next] = crate::facts::graph::executable(self.body, b)[..] else { return (reader, false) };
            (b, i) = (next, 0);
        }
        (reader, false)
    }
    /// The borrow is turned into a raw pointer before a call gets it.
    fn next_raw(&self, at: Location) -> bool {
        use rustc_middle::mir::{Rvalue, StatementKind};
        let Some(StatementKind::Assign(a)) = self.body[at.block].statements.get(at.statement_index).map(|s| &s.kind) else { return false };
        let mut mine = vec![a.0.local];
        self.body[at.block].statements.iter().skip(at.statement_index + 1).any(|s| match &s.kind {
            StatementKind::Assign(a) => match &a.1 {
                Rvalue::RawPtr(_, p) => mine.contains(&p.local),
                Rvalue::Ref(_, _, p) if mine.contains(&p.local) => { mine.push(a.0.local); false }
                Rvalue::Use(o, ..) | Rvalue::Cast(_, o, _) if o.place().is_some_and(|p| mine.contains(&p.local)) => { mine.push(a.0.local); a.0.ty(&self.body.local_decls, self.tcx).ty.is_raw_ptr() }
                _ => false,
            },
            _ => false,
        })
    }
    /// The call this borrow is made for, if it comes next.
    fn next_call(&self, at: Location) -> Option<Location> {
        let rustc_middle::mir::StatementKind::Assign(a) = &self.body[at.block].statements.get(at.statement_index)?.kind else { return None };
        let mut mine = vec![a.0.local];
        let mut b = at.block;
        for _ in 0..6 {
            for s in self.body[b].statements.iter().skip(if b == at.block { at.statement_index + 1 } else { 0 }) {
                if let rustc_middle::mir::StatementKind::Assign(a) = &s.kind {
                    if let rustc_middle::mir::Rvalue::Ref(_, _, p) = &a.1 { if mine.contains(&p.local) { mine.push(a.0.local); } }
                }
            }
            if let rustc_middle::mir::TerminatorKind::Call { args, .. } = &self.body[b].terminator().kind {
                if args.first().is_some_and(|x| x.node.place().is_some_and(|p| mine.contains(&p.local))) { return Some(self.body.terminator_loc(b)); }
            }
            let [next] = crate::facts::graph::executable(self.body, b)[..] else { return None };
            b = next;
        }
        None
    }
    /// The call that `v[i]` stands for.
    fn indexes(&self, at: Location) -> bool {
        let rustc_middle::mir::TerminatorKind::Call { func, .. } = &self.body[at.block].terminator().kind else { return false };
        func.const_fn_def().is_some_and(|(d, _)| matches!(self.tcx.item_name(d).as_str(), "index" | "index_mut")) && self.written_call(at).is_none()
    }
    /// Every way on from here gives the function its result (no `?` between).
    fn straight_back(&self, at: Location) -> bool {
        let sites: Vec<Point> = self.body.basic_blocks.iter_enumerated().flat_map(|(b, d)| {
            let call = matches!(&d.terminator().kind, rustc_middle::mir::TerminatorKind::Call { destination, .. } if destination.local == rustc_middle::mir::RETURN_PLACE);
            d.statements.iter().enumerate().filter(|(_, s)| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if a.0.local == rustc_middle::mir::RETURN_PLACE))
                .map(|(i, _)| i).chain(call.then_some(d.statements.len())).map(move |i| (Location { block: b, statement_index: i }, None)).collect::<Vec<_>>()
        }).collect();
        // The first test on the way decides: is a result there before it?
        let (mut b, mut i) = (at.block, at.statement_index);
        for _ in 0..60 {
            if sites.iter().any(|s| s.0.block == b && s.0.statement_index >= i) { return true; }
            let [next] = crate::facts::graph::executable(self.body, b)[..] else { return false };
            (b, i) = (next, 0);
        }
        false
    }
    /// The function's result can hold a reference.
    fn gives_back(&self) -> bool {
        self.body.local_decls[rustc_middle::mir::RETURN_PLACE].ty.walk().any(|a| matches!(a.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_))
            || matches!(a.kind(), rustc_middle::ty::GenericArgKind::Type(t) if t.is_ref()))
    }
    /// The name of a call the source shows at this place.
    fn written_call(&self, at: Location) -> Option<String> {
        use rustc_hir::{ExprKind, Node};
        let span = self.body.source_info(at).span;
        if span.from_expansion() { return crate::facts::syntax_notes::user_macro_name(span); }
        let Node::Expr(x) = self.tcx.hir_node(rustc_utils::BodyExt::location_to_hir_id(self.body, at)) else { return None };
        match &x.kind {
            ExprKind::MethodCall(seg, ..) => Some(seg.ident.to_string()),
            ExprKind::Call(f, _) if !f.span.from_expansion() => self.tcx.sess.source_map().span_to_snippet(f.span).ok().filter(|s| s.len() <= 40 && !s.contains('\n')),
            _ => None,
        }
    }
    fn borrow(&self, e: &Event<'_>, id: usize) -> Option<String> { self.borrow_on(e, id, e.row) }
    /// The same on a mark of another row.
    pub(super) fn borrow_on(&self, e: &Event<'_>, id: usize, line: usize) -> Option<String> {
        let l = self.loan(id)?;
        let Fact::Borrow { holder, .. } = &e.ev.fact else { return None };
        let at = e.ev.occurrence.at;
        let returned = self.facts.returned_operand_loans.contains(&id) || matches!(e.ev.dest, Some(FactDest::Return));
        let site = match e.ev.dest { Some(FactDest::Call(c)) => c, _ => at };
        let (reader, inside) = self.follow(e, l);
        // (The operator between the borrow and the call it is written in.)
        let by = if self.next_call(at).is_some_and(|c| self.indexes(c)) { Some("indexing".to_owned()) } else if self.next_raw(at) { None } else { self.callee(holder, site).or(reader) };
        let keeper = match &e.ev.dest {
            Some(FactDest::Place(p)) if p.projection.last() == Some(&EndProjection::Deref) => Some(format!("*{}", self.root(p))),
            _ => self.keeper(l).map(|c| self.keeper_name(&c, at)),
        };
        // The variable of one arm: the test borrows, and only a match hands it on.
        let part = self.keeper(l).map(|c| c.local).filter(|v| !self.exists_at(*v, e.ev));
        // (Each arm can have its own: the one of this mark's row.)
        let first = self.span(l).map(|s| self.first_keepers(l.loan, &s).0).unwrap_or_default();
        let part = part.map(|v| first.iter().copied().find(|o| line != e.row && self.declared_on(*o) == Some(line)).unwrap_or(v));
        let keeper = part.map(|v| self.root(&PlaceId::local(v))).or(keeper);
        if let Some(r) = self.copied(l) {
            if (1..=self.body.arg_count).contains(&r.local.as_usize()) && self.handed_back(at, r.local) {
                let r = self.root(&r);
                return Some(format!("{} a reference that comes from {r}, so {r} stays borrowed while the result is used.",
                    if self.is_ref(&PlaceId::local(rustc_middle::mir::RETURN_PLACE)) { "The caller gets back" } else { "What the caller gets back holds" }));
            }
            // (rustc copies the reference itself here: no new borrow.)
            let real = self.body[at.block].statements.get(at.statement_index).is_some_and(|s| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if matches!(a.1, rustc_middle::mir::Rvalue::Ref(..))));
            if !real && !returned {
                let r = self.place(Some(&r), "", at);
                return Some(match (by, keeper) { (Some(f), _) => format!("{r} is copied into {f}."), (_, Some(h)) => format!("{r} is copied to {h}."), _ => format!("This line reads {r}.") });
            }
            if returned { return Some(format!("The caller gets back an immutable reference to {}.", self.place(l.lender_place.as_ref(), &l.lender, at))); }
        }
        let x = self.place(l.lender_place.as_ref().or(e.ev.place.as_ref()), &l.lender, at);
        let how = adverb(l.kind);
        let comes_back = || l.lender_place.as_ref().is_some_and(|p| p.projection.contains(&EndProjection::Deref) && (1..=self.body.arg_count).contains(&p.local.as_usize())
            && self.is_ref(&PlaceId::local(p.local)) && self.gives_back() && self.handed_back(at, p.local));
        if returned && !self.straight_back(at) {
            return Some(format!("This line borrows {x} {how} for the result. If the caller gets it, {} stays borrowed while the result is used.", l.lender_place.as_ref().map_or(x.clone(), |p| self.root(p))));
        }
        if returned || comes_back() {
            if !self.is_ref(&PlaceId::local(rustc_middle::mir::RETURN_PLACE)) {
                let root = l.lender_place.as_ref().map_or(x.clone(), |p| self.root(p));
                return Some(format!("What the caller gets back borrows {} {how}, so {root} stays borrowed while the result is used.", x.trim_start_matches('*')));
            }
            let root = l.lender_place.as_ref().map_or(x.clone(), |p| self.root(p));
            return Some(format!("The caller gets back {} reference into {}, so {root} stays borrowed while the result is used.",
                if self.ty(&PlaceId::local(rustc_middle::mir::RETURN_PLACE)).and_then(|t| t.ref_mutability()).is_none_or(|m| m.is_not()) { "an immutable" } else { "a mutable" }, x.trim_start_matches('*')));
        }
        if by.as_deref().map(|f| f.trim_matches(['(', ')'])) == Some(x.trim_start_matches('*')) { return Some(format!("This call borrows {x} {how}{}.", if self.one_line(l) { ", only on this line" } else { "" })); }
        if self.looped(l) {
            return Some(match by {
                Some(f) if f == "the for loop" => format!("The for loop borrows {x} {how} until it ends."),
                Some(f) => format!("{f} borrows {x} {how}, and the for loop keeps this borrow until it ends."),
                None => format!("The for loop borrows {x} {how} until it ends."),
            });
        }
        if inside {
            let change = format!("This line changes the value inside {x}.");
            return Some(match by { Some(f) if self.one_line(l) => format!("{f} borrows {x} {how}, only on this line. {change}"), _ => change });
        }
        // The holder gets it only later: in an arm, or behind this row.
        let later = self.keeper(l).filter(|_| part.is_none()).filter(|c| {
            let sites: Vec<&Event<'_>> = self.events.iter().filter(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.contains(c) || c.contains(q))
                && self.can_reach(at, i.ev.occurrence.at)).collect();
            !sites.is_empty() && sites.iter().all(|i| i.row > e.row || self.waits(i, c.local).is_some())
        });
        if let Some(c) = later {
            let h = self.root(&c);
            return Some(match by { Some(f) => cap(&format!("{f} borrows {x} {how} for the value that goes into {h}.")), None => format!("This line borrows {x} {how} for the value that goes into {h}.") });
        }
        // (Only the signature ties the result to several places.)
        if let (Some(f), Some(c)) = (&by, self.keeper(l)) {
            let spot = self.span(l).and_then(|s| self.first_keepers(l.loan, &s).1);
            let tied = spot.and_then(|s| self.points(&c, s, e.row)).is_some_and(|t| t.any().into_iter().flatten().any(|s| s.iter().all(|t| matches!(t, To::Tied | To::Via(_)))));
            if tied && self.targets(&PlaceId::local(c.local), spot, e.row).len() > 1 {
                let h = self.keeper_name(&c, at);
                let (until, more) = self.lasting(l, c.local, e.row);
                return Some(cap(&format!("{f} borrows {x} {how}. {h} may come from {x}{}.{more}", if until.is_empty() { String::new() } else { format!(", so this borrow goes on{until}") })));
            }
        }
        let local = self.keeper(l).map(|c| c.local);
        // A two-phase borrow: the arguments can still read the place.
        if let (Some(f), Some(act)) = (&by, self.facts.activation_sites.get(&id)) {
            let between = self.events.iter().any(|o| o.ev.occurrence.at != at && l.lender_place.as_ref().is_some_and(|p| o.ev.place.as_ref().is_some_and(|q| p.contains(q) || q.contains(p)))
                && self.goes_on((at, None), o.ev.occurrence.at, &[(*act, None)]) && self.goes_on((o.ev.occurrence.at, None), *act, &[]));
            if between && self.keeper(l).is_none() { return Some(cap(&format!("{f} borrows {x} {how} once its arguments are ready."))); }
        }
        // (`let (a, b) = v.split_at_mut(2)`: both have it.)
        let all: Vec<rustc_middle::mir::Local> = first.iter().copied().filter(|v| part.is_none() && self.declared_on(*v) == local.and_then(|l| self.declared_on(l))).collect();
        let keeper = if all.len() > 1 && self.given_to(l).is_none() { Some(list(&all.iter().map(|v| self.var(*v)).collect::<Vec<_>>(), "and")) } else { keeper };
        let lasts = |_: &str| local.map_or_else(Default::default, |v| {
            let (u, m) = self.lasting(l, v, e.row);
            if all.iter().any(|o| m.starts_with(&format!(" The borrow lasts until {}’s", self.var(*o)))) { (m.trim_start_matches(" The borrow lasts").trim_end_matches('.').to_owned(), String::new()) } else { (u, m) }
        });
        Some(match (by, keeper) {
            (_, Some(h)) if part.is_some() && line != e.row => format!("{h} gets the reference into {x} that {} on L{} made, so {x} stays borrowed.", part.map_or("this line", |v| self.tested_by(v)), self.line(e.row)?),
            (f, Some(h)) if part.is_some() => {
                let f = f.unwrap_or_else(|| part.map_or("this line", |v| self.tested_by(v)).to_owned());
                cap(&format!("{f} borrows {x} {how}. If its pattern matches, {h} keeps this borrow."))
            }
            (Some(f), Some(h)) => {
                let (until, more) = lasts(&h);
                if until.is_empty() { cap(&format!("{f} borrows {x} {how} for {h}.{more}")) }
                else { cap(&format!("{f} borrows {x} {how}, and {h} {} this borrow{until}.", if all.len() > 1 { "keep" } else { "keeps" })) }
            }
            (None, Some(h)) => {
                let closure = matches!(e.ev.dest, Some(FactDest::ClosurePlace(_)));
                let (until, more) = lasts(&h);
                format!("{}{h} borrows {x} {how}{until}.{more}", if closure { "The closure " } else { "" })
            }
            (Some(f), None) if self.one_line(l) => format!("{}{}", cap(&format!("{f} borrows {x} {how}, only on this line.")), self.still(e, l)),
            (Some(f), None) => cap(&format!("{f} borrows {x} {how}.")),
            (None, None) if self.one_line(l) => format!("This line borrows {x} {how}.{}", self.still(e, l)),
            (None, None) => format!("{x} is borrowed {how} from here on."),
        })
    }

    /// A place gets a value.
    fn gets(&self, e: &Event<'_>, p: &PlaceId, path: &str, from: &str, reassign: bool) -> Option<String> {
        let at = e.ev.occurrence.at;
        if let Some((r, to, how)) = self.written_through(e) {
            let element = to.iter().all(|(_, w)| w.starts_with("an element of "));
            let lent = to.clone();
            let names: Vec<String> = to.into_iter().map(|(_, w)| w).collect();
            if how == "borrowed" && !names.is_empty() && !element { 
                let b = self.borrows(&how_holder(p)?, &lent, Some((at, None)), e.row).map_or(String::new(), |b| format!(" {r} {}.", b.0));
                return Some(format!("This line changes the value that {r} points to.{b}")); }
            let what = if names.is_empty() { self.place(Some(p), path, at) } else if how == "inside" { format!("a value inside {}", list(&names, "or")) } else { list(&names, "or") };
            return Some(format!("This line changes {what} through {r}."));
        }
        let x = self.place(Some(p), path, at);
        let t = self.noun(p).unwrap_or("value".into());
        let owns = self.needs_drop(p);
        let a_new = if t == "value" { "a new value".into() } else { format!("a new {t}") };
        let mut keeps = vec![];
        if !self.is_ref(p) { keeps = self.targets(p, self.behind(e), e.row); }
        let kept = if keeps.is_empty() { String::new() } else {
            match self.borrows(p, &keeps, self.behind(e), e.row) {
                Some((b, true)) => format!(" It {b}, so {} borrowed while {x} is used.", if !b.contains(" and ") { "that stays" } else { "they stay" }),
                Some((b, false)) => format!(" It {b}, so {} as borrowed while {x} is used.", if !b.contains(" and ") && !b.contains(" or ") { "that counts" } else { "all of them count" }),
                None => String::new(),
            } };
        // The borrow on this row tells it on both columns.
        let borrows = self.events.iter().any(|b| b.row == e.row && matches!(&b.ev.fact, Fact::Borrow { loan, .. }
            if self.loan(*loan).is_some_and(|l| self.keeper(l).is_some_and(|k| p.contains(&k) || k.contains(p))) || b.ev.occurrence.at == at));
        if self.is_ref(p) && borrows && (reassign || from.starts_with('&')) { return None; }
        if reassign {
            if self.is_ref(p) {
                let lenders = self.targets(p, self.behind(e), e.row);
                let to = self.behind(e).and_then(|s| self.aims(p, s, e.row, &lenders));
                return Some(if let Some(w) = self.arrival(e, p, &x, &t) { w } else { match to {
                    Some((to, inside)) => format!("{x} now points {} {}.", if inside { "into" } else { "to" }, list(&to.into_iter().map(|t| t.1).collect::<Vec<_>>(), "or")),
                    None if lenders.is_empty() => format!("{x} gets a new reference."),
                    None => format!("{x} gets a new reference. It keeps {} borrowed.", list(&lenders.into_iter().map(|t| t.1).collect::<Vec<_>>(), "and")),
                } });
            }
            if !owns {
                let local = !p.projection.contains(&EndProjection::Deref) && self.body.local_decls[p.local].mutability.is_mut();
                return Some(if self.is_copy(p) && keeps.is_empty() {
                    if local { format!("This line changes {x}, so {} must be mut.", self.root(p)) } else { format!("This line changes {x}.") }
                } else { format!("{x} gets {a_new}.{kept}") });
            }
            let old = match self.replaced(e) {
                Some(DropHow::Drops) => "The old one is dropped.".to_owned(),
                Some(DropHow::DropsIfInit) => "If it still had its old one, that is dropped.".into(),
                Some(DropHow::DropsRest) => "What was left of the old one is dropped.".into(),
                _ => match self.content(p, (at, None), e.row) {
                    Some(Told::One(Content::Moved(r))) if r != e.row => format!("The old one moved out{}, so there is nothing to drop.", self.on(Some(r))),
                    Some(Told::One(Content::Moved(_) | Content::Empty)) => "It had no value left, so nothing is dropped.".into(),
                    Some(Told::One(Content::Parts(q))) => format!("{} moved out before, and what was left needs no drop.", up(&list(&self.parts(&q, at), "and"))),
                    _ => "There is nothing to drop.".into(),
                },
            };
            // A named value arrives: say what it is, not only that it is new.
            if let Some(w) = self.arrival(e, p, &x, &t) { return Some(format!("{w} {old}{kept}")); }
            return Some(format!("{x} gets {a_new}. {old}{kept}"));
        }
        if from.starts_with('&') { return Some(format!("{x} now holds {}.", article(&t))); }
        let verb = if owns { "owns" } else { "holds" };
        if let Some(f) = call(from) {
            return Some(match self.callee(from, at) {
                Some(_) if self.shares(p) && f.rsplit("::").next() == Some("clone") => format!("{x} is one more {t} for the same value. The value itself isn’t cloned."),
                Some(o) if o.ends_with(" operator") => format!("{x} gets the {t} that {o} returns.{kept}"),
                Some(_) if !f.is_empty() && self.called(f, at).is_some() && self.callee(from, at).as_deref() != Some("the ?") => format!("{x} gets the {t} that {f} returns.{kept}"),
                _ => format!("{x} now {verb} {}.{kept}", if t == "value" { "a value".into() } else { article(&t) }),
            });
        }
        if let Some(w) = self.arrival(e, p, &x, &t) { return Some(format!("{w}{kept}")); }
        if t == "closure" {
            let caught: Vec<String> = self.facts.closure_capture_list.get(p).into_iter().flatten().map(|(n, how)|
                if how.contains("value") { format!("owns {}", self.shown(n)) } else if how.contains("mut") || how.contains("unique") { format!("borrows {} mutably", self.shown(n)) }
                else { format!("borrows {} immutably", self.shown(n)) }).collect();
            let runs = format!("Its body runs only when {x} is called.");
            // (Its `let` goes on below: until then there is no such variable.)
            if let Some(l) = self.let_ends(p.local).filter(|r| *r > e.row).and_then(|r| self.line(r)) {
                return Some(if caught.is_empty() { format!("{x} gets this closure when the let ends on L{l}. {runs}") } else { format!("{x} gets this closure when the let ends on L{l}. It {}. {runs}", list(&caught, "and")) });
            }
            return Some(if caught.is_empty() { format!("{x} now holds a closure. {runs}") } else { format!("{x} now holds a closure that {}. {runs}", list(&caught, "and")) });
        }
        if let Some(of) = p.projection.is_empty().then(|| self.made_by(p.local)).flatten() { return Some(format!("{x} gets the value of the {of}.{kept}")); }
        if self.is_ref(p) {
            let lenders = self.targets(p, self.behind(e), e.row);
            if let Some((to, inside)) = self.behind(e).and_then(|s| self.aims(p, s, e.row, &lenders)) {
                return Some(format!("{x} now points {} {}.", if inside { "into" } else { "to" }, list(&to.into_iter().map(|t| t.1).collect::<Vec<_>>(), "or")));
            }
        }
        Some(format!("{x} now {verb} {}.{kept}", if t == "value" { "a value".into() } else { article(&t) }))
    }

    /// A call's result on its way into a larger value.
    pub fn delivered(&self, f: &str, c: &crate::facts::ColumnInfo, line: usize) -> String {
        let x = self.shown(&c.name);
        // The type the call itself returns: `Some(String::from("a"))` goes on as an Option.
        let made = self.points.get(&line).into_iter().flatten().chain(&self.body.basic_blocks.indices().map(|b| self.body.terminator_loc(b)).collect::<Vec<_>>()).find_map(|l| {
            let rustc_middle::mir::TerminatorKind::Call { func, destination, .. } = &self.body[l.block].terminator().kind else { return None };
            let (d, _) = func.const_fn_def()?;
            (self.tcx.item_name(d).as_str() == f.rsplit("::").next().unwrap_or(f) && self.row_at(*l) == line).then(|| PlaceId::local(destination.local))
        });
        let (own, theirs) = (self.thing(&c.place), made.as_ref().map(|p| self.thing(p)));
        match theirs {
            Some(t) if t == own && self.is_copy(&c.place) => format!("{x} gets the {t} that {f} returns."),
            Some(t) if t == own || self.needs_drop(&c.place) && self.holds_type(&c.place, made.as_ref()) => format!("The {t} that {f} returns moves into {x}."),
            _ => format!("{x} gets its value from what {f} returns."),
        }
    }
    fn row_at(&self, l: Location) -> usize { use crate::row_space::RowOf; self.tcx.row_of(self.body.source_info(l).span.source_callsite()).0 }
    /// A value of the first place can hold one of the second's type.
    fn holds_type(&self, p: &PlaceId, q: Option<&PlaceId>) -> bool {
        let (Some(a), Some(b)) = (self.ty(p), q.and_then(|q| self.ty(q))) else { return false };
        fn look<'t>(tcx: TyCtxt<'t>, a: rustc_middle::ty::Ty<'t>, b: rustc_middle::ty::Ty<'t>, deep: usize) -> bool {
            a == b || deep < 4 && match a.kind() { TyKind::Adt(d, args) => d.all_fields().any(|f| look(tcx, tcx.erase_and_anonymize_regions(f.ty(tcx, args)), b, deep + 1)), TyKind::Tuple(f) => f.iter().any(|t| look(tcx, t, b, deep + 1)), _ => false }
        }
        look(self.tcx, a, b, 0)
    }

    /// A parameter where the function starts.
    pub fn parameter(&self, p: &PlaceId, label: &str) -> String {
        let x = self.shown(label);
        let t = self.thing(p);
        let who = if self.facts.kind == crate::facts::BodyKind::Closure { "The closure’s caller" } else { "The caller" };
        if self.is_ref(p) { format!("{who} passes {} as {x}.", article(&t)) }
        else if self.needs_drop(p) { format!("{who} moves {} into {x}. {x} owns it now.", article(&t)) }
        else { format!("{who} passes {} as {x}.", article(&t)) }
    }

    /// The last row of the `let` that introduces a variable.
    fn let_ends(&self, local: rustc_middle::mir::Local) -> Option<usize> {
        use crate::row_space::RowOf;
        let (id, _) = self.facts.bindings.declarations.iter().find(|(_, l)| **l == local)?;
        // (Only the `let` whose own pattern this is: not one around a closure or block.)
        let (_, n) = self.tcx.hir_parent_iter(*id).find(|(_, n)| !matches!(n, rustc_hir::Node::Pat(_) | rustc_hir::Node::PatField(_)))?;
        match n {
            rustc_hir::Node::LetStmt(l) if l.init.is_some() && l.els.is_none() && !l.span.from_expansion() => Some(self.tcx.end_row_of(l.span).0),
            _ => None,
        }
    }

    /// In an arm of a `let`'s own value: the variable doesn't exist yet.
    fn waits(&self, e: &Event<'_>, local: rustc_middle::mir::Local) -> Option<(bool, usize)> {
        let end = self.let_ends(local).filter(|r| *r > e.row)?;
        let (id, _) = self.facts.bindings.declarations.iter().find(|(_, l)| **l == local)?;
        let span = self.tcx.hir_parent_iter(*id).find_map(|(_, n)| match n { rustc_hir::Node::LetStmt(l) => Some(l.span), _ => None })?;
        Some((self.inside_value(e.ev, span)?, self.line(end)?))
    }
    /// The value of a `match`, `if` or block that a long `let` takes.
    fn made_by(&self, local: rustc_middle::mir::Local) -> Option<&'static str> {
        use crate::row_space::RowOf;
        use rustc_hir::{ExprKind, LoopSource, MatchSource, Node};
        let (id, _) = self.facts.bindings.declarations.iter().find(|(_, l)| **l == local)?;
        let (_, Node::LetStmt(l)) = self.tcx.hir_parent_iter(*id).next()? else { return None };
        let init = l.init?;
        if init.span.from_expansion() || self.tcx.row_of(init.span).0 == self.tcx.end_row_of(init.span).0 { return None; }
        Some(match init.kind {
            ExprKind::Match(_, _, MatchSource::Normal) => "match",
            ExprKind::If(..) => "if",
            ExprKind::Loop(_, _, LoopSource::Loop, _) => "loop",
            ExprKind::Block(..) => "block",
            _ => return None,
        })
    }

    // ---- states ------------------------------------------------------

    /// What a place holds, where it isn't simply its value.
    fn contents_line(&self, st: Option<&State>, p: &PlaceId, col: &str, row: usize, spot: Spot) -> Option<Option<String>> {
        let x = self.told_as(p.local, col);
        let init = st.and_then(|st| st.state.get(col)).copied().unwrap_or(Init::Own);
        if init == Init::Departed { return None; }
        let told = self.content(p, spot, row)?;
        // Words for one path's value, if it can't be used as it is.
        let words = |c: &Content| match c {
            Content::Has => None,
            Content::Empty => Some(format!("{x} has no value")),
            Content::Moved(r) => Some(format!("{x}’s value moved out{}", self.on(Some(*r)))),
            Content::Parts(q) => Some(format!("{} moved out", up(&list(&self.parts(q, spot.0), "and")))),
        };
        Some(match &told {
            // (Only code that never runs empties it: borrow checking counts that too.)
            Told::One(Content::Has) if matches!(init, Init::Maybe) && st.is_some_and(|st| st.cause.get(col) == Some(&crate::facts::availability::EmptyCause::Imaginary) || st.borrowck_maybe.contains(col)) => Some(format!("You can’t use {x} here, because Rust also counts code that never runs.")),
            Told::One(Content::Has) => None,
            Told::One(Content::Empty) => {
                let before = self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.contains(p)) && self.can_reach(i.ev.occurrence.at, spot.0));
                Some(if before { format!("{x} has no value here, so you can’t use it.") } else { format!("{x} has no value yet.") })
            }
            Told::One(Content::Moved(r)) => {
                let later = self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { reassign: true, .. }) && i.ev.place.as_ref() == Some(p) && i.row > row && self.can_reach(spot.0, i.ev.occurrence.at));
                Some(format!("{x}’s value moved out{}. You can’t use {x}{}.", self.on(Some(*r)), if later { " until it gets a new value" } else { "" }))
            }
            Told::One(Content::Parts(q)) => {
                let left: Vec<String> = self.facts.columns.iter().filter(|c| p.contains(&c.place) && c.place.projection.len() == p.projection.len() + 1)
                    .filter(|c| !q.iter().any(|(m, _)| m.contains(&c.place) || c.place.contains(m)) && st.is_none_or(|st| st.lent.get(&c.name).is_none_or(Vec::is_empty))).map(|c| self.shown(&c.name)).collect();
                let rest = if left.is_empty() { String::new() } else { format!(" You can still use {}.", list(&left, "and")) };
                Some(format!("{} moved out, so you can’t use {x} as a whole.{rest}", up(&list(&self.parts(q, spot.0), "and"))))
            }
            Told::Split(cases) if cases.iter().any(|c| c.1 == Content::Has) => {
                let gone: Vec<String> = cases.iter().filter_map(|(c, v)| { let w = words(v)?; let c = c.clause(); Some(match w.rsplit_once(" on L") { Some((f, l)) if c.ends_with(&format!(" on L{l}")) => format!("{f} {c}"), _ => format!("{w} {c}") }) }).collect();
                let whole = if cases.iter().any(|c| matches!(c.1, Content::Parts(_))) { " as a whole" } else { "" };
                Some(format!("{}, so you can’t use {x}{whole} here.", list(&gone, "and")))
            }
            // (All paths have something missing, not the same.)
            _ => {
                let all = told.any();
                let whole = all.iter().all(|c| matches!(c, Content::Has | Content::Parts(_)));
                Some(if whole { format!("A part of {x} moved out on some of the ways here, so you can’t use {x} as a whole.") }
                    else if all.iter().any(|c| matches!(c, Content::Parts(_))) && !all.iter().any(|c| matches!(c, Content::Has)) { format!("{x}’s value moved out, all of it or a part, so you can’t use {x} as a whole.") }
                    else if !all.iter().any(|c| matches!(c, Content::Has)) { format!("{x} has no value here, so you can’t use it.") }
                    else if !all.iter().any(|c| matches!(c, Content::Empty)) { format!("{x}’s value may have moved out, so you can’t use {x}.") }
                    else { format!("{x} has a value on only some of the ways here, so you can’t use it.") })
            }
        })
    }

    /// Who borrows a place, on every path here. `None`: nobody.
    fn borrowed_line(&self, st: Option<&State>, p: &PlaceId, col: &str, row: usize, spot: Spot, end: usize) -> Option<Option<String>> {
        let x = self.told_as(p.local, col);
        // (Without a sample here: every loan that restricts it somewhere. Which
        // of them are there, the paths say.)
        let mut lent: Vec<&crate::facts::Lent> = match st.filter(|st| st.state.contains_key(col)) {
            Some(st) => st.lent.get(col).into_iter().flatten().collect(),
            None => self.facts.rows.iter().map(|r| &r.after).chain(self.facts.row_plan_points.values()).chain(self.facts.segment_points.values()).flat_map(|s| s.lent.get(col).into_iter().flatten()).filter(|l| l.kind != LentKind::Reserved).collect(),
        };
        let mut seen = BTreeSet::new();
        lent.retain(|l| seen.insert(l.loan) && self.loan(l.loan).is_some());
        let reference = self.is_ref(p);
        let strong: Vec<_> = lent.iter().filter(|l| l.kind.is_exclusive()).copied().collect();
        let mut use_ = if strong.is_empty() { lent } else { strong.clone() };
        if use_.is_empty() || reference && strong.is_empty() { return Some(None); }
        // The borrow checker says which variables keep it alive; where their
        // values point says whether it is their own borrow.
        let ids: Vec<usize> = use_.iter().map(|l| l.loan).collect();
        let holders: Vec<PlaceId> = self.holders_of(&ids, p.local, spot).into_iter().filter(|h| self.let_ends(h.local).is_none_or(|r| r <= row)).collect();
        if std::env::var_os("RV3_ACCOUNT_WHY").is_some() { eprintln!("ACCOUNT borrowed {col} {row} at {spot:?} loans {ids:?} keepers {:?} holders {holders:?}", ids.iter().map(|l| (self.named_keepers(*l, spot), self.keepers(*l, spot, true))).collect::<Vec<_>>()); }
        use_.retain(|l| self.in_force(l.loan, spot));
        if use_.is_empty() { return Some(None); }
        use_.retain(|l| self.loan(l.loan).is_some_and(|i| self.span(i).is_some() && i.lender_place.is_some()));
        let infos: Vec<&LoanInfo> = use_.iter().filter_map(|l| self.loan(l.loan)).collect();
        let spans: Vec<Span> = infos.iter().filter_map(|i| self.span(i)).collect();
        let lenders: Vec<PlaceId> = infos.iter().filter_map(|i| i.lender_place.clone().map(|p| self.exact(p))).collect();
        let told = self.held(&spans, &lenders, &holders, spot, row)?;
        let there: BTreeSet<&PlaceId> = told.any().into_iter().flatten().map(|v| &v.0).collect();
        if there.is_empty() { return Some(None); }
        let live: Vec<usize> = (0..infos.len()).filter(|i| there.contains(&lenders[*i])).collect();
        if live.iter().all(|i| use_[*i].kind == LentKind::Reserved) { return None; }
        // One path's holders. (A value nobody can look into may hold another one.)
        let who = |v: &BTreeSet<(PlaceId, BTreeSet<usize>, BTreeSet<usize>)>| {
            let mut names: Vec<String> = vec![];
            let mut sure = true;
            for (place, to, tied) in v {
                let mut mine: Vec<String> = vec![];
                for i in to { mine.push(self.root(&holders[*i])); }
                if to.is_empty() {
                    for i in tied {
                        let c = &holders[*i];
                        if !live.iter().any(|l| lenders[*l] == *place && self.named_keepers(infos[*l].loan, spot).contains(&c.local)) { continue; }
                        sure &= !(self.targets(c, Some(spot), row).len() > 1 && self.ty(c).is_some_and(|t| self.single(t)));
                        mine.push(self.root(c));
                    }
                }
                if mine.is_empty() {
                    for l in live.iter().filter(|l| lenders[**l] == *place) {
                        if self.looped(infos[*l]) { mine.push("the loop".into()); }
                        // Before its arms part, the match itself holds it.
                        else if let Some(k) = self.keeper(infos[*l]).filter(|k| !self.exists(k.local, spot.0, spot.1.map(|b| b.start_location()))) {
                            let t = self.tested_by(k.local);
                            if t != "this line" { mine.push(t.into()); }
                        }
                    }
                }
                for m in mine { if !names.contains(&m) { names.push(m); } }
            }
            (names, sure)
        };
        let mut what: Vec<String> = vec![];
        let mut ends = BTreeSet::new();
        let mut last: Option<BTreeSet<rustc_middle::mir::Local>> = Some(BTreeSet::new());
        let mut dropped: BTreeSet<rustc_middle::mir::Local> = BTreeSet::new();
        for i in &live {
            let w = self.place(infos[*i].lender_place.as_ref(), &infos[*i].lender, infos[*i].issue?);
            if !what.contains(&w) { what.push(w); }
            ends.insert(self.end_row(infos[*i].loan).filter(|r| *r > row && !self.in_the_caller(infos[*i].loan)).map(|r| (r, self.alive_below(&spans[*i], r))));
            for e in self.events.iter().filter(|e| matches!(e.ev.fact, Fact::BorrowEnd { loan, .. } if loan == infos[*i].loan) && self.goes_on_to(spot, e)) {
                match (self.ending_by(e, infos[*i]), &mut last) { (Some((v, Fate::LastUse { .. } | Fate::Elsewhere)), Some(l)) => { l.insert(v); } (Some((v, Fate::Dropped { old: false, .. })), Some(_)) => { dropped.insert(v); last = None } _ => { dropped.clear(); last = None } }
            }
        }
        let strong = !strong.is_empty();
        let how = if strong { "mutably" } else { "immutably" };
        // On a row of the closure that holds it, the closure's code runs.
        if let [one] = live[..] {
            if let Some((from, to)) = self.captured_in(infos[one]) {
                if from <= row && row < to { return Some(Some(format!("The closure borrows {} {how}.", what[0]))); }
            }
        }
        let whole = what.iter().any(|w| *w == x) || live.iter().any(|i| lenders[*i].contains(p));
        let subject = if whole { x.clone() } else { list(&what, "and") };
        let are = if whole || what.len() == 1 { "is" } else { "are" };
        let reads = strong && !holders.is_empty() && holders.iter().all(|h| self.ty(h).is_some_and(|t| t.ref_mutability().is_some_and(|m| m.is_not())));
        let by = |names: &[String], word: &str| if names.is_empty() { String::new() } else if reads { format!(", and {} {} this borrow", list(names, word), if names.len() == 1 { "keeps" } else { "keep" }) } else { format!(" by {}", list(names, word)) };
        let limits = if strong {
            if whole { format!("you can’t use {x}") } else { format!("you can’t use {} or {x} as a whole", list(&what, "or")) }
        } else if self.has_cell(p) { format!("you can’t move {x} or assign to it") }
            else if !whole && self.is_copy(p) { format!("you can read {x} but not change {}", list(&what, "or")) }
            else if self.is_copy(p) { format!("you can read {x} but not change it") }
            else if !whole { format!("you can read {x} but not move it or change {}", list(&what, "or")) }
            else { format!("you can read {x} but not change or move it") };
        let mut names: Vec<String> = vec![];
        let mut sure = true;
        for v in told.any() { let (n, s) = who(v); sure &= s; for n in n { if !names.contains(&n) { names.push(n); } } }
        // (A collected value has it as well as the loop that goes on.)
        let looping = |s: Spot| self.facts.iterators.iter().any(|i| ids.iter().any(|l| i.loans.contains(l) && self.keepers(*l, s, false).contains(&i.storage)));
        if !names.is_empty() && !names.iter().any(|n| n == "the loop") && looping(spot) && !holders.iter().any(|h| self.facts.iterators.iter().any(|i| i.bindings.iter().any(|b| b.local == h.local))) { names.push("the loop".into()); }
        let every = told.any().iter().all(|v| !v.is_empty());
        let mut either = "";
        let first = match &told {
            _ if every => {
                // The line goes on over further rows: a copy can join there, and a
                // holder can have its last use. Each with the rows it holds on.
                let mut on: Vec<(String, usize, usize)> = names.iter().map(|n| (n.clone(), row, end)).collect();
                for (r, at) in self.points.range(row + 1..end).filter_map(|(r, l)| Some((*r, *l.last()?))) {
                    let Some(s) = self.next_of((at, None)).first().map(|l| (*l, None)) else { continue };
                    let there: Vec<(String, bool)> = self.holders_of(&ids, p.local, s).iter().map(|v| (self.root(v), self.points(v, s, r)
                        .is_some_and(|t| t.any().into_iter().flatten().flatten().any(|t| matches!(t, To::Unknown | To::Tied | To::Via(_)) || matches!(t, To::At(q) | To::In(q) if lenders.iter().any(|p| q.contains(p) || p.contains(q))))))).collect();
                    if there.is_empty() {
                        // Nobody by name: a loop goes on with it.
                        if self.facts.iterators.iter().any(|i| ids.iter().any(|l| i.loans.contains(l))) && live.iter().any(|i| self.in_force(infos[*i].loan, s)) && !on.iter().any(|o| o.0 == "the loop") {
                            for o in on.iter_mut().filter(|o| o.2 == end && o.0 != "the loop") { o.2 = r; }
                            on.push(("the loop".into(), r, end));
                        }
                        continue;
                    }
                    for o in on.iter_mut().filter(|o| o.2 == end) { if !there.iter().any(|t| t.0 == o.0) && holders.iter().any(|h| self.root(h) == o.0) { o.2 = r; } }
                    for (n, hits) in there { if hits && !on.iter().any(|o| o.0 == n && o.2 == end) { on.push((n, r, end)); } }
                }
                let all: Vec<String> = on.iter().filter(|o| o.1 == row && o.2 == end).map(|o| o.0.clone()).collect();
                let more: Vec<String> = on.iter().filter(|o| o.1 != row || o.2 != end).filter_map(|o| {
                    let also = if all.is_empty() { "" } else { "also " };
                    Some(match (o.1 == row, o.2 == end) { (true, _) => format!("until L{} {also}by {}", self.line(o.2)?, o.0), (_, true) => format!("from L{} on {also}by {}", self.line(o.1)?, o.0), _ => format!("from L{} to L{} {also}by {}", self.line(o.1)?, self.line(o.2)?, o.0) })
                }).collect();
                let may = if sure { are } else { "may be" };
                let word = if matches!(told, Told::One(_)) { "and" } else { "or" };
                if more.is_empty() || names.is_empty() || reads { format!("{subject} {may} borrowed {how}{}.", by(&names, word)) }
                else if all.is_empty() { format!("{subject} {may} borrowed {how} {}.", list(&more, "and")) }
                else { format!("{subject} {may} borrowed {how}{}, {}.", by(&all, "and"), list(&more, "and")) }
            }
            Told::Split(cases) if sure => {
                either = if cases.iter().any(|c| c.0.0.starts_with("On ")) { ", on every pass" } else { ", either way" };
                cases.iter().filter(|c| !c.1.is_empty()).map(|(c, v)| format!("{}{subject} {are} borrowed {how}{}.", c.0, by(&who(v).0, "and"))).collect::<Vec<_>>().join(" ")
            }
            _ => format!("{subject} may still be borrowed {how}{}.", by(&names, "or")),
        };
        // The variables whose last uses end it, if that is all there is to it.
        let last: Vec<String> = last.filter(|l| l.iter().all(|v| self.exists(*v, spot.0, spot.1.map(|b| b.start_location())))).into_iter().flatten().map(|v| self.var(v)).collect();
        let until = match (ends.len(), ends.first().copied().flatten().and_then(|(r, on)| Some((self.line(r)?, on)))) {
            (1, Some((n, false))) => format!("Until L{n}, "),
            (1, Some((n, true))) => format!("Until the loop on L{n} is over, "),
            _ if names == ["the loop"] => "Until the loop ends, ".into(),
            _ if last.is_empty() && dropped.len() == 1 => format!("Until {} is dropped, ", self.var(*dropped.first()?)),
            _ if last.is_empty() => String::new(),
            _ => format!("While {} is used, ", list(&last, "or")),
        };
        let limits = if until.is_empty() { format!("Y{} here", &limits[1..]) } else { limits };
        Some(Some(format!("{first} {until}{limits}{either}.")))
    }

    /// What can be done with a place here, as a line shows it.
    pub(super) fn permission(&self, p: &PlaceId, col: &str, spot: Spot, row: usize) -> crate::facts::marks::Shows {
        use crate::facts::marks::Shows;
        if !matches!(self.content(p, spot, row), Some(Told::One(Content::Has)) | None) { return Shows::NoValue; }
        let mut kinds: Vec<(usize, bool)> = self.facts.rows.iter().map(|r| &r.after).chain(self.facts.row_plan_points.values()).chain(self.facts.segment_points.values()).flat_map(|s| s.lent.get(col).into_iter().flatten())
            .filter(|l| l.kind != LentKind::Reserved).map(|l| (l.loan, l.kind.is_exclusive())).collect();
        kinds.sort(); kinds.dedup();
        kinds.retain(|(l, _)| self.in_force(*l, spot) && self.loan(*l).and_then(|l| self.span(l)).and_then(|s| self.lent(&[s], spot, row)).is_some_and(|t| t.any().into_iter().any(|x| *x)));
        if kinds.iter().any(|k| k.1) { Shows::Lent } else if !kinds.is_empty() || self.ty(p).is_some_and(|t| t.ref_mutability().is_some_and(|m| m.is_not())) { Shows::ReadOnly } else { Shows::All }
    }
    /// Its type has a lifetime: it can have held a borrow.
    fn has_lifetime(&self, p: &PlaceId) -> bool { self.body.local_decls[p.local].ty.walk().any(|a| matches!(a.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_)) || matches!(a.kind(), rustc_middle::ty::GenericArgKind::Type(t) if t.is_ref())) }
    /// What holds of a reference wherever it points.
    pub(super) fn plainly(&self, p: &PlaceId) -> Option<String> {
        self.is_ref(p).then(|| self.noun(p)).flatten().map(|n| format!("{} is {}.", self.place(Some(p), "", rustc_middle::mir::START_BLOCK.start_location()), article(&n)))
    }

    pub fn state(&self, st: Option<&State>, p: &PlaceId, col: &str, row: usize, spot: Option<Spot>, end: usize) -> Option<String> {
        let x = self.told_as(p.local, col);
        let t = self.thing(p);
        let mutable = self.body.local_decls[p.local].mutability.is_mut();
        if let Some(end) = self.let_ends(p.local).filter(|r| *r > row) {
            return self.line(end).map(|l| format!("{x} isn’t in scope until its let ends on L{l}."));
        }
        let spot = spot?;
        if !self.facts.bindings.locals.contains_key(&p.local) && self.facts.kind != crate::facts::BodyKind::Closure {
            if self.facts.iterators.iter().any(|i| i.storage == p.local) { return Some("The loop takes its items from this iterator.".into()); }
            return p.projection.is_empty().then(|| up(&format!("{} holds {}.", super::place::name(&self.exact_place(p, spot.0)).replacen("the ", "this ", 1), article(&t)))).filter(|_| t != "value").map(|s| s.replacen("this ", "This ", 1));
        }
        if let Some(s) = self.contents_line(st, p, col, row, spot)? { return Some(s); }
        if let Some(s) = self.borrowed_line(st, p, col, row, spot, end)? { return Some(s); }
        let reference = self.is_ref(p);
        if reference {
            let lenders = self.targets(p, Some(spot), row);
            let word = self.noun(p)?;
            if !self.read_again(p.local, spot) && self.targets(&PlaceId::local(p.local), Some(spot), row).is_empty() {
                let anew = self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.contains(p)) && i.row > row && self.can_reach(spot.0, i.ev.occurrence.at));
                return Some(if anew { format!("{x} isn’t used again with this value.") } else { format!("{x} isn’t used any more.") });
            }
            let names = |v: &[(PlaceId, String)]| v.iter().map(|t| t.1.clone()).collect::<Vec<_>>();
            let element = !lenders.is_empty() && lenders.iter().all(|(_, w)| w.starts_with("an element of "));
            let param = (1..=self.body.arg_count).contains(&p.local.as_usize());
            return Some(match self.aims(p, spot, row, &lenders) {
                Some((to, inside)) => format!("{x} is {} {} {}.", article(&word), if inside || word == "&str" { "into" } else { "to" }, list(&names(&to), "or")),
                None if element => format!("{x} is {} to {}.", article(&word), list(&names(&lenders), "or")),
                None if lenders.is_empty() || param => format!("{x} holds {}.", article(&word)),
                None => match self.borrows(p, &lenders, Some(spot), row) {
                    Some((b, _)) => format!("{x} is {} that {b}.", article(&word)),
                    None => format!("{x} holds {}.", article(&word)),
                },
            });
        }
        let verb = if self.needs_drop(p) { "owns" } else { "holds" };
        let what = if t == "value" { if self.needs_drop(p) { "its value".into() } else { "a value".into() } } else { article(&t) };
        let whole = p.projection.is_empty();
        let keeps = if whole { self.targets(p, Some(spot), row) } else { vec![] };
        if let Some((b, _)) = self.borrows(p, &keeps, Some(spot), row) { return Some(format!("{x} {verb} {} that {b}.", if what == "its value" { "a value" } else { what.as_str() })); }
        // Its borrow is over: another use would have to keep it alive.
        if whole && !self.is_copy(p) && !self.needs_drop(p) && self.has_lifetime(p) && !self.read_again(p.local, spot) {
            let anew = self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.contains(p)) && self.can_reach(spot.0, i.ev.occurrence.at));
            return Some(if anew { format!("{x} isn’t used again with this value.") } else { format!("{x} isn’t used any more.") });
        }
        let behind = p.projection.contains(&EndProjection::Deref);
        Some(if mutable && !behind { format!("{x} {verb} {what}. You can read and change it.") }
            else if behind { match self.through(p) {
                Some((r, true)) => format!("{x} {verb} {what}. You can read and change it through {r}."),
                Some((r, false)) if !self.has_cell(p) => format!("{x} {verb} {what}. You can only read it, because {r} is an immutable reference."),
                _ => format!("{x} {verb} {what}."),
            } }
            else { format!("{x} {verb} {what}. {} isn’t mut, so you can’t {}.", self.root(p), if self.has_cell(p) { "assign to it" } else { "change it" }) })
    }
}
