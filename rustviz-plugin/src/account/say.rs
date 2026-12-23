//! What there is to say: finds out the parts of every sentence, for each kind
//! of event (`event`) and state (`state`), and hands them on as claims. The
//! words are in `claim`.
use super::*;
use super::claim::{Caller, By, Claim, How, Limits, Name, Then, To as Goal};
use super::paths::Point;
use super::ways::{Content, Span, Spot, Told};
use super::points::To;
use crate::facts::marks::Shows;
use crate::facts::{table::Init, type_parts, EndProjection, Fact, FactBorrowKind, FactDest, LentKind, LoanInfo, LoanSource};
use rustc_middle::ty::TyKind;
use std::collections::BTreeSet;

/// What is known of a piece of a line: what its mark says (its state's edge,
/// loans and reasons), and the facts' own sample there.
#[derive(Clone, Copy, Default)]
pub(super) struct Seen<'a> { pub state: Option<&'a State>, pub because: Option<&'a [crate::facts::marks::Because]>, pub shows: Option<Shows> }

/// What happens to the variable that kept a borrow last, so that it ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fate {
    /// Not read again. `anew`: it gets another value later.
    LastUse { anew: bool },
    /// It, or a place in it, gets a new value.
    NewValue,
    /// The new value brought this borrow, and nobody reads it.
    NewUnused,
    Dropped,
    Scope,
    /// It exists only on other ways than this one.
    Elsewhere,
}

/// How the event's place lies to the column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Rel { Is, Part, Whole, Behind }

