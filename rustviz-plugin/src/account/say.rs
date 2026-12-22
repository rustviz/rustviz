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
            Said::Plain(s) => s.clone(),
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
fn cap(s: &str) -> String { if s.starts_with("the ") || s.starts_with("this ") { format!("T{}", &s[1..]) } else { s.to_owned() } }
fn up(s: &str) -> String { match s.strip_prefix("the value") { Some(r) => format!("The value{r}"), None => s.to_owned() } }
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
        let base = |n: &str| n.trim_end_matches(sub).to_owned();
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

    /// An event's place in words. `written` is the fact layer's label.
    fn place(&self, p: Option<&PlaceId>, written: &str, at: Location) -> String {
        if p.is_some_and(|p| p.projection.iter().any(|s| matches!(s, EndProjection::Downcast(_)))) {
            let root = p.and_then(|p| self.facts.bindings.locals.get(&p.local));
            return match root { Some(r) => format!("the value inside {}", self.shown(r)), None => "the value inside".into() };
        }
        if let Some((col, i)) = p.and_then(|p| {
            let (last, front) = p.projection.split_last()?;
            let EndProjection::ConstantIndex { offset, from_end: false, .. } = last else { return None };
            Some((self.facts.column(&PlaceId { local: p.local, projection: front.to_vec() })?, *offset))
        }) { return format!("{}[{i}]", self.shown(&col.name)); }
        if written.contains("[_]") || p.is_some_and(|p| p.projection.iter().any(|s| matches!(s, EndProjection::Index(_)))) {
            let root = written.split('[').next().unwrap_or(written);
            return self.element(root, at).unwrap_or_else(|| format!("an element of {}", self.shown(root)));
        }
        self.shown(written)
    }

    /// `xs[0]` or `xs[i]` as written, if the index is that simple.
    fn element(&self, root: &str, at: Location) -> Option<String> {
        let span = self.body.source_info(at).span;
        if span.from_expansion() { return None; }
        let s = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        let start = s.find(&format!("{root}["))?;
        let end = start + s[start..].find(']')? + 1;
        let index = &s[start + root.len() + 1..end - 1];
        let simple = !index.is_empty() && index.chars().all(|c| c.is_alphanumeric() || c == '_');
        (simple && s[end..].find('[') != Some(0) && s.matches(&format!("{root}[")).count() == 1).then(|| s[start..end].to_owned())
    }

    fn noun(&self, p: &PlaceId) -> Option<String> {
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
        if self.hidden(q.local) { return Some(format!("{x} gets the {t} that ? hands on.")); }
        let named = self.facts.bindings.locals.get(&q.local);
        // A `for` loop hands out its next element.
        if named.is_none() && self.facts.iterators.iter().any(|i| i.bindings.iter().any(|b| b.local == p.local)) {
            let to = if self.is_ref(p) { self.targets(self.after(e), self.facts.column(p)?.name.as_str()) } else { vec![] };
            return Some(match to.first() {
                Some((_, w)) if w.starts_with("an element of ") => format!("{x} points to the next element of {}.", w.trim_start_matches("an element of ")),
                _ if how == "moves" && self.needs_drop(p) => format!("The next {t} moves to {x}."),
                _ => format!("{x} gets the next {}.", if t == "value" { "value" } else { t }),
            });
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
    /// Every variable whose value keeps the loan here.
    fn holders(&self, st: &State, id: usize, not: &str, at: Option<Spot>) -> Vec<String> {
        let root = |n: &str| n.split('.').next().unwrap_or(n).to_owned();
        let there = |n: &str| self.facts.vars.iter().find(|v| v.name == root(n)).is_none_or(|v| {
            let l = rustc_middle::mir::Local::from_usize(v.local);
            !self.hidden(l) && at.is_none_or(|(at, to)| self.exists(l, at, to.map(|b| b.start_location())))
        });
        let mut out: Vec<String> = st.holds.iter().filter(|(n, l)| l.contains(&id) && n.as_str() != not && root(n) != root(not) && there(n))
            .map(|(n, _)| self.shown(n)).collect();
        if out.is_empty() {
            for l in st.lent.values().flatten().filter(|l| l.loan == id) {
                let n = if self.is_var(&l.holder) { self.shown(&l.holder) }
                    else if l.holder == "<iterator>" || l.iterator.is_some() { "the loop".into() }
                    else if let Some(c) = call(&l.holder) { match c.strip_prefix("closure ") { Some(f) => format!("the closure passed to {f}"), None => c.to_owned() } } else { continue };
                if n != not && there(&l.holder) && !out.contains(&n) { out.push(n); }
            }
        }
        out
    }
    pub(super) fn issue_point(&self, l: &LoanInfo) -> Option<Point> {
        self.events.iter().find(|e| matches!(e.ev.fact, Fact::Borrow { loan, .. } if loan == l.loan)).map(|e| self.point(e.ev)).or(l.issue.map(|i| (i, None)))
    }
    pub(super) fn end_points(&self, id: usize) -> Vec<Point> {
        self.events.iter().filter(|e| matches!(e.ev.fact, Fact::BorrowEnd { loan, .. } if loan == id)).map(|e| self.point(e.ev)).collect()
    }
    fn span(&self, l: &LoanInfo) -> Option<Span> { Some(Span { made: self.issue_point(l)?, ends: self.end_points(l.loan) }) }
    /// The loans of the same place and kind that end with this one.
    fn ending(&self, l: &LoanInfo, e: &Event<'_>) -> Vec<Span> {
        self.facts.loans.iter().filter(|o| o.loan == l.loan || o.source == l.source && o.kind == l.kind && o.lender_place.is_some() && o.lender_place == l.lender_place)
            .filter_map(|o| self.span(o).filter(|s| o.loan == l.loan || s.ends.contains(&self.point(e.ev)))).collect()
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
        let ways: Vec<(BTreeSet<usize>, BTreeSet<BTreeSet<usize>>)> = told.any().into_iter().map(|(lent, sets)| {
            let (mut sure, mut open) = (BTreeSet::new(), BTreeSet::new());
            for s in sets {
                if s.contains(&To::Unknown) { if one && lent.len() > 1 { open.insert(lent.clone()); } else { sure.extend(lent); } continue; }
                let hits: BTreeSet<usize> = lent.iter().copied().filter(|i| s.iter().any(|t| hit(*i, t))).collect();
                if hits.len() == 1 { sure.extend(hits); } else if !hits.is_empty() { open.insert(hits); }
            }
            (sure, open)
        }).collect();
        let all: BTreeSet<usize> = (0..of.len()).filter(|i| ways.iter().all(|w| w.0.contains(i))).collect();
        let some: BTreeSet<usize> = ways.iter().flat_map(|w| w.0.iter().chain(w.1.iter().flatten())).copied().filter(|i| !all.contains(i)).collect();
        let either = some.len() > 1 && ways.iter().all(|(s, o)| match (s.difference(&all).count(), o.len()) { (1, 0) => true, (0, 1) => o.iter().all(|x| x.is_disjoint(&all)), _ => false });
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
            let (q, within) = match t { To::At(q) => (q.clone(), false), To::In(q) => (q.clone(), true), To::Unknown => return None };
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
    /// What else still borrows this column.
    fn still(&self, e: &Event<'_>, col: &str, not: usize) -> String {
        let Some(st) = self.after(e) else { return String::new() };
        let mut names: Vec<String> = vec![];
        for l in st.lent.get(col).into_iter().flatten().filter(|l| l.loan != not) {
            if self.loan(l.loan).is_some_and(|i| i.columns.iter().all(|c| self.is_ref(c)) || self.one_line(i) && self.issue_row(i) == e.row) { continue; }
            for h in self.holders(st, l.loan, col, self.behind(e)) { if !names.contains(&h) { names.push(h); } }
        }
        if names.is_empty() { String::new() } else { format!(" {} stays borrowed through {}.", self.shown(col), list(&names, "and")) }
    }
    /// What a holder borrows: the lenders of its loans. A reference made
    /// through another one counts for what that one points to.
    fn targets(&self, st: Option<&State>, name: &str) -> Vec<(PlaceId, String)> {
        let Some(st) = st else { return vec![] };
        let me = self.facts.columns.iter().find(|c| c.name == name).map(|c| &c.place);
        let root = name.split('.').next().unwrap_or(name);
        // (rustc keeps old loans in a holder's lifetime; only those that
        // still restrict their lender count.)
        let held: Vec<&LoanInfo> = st.holds.get(name).or_else(|| st.holds.get(root)).into_iter().flatten().filter_map(|&i| self.loan(i))
            .filter(|l| l.source == LoanSource::Borrow && self.copied(l).is_none() && st.lent.values().flatten().any(|x| x.loan == l.loan)).collect();
        let mine: Vec<&LoanInfo> = if name != root { held.iter().copied().filter(|l| me.is_some_and(|m| l.direct_holders.contains(m) || l.via_call.contains(m))).collect() } else { held.clone() };
        let mut out: Vec<(PlaceId, String)> = vec![];
        for l in &mine {
            if l.made_through.iter().any(|i| mine.iter().any(|m| m.loan == *i)) { continue; }
            let (Some(p), Some(at)) = (l.lender_place.clone(), l.issue) else { continue };
            if self.facts.column(&p).is_none() || out.iter().any(|(q, _)| *q == p) { continue; }
            let mut w = self.place(Some(&p), &l.lender, at);
            // A loop's variable points to one element of what the loop goes over.
            if me.is_some_and(|m| self.is_ref(m) && self.facts.iterators.iter().any(|i| (i.direct_items || i.slice_iter) && i.bindings.iter().any(|b| b.local == m.local && (b.loans.contains(&l.loan) || i.loans.contains(&l.loan))))) { w = format!("an element of {w}"); }
            out.push((self.exact(p), w));
        }
        out
    }
    /// The state the event starts from.
    pub fn before(&self, e: &Event<'_>) -> Option<&'a State> {
        let at = e.ev.occurrence.at;
        self.state_at(crate::facts::SegmentPoint::Before(at)).or_else(|| {
            let i = self.facts.rows.iter().position(|r| r.line == e.row)?;
            self.facts.rows[i].before.as_ref().or_else(|| self.facts.rows[..i].last().filter(|r| r.arms.is_empty()).map(|r| &r.after))
        })
    }
    /// A write through a reference: the variables it may change.
    pub fn written_through(&self, e: &Event<'_>) -> Option<(String, Vec<(PlaceId, String)>, &'static str)> {
        let (Fact::Init { .. }, Some(p)) = (&e.ev.fact, &e.ev.place) else { return None };
        let base = PlaceId::local(p.local);
        let deref = p.projection.iter().rposition(|s| *s == EndProjection::Deref)?;
        if !self.is_ref(&PlaceId { local: p.local, projection: p.projection[..p.projection.iter().position(|s| *s == EndProjection::Deref)?].to_vec() }) { return None; }
        let holder = PlaceId { local: p.local, projection: p.projection[..deref].to_vec() };
        if !self.is_ref(&holder) { return None; }
        let root = self.facts.bindings.locals.get(&base.local)?;
        let name = self.facts.column(&holder).map_or(root.as_str(), |c| c.name.as_str());
        let lenders = self.targets(self.before(e), name);
        let sure = self.aims(&holder, (e.ev.occurrence.at, None), e.row, &lenders);
        Some(match sure {
            Some((to, true)) => (self.shown(name), to, "inside"),
            Some((to, false)) => (self.shown(name), to, "exact"),
            None => (self.shown(name), lenders, "borrowed"),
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
    /// A shared reference that is passed on (`&*r`) is a copy of `r`.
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
        let me = self.shown(label);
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
                let same_line = self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref() == Some(p)
                    && i.row == e.row && i.order > e.order);
                let tail = if same_line || last { String::new() }
                    else if !p.projection.is_empty() { format!(" You can’t use {} as a whole after this.", self.root(p)) }
                    else { format!(" You can’t use {x} after this{}.", if self.refilled(e, p) { " until it gets a new value" } else { "" }) };
                format!("{goes}{tail}")
            }
            Fact::Copy { path, to, .. } => {
                // (`x += 1` reads and writes x: the write tells it.)
                if self.events.iter().any(|i| i.row == e.row && i.order > e.order && i.ev.place == e.ev.place && matches!(i.ev.fact, Fact::Init { reassign: true, .. })) { return None; }
                let x = self.place(place, path, at);
                match self.target(e, to) {
                    Some(t) if to != "<return>" => cap(&format!("{x} is copied {} {t}.", if call(to).is_some() { "into" } else { "to" })),
                    Some(_) if place.is_some_and(|p| self.is_ref(p)) => format!("{x} is copied to the caller, so what {x} points to stays borrowed while the result is used."),
                    Some(_) => format!("{x} is copied to the caller."),
                    None => format!("This only reads {x}."),
                }
            }
            Fact::Borrow { loan, .. } => self.borrow(e, *loan)?,
            Fact::BorrowEnd { loan, holder, why, .. } => {
                // The caller's own loan in a reference parameter: only its last use.
                if self.facts.loans.iter().any(|l| l.loan == *loan && l.source == LoanSource::Caller) {
                    return (why == "no further use" && self.is_var(holder) && self.shown(holder) == me).then(|| Said::Plain(format!("{}.", self.why(e, holder, why))));
                }
                let l = self.loan(*loan)?;
                if self.one_line(l) || self.copied(l).is_some() || why == "non-returning call" { return None; }
                let x = self.place(l.lender_place.as_ref(), &l.lender, l.issue?);
                let lender = l.lender_place.as_ref().and_then(|p| self.facts.column(p)).map_or("", |c| c.name.as_str());
                // (An unnamed step may hold it last: then the variable it came from.)
                let named = e.ev.loan_holders.iter().chain(&l.via_call).chain(&l.direct_holders).filter_map(|p| self.facts.column(p)).map(|c| c.name.clone()).next();
                let holder = if self.is_var(holder) || holder == "<iterator>" { holder } else { named.as_ref().unwrap_or(holder) };
                let used = |n: &str| self.events.iter().any(|u| u.row == e.row && matches!(u.ev.fact, Fact::Copy { .. } | Fact::Move { .. } | Fact::Borrow { .. })
                    && u.ev.place.as_ref().and_then(|p| self.facts.bindings.locals.get(&p.local)).is_some_and(|r| r == n.split('.').next().unwrap_or(n)));
                let last = if why == "no further use" && self.is_var(holder) && !used(holder) {
                    e.ev.loan_holders.iter().filter_map(|p| self.facts.column(p)).map(|c| c.name.clone()).find(|n| used(n) && self.is_var(n)) } else { None };
                let holder = last.as_ref().unwrap_or(holder);
                let because = if holder == "<iterator>" || self.loop_over(l, e) { "The loop is over".into() }
                    else if !self.is_var(holder) { String::new() }
                    else { self.why(e, holder, why) };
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
                return Some(Said::End { because, kind: adverb(l.kind), of: vec![x], still: if when == When::Some { String::new() } else { self.still(e, lender, *loan) }, when });
            }
            Fact::HoldEnd { holder, .. } => {
                if !self.is_var(holder) || self.shown(holder) != me || !column.iter().any(|c| self.is_ref(c)) { return None; }
                format!("{}.", self.why(e, holder, ""))
            }
            Fact::Repoint { .. } | Fact::Drop { at_reassign: true, .. } => return None,
            Fact::Drop { path, how, .. } => {
                let p = place?;
                let x = self.place(Some(p), path, at);
                let t = self.thing(p);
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
                        let boxed = self.ty(p).is_some_and(|t| t.is_box());
                        match gone {
                            Some(g) if boxed => format!("{x} goes out of scope. {} moved out before, so only the empty {} dropped.", list(&g, "and"), if g.iter().any(|w| w.starts_with("**")) { "Boxes are" } else { "Box is" }),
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
                format!("The temporary {} is dropped here.", if whole_noun(&t) { t.as_str() } else { "value" })
            }
        }))
    }

    /// Why a loan ends, as the reader sees it.
    fn why(&self, e: &Event<'_>, holder: &str, why: &str) -> String {
        let h = self.shown(holder);
        let root = |n: &str| n.split('.').next().unwrap_or(n).to_owned();
        let here = |f: &dyn Fn(&Event<'_>) -> bool| self.events.iter().any(|i| i.row == e.row && i.ev.occurrence.at == e.ev.occurrence.at && f(i));
        let local = self.facts.vars.iter().find(|v| v.name == root(holder)).map(|v| PlaceId::local(rustc_middle::mir::Local::from_usize(v.local)));
        if let Some(p) = &local {
            if !self.exists_at(p.local, e.ev) { return "Nothing uses it after this".into(); }
            // The borrowed place lies behind a reference that now points elsewhere.
            if let Fact::BorrowEnd { loan, .. } = &e.ev.fact {
                if let Some(q) = self.loan(*loan).and_then(|l| l.lender_place.as_ref()).filter(|q| q.projection.contains(&EndProjection::Deref) && q.local != p.local) {
                    if let Some(i) = self.events.iter().find(|i| i.ev.occurrence.at == e.ev.occurrence.at && matches!(i.ev.fact, Fact::Init { reassign: true, .. })
                        && i.ev.place.as_ref().is_some_and(|w| w != q && w.contains(q))) {
                        if let Fact::Init { path, .. } = &i.ev.fact { return format!("{} gets a new value", self.shown(path)); }
                    }
                }
            }
        }
        // (The new value brought this borrow: it ends because nobody reads it.)
        let brought = matches!(&e.ev.fact, Fact::BorrowEnd { loan, .. } if self.loan(*loan).is_some_and(|l| self.issue_row(l) == e.row
            && self.issue_point(l).is_some_and(|i| self.events.iter().any(|n| matches!(n.ev.fact, Fact::Init { reassign: true, .. }) && n.row == e.row
                && n.ev.place.as_ref().is_some_and(|p| l.direct_holders.contains(p)) && self.can_reach(i.0, n.ev.occurrence.at) && self.can_reach(n.ev.occurrence.at, e.ev.occurrence.at)))));
        if brought && !why.ends_with(" dropped") && !why.ends_with("out of scope") { return format!("The new value of {h} isn’t used"); }
        if why == "holder overwritten" || here(&|i| matches!(&i.ev.fact, Fact::Init { path, reassign: true, .. } if root(path) == root(holder))) {
            return format!("{h} gets a new value");
        }
        if why.ends_with(" dropped") {
            let replaced = here(&|i| matches!(i.ev.fact, Fact::Drop { at_reassign: true, .. }));
            // (Whether it still has one is only known when the program runs.)
            let unsure = here(&|i| matches!(i.ev.fact, Fact::Drop { how: DropHow::DropsIfInit, .. }));
            return match (replaced, unsure) {
                (true, true) => format!("If {h} still has its old value, that is dropped"),
                (true, _) => format!("The old value of {h} is dropped"),
                (_, true) => format!("If {h} still has its value, that is dropped"),
                _ => format!("{h} is dropped"),
            };
        }
        if why.ends_with("out of scope") { return format!("{h} goes out of scope"); }
        if local.is_some_and(|p| self.refilled(e, &p)) { format!("{h} isn’t used again with this value") } else { format!("{h} isn’t used after this") }
    }

    fn root(&self, p: &PlaceId) -> String {
        self.facts.bindings.locals.get(&p.local).map_or("it".into(), |n| self.shown(n))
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
            Some(FactDest::Place(p) | FactDest::ClosurePlace(p)) if self.is_var(to) => {
                let sites: Vec<_> = self.events.iter().filter(|i| matches!(i.ev.fact, Fact::Init { .. })
                    && i.ev.place.as_ref().is_some_and(|q| q.contains(p) || p.contains(q))).map(|i| (i.ev.occurrence.at, None)).collect();
                self.reaches_always(at, &sites).then(|| self.shown(to))
            }
            Some(FactDest::Return) => Some("the caller".into()),
            _ => None,
        }
    }
    /// "x moves to y." The flag: nothing about x is left to say.
    fn goes(&self, e: &Event<'_>, to: &str, x: &str) -> (String, bool) {
        if to == "<return>" { return (format!("{x} moves to the caller."), true); }
        let target = self.target(e, to);
        match (&e.ev.dest, target) {
            (Some(FactDest::ClosurePlace(_)), Some(t)) => (format!("{x} moves into the closure {t}."), false),
            (Some(FactDest::ClosureCall(_)), _) => (format!("{x} moves into the closure."), false),
            (Some(FactDest::Scrutinee(_)), _) => (format!("The match takes the value of {x}."), false),
            (Some(FactDest::Call(c)), Some(t)) => {
                if t.trim_matches(['(', ')']) == x { return (format!("{x} moves into this call."), false); }
                if self.drops_argument(*c) { return (format!("{x} moves into drop and is dropped here."), false); }
                (format!("{x} moves into {t}."), false)
            }
            (_, Some(t)) => (format!("{x} moves to {t}."), false),
            // A way on can skip the place it is meant for.
            _ => (format!("{x} moves out here, into a value that is being built."), false),
        }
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
    /// The variable that keeps the loan first.
    pub(super) fn keeper(&self, l: &LoanInfo) -> Option<&'a crate::facts::ColumnInfo> {
        let issue = self.events.iter().find(|e| matches!(e.ev.fact, Fact::Borrow { loan, .. } if loan == l.loan))?;
        let not = l.lender_place.as_ref().map(|p| p.local);
        let named = match &issue.ev.dest { Some(FactDest::Place(p) | FactDest::ClosurePlace(p)) => Some(p), _ => None };
        named.into_iter().chain(&l.via_call).chain(&l.direct_holders).chain(&l.holders)
            .filter(|p| Some(p.local) != not).find_map(|p| self.facts.column(p))
    }
    /// How long the borrow lasts, where one row ends it on every way.
    fn until(&self, l: &LoanInfo, h: &str, from: usize) -> String {
        let h = h.split('.').next().unwrap_or(h);
        let Some(row) = self.end_row(l.loan) else { return format!(" for as long as {h} uses it") };
        let Some(n) = self.line(row).filter(|_| row > from) else { return if row == from { String::new() } else { format!(" for as long as {h} uses it") } };
        let ends: BTreeSet<String> = self.events.iter().filter_map(|e| match &e.ev.fact {
            Fact::BorrowEnd { loan, holder, why, .. } if *loan == l.loan && self.is_var(holder) => Some(self.why(e, holder, why)),
            _ => None,
        }).collect();
        match ends.iter().next().filter(|_| ends.len() == 1) {
            Some(w) if w.ends_with("used after this") => format!(" until {}’s last use on L{n}", w.trim_end_matches(" isn’t used after this")),
            Some(w) if w.starts_with("The old value of ") => format!(" until {} gets a new value on L{n}", w.trim_start_matches("The old value of ").trim_end_matches(" is dropped")),
            Some(w) if w.starts_with("If ") => format!(" until L{n}"),
            Some(w) if w.ends_with(" is dropped") => format!(" until {w} on L{n}"),
            Some(w) if w.ends_with("a new value") => format!(" until {w} on L{n}"),
            _ => format!(" until L{n}"),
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
                if uses { if user(a.0.local) { return (reader, false); } carried.push(a.0.local); }
            }
            let at = self.body.terminator_loc(b);
            if let TerminatorKind::Call { args, destination, .. } = &self.body[b].terminator().kind {
                if args.iter().any(|a| has(&carried, &a.node)) {
                    let other = args.iter().any(|a| !has(&carried, &a.node) && a.node.ty(&self.body.local_decls, self.tcx).is_ref());
                    if reader.is_none() { reader = self.written_call(at); }
                    if other || user(destination.local) { return (reader, false); }
                    carried.push(destination.local);
                }
            }
            let [next] = crate::facts::graph::executable(self.body, b)[..] else { return (reader, false) };
            (b, i) = (next, 0);
        }
        (reader, false)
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
    fn borrow(&self, e: &Event<'_>, id: usize) -> Option<String> {
        let l = self.loan(id)?;
        let Fact::Borrow { holder, .. } = &e.ev.fact else { return None };
        let at = e.ev.occurrence.at;
        let returned = self.facts.returned_operand_loans.contains(&id) || matches!(e.ev.dest, Some(FactDest::Return));
        let site = match e.ev.dest { Some(FactDest::Call(c)) => c, _ => at };
        let (reader, inside) = self.follow(e, l);
        let by = self.callee(holder, site).or(reader);
        let keeper = match &e.ev.dest {
            Some(FactDest::Place(p)) if p.projection.last() == Some(&EndProjection::Deref) => Some(format!("*{}", self.root(p))),
            _ => self.keeper(l).map(|c| self.shown(&c.name)),
        };
        // The variable of one arm: the test borrows, and only a match hands it on.
        let part = self.keeper(l).map(|c| c.place.local).filter(|v| !self.exists_at(*v, e.ev));
        if let Some(r) = self.copied(l) {
            if (1..=self.body.arg_count).contains(&r.local.as_usize()) && self.handed_back(at, r.local) {
                let r = self.root(&r);
                return Some(format!("The caller gets back a reference that comes from {r}, so {r} stays borrowed while the result is used."));
            }
            let explicit = self.tcx.sess.source_map().span_to_snippet(self.body.source_info(at).span).is_ok_and(|s| s.starts_with("&*"));
            let r = self.place(Some(&r), self.facts.column(&r).map_or(l.lender.trim_start_matches('*'), |c| c.name.as_str()), at);
            return Some(match (returned, by, keeper) {
                (true, ..) => format!("{r} is copied to the caller."),
                (_, Some(f), _) => format!("{r} is copied into {f}."),
                (_, _, Some(h)) if explicit => format!("{h} borrows *{r} immutably."),
                (_, _, Some(h)) => format!("{r} is copied to {h}."),
                _ => format!("This line reads through {r}."),
            });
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
                if l.kind == FactBorrowKind::Shared { "an immutable" } else { "a mutable" }, x.trim_start_matches('*')));
        }
        if by.as_deref().map(|f| f.trim_matches(['(', ')'])) == Some(x.as_str()) { return Some(format!("This line calls {x}.")); }
        let col = l.lender_place.as_ref().and_then(|p| self.facts.column(p)).map_or("", |c| c.name.as_str());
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
            let sites: Vec<&Event<'_>> = self.events.iter().filter(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.contains(&c.place) || c.place.contains(q))
                && self.can_reach(at, i.ev.occurrence.at)).collect();
            !sites.is_empty() && sites.iter().all(|i| i.row > e.row || self.waits(i, c.place.local).is_some())
        });
        if let Some(c) = later {
            let h = self.root(&c.place);
            return Some(match by { Some(f) => cap(&format!("{f} borrows {x} {how} for the value that goes into {h}.")), None => format!("This line borrows {x} {how} for the value that goes into {h}.") });
        }
        // (Only the signature ties the result to several places.)
        if let (Some(f), Some(c)) = (&by, self.keeper(l)) {
            let tied = |o: &LoanInfo| !o.direct_holders.contains(&c.place) && o.via_call.contains(&c.place);
            let call = e.ev.dest.as_ref().and_then(|d| match d { FactDest::Call(c) => Some(*c), _ => None });
            let others = self.events.iter().filter(|o| matches!(o.ev.fact, Fact::Borrow { loan, .. } if self.loan(loan).is_some_and(tied)) && call.is_some()
                && matches!(o.ev.dest, Some(FactDest::Call(k)) if Some(k) == call)).count();
            let library = call.and_then(|k| match &self.body[k.block].terminator().kind { rustc_middle::mir::TerminatorKind::Call { func, .. } => func.const_fn_def(), _ => None })
                .is_some_and(|(d, _)| !d.is_local());
            if tied(l) && others > 1 && !library {
                let h = self.shown(&c.name);
                return Some(cap(&format!("{f} borrows {x} {how}. {h} may come from {x}, so this borrow goes on{}.", self.until(l, &h, e.row))));
            }
        }
        let lasts = |h: &str| { let u = self.until(l, h, e.row); let r = h.split('.').next().unwrap_or(h).to_owned();
            if u.contains("’s last use") && !u.contains(&format!(" until {r}’s")) { (String::new(), format!(" The borrow lasts{u}.")) } else { (u, String::new()) } };
        Some(match (by, keeper) {
            (f, Some(h)) if part.is_some() => {
                let f = f.unwrap_or_else(|| part.map_or("this line", |v| self.tested_by(v)).to_owned());
                cap(&format!("{f} borrows {x} {how}. If its pattern matches, {h} keeps this borrow."))
            }
            (Some(f), Some(h)) => {
                let (until, more) = lasts(&h);
                if until.is_empty() { cap(&format!("{f} borrows {x} {how} for {h}.{more}")) }
                else { cap(&format!("{f} borrows {x} {how}, and {h} keeps this borrow{until}.")) }
            }
            (None, Some(h)) => {
                let closure = matches!(e.ev.dest, Some(FactDest::ClosurePlace(_)));
                let (until, more) = lasts(&h);
                format!("{}{h} borrows {x} {how}{until}.{more}", if closure { "The closure " } else { "" })
            }
            (Some(f), None) if self.one_line(l) => format!("{}{}", cap(&format!("{f} borrows {x} {how}, only on this line.")), self.still(e, col, id)),
            (Some(f), None) => cap(&format!("{f} borrows {x} {how}.")),
            (None, None) if self.one_line(l) => format!("This line borrows {x} {how}.{}", self.still(e, col, id)),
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
        if !self.is_ref(p) { keeps = self.targets(self.after(e), self.facts.column(p).map_or(path, |c| c.name.as_str())); }
        let kept = if keeps.is_empty() { String::new() } else {
            match self.borrows(p, &keeps, self.behind(e), e.row) {
                Some((b, true)) => format!(" It {b}, so {} borrowed while {x} is used.", if keeps.len() == 1 { "that stays" } else { "they stay" }),
                Some((b, false)) => format!(" It {b}, so {} as borrowed while {x} is used.", if keeps.len() == 1 { "that counts" } else { "all of them count" }),
                None => String::new(),
            } };
        // The borrow on this row tells it on both columns.
        let borrows = self.events.iter().any(|b| b.row == e.row && matches!(&b.ev.fact, Fact::Borrow { loan, .. }
            if self.loan(*loan).is_some_and(|l| l.direct_holders.contains(p) || l.via_call.contains(p)) || b.ev.occurrence.at == at));
        if self.is_ref(p) && borrows && (reassign || from.starts_with('&')) { return None; }
        if reassign {
            if self.is_ref(p) {
                let lenders = self.targets(self.after(e), path);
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
                _ => match self.moved_on(p, at) {
                    Some(r) if r != e.row => format!("The old one moved out{}, so there is nothing to drop.", self.on(Some(r))),
                    _ => "It had no value left, so nothing is dropped.".into(),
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
                Some(_) if !f.is_empty() && self.called(f, at).is_some() => format!("{x} gets the {t} that {f} returns.{kept}"),
                _ => format!("{x} now {verb} {}.{kept}", if t == "value" { "a value".into() } else { article(&t) }),
            });
        }
        if let Some(w) = self.arrival(e, p, &x, &t) { return Some(format!("{w}{kept}")); }
        if t == "closure" {
            let caught: Vec<String> = self.facts.closure_capture_list.get(p).into_iter().flatten().map(|(n, how)|
                if how.contains("value") { format!("owns {}", self.shown(n)) } else if how.contains("mut") || how.contains("unique") { format!("borrows {} mutably", self.shown(n)) }
                else { format!("borrows {} immutably", self.shown(n)) }).collect();
            let runs = format!("Its body runs only when {x} is called.");
            return Some(if caught.is_empty() { format!("{x} now holds a closure. {runs}") } else { format!("{x} now holds a closure that {}. {runs}", list(&caught, "and")) });
        }
        if let Some(of) = p.projection.is_empty().then(|| self.made_by(p.local)).flatten() { return Some(format!("{x} gets the value of the {of}.{kept}")); }
        Some(format!("{x} now {verb} {}.{kept}", if t == "value" { "a value".into() } else { article(&t) }))
    }

    /// A call's result on its way into a larger value.
    pub fn delivered(&self, f: &str, c: &crate::facts::ColumnInfo) -> String {
        let (x, t) = (self.shown(&c.name), self.thing(&c.place));
        if self.is_copy(&c.place) { format!("{x} gets the {t} that {f} returns.") } else { format!("The {t} that {f} returns moves into {x}.") }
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
    fn contents_line(&self, st: &State, p: &PlaceId, col: &str, row: usize, spot: Spot) -> Option<Option<String>> {
        let x = self.shown(col);
        let init = st.state.get(col)?;
        if *init == Init::Departed { return None; }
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
            Told::One(Content::Has) if matches!(init, Init::Maybe | Init::Moved | Init::Unassigned) => Some(format!("You can’t use {x} here, because Rust also counts code that never runs.")),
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
                    .filter(|c| !q.iter().any(|(m, _)| m.contains(&c.place) || c.place.contains(m)) && st.lent.get(&c.name).is_none_or(Vec::is_empty)).map(|c| self.shown(&c.name)).collect();
                let rest = if left.is_empty() { String::new() } else { format!(" You can still use {}.", list(&left, "and")) };
                Some(format!("{} moved out, so you can’t use {x} as a whole.{rest}", up(&list(&self.parts(q, spot.0), "and"))))
            }
            Told::Split(cases) if cases.iter().any(|c| c.1 == Content::Has) => {
                let gone: Vec<String> = cases.iter().filter_map(|(c, v)| Some(format!("{} {}", words(v)?, c.clause()))).collect();
                let whole = if cases.iter().any(|c| matches!(c.1, Content::Parts(_))) { " as a whole" } else { "" };
                Some(format!("{}, so you can’t use {x}{whole} here.", list(&gone, "and")))
            }
            // (All paths have something missing, not the same.)
            _ => {
                let all = told.any();
                let whole = all.iter().all(|c| matches!(c, Content::Has | Content::Parts(_)));
                Some(if whole { format!("A part of {x} moved out on some of the ways here, so you can’t use {x} as a whole.") }
                    else if !all.iter().any(|c| matches!(c, Content::Has)) { format!("{x} has no value here, so you can’t use it.") }
                    else { format!("{x} has a value on only some of the ways here, so you can’t use it.") })
            }
        })
    }

    /// Who borrows a place, on every path here. `None`: nobody.
    fn borrowed_line(&self, st: &State, p: &PlaceId, col: &str, row: usize, spot: Spot) -> Option<Option<String>> {
        let x = self.shown(col);
        let lent: Vec<_> = st.lent.get(col).into_iter().flatten().filter(|l| self.loan(l.loan).is_some()).collect();
        let reference = self.is_ref(p);
        let strong: Vec<_> = lent.iter().filter(|l| l.kind.is_exclusive()).copied().collect();
        let mut use_ = if strong.is_empty() { lent } else { strong.clone() };
        if use_.is_empty() || reference && strong.is_empty() { return Some(None); }
        // Rust's own lifetimes say which variables keep a borrow; where their
        // values point says whether it is theirs.
        let root = |n: &str| n.split('.').next().unwrap_or(n).to_owned();
        let holders: Vec<&crate::facts::ColumnInfo> = st.holds.iter().filter(|(n, ids)| root(n) != root(col) && use_.iter().any(|l| ids.contains(&l.loan)))
            .filter_map(|(n, _)| self.facts.columns.iter().find(|c| c.name == *n))
            .filter(|c| !self.hidden(c.place.local) && self.exists(c.place.local, spot.0, spot.1.map(|b| b.start_location()))).collect();
        use_.retain(|l| self.loan(l.loan).is_some_and(|i| self.span(i).is_some() && i.lender_place.is_some()));
        let infos: Vec<&LoanInfo> = use_.iter().filter_map(|l| self.loan(l.loan)).collect();
        let spans: Vec<Span> = infos.iter().filter_map(|i| self.span(i)).collect();
        let lenders: Vec<PlaceId> = infos.iter().filter_map(|i| i.lender_place.clone().map(|p| self.exact(p))).collect();
        let told = self.held(&spans, &lenders, &holders.iter().map(|c| c.place.clone()).collect::<Vec<_>>(), spot, row)?;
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
                for i in to { mine.push(self.shown(&holders[*i].name)); }
                if to.is_empty() {
                    for i in tied {
                        let c = holders[*i];
                        if !live.iter().any(|l| lenders[*l] == *place && st.holds.get(&c.name).is_some_and(|ids| ids.contains(&infos[*l].loan))) { continue; }
                        sure &= !(self.targets(Some(st), &c.name).len() > 1 && self.ty(&c.place).is_some_and(|t| self.single(t)));
                        mine.push(self.shown(&c.name));
                    }
                }
                if mine.is_empty() {
                    for l in live.iter().filter(|l| lenders[**l] == *place) {
                        if self.looped(infos[*l]) { mine.push("the loop".into()); }
                        // Before its arms part, the match itself holds it.
                        else if let Some(k) = self.keeper(infos[*l]).filter(|k| !self.exists(k.place.local, spot.0, spot.1.map(|b| b.start_location()))) {
                            let t = self.tested_by(k.place.local);
                            if t != "this line" { mine.push(t.into()); }
                        } else if holders.is_empty() {
                            // (A variable there would have to hold it already.)
                            mine.extend(self.holders(st, infos[*l].loan, col, Some(spot)).into_iter().filter(|h| !self.facts.columns.iter().any(|c| self.shown(&c.name) == *h) && !self.facts.vars.iter().any(|v| self.shown(&v.name) == *h)));
                        }
                    }
                }
                for m in mine { if !names.contains(&m) { names.push(m); } }
            }
            (names, sure)
        };
        let mut what: Vec<String> = vec![];
        let mut ends = BTreeSet::new();
        for i in &live {
            let w = self.place(infos[*i].lender_place.as_ref(), &infos[*i].lender, infos[*i].issue?);
            if !what.contains(&w) { what.push(w); }
            ends.insert(self.end_row(infos[*i].loan).filter(|r| *r > row));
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
        let by = |names: &[String], word: &str| if names.is_empty() { String::new() } else { format!(" by {}", list(names, word)) };
        let limits = if strong {
            if whole || reference { format!("you can’t use {x}") } else { format!("you can’t use {} or {x} as a whole", list(&what, "or")) }
        } else if self.has_cell(p) { format!("you can’t move {x} or assign to it") }
            else if self.is_copy(p) { format!("you can read {x} but not change it") }
            else { format!("you can read {x} but not change or move it") };
        let mut names: Vec<String> = vec![];
        let mut sure = true;
        for v in told.any() { let (n, s) = who(v); sure &= s; for n in n { if !names.contains(&n) { names.push(n); } } }
        let every = told.any().iter().all(|v| !v.is_empty());
        let mut either = "";
        let first = match &told {
            Told::One(_) => format!("{subject} {} borrowed {how}{}.", if sure { are } else { "may be" }, by(&names, "and")),
            _ if every => format!("{subject} {} borrowed {how}{}.", if sure { are } else { "may be" }, by(&names, "or")),
            Told::Split(cases) if sure => {
                either = if cases.iter().any(|c| c.0.0.contains(" pass")) { ", on every pass" } else { ", either way" };
                cases.iter().filter(|c| !c.1.is_empty()).map(|(c, v)| format!("{}{subject} {are} borrowed {how}{}.", c.0, by(&who(v).0, "and"))).collect::<Vec<_>>().join(" ")
            }
            _ => format!("{subject} may still be borrowed {how}{}.", by(&names, "or")),
        };
        let keeps: Vec<String> = if names.is_empty() { holders.iter().filter(|c| !(1..=self.body.arg_count).contains(&c.place.local.as_usize())).map(|c| self.shown(&c.name)).collect() } else { names.clone() };
        let until = match (ends.len(), ends.first().copied().flatten().and_then(|r| self.line(r))) {
            (1, Some(n)) => format!("Until L{n}, "),
            _ if names == ["the loop"] => "Until the loop ends, ".into(),
            _ if keeps.is_empty() || keeps.iter().any(|w| w.starts_with("the ")) => String::new(),
            _ => format!("While {} is used, ", list(&keeps, "or")),
        };
        let limits = if until.is_empty() { format!("Y{} here", &limits[1..]) } else { limits };
        Some(Some(format!("{first} {until}{limits}{either}.")))
    }

    pub fn state(&self, st: &State, p: &PlaceId, col: &str, row: usize, spot: Option<Spot>) -> Option<String> {
        let x = self.shown(col);
        let t = self.thing(p);
        let mutable = self.body.local_decls[p.local].mutability.is_mut();
        if let Some(end) = self.let_ends(p.local).filter(|r| *r > row) {
            return self.line(end).map(|l| format!("{x} isn’t in scope until its let ends on L{l}."));
        }
        let spot = spot?;
        if let Some(s) = self.contents_line(st, p, col, row, spot)? { return Some(s); }
        if let Some(s) = self.borrowed_line(st, p, col, row, spot)? { return Some(s); }
        let reference = self.is_ref(p);
        if reference {
            let lenders: Vec<(PlaceId, String)> = self.targets(Some(st), col);
            let word = self.noun(p)?;
            if st.holds.get(col).is_none_or(Vec::is_empty) && !st.live_references.contains(col) && !st.read_references.contains(col) {
                return Some(format!("{x} isn’t used any more."));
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
        // (Only the borrows that still count here.)
        let mut keeps = vec![];
        if whole { keeps = self.targets(Some(st), col).into_iter().filter(|(q, _)| {
            self.lent(&self.lender_spans(q), spot, row).is_some_and(|t| t.any().into_iter().any(|x| *x))
        }).collect(); }
        if let Some((b, _)) = self.borrows(p, &keeps, Some(spot), row) { return Some(format!("{x} {verb} {what} that {b}.")); }
        // Its borrow is over: another use would have to keep it alive.
        if whole && !self.is_copy(p) && self.events.iter().any(|e| matches!(&e.ev.fact, Fact::BorrowEnd { holder, .. } if holder.split('.').next() == Some(col))
            && self.can_reach(e.ev.occurrence.at, spot.0) && !self.refilled(e, p)) && !self.needs_drop(p) { return Some(format!("{x} isn’t used any more.")); }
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
