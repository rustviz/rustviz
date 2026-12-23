//! What there is to say: finds out the parts of every sentence, for each kind
//! of event (`event`) and state (`state`), and hands them on as claims. The
//! words are in `claim`.
use super::*;
use super::claim::{Caller, By, Borrows, Catches, Claim, Drops, Held, How, Lacks, Rows, Limits, Name, Names, OldOne, Sure, Then, To as Goal, Until, While, Why};
use super::paths::Point;
use super::ways::{Content, Span, Spot, Told};
use super::points::To;
use crate::facts::marks::Shows;
use crate::facts::{table::Init, type_parts, DropHow, EndProjection, Fact, FactBorrowKind, FactDest, LentKind, LoanInfo, LoanSource};
use rustc_middle::ty::TyKind;
use std::collections::BTreeSet;

/// What is known of a piece of a line: what its mark says (its state's edge,
/// loans and reasons), and the facts' own sample there.
#[derive(Clone, Copy, Default)]
pub(super) struct Seen<'a> { pub state: Option<&'a State>, pub because: Option<&'a [crate::facts::marks::Because]>, pub shows: Option<Shows> }

/// What one event has to say. Loan ends stay in parts until the text is put
/// together: several with one cause are one sentence.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Said {
    Claims(Vec<Claim>),
    /// `still`: what borrows the place besides.
    End { why: Option<Why>, how: How, of: Vec<Name>, still: Vec<Claim>, when: When, line: Option<usize> },
}
impl From<Vec<Claim>> for Said { fn from(c: Vec<Claim>) -> Self { Said::Claims(c) } }
impl From<Claim> for Said { fn from(c: Claim) -> Self { Said::Claims(vec![c]) } }
impl Said {
    pub fn claims(self) -> Vec<Claim> {
        match self {
            Said::Claims(c) => c,
            // Only some of the ways here have this borrow.
            Said::End { why, of, still, when: When::Some, .. } => why.map(Claim::Happens).into_iter()
                .chain(if still.is_empty() { vec![Claim::NotBorrowedAfter { of }] } else { still }).collect(),
            Said::End { why, how, of, still, line, .. } => std::iter::once(Claim::BorrowEnds { why, how, of, line }).chain(still).collect(),
        }
    }
}

/// What happens to the variable that kept a borrow last, so that it ends.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Fate {
    /// Not read again. `anew`: it gets another value later.
    LastUse { anew: bool },
    /// This place in it gets a new value.
    NewValue(Name),
    /// The new value brought this borrow, and nobody reads it.
    NewUnused,
    /// `old`: at a new value. `unsure`: only if it still has one.
    Dropped { old: bool, unsure: bool },
    Scope,
    /// It exists only on other ways than this one.
    Elsewhere,
}

/// How long a borrow lasts, seen from the variable that gets it.
enum Lasting {
    Unsaid,
    Here(Until),
    /// Another variable has it at the end: a sentence of its own.
    Apart(Until, Vec<rustc_middle::mir::Local>),
    InCaller(Caller),
}
impl Lasting {
    /// What goes on in the sentence, and what is one of its own.
    fn split(self) -> (Option<Until>, Option<Claim>) {
        match self {
            Lasting::Unsaid => (None, None),
            Lasting::Here(u) => (Some(u), None),
            Lasting::Apart(u, _) => (None, Some(Claim::BorrowLasts(u))),
            Lasting::InCaller(caller) => (None, Some(Claim::GoesOnInCaller { caller })),
        }
    }
}

/// Whether an end ends a borrow on every way that comes to it, or only on some.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum When { Every, Some }

/// How the event's place lies to the column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Rel { Is, Part, Whole, Behind }