/// A type's name, if it has one a reader would know.
fn known(noun: &str) -> Option<String> { (noun != "value").then(|| noun.to_owned()) }
fn call(name: &str) -> Option<&str> { name.strip_suffix("()").filter(|n| !n.starts_with('<')) }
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
    pub(super) fn place(&self, p: Option<&PlaceId>, written: &str, at: Location) -> Name {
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
    /// A place by its exact name.
    pub(super) fn named(&self, p: &PlaceId, at: Location) -> Name { Name::of(p, super::place::name(&self.exact_place(p, at))) }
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
    /// How many fields of this variable's struct can hold a borrow.
    fn fields_with_lifetime(&self, v: rustc_middle::mir::Local) -> usize {
        let has = |t: rustc_middle::ty::Ty<'tcx>| t.walk().any(|a| matches!(a.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_)));
        match self.body.local_decls[v].ty.peel_refs().kind() {
            TyKind::Adt(d, args) if d.is_struct() => d.all_fields().filter(|f| has(self.tcx.type_of(f.did).instantiate(self.tcx, args).skip_norm_wip())).count(),
            TyKind::Tuple(f) => f.iter().filter(|t| has(*t)).count(),
            _ => 1,
        }
    }
    /// There is a mutable reference in a value of this type.
    fn has_mut(&self, t: rustc_middle::ty::Ty<'tcx>, deep: usize) -> bool {
        match t.kind() {
            TyKind::Ref(_, to, m) => m.is_mut() || self.has_mut(*to, deep),
            TyKind::Tuple(f) => f.iter().any(|t| self.has_mut(t, deep)),
            TyKind::Array(t, _) | TyKind::Slice(t) => self.has_mut(*t, deep),
            TyKind::Adt(d, args) => deep > 0 && (args.types().any(|t| self.has_mut(t, deep - 1)) || d.did().is_local() && d.all_fields().any(|f| self.has_mut(self.tcx.type_of(f.did).instantiate(self.tcx, args).skip_norm_wip(), deep - 1))),
            _ => false,
        }
    }
    /// (What it holds a `&mut` or a cell of can change without its `mut`.)
    pub(super) fn not_mut(&self, p: &PlaceId) -> Option<Claim> {
        (!self.has_cell(p) && !self.shares(p) && !self.ty(p).is_some_and(|t| self.has_mut(t, 4))).then(|| Claim::NotMut { what: self.root(p) })
    }
    /// `Rc` and `Arc`: a clone shares the value.
    fn shares(&self, p: &PlaceId) -> bool {
        self.ty(p).and_then(|t| t.ty_adt_def()).is_some_and(|d| [rustc_span::sym::Rc, rustc_span::sym::Arc].iter().any(|s| self.tcx.is_diagnostic_item(*s, d.did())))
    }
    /// The place a plain assignment takes its value from.
    pub(super) fn assigned_from(&self, at: Location) -> Option<PlaceId> {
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
    /// What a value surely borrows, whatever way was taken. Nothing if no lender is sure.
    pub(super) fn borrows(&self, holder: &PlaceId, of: &[(PlaceId, Name)], spot: Option<Spot>, row: usize) -> Option<Vec<Name>> {
        // (A lender without a name of the source: that it borrows, its lines show.)
        if of.is_empty() || of.iter().any(|(_, n)| n.contains('?')) { return None; }
        let spans: Vec<Vec<Span>> = of.iter().map(|(q, _)| self.lender_spans(q)).collect();
        let told = self.points_lent(holder, &spans, spot?, row)?;
        let hit = |i: usize, t: &To| matches!(t, To::At(q) | To::In(q) | To::Via(q) if q.contains(&of[i].0) || of[i].0.contains(q));
        // Per path: the loans that are there and that its references can come
        // from. All of them stay borrowed, wherever it points.
        let ways: Vec<BTreeSet<usize>> = told.any().into_iter().map(|(lent, sets)| lent.iter().copied()
            .filter(|i| sets.iter().any(|s| s.iter().any(|t| hit(*i, t) || matches!(t, To::Unknown | To::Tied)) || !s.iter().all(|t| *t == To::Literal) && !s.iter().any(|t| (0..of.len()).any(|j| hit(j, t))))).collect()).collect();
        let all: BTreeSet<usize> = (0..of.len()).filter(|i| ways.iter().all(|w| w.contains(i))).collect();
        let some: BTreeSet<usize> = ways.iter().flatten().copied().filter(|i| !all.contains(i)).collect();
        if !some.is_empty() && all.is_empty() { return None; }
        Some(all.iter().map(|i| of[*i].1.clone()).collect())
    }
    /// Who gets what this body returns.
    pub(super) fn caller(&self) -> Caller {
        if self.facts.kind != crate::facts::BodyKind::Closure { return Caller::OfFunction; }
        Caller::OfClosure
    }
    /// A function's name, told apart from a variable of that name.
    pub(super) fn function(&self, f: &str) -> String {
        let base = |n: &str| n.trim_end_matches(|c: char| ('₀'..='₉').contains(&c) || c == '\u{e000}').to_owned();
        if self.declared.keys().any(|l| self.facts.bindings.locals.get(l).is_some_and(|n| base(n) == f)) { format!("{f}()") } else { f.to_owned() }
    }
    /// What stays borrowed when a borrow through this variable goes on in the
    /// caller: a reference isn't what it points to.
    pub(super) fn behind_it(&self, root: &Name, p: &PlaceId) -> Name {
        let v = PlaceId::local(p.local);
        if self.is_ref(&v) { Name { text: format!("what {root} points to"), place: Some(PlaceId { local: p.local, projection: vec![EndProjection::Deref] }) } }
            else if self.has_lifetime(&v) { Name { text: format!("what {root} borrows"), place: Some(v) } } else { root.clone() }
    }
    /// What stays borrowed when this reference goes to the caller: all behind the variable only if the
    /// result has the variable's own lifetime (`fn first(&self) -> &str`); else what the field points to
    /// (`fn first(&self) -> &'a str`, the struct's).
    pub(super) fn goes_out_from(&self, p: &PlaceId, at: Location) -> Name {
        let v = PlaceId::local(p.local);
        if p.projection.is_empty() || !self.is_ref(p) || !self.is_ref(&v) || self.gives_own_lifetime(p.local) { return self.behind_it(&self.root(p), p); }
        Name { text: format!("what {} points to", self.place(Some(p), "", at)), place: Some(PlaceId { local: p.local, projection: p.projection.iter().cloned().chain([EndProjection::Deref]).collect() }) }
    }
    /// The function's result has the lifetime of this parameter's reference, or one that it must outlive.
    fn gives_own_lifetime(&self, v: rustc_middle::mir::Local) -> bool {
        use rustc_middle::ty::GenericArgKind;
        if !(1..=self.body.arg_count).contains(&v.as_usize()) || self.facts.kind == crate::facts::BodyKind::Closure { return true; }
        let sig = self.tcx.fn_sig(self.facts.def_id).instantiate_identity().skip_norm_wip().skip_binder();
        let Some(TyKind::Ref(own, ..)) = sig.inputs().get(v.as_usize() - 1).map(|t| t.kind()) else { return true };
        let has = |r: &str| sig.output().walk().any(|a| matches!(a.kind(), GenericArgKind::Lifetime(o) if format!("{o:?}") == r));
        let own = format!("{own:?}");
        has(&own) || self.tcx.predicates_of(self.facts.def_id).instantiate_identity(self.tcx).predicates.iter().any(|p| matches!(p.skip_normalization().kind().skip_binder(), rustc_middle::ty::ClauseKind::RegionOutlives(o) if format!("{:?}", o.0) == own && has(&format!("{:?}", o.1))))
    }
    /// Where a reference points: "to a or b", "into v". Nothing if some way
    /// here gave it a value nobody can name.
    pub(super) fn aims(&self, p: &PlaceId, spot: Spot, row: usize, lenders: &[(PlaceId, Name)]) -> Option<(Vec<(PlaceId, Name)>, bool)> {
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
    pub(super) fn behind(&self, e: &Event<'_>) -> Option<Spot> {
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
    /// What a value borrows here: the lenders of the loans that its
    /// variable keeps alive. A reference made through another one counts
    /// for what that one points to.
    pub(super) fn targets(&self, p: &PlaceId, spot: Option<Spot>, row: usize) -> Vec<(PlaceId, Name)> {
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
            // (Of several fields with a lifetime, which one has it, only a write into it says.)
            if !p.projection.is_empty() && self.fields_with_lifetime(p.local) > 1 && !sets.as_ref().is_some_and(|t| t.any().into_iter().flatten().flatten().any(|t| matches!(t, To::At(o) | To::In(o) | To::Via(o) if o.contains(&q) || q.contains(o)))) { continue; }
            if let (Some(t), Some(w)) = (&sets, &whole) {
                let hits = |s: &BTreeSet<To>| s.iter().all(|t| matches!(t, To::At(o) | To::In(o) if o.contains(&q) || q.contains(o))) && !s.is_empty();
                let own = t.any().into_iter().flatten().any(|s| s.iter().any(|t| matches!(t, To::At(o) | To::In(o) | To::Via(o) if o.contains(&q) || q.contains(o))));
                if !own && w.any().into_iter().flatten().any(hits) { continue; }
            }
            // A loop's variable points to one element of what the loop goes over.
            if self.is_ref(p) && self.facts.iterators.iter().any(|i| (i.direct_items || i.slice_iter) && i.bindings.iter().any(|b| b.local == p.local && (b.loans.contains(&l.loan) || i.loans.contains(&l.loan)))) && self.has_elements(&q) && self.is_element(p, &q) {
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
    /// Something later gives this variable a new value.
    pub(super) fn refilled(&self, e: &Event<'_>, p: &PlaceId) -> bool {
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
    /// A reference that is copied: "the &str behind name", as a number is told.
    fn copied_ref(&self, r: &PlaceId) -> Name {
        let front = r.projection.split_last().filter(|(l, _)| **l == EndProjection::Deref).map(|(_, q)| PlaceId { local: r.local, projection: q.to_vec() }).filter(|q| q.projection.last() != Some(&EndProjection::Deref));
        match (front, self.noun(r)) {
            (Some(q), Some(n)) if n != "value" => Name::of(r, format!("the {} behind {}", n.split_once(' ').filter(|x| x.1 == "reference").map_or(n.as_str(), |x| x.1), self.in_code(&q))),
            _ => self.in_code(r),
        }
    }
    /// The function's name, if the source shows it at this call.
    pub(super) fn called<'n>(&self, name: &'n str, at: Location) -> Option<&'n str> {
        use rustc_middle::mir::{CallSource, TerminatorKind};
        // (rustc knows a written call from an operator's.)
        if self.body.stmt_at(at).right().is_some_and(|t| matches!(&t.kind, TerminatorKind::Call { call_source, .. } if *call_source != CallSource::Normal)) { return None; }
        let span = self.body.source_info(at).span.source_callsite();
        let text = self.tcx.sess.source_map().span_to_snippet(span).unwrap_or_default();
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        text.match_indices(name).any(|(i, _)| !word(text[..i].chars().next_back()) && !word(text[i + name.len()..].chars().next())).then_some(name)
    }
    /// On every way here the place got a variant without fields last (`None`).
    pub(super) fn bare_before(&self, p: &PlaceId, at: Location) -> bool { self.left.empty_before(p, at, &|b| self.preds(b)) }


    /// 13, 14, 16, 17: what an event of a loan says. No loan, no sentence.
    pub(super) fn lends(&self, e: &Event<'_>) -> Vec<Claim> {
        match &e.ev.fact {
            Fact::Borrow { loan, .. } => self.borrow_for(e, *loan, e.row, None).unwrap_or_default(),
            // (The caller's own loan in a reference parameter: the caller knows when it ends.)
            Fact::BorrowEnd { loan, .. } if self.facts.loans.iter().any(|l| l.loan == *loan && l.source == LoanSource::Caller) => vec![],
            Fact::BorrowEnd { loan, why, .. } => self.borrow_over(e, loan, why).into_iter().collect(),
            _ => vec![],
        }
    }
    /// Who had the loan that ends here.
    pub(super) fn ending_holder(&self, e: &Event<'_>, l: &LoanInfo) -> Option<rustc_middle::mir::Local> { self.ending_by(e, l).map(|x| x.0) }
    fn borrow_over(&self, e: &Event<'_>, loan: &usize, why: &str) -> Option<Claim> {
        let l = self.loan(*loan)?;
        // (Only the function's part of it ends: the caller has it.)
        if self.in_the_caller(*loan) && self.gives_back() { return None; }
        if self.one_line(l) || self.copied(l).is_some() || why == "non-returning call" { return None; }
        let x = self.place(self.lent_place(l).as_ref(), &l.lender, l.issue?);
        if self.outlived(e, l) || self.into_a_panic(e) { return None; }
        // (Its variable takes the same borrow again on this row: nothing has ended.)
        let holder = self.keeper(l).map(|k| k.local);
        let anew = holder.is_some() && self.events.iter().any(|n| n.row == e.row && matches!(n.ev.fact, Fact::Borrow { loan, .. } if (loan != l.loan || holder.and_then(|h| self.declared_on(h)) != Some(e.row)) && self.loan(loan).is_some_and(|o| o.kind == l.kind && o.lender_place == l.lender_place && self.keeper(o).map(|k| k.local) == holder)) && self.can_reach(self.point(e.ev).0, n.ev.occurrence.at));
        if anew && self.ending_by(e, l).is_some_and(|(_, f)| matches!(f, Fate::NewValue | Fate::LastUse { .. } | Fate::NewUnused)) && l.issue.is_some_and(|at| self.row_at(at) == e.row) { return None; }
        // (The iterator of a `for` loop has it as well: only leaving the loop ends it.)
        let left = self.loop_has(&[l.loan], (self.point(e.ev).0, None)) && !self.exhausted(e.ev);
        let mut last = match self.ending_by(e, l) { Some((v, Fate::LastUse { anew: false })) if !(left && self.loop_over(l, e)) => Some(v), _ => None };
        // (Two had it to the end: neither alone is the reason.)
        if last.is_some() {
            let end = self.point(e.ev);
            // (Who still has it where this row begins, and isn't read behind it.)
            let start = self.points.get(&e.row).into_iter().flatten().filter(|p| **p != end.0 && self.goes_on((**p, None), end.0, &[])).copied().collect::<Vec<_>>();
            let start = start.iter().copied().find(|p| start.iter().all(|o| o == p || self.goes_on((*p, None), *o, &[])));
            let both = start.map(|p| self.named_keepers(l.loan, (p, None))).into_iter().flatten().filter(|v| self.read_on(*v, e.row) && !self.next_of(end).into_iter().any(|s| self.read_again(*v, (s, None)))).count();
            if both > 1 { last = None; }
        }
        let (how, of) = (how(l.kind), vec![x]);
        // On every way that comes here, or only on some.
        match self.lent(&self.ending(l, e), (self.point(e.ev).0, None), e.row) {
            Some(Told::One(false)) => None,
            // (It ended there already, on a way without a mark of its own.)
            Some(Told::One(true)) | None if self.decided_above(e.ev, e.row).is_some() => Some(Claim::NotBorrowedAfter { of }),
            Some(Told::One(true)) | None => Some(Claim::BorrowEnds { last: last.map(|v| self.var(v)), how, of }),
            // (Through a reference rustc keeps no borrow: nothing to say of a way without it.)
            Some(Told::Split(_) | Told::Mixed(_)) if !self.is_tracked(l.loan) => None,
            Some(Told::Split(_) | Told::Mixed(_)) if self.others_left(l, e) => Some(Claim::MayEnd { how, of }),
            Some(Told::Split(_) | Told::Mixed(_)) if !self.in_force(l.loan, (self.point(e.ev).0, None)) => None,
            Some(Told::Split(_) | Told::Mixed(_)) => {
                // (On another way through here it goes on: right behind this point, or into a loop's next pass.)
                let row: Vec<Location> = self.points.get(&e.row).into_iter().flatten().copied().collect();
                let mut behind: Vec<Spot> = self.next_of(self.point(e.ev)).into_iter().map(|n| (n, None)).collect();
                behind.extend(self.backs().iter().filter(|(b, _)| row.iter().any(|q| self.slips(*q, self.body.terminator_loc(*b), &[]))).map(|(_, head)| (head.start_location(), None)));
                let goes_on = self.facts.loans.iter().filter(|o| o.lender_place.is_some() && o.lender_place == l.lender_place).any(|o| behind.iter().any(|s| self.in_force(o.loan, *s)));
                Some(if goes_on { Claim::MayEnd { how, of } } else { Claim::NotBorrowedAfter { of } })
            }
        }
    }

    /// Only on the way of a failed assert, or of another call that never
    /// returns, although the function does.
    fn into_a_panic(&self, e: &Event<'_>) -> bool {
        let (at, to) = self.point(e.ev);
        self.no_way_back(to.map_or(at, |b| b.start_location())) && !self.no_way_back(Location::START)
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
            if same(&|i| matches!(i.ev.fact, Fact::Init { reassign: true, .. }) && i.ev.place.as_ref().is_some_and(|w| w != q && w.contains(q))).is_some() {
                return Some(Fate::NewValue);
            }
        }
        if same(&|i| matches!(i.ev.fact, Fact::Drop { .. }) && i.ev.place.as_ref().is_some_and(|p| p.local == v)).is_some() { return Some(Fate::Dropped); }
        // Its own place, not one behind a reference in it.
        let own = |p: &PlaceId| p.local == v && (0..p.projection.len()).all(|i| p.projection[i] != EndProjection::Deref || !self.is_ref(&PlaceId { local: v, projection: p.projection[..i].to_vec() }));
        let brought = l.and_then(|l| self.issue_point(l)).is_some_and(|i| self.events_in(e.row).iter().any(|n| matches!(n.ev.fact, Fact::Init { reassign: true, .. }) && n.row == e.row && n.ev.place.as_ref().is_some_and(own)
            && self.goes_on(i, n.ev.occurrence.at, &[]) && (n.ev.occurrence.at == at || self.goes_on(self.point(n.ev), at, &[i])) && self.row_of_point(i) == Some(e.row)));
        let used = || l.and_then(|l| self.issue_point(l)).is_some_and(|i| self.touches(v, |reads, _| reads.iter().any(|r| self.goes_on(i, *r, &[]) && (*r == at || self.goes_on((*r, None), at, &[i])))));
        if brought && !used() && !self.next_of(self.point(e.ev)).into_iter().any(|l| self.read_again(v, (l, None))) { return Some(Fate::NewUnused); }
        if same(&|i| matches!(i.ev.fact, Fact::Init { reassign: true, .. }) && i.ev.place.as_ref().is_some_and(own)).is_some() { return Some(Fate::NewValue); }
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
        // (Behind a reference that goes: the borrow doesn't need the reference itself, and isn't over with it.)
        if gone && q.projection.contains(&EndProjection::Deref) { return true; }
        gone && self.named_keepers(l.loan, (at, None)).iter().any(|v| *v != q.local && self.next_of(self.point(e.ev)).into_iter().any(|s| self.read_again(*v, (s, None))))
    }
    fn row_of_point(&self, p: Point) -> Option<usize> { self.events_on(p).next().map(|e| e.row) }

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
    /// The lines on which these parts of it can have moved out before this point.
    pub(super) fn left_on(&self, p: &PlaceId, parts: &BTreeSet<&PlaceId>, spot: Spot) -> Vec<usize> {
        // (On an edge: what its own instruction did is done.)
        let before = |e: &Event<'_>, filled: &[Point]| spot.1.is_some() && Self::site(e.ev) == spot.0 || self.goes_on(self.point(e.ev), spot.0, filled);
        let filled = |q: &PlaceId, at: Location| self.events_of(p.local).filter(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.occurrence.at != at && i.ev.place.as_ref().is_some_and(|w| w.contains(q))).map(|i| self.point(i.ev)).collect::<Vec<_>>();
        self.events_of(p.local).filter(|e| matches!(e.ev.fact, Fact::Move { .. })).filter_map(|e| Some((e, e.ev.place.as_ref()?))).filter(|(_, q)| parts.contains(q))
            .filter(|(e, q)| before(e, &filled(q, e.ev.occurrence.at))).filter_map(|(e, _)| self.line(self.row_at(e.ev.occurrence.at))).collect::<BTreeSet<_>>().into_iter().collect()
    }
    pub(super) fn parts(&self, q: &BTreeSet<(PlaceId, String)>, at: Location) -> Vec<Name> {
        let mut out: Vec<(Name, usize)> = vec![];
        for (q, path) in q { let w = self.place(Some(q), path, at); match out.iter_mut().find(|o| o.0 == w) { Some(o) => o.1 += 1, None => out.push((w, 1)) } }
        // (Parts without names of their own: how many of them.)
        out.into_iter().map(|(w, n)| match w.strip_prefix("one of the ").filter(|_| n > 1).map(|r| format!("{n} of the {r}")) { Some(text) => Name { text, place: w.place }, None => w }).collect()
    }


    /// Who takes a value at this call, in the source's words.
    pub(super) fn callee(&self, name: &str, at: Location) -> Option<String> {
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
    /// Where a move brings the value.
    pub(super) fn goes(&self, e: &Event<'_>, to: &str, x: &str) -> Goal {
        // What MIR does with it here: it can go into a closure or a larger value first.
        let into = self.body[e.ev.occurrence.at.block].statements.get(e.ev.occurrence.at.statement_index).and_then(|s| match &s.kind {
            rustc_middle::mir::StatementKind::Assign(a) => match &a.1 { rustc_middle::mir::Rvalue::Aggregate(k, _) => Some((matches!(**k, rustc_middle::mir::AggregateKind::Closure(..)), a.0.local == rustc_middle::mir::RETURN_PLACE)), _ => None },
            _ => None,
        });
        let new = Goal::New { noun: None };
        // (`n as u64`: what goes on is another value.)
        if self.is_cast(e.ev.occurrence.at) { return new; }
        if to == "<return>" { return match into { Some((true, _)) => Goal::Into("the closure".into()), Some(_) => new, None if self.wrapped(e.ev.occurrence.at) => new, None => Goal::Place(self.caller().to_string().into()) }; }
        let target = self.target(e, to);
        match (&e.ev.dest, target) {
            (Some(FactDest::ClosurePlace(_) | FactDest::ClosureCall(_)), _) => Goal::Into("the closure".into()),
            (Some(FactDest::Scrutinee(_)), _) => Goal::Into("the match".into()),
            (Some(FactDest::Call(_) | FactDest::Temporary(_) | FactDest::Operand(_)) | None, _) if self.of_a_macro(e.ev.occurrence.at).is_some() => self.of_a_macro(e.ev.occurrence.at).unwrap(),
            (Some(FactDest::Call(_)), Some(_)) if into.is_some_and(|i| i.0) => Goal::Into("the closure".into()),
            (Some(FactDest::Call(_)), Some(_)) if self.wrapped(e.ev.occurrence.at) => new,
            (Some(FactDest::Call(_)), Some(t)) => Goal::Into(if t.trim_matches(['(', ')']) == x { "this call".into() } else { t.text }),
            (_, Some(t)) => Goal::Place(t),
            _ => new,
        }
    }
    /// This statement, or the next one that uses what it copies, makes a value of another type of it.
    pub(super) fn is_cast(&self, at: Location) -> bool {
        use rustc_middle::mir::{CastKind, Rvalue, StatementKind};
        let block = &self.body[at.block].statements;
        let cast = |r: &Rvalue<'_>| matches!(r, Rvalue::Cast(k, ..) if !matches!(k, CastKind::PointerCoercion(..)));
        let Some(StatementKind::Assign(a)) = block.get(at.statement_index).map(|s| &s.kind) else { return false };
        cast(&a.1) || a.0.as_local().filter(|l| !self.facts.bindings.locals.contains_key(l)).is_some_and(|l| block.iter().skip(at.statement_index + 1).any(|s| matches!(&s.kind, StatementKind::Assign(b) if cast(&b.1) && matches!(&b.1, Rvalue::Cast(_, o, _) if o.place().and_then(|p| p.as_local()) == Some(l)))))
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
    pub(super) fn wrap(&self, at: Location) -> Option<String> {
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
    /// The closure or `async` block a macro of the program's makes here.
    fn of_a_macro(&self, at: Location) -> Option<Goal> {
        use rustc_middle::mir::{AggregateKind, Rvalue, StatementKind};
        let s = self.body[at.block].statements.get(at.statement_index)?;
        let StatementKind::Assign(a) = &s.kind else { return None };
        let Rvalue::Aggregate(kind, _) = &a.1 else { return None };
        let kind = match **kind { AggregateKind::Closure(..) => "closure", AggregateKind::Coroutine(..) => "`async` block", _ => return None };
        crate::body_columns::own_macro(s.source_info.span).map(|_| Goal::Into(format!("the {kind}")))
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
    /// The loop that kept this loan can't ask for another element any more.
    fn loop_over(&self, l: &LoanInfo, e: &Event<'_>) -> bool {
        let from = e.ev.occurrence.successor.unwrap_or(e.ev.occurrence.at);
        self.facts.iterators.iter().any(|i| (i.loans.contains(&l.loan) || i.bindings.iter().any(|b| b.loans.contains(&l.loan))) && !self.can_reach(from, i.next)
            // (It had begun: a way that never comes to the loop ends no loop.)
            && self.can_reach(i.next, e.ev.occurrence.at))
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
        // (A field only if the borrow is written into it. By its lifetime any field with that one can have it: then the whole variable.)
        named.filter(|p| p.local == v).cloned().or(Some(PlaceId::local(v)))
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
        if !self.body.local_decls.iter().any(|d| d.is_ref_for_guard() && d.source_info.span.source_callsite() == own.source_callsite()) { return false; }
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
                return Some(self.goes_back(self.goes_out_from(&r, at), how(l.kind)));
            }
            // (rustc copies the reference itself here: no new borrow.)
            let real = self.body[at.block].statements.get(at.statement_index).is_some_and(|s| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if matches!(a.1, rustc_middle::mir::Rvalue::Ref(..))));
            if !real && !returned {
                let what = self.place(Some(&r), "", at);
                return Some(vec![match (by, keeper) { (Some(f), _) => Claim::CopiedTo { what, to: f.into(), into: true }, (_, Some(to)) => Claim::CopiedTo { what, to, into: false }, _ => Claim::Reads { what } }]);
            }
            if returned { return Some(self.goes_back(self.goes_out_from(&r, at), how(l.kind))); }
            if let (Some(f), true) = (&by, self.handed_over(l)) { return Some(vec![Claim::CopiedTo { what: self.copied_ref(&r), to: f.as_str().into(), into: true }]); }
            // (A variable gets the same reference once more: nothing new is borrowed.)
            if let (None, Some(k)) = (&by, self.keeper(l)) {
                let who = self.keeper_name(&k, at);
                // (Where the variable has it: behind the write.)
                let written = self.events.iter().find(|i| i.row == e.row && matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|p| p.local == k.local) && self.can_reach(at, i.ev.occurrence.at));
                // (It arrives only later: where the `let` ends.)
                if written.is_none() { return Some(vec![Claim::CopiedTo { what: self.copied_ref(&r), to: self.root(&k), into: true }]) }
                return Some(std::iter::once(Claim::SameReference { who, noun: self.ty(l.lender_place.as_ref()?).map(|t| if t.is_str() { "text".into() } else { self.noun(l.lender_place.as_ref().unwrap()).filter(|n| n != "value").unwrap_or_else(|| "value".into()) })?, like: self.in_code(&r) }).collect());
            }
        }
        // (A guard looks at what its pattern found: a number is only read.)
        if self.for_a_guard(at) {
            let p = l.lender_place.as_ref()?;
            // (rustc makes this reference for every variable of the pattern: only one the guard reads is told.)
            let looks = self.body[at.block].statements.get(at.statement_index).is_some_and(|s| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if self.guard_uses(a.0.local)));
            // (What it calls on it has its own borrow. The reference itself nobody wrote.)
            return looks.then(|| vec![Claim::Reads { what: self.place(Some(p), &l.lender, at) }]);
        }
        let x = self.place(self.lent_place(l).as_ref().or(e.ev.place.as_ref()), &l.lender, at);
        let how = how(l.kind);
        let lender = || l.lender_place.as_ref().map_or(x.clone(), |p| {
            // (Behind a shared reference in it, only what that one points to: `&self.labels[0]`.)
            let own = (1..p.projection.len()).rev().filter(|n| p.projection[*n] == EndProjection::Deref).map(|n| PlaceId { local: p.local, projection: p.projection[..n].to_vec() })
                .find(|q| self.ty(q).is_some_and(|t| matches!(t.kind(), TyKind::Ref(_, _, m) if m.is_not())));
            match own { Some(q) => Name { text: format!("what {} points to", self.place(Some(&q), "", at)), place: None }, None => self.behind_it(&self.root(p), p) }
        });
        let comes_back = || l.lender_place.as_ref().is_some_and(|p| p.projection.contains(&EndProjection::Deref) && (1..=self.body.arg_count).contains(&p.local.as_usize())
            && self.is_ref(&PlaceId::local(p.local)) && self.gives_back() && self.handed_back(at, p.local));
        // (Through a raw pointer rustc follows nothing: what the caller gets keeps nothing borrowed.)
        let raw = l.lender_place.as_ref().is_some_and(|p| (0..p.projection.len()).any(|i| self.ty(&PlaceId { local: p.local, projection: p.projection[..i].to_vec() }).is_some_and(|t| t.is_raw_ptr())));
        if raw && (returned || comes_back()) { return Some(vec![self.caller_gets()]); }
        // (A `?` or an arm between: only some of what the caller gets has it.)
        if returned && !self.straight_back(at) || self.caller() != Caller::OfFunction && (returned || comes_back()) { return Some(vec![self.caller_gets()]); }
        if returned || comes_back() {
            let (what, root) = (x.clone(), lender());
            let into = x.front();
            let out = PlaceId::local(rustc_middle::mir::RETURN_PLACE);
            if !self.is_ref(&out) { return Some(vec![Claim::ResultBorrows { what, how, root }]); }
            // (What the caller gets can be read only, `&*x`: the borrow is the loan's kind all the same.)
            return Some(vec![Claim::ResultBorrows { what: into, how, root }]);
        }
        // (An arrow to a variable of an arm further down: that one gets the reference there.)
        if let (Some(t), true) = (to.filter(|t| !self.exists_at(*t, e.ev)), line > e.row) {
            return Some(vec![Claim::ArmGets { who: self.var(t), what: x, line: self.line(e.row)? }]);
        }
        let made = |by: By, then: Then| Claim::BorrowMade { by, what: x.clone(), how, then };
        // (`&mut |_| count += 1`: the closure has it, the call gets the closure.)
        if keeper.is_none() && !returned && self.captured_in(l).is_some() {
            return Some(vec![made(By::Call("the closure".into()), Then::Made)]);
        }
        let called = x.strip_prefix("what ").and_then(|w| w.strip_suffix(" points to")).unwrap_or(&x);
        if by.as_deref().map(|f| f.trim_matches(['(', ')'])) == Some(called.trim_start_matches('*')) { return Some(vec![made(By::ThisLine, Then::Made)]); }
        // (`for word in &words`: the loop's own borrow, whoever keeps a value of it.)
        if (by.as_deref() == Some("the for loop") && self.facts.iterators.iter().any(|i| i.loans.contains(&l.loan)) || by.is_some() && self.for_a_loop(l)) && !self.looped(l) {
            return Some(vec![match by { Some(by) if by != "the for loop" => made(By::Call(by), Then::For(vec!["the for loop".into()])), _ => made(By::ForLoop, Then::Made) }]);
        }
        if self.looped(l) {
            return Some(vec![match by { Some(by) if by != "the for loop" => made(By::Call(by), Then::For(vec!["the for loop".into()])), _ => made(By::ForLoop, Then::Made) }]);
        }
        if inside {
            let call = by.filter(|_| self.one_line(l)).map(|f| made(By::Call(f), self.the_calls_own(l)));
            return Some(call.into_iter().chain([Claim::Changes { what: Name { text: format!("the value inside {x}"), place: x.place.clone() } }]).collect());
        }
        // The holder gets it only later: in an arm, or behind this row.
        let later = self.keeper(l).filter(|_| part.is_none()).filter(|c| {
            let sites: Vec<&Event<'_>> = self.events_of(c.local).filter(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref().is_some_and(|q| q.contains(c) || c.contains(q))
                && self.can_reach(at, i.ev.occurrence.at)).collect();
            !sites.is_empty() && sites.iter().all(|i| i.row > e.row || self.waits(i, c.local).is_some())
        });
        if let Some(c) = later {
            return Some(vec![match by { Some(f) => made(By::Call(f), Then::For(vec![self.root(&c)])), None => made(By::ThisLine, Then::Made) }]);
        }
        // (`let (a, b) = v.split_at_mut(2)`: both have it. So do a call's result and
        // what the call stored it in.)
        let local = self.keeper(l).map(|c| c.local);
        let at_once: Vec<rustc_middle::mir::Local> = self.points.get(&e.row).into_iter().flatten().filter(|p| self.goes_on((at, None), **p, &[])).flat_map(|p| self.named_keepers(l.loan, (*p, None)))
            .filter(|v| self.events.iter().any(|i| i.row == e.row && i.ev.place.as_ref().is_some_and(|p| p.local == *v) && matches!(i.ev.fact, Fact::Init { .. } | Fact::Borrow { kind: FactBorrowKind::Mut, .. }))).collect();
        let all: Vec<rustc_middle::mir::Local> = first.iter().copied().chain(at_once.iter().copied().filter(|_| by.is_some())).collect::<BTreeSet<_>>().into_iter().filter(|v| part.is_none() && (self.declared_on(*v) == local.and_then(|l| self.declared_on(l)) || by.is_some() && at_once.contains(v))).collect();
        let keeper: Option<Vec<Name>> = if all.len() > 1 && self.given_to(l).is_none() { Some(all.iter().map(|v| self.var(*v)).collect()) } else { keeper.map(|h| vec![h]) };
        Some(match (by, keeper) {
            (_, Some(h)) if part.is_some() && line != e.row => vec![Claim::ArmGets { who: h[0].clone(), what: x, line: self.line(e.row)? }],
            // (`Label(ref text)`: the pattern itself borrows, on the ways on which it matches.)
            (None, Some(h)) if part.is_some() && self.body[at.block].statements.get(at.statement_index).is_some_and(|s| matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if self.facts.bindings.locals.contains_key(&a.0.local) || self.guard_uses(a.0.local) && l.lender_place.as_ref().is_some_and(|p| p.projection.iter().any(|s| matches!(s, EndProjection::Downcast(_)))))) =>
                vec![made(By::Holder(h[0].clone()), Then::Made)],
            // (The test borrows. One pattern gets it, or each arm has its own: then its arrow says so.)
            (f, Some(h)) if part.is_some() => {
                // (All arms that get it, not only the first one: then nobody is named.)
                let test = part.map(|v| self.home(v));
                let arms: BTreeSet<_> = self.points.values().flatten().flat_map(|p| self.named_keepers(l.loan, (*p, None))).chain(first.iter().copied())
                    .filter(|v| !self.exists_at(*v, e.ev) && self.same_test(&test, &self.home(*v))).map(|v| self.declared_on(v)).collect();
                let both: Vec<Name> = part.map(|v| self.with_it(l, v)).into_iter().flatten().map(|v| self.var(v)).collect();
                let who = if both.len() > 1 { both } else { vec![h[0].clone()] };
                vec![made(By::Call(f.unwrap_or_else(|| part.map_or("this line", |v| self.tested_by(v)).to_owned())), if arms.len() > 1 { Then::Made } else { Then::For(who) })]
            }
            (Some(f), Some(mut who)) => {
                // (`self.rest = self.rest.trim()`: the field gets it.)
                if let ([one], Some(v)) = (&who[..], local) { if one.text == self.var(v).text {
                    let parts: Vec<&PlaceId> = self.events_in(e.row).iter().filter(|i| i.row == e.row && matches!(i.ev.fact, Fact::Init { .. }) && self.can_reach(at, i.ev.occurrence.at)).filter_map(|i| i.ev.place.as_ref()).filter(|p| p.local == v).collect();
                    if let [p] = parts[..] { if !p.projection.is_empty() { who = vec![self.place(Some(p), "", at)]; } }
                } }
                // (Through a reference rustc follows no borrow: all that the pattern takes the result apart to.)
                if !self.is_tracked(l.loan) && who.len() == 1 {
                    let bound: Vec<Name> = self.bound_from(self.passes_through(l).0.last().filter(|c| c.1).map(|c| c.0)).into_iter().map(|v| self.var(v)).collect();
                    if bound.contains(&who[0]) { who = bound; }
                }
                vec![made(By::Call(f), Then::For(who))]
            }
            (None, Some(h)) if matches!(e.ev.dest, Some(FactDest::ClosurePlace(_))) => { let _ = h; vec![made(By::Call("the closure".into()), Then::Made)] }
            (None, Some(h)) => h.into_iter().map(|h| made(By::Holder(Name { text: crate::expr_visitor_utils::display_text(&h.to_string()), place: h.place.clone() }), Then::Made)).collect(),
            (Some(f), None) if self.one_line(l) => vec![made(By::Call(f), self.the_calls_own(l))],
            (Some(f), None) => vec![self.nobody_named(l, e.row, By::Call(f))],
            (None, None) if matches!(e.ev.dest, Some(FactDest::ClosureCall(_) | FactDest::ClosurePlace(_))) => vec![made(By::Call("the closure".into()), Then::Made)],
            (None, None) if self.one_line(l) => vec![match self.macro_at(at) { Some(f) => made(By::Call(f), Then::OnlyHere), None => made(By::ThisLine, Then::Made) }],
            (None, None) => vec![self.nobody_named(l, e.row, By::ThisLine)],
        })
    }

    /// 16: a reference goes back to the caller, and its borrow with it.
    fn goes_back(&self, root: Name, how: How) -> Vec<Claim> {
        vec![if self.caller() == Caller::OfFunction { Claim::ResultBorrows { what: root.clone(), how, root } } else { self.caller_gets() }]
    }
    pub(super) fn caller_gets(&self) -> Claim { Claim::CallerGetsThis { caller: self.caller(), noun: self.noun(&PlaceId::local(rustc_middle::mir::RETURN_PLACE)).filter(|n| n != "value") } }

    /// The place that is lent: what lies behind a reference, where the statement borrows
    /// through it (`child.insert(x)` with a `child: &mut Box<Tree>`), though its column is the reference's.
    fn lent_place(&self, l: &LoanInfo) -> Option<PlaceId> {
        use rustc_middle::mir::{Rvalue, StatementKind};
        let p = l.lender_place.clone()?;
        let at = l.issue?;
        let real = self.body[at.block].statements.get(at.statement_index).and_then(|s| match &s.kind { StatementKind::Assign(a) => match &a.1 { Rvalue::Ref(_, _, q) => Some(PlaceId::new(self.tcx, *q)), _ => None }, _ => None });
        Some(real.filter(|q| self.is_ref(&p) && p.contains(q) && q.projection.len() > p.projection.len() && q.projection[p.projection.len()..].iter().all(|s| *s == EndProjection::Deref)).unwrap_or(p))
    }
    /// The macro of the source this is in: to the reader one call.
    pub(super) fn macro_at(&self, at: Location) -> Option<String> {
        let span = self.body.source_info(at).span;
        if !span.from_expansion() { return None; }
        let text = self.tcx.sess.source_map().span_to_snippet(span.source_callsite()).ok()?;
        let name = text.split_once('!').map(|x| x.0).filter(|n| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':'))?;
        Some(format!("{name}!"))
    }
    /// 13 or 14, where no variable of rustc's holds it: the call's own, whoever gets it
    /// from the call, else only that it is made.
    fn nobody_named(&self, l: &LoanInfo, row: usize, by: By) -> Claim {
        let (calls, holder) = self.passes_through(l);
        let shown = calls.iter().find_map(|c| self.written_call(c.0)).or_else(|| self.macro_at(l.issue?).filter(|_| holder.is_none()));
        let by = match (by, shown) { (By::ThisLine, Some(f)) => By::Call(f), (by, _) => by };
        // (Only what a call gives back that carries it on: `table[*key]` has nothing of the key.)
        let bound = if calls.last().is_some_and(|c| c.1) { self.bound_from(calls.last().map(|c| c.0)) } else { BTreeSet::new() };
        let then = match holder {
            _ if by == By::ThisLine => Then::Made,
            Some(rustc_middle::mir::RETURN_PLACE) => Then::Made,
            Some(v) => Then::For(vec![self.var(v)]),
            None if !bound.is_empty() => Then::For(bound.into_iter().map(|v| self.var(v)).collect()),
            None if self.the_test_holds(l).is_some() => Then::For(vec![self.the_test_holds(l).unwrap().into()]),
            None if self.end_row(l.loan).is_some_and(|r| r > row) || calls.is_empty() => Then::Made,
            None => self.the_calls_own(l),
        };
        Claim::BorrowMade { by, what: self.place(self.lent_place(l).as_ref(), &l.lender, l.issue.unwrap_or(rustc_middle::mir::START_BLOCK.start_location())), how: how(l.kind), then }
    }

    pub(super) fn row_at(&self, l: Location) -> usize { use crate::row_space::RowOf; self.tcx.row_of(self.body.source_info(l).span.source_callsite()).0 }
    /// It is a collection itself: not an `Rc` or a `Ref` with one somewhere inside.
    fn has_elements(&self, p: &PlaceId) -> bool {
        let Some(mut t) = self.ty(p) else { return true };
        while let Some(to) = t.builtin_deref(true) { t = to; }
        match t.kind() {
            TyKind::Array(..) | TyKind::Slice(_) => true,
            TyKind::Adt(d, _) => { let path = self.tcx.def_path_str(d.did()); ["vec::", "collections::", "hash::map", "hash::set"].iter().any(|w| path.contains(w)) || d.did().is_local() }
            _ => false,
        }
    }
    /// What this reference points to is of the type of the collection's elements.
    fn is_element(&self, p: &PlaceId, of: &PlaceId) -> bool {
        let (Some(to), Some(mut of)) = (self.ty(p).and_then(|t| t.builtin_deref(true)), self.ty(of)) else { return false };
        while let Some(t) = of.builtin_deref(true) { of = t; }
        // (A map's elements are pairs: neither a key nor a value is one.)
        if of.ty_adt_def().is_some_and(|d| self.tcx.item_name(d.did()).as_str().ends_with("Map")) { return false; }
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

    // ---- states ------------------------------------------------------

    /// What a place holds, where it isn't simply its value.
    fn contents_line(&self, seen: Seen<'_>, p: &PlaceId, col: &str, row: usize, spot: Spot) -> Option<Option<Vec<Claim>>> {
        let st = seen.state;
        let x = Name::of(p, self.told_as(p.local, col));
        let init = st.and_then(|st| st.state.get(col)).copied().unwrap_or(Init::Own);
        if init == Init::Departed { return None; }
        let told = self.content(p, spot, row)?;
        Some(match &told {
            // (Only code that never runs empties it: borrow checking counts that too.)
            Told::One(Content::Has) if matches!(init, Init::Maybe) && st.is_some_and(|st| st.cause.get(col) == Some(&crate::facts::availability::EmptyCause::Imaginary) || st.borrowck_maybe.contains(col)) => Some(vec![Claim::cant_use(x)]),
            Told::One(Content::Has) => None,
            Told::One(Content::Empty) => Some(vec![Claim::cant_use(x)]),
            // Where it went, on every way here or on some.
            _ => {
                let ways = told.any();
                let mut moved: Vec<usize> = ways.iter().filter_map(|c| match c { Content::Moved(r) => self.line(*r), _ => None }).collect();
                let whole = ways.iter().any(|c| matches!(c, Content::Moved(_)));
                let mut parts: Vec<Name> = vec![];
                for n in ways.iter().filter_map(|c| match c { Content::Parts(q) => Some(self.parts(q, spot.0)), _ => None }).flatten() { if !parts.contains(&n) { parts.push(n); } }
                // (Each part by its own moves: several lines are several ways, on each of which it left once.)
                let mut each: Vec<Vec<usize>> = parts.iter().map(|n| {
                    let of: BTreeSet<&PlaceId> = ways.iter().filter_map(|c| match c { Content::Parts(q) => Some(q), _ => None }).flatten().filter(|(q, path)| self.place(Some(q), path, spot.0) == *n || parts.len() == 1).map(|x| &x.0).collect();
                    self.left_on(p, &of, spot)
                }).collect();
                moved.extend(each.iter().flatten());
                if each.iter().all(|l| *l == each[0]) || each.iter().any(|l| l.is_empty()) { each.clear(); }
                moved.sort_unstable();
                moved.dedup();
                // (Of a part it is told only if that is so on every way: not one part here, another one there.)
                let same = |c: &Content| matches!(c, Content::Parts(q) if self.parts(q, spot.0).len() == parts.len());
                Some(vec![match () {
                    _ if whole => Claim::MovedOut { what: vec![x], lines: moved, each: vec![], may: !ways.iter().all(|c| matches!(c, Content::Moved(_))), whole: None },
                    _ if !parts.is_empty() => { let may = !ways.iter().all(|c| same(c)); if may { each.clear(); } Claim::MovedOut { what: parts.clone(), lines: moved, each, may, whole: Some(x) } },
                    // (No value yet, or not on every way.)
                    _ => Claim::cant_use(x),
                }])
            }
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
        // (Through a reference one can still read; but where the line shows that a part is lent, it says which.)
        if use_.is_empty() || reference && strong.is_empty() && !matches!(seen.shows, Some(Shows::ReadOnly | Shows::Lent)) { return Some(None); }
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
            // (Each part has its own borrower: `self.items.retain(|x| x < self.limit)`.)
            let (mut what, mut caught): (Vec<Name>, bool) = (vec![], false);
            for (i, l) in infos.iter().zip(&lenders) {
                let n = if l.contains(p) { x.clone() } else { self.place(i.lender_place.as_ref(), &i.lender, i.issue.unwrap_or(spot.0)) };
                if !what.contains(&n) { what.push(n); }
                caught |= self.captured_in(i).is_some_and(|(from, to)| from <= row && row < to);
            }
            // (Who got the reference, the mark says.)
            let mut by: Vec<Name> = vec![];
            for h in seen.because.into_iter().flatten().flat_map(|b| &b.holders).chain(&holders) { let n = self.root(h); if h.local != p.local && !by.contains(&n) { by.push(n); } }
            if self.loop_has(&ids, spot) { by.push("the loop".into()); }
            return Some(Some(self.lent_state(p, x, what, how, by, None, true, caught)));
        }
        let live: Vec<usize> = (0..infos.len()).filter(|i| there.contains(&lenders[*i])).collect();
        // (`v.insert(i, v.len())`: rustc has the mutable borrow, and it counts from the call on.)
        if live.iter().all(|i| use_[*i].1 == LentKind::Reserved) { return Some(Some(vec![Claim::Restricted { what: x, line: None, limits: Limits::Read }])); }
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
                    let mut k = self.named_keepers(infos[*l].loan, spot);
                    // (The loop has it, and with it what it gives its own variables.)
                    if self.loop_has(&[infos[*l].loan], spot) { k.retain(|v| self.facts.iterators.iter().any(|i| i.bindings.iter().any(|b| b.local == *v))); }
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
        // The parts that are lent, and the rows on which that ends.
        let (mut what, mut ends): (Vec<Name>, BTreeSet<Option<(usize, bool)>>) = (vec![], BTreeSet::new());
        for i in &live {
            let w = self.all_elements(&lenders[*i], infos[*i].issue.unwrap_or(spot.0)).filter(|_| !lenders[*i].contains(p)).unwrap_or(self.place(infos[*i].lender_place.as_ref(), &infos[*i].lender, infos[*i].issue?));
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
        }
        let strong = !strong.is_empty();
        // (`v.insert(i, v.len())`: rustc has the borrow, and it counts from the call on.)
        if !strong && live.iter().any(|i| use_[*i].1 == LentKind::Reserved) { return Some(Some(vec![Claim::Restricted { what: x, line: None, limits: Limits::Read }])); }
        let how = if strong { How::Mutable } else { How::Shared };
        // The rows the line goes on over, on its own way; and the first of them
        // behind which nothing of the borrow is left.
        let further: Vec<(usize, Location)> = self.points.range(row + 1..end).filter_map(|(r, l)| Some((*r, *l.iter().rev().find(|l| self.slips(here, **l, &backs) && !self.points.range(r + 1..=end).any(|(_, b)| b.contains(l)))?))).collect();
        // (Behind a `continue` the next pass begins: its rows lie above.)
        let anew = self.backs().iter().any(|(_, h)| h.start_location() == here);
        let over = further.iter().filter(|_| !anew).find(|(_, at)| { let next = self.next_of((*at, None)); !next.is_empty() && next.iter().all(|l| !live.iter().any(|i| self.in_force(infos[*i].loan, (*l, None)))) })
            // (Not the closing line of a block, where the way comes by only after a row further down.)
            .filter(|(r, at)| !self.points.range(r + 1..).flat_map(|p| p.1).any(|l| l != at && self.slips(here, *l, &backs) && self.slips(*l, *at, &backs))).map(|r| r.0);
        if super::why() { eprintln!("ACCOUNT until {col} {row}-{end} at {spot:?} over {over:?} further {further:?} ends {ends:?}"); }
        // On a row of the closure that holds it, the closure's code runs: it has no name.
        let caught = live.iter().any(|i| self.captured_in(infos[*i]).is_some_and(|(from, to)| from <= row && row < to));
        if live.iter().any(|i| lenders[*i].contains(p)) { what = vec![x.clone()]; }
        // Who has it: only if it is the same on every way here and on every row beside the line. (One
        // place gives it its value, and it isn't mut: what it can have, it has.)
        let fixed = |n: &Name| n.place.as_ref().is_some_and(|q| self.body.local_decls[q.local].mutability.is_not() && self.given_once(q.local));
        let all_of = |ways: Vec<Vec<Name>>, s: Spot| -> Option<Vec<Name>> {
            let mut all: Vec<Name> = vec![];
            for n in ways.iter().flatten() { if !all.contains(n) { all.push(n.clone()); } }
            if !all.iter().all(|n| fixed(n) || ways.iter().all(|w| w.contains(n))) { return None; }
            if self.loop_has(&ids, s) && !all.iter().any(|n| n.text == "the loop") { all.push("the loop".into()); }
            Some(all)
        };
        let same = |a: &[Name], b: &[Name]| a.len() == b.len() && a.iter().all(|n| b.contains(n));
        let mut by = all_of(told.any().into_iter().filter(|v| !v.is_empty()).map(|v| who(v)).collect(), spot);
        for (r, at) in further.iter().copied() {
            let Some(s) = self.next_of((at, None)).first().map(|l| (*l, None)) else { continue };
            if !live.iter().any(|i| self.in_force(infos[*i].loan, s)) { continue; }
            let have = self.holders_of(&ids, p.local, s);
            let there: Vec<Vec<Name>> = self.held(&spans, &lenders, &have, s, r).map(|t| { let has = had(&t.any()); t.any().into_iter().filter(|v| !v.is_empty()).map(|v| who_at(v, &has, &have, s)).collect() }).unwrap_or_default();
            if all_of(there, s).is_none_or(|there| by.as_ref().is_none_or(|b| !same(b, &there))) { by = None; }
        }
        if super::why() { eprintln!("ACCOUNT holders {col} {row}-{end} {by:?}"); }
        // On each way one of its parts, or on some ways none: then only what one can't do is so on all.
        let parts_of = |v: &Ways| v.iter().map(|x| x.0.clone()).collect::<BTreeSet<_>>();
        let each: Vec<BTreeSet<PlaceId>> = told.any().into_iter().map(|v| parts_of(v)).collect();
        let sure = each.iter().all(|a| !a.is_empty()) && !(what.len() > 1 && each.iter().any(|a| each.iter().any(|b| !a.is_superset(b))));
        let until = over.and_then(|r| self.line(r)).or_else(|| match (ends.len(), ends.first().copied().flatten().and_then(|(r, on)| Some((self.line(r)?, on)))) {
            // (Only if no way leaves before.)
            (1, Some((n, false))) if self.reaches_always(here, &live.iter().flat_map(|i| spans[*i].ends.iter().copied()).collect::<Vec<_>>()) => Some(n),
            // (Read again only on a later pass: this one's borrow ends there.)
            (1, Some((n, true))) if self.printed.iter().find(|p| *p.1 == n).is_some_and(|p| !self.loop_begins(*p.0)) => Some(n),
            _ => None,
        });
        // A stronger borrow of it can begin before this one is over. (One of another
        // part ends the reading of the whole, but not this one's limits.)
        let until = if strong { until } else {
            let next = self.events.iter().filter(|e| e.row > row && e.row >= end).filter_map(|e| match &e.ev.fact { Fact::Borrow { loan, .. } => self.loan(*loan).filter(|l| l.kind != FactBorrowKind::Shared).and_then(|l| l.lender_place.as_ref()).filter(|q| p.contains(q) || q.contains(p)).map(|q| (e, q)), _ => None })
                .filter(|(e, _)| self.slips(here, e.ev.occurrence.at, &backs)).min_by_key(|(e, _)| e.row);
            match (next.and_then(|(e, q)| Some((self.line(e.row)?, q))), until) {
                (Some((n, q)), Some(m)) if n < m => live.iter().any(|i| lenders[*i].contains(q) || q.contains(&lenders[*i])).then_some(n),
                (_, until) => until,
            }
        };
        Some(Some(self.lent_state(p, x, what, how, by.unwrap_or_default(), until, sure, caught)))
    }
    /// 6, 7: that it is lent, and what one can't do with it. `sure`: on every way here. Of several
    /// parts only the limits are told, each part with its own. `caught`: a closure has it, whose own
    /// code stands beside the line and uses it.
    #[expect(clippy::too_many_arguments)]
    fn lent_state(&self, p: &PlaceId, x: Name, what: Vec<Name>, how: How, by: Vec<Name>, line: Option<usize>, sure: bool, caught: bool) -> Vec<Claim> {
        if caught { return what.into_iter().map(|what| Claim::Borrowed { what, how, by: vec![] }).collect(); }
        let limits = if how == How::Mutable { Limits::NoUse } else { Limits::Read };
        let free = |n: &Name| how == How::Shared && n.place.as_ref().or(Some(p)).is_some_and(|q| self.is_copy(q) || self.has_cell(q));
        let limits = |n: &Name| (!free(n)).then(|| Claim::Restricted { what: n.clone(), line, limits });
        let mut out: Vec<Claim> = match &what[..] {
            [one] if sure => std::iter::once(Claim::Borrowed { what: one.clone(), how, by }).chain(limits(one)).collect(),
            _ if what.len() < 4 => what.iter().filter_map(limits).collect(),
            _ => vec![],
        };
        if out.is_empty() { out = self.plain(p, x).unwrap_or_default(); }
        out
    }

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
    pub(super) fn has_lifetime(&self, p: &PlaceId) -> bool { self.body.local_decls[p.local].ty.walk().any(|a| matches!(a.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_)) || matches!(a.kind(), rustc_middle::ty::GenericArgKind::Type(t) if t.is_ref())) }
    /// What it is, whatever holds of it here.
    pub(super) fn plain(&self, p: &PlaceId, what: Name) -> Option<Vec<Claim>> {
        Some(vec![match self.noun(p).filter(|n| n != "value") { Some(noun) if self.is_ref(p) => Claim::Is { what, noun }, noun => Claim::Holds { what, owns: self.needs_drop(p), noun } }])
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
        if self.temporary(p.local) && (1..=self.body.arg_count).contains(&p.local.as_usize()) { return self.plain(p, x); }
        if self.temporary(p.local) {
            if self.facts.iterators.iter().any(|i| i.storage == p.local) { return Some(vec![Claim::LoopItems]); }
            if t == "value" { return None; }
            return Some(vec![Claim::Is { what: "this temporary value".into(), noun: t }]);
        }
        // (A guard reads it before it has its value.)
        if self.guard_reads(p, spot) { return Some(vec![Claim::Is { what: x, noun: t }]); }
        // (Its mark says whether the value is there; the paths only say why it isn't.)
        let there = matches!(seen.shows, Some(Shows::All | Shows::ReadOnly | Shows::Lent));
        if !there {
            let lacks = self.contents_line(seen, p, col, row, spot);
            if let Some(s) = if seen.shows.is_some() { lacks.flatten() } else { lacks? } { return Some(s); }
            match seen.shows {
                // (Behind a reference that has one there is always a value: whatever the piece shows.)
                Some(Shows::NoValue) if p.projection.contains(&EndProjection::Deref) => return self.plain(p, x),
                // (The piece is drawn as empty, and on every way here it has its value: then what it is.)
                Some(Shows::NoValue) if matches!(self.content(p, spot, row), Some(Told::One(Content::Has))) => return self.plain(p, x),
                Some(Shows::NoValue) => return Some(vec![Claim::cant_use(x)]),
                Some(Shows::Partly) => return Some(vec![Claim::cant_use(x)]),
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
                return Some(vec![Claim::Is { what: x, noun }]);
            }
            // (What the loop goes over can borrow more: that isn't what this points to.)
            let elements: Vec<_> = lenders.iter().filter(|(_, w)| w.starts_with("an element of ")).cloned().collect();
            let param = (1..=self.body.arg_count).contains(&p.local.as_usize());
            return Some(vec![match self.aims(p, spot, row, &lenders) {
                // (To one place for sure. To one or another: that it is a reference.)
                Some((to, inside)) => match &names(&to)[..] { [one] => Claim::IsReference { what: x, into: inside || noun == "&str", noun, to: one.clone() }, _ => Claim::Is { what: x, noun } },
                None if elements.len() == 1 => Claim::IsReference { what: x, noun, to: elements[0].1.clone(), into: !elements.iter().all(|(q, _)| self.is_element(p, q) || self.ty(q).and_then(|t| t.peel_refs().ty_adt_def()).is_some_and(|d| d.did().is_local())) },
                None if lenders.is_empty() || param => Claim::Holds { what: x, owns: false, noun: Some(noun) },
                None => match self.borrows(p, &lenders, Some(spot), row) {
                    Some(borrows) => Claim::IsBorrowing { what: x, noun, borrows },
                    None => Claim::Is { what: x, noun },
                },
            }]);
        }
        let (owns, noun) = (self.needs_drop(p), known(&t));
        let whole = p.projection.is_empty();
        let keeps = if whole { self.targets(p, Some(spot), row) } else { vec![] };
        if let (Some(borrows), Some(noun)) = (self.borrows(p, &keeps, Some(spot), row), &noun) { return Some(vec![Claim::IsBorrowing { what: x, noun: noun.clone(), borrows }]); }
        let behind = p.projection.contains(&EndProjection::Deref);
        // (`_: String`: nothing in the body can name it.)
        let can = if (1..=self.body.arg_count).contains(&p.local.as_usize()) && !self.declared.contains_key(&p.local) { None } else if mutable && !behind { Some(Claim::CanChange { through: None }) }
            else if behind { match self.through(p) {
                Some((r, true)) => Some(Claim::CanChange { through: Some(r) }),
                Some((r, false)) if !self.has_cell(p) => Some(Claim::OnlyReads { because: r }),
                _ => None,
            } }
            else { self.not_mut(p) };
        Some(std::iter::once(Claim::Holds { what: x, owns, noun }).chain(can).collect())
    }
}