fn whole_noun(t: &str) -> bool { !matches!(t, "value" | "tuple" | "array" | "closure") }
/// A type's name, if it has one a reader would know.
fn known(noun: &str) -> Option<String> { (noun != "value").then(|| noun.to_owned()) }
fn call(name: &str) -> Option<&str> { name.strip_suffix("()").filter(|n| !n.starts_with('<')) }
/// The reference that a place lies behind.
fn how_holder(p: &PlaceId) -> Option<PlaceId> {
    let i = p.projection.iter().rposition(|s| *s == EndProjection::Deref)?;
    Some(PlaceId { local: p.local, projection: p.projection[..i].to_vec() })
}
fn how(k: FactBorrowKind) -> How { if k == FactBorrowKind::Shared { How::Shared } else { How::Mutable } }
fn names(of: &[(PlaceId, Name)]) -> Vec<Name> { of.iter().map(|t| t.1.clone()).collect() }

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
    fn place(&self, p: Option<&PlaceId>, written: &str, at: Location) -> Name {
        let Some(p) = p else { return self.shown(written).into() };
        // (Behind a reference without a name: the place it points to.)
        if !self.facts.bindings.locals.contains_key(&p.local) && self.facts.column(p).is_none() {
            if let Some(i) = p.projection.iter().position(|s| *s == EndProjection::Deref) {
                let front = PlaceId { local: p.local, projection: p.projection[..i].to_vec() };
                if let Some(Told::One(sets)) = self.points(&front, (at, None), 0) {
                    if let [To::At(q)] = &sets.iter().flatten().cloned().collect::<Vec<_>>()[..] {
                        let mut q = q.clone();
                        q.projection.extend(p.projection[i + 1..].iter().cloned());
                        if self.facts.bindings.locals.contains_key(&q.local) { return Name::of(&q, super::place::name(&self.exact_place(&q, at))); }
                    }
                }
            }
        }
        Name::of(p, super::place::name(&self.exact_place(p, at)))
    }
    /// A column's place with the name of its header.
    pub(super) fn column_as(&self, p: &PlaceId, label: &str) -> Name { Name::of(p, self.told_as(p.local, label)) }

    pub(super) fn noun(&self, p: &PlaceId) -> Option<String> {
        let ty = self.ty(p)?;
        Some(match ty.kind() {
            TyKind::Ref(_, to, m) => match to.kind() {
                TyKind::Str if m.is_not() => "&str".into(),
                _ if m.is_mut() => "mutable reference".into(),
                _ => "immutable reference".into(),
            },
            TyKind::Adt(d, _) => {
                self.adt_name(*d)
            }
            TyKind::Closure(..) => "closure".into(),
            TyKind::Array(..) => "array".into(),
            TyKind::Tuple(f) if !f.is_empty() => "tuple".into(),
            TyKind::Bool | TyKind::Char | TyKind::Int(_) | TyKind::Uint(_) | TyKind::Float(_) => ty.to_string(),
            _ => "value".into(),
        })
    }
    pub(super) fn adt_name(&self, d: rustc_middle::ty::AdtDef<'tcx>) -> String {
        let name = self.tcx.item_name(d.did()).to_string();
        // The program's own `String` must not read like the standard one.
        if d.did().is_local() && matches!(name.as_str(), "String" | "Vec" | "Option" | "Result" | "Box" | "Rc" | "Arc" | "Cell" | "RefCell" | "HashMap") { self.tcx.def_path_str(d.did()) } else { name }
    }
    pub(super) fn needs_drop(&self, p: &PlaceId) -> bool {
        self.ty(p).is_some_and(|t| t.needs_drop(self.tcx, self.body.typing_env(self.tcx)))
    }
    fn generic(&self, p: &PlaceId) -> bool {
        self.ty(p).is_some_and(|t| matches!(t.kind(), TyKind::Param(_) | TyKind::Alias(..)))
    }
    /// The types of a struct's or an enum's fields.
    fn fields(&self, d: rustc_middle::ty::AdtDef<'tcx>, args: rustc_middle::ty::GenericArgsRef<'tcx>) -> Vec<rustc_middle::ty::Ty<'tcx>> {
        d.all_fields().map(|f| self.tcx.erase_and_anonymize_regions(type_parts::field_ty(self.tcx, self.body, f, args))).collect()
    }
    /// The type is known to have a cell inside. (A type parameter isn't.)
    fn has_cell(&self, p: &PlaceId) -> bool {
        self.cell(p) && self.ty(p).is_some_and(|t| type_parts::find(t, |t, parts| {
            match t.kind() {
                TyKind::Adt(d, _) if d.is_unsafe_cell() => return Some(true),
                TyKind::Adt(d, args) if !d.is_box() && !d.is_phantom_data() => parts.extend(self.fields(*d, args)),
                TyKind::Tuple(f) => parts.extend(f.iter()),
                TyKind::Array(t, _) => parts.push(*t),
                TyKind::Closure(_, args) => parts.extend(args.as_closure().upvar_tys()),
                _ => {}
            }
            None
        }))
    }
    /// The reference a place lies behind, and whether it is mutable.
    fn through(&self, p: &PlaceId) -> Option<(Name, bool)> {
        let mut mutable = true;
        let mut name = None;
        for (i, s) in p.projection.iter().enumerate().filter(|(_, s)| **s == EndProjection::Deref) {
            let _ = s;
            let r = PlaceId { local: p.local, projection: p.projection[..i].to_vec() };
            let Some(m) = self.ty(&r)?.ref_mutability() else { continue };
            mutable &= m.is_mut();
            name = Some(self.facts.column(&r).map_or_else(|| self.root(p), |c| self.column_as(&r, &c.name)));
        }
        Some((name?, mutable))
    }
    /// `Rc` and `Arc`: a clone shares the value.
    fn shares(&self, p: &PlaceId) -> bool {
        self.ty(p).and_then(|t| t.ty_adt_def()).is_some_and(|d| [rustc_span::sym::Rc, rustc_span::sym::Arc].iter().any(|s| self.tcx.is_diagnostic_item(*s, d.did())))
    }
    /// "The String inside Ok moves to n." The value of a plain assignment, by
    /// what rustc does with its operand.
    fn arrival(&self, e: &Event<'_>, p: &PlaceId, x: &Name, t: &str) -> Option<Vec<Claim>> {
        use rustc_middle::mir::{Operand, Rvalue, StatementKind};
        let at = e.ev.occurrence.at;
        let st = self.body[at.block].statements.get(at.statement_index)?;
        let StatementKind::Assign(a) = &st.kind else { return None };
        let Rvalue::Use(op) = &a.1 else { return None };
        let (moves, q) = match op { Operand::Move(q) => (true, PlaceId::new(self.tcx, *q)), Operand::Copy(q) => (false, PlaceId::new(self.tcx, *q)), _ => return None };
        let copied = !moves || self.is_copy(p);
        let to = x.clone();
        if let Some(inside) = self.unwrapped(e.ev, &q) { return Some(vec![Claim::Arrives { noun: known(t), inside: inside.to_owned(), copied, to }]); }
        if self.hidden(q.local) { return Some(vec![Claim::Gets { what: to, from: Name::of(&q, super::place::name(&self.exact_place(&q, at))) }]); }
        let named = self.facts.bindings.locals.get(&q.local);
        // A `for` loop hands out its next element.
        if named.is_none() && self.facts.iterators.iter().any(|i| i.bindings.iter().any(|b| b.local == p.local)) {
            let of = if self.is_ref(p) { self.targets(p, self.behind(e), e.row) } else { vec![] };
            return Some(vec![match of.iter().filter(|(q, _)| self.can_have_inside(q, p).1 || self.is_element(p, q) || self.ty(q).and_then(|t| t.peel_refs().ty_adt_def()).is_some_and(|d| d.did().is_local())).find_map(|(_, w)| w.strip_prefix("an element of ")) {
                Some(w) => Claim::NextElement { what: to, of: w.trim_start_matches("an element of ").to_owned() },
                _ if !copied && self.needs_drop(p) => Claim::NextMoves { noun: t.to_owned(), to },
                _ => Claim::GetsNext { what: to, noun: known(t) },
            }]);
        }
        if named.is_none() && self.is_copy(p) && q.projection.last() == Some(&EndProjection::Deref) {
            // `let first = v[0]`: what indexing gave a reference to.
            let front = PlaceId { local: q.local, projection: q.projection[..q.projection.len() - 1].to_vec() };
            if let Some(Told::One(sets)) = self.points(&front, (at, None), e.row) {
                if let [To::In(v)] = &sets.iter().flatten().cloned().collect::<Vec<_>>()[..] {
                    if self.facts.bindings.locals.contains_key(&v.local) { return Some(vec![Claim::CopiedFromInside { of: self.place(Some(v), "", at), to }]); }
                }
            }
        }
        if named.is_none() {
            // Out of a value without a name: `Some(top) = stack.pop()`.
            let i = q.projection.iter().rposition(|s| matches!(s, EndProjection::Downcast(_)))?;
            let EndProjection::Downcast(v) = q.projection[i] else { return None };
            let of = self.ty(&PlaceId { local: q.local, projection: q.projection[..i].to_vec() })?;
            let name = of.ty_adt_def()?.variants().get(rustc_abi::VariantIdx::from_usize(v))?.name;
            return Some(vec![Claim::Arrives { noun: known(t), inside: name.to_string(), copied, to }]);
        }
        let label = self.facts.column(&q).filter(|c| c.place == q).map(|c| c.name.clone()).or_else(|| {
            self.events_of(q.local).find(|m| m.ev.place.as_ref() == Some(&q)).and_then(|m| match &m.ev.fact { Fact::Move { path, .. } | Fact::Copy { path, .. } => Some(path.clone()), _ => None })
        })?;
        let y = self.place(Some(&q), &label, at);
        let goes = Claim::Goes { what: y, to, copied };
        Some(if !copied && self.needs_drop(p) { vec![goes, Claim::OwnsNow { who: x.clone(), noun: Some(t.to_owned()) }] } else { vec![goes] })
    }
    /// The place a plain assignment takes its value from.
    fn assigned_from(&self, at: Location) -> Option<PlaceId> {
        use rustc_middle::mir::{Operand, Rvalue, StatementKind};
        let st = self.body[at.block].statements.get(at.statement_index)?;
        let StatementKind::Assign(a) = &st.kind else { return None };
        let Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) = &a.1 else { return None };
        Some(PlaceId::new(self.tcx, *p))
    }
    pub(super) fn is_copy(&self, p: &PlaceId) -> bool {
        self.ty(p).is_some_and(|t| self.tcx.type_is_copy_modulo_regions(self.body.typing_env(self.tcx), t))
    }
    /// Its content can change behind an immutable reference (`Cell`, `RefCell`).
    pub(super) fn cell(&self, p: &PlaceId) -> bool {
        !self.ty(p).is_some_and(|t| type_parts::is_freeze(self.tcx, self.body, t))
    }
    pub(super) fn is_ref(&self, p: &PlaceId) -> bool { self.ty(p).is_some_and(|t| t.is_ref()) }
    fn thing(&self, p: &PlaceId) -> String {
        match self.noun(p) { Some(n) if n != "value" => n, _ => "value".into() }
    }

    // ---- loans -------------------------------------------------------

    pub fn loan(&self, id: usize) -> Option<&'a LoanInfo> {
        self.known_loan(id)
    }
    /// The one row where every way ends the loan.
    fn end_row(&self, id: usize) -> Option<usize> {
        let rows: BTreeSet<usize> = self.ends_of(id).map(|e| e.row).collect();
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
    fn var(&self, v: rustc_middle::mir::Local) -> Name { self.root(&PlaceId::local(v)) }
    pub(super) fn issue_point(&self, l: &LoanInfo) -> Option<Point> {
        self.borrow_of(l.loan).map(|e| self.point(e.ev)).or(l.issue.map(|i| (i, None)))
    }
    pub(super) fn end_points(&self, id: usize) -> Vec<Point> {
        self.ends_of(id).map(|e| self.point(e.ev)).collect()
    }
    fn span(&self, l: &LoanInfo) -> Option<Span> { Some(Span { made: self.issue_point(l)?, ends: self.end_points(l.loan) }) }
    /// The loans of the same place and kind that end with this one.
    fn ending(&self, l: &LoanInfo, e: &Event<'_>) -> Vec<Span> {
        let by = |e: &Event<'_>| match &e.ev.fact { Fact::BorrowEnd { holder, .. } => holder.split('.').next().unwrap_or(holder).to_owned(), _ => String::new() };
        // (Another borrow of this very line is another end.)
        let with = |id: usize| self.ends_of(id).any(|o| self.point(o.ev) == self.point(e.ev) && by(o) == by(e));
        self.facts.loans.iter().filter(|o| o.loan == l.loan || o.source == l.source && o.kind == l.kind && o.lender_place.is_some() && o.lender_place == l.lender_place)
            .filter_map(|o| self.span(o).filter(|_| o.loan == l.loan || with(o.loan))).collect()
    }
    /// All loans of a place.
    fn lender_spans(&self, q: &PlaceId) -> Vec<Span> {
        self.loans_from(Some(q.local)).filter(|l| l.lender_place.clone().map(|p| self.exact(p)).as_ref() == Some(q) && self.loan(l.loan).is_some()).filter_map(|l| self.span(l)).collect()
    }
    /// Another loan of this place goes on behind this event, on some path.
    fn others_left(&self, l: &LoanInfo, e: &Event<'_>) -> bool {
        let of: Vec<Span> = self.loans_from(l.lender_place.as_ref().map(|p| p.local)).filter(|o| o.lender_place.is_some() && o.lender_place == l.lender_place && self.loan(o.loan).is_some()).filter_map(|o| self.span(o)).collect();
        self.behind(e).and_then(|s| self.lent(&of, s, e.row)).is_none_or(|t| t.any().into_iter().any(|x| *x))
    }
    /// "borrows a", "borrows c and either a or b", "may borrow a": what a
    /// value points to, on every path here.
    fn borrows(&self, holder: &PlaceId, of: &[(PlaceId, Name)], spot: Option<Spot>, row: usize) -> Option<Borrows> {
        if of.is_empty() { return None; }
        let spans: Vec<Vec<Span>> = of.iter().map(|(q, _)| self.lender_spans(q)).collect();
        let told = self.points_lent(holder, &spans, spot?, row)?;
        let hit = |i: usize, t: &To| matches!(t, To::At(q) | To::In(q) | To::Via(q) if q.contains(&of[i].0) || of[i].0.contains(q));
        // Per path: the loans that are there and that its references can come
        // from. All of them stay borrowed, wherever it points.
        let ways: Vec<BTreeSet<usize>> = told.any().into_iter().map(|(lent, sets)| lent.iter().copied()
            .filter(|i| sets.iter().any(|s| s.iter().any(|t| hit(*i, t) || matches!(t, To::Unknown | To::Tied)) || !s.iter().all(|t| *t == To::Literal) && !s.iter().any(|t| (0..of.len()).any(|j| hit(j, t))))).collect()).collect();
        let all: BTreeSet<usize> = (0..of.len()).filter(|i| ways.iter().all(|w| w.contains(i))).collect();
        let some: BTreeSet<usize> = ways.iter().flatten().copied().filter(|i| !all.contains(i)).collect();
        let one = some.len() > 1 && ways.iter().all(|w| w.difference(&all).count() == 1);
        let names = |v: &BTreeSet<usize>| v.iter().map(|i| of[*i].1.clone()).collect::<Vec<_>>();
        // (`if c { Some((&a, &b)) } else { None }`: both of them, or neither.)
        let together = some.len() > 1 && ways.iter().all(|w| w.is_disjoint(&some) || w.is_superset(&some));
        (!all.is_empty() || !some.is_empty()).then(|| Borrows { sure: names(&all), open: names(&some), one, together })
    }
    /// The reference is a call's result, and its signature ties it to several
    /// of these: on every path here one of them.
    fn one_of(&self, p: &PlaceId, of: &[(PlaceId, Name)], spot: Spot, row: usize) -> Option<Vec<Name>> {
        let told = self.points(p, spot, row)?;
        let mut from: Vec<Name> = vec![];
        for s in told.any().into_iter().flatten() {
            if s.len() < 2 { return None; }
            for t in s {
                let To::Via(q) = t else { return None };
                let n = &of.iter().find(|(o, _)| q.contains(o) || o.contains(q))?.1;
                if !from.contains(n) { from.push(n.clone()); }
            }
        }
        (from.len() > 1).then_some(from)
    }
    /// Who gets what this body returns.
    pub(super) fn caller(&self) -> Caller {
        if self.facts.kind != crate::facts::BodyKind::Closure { return Caller::OfFunction; }
        // (`words.iter().map(|w| …)`: map calls it.)
        let Some(own) = self.facts.def_id.as_local().map(|d| self.tcx.local_def_id_to_hir_id(d)) else { return Caller::OfClosure };
        match self.tcx.parent_hir_node(own) {
            rustc_hir::Node::Expr(e) => match e.kind {
                rustc_hir::ExprKind::MethodCall(seg, _, args, _) if args.iter().position(|a| a.hir_id == own).is_some_and(|i| self.calls_argument(self.tcx.typeck(own.owner.def_id).type_dependent_def_id(e.hir_id), i + 1)) => Caller::Function(self.function(seg.ident.as_str())),
                rustc_hir::ExprKind::Call(f, args) if !f.span.from_expansion() && args.iter().position(|a| a.hir_id == own).is_some_and(|i| self.calls_argument(match f.kind { rustc_hir::ExprKind::Path(q) => self.tcx.typeck(own.owner.def_id).qpath_res(&q, f.hir_id).opt_def_id(), _ => None }, i)) => self.tcx.sess.source_map().span_to_snippet(f.span).ok().filter(|s| s.len() <= 40 && !s.contains(['\n', '('])).map_or(Caller::OfClosure, |s| Caller::Function(self.function(&s))),
                _ => Caller::OfClosure,
            },
            _ => Caller::OfClosure,
        }
    }
    /// The function's signature lets it call this argument (`F: FnMut(T)`), and
    /// it can't keep it for later: it isn't part of what it returns (`Map<I, F>`),
    /// nor may it outlive the call (`F: 'static`, a new thread's).
    fn calls_argument(&self, f: Option<rustc_hir::def_id::DefId>, i: usize) -> bool {
        let Some(f) = f.filter(|f| self.tcx.def_kind(*f).is_fn_like()) else { return false };
        let sig = self.tcx.fn_sig(f).instantiate_identity().skip_binder();
        let Some(of) = sig.inputs().get(i).copied() else { return false };
        let predicates = self.tcx.predicates_of(f).instantiate_identity(self.tcx).predicates;
        if sig.output().walk().any(|g| g == of.into()) || predicates.iter().any(|p| matches!(p.skip_normalization().kind().skip_binder(), rustc_middle::ty::ClauseKind::TypeOutlives(o) if o.0 == of)) { return false; }
        predicates.iter().any(|p| p.as_trait_clause().is_some_and(|t| t.self_ty().skip_binder() == of && self.tcx.fn_trait_kind_from_def_id(t.def_id()).is_some()))
    }
    /// A function's name, told apart from a variable of that name.
    pub(super) fn function(&self, f: &str) -> String {
        let base = |n: &str| n.trim_end_matches(|c: char| ('₀'..='₉').contains(&c) || c == '\u{e000}').to_owned();
        if self.declared.keys().any(|l| self.facts.bindings.locals.get(l).is_some_and(|n| base(n) == f)) { format!("{f}()") } else { f.to_owned() }
    }
    /// What stays borrowed when a borrow through this variable goes on in the
    /// caller: a reference isn't what it points to.
    fn behind_it(&self, root: &Name, p: &PlaceId) -> Name {
        let v = PlaceId::local(p.local);
        if self.is_ref(&v) { Name { text: format!("what {root} points to"), place: Some(PlaceId { local: p.local, projection: vec![EndProjection::Deref] }) } }
            else if self.has_lifetime(&v) { Name { text: format!("what {root} borrows"), place: Some(v) } } else { root.clone() }
    }
    /// Where a reference points: "to a or b", "into v". Nothing if some way
    /// here gave it a value nobody can name.
    fn aims(&self, p: &PlaceId, spot: Spot, row: usize, lenders: &[(PlaceId, Name)]) -> Option<(Vec<(PlaceId, Name)>, bool)> {
        let told = self.points(p, spot, row)?;
        let mut out = vec![];
        let mut inside = false;
        let own = { let mut q = p.clone(); q.projection.push(EndProjection::Deref); q };
        for t in told.any().into_iter().flatten().flatten() {
            let (q, within) = match t { To::At(q) => (q.clone(), false), To::In(q) => (q.clone(), true), To::Unknown | To::Tied | To::Via(_) | To::Literal => return None };
            if q == own { return None; }
            // (What a library call hands out: only what its lifetime names.)
            if within && !lenders.iter().any(|(l, _)| l.local == q.local) { return None; }
            // (One lifetime can stand for several: what has no such part isn't meant.)
            let (can, exact) = if within { self.can_have_inside(&q, p) } else { (true, false) };
            if !can { continue; }
            let near = |l: &&LoanInfo| l.lender_place.as_ref().is_some_and(|p| *p == q || p.projection.len() == q.projection.len() && p.local == q.local
                && p.projection.iter().zip(&q.projection).all(|(a, b)| a == b || matches!((a, b), (EndProjection::Index(_), EndProjection::ConstantIndex { .. }))));
            let made = self.loans_from(Some(q.local)).find(near);
            let label = self.facts.column(&q).map(|c| c.name.clone()).or_else(|| made.map(|l| l.lender.clone()))?;
            let w = self.place(Some(&q), &label, made.and_then(|l| l.issue).unwrap_or(spot.0));
            inside |= within && !exact;
            if !out.iter().any(|(_, o)| *o == w) { out.push((q, w)); }
        }
        // (Several places in one variable: somewhere in it.)
        let mut root: BTreeMap<rustc_middle::mir::Local, usize> = BTreeMap::new();
        for (q, _) in &out { *root.entry(q.local).or_default() += 1; }
        let many = |q: &PlaceId| root[&q.local] > 2 || root[&q.local] > 1 && out.iter().any(|(o, _)| o.local == q.local && o.projection.len() > 4);
        if out.iter().any(|(q, _)| many(q)) {
            let many: Vec<bool> = out.iter().map(|(q, _)| many(q)).collect();
            let mut few: Vec<(PlaceId, Name)> = vec![];
            for ((q, w), many) in out.into_iter().zip(many) {
                let (q, w) = if many { (PlaceId::local(q.local), self.behind_name(q.local)) } else { (q, w) };
                if !few.iter().any(|f| f.1 == w) { few.push((q, w)); }
            }
            return Some((few, true));
        }
        (!out.is_empty()).then_some((out, inside))
    }
    /// The variable, or what it points to: where the parts of a list are.
    fn behind_name(&self, l: rustc_middle::mir::Local) -> Name {
        let p = PlaceId::local(l);
        let n = self.root(&p);
        if self.is_ref(&p) { Name { text: format!("*{n}"), place: Some(PlaceId { local: l, projection: vec![EndProjection::Deref] }) } } else { n }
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
        let to = e.ev.occurrence.successor.map(|s| s.block).or_else(|| self.executable(at.block).first().copied())?;
        Some((at, Some(to)))
    }
    /// The rows of a closure's own code, if this loan is its capture.
    fn captured_in(&self, l: &LoanInfo) -> Option<(usize, usize)> {
        use crate::row_space::RowOf;
        let e = self.borrow_of(l.loan)?;
        let span = self.body.source_info(l.issue?).span;
        let closure = matches!(e.ev.dest, Some(FactDest::ClosurePlace(_) | FactDest::ClosureCall(_)))
            || self.tcx.sess.source_map().span_to_snippet(span).is_ok_and(|s| s.starts_with('|') || s.starts_with("move |"));
        closure.then(|| (self.tcx.row_of(span.source_callsite()).0, self.tcx.end_row_of(span.source_callsite()).0))
    }
    /// What else still borrows this column behind the event.
    fn still(&self, e: &Event<'_>, l: &LoanInfo) -> Vec<Claim> {
        // (Behind all this row still does: `h.r = f(&s)` can end the old one.)
        let end = self.points.get(&e.row).into_iter().flatten().filter(|l| self.goes_on(self.point(e.ev), **l, &[]) && !self.goes_on((**l, None), e.ev.occurrence.at, &[])).last().and_then(|l| self.next_of((*l, None)).first().map(|l| (*l, None)));
        let (Some(p), Some(spot)) = (&l.lender_place, end.or(self.behind(e))) else { return vec![] };
        let (mut names, mut perhaps): (Vec<Name>, Vec<Name>) = (vec![], vec![]);
        for o in self.loans_from(Some(p.local)).filter(|o| o.loan != l.loan && self.loan(o.loan).is_some() && o.lender_place.as_ref().is_some_and(|q| p.contains(q) || q.contains(p))) {
            // (A two-phase borrow counts from its call on.)
            let Some(mut s) = self.span(o) else { continue };
            if let Some(at) = self.facts.activation_sites.get(&o.loan) { s.made = (*at, None); }
            // (Whoever gets it only later on this row doesn't have it yet.)
            let now = self.behind(e).map(|s| self.named_keepers(o.loan, s)).unwrap_or_default();
            if self.named_keepers(o.loan, spot).is_disjoint(&now) { continue; }
            let Some(told) = self.lent(&[s], spot, e.row) else { continue };
            let names = match told { Told::One(true) => &mut names, Told::One(false) => continue, _ => &mut perhaps };
            for v in self.named_keepers(o.loan, spot).intersection(&now).copied().collect::<Vec<_>>() { let n = self.var(v); if v != p.local && !names.contains(&n) && self.declared_before(v, e) { names.push(n); } }
        }
        let sure = !names.is_empty();
        let through = if sure { names } else { perhaps };
        if through.is_empty() { vec![] } else { vec![Claim::StaysBorrowed { what: self.root(p), through, sure }] }
    }
    /// The variable has a value when this event happens.
    fn declared_before(&self, v: rustc_middle::mir::Local, e: &Event<'_>) -> bool {
        matches!(self.content(&PlaceId::local(v), (self.point(e.ev).0, None), e.row), Some(Told::One(Content::Has | Content::Parts(_)) | Told::Split(_) | Told::Mixed(_)))
    }
    /// What a value borrows here: the lenders of the loans that its
    /// variable keeps alive. A reference made through another one counts
    /// for what that one points to.
    fn targets(&self, p: &PlaceId, spot: Option<Spot>, row: usize) -> Vec<(PlaceId, Name)> {
        let Some(spot) = spot else { return vec![] };
        let kept = self.kept_by(p.local, spot);
        let mine: Vec<&LoanInfo> = self.facts.loans.iter().filter(|l| kept.contains(&l.loan) && l.source == LoanSource::Borrow && self.copied(l).is_none())
            .filter(|l| self.span(l).and_then(|s| self.lent(&[s], spot, row)).is_some_and(|t| t.any().into_iter().any(|x| *x))).collect();
        // (A field: only what its own references can point to, and not what
        // surely belongs to another part.)
        let whole = if p.projection.is_empty() { None } else { self.points(&PlaceId::local(p.local), spot, row) };
        let sets = if p.projection.is_empty() { None } else { self.points(p, spot, row) };
        let mut out: Vec<(PlaceId, Name)> = vec![];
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
            if self.is_ref(p) && self.facts.iterators.iter().any(|i| (i.direct_items || i.slice_iter) && i.bindings.iter().any(|b| b.local == p.local && (b.loans.contains(&l.loan) || i.loans.contains(&l.loan)))) && self.can_have_inside(&q, p).0 {
                w.text = format!("an element of {w}");
            }
            out.push((q, w));
        }
        out
    }
    /// A write through a reference: the variables it may change.
    pub fn written_through(&self, e: &Event<'_>) -> Option<(Name, Vec<(PlaceId, Name)>, &'static str)> {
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
        let gone: Vec<Point> = self.mentions(p.local).iter().map(|b| (*b, &self.body[*b])).flat_map(|(b, d)| d.statements.iter().enumerate()
            .filter(|(_, s)| matches!(s.kind, rustc_middle::mir::StatementKind::StorageDead(l) | rustc_middle::mir::StatementKind::StorageLive(l) if l == p.local))
            .map(move |(i, _)| (Location { block: b, statement_index: i }, None))).collect();
        self.events_of(p.local).any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.occurrence.at != e.ev.occurrence.at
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
    /// A reference as the source writes it: `word`, `*word`.
    fn in_code(&self, r: &PlaceId) -> Name {
        let stars = r.projection.iter().rev().take_while(|s| **s == EndProjection::Deref).count();
        let front = PlaceId { local: r.local, projection: r.projection[..r.projection.len() - stars].to_vec() };
        Name::of(r, format!("{}{}", "*".repeat(stars), self.named(&front, rustc_middle::mir::START_BLOCK.start_location())))
    }
    /// The function's name, if the source shows it at this call.
    fn called<'n>(&self, name: &'n str, at: Location) -> Option<&'n str> {
        use rustc_middle::mir::{CallSource, TerminatorKind};
        // (rustc knows a written call from an operator's.)
        if self.body.stmt_at(at).right().is_some_and(|t| matches!(&t.kind, TerminatorKind::Call { call_source, .. } if *call_source != CallSource::Normal)) { return None; }
        let span = self.body.source_info(at).span.source_callsite();
        let text = self.tcx.sess.source_map().span_to_snippet(span).unwrap_or_default();
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        text.match_indices(name).any(|(i, _)| !word(text[..i].chars().next_back()) && !word(text[i + name.len()..].chars().next())).then_some(name)
    }
    /// On every way here the place got a variant without fields last (`None`):
    /// written, or left by `take` or `replace`.
    fn bare_before(&self, p: &PlaceId, at: Location) -> bool {
        use rustc_middle::mir::{AggregateKind, Operand, Rvalue, StatementKind, TerminatorKind};
        let bare = |v: &Rvalue<'tcx>| matches!(v, Rvalue::Aggregate(k, ops) if ops.is_empty() && matches!(**k, AggregateKind::Adt(d, ..) if self.tcx.adt_def(d).is_enum()));
        let mut seen = BTreeSet::new();
        let mut work = vec![(at.block, at.statement_index)];
        let mut found = false;
        while let Some((b, before)) = work.pop() {
            let mut told = None;
            for (i, s) in self.body[b].statements.iter().enumerate().take(before).rev() {
                let StatementKind::Assign(a) = &s.kind else { continue };
                let to = PlaceId::new(self.tcx, a.0);
                if to == *p { told = Some(bare(&a.1)); break; }
                if to.contains(p) || p.contains(&to) { told = Some(false); break; }
                if let Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Mut { .. }, of) = &a.1 {
                    let of = PlaceId::new(self.tcx, *of);
                    if of != *p { if of.contains(p) || p.contains(&of) { told = Some(false); break; } continue; }
                    // (The call it goes to, at the end of this block.)
                    let mut carried = vec![a.0.local];
                    for s in &self.body[b].statements[i + 1..] {
                        if let StatementKind::Assign(a) = &s.kind { if matches!(&a.1, Rvalue::Ref(_, _, q) | Rvalue::Use(Operand::Move(q) | Operand::Copy(q)) if carried.contains(&q.local)) { carried.push(a.0.local); } }
                    }
                    let TerminatorKind::Call { func, args, .. } = &self.body[b].terminator().kind else { told = Some(false); break };
                    let mine = args.first().and_then(|a| a.node.place()).is_some_and(|q| carried.contains(&q.local));
                    let name = func.const_fn_def().map(|(d, _)| (self.tcx.item_name(d), d.is_local()));
                    told = Some(mine && match name {
                        Some((n, false)) if n.as_str() == "take" => self.ty(p).and_then(|t| t.ty_adt_def()).is_some_and(|d| self.tcx.is_diagnostic_item(rustc_span::sym::Option, d.did())),
                        Some((n, false)) if n.as_str() == "replace" => args.get(1).and_then(|a| a.node.place()).is_some_and(|q| self.body[b].statements.iter().any(|s| matches!(&s.kind, StatementKind::Assign(a) if a.0 == q && bare(&a.1)))),
                        _ => false,
                    });
                    break;
                }
            }
            match told {
                Some(true) => { found = true; continue; }
                Some(false) => return false,
                None => {}
            }
            let preds = self.preds(b);
            if preds.is_empty() { return false; }
            for q in preds {
                // (`None => slot = …`: the test has just found the variant without fields.)
                if self.tested_bare(p, q, b) { found = true; continue; }
                if seen.insert(q) { work.push((q, self.body[q].statements.len())); }
            }
        }
        found
    }
    /// On this edge a test has found that the place holds a variant without fields.
    fn tested_bare(&self, p: &PlaceId, from: rustc_middle::mir::BasicBlock, to: rustc_middle::mir::BasicBlock) -> bool {
        use rustc_middle::mir::{Rvalue, StatementKind, TerminatorKind};
        let TerminatorKind::SwitchInt { discr, targets } = &self.body[from].terminator().kind else { return false };
        let Some(d) = discr.place().and_then(|d| d.as_local()) else { return false };
        let assigned = |v: rustc_middle::mir::Local| self.body.basic_blocks.iter().filter(|d| !d.is_cleanup).flat_map(|d| &d.statements).filter_map(|s| match &s.kind { StatementKind::Assign(a) if a.0.as_local() == Some(v) => Some(&a.1), _ => None }).collect::<Vec<_>>();
        let [Rvalue::Discriminant(of)] = assigned(d)[..] else { return false };
        let mut q = PlaceId::new(self.tcx, *of);
        // (`match &mut self.weapon`: through the match's own reference.)
        if q.projection == [EndProjection::Deref] && !self.facts.bindings.locals.contains_key(&q.local) {
            let [Rvalue::Ref(_, _, r)] = assigned(q.local)[..] else { return false };
            q = PlaceId::new(self.tcx, *r);
        }
        if q != *p { return false; }
        let Some(def) = self.ty(p).and_then(|t| t.ty_adt_def()).filter(|d| d.is_enum()) else { return false };
        let named: Vec<u128> = targets.iter().filter(|(_, b)| *b == to).map(|(v, _)| v).collect();
        let mut here = def.discriminants(self.tcx).filter(|(_, x)| named.contains(&x.val) || targets.otherwise() == to && !targets.iter().any(|(v, _)| v == x.val)).peekable();
        here.peek().is_some() && here.all(|(v, _)| def.variant(v).fields.is_empty())
    }
    /// A replacement drop that belongs to this write.
    fn replaced(&self, e: &Event<'_>) -> Option<DropHow> {
        let p = e.ev.place.as_ref()?;
        self.events_in(e.row).iter().find_map(|d| match d.ev.fact {
            Fact::Drop { how, at_reassign: true, .. } if d.row == e.row && d.ev.place.as_ref() == Some(p) => Some(how),
            _ => None,
        })
    }

    /// The sentence for one event on one column, or nothing if another
    /// event's sentence already says it.
    pub fn event(&self, e: &Event<'_>, column: &[PlaceId], label: &str, rel: Rel) -> Option<Said> {
        let at = e.ev.occurrence.at;
        let place = e.ev.place.as_ref();
        let me = place.and_then(|p| column.iter().find(|c| c.local == p.local)).map_or_else(|| self.shown(label).into(), |c| Name::of(c, self.told_as(c.local, label)));
        if rel == Rel::Whole { return self.with_whole(e, column.first()?, &me); }
        Some(Said::Claims(match &e.ev.fact {
            Fact::Init { path, from, reassign, .. } => match self.waits(e, place?.local) {
                Some((arm, line)) => vec![Claim::WaitsForLet { arm, to: self.root(place?), line }],
                None => self.gets(e, place?, path, from, *reassign)?,
            },
            // (What `?` unwraps is told where it arrives.)
            Fact::Move { .. } | Fact::Copy { .. } if place.is_some_and(|q| self.unwrapped(e.ev, q).is_some()) => return None,
            Fact::Move { path, to, .. } => {
                let p = place?;
                let x = self.place(Some(p), path, at);
                if std::env::var_os("RV3_ACCOUNT_WHY").is_some() { eprintln!("ACCOUNT move {p:?} {path} as {x:?}"); }
                let to = self.goes(e, to, &x);
                // (Nothing about x is left to say.)
                let last = matches!(to, Goal::Caller(_) | Goal::ClosureForCaller(_) | Goal::ValueForCaller(_));
                // The same statement gives it a new value (`x = f(x)`).
                let same_line = self.events_in(e.row).iter().any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q == p || q.contains(p))
                    && i.row == e.row && i.order > e.order);
                let mut out = self.moves(x.clone(), to);
                if !same_line && !last && self.facts.bindings.locals.contains_key(&p.local) {
                    let whole = !p.projection.is_empty();
                    out.push(Claim::CantUseAfter { what: if whole { self.root(p) } else { x }, whole, until_new: !whole && self.refilled(e, p) });
                }
                out
            }
            Fact::Copy { path, to, .. } => {
                // (`x += 1` reads and writes x: the write tells it.)
                if self.events_in(e.row).iter().any(|i| i.row == e.row && i.order > e.order && i.ev.place == e.ev.place && matches!(i.ev.fact, Fact::Init { reassign: true, .. })) { return None; }
                let what = self.place(place, path, at);
                if let into @ (Goal::Closure(_) | Goal::ClosureFor(_) | Goal::ClosureForCaller(_)) = self.goes(e, to, &what) { return Some(Claim::CopiedIntoClosure { what, to: into }.into()); }
                if self.target(e, to).is_some_and(|t| t.text == "the indexing") || self.wrap(at).as_deref() == Some("range") && self.next_call(at).is_some_and(|c| self.indexes(c)) { return Some(Claim::Indexes { what }.into()); }
                vec![match self.target(e, to) {
                    // (Into a tuple, struct or variant that the call gets: not into the call.)
                    Some(_) if to != "<return>" && self.into_call(at).is_some() && self.wrapped(at) => Claim::CopiedIntoNew { what, noun: None },
                    Some(t) if to != "<return>" => Claim::CopiedTo { what, to: t, into: call(to).is_some() || self.into_call(at).is_some() },
                    Some(_) if place.is_some_and(|p| self.is_ref(p)) => Claim::CopiedToCallerBorrowed { caller: self.caller(), what },
                    Some(_) => Claim::CopiedToCaller { caller: self.caller(), what, into: self.wrapped(at) },
                    None if self.body[at.block].statements.get(at.statement_index).is_some_and(|s| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if matches!(a.1, rustc_middle::mir::Rvalue::Aggregate(..)))) || self.wrapped(at) => Claim::CopiedIntoNew { what, noun: self.wrap(at) },
                    None if self.events_in(e.row).iter().any(|i| i.row == e.row && matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place == e.ev.place) => Claim::Reads { what, only: false, also: true },
                    None => Claim::Reads { what, only: true, also: false },
                }]
            }
            Fact::Borrow { loan, .. } => self.borrow_on(e, *loan, e.row)?,
            Fact::BorrowEnd { loan, holder, why, .. } => {
                // The caller's own loan in a reference parameter: only its last use.
                if self.facts.loans.iter().any(|l| l.loan == *loan && l.source == LoanSource::Caller) {
                    let v = column.first()?.local;
                    return (why == "no further use" && self.is_var(holder) && self.shown(holder) == me.text && !self.read_again(v, self.behind(e)?)).then(|| Claim::NotUsedAfter { what: me }.into());
                }
                let l = self.loan(*loan)?;
                // (Only the function's part of it ends: the caller has it.)
                if self.in_the_caller(*loan) && self.gives_back() { return None; }
                if self.one_line(l) || self.copied(l).is_some() || why == "non-returning call" { return None; }
                let x = self.place(l.lender_place.as_ref(), &l.lender, l.issue?);
                if self.outlived(e, l) || self.into_a_panic(e) { return None; }
                // (The iterator of a `for` loop has it as well: only leaving the loop ends it.)
                let left = self.loop_has(&[l.loan], (self.point(e.ev).0, None)) && !self.exhausted(e.ev);
                let mut why = match self.ending_by(e, l) {
                    _ if left && self.loop_over(l, e) => Some(Why::LoopOver),
                    Some((v, f)) => Some(self.why(v, &f)),
                    None => self.loop_over(l, e).then_some(Why::LoopOver),
                };
                // (Two had it to the end: neither alone is the reason.)
                if let Some(Why::LastUse { .. }) = &why {
                    let end = self.point(e.ev);
                    // (Who still has it where this row begins, and isn't read behind it.)
                    let start = self.points.get(&e.row).into_iter().flatten().filter(|p| **p != end.0 && self.goes_on((**p, None), end.0, &[])).copied().collect::<Vec<_>>();
                    let start = start.iter().copied().find(|p| start.iter().all(|o| o == p || self.goes_on((*p, None), *o, &[])));
                    let both: Vec<Name> = start.map(|p| self.named_keepers(l.loan, (p, None))).into_iter().flatten().filter(|v| self.read_on(*v, e.row) && !self.next_of(end).into_iter().any(|s| self.read_again(*v, (s, None)))).map(|v| self.var(v)).collect();
                    if both.len() > 1 { why = Some(Why::NoneUsed { of: both }); }
                }
                let when = match self.lent(&self.ending(l, e), (self.point(e.ev).0, None), e.row) {
                    Some(Told::One(true)) | None => When::Every,
                    Some(Told::One(false)) => return None,
                    Some(Told::Split(_) | Told::Mixed(_)) => When::Some,
                };
                // (Through a reference rustc keeps no borrow: nothing to say of a way without it.)
                if when != When::Every && !self.is_tracked(l.loan) { return None; }
                if when == When::Some && self.others_left(l, e) { return why.map(|w| Claim::Happens(w).into()); }
                // (On another way through here it goes on: right behind this point, or into a loop's next pass.)
                let goes_on = || {
                    let row: Vec<Location> = self.points.get(&e.row).into_iter().flatten().copied().collect();
                    let mut behind: Vec<Spot> = self.next_of(self.point(e.ev)).into_iter().map(|n| (n, None)).collect();
                    behind.extend(self.backs().iter().filter(|(b, _)| row.iter().any(|q| self.slips(*q, self.body.terminator_loc(*b), &[]))).map(|(_, head)| (head.start_location(), None)));
                    self.facts.loans.iter().filter(|o| o.lender_place.is_some() && o.lender_place == l.lender_place).any(|o| behind.iter().any(|s| self.in_force(o.loan, *s)))
                };
                if when == When::Some && self.is_tracked(l.loan) && !self.in_force(l.loan, (self.point(e.ev).0, None)) { return None; }
                if when == When::Some && goes_on() { return Some(Claim::MayEnd { how: how(l.kind), of: vec![x] }.into()); }
                return Some(Said::End { why, how: how(l.kind), of: vec![x], still: if when == When::Some { vec![] } else { self.still(e, l) }, when, line: self.decided_above(e.ev, e.row).and_then(|r| self.line(r)) });
            }
            Fact::HoldEnd { holder, .. } => {
                if !self.is_var(holder) || self.shown(holder) != me.text || !column.iter().any(|c| self.is_ref(c)) { return None; }
                let v = column.first()?.local;
                // (Only if it's true on every way on from here.)
                if self.next_of(self.point(e.ev)).into_iter().any(|l| self.read_again(v, (l, None))) { return None; }
                vec![Claim::Happens(self.why(v, &Fate::LastUse { anew: self.refilled(e, &PlaceId::local(v)) }))]
            }
            Fact::Repoint { .. } | Fact::Drop { at_reassign: true, .. } => return None,
            Fact::Drop { path, how, .. } => {
                let p = place?;
                let x = self.place(Some(p), path, at);
                let t = self.thing(p);
                // What it finds, on each way; and rustc's own word where the
                // value never had anything to drop.
                use crate::facts::left::ToDrop;
                let ends = |drops: Drops| Claim::OutOfScope { what: x.clone(), drops };
                let out = |rest: Claim| vec![ends(Drops::Nothing), rest];
                let told = self.to_drop(p, at, e.ev.occurrence.exit, e.row);
                if std::env::var_os("RV3_ACCOUNT_WHY").is_some() { eprintln!("ACCOUNT drop {p:?} {path} {how:?} at {at:?} exit {:?}: {told:?}", e.ev.occurrence.exit); }
                let any: Vec<(ToDrop, bool)> = told.as_ref().map(|t| t.any().into_iter().copied().collect()).unwrap_or_default();
                // (Too many ways to follow them all: then nothing is said for certain.)
                if told.is_none() && *how == DropHow::DropsRest { return Some(out(Claim::LeftDroppedIfAny).into()); }
                let how = match told {
                    _ if *how == DropHow::NothingToDrop => &DropHow::NothingToDrop,
                    // (Nothing of it moved: a variant without content is dropped like any other.)
                    Some(_) if any.iter().all(|w| !w.1) => if any.iter().all(|w| w.0 == ToDrop::Nothing) { &DropHow::NothingToDrop } else { &DropHow::Drops },
                    Some(Told::One((ToDrop::Nothing, _))) => &DropHow::NothingToDrop,
                    Some(Told::One((ToDrop::Rest | ToDrop::Perhaps, _))) => &DropHow::DropsRest,
                    Some(Told::One((ToDrop::Whole, _))) => &DropHow::Drops,
                    // (Ways have met: what may be left of it.)
                    Some(Told::Split(_) | Told::Mixed(_)) => {
                        let has = |d: ToDrop| any.iter().any(|w| w.0 == d);
                        let rest = if !has(ToDrop::Rest) && !has(ToDrop::Perhaps) { Claim::DroppedIfThere } else if has(ToDrop::Nothing) || has(ToDrop::Perhaps) { Claim::LeftDroppedIfAny } else { Claim::LeftDropped };
                        return Some(out(rest).into());
                    }
                    None => how,
                };
                match how {
                    DropHow::Drops if self.generic(p) => vec![ends(Drops::Nothing), Claim::DroppedIfNeeded],
                    DropHow::Drops if !whole_noun(&t) => vec![ends(Drops::Value)],
                    DropHow::Drops => vec![ends(Drops::Noun(t))],
                    DropHow::DropsIfInit => vec![ends(Drops::Nothing), Claim::DroppedIfThere],
                    DropHow::DropsRest => {
                        match self.gone(p, at) {
                            Some(moved) => vec![ends(Drops::Nothing), Claim::MovedBefore { moved }, Claim::RestDropped { of: x.clone() }],
                            None => vec![ends(Drops::Nothing), Claim::LeftDropped],
                        }
                    }
                    DropHow::NothingToDrop => vec![ends(Drops::Nothing), match self.moved_on(p, at) {
                        Some(r) => Claim::ItMovedOut { line: self.line(r), nothing_dropped: true },
                        None => match self.gone(p, at) { Some(moved) if !moved.is_empty() => Claim::MovedBefore { moved }, _ => Claim::NothingLeft },
                    }],
                }
            }
            // (A call that never comes back ends no scope: nothing of it is dropped here.)
            Fact::ScopeEnd { .. } if matches!(self.body[at.block].terminator().kind, rustc_middle::mir::TerminatorKind::Call { target: None, .. }) && at == self.body.terminator_loc(at.block) => return None,
            Fact::ScopeEnd { path, .. } => {
                let p = place?;
                let what = self.place(Some(p), path, at);
                // An early way out before the variable got its value.
                let given = self.events_of(p.local).any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.local == p.local) && self.before_next_pass(i.ev.occurrence.at, Self::site(e.ev)));
                if !given && p.local.as_usize() > self.body.arg_count { return e.ev.occurrence.exit.is_some().then(|| Claim::NeverGetsValue { what }.into()); }
                let moved = self.moved_on(p, at).filter(|_| !self.is_copy(p)).map(|r| Claim::ItMovedOut { line: self.line(r), nothing_dropped: false });
                std::iter::once(Claim::OutOfScope { what, drops: Drops::Nothing }).chain(moved).collect()
            }
            Fact::TempDrop { place, .. } => {
                use crate::facts::left::ToDrop;
                let t = self.thing(place);
                let noun = if whole_noun(&t) || t == "tuple" { t } else { "value".into() };
                let left = self.to_drop(place, at, e.ev.occurrence.exit, e.row).map(|t| t.any().into_iter().map(|w| w.0).collect::<Vec<_>>()).unwrap_or_default();
                let rest = left.iter().any(|w| matches!(w, ToDrop::Rest | ToDrop::Perhaps));
                match self.made(place.local, self.point(e.ev).0, e.row) {
                    _ if left == [ToDrop::Nothing] => vec![Claim::TemporaryEmpty { noun }],
                    Some(Told::Split(c)) => vec![Claim::TemporaryDropped { noun, rest, when: Some(c.into_iter().find(|c| c.1)?.0) }],
                    Some(Told::Mixed(_)) => vec![Claim::TemporaryMaybe { noun }],
                    _ if left.contains(&ToDrop::Nothing) => vec![Claim::TemporaryLeft { noun }],
                    _ => vec![Claim::TemporaryDropped { noun, rest, when: None }],
                }
            }
        }))
    }

    /// Only on the way of a failed assert, or of another call that never
    /// returns, although the function does.
    fn into_a_panic(&self, e: &Event<'_>) -> bool {
        let (at, to) = self.point(e.ev);
        self.no_way_back(to.map_or(at, |b| b.start_location())) && !self.no_way_back(Location::START)
    }

    /// The end of a borrow, if it ends on every way here.
    pub(super) fn plain_end(&self, e: &Event<'_>, l: &LoanInfo) -> Option<Claim> {
        // (On the way into a panic everything ends: no news about the borrow.)
        if self.into_a_panic(e) { return None; }
        if !matches!(self.lent(&self.ending(l, e), (self.point(e.ev).0, None), e.row), None | Some(Told::One(true))) { return None; }
        let why = self.ending_by(e, l).map(|(v, f)| self.why(v, &f)).or_else(|| self.loop_over(l, e).then_some(Why::LoopOver));
        Some(Claim::BorrowEnds { why, how: how(l.kind), of: vec![self.place(l.lender_place.as_ref(), &l.lender, l.issue?)], line: None })
    }

    /// The variable that kept this borrow last, and what happens to it: the
    /// reason for the end. Nothing if the ways here differ or no variable did.
    fn ending_by(&self, e: &Event<'_>, l: &LoanInfo) -> Option<(rustc_middle::mir::Local, Fate)> {
        let mut last = self.last_keepers(e, l.loan, &self.span(l)?)?;
        // (Nobody ever read the variable it went to.)
        if last.is_empty() {
            let v = self.given_to(l)?.local;
            let read = self.events_in(self.issue_row(l)).iter().filter(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.row == self.issue_row(l) && i.ev.place.as_ref().is_some_and(|p| p.local == v))
                .any(|i| self.next_of(self.point(i.ev)).into_iter().any(|s| self.read_again(v, (s, None))));
            if read { return None; }
            last.insert(v);
        }
        // Several at once: the one this row does something with.
        let here: Vec<&Event<'_>> = self.events_in(e.row).iter().chain(self.events_at(e.ev.occurrence.at)).collect();
        let v = *last.iter().find(|v| here.iter().any(|i| i.ev.place.as_ref().is_some_and(|p| p.local == **v) && !matches!(i.ev.fact, Fact::BorrowEnd { .. } | Fact::HoldEnd { .. }))).or(last.first())?;
        Some((v, self.fate(v, e, Some(l))?))
    }
    /// These ends of one loan have one reason.
    pub(super) fn same_end(&self, all: &[&Event<'_>]) -> bool {
        let why = |e: &Event<'_>| match e.ev.fact { Fact::BorrowEnd { loan, .. } => self.loan(loan).and_then(|l| self.ending_by(e, l)), _ => None };
        let first = why(all[0]);
        first.is_some() && all.iter().all(|e| why(e) == first)
    }
    fn fate(&self, v: rustc_middle::mir::Local, e: &Event<'_>, l: Option<&LoanInfo>) -> Option<Fate> {
        if !self.exists_at(v, e.ev) { return Some(Fate::Elsewhere); }
        let at = e.ev.occurrence.at;
        let same = |f: &dyn Fn(&Event<'_>) -> bool| self.events_at(at).find(|i| f(i));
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
        let brought = l.and_then(|l| self.issue_point(l)).is_some_and(|i| self.events_in(e.row).iter().any(|n| matches!(n.ev.fact, Fact::Init { reassign: true, .. }) && n.row == e.row && n.ev.place.as_ref().is_some_and(own)
            && self.goes_on(i, n.ev.occurrence.at, &[]) && (n.ev.occurrence.at == at || self.goes_on(self.point(n.ev), at, &[i])) && self.row_of_point(i) == Some(e.row)));
        let used = || l.and_then(|l| self.issue_point(l)).is_some_and(|i| self.touches(v, |reads, _| reads.iter().any(|r| self.goes_on(i, *r, &[]) && (*r == at || self.goes_on((*r, None), at, &[i])))));
        if brought && !used() && !self.next_of(self.point(e.ev)).into_iter().any(|l| self.read_again(v, (l, None))) { return Some(Fate::NewUnused); }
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
        let gone = self.events_in(e.row).iter().any(|i| matches!(i.ev.fact, Fact::ScopeEnd { .. }) && i.row == e.row && i.ev.place.as_ref().is_some_and(|p| p.local == q.local))
            || matches!(self.body[at.block].statements.get(at.statement_index).map(|s| &s.kind), Some(rustc_middle::mir::StatementKind::StorageDead(l)) if *l == q.local);
        gone && self.named_keepers(l.loan, (at, None)).iter().any(|v| *v != q.local && self.next_of(self.point(e.ev)).into_iter().any(|s| self.read_again(*v, (s, None))))
    }
    fn row_of_point(&self, p: Point) -> Option<usize> { self.events_on(p).next().map(|e| e.row) }
    fn why(&self, v: rustc_middle::mir::Local, f: &Fate) -> Why {
        let h = self.var(v);
        match f {
            Fate::LastUse { anew } => Why::LastUse { of: h, anew: *anew },
            Fate::NewValue(p) => Why::NewValue { of: p.clone() },
            Fate::NewUnused => Why::NewUnused { of: h },
            Fate::Dropped { old, unsure } => Why::Dropped { what: h, old: *old, unsure: *unsure },
            Fate::Scope => Why::OutOfScope { what: h },
            Fate::Elsewhere => Why::Nobody,
        }
    }

    /// A variable's own name, told apart from others of that name (`s₂`).
    pub(super) fn column_name(&self, l: rustc_middle::mir::Local) -> Option<&'a str> {
        self.facts.vars.iter().find(|v| v.local == l.as_usize()).map(|v| v.name.as_str()).or_else(|| self.facts.bindings.locals.get(&l).map(String::as_str))
    }
    /// A column's name for this variable: two of one name can share a column.
    pub(super) fn told_as(&self, l: rustc_middle::mir::Local, column: &str) -> String {
        if let Some(name) = self.memo.told.borrow().get(&l).and_then(|m| m.get(column)) { return name.clone(); }
        let name = self.name_of(l, column);
        self.memo.told.borrow_mut().entry(l).or_default().insert(column.to_owned(), name.clone());
        name
    }
    fn name_of(&self, l: rustc_middle::mir::Local, column: &str) -> String {
        let base = |n: &str| n.trim_end_matches(|c: char| ('₀'..='₉').contains(&c) || c == '\u{e000}').to_owned();
        let (Some(own), Some(at)) = (self.facts.bindings.locals.get(&l).map(|n| base(n)), self.declared_on(l)) else { return self.shown(column) };
        let twins: Vec<_> = self.declared.keys().filter(|o| **o != l && self.facts.bindings.locals.get(*o).is_some_and(|n| base(n) == own)).filter_map(|o| self.declared_on(*o)).collect();
        if twins.is_empty() { return self.shown(column); }
        let Some(line) = self.line(at) else { return self.shown(column) };
        let rest = column.find(['.', '[']).map_or("", |i| &column[i..]);
        // (`*b`: what the Box or the reference is to, not itself.)
        let own = format!("{}{own}", &column[..column.len() - column.trim_start_matches('*').len()]);
        if !twins.contains(&at) { return format!("{own}{rest} from L{line}"); }
        // Several on one line: which of them, in the order they stand there.
        let place = |l: &rustc_middle::mir::Local| self.declared.get(l).map(|id| self.tcx.hir_span(*id).lo());
        let before = self.declared.keys().filter(|o| **o != l && self.declared_on(**o) == Some(at) && self.facts.bindings.locals.get(*o).is_some_and(|n| base(n) == own) && place(o) < place(&l)).count();
        let which = ["first", "second", "third", "fourth"].get(before).copied().unwrap_or("last");
        if rest.is_empty() { format!("the {which} {own} from L{line}") } else { format!("{own}{rest} of the {which} {own} from L{line}") }
    }
    pub(super) fn declared_on(&self, l: rustc_middle::mir::Local) -> Option<usize> {
        use crate::row_space::RowOf;
        self.declared.get(&l).map(|id| self.tcx.row_of(self.tcx.hir_span(*id)).0)
    }
    pub(super) fn root(&self, p: &PlaceId) -> Name {
        Name::of(&PlaceId::local(p.local), self.column_name(p.local).map_or("it".into(), |n| self.told_as(p.local, n)))
    }
    /// The parts of `p` that moved out on every way here.
    fn gone(&self, p: &PlaceId, at: Location) -> Option<Vec<Name>> {
        match self.content(p, (at, None), 0)? { Told::One(Content::Parts(q)) => Some(self.parts(&q, at)), _ => None }
    }
    /// The lines on which a part of it can have moved out before this point.
    fn left_on(&self, p: &PlaceId, at: Location) -> Vec<usize> {
        self.events.iter().filter(|e| matches!(e.ev.fact, Fact::Move { .. }) && e.ev.place.as_ref().is_some_and(|q| p.contains(q) && q != p) && self.can_reach(e.ev.occurrence.at, at)).filter_map(|e| self.line(e.row)).collect::<BTreeSet<_>>().into_iter().collect()
    }
    fn parts(&self, q: &BTreeSet<(PlaceId, String)>, at: Location) -> Vec<Name> {
        let mut out: Vec<(Name, usize)> = vec![];
        for (q, path) in q { let w = self.place(Some(q), path, at); match out.iter_mut().find(|o| o.0 == w) { Some(o) => o.1 += 1, None => out.push((w, 1)) } }
        // (Parts without names of their own: how many of them.)
        out.into_iter().map(|(w, n)| match w.strip_prefix("one of the ").filter(|_| n > 1).map(|r| format!("{n} of the {r}")) { Some(text) => Name { text, place: w.place }, None => w }).collect()
    }

    /// A field's column where the whole value is acted on.
    fn with_whole(&self, e: &Event<'_>, c: &PlaceId, me: &Name) -> Option<Said> {
        let p = e.ev.place.as_ref()?;
        let at = e.ev.occurrence.at;
        let whole = self.facts.column(p).filter(|_| !p.projection.is_empty()).map_or_else(|| self.root(p), |c| self.column_as(p, &c.name));
        let what = me.clone();
        let behind = (p.projection.len()..c.projection.len()).any(|i| c.projection[i] == EndProjection::Deref && self.is_ref(&PlaceId { local: c.local, projection: c.projection[..i].to_vec() }));
        if behind {
            return match &e.ev.fact {
                Fact::Init { .. } if self.waits(e, p.local).is_none() => Some(Claim::BelongsTo { what, whole: Some(whole) }.into()),
                Fact::ScopeEnd { .. } => Some(Said::Claims(vec![Claim::OnlyThisEnds { what: whole }, Claim::BelongsTo { what, whole: None }])),
                _ => None,
            };
        }
        // (An early way out before it has a value.)
        if matches!(e.ev.fact, Fact::Drop { .. } | Fact::ScopeEnd { .. }) && matches!(self.content(c, (at, None), e.row), Some(Told::One(Content::Empty))) { return None; }
        Some(Said::Claims(match &e.ev.fact {
            Fact::Init { .. } if self.waits(e, p.local).is_some() => return self.event(e, std::slice::from_ref(p), self.facts.column(p).map_or("", |c| &c.name), Rel::Is),
            Fact::Init { reassign, from, .. } => vec![match self.assigned_from(at).filter(|q| self.is_var(from) && self.facts.bindings.locals.contains_key(&q.local)) {
                Some(q) => Claim::GoesAlong { whole, from: self.column_as(&q, from), copied: self.is_copy(&q), what },
                None => Claim::GetsAsPart { what, new: *reassign, whole },
            }],
            Fact::Move { to, .. } => { let to = self.goes(e, to, &whole); let mut out = self.moves(whole, to); out.push(Claim::GoesWithIt { what }); out }
            Fact::Borrow { .. } | Fact::BorrowEnd { .. } => return self.event(e, std::slice::from_ref(p), self.facts.column(p).map_or("", |c| &c.name), Rel::Is),
            Fact::Drop { at_reassign: false, how, .. } => match self.moved_on(c, at) {
                Some(r) => vec![Claim::OutOfScope { what: whole, drops: Drops::Nothing }, Claim::PartMovedBefore { what, line: self.line(r) }],
                None if matches!(how, DropHow::Drops | DropHow::DropsRest | DropHow::DropsIfInit) && self.needs_drop(c) && self.to_drop(c, at, e.ev.occurrence.exit, e.row).is_none_or(|t| t.any().iter().any(|w| w.0 != crate::facts::left::ToDrop::Whole && w.1)) => {
                    use crate::facts::left::ToDrop;
                    let (t, told) = (self.thing(c), self.to_drop(c, at, e.ev.occurrence.exit, e.row));
                    let rest = match told {
                        Some(t) if t.any().iter().all(|w| w.0 != ToDrop::Rest && w.0 != ToDrop::Perhaps) => Claim::DroppedIfThere,
                        _ => Claim::LeftDroppedIfAny,
                    };
                    vec![Claim::PartOutOfScope { what, whole }, rest]
                }
                None if matches!(how, DropHow::Drops) && self.needs_drop(c) => vec![Claim::OutOfScope { what: whole, drops: Drops::With(what) }],
                None => vec![Claim::PartOutOfScope { what, whole }],
            },
            Fact::ScopeEnd { .. } => vec![Claim::PartOutOfScope { what, whole }],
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
        if matches!(f, "index" | "index_mut") && self.indexes(at) { return Some("the indexing".into()); }
        if self.called(f, at).is_some() { return Some(self.function(f)); }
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
    fn target(&self, e: &Event<'_>, to: &str) -> Option<Name> {
        let at = e.ev.occurrence.at;
        match e.ev.dest.as_ref() {
            Some(FactDest::Call(c)) => self.reaches_always(at, &[(*c, None)]).then(|| self.callee(to, *c).map(Name::from)).flatten(),
            Some(FactDest::Place(_)) if self.into_call(at).is_some() => self.into_call(at).map(Name::from),
            Some(FactDest::Place(p) | FactDest::ClosurePlace(p)) if self.is_var(to) => {
                let sites: Vec<_> = self.events_of(p.local).filter(|i| matches!(i.ev.fact, Fact::Init { .. })
                    && i.ev.place.as_ref().is_some_and(|q| q.contains(p) || p.contains(q))).map(|i| (i.ev.occurrence.at, None)).collect();
                self.reaches_always(at, &sites).then(|| self.place(Some(p), "", at))
            }
            Some(FactDest::Return) => Some("the caller".into()),
            _ => None,
        }
    }
    fn moves(&self, what: Name, to: Goal) -> Vec<Claim> {
        // (`drop(r)` of a reference.)
        let only = to == Goal::Drop;
        std::iter::once(Claim::Moves { what, to }).chain(only.then_some(Claim::OnlyTheReference)).collect()
    }
    /// Where a move brings the value.
    fn goes(&self, e: &Event<'_>, to: &str, x: &str) -> Goal {
        // What MIR does with it here: it can go into a closure or a larger value first.
        let into = self.body[e.ev.occurrence.at.block].statements.get(e.ev.occurrence.at.statement_index).and_then(|s| match &s.kind {
            rustc_middle::mir::StatementKind::Assign(a) => match &a.1 { rustc_middle::mir::Rvalue::Aggregate(k, _) => Some((matches!(**k, rustc_middle::mir::AggregateKind::Closure(..)), a.0.local == rustc_middle::mir::RETURN_PLACE)), _ => None },
            _ => None,
        });
        if to == "<return>" { let c = self.caller(); return match into { Some((true, _)) => Goal::ClosureForCaller(c), Some(_) => Goal::ValueForCaller(c), None if self.wrapped(e.ev.occurrence.at) => Goal::ValueForCaller(c), None => Goal::Caller(c) }; }
        let target = self.target(e, to);
        match (&e.ev.dest, target) {
            (Some(FactDest::ClosurePlace(_)), Some(t)) => Goal::Closure(Some(t)),
            (Some(FactDest::ClosureCall(_)), _) => Goal::Closure(None),
            (Some(FactDest::Scrutinee(_)), _) => Goal::Match,
            (Some(FactDest::Call(_)), Some(t)) if into.is_some_and(|i| i.0) => Goal::ClosureFor(t.text),
            (Some(FactDest::Call(_)), Some(t)) if self.wrapped(e.ev.occurrence.at) => Goal::ArgumentFor(t.text),
            (Some(FactDest::Call(c)), Some(t)) => {
                if t.trim_matches(['(', ')']) == x { return Goal::ThisCall; }
                if self.drops_argument(*c) { return if e.ev.place.as_ref().is_some_and(|p| self.is_ref(p)) { Goal::Drop } else { Goal::DropHere }; }
                Goal::Call(t.text)
            }
            (_, Some(t)) => Goal::Place(t),
            // A way on can skip the place it is meant for.
            (Some(FactDest::Call(c)), None) if self.callee(to, *c).is_some() => Goal::ArgumentFor(self.callee(to, *c).unwrap_or_default()),
            _ if self.wrapped(e.ev.occurrence.at) || !matches!(e.ev.dest, Some(FactDest::Call(_) | FactDest::Operand(_) | FactDest::Temporary(_))) => Goal::Building,
            _ => Goal::ThisCall,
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
            let [next] = self.executable(b)[..] else { return None };
            b = next;
        }
        None
    }
    /// What is built from the value: "tuple", "Option".
    fn wrap(&self, at: Location) -> Option<String> {
        use rustc_middle::mir::{Rvalue, StatementKind};
        let (mut b, mut i) = (at.block, at.statement_index);
        let mut mine: Option<rustc_middle::mir::Local> = None;
        for _ in 0..20 {
            for (n, s) in self.body[b].statements.iter().enumerate().skip(i) {
                let StatementKind::Assign(a) = &s.kind else { continue };
                let here = b == at.block && n == at.statement_index;
                match &a.1 {
                    Rvalue::Aggregate(k, ops) if here || ops.iter().any(|o| o.place().is_some_and(|p| Some(p.local) == mine)) => return match &**k {
                        rustc_middle::mir::AggregateKind::Tuple => Some("tuple".into()),
                        rustc_middle::mir::AggregateKind::Array(_) => Some("array".into()),
                        rustc_middle::mir::AggregateKind::Adt(d, ..) => { let n = self.tcx.item_name(*d).to_string(); Some(if n.starts_with("Range") { "range".into() } else { n }) }
                        _ => None,
                    },
                    Rvalue::Use(o, ..) if here || o.place().is_some_and(|p| Some(p.local) == mine) => mine = Some(a.0.local),
                    _ => {}
                }
            }
            let [next] = self.executable(b)[..] else { return None };
            (b, i) = (next, 0);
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
                    Rvalue::Ref(_, _, p) if here || Some(p.local) == mine => mine = Some(a.0.local),
                    _ if here => return false,
                    _ => {}
                }
            }
            if let TerminatorKind::Call { args, .. } = &self.body[b].terminator().kind { if args.iter().any(|a| a.node.place().is_some_and(|p| Some(p.local) == mine)) || mine.is_none() { return false; } }
            let [next] = self.executable(b)[..] else { return false };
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
        let known = self.memo.looped.borrow().get(&l.loan).copied();
        known.unwrap_or_else(|| { let is = self.is_looped(l); self.memo.looped.borrow_mut().insert(l.loan, is); is })
    }
    fn is_looped(&self, l: &LoanInfo) -> bool {
        // (Through a reference rustc has no borrow to follow: who got it says it.)
        let handed = |v: &rustc_middle::mir::Local| self.facts.iterators.iter().any(|i| i.bindings.iter().any(|b| b.local == *v));
        if !self.is_tracked(l.loan) && l.direct_holders.iter().chain(&l.via_call).any(|p| self.facts.bindings.locals.contains_key(&p.local) && !self.hidden(p.local) && !handed(&p.local)) { return false; }
        // (Not while a variable has it: `let it = v.iter(); for x in it`.)
        if self.span(l).is_some_and(|s| !self.first_keepers(l.loan, &s).0.iter().all(|v| self.facts.iterators.iter().any(|i| i.bindings.iter().any(|b| b.local == *v)))) { return false; }
        let for_it = |i: &crate::facts::IteratorStorage| self.is_tracked(l.loan) || l.issue.is_some_and(|at| i.site.source_callsite().contains(self.body.source_info(at).span.source_callsite()));
        self.facts.iterators.iter().any(|i| (i.loans.contains(&l.loan) || i.bindings.iter().any(|b| b.loans.contains(&l.loan))) && for_it(i))
            || self.ends_of(l.loan).any(|e| self.exhausted(e.ev)) && !self.kept_beside_loops(l.loan)
    }
    /// The loop that has this loan comes back to its next element from here. (Behind
    /// `return` or `break` it has nothing any more.)
    fn still_goes_on(&self, l: &LoanInfo, spot: Spot) -> bool {
        let here = spot.1.map_or(spot.0, |b| b.start_location());
        self.facts.iterators.iter().any(|i| (i.loans.contains(&l.loan) || i.bindings.iter().any(|b| b.loans.contains(&l.loan))) && (self.can_reach(here, i.next) || here == i.next))
    }
    /// The borrow is made for what a `for` loop goes over, in its first line.
    pub(super) fn for_a_loop(&self, l: &LoanInfo) -> bool {
        self.facts.iterators.iter().any(|i| i.loans.contains(&l.loan) && l.issue.is_some_and(|at| i.site.source_callsite().contains(self.body.source_info(at).span.source_callsite())))
    }
    /// One place in the code gives this variable its value, and that value was
    /// made in one place too (not `Some(if c { a } else { b })`).
    fn given_once(&self, v: rustc_middle::mir::Local) -> bool { self.made_once(v, 6) }
    fn made_once(&self, v: rustc_middle::mir::Local, deep: usize) -> bool {
        use rustc_middle::mir::{Operand, Rvalue, StatementKind, TerminatorKind};
        let blocks = || self.body.basic_blocks.iter().filter(|d| !d.is_cleanup);
        let values: Vec<&Rvalue<'tcx>> = blocks().flat_map(|d| &d.statements).filter_map(|s| match &s.kind { StatementKind::Assign(a) if a.0.as_local() == Some(v) => Some(&a.1), _ => None }).collect();
        let calls = blocks().filter(|d| matches!(&d.terminator().kind, TerminatorKind::Call { destination, .. } if destination.as_local() == Some(v))).count();
        if values.len() + calls != 1 { return false; }
        let of: Vec<&Operand<'tcx>> = match values.first() { Some(Rvalue::Use(o) | Rvalue::Cast(_, o, _)) => vec![o], Some(Rvalue::Aggregate(_, ops)) => ops.iter().collect(), _ => vec![] };
        // (Only what has no name of its own: a variable is asked for itself.)
        of.iter().filter_map(|o| o.place()).filter_map(|p| p.as_local()).filter(|l| !self.facts.bindings.locals.contains_key(l)).all(|l| deep == 0 || self.made_once(l, deep - 1))
    }
    /// Somewhere a variable keeps this loan that no loop hands out.
    fn kept_beside_loops(&self, loan: usize) -> bool {
        self.points.values().flatten().flat_map(|l| self.named_keepers(loan, (*l, None))).any(|v| !self.facts.iterators.iter().any(|i| i.bindings.iter().any(|b| b.local == v)))
    }
    /// A borrow that no variable keeps and that ends on its own row.
    fn one_line(&self, l: &LoanInfo) -> bool {
        !self.looped(l) && self.keeper(l).is_none() && self.end_row(l.loan) == Some(self.issue_row(l))
    }
    /// What this call gives back can hold a borrow.
    pub(super) fn gives_reference(&self, at: Location) -> bool {
        matches!(&self.body[at.block].terminator().kind, rustc_middle::mir::TerminatorKind::Call { destination, .. } if destination.ty(&self.body.local_decls, self.tcx).ty.walk().any(|a| matches!(a.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_))))
    }
    fn issue_row(&self, l: &LoanInfo) -> usize {
        self.borrow_of(l.loan).map_or(l.line, |e| e.row)
    }
    /// The variable that keeps the loan first, with the part of it that the
    /// borrow goes to. Nothing if no variable gets it.
    pub(super) fn keeper(&self, l: &LoanInfo) -> Option<PlaceId> {
        let known = self.memo.keeper.borrow().get(&l.loan).cloned();
        known.unwrap_or_else(|| { let k = self.first_keeper(l); self.memo.keeper.borrow_mut().insert(l.loan, k.clone()); k })
    }
    fn first_keeper(&self, l: &LoanInfo) -> Option<PlaceId> {
        let issue = self.borrow_of(l.loan)?;
        let named = match &issue.ev.dest { Some(FactDest::Place(p) | FactDest::ClosurePlace(p)) => Some(p), _ => None };
        if !self.is_tracked(l.loan) { return named.filter(|p| self.facts.bindings.locals.contains_key(&p.local)).cloned(); }
        let (first, _, _) = self.first_keepers(l.loan, &self.span(l)?);
        // (One lifetime can tie several to it: rather one that has room for it.)
        let fits = |v: &rustc_middle::mir::Local| l.lender_place.as_ref().and_then(|p| self.ty(p)).is_some_and(|of| self.ty(&PlaceId::local(*v)).is_some_and(|t| self.can_point_at(t, of)));
        let Some(v) = named.map(|p| p.local).filter(|v| first.contains(v)).or(first.iter().copied().find(fits)).or(first.first().copied()) else { return self.given_to(l) };
        named.into_iter().chain(&l.direct_holders).chain(&l.via_call).find(|p| p.local == v).cloned().or(Some(PlaceId::local(v)))
    }
    /// The variable that the borrow is assigned to and that nobody reads later.
    /// (Read later without the loan, it got only what lies behind it.)
    fn given_to(&self, l: &LoanInfo) -> Option<PlaceId> {
        let issue = self.borrow_of(l.loan)?;
        match &issue.ev.dest { Some(FactDest::Place(p) | FactDest::ClosurePlace(p)) if self.facts.bindings.locals.contains_key(&p.local) && !self.hidden(p.local) && (self.in_the_caller(l.loan) || !p.projection.contains(&EndProjection::Deref) && {
                let got = self.events_in(issue.row).iter().find(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.row == issue.row && i.ev.place.as_ref().is_some_and(|q| q.contains(p) || p.contains(q)) && self.can_reach(issue.ev.occurrence.at, i.ev.occurrence.at));
                !self.next_of(self.point(got.unwrap_or(issue).ev)).into_iter().any(|s| self.read_again(p.local, (s, None)))
            }) => Some(p.clone()), _ => None }
    }
    fn keeper_name(&self, p: &PlaceId, at: Location) -> Name { self.place(Some(p), "", at) }
    /// How long the borrow lasts.
    fn lasting(&self, l: &LoanInfo, h: rustc_middle::mir::Local, from: usize) -> Lasting {
        if self.in_the_caller(l.loan) { return Lasting::InCaller(self.caller()); }
        let ends: Vec<(usize, Option<(rustc_middle::mir::Local, Fate)>)> = self.ends_of(l.loan).filter(|e| !self.outlived(e, l))
            .map(|e| (e.row, self.ending_by(e, l))).collect();
        if ends.is_empty() || !self.is_tracked(l.loan) { return Lasting::Unsaid; }
        let rows: BTreeSet<usize> = ends.iter().map(|e| e.0).collect();
        let one = ends[0].1.as_ref().filter(|x| ends.iter().all(|e| e.1.as_ref() == Some(*x)));
        let below = self.span(l).is_none_or(|s| self.alive_below(&s, *rows.last().unwrap_or(&0)));
        if let ([row], false) = (&rows.iter().copied().collect::<Vec<_>>()[..], below) {
            let Some(line) = self.line(*row).filter(|_| *row > from) else { return Lasting::Unsaid };
            let of = |v: &rustc_middle::mir::Local| self.var(*v);
            let until = match one {
                // (`v.iter()` over several rows: what it gave goes on, v is read above.)
                Some((v, Fate::LastUse { anew })) if self.read_on(*v, *row) => Until::LastUse { of: Names::All(vec![of(v)]), line, anew: *anew },
                Some((_, Fate::NewValue(p))) => Until::NewValue { of: p.clone(), line },
                Some((v, Fate::Dropped { old: true, .. })) => Until::NewValue { of: of(v), line },
                Some((v, Fate::Dropped { .. })) => Until::Dropped { what: of(v), line },
                _ => Until::Line(line),
            };
            return match one { Some((v, _)) if *v != h => Lasting::Apart(until, vec![*v]), _ => Lasting::Here(until) };
        }
        // Several ends: only the variables they all belong to.
        let vars: Option<BTreeSet<rustc_middle::mir::Local>> = ends.iter().map(|e| match &e.1 { Some((v, Fate::LastUse { .. } | Fate::Elsewhere)) => Some(*v), _ => None }).collect();
        match vars {
            Some(v) if v.len() == 1 && v.contains(&h) => Lasting::Here(Until::Used { by: Names::All(vec![self.var(h)]) }),
            Some(v) if !v.is_empty() => Lasting::Apart(Until::Used { by: Names::One(v.iter().map(|v| self.var(*v)).collect()) }, vec![]),
            _ => Lasting::Unsaid,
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
        // (What is read behind it is a copy, not the borrow.)
        let has = |c: &[rustc_middle::mir::Local], o: &Operand<'_>| o.place().is_some_and(|p| c.contains(&p.local) && !p.projection.iter().any(|s| s == ProjectionElem::Deref));
        let user = |x: rustc_middle::mir::Local| self.facts.bindings.locals.contains_key(&x);
        let (mut b, mut i) = (from.block, from.statement_index);
        for _ in 0..30 {
            for (n, st) in self.body[b].statements.iter().enumerate().skip(i) {
                let StatementKind::Assign(a) = &st.kind else { continue };
                if carried.contains(&a.0.local) && a.0.projection.iter().any(|s| s == ProjectionElem::Deref) {
                    let at = Location { block: b, statement_index: n };
                    let live = !self.ends_of(l.loan).any(|x| !self.can_reach(at, x.ev.occurrence.at));
                    return (reader, live && self.events_at(at).all(|x| x.row != e.row));
                }
                let uses = b == from.block && n == from.statement_index || match &a.1 {
                    Rvalue::Use(o) | Rvalue::Cast(_, o, _) => has(&carried, o),
                    // (Through a shared reference behind it, only that one's borrow goes on.)
                    Rvalue::Ref(_, _, p) => carried.contains(&p.local) && !p.iter_projections().skip(1).any(|(q, s)| s == ProjectionElem::Deref && q.ty(&self.body.local_decls, self.tcx).ty.ref_mutability().is_some_and(|m| m.is_not())),
                    _ => false,
                };
                // (`v[0]` read by value: what goes on is no borrow.)
                if uses && !matches!(&a.1, Rvalue::Use(..)) || uses && a.0.ty(&self.body.local_decls, self.tcx).ty.is_any_ptr() || uses && user(a.0.local) || uses && self.is_ref(&PlaceId::local(a.0.local)) { if user(a.0.local) { return (reader, false); } carried.push(a.0.local); }
            }
            let at = self.body.terminator_loc(b);
            if let TerminatorKind::Call { args, destination, .. } = &self.body[b].terminator().kind {
                if args.iter().any(|a| has(&carried, &a.node)) {
                    let other = args.iter().any(|a| !has(&carried, &a.node) && a.node.ty(&self.body.local_decls, self.tcx).is_ref());
                    if reader.is_none() { reader = self.written_call(at).or_else(|| self.indexes(at).then(|| "indexing".to_owned())).or_else(|| self.operator(at)); }
                    let holds = self.has_lifetime(&PlaceId::local(destination.local)) || self.body.local_decls[destination.local].ty.is_any_ptr();
                    if other || user(destination.local) || !holds { return (reader, false); }
                    carried.push(destination.local);
                }
            }
            let [next] = self.executable(b)[..] else { return (reader, false) };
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
        // (`let r = &w;`: the variable has it, no call.)
        if self.facts.bindings.locals.contains_key(&a.0.local) { return None; }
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
            let [next] = self.executable(b)[..] else { return None };
            b = next;
        }
        None
    }
    /// The call that `v[i]` stands for.
    pub(super) fn indexes(&self, at: Location) -> bool {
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
            let [next] = self.executable(b)[..] else { return false };
            (b, i) = (next, 0);
        }
        false
    }
    /// The function's result can hold a reference.
    fn gives_back(&self) -> bool {
        self.body.local_decls[rustc_middle::mir::RETURN_PLACE].ty.walk().any(|a| matches!(a.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_))
            || matches!(a.kind(), rustc_middle::ty::GenericArgKind::Type(t) if t.is_ref()))
    }
    /// The operator that stands for this call (`a + &b`).
    pub(super) fn operator(&self, at: Location) -> Option<String> {
        let rustc_middle::mir::TerminatorKind::Call { func, .. } = &self.body[at.block].terminator().kind else { return None };
        self.callee(&format!("{}()", self.tcx.item_name(func.const_fn_def()?.0)), at).filter(|n| n.ends_with(" operator"))
    }
    /// The guard this is in has its own reference to what its pattern found, under the variable's name.
    fn guard_reads(&self, p: &PlaceId, spot: Spot) -> bool {
        use rustc_middle::mir::{FakeReadCause, StatementKind};
        let (Some(at), Some(name)) = (self.declared.get(&p.local), self.facts.bindings.locals.get(&p.local)) else { return false };
        let here = spot.1.map_or(spot.0, |b| b.start_location());
        let own = self.tcx.hir_span(*at);
        let made: Vec<(rustc_middle::mir::Local, Location)> = self.body.basic_blocks.iter_enumerated().flat_map(|(b, d)| d.statements.iter().enumerate().filter_map(move |(i, s)| match &s.kind {
            StatementKind::Assign(a) => a.0.as_local().map(|l| (l, Location { block: b, statement_index: i })), _ => None })).filter(|(l, _)| self.body.local_decls[*l].is_ref_for_guard()
                && self.body.local_decls[*l].source_info.span.source_callsite() == own.source_callsite() && !name.is_empty()).collect();
        // (Read once more where the arm is entered: there the guard is over.)
        let over = |l: rustc_middle::mir::Local| self.body.basic_blocks.iter_enumerated().flat_map(|(b, d)| d.statements.iter().enumerate().filter_map(move |(i, s)| match &s.kind {
            StatementKind::FakeRead(f) if f.0 == FakeReadCause::ForGuardBinding && f.1.local == l => Some((Location { block: b, statement_index: i }, None)), _ => None })).collect::<Vec<Point>>();
        made.iter().any(|(l, m)| self.slips(*m, here, &[]) && *m != here && over(*l).iter().any(|o| self.slips(here, o.0, &[])))
    }
    /// The guard's own code reads through this reference.
    fn guard_uses(&self, r: rustc_middle::mir::Local) -> bool {
        use rustc_middle::mir::{visit::{PlaceContext, NonMutatingUseContext, Visitor}, StatementKind};
        struct Uses(rustc_middle::mir::Local, bool);
        impl<'t> Visitor<'t> for Uses {
            fn visit_local(&mut self, l: rustc_middle::mir::Local, c: PlaceContext, _: Location) { self.1 |= l == self.0 && matches!(c, PlaceContext::NonMutatingUse(u) if !matches!(u, NonMutatingUseContext::FakeBorrow | NonMutatingUseContext::Inspect)); }
            fn visit_statement(&mut self, s: &rustc_middle::mir::Statement<'t>, l: Location) { if !matches!(s.kind, StatementKind::FakeRead(..) | StatementKind::PlaceMention(..)) { self.super_statement(s, l); } }
        }
        let mut u = Uses(r, false);
        u.visit_body(self.body);
        u.1
    }
    /// What is made here is the reference a guard reads its variable through.
    fn for_a_guard(&self, at: Location) -> bool {
        self.body[at.block].statements.get(at.statement_index).is_some_and(|s| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if self.body.local_decls[a.0.local].is_ref_for_guard()))
    }
    /// The name of a call the source shows at this place.
    pub(super) fn written_call(&self, at: Location) -> Option<String> {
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
    /// A borrow, on a mark of its own row or another one.
    pub(super) fn borrow_on(&self, e: &Event<'_>, id: usize, line: usize) -> Option<Vec<Claim>> { self.borrow_for(e, id, line, None) }
    /// `to`: the variable an arrow leads to.
    pub(super) fn borrow_for(&self, e: &Event<'_>, id: usize, line: usize, to: Option<rustc_middle::mir::Local>) -> Option<Vec<Claim>> {
        let l = self.loan(id)?;
        let Fact::Borrow { holder, .. } = &e.ev.fact else { return None };
        let at = e.ev.occurrence.at;
        let returned = self.facts.returned_operand_loans.contains(&id) || matches!(e.ev.dest, Some(FactDest::Return));
        let site = match e.ev.dest { Some(FactDest::Call(c)) => c, _ => at };
        let (reader, inside) = self.follow(e, l);
        // (The operator between the borrow and the call it is written in.)
        let by = if self.next_call(at).is_some_and(|c| self.indexes(c)) { Some("indexing".to_owned()) } else if self.next_raw(at) { None }
            // (A guard's own reference to what its pattern found: the call only gets a copy of what is behind it.)
            else if reader.is_none() && self.for_a_guard(at) { None }
            // (`shout(a + &b)`: the borrow is over before the outer call.)
            else if reader.is_some() && site != at && self.is_tracked(l.loan) && !self.in_force(l.loan, (site, None)) { reader }
            else { self.callee(holder, site).or(reader) };
        let keeper = match &e.ev.dest {
            Some(FactDest::Place(p)) if p.projection.last() == Some(&EndProjection::Deref) => Some(Name::of(p, format!("*{}", self.root(p)))),
            _ => self.keeper(l).map(|c| self.keeper_name(&c, at)),
        };
        // The variable of one arm: the test borrows, and only a match hands it on.
        let part = self.keeper(l).map(|c| c.local).filter(|v| !self.exists_at(*v, e.ev));
        // (Each arm can have its own: the one of this mark's row.)
        let first = self.span(l).map(|s| self.first_keepers(l.loan, &s).0).unwrap_or_default();
        let part = part.map(|v| to.filter(|t| line != e.row && !self.exists_at(*t, e.ev)).or(first.iter().copied().find(|o| line != e.row && self.declared_on(*o) == Some(line))).unwrap_or(v));
        // (What the caller keeps, a variable here only passes on.)
        let keeper = if self.in_the_caller(l.loan) && self.given_to(l).is_none() && !returned { None } else { keeper };
        let keeper = part.map(|v| self.root(&PlaceId::local(v))).or(keeper);
        if let Some(r) = self.copied(l) {
            if (1..=self.body.arg_count).contains(&r.local.as_usize()) && self.handed_back(at, r.local) && self.has_lifetime(&PlaceId::local(rustc_middle::mir::RETURN_PLACE)) {
                return Some(vec![Claim::CallerGetsFrom { caller: self.caller(), held: !self.is_ref(&PlaceId::local(rustc_middle::mir::RETURN_PLACE)), from: self.root(&r), root: self.behind_it(&self.root(&r), &r) }]);
            }
            // (rustc copies the reference itself here: no new borrow.)
            let real = self.body[at.block].statements.get(at.statement_index).is_some_and(|s| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if matches!(a.1, rustc_middle::mir::Rvalue::Ref(..))));
            if !real && !returned {
                let what = self.place(Some(&r), "", at);
                return Some(vec![match (by, keeper) { (Some(f), _) => Claim::CopiedTo { what, to: f.into(), into: true }, (_, Some(to)) => Claim::CopiedTo { what, to, into: false }, _ => Claim::Reads { what, only: false, also: false } }]);
            }
            if returned && self.wrapped(at) { return Some(vec![Claim::CopiedToCaller { caller: self.caller(), what: self.place(Some(&r), "", at), into: true }]); }
            if returned { return Some(vec![Claim::CallerGetsRef { caller: self.caller(), to: self.place(l.lender_place.as_ref(), &l.lender, at) }]); }
            if let (Some(f), true) = (&by, self.handed_over(l)) { return Some(vec![Claim::CopiedTo { what: self.in_code(&r), to: f.as_str().into(), into: true }]); }
            // (A variable gets the same reference once more: nothing new is borrowed.)
            if let (None, Some(k)) = (&by, self.keeper(l)) {
                let who = self.keeper_name(&k, at);
                // (Where the variable has it: behind the write.)
                let written = self.events.iter().find(|i| i.row == e.row && matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|p| p.local == k.local) && self.can_reach(at, i.ev.occurrence.at));
                // (It arrives only later: where the `let` ends.)
                let Some(written) = written else { return Some(vec![Claim::CopiedTo { what: self.in_code(&r), to: self.root(&k), into: true }]) };
                let spot = self.behind(written);
                let lenders = self.targets(&k, spot, e.row);
                let still = self.borrows(&k, &lenders, spot, e.row).filter(|b| !b.sure.is_empty() && b.open.is_empty()).map(|borrows| Claim::StillBorrows { borrows });
                return Some(std::iter::once(Claim::SameReference { who, noun: self.ty(l.lender_place.as_ref()?).map(|t| if t.is_str() { "text".into() } else { self.noun(l.lender_place.as_ref().unwrap()).filter(|n| n != "value").unwrap_or_else(|| "value".into()) })?, like: self.in_code(&r) }).chain(still).collect());
            }
        }
        // (A guard looks at what its pattern found: a number is only read.)
        if self.for_a_guard(at) {
            let p = l.lender_place.as_ref()?;
            // (rustc makes this reference for every variable of the pattern: only one the guard reads is told.)
            let looks = self.body[at.block].statements.get(at.statement_index).is_some_and(|s| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if self.guard_uses(a.0.local)));
            return (looks && !self.is_copy(p)).then(|| vec![Claim::BorrowMade { by: By::Call("the guard".into()), what: self.place(Some(p), &l.lender, at), how: how(l.kind), then: Then::Made }]);
        }
        let x = self.place(l.lender_place.as_ref().or(e.ev.place.as_ref()), &l.lender, at);
        let how = how(l.kind);
        let lender = || l.lender_place.as_ref().map_or(x.clone(), |p| {
            // (Behind a shared reference in it, only what that one points to: `&self.labels[0]`.)
            let own = (1..p.projection.len()).rev().filter(|n| p.projection[*n] == EndProjection::Deref).map(|n| PlaceId { local: p.local, projection: p.projection[..n].to_vec() })
                .find(|q| self.ty(q).is_some_and(|t| matches!(t.kind(), TyKind::Ref(_, _, m) if m.is_not())));
            match own { Some(q) => Name { text: format!("what {} points to", self.place(Some(&q), "", at)), place: None }, None => self.behind_it(&self.root(p), p) }
        });
        let comes_back = || l.lender_place.as_ref().is_some_and(|p| p.projection.contains(&EndProjection::Deref) && (1..=self.body.arg_count).contains(&p.local.as_usize())
            && self.is_ref(&PlaceId::local(p.local)) && self.gives_back() && self.handed_back(at, p.local));
        if returned && !self.straight_back(at) { return Some(vec![Claim::ForResult { what: x.clone(), how }, Claim::IfReturned { caller: self.caller(), what: lender() }]); }
        if returned || comes_back() {
            let (what, root) = (x.clone(), lender());
            let into = x.front();
            let out = PlaceId::local(rustc_middle::mir::RETURN_PLACE);
            if !self.is_ref(&out) { return Some(vec![Claim::ResultBorrows { caller: self.caller(), what, how, root }]); }
            let how = if self.ty(&out).and_then(|t| t.ref_mutability()).is_none_or(|m| m.is_not()) { How::Shared } else { How::Mutable };
            return Some(vec![Claim::ResultInto { caller: self.caller(), how, what: into, root }]);
        }
        // (An arrow to a variable of an arm further down: that one gets the reference there.)
        if let (Some(t), true) = (to.filter(|t| !self.exists_at(*t, e.ev)), line > e.row) {
            return Some(vec![Claim::ArmGets { who: self.var(t), what: x, by: self.tested_by(t), line: self.line(e.row)? }]);
        }
        let made = |by: By, then: Then| Claim::BorrowMade { by, what: x.clone(), how, then };
        if by.as_deref().map(|f| f.trim_matches(['(', ')'])) == Some(x.trim_start_matches('*')) { return Some(vec![made(By::ThisCall, if self.one_line(l) { self.the_calls_own(l) } else { Then::Made })]); }
        // (`for word in &words`: the loop's own borrow, whoever keeps a value of it.)
        if (by.as_deref() == Some("the for loop") && self.facts.iterators.iter().any(|i| i.loans.contains(&l.loan)) || by.is_some() && self.for_a_loop(l)) && !self.looped(l) {
            let keep: Vec<Name> = self.after_the_loop(l).into_iter().map(|v| self.var(v)).collect();
            let loops = match by { Some(by) if by != "the for loop" => Claim::LoopKeeps { by, what: x, how }, _ => made(By::ForLoop, Then::Made) };
            return Some(std::iter::once(loops).chain((!keep.is_empty()).then(|| Claim::CanKeep { who: Names::One(keep) })).collect());
        }
        if self.looped(l) {
let mut longer: Vec<Name> = self.after_the_loop(l).into_iter().map(|v| self.var(v)).collect();
            if self.in_the_caller(l.loan) { longer.push("the function’s result".into()); }
            let longer = (!longer.is_empty()).then(|| Claim::CanKeep { who: Names::One(longer) });
            return Some(std::iter::once(match by {
                // (Through a reference rustc follows no borrow: nobody knows until when.)
                Some(by) if by != "the for loop" && !self.is_tracked(l.loan) => made(By::Call(by), Then::For(Names::All(vec!["the for loop".into()]))),
                Some(by) if by != "the for loop" => Claim::LoopKeeps { by, what: x, how },
                _ => made(By::ForLoop, Then::ForLoop),
            }).chain(longer).collect());
        }
        if inside {
            let call = by.filter(|_| self.one_line(l)).map(|f| made(By::Call(f), self.the_calls_own(l)));
            return Some(call.into_iter().chain([Claim::ChangesInside { what: x.clone() }]).collect());
        }
        // The holder gets it only later: in an arm, or behind this row.
        let later = self.keeper(l).filter(|_| part.is_none()).filter(|c| {
            let sites: Vec<&Event<'_>> = self.events_of(c.local).filter(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.contains(c) || c.contains(q))
                && self.can_reach(at, i.ev.occurrence.at)).collect();
            !sites.is_empty() && sites.iter().all(|i| i.row > e.row || self.waits(i, c.local).is_some())
        });
        if let Some(c) = later {
            return Some(vec![made(by.map_or(By::ThisLine, By::Call), Then::Into(self.root(&c)))]);
        }
        // (Only the signature ties the result to several places.)
        if let (Some(f), Some(c)) = (&by, self.keeper(l)) {
            let spot = self.span(l).and_then(|s| self.first_keepers(l.loan, &s).1);
            let of = self.targets(&PlaceId::local(c.local), spot, e.row);
            if spot.is_some_and(|s| self.one_of(&c, &of, s, e.row).is_some_and(|from| from.contains(&x))) {
                let (until, more) = self.lasting(l, c.local, e.row).split();
                return Some([made(By::Call(f.clone()), Then::Made), Claim::MayComeFrom { who: self.keeper_name(&c, at), what: x, until }].into_iter().chain(more).collect());
            }
        }
        let local = self.keeper(l).map(|c| c.local);
        // A two-phase borrow: the arguments can still read the place.
        if let (Some(f), Some(act)) = (&by, self.facts.activation_sites.get(&id)) {
            let between = l.lender_place.iter().flat_map(|p| self.events_of(p.local)).any(|o| o.ev.occurrence.at != at && l.lender_place.as_ref().is_some_and(|p| o.ev.place.as_ref().is_some_and(|q| p.contains(q) || q.contains(p)))
                && self.goes_on((at, None), o.ev.occurrence.at, &[(*act, None)]) && self.goes_on((o.ev.occurrence.at, None), *act, &[]));
            if between && self.keeper(l).is_none() { return Some(vec![made(By::Call(f.clone()), Then::WhenReady)]); }
        }
        // (`let (a, b) = v.split_at_mut(2)`: both have it. So do a call's result and
        // what the call stored it in.)
        let at_once: Vec<rustc_middle::mir::Local> = self.points.get(&e.row).into_iter().flatten().filter(|p| self.goes_on((at, None), **p, &[])).flat_map(|p| self.named_keepers(l.loan, (*p, None)))
            .filter(|v| self.events.iter().any(|i| i.row == e.row && i.ev.place.as_ref().is_some_and(|p| p.local == *v) && matches!(i.ev.fact, Fact::Init { .. } | Fact::Borrow { kind: FactBorrowKind::Mut, .. }))).collect();
        let all: Vec<rustc_middle::mir::Local> = first.iter().copied().chain(at_once.iter().copied().filter(|_| by.is_some())).collect::<BTreeSet<_>>().into_iter().filter(|v| part.is_none() && (self.declared_on(*v) == local.and_then(|l| self.declared_on(l)) || by.is_some() && at_once.contains(v))).collect();
        let keeper = if all.len() > 1 && self.given_to(l).is_none() { Some(Names::All(all.iter().map(|v| self.var(*v)).collect())) } else { keeper.map(|h| Names::All(vec![h])) };
        let lasts = || match local.map_or(Lasting::Unsaid, |v| self.lasting(l, v, e.row)) {
            // (Its last user is one of those that have it.)
            Lasting::Apart(u @ Until::LastUse { .. }, by) if by.iter().any(|v| all.contains(v)) => (Some(u), None),
            other => other.split(),
        };
        let with = |claim: Claim, more: Option<Claim>| std::iter::once(claim).chain(more).collect();
        Some(match (by, keeper) {
            (_, Some(h)) if part.is_some() && line != e.row => vec![Claim::ArmGets { who: h.of()[0].clone(), what: x, by: part.map_or("this line", |v| self.tested_by(v)), line: self.line(e.row)? }],
            (f, Some(h)) if part.is_some() => {
                let f = f.unwrap_or_else(|| part.map_or("this line", |v| self.tested_by(v)).to_owned());
                vec![made(By::Call(f), Then::Made), Claim::IfMatches { arms: { let mut of: Vec<_> = first.iter().copied().filter(|v| !self.exists_at(*v, e.ev)).collect(); if of.is_empty() { of.extend(part); } self.arms_of(&of) }, who: {
                    // (`Some((key, value))`: one borrow for both.)
                    let both: Vec<Name> = part.map(|v| self.with_it(l, v)).into_iter().flatten().map(|v| self.var(v)).collect();
                    // (Each arm can have its own variable for it.)
                    let arms: Vec<Name> = first.iter().copied().filter(|v| !self.exists_at(*v, e.ev)).map(|v| self.var(v)).collect();
                    let rows: BTreeSet<_> = first.iter().filter(|v| !self.exists_at(**v, e.ev)).map(|v| self.declared_on(*v)).collect();
                    if rows.len() > 1 { Names::One(arms) } else if both.len() > 1 { Names::All(both) } else { Names::All(vec![h.of()[0].clone()]) }
                } }]
            }
            (Some(f), Some(who)) => match lasts() {
                (None, more) => with(made(By::Call(f), Then::For(who)), more),
                (Some(until), more) => with(made(By::Call(f), Then::Keeps { who, until }), more),
            },
            (None, Some(h)) => {
                let closure = matches!(e.ev.dest, Some(FactDest::ClosurePlace(_)));
                let who = Name { text: crate::expr_visitor_utils::display_text(&h.to_string()), place: h.of().first().filter(|_| h.of().len() == 1).and_then(|n| n.place.clone()) };
                let (until, more) = lasts();
                with(made(if closure { By::Closure(who) } else { By::Holder(who) }, until.map_or(Then::Made, Then::Lasts)), more)
            }
            (Some(f), None) if self.one_line(l) => std::iter::once(made(By::Call(f), self.the_calls_own(l))).chain(self.still(e, l)).collect(),
            (Some(f), None) => vec![made(By::Call(f), Then::Made)],
            (None, None) if self.one_line(l) => std::iter::once(made(By::ThisLine, Then::Made)).chain(self.still(e, l)).collect(),
            (None, None) => vec![made(By::Nobody, Then::FromHere)],
        })
    }

    /// A place gets a value.
    fn gets(&self, e: &Event<'_>, p: &PlaceId, path: &str, from: &str, reassign: bool) -> Option<Vec<Claim>> {
        let at = e.ev.occurrence.at;
        if let Some((r, to, how)) = self.written_through(e) {
            // (After `head.take()` there is only the `None` it left.)
            let old = (matches!(self.replaced(e), Some(DropHow::Drops)) && !self.bare_before(p, at)).then(|| {
                let whole = p.projection.last() == Some(&EndProjection::Deref);
                let own = self.place(Some(p), path, at);
                if whole || !(how == "borrowed" && !to.iter().all(|(_, w)| w.starts_with("an element of "))) && (to.is_empty() || to.iter().any(|(_, w)| *w == own)) { Claim::Old(OldOne::Value) } else { Claim::Old(OldOne::ValueOf { what: own }) }
            });
            let element = to.iter().all(|(_, w)| w.starts_with("an element of "));
            if how == "borrowed" && !to.is_empty() && !element {
                let holder = how_holder(p)?;
                let b = self.borrows(&holder, &to, Some((at, None)), e.row).map(|borrows| Claim::HolderBorrows { who: r.clone(), borrows });
                return Some(std::iter::once(Claim::ChangesBehind { through: r }).chain(old).chain(b).collect());
            }
            // (`*n` for an `n` nobody can follow.)
            if to.is_empty() && p.projection.last() == Some(&EndProjection::Deref) && p.projection.len() == 1 { return Some(std::iter::once(Claim::ChangesBehind { through: r }).chain(old).collect()); }
            let (what, inside) = if to.is_empty() { (vec![self.place(Some(p), path, at)], false) } else { (names(&to), how == "inside") };
            return Some(std::iter::once(Claim::ChangesThrough { what: Names::One(what), inside, through: r }).chain(old).collect());
        }
        let x = self.place(Some(p), path, at);
        let t = self.noun(p).unwrap_or("value".into());
        let owns = self.needs_drop(p);
        let a_new = Claim::GetsNew { what: x.clone(), noun: known(&t) };
        let mut keeps = vec![];
        if !self.is_ref(p) { keeps = self.targets(p, self.behind(e), e.row); }
        // ("a and b" stay; "either a or b" is one.)
        let kept = if keeps.is_empty() { None } else { self.borrows(p, &keeps, self.behind(e), e.row).map(|b| {
            let sure = b.open.is_empty();
            let many = if sure { b.sure.len() > 1 } else { b.sure.len() + b.open.len() > 1 };
            Claim::ItBorrows { borrows: b, sure, many, who: x.clone() }
        }) };
        let with = |claims: Vec<Claim>| Some(claims.into_iter().chain(kept.clone()).collect());
        // The borrow on this row tells it on both columns.
        let borrows = self.events_in(e.row).iter().any(|b| b.row == e.row && matches!(&b.ev.fact, Fact::Borrow { loan, .. }
            if self.loan(*loan).is_some_and(|l| self.keeper(l).is_some_and(|k| p.contains(&k) || k.contains(p))) || b.ev.occurrence.at == at));
        if self.is_ref(p) && borrows && (reassign || from.starts_with('&')) { return None; }
        if reassign {
            if self.is_ref(p) {
                let lenders = self.targets(p, self.behind(e), e.row);
                let to = self.behind(e).and_then(|s| self.aims(p, s, e.row, &lenders));
                if let Some(w) = self.arrival(e, p, &x, &t) { return Some(w); }
                return Some(match to {
                    Some((to, into)) => vec![Claim::PointsTo { what: x, to: Names::One(names(&to)), into }],
                    None if lenders.is_empty() => vec![Claim::NewReference { what: x }],
                    None => vec![Claim::NewReference { what: x }, Claim::KeepsBorrowed { what: names(&lenders) }],
                });
            }
            if !owns {
                let local = !p.projection.contains(&EndProjection::Deref) && self.body.local_decls[p.local].mutability.is_mut();
                if !self.is_copy(p) || !keeps.is_empty() { return with(vec![a_new]); }
                return Some(vec![Claim::Changes { what: x, needs_mut: local.then(|| self.root(p)) }]);
            }
            let old = Claim::Old(match self.replaced(e) {
                Some(_) if self.bare_before(p, at) => OldOne::WasEmpty,
                Some(DropHow::Drops) => OldOne::Dropped,
                Some(DropHow::DropsIfInit) => OldOne::IfAny,
                // (Its Box alone is left: that is freed, nothing is dropped.)
                Some(DropHow::DropsRest) if self.events.iter().find(|d| matches!(d.ev.fact, Fact::Drop { at_reassign: true, .. }) && d.row == e.row && d.ev.place.as_ref() == Some(p))
                    .is_some_and(|d| matches!(self.to_drop(p, d.ev.occurrence.at, None, d.row), Some(Told::One((crate::facts::left::ToDrop::Nothing, _))))) => OldOne::HadNone,
                Some(DropHow::DropsRest) => OldOne::Rest,
                _ => match self.content(p, (at, None), e.row) {
                    Some(Told::One(Content::Moved(r))) if r != e.row => OldOne::MovedOut { line: self.line(r) },
                    Some(Told::One(Content::Moved(_) | Content::Empty)) => OldOne::HadNone,
                    Some(Told::One(Content::Parts(q))) => OldOne::PartsMoved { parts: self.parts(&q, at) },
                    _ => OldOne::NoNeed,
                },
            });
            // A named value arrives: say what it is, not only that it is new.
            if let Some(mut w) = self.arrival(e, p, &x, &t) { w.push(old); return with(w); }
            return with(vec![a_new, old]);
        }
        let holds = |owns: bool| Claim::HoldsNow { what: x.clone(), owns, noun: known(&t) };
        if from.starts_with('&') { return Some(vec![Claim::HoldsNow { what: x, owns: false, noun: Some(t) }]); }
        if let Some(f) = call(from) {
            let result = |of: String| Claim::GetsResult { what: x.clone(), noun: t.clone(), of: self.function(&of) };
            return match self.callee(from, at) {
                Some(_) if self.shares(p) && f.rsplit("::").next() == Some("clone") => Some(vec![Claim::OneMore { what: x, noun: t }, Claim::NotCloned]),
                Some(o) if o.ends_with(" operator") => with(vec![result(o)]),
                Some(_) if !f.is_empty() && self.called(f, at).is_some() && self.callee(from, at).as_deref() != Some("the ?") => with(vec![result(f.to_owned())]),
                _ => with(vec![holds(owns)]),
            };
        }
        if let Some(w) = self.arrival(e, p, &x, &t) { return with(w); }
        if t == "closure" {
            let catches: Vec<Catches> = self.facts.closure_capture_list.get(p).into_iter().flatten().map(|(n, how)| {
                let n = Name::from(self.shown(n));
                if how.contains("value") { Catches::Owns(n) } else if how.contains("mut") || how.contains("unique") { Catches::Borrows(n, How::Mutable) } else { Catches::Borrows(n, How::Shared) }
            }).collect();
            let runs = Claim::RunsWhenCalled { what: x.clone() };
            // (Its `let` goes on below: until then there is no such variable.)
            if let Some(line) = self.let_ends(p.local).filter(|r| *r > e.row).and_then(|r| self.line(r)) {
                let catches = (!catches.is_empty()).then_some(Claim::ItCatches { what: catches });
                return Some(std::iter::once(Claim::ClosureAt { what: x, line }).chain(catches).chain([runs]).collect());
            }
            return Some(vec![Claim::HoldsClosure { what: x, catches }, runs]);
        }
        if let Some(of) = p.projection.is_empty().then(|| self.made_by(p.local)).flatten() { return with(vec![Claim::GetsValueOf { what: x.clone(), of }]); }
        if self.is_ref(p) {
            let lenders = self.targets(p, self.behind(e), e.row);
            if let Some((to, into)) = self.behind(e).and_then(|s| self.aims(p, s, e.row, &lenders)) {
                return Some(vec![Claim::PointsTo { what: x, to: Names::One(names(&to)), into }]);
            }
        }
        with(vec![holds(owns)])
    }

    /// A call's result on its way into a larger value.
    pub fn delivered(&self, f: &str, c: &crate::facts::ColumnInfo, line: usize) -> Claim {
        let (what, of) = (self.column_as(&c.place, &c.name), self.function(f));
        // The type the call itself returns: `Some(String::from("a"))` goes on as an Option.
        let made = self.points.get(&line).into_iter().flatten().chain(&self.body.basic_blocks.indices().map(|b| self.body.terminator_loc(b)).collect::<Vec<_>>()).find_map(|l| {
            let rustc_middle::mir::TerminatorKind::Call { func, destination, .. } = &self.body[l.block].terminator().kind else { return None };
            let (d, _) = func.const_fn_def()?;
            (self.tcx.item_name(d).as_str() == f.rsplit("::").next().unwrap_or(f) && self.row_at(*l) == line).then(|| PlaceId::local(destination.local))
        });
        let (own, theirs) = (self.thing(&c.place), made.as_ref().map(|p| self.thing(p)));
        match theirs {
            Some(noun) if noun == own && self.is_copy(&c.place) => Claim::GetsResult { what, noun, of },
            Some(noun) if noun == own || self.needs_drop(&c.place) && self.holds_type(&c.place, made.as_ref()) => Claim::ResultMovesInto { noun, of, to: what },
            _ => Claim::GetsFromResult { what, of },
        }
    }
    pub(super) fn row_at(&self, l: Location) -> usize { use crate::row_space::RowOf; self.tcx.row_of(self.body.source_info(l).span.source_callsite()).0 }
    /// What this reference points to is of the type of the collection's elements.
    fn is_element(&self, p: &PlaceId, of: &PlaceId) -> bool {
        let (Some(to), Some(mut of)) = (self.ty(p).and_then(|t| t.builtin_deref(true)), self.ty(of)) else { return false };
        while let Some(t) = of.builtin_deref(true) { of = t; }
        let inside = |t: rustc_middle::ty::Ty<'tcx>| self.tcx.erase_and_anonymize_regions(t) == self.tcx.erase_and_anonymize_regions(to);
        of.builtin_index().is_some_and(inside) || matches!(of.kind(), TyKind::Adt(_, args) if args.types().next().is_some_and(inside))
    }
    /// A value of this type can hold a reference to one of that type.
    fn can_point_at(&self, t: rustc_middle::ty::Ty<'tcx>, of: rustc_middle::ty::Ty<'tcx>) -> bool {
        t.walk().any(|g| matches!(g.kind(), rustc_middle::ty::GenericArgKind::Type(x) if x.builtin_deref(false).is_some_and(|x| self.tcx.erase_and_anonymize_regions(x) == of)))
    }
    /// By their types: can the reference point to a part of this place, and is
    /// what it points to the place itself (or an element of it)?
    fn can_have_inside(&self, q: &PlaceId, reference: &PlaceId) -> (bool, bool) {
        type T<'t> = rustc_middle::ty::Ty<'t>;
        let Some(to) = self.ty(reference).and_then(|t| t.builtin_deref(true)).map(|t| self.tcx.erase_and_anonymize_regions(t)) else { return (true, false) };
        // (An element of a `Vec` has no step in the types: its container has.)
        let mut q = q.clone();
        let mut element = false;
        let of = loop {
            if let Some(t) = self.ty(&q) { break self.tcx.erase_and_anonymize_regions(t); }
            if q.projection.pop().is_none() { return (true, false); }
            element = true;
        };
        let types = |t: T<'tcx>| t.walk().filter_map(|g| g.as_type()).collect::<Vec<_>>();
        // (What a type of this crate, a trait object or a type parameter has inside, its name doesn't tell.)
        let open = |t: &T<'tcx>| match t.kind() { TyKind::Adt(d, _) => d.did().is_local(), TyKind::Dynamic(..) | TyKind::Param(_) | TyKind::Alias(..) | TyKind::Closure(..) => true, _ => false };
        let text = types(of).iter().any(|t| t.is_str() || self.tcx.is_lang_item(t.ty_adt_def().map_or(self.facts.def_id, |d| d.did()), rustc_hir::LangItem::String));
        let part = match to.kind() { TyKind::Slice(e) | TyKind::Array(e, _) => *e, _ => to };
        let has = types(of).iter().any(|t| *t == part || *t == to || open(t)) || text && (part.is_str() || part == self.tcx.types.u8) || matches!(to.kind(), TyKind::Dynamic(..));
        let own = if element { matches!(of.kind(), TyKind::Adt(_, args) if args.types().next() == Some(to)) || of.builtin_index() == Some(to) } else { of == to };
        (has, own)
    }
    /// A value of the first place can hold one of the second's type.
    fn holds_type(&self, p: &PlaceId, q: Option<&PlaceId>) -> bool {
        let (Some(a), Some(b)) = (self.ty(p), q.and_then(|q| self.ty(q))) else { return false };
        type_parts::find(a, |a, parts| {
            if a == b { return Some(true); }
            match a.kind() { TyKind::Adt(d, args) => parts.extend(self.fields(*d, args)), TyKind::Tuple(f) => parts.extend(f.iter()), _ => {} }
            None
        })
    }

    /// A parameter where the function starts.
    pub fn parameter(&self, p: &PlaceId, label: &str) -> Vec<Claim> {
        let to = self.column_as(p, label);
        let moves = !self.is_ref(p) && self.needs_drop(p);
        let owns = moves.then(|| Claim::OwnsNow { who: to.clone(), noun: None });
        std::iter::once(Claim::Passed { caller: self.caller(), moves, noun: self.thing(p), to }).chain(owns).collect()
    }

    /// The last row of the `let` that introduces a variable.
    pub(super) fn let_ends(&self, local: rustc_middle::mir::Local) -> Option<usize> {
        use crate::row_space::RowOf;
        let id = self.declared.get(&local)?;
        // (Only the `let` whose own pattern this is: not one around a closure or block.)
        let (_, n) = self.tcx.hir_parent_iter(*id).find(|(_, n)| !matches!(n, rustc_hir::Node::Pat(_) | rustc_hir::Node::PatField(_)))?;
        match n {
            rustc_hir::Node::LetStmt(l) if l.init.is_some() && l.els.is_none() && !l.span.from_expansion() => Some(self.tcx.end_row_of(l.span).0),
            _ => None,
        }
    }

    /// In an arm of a `let`'s own value: the variable doesn't exist yet.
    pub(super) fn waits(&self, e: &Event<'_>, local: rustc_middle::mir::Local) -> Option<(bool, usize)> {
        let end = self.let_ends(local).filter(|r| *r > e.row)?;
        let id = self.declared.get(&local)?;
        let span = self.tcx.hir_parent_iter(*id).find_map(|(_, n)| match n { rustc_hir::Node::LetStmt(l) => Some(l.span), _ => None })?;
        Some((self.inside_value(e.ev, span)?, self.line(end)?))
    }
    /// The value of a `match`, `if` or block that a long `let` takes.
    fn made_by(&self, local: rustc_middle::mir::Local) -> Option<&'static str> {
        use crate::row_space::RowOf;
        use rustc_hir::{ExprKind, LoopSource, MatchSource, Node};
        let id = self.declared.get(&local)?;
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
    fn contents_line(&self, seen: Seen<'_>, p: &PlaceId, col: &str, row: usize, spot: Spot) -> Option<Option<Vec<Claim>>> {
        let st = seen.state;
        let x = Name::of(p, self.told_as(p.local, col));
        let init = st.and_then(|st| st.state.get(col)).copied().unwrap_or(Init::Own);
        if init == Init::Departed { return None; }
        let told = self.content(p, spot, row)?;
        // What one path's value lacks, if it can't be used as it is.
        let lacks = |c: &Content| match c {
            Content::Has => None,
            Content::Empty => Some(Lacks::Value),
            Content::Moved(r) => Some(Lacks::MovedOut { line: self.line(*r) }),
            Content::Parts(q) => Some(Lacks::Parts(self.parts(q, spot.0), self.left_on(p, spot.0))),
        };
        let what = x.clone();
        Some(match &told {
            // (Only code that never runs empties it: borrow checking counts that too.)
            Told::One(Content::Has) if matches!(init, Init::Maybe) && st.is_some_and(|st| st.cause.get(col) == Some(&crate::facts::availability::EmptyCause::Imaginary) || st.borrowck_maybe.contains(col)) => Some(vec![Claim::DeadCodeCounts { what }]),
            Told::One(Content::Has) => None,
            Told::One(Content::Empty) => {
                let before = self.events_of(p.local).any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.contains(p)) && self.can_reach(i.ev.occurrence.at, spot.0));
                Some(vec![Claim::NoValue { what, yet: !before }])
            }
            Told::One(Content::Moved(r)) => {
                let later = self.events_of(p.local).any(|i| matches!(i.ev.fact, Fact::Init { reassign: true, .. }) && i.ev.place.as_ref() == Some(p) && i.row > row && self.can_reach(spot.0, i.ev.occurrence.at));
                Some(vec![Claim::MovedOut { what, line: self.line(*r) }, Claim::CantUse { what: x, until_new: later }])
            }
            Told::One(Content::Parts(q)) => {
                // (By a pattern's other alternative, or code that never runs.)
                // (Asked where the row ends: the alternatives of its pattern may meet only there.)
                let ends: Vec<Spot> = std::iter::once(spot).chain(self.points.range(row..=row + 1).flat_map(|r| r.1).filter(|l| self.reaches_always(spot.1.map_or(spot.0, |b| b.start_location()), &[(**l, None)])).map(|l| (*l, None))).collect();
                let refused = |c: &PlaceId| ends.iter().any(|s| self.refused_by_rustc(c, *s));
                let left: Vec<Name> = self.facts.columns.iter().filter(|c| p.contains(&c.place) && c.place.projection.len() == p.projection.len() + 1)
                    // (A pattern moves it on another way: rustc can count that here too.)
                    .filter(|c| !self.events_in(row).iter().any(|e| matches!(e.ev.fact, Fact::Move { .. }) && e.row == row && e.ev.place.as_ref().is_some_and(|m| m.contains(&c.place) || c.place.contains(m)) && !self.can_reach(e.ev.occurrence.at, spot.0)))
                    .filter(|c| !q.iter().any(|(m, _)| m.contains(&c.place) || c.place.contains(m)) && st.is_none_or(|st| st.lent.get(&c.name).is_none_or(Vec::is_empty) && !st.borrowck_maybe.contains(&c.name)) && !self.by_hand(&c.place) && !refused(&c.place)).map(|c| self.column_as(&c.place, &c.name)).collect();
                let rest = (!left.is_empty()).then_some(Claim::StillUsable { what: left });
                Some(std::iter::once(Claim::PartsMovedOut { parts: self.parts(q, spot.0), whole: x }).chain(rest).collect())
            }
            // Ways have met: what may be missing, and where it went. On every way: then surely.
            _ => {
                let mut ways: Vec<Lacks> = vec![];
                for l in told.any().into_iter().filter_map(lacks) { if !ways.contains(&l) { ways.push(l); } }
                Some(vec![Claim::MayLack { what, ways, surely: !told.any().into_iter().any(|c| *c == Content::Has) }])
            }
        })
    }

    /// Something moves a part of this place out on a way rustc counts and no
    /// run takes: another alternative of a pattern, code that never runs.
    fn refused_by_rustc(&self, p: &PlaceId, spot: Spot) -> bool {
        use rustc_middle::mir::TerminatorKind;
        // (On an edge: the block it leaves. Other ways into the next one aren't this one.)
        let to = spot.0.block;
        self.moves.moves.iter().filter(|m| !self.body[m.source.block].is_cleanup).filter(|m| { let q = PlaceId::new(self.tcx, self.moves.move_paths[m.path].place); q.contains(p) || p.contains(&q) }).any(|m| {
            // (What a real way does, the content of the place says already; what comes only later doesn't count.)
            if !self.facts.dead_blocks.contains(&m.source.block) && (self.can_reach(m.source, spot.0) || self.can_reach(spot.0, m.source)) { return false; }
            // (In the same block it comes before, or not at all.)
            if m.source.block == to { return m.source.statement_index < spot.0.statement_index; }
            let (mut seen, mut work) = (BTreeSet::new(), vec![m.source.block]);
            while let Some(b) = work.pop() {
                if b == to { return true; }
                if !seen.insert(b) { continue; }
                let t = &self.body[b].terminator().kind;
                match t { TerminatorKind::FalseEdge { real_target, imaginary_target } => work.extend([*real_target, *imaginary_target]), _ => work.extend(t.successors().filter(|n| !self.body[*n].is_cleanup)) }
            }
            false
        })
    }
    /// Who borrows a place, on every path here. `None`: nobody.
    fn borrowed_line(&self, seen: Seen<'_>, p: &PlaceId, col: &str, row: usize, spot: Spot, end: usize) -> Option<Option<Vec<Claim>>> {
        let st = seen.state;
        let x = Name::of(p, self.told_as(p.local, col));
        // (Without a sample here: every loan that restricts it somewhere. Which
        // of them are there, the paths say.)
        let mut lent: Vec<(usize, LentKind)> = match (seen.because, st.filter(|st| st.state.contains_key(col))) {
            (Some(b), _) => b.iter().map(|l| (l.loan, match (l.mutable, seen.shows) { (true, Some(Shows::ReadOnly)) => LentKind::Reserved, (true, _) => LentKind::Mut, _ => LentKind::Shared })).collect(),
            (_, Some(st)) => st.lent.get(col).into_iter().flatten().map(|l| (l.loan, l.kind)).collect(),
            _ => self.ever_lent(col).into_iter().flat_map(|l| &l.0).map(|l| (l.loan, l.kind)).collect(),
        };
        let mut met = BTreeSet::new();
        lent.retain(|l| met.insert(l.0) && self.loan(l.0).is_some());
        let reference = self.is_ref(p);
        let strong: Vec<_> = lent.iter().filter(|l| l.1.is_exclusive()).copied().collect();
        let mut use_ = if strong.is_empty() { lent } else { strong.clone() };
        if use_.is_empty() || reference && strong.is_empty() { return Some(None); }
        // The borrow checker says which variables keep it alive; where their
        // values point says whether it is their own borrow.
        let ids: Vec<usize> = use_.iter().map(|l| l.0).collect();
        // (The mark names whoever has the reference here and is still used with it.
        // Whether on every way, the paths say.)
        let marked: Vec<PlaceId> = seen.because.into_iter().flatten().filter(|b| ids.contains(&b.loan)).flat_map(|b| &b.holders).map(|h| PlaceId::local(h.local)).filter(|h| h.local != p.local && self.column_name(h.local).is_some()).collect();
        let mut holders: Vec<PlaceId> = if marked.is_empty() { self.holders_of(&ids, p.local, spot) } else { marked.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect() };
        holders.retain(|h| self.let_ends(h.local).is_none_or(|r| r <= row));
        if super::why() { eprintln!("ACCOUNT borrowed {col} {row} at {spot:?} loans {ids:?} keepers {:?} holders {holders:?}", ids.iter().map(|l| (self.named_keepers(*l, spot), self.keepers(*l, spot, true))).collect::<Vec<_>>()); }
        // (The mark has only those that are there.)
        use_.retain(|l| seen.because.is_some() || self.in_force(l.0, spot));
        if use_.is_empty() { return Some(None); }
        use_.retain(|l| self.loan(l.0).is_some_and(|i| self.span(i).is_some() && i.lender_place.is_some()));
        let infos: Vec<&LoanInfo> = use_.iter().filter_map(|l| self.loan(l.0)).collect();
        let spans: Vec<Span> = infos.iter().filter_map(|i| self.span(i)).collect();
        let lenders: Vec<PlaceId> = infos.iter().filter_map(|i| i.lender_place.clone().map(|p| self.exact(p))).collect();
        let told = self.held(&spans, &lenders, &holders, spot, row)?;
        let there: BTreeSet<&PlaceId> = told.any().into_iter().flatten().map(|v| &v.0).collect();
        if there.is_empty() {
            // (The mark says that it is lent. Who has it, rustc's liveness says; a
            // closure whose code stands beside the line says it itself.)
            if seen.because.is_none() { return Some(None); }
            let strong = !strong.is_empty();
            let how = if strong { How::Mutable } else { How::Shared };
            let mut what: Vec<Name> = vec![];
            for (i, l) in infos.iter().zip(&lenders) { let n = if l.contains(p) { x.clone() } else { self.place(i.lender_place.as_ref(), &i.lender, i.issue.unwrap_or(spot.0)) }; if !what.contains(&n) { what.push(n); } }
            if what.is_empty() { what.push(x.clone()); }
            if infos.iter().any(|i| self.captured_in(i).is_some_and(|(from, to)| from <= row && row < to)) { return Some(Some(what.into_iter().map(|what| Claim::ClosureBorrows { what, how }).collect())); }
            // (Who got the reference, the mark says.)
            let mut by: Vec<Name> = vec![];
            for h in seen.because.into_iter().flatten().flat_map(|b| &b.holders).chain(&holders) { let n = self.root(h); if h.local != p.local && !by.contains(&n) { by.push(n); } }
            if self.loop_has(&ids, spot) { by.push("the loop".into()); }
            let parts = (!what.contains(&x)).then(|| Names::One(what.clone()));
            let limits = if strong { Limits::NoUse { what: parts } } else if self.has_cell(p) { Limits::NoMove } else { Limits::Read { what: parts, copy: self.is_copy(p) } };
            return Some(Some(vec![Claim::Borrowed { what, how, sure: Sure::Is, by: Names::All(by), more: vec![], reads: false },
                Claim::Restricted { what: x, during: While::Open, limits }]));
        }
        let live: Vec<usize> = (0..infos.len()).filter(|i| there.contains(&lenders[*i])).collect();
        if live.iter().all(|i| use_[*i].1 == LentKind::Reserved) { return None; }
        let here = spot.1.map_or(spot.0, |b| b.start_location());
        let backs: Vec<Point> = self.backs().iter().map(|&(b, h)| (self.body.terminator_loc(b), Some(h))).collect();
        // One path's holders. (A value nobody can look into may hold another one.)
        type Ways = BTreeSet<(PlaceId, BTreeSet<usize>, BTreeSet<usize>)>;
        // (Has it on some way: on the others it hasn't.)
        let had = |ways: &[&Ways]| -> BTreeSet<usize> { ways.iter().flat_map(|w| w.iter()).flat_map(|v| v.1.iter().chain(&v.2)).copied().collect() };
        let who_at = |v: &Ways, had: &BTreeSet<usize>, holders: &[PlaceId], spot: Spot| {
            let mut names: Vec<Name> = vec![];
            for (place, to, tied) in v {
                let mut mine: Vec<Name> = vec![];
                for i in to { mine.push(self.root(&holders[*i])); }
                // (A call's result has what its signature ties it to.)
                for i in tied {
                    let c = &holders[*i];
                    if !marked.contains(c) && !live.iter().any(|l| lenders[*l] == *place && self.named_keepers(infos[*l].loan, spot).contains(&c.local)) { continue; }
                    let n = self.root(c);
                    if !mine.contains(&n) { mine.push(n); }
                }
                // (A loan of this place that none of these accounts for: whoever the
                // borrow checker says.)
                for l in live.iter().filter(|l| lenders[**l] == *place) {
                    if self.loop_has(&[infos[*l].loan], spot) { continue; }
                    let k = self.named_keepers(infos[*l].loan, spot);
                    if to.iter().chain(tied).any(|i| k.contains(&holders[*i].local) && mine.contains(&self.root(&holders[*i]))) { continue; }
                    for v in k { let n = self.var(v); if v != p.local && holders.iter().position(|h| h.local == v).is_some_and(|i| !had.contains(&i)) && !mine.contains(&n) { mine.push(n); } }
                }
                if mine.is_empty() {
                    for l in live.iter().filter(|l| lenders[**l] == *place) {
                        if self.looped(infos[*l]) { if self.still_goes_on(infos[*l], spot) { mine.push("the loop".into()); } }
                        // Before its arms part, the match itself holds it.
                        else if let Some(k) = self.keeper(infos[*l]).filter(|k| !self.exists(k.local, spot.0, spot.1.map(|b| b.start_location()))) {
                            let t = self.tested_by(k.local);
                            if t != "this line" { mine.push(t.into()); }
                        }
                        // (The arm's variables get it on the way to the next row.)
                        else if let Some(s) = self.span(infos[*l]) {
                            let first = self.first_keepers(infos[*l].loan, &s).0;
                            let later: BTreeSet<_> = self.points.range(row..).flat_map(|r| r.1).filter(|at| self.slips(spot.1.map_or(spot.0, |b| b.start_location()), **at, &backs)).flat_map(|at| self.named_keepers(infos[*l].loan, (*at, None))).collect();
                            // (One pattern binds them one after the other.)
                            let with = |v: rustc_middle::mir::Local| first.iter().any(|f| *f == v || self.declared_on(*f).is_some() && self.declared_on(*f) == self.declared_on(v));
                            for v in later { if v != p.local && with(v) { mine.push(self.var(v)); } }
                        }
                    }
                }
                for m in mine { if !names.contains(&m) { names.push(m); } }
            }
            names
        };
        let who = |v: &Ways| who_at(v, &had(&told.any()), &holders, spot);
        // Who has it on every way: that is so whatever way is taken.
        let mut what: Vec<Name> = vec![];
        let mut ends = BTreeSet::new();
        let mut last: Option<BTreeSet<rustc_middle::mir::Local>> = Some(BTreeSet::new());
        let mut dropped: BTreeSet<rustc_middle::mir::Local> = BTreeSet::new();
        // (Who still has it behind this loop.)
        let mut after: BTreeSet<rustc_middle::mir::Local> = BTreeSet::new();
        let closes = self.loop_closes(spot.1.map_or(spot.0, |b| b.start_location()));
        for i in &live {
            let w = self.place(infos[*i].lender_place.as_ref(), &infos[*i].lender, infos[*i].issue?);
            // (Two borrows, two of them.)
            let w = match w.text.strip_prefix("one of the values inside ") {
                Some(of) => match live.iter().map(|j| &lenders[*j]).filter(|q| q.local == lenders[*i].local && q.projection.len() == lenders[*i].projection.len()).collect::<BTreeSet<_>>().len() {
                    0 | 1 => w,
                    n => Name { text: format!("{n} of the values inside {of}"), place: None },
                },
                None => w,
            };
            if !what.contains(&w) { what.push(w); }
            // (Where it ends on the ways from here. The drops of several `return`s can
            // be one step, which stands on the line of one of them.)
            let shared = |e: &Event<'_>| {
                let has = |b: &BasicBlock| self.points.get(&e.row).is_some_and(|l| l.iter().any(|l| l.block == *b));
                let from = self.preds(Self::site(e.ev).block);
                from.iter().any(has) && !from.iter().all(has)
            };
            let its: BTreeSet<Option<usize>> = self.ends_of(infos[*i].loan).filter(|e| self.goes_on_to(spot, e)).map(|e| Some(e.row).filter(|_| !shared(e))).collect();
            let end_row = if let (1, Some(r)) = (its.len(), its.first()) { *r } else { None };
            ends.insert(end_row.filter(|r| *r > row && !self.in_the_caller(infos[*i].loan)).map(|r| (r, self.alive_below(&spans[*i], r))));
            for e in self.ends_of(infos[*i].loan).filter(|e| self.goes_on_to(spot, e)) {
                if !self.exhausted(e.ev) { if let Some((v, _)) = self.ending_by(e, infos[*i]) { if !self.facts.iterators.iter().any(|x| x.bindings.iter().any(|b| b.local == v)) { if closes.is_some_and(|o| e.row > o) { after.insert(v); } } } }
                match (self.ending_by(e, infos[*i]), &mut last) { (Some((v, Fate::LastUse { .. } | Fate::Elsewhere)), Some(l)) => { l.insert(v); if let Some(s) = self.span(infos[*i]) { l.extend(self.last_keepers(e, infos[*i].loan, &s).into_iter().flatten()); } } (Some((v, Fate::Dropped { old: false, .. })), Some(_)) => { dropped.insert(v); last = None } _ => { dropped.clear(); last = None } }
            }
        }
        let strong = !strong.is_empty();
        // (`v.insert(i, v.len())`: rustc has the borrow, and it counts from the call on.)
        let reserved = !strong && live.iter().any(|i| use_[*i].1 == LentKind::Reserved);
        let how = if strong || reserved { How::Mutable } else { How::Shared };
        // The rows the line goes on over, on its own way; and the first of them
        // behind which nothing of the borrow is left.
        let further: Vec<(usize, Location)> = self.points.range(row + 1..end).filter_map(|(r, l)| Some((*r, *l.iter().rev().find(|l| self.slips(here, **l, &backs) && !self.points.range(r + 1..=end).any(|(_, b)| b.contains(l)))?))).collect();
        // (Behind a `continue` the next pass begins: its rows lie above.)
        let anew = self.backs().iter().any(|(_, h)| h.start_location() == here);
        let over = further.iter().filter(|_| !anew).find(|(_, at)| { let next = self.next_of((*at, None)); !next.is_empty() && next.iter().all(|l| !live.iter().any(|i| self.in_force(infos[*i].loan, (*l, None)))) })
            // (Not the closing line of a block, where the way comes by only after a row further down.)
            .filter(|(r, at)| !self.points.range(r + 1..).flat_map(|p| p.1).any(|l| l != at && self.slips(here, *l, &backs) && self.slips(*l, *at, &backs))).map(|r| r.0);
        if std::env::var_os("RV3_ACCOUNT_WHY").is_some() { eprintln!("ACCOUNT until {col} {row}-{end} at {spot:?} over {over:?} further {further:?} ends {ends:?} points {:?}", over.map(|r| &self.points[&r])); }
        // On a row of the closure that holds it, the closure's code runs.
        if let [one] = live[..] {
            if let Some((from, to)) = self.captured_in(infos[one]) {
                if from <= row && row < to { return Some(Some(vec![Claim::ClosureBorrows { what: what[0].clone(), how }])); }
            }
        }
        let whole = what.iter().any(|w| *w == x) || live.iter().any(|i| lenders[*i].contains(p));
        let reads = strong && !holders.is_empty() && holders.iter().all(|h| self.ty(h).is_some_and(|t| t.ref_mutability().is_some_and(|m| m.is_not())));
        let parts = (!whole).then(|| Names::One(what.clone()));
        // (rustc doesn't tell the elements of a slice or an array apart.)
        let parts = parts.map(|n| Names::One(live.iter().zip(n.of()).map(|(i, n)| self.all_elements(&lenders[*i], infos[*i].issue.unwrap_or(spot.0)).unwrap_or_else(|| n.clone())).fold(vec![], |mut v, n| { if !v.contains(&n) { v.push(n); } v })));
        let limits = if strong { Limits::NoUse { what: parts } } else if self.has_cell(p) { Limits::NoMove } else { Limits::Read { what: parts, copy: self.is_copy(p) } };
        let subject = if whole { vec![x.clone()] } else { what };
        let mut names: Vec<Name> = vec![];
        let ways: Vec<Vec<Name>> = told.any().into_iter().filter(|v| !v.is_empty()).map(|v| { let mut n = who(v); if self.loop_has(&ids, spot) && !n.iter().any(|n| n.text == "the loop") { n.push("the loop".into()); } n }).collect();
        let always: Vec<Name> = ways.first().into_iter().flatten().filter(|n| ways.iter().all(|w| w.contains(n))).cloned().collect();
        for v in told.any() { for n in who(v) { if !names.contains(&n) { names.push(n); } } }
        // (A `for` loop's iterator keeps it from the loop's first line on.)
        if self.loop_has(&ids, spot) && !names.iter().any(|n| n.text == "the loop") { names.push("the loop".into()); }
        let one = matches!(told, Told::One(_)) || !always.is_empty();
        if !always.is_empty() { names = always; }
        let every = told.any().iter().all(|v| !v.is_empty());
        let borrowed = |sure: Sure, by: Names, more: Vec<Held>| Claim::Borrowed { what: subject.clone(), how, sure, by, more, reads };
        let mut longer: Vec<Name> = vec![];
        let mut first: Vec<Claim> = match &told {
            _ if every => {
                // The line goes on over further rows, and who keeps the borrow is
                // a set at each of them: some have it on every way there, some
                // perhaps (from an earlier pass, or from one arm).
                let split = |ways: &[Vec<Name>]| -> (Vec<Name>, Vec<Name>) {
                    let sure: Vec<Name> = ways.first().into_iter().flatten().filter(|n| ways.iter().all(|w| w.contains(n))).cloned().collect();
                    let open = ways.iter().flatten().filter(|n| !sure.contains(n)).fold(vec![], |mut v: Vec<Name>, n| { if !v.contains(n) { v.push(n.clone()); } v });
                    (sure, open)
                };
                let looped = |s: Spot, mut w: Vec<Name>| { if self.loop_has(&ids, s) && !w.iter().any(|n| n.text == "the loop") { w.push("the loop".into()); } w };
                let mut rows: Vec<(usize, Vec<Name>, Vec<Name>)> = vec![(row, names.clone(), if one { split(&ways).1 } else { vec![] })];
                for (r, at) in further.iter().copied() {
                    let Some(s) = self.next_of((at, None)).first().map(|l| (*l, None)) else { continue };
                    if !live.iter().any(|i| self.in_force(infos[*i].loan, s)) { continue; }
                    let have = self.holders_of(&ids, p.local, s);
                    let there: Vec<Vec<Name>> = self.held(&spans, &lenders, &have, s, r).map(|t| { let has = had(&t.any()); t.any().into_iter().filter(|v| !v.is_empty()).map(|v| looped(s, who_at(v, &has, &have, s))).collect() }).unwrap_or_default();
                    let (mut sure, open) = split(&there);
                    // (rustc knows one lifetime per variable: a later value's.)
                    if sure.is_empty() && open.is_empty() { sure = looped(s, have.iter().map(|v| self.root(v)).collect()); }
                    if sure.is_empty() && open.is_empty() { for l in &ids { for v in self.rule_keepers(*l, s) { let n = self.var(v); if v != p.local && !sure.contains(&n) { sure.push(n); } } } }
                    if !sure.is_empty() || !open.is_empty() { rows.push((r, sure, open)); }
                }
                if std::env::var_os("RV3_ACCOUNT_WHY").is_some() { eprintln!("ACCOUNT holders {col} {row}-{end} {rows:?}"); }
                // (Nobody's value says it: whoever ends it, if rustc says it has it already.)
                if rows[0].1.is_empty() { for v in last.iter().flatten() {
                    let n = self.var(*v);
                    if *v != p.local && !rows[0].1.contains(&n) && self.let_ends(*v).is_none_or(|r| r <= row) && ids.iter().any(|l| self.keepers(*l, spot, true).contains(v)) { rows[0].1.push(n); }
                } }
                names = rows[0].1.clone();
                let all: Vec<Name> = names.iter().filter(|n| rows.iter().all(|r| r.1.contains(n))).cloned().collect();
                // Whoever else has it. A row is only told if something happens on it:
                // the last use, or the value that brings the borrow. Who has it on some
                // ways or from an earlier pass has it perhaps.
                let fixed = |n: &Name| n.place.as_ref().is_some_and(|q| self.body.local_decls[q.local].mutability.is_not() && self.given_once(q.local));
                // (One place gives it its value, and it isn't mut: what it can have, it has.)
                for r in &mut rows { let (sure, open): (Vec<Name>, Vec<Name>) = std::mem::take(&mut r.2).into_iter().partition(&fixed); r.1.extend(sure); r.2 = open; }
                let all: Vec<Name> = names.iter().chain(&rows[0].1).filter(|n| rows.iter().all(|r| r.1.contains(n))).fold(vec![], |mut v, n| { if !v.contains(n) { v.push(n.clone()); } v });
                // (`done.push(x)`: this row changes it, so it can have got the borrow here.)
                let touched = |n: &Name, on: usize| n.place.as_ref().is_some_and(|q| self.events.iter().any(|e| e.row == on && matches!(e.ev.fact, Fact::Init { .. } | Fact::Borrow { kind: FactBorrowKind::Mut, .. }) && e.ev.place.as_ref().is_some_and(|w| w.local == q.local)));
                let gets = |n: &Name| -> Option<usize> { n.place.as_ref().and_then(|q| self.events.iter().filter(|e| matches!(e.ev.fact, Fact::Init { .. }) && (row..end).contains(&e.row) && e.ev.place.as_ref().is_some_and(|w| w.local == q.local)).map(|e| e.row).min()) };
                let mut others: Vec<Name> = vec![];
                for n in rows.iter().flat_map(|r| r.1.iter().chain(&r.2)) { if !all.contains(n) && !others.contains(n) { others.push(n.clone()); } }
                // (A loop that is being left has nothing more.)
                if !all.is_empty() || others.len() > 1 { others.retain(|n| n.text != "the loop"); }
                let mut more: Vec<Held> = vec![];
                for n in &others {
                    let on: Vec<bool> = rows.iter().map(|r| r.1.contains(n)).collect();
                    let (a, z) = (on.iter().position(|x| *x), on.iter().rposition(|x| *x));
                    let whole = a.zip(z).is_some_and(|(a, z)| on[a..=z].iter().all(|x| *x)) && !rows.iter().any(|r| r.2.contains(n));
                    let to = z.and_then(|z| rows.get(z + 1)).map(|r| r.0);
                    let from = a.filter(|a| *a > 0).map(|a| if fixed(n) { gets(n) } else { Some(rows[a].0).filter(|r| touched(n, *r)) });
                    let on = match (whole, from, to) {
                        (true, None, Some(b)) => self.line(b).map(Rows::Until),
                        // (Bound on the piece's own first row: there from the start.)
                        (true, Some(Some(g)), Some(b)) if g == row => self.line(b).map(Rows::Until),
                        (true, Some(Some(g)), None) if g == row => Some(Rows::All),
                        (true, Some(Some(g)), None) => self.line(g).map(Rows::From),
                        (true, Some(Some(g)), Some(b)) => self.line(g).zip(self.line(b)).map(|(g, b)| Rows::Between(g, b)),
                        _ => None,
                    }.unwrap_or(Rows::Perhaps);
                    match more.iter_mut().find(|h| h.on == on) { Some(h) => h.by.push(n.clone()), None => more.push(Held { by: vec![n.clone()], on }) }
                }
                let mut all = all;
                if let Some(i) = more.iter().position(|h| h.on == Rows::All) { all.extend(more.remove(i).by); }
                more.sort_by_key(|h| h.on == Rows::Perhaps);
                // (Somebody else can have it behind the loop.)
                if let ([one], [end_row]) = (&all[..], &ends.iter().flatten().map(|e| e.0).collect::<Vec<_>>()[..]) {
                    if one.text == "the loop" && closes.is_some_and(|o| o < *end_row && o >= row) {
                        longer = after.iter().map(|v| self.var(*v)).filter(|n| !others.contains(n)).collect();
                    }
                }
                names = all;
                let mut sure = Sure::Is;
                // (Nobody all along, and not sure when each has it: one of them at a time.)
                let together = rows.iter().any(|r| r.1.len() > 1);
                if names.is_empty() && (others.len() == 1 || !together && more.iter().any(|h| h.on == Rows::Perhaps)) { if others.len() > 1 { sure = Sure::InTurn; } names = others; more.clear(); }
                vec![borrowed(sure, Names::All(names.clone()), if reads { vec![] } else { more })]
            }
            _ => vec![borrowed(Sure::MayStill, Names::One(names.clone()), vec![])],
        };
        if !longer.is_empty() { first.push(Claim::CanKeep { who: Names::One(longer) }); }
        // The variables whose last uses end it, if that is all there is to it.
        let last: Vec<Name> = last.filter(|l| l.iter().all(|v| self.exists(*v, spot.0, spot.1.map(|b| b.start_location())))).into_iter().flatten().map(|v| self.var(v)).collect();
        let during = match over.and_then(|r| self.line(r)) { Some(n) => While::Line(n), None => match (ends.len(), ends.first().copied().flatten().and_then(|(r, on)| Some((self.line(r)?, on)))) {
            // (Only if no way leaves before.)
            (1, Some((n, false))) if self.reaches_always(here, &live.iter().flat_map(|i| spans[*i].ends.iter().copied()).collect::<Vec<_>>()) => While::Line(n),
            // (Read again only on a later pass: this one's borrow ends there.)
            (1, Some((n, true))) if self.printed.iter().find(|p| *p.1 == n).is_some_and(|p| !self.loop_begins(*p.0)) => While::Line(n),
            (1, Some((n, true))) => While::LoopOn(n),
            // (What the function gives back can keep it longer than the loop.)
            _ if live.iter().any(|i| self.in_the_caller(infos[*i].loan)) => While::Open,
            _ if after.is_empty() && matches!(&names[..], [n] if n.text == "the loop") => While::Loop,
            _ if last.is_empty() && dropped.len() == 1 => While::Dropped(self.var(*dropped.first()?)),
            // (The loop has it as well, whoever ends it behind the loop.)
            _ if last.is_empty() || names.iter().any(|n| n.text == "the loop") && !last.iter().any(|n| names.contains(n)) => While::Open,
            _ => While::Used(Names::One(last)),
        } };
        if reserved { return Some(Some(first.into_iter().chain([Claim::Reserved { what: x }]).collect())); }
        // A stronger borrow of it can begin before this one is over. (One of another
        // part ends the reading of the whole, but not this one's limits.)
        let during = if strong { during } else {
            let next = self.events.iter().filter(|e| e.row > row && e.row >= end).filter_map(|e| match &e.ev.fact { Fact::Borrow { loan, .. } => self.loan(*loan).filter(|l| l.kind != FactBorrowKind::Shared).and_then(|l| l.lender_place.as_ref()).filter(|q| p.contains(q) || q.contains(p)).map(|q| (e, q)), _ => None })
                .filter(|(e, _)| self.slips(here, e.ev.occurrence.at, &backs)).min_by_key(|(e, _)| e.row);
            match (next.and_then(|(e, q)| Some((self.line(e.row)?, q))), &during) {
                (Some((n, q)), While::Line(m)) if n < *m => if live.iter().any(|i| lenders[*i].contains(q) || q.contains(&lenders[*i])) { While::Line(n) } else { While::Open },
                _ => during,
            }
        };
        Some(Some(first.into_iter().chain([Claim::Restricted { what: x, during, limits }]).collect()))
    }

    /// A parameter that is a reference: what it points to is the caller's.
    fn in_the_callers_hands(&self, l: rustc_middle::mir::Local) -> bool { (1..=self.body.arg_count).contains(&l.as_usize()) }
    /// Its value can have been dropped by hand: rustc doesn't know.
    fn by_hand(&self, p: &PlaceId) -> bool { self.ty(p).and_then(|t| t.ty_adt_def()).is_some_and(|d| d.is_manually_drop()) }
    /// "any element of v": the place is one element of it.
    fn all_elements(&self, p: &PlaceId, at: Location) -> Option<Name> {
        let i = p.projection.iter().position(|s| matches!(s, EndProjection::Index(_) | EndProjection::ConstantIndex { .. } | EndProjection::Subslice { .. }))?;
        let whole = PlaceId { local: p.local, projection: p.projection[..i].to_vec() };
        Some(Name::of(p, format!("any element of {}", super::place::name(&self.exact_place(&whole, at)).trim_start_matches('*'))))
    }
    /// No variable of the source, and not what a closure captured either.
    fn temporary(&self, l: rustc_middle::mir::Local) -> bool {
        !self.facts.bindings.locals.contains_key(&l) && !(self.facts.kind == crate::facts::BodyKind::Closure && l.as_usize() == 1)
    }
    /// Its type has a lifetime: it can have held a borrow.
    fn has_lifetime(&self, p: &PlaceId) -> bool { self.body.local_decls[p.local].ty.walk().any(|a| matches!(a.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_)) || matches!(a.kind(), rustc_middle::ty::GenericArgKind::Type(t) if t.is_ref())) }
    /// "Isn't used any more" is about everything that still comes: nothing on the
    /// rows beside this line reads it, on no way, and no destructor of a value it
    /// is part of (which can read its fields).
    pub(super) fn surely_unused(&self, p: &PlaceId, line: usize, end: usize, one_way: bool) -> bool {
        // (A read behind a new value isn't one of this value.)
        let from: Vec<Location> = self.points.get(&line).into_iter().flatten().copied().collect();
        let read = !one_way && self.touches(p.local, |reads, writes| reads.iter().any(|r| (line + 1..=end).contains(&self.row_at(*r))
            && from.iter().any(|f| f != r && self.slips(*f, *r, &writes.iter().filter(|w| w.0 != *r).copied().collect::<Vec<_>>()))));
        let destructor = (0..p.projection.len()).map(|n| PlaceId { local: p.local, projection: p.projection[..n].to_vec() })
            .any(|q| self.ty(&q).and_then(|t| t.ty_adt_def()).is_some_and(|d| d.destructor(self.tcx).is_some()));
        !read && !destructor
    }
    /// What holds of a reference wherever it points.
    pub(super) fn plainly(&self, p: &PlaceId) -> Option<Vec<Claim>> {
        self.is_ref(p).then(|| self.noun(p)).flatten().map(|noun| vec![Claim::Is { what: self.place(Some(p), "", rustc_middle::mir::START_BLOCK.start_location()), noun }])
    }

    pub fn state(&self, seen: Seen<'_>, p: &PlaceId, col: &str, row: usize, spot: Option<Spot>, end: usize) -> Option<Vec<Claim>> {
        let x = Name::of(p, self.told_as(p.local, col));
        let t = self.thing(p);
        let mutable = self.body.local_decls[p.local].mutability.is_mut();
        if let Some(end) = self.let_ends(p.local).filter(|r| *r > row) {
            return self.line(end).map(|line| vec![Claim::NotInScope { what: x, line }]);
        }
        let spot = spot?;
        if self.temporary(p.local) && (1..=self.body.arg_count).contains(&p.local.as_usize()) { return Some(vec![Claim::NoName]); }
        if self.temporary(p.local) {
            if self.facts.iterators.iter().any(|i| i.storage == p.local) { return Some(vec![Claim::LoopItems]); }
            if !p.projection.is_empty() || t == "value" { return None; }
            let noun = t;
            return Some(vec![match self.content(p, spot, row) {
                Some(Told::One(Content::Parts(_))) => Claim::TemporaryPart { noun },
                _ => Claim::ThisIs { noun },
            }]);
        }
        if self.guard_reads(p, spot) { return Some(vec![Claim::GuardReads { what: x }]); }
        // (Its mark says whether the value is there; the paths only say why it isn't.)
        let there = matches!(seen.shows, Some(Shows::All | Shows::ReadOnly | Shows::Lent));
        if !there {
            let lacks = self.contents_line(seen, p, col, row, spot);
            if let Some(s) = if seen.shows.is_some() { lacks.flatten() } else { lacks? } { return Some(s); }
            match seen.shows {
                Some(Shows::NoValue) => return Some(vec![Claim::CantUse { what: x, until_new: false }]),
                Some(Shows::Partly) => return Some(vec![Claim::MayLack { what: x, ways: vec![Lacks::Parts(vec![], self.left_on(p, spot.0))], surely: false }]),
                _ => {}
            }
        }
        if let Some(s) = self.borrowed_line(seen, p, col, row, spot, end)? { return Some(s); }
        let reference = self.is_ref(p);
        if reference {
            let lenders = self.targets(p, Some(spot), row);
            let noun = self.noun(p)?;
            // (What borrows it, a closure say, can still use it.)
            if !self.read_again(p.local, spot) && seen.because.is_none_or(|b| b.is_empty()) && self.targets(&PlaceId::local(p.local), Some(spot), row).is_empty() {
                let anew = self.events_of(p.local).any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.contains(p)) && i.row > row && self.can_reach(spot.0, i.ev.occurrence.at));
                return Some(vec![Claim::NotUsedAnyMore { what: x, anew }]);
            }
            // (What the loop goes over can borrow more: that isn't what this points to.)
            let elements: Vec<_> = lenders.iter().filter(|(_, w)| w.starts_with("an element of ")).cloned().collect();
            let param = (1..=self.body.arg_count).contains(&p.local.as_usize());
            return Some(vec![match self.aims(p, spot, row, &lenders) {
                Some((to, inside)) => Claim::IsReference { what: x, into: inside || noun == "&str", noun, to: Names::One(names(&to)) },
                None if !elements.is_empty() => Claim::IsReference { what: x, noun, to: Names::One(names(&elements)), into: !elements.iter().all(|(q, _)| self.is_element(p, q) || self.ty(q).and_then(|t| t.peel_refs().ty_adt_def()).is_some_and(|d| d.did().is_local())) },
                None if lenders.is_empty() || param => Claim::Holds { what: x, owns: false, noun: Some(noun) },
                None => match self.borrows(p, &lenders, Some(spot), row) {
                    Some(b) if b.open.is_empty() && b.sure.len() > 1 => match self.one_of(p, &lenders, spot, row) {
                        Some(from) => Claim::ComesFromOneOf { what: x, noun, from },
                        None => return Some(vec![Claim::Is { what: x, noun }, Claim::KeepsBorrowed { what: b.sure }]),
                    },
                    Some(borrows) => Claim::IsBorrowing { what: x, noun, borrows },
                    None => Claim::Holds { what: x, owns: false, noun: Some(noun) },
                },
            }]);
        }
        let (owns, noun) = (self.needs_drop(p), known(&t));
        let whole = p.projection.is_empty();
        let keeps = if whole { self.targets(p, Some(spot), row) } else { vec![] };
        if let Some(borrows) = self.borrows(p, &keeps, Some(spot), row) { return Some(vec![Claim::HoldsBorrowing { what: x, owns, noun, borrows }]); }
        // Its borrow is over: another use would have to keep it alive.
        if whole && !self.is_copy(p) && !self.needs_drop(p) && self.has_lifetime(p) && !self.read_again(p.local, spot) {
            let anew = self.events_of(p.local).any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.contains(p)) && self.can_reach(spot.0, i.ev.occurrence.at));
            return Some(vec![Claim::NotUsedAnyMore { what: x, anew }]);
        }
        let behind = p.projection.contains(&EndProjection::Deref);
        if behind && self.through(p).is_some() && !self.read_again(p.local, spot) && !self.in_the_callers_hands(p.local) {
            let anew = self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { reassign: true, .. }) && i.ev.place.as_ref() == Some(&PlaceId::local(p.local)) && self.can_reach(spot.0, i.ev.occurrence.at));
            return Some(vec![Claim::NotUsedAnyMore { what: self.root(p), anew }]);
        }
        // (`_: String`: nothing in the body can name it.)
        let can = if (1..=self.body.arg_count).contains(&p.local.as_usize()) && !self.declared.contains_key(&p.local) { None } else if mutable && !behind { Some(Claim::CanChange { through: None }) }
            else if behind { match self.through(p) {
                Some((r, true)) => Some(Claim::CanChange { through: Some(r) }),
                Some((r, false)) if !self.has_cell(p) => Some(Claim::OnlyReads { because: r }),
                _ => None,
            } }
            else { Some(Claim::NotMut { what: self.root(p), cell: self.has_cell(p) || self.shares(p) }) };
        Some(std::iter::once(Claim::Holds { what: x, owns, noun }).chain(can).collect())
    }
}
