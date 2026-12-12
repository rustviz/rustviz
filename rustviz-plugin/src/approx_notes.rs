//! Approximation notes (`ApproxNote`): where a figure simplifies what a
//! construct does in a way a student could misread, the dot drawn on it
//! says so in one parenthetical sentence. MIR proves which operation
//! happens and which place it uses. HIR supplies the user-facing spelling
//! and the bridge between that compiler occurrence and its drawn event.

use std::collections::{BTreeMap, BTreeSet};

use crate::expr_visitor_utils::{span_to_line, vec_macro_elems};
use crate::facts::BodyFacts;
use crate::svg_generator::data::{ApproxNote, NoteEvent};
use crate::svg_generator::hover_messages;
use rustc_data_structures::fx::FxIndexMap;
use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{
  BindingMode, ByRef, ClosureKind, CoroutineDesugaring, CoroutineKind, Expr, ExprKind, HirId,
  LetStmt, MatchSource, Pat, PatKind, QPath, UnOp,
};
use rustc_middle::mir::visit::{PlaceContext, Visitor as MirVisitor};
use rustc_middle::mir::{
  AggregateKind, Body, Local, Location, Mutability, Place, ProjectionElem, Rvalue, StatementKind,
  TerminatorKind,
};
use rustc_middle::ty::TyCtxt;
use rustc_span::Span;

/// Drawn column identities for a single body, decoupling `approx_notes` from
/// `ExprVisitor`.
#[derive(Default)]
pub struct ColumnLookup {
  /// Column `(hash, name)` by declaring HIR id of a variable binding.
  pub by_hir: FxIndexMap<HirId, (u64, String)>,
  /// Column `(hash, name)` by MIR `Local` (including temporary columns).
  pub by_local: BTreeMap<Local, (u64, String)>,
  /// Column hash by column name.
  pub by_name: BTreeMap<String, u64>,
}

/// The expressions and `let`s of a body, in source order (not inside
/// closures).
struct Sites<'tcx> {
  exprs: Vec<&'tcx Expr<'tcx>>,
  lets: Vec<&'tcx LetStmt<'tcx>>,
}

impl<'tcx> Visitor<'tcx> for Sites<'tcx> {
  fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) {
    self.exprs.push(e);
    intravisit::walk_expr(self, e);
  }
  fn visit_local(&mut self, l: &'tcx LetStmt<'tcx>) {
    self.lets.push(l);
    intravisit::walk_local(self, l);
  }
}

/// The variables a pattern or expression declares in the user's code
/// (not the hidden ones of a `for` loop's desugaring), in source order.
struct Bindings<'tcx>(Vec<&'tcx Pat<'tcx>>);

impl<'tcx> Visitor<'tcx> for Bindings<'tcx> {
  fn visit_pat(&mut self, p: &'tcx Pat<'tcx>) {
    if matches!(p.kind, PatKind::Binding(..)) && !p.span.from_expansion() {
      self.0.push(p);
    }
    intravisit::walk_pat(self, p);
  }
}

/// Rustc's remainder scope selects the extending let. Its MIR branches identify
/// paths that bypass creation. Source order here only numbers the pictured
/// columns.
pub(crate) fn branch_extended_temps<'tcx>(
  tcx: TyCtxt<'tcx>,
  facts: Option<&BodyFacts>,
  init: &Expr<'_>,
) -> Vec<(&'tcx Expr<'tcx>, &'tcx Expr<'tcx>, usize)> {
  let mut temps: Vec<_> = facts
    .into_iter()
    .flat_map(|b| &b.temps)
    .filter_map(|t| {
      let ext = t.extension.as_ref()?;
      if !t.conditional || ext.initializer != init.hir_id {
        return None;
      }
      Some((
        tcx.hir_expect_expr(t.expression?),
        tcx.hir_expect_expr(ext.borrow?),
        ext.end,
      ))
    })
    .collect();
  temps.sort_by_key(|(_, b, _)| b.span);
  temps
}

/// Collect all live approximation notes for one body directly from MIR, HIR,
/// and the fact layer (without `ExprVisitor`), and the `async fn`s and
/// `async` blocks (#135) whose omitted body one of its notes explains: a
/// variable of this body holds the future (`closure_let_note`).
/// `body_columns::check_async` refuses a program with an async body that
/// binds variables and that no note explains.
pub fn collect<'tcx>(
  tcx: TyCtxt<'tcx>,
  mir_body: &Body<'tcx>,
  hir_body: &'tcx rustc_hir::Body<'tcx>,
  facts: &BodyFacts,
  cols: &ColumnLookup,
) -> (Vec<ApproxNote>, std::collections::HashSet<DefId>) {
  let mut ctx = Collector { tcx, mir_body, facts, cols, notes: Vec::new(), tuple_elem_parts: BTreeMap::new(), or_bindings: BTreeMap::new(), async_explained: std::collections::HashSet::new() };
  let mut sites = Sites { exprs: Vec::new(), lets: Vec::new() };
  sites.visit_expr(hir_body.value);
  ctx.async_fn_notes(hir_body);
  for e in &sites.exprs {
    if !e.span.from_expansion() {
      ctx.raw_deref_note(e);
      ctx.element_ref_deref_note(e);
      ctx.runtime_lock_note(e);
    }
    ctx.tuple_elem_borrow_notes(e);
  }
  for l in &sites.lets {
    if !l.span.from_expansion() && !l.init.is_some_and(|init| init.span.from_expansion()) {
      ctx.raw_cast_note(l);
      ctx.closure_let_note(l);
      ctx.branch_extended_temp_note(l);
    }
    ctx.unreached_vec_let_note(l);
  }
  ctx.unreached_vec_transfer_notes(&sites.exprs);
  (ctx.notes, ctx.async_explained)
}

struct Collector<'a, 'tcx> {
  tcx: TyCtxt<'tcx>,
  mir_body: &'a Body<'tcx>,
  facts: &'a BodyFacts,
  cols: &'a ColumnLookup,
  notes: Vec<ApproxNote>,
  /// txfix23 (C059): each tuple-element borrow note's binding, kind and
  /// moved variable, by its text, until `tuple_elem_borrow_notes` merges
  /// an or-pattern's alternatives.
  tuple_elem_parts: BTreeMap<String, (String, bool, String)>,
  /// txfix23 (C059): the declared HIR id of each name an or-pattern's
  /// first alternative binds, for the same name in a later alternative.
  or_bindings: BTreeMap<String, HirId>,
  /// The async fns and async blocks whose omitted body a note explains.
  async_explained: std::collections::HashSet<DefId>,
}

impl<'a, 'tcx> Collector<'a, 'tcx> {
  /// `(hash, name)` of the column of the local variable `e` names.
  fn local_column(&self, e: &Expr<'_>) -> Option<(u64, String)> {
    let ExprKind::Path(QPath::Resolved(None, path)) = e.kind else { return None };
    let Res::Local(id) = path.res else { return None };
    self.column_of_binding(id)
  }

  /// `(hash, name)` of the column of the variable bound at `id`.
  fn column_of_binding(&self, id: HirId) -> Option<(u64, String)> {
    self.cols.by_hir.get(&id).cloned()
  }

  /// A projected source row, for notes on pictured bindings and writes.
  fn note_at_line(&mut self, hash: u64, span: Span, event: NoteEvent, text: String) {
    let line = span_to_line(&span, &self.tcx);
    self.notes.push(ApproxNote::SourceRow { hash, line, event, text });
  }

  fn definition_span(&self, local: Local) -> Span {
    self.mir_body.local_decls[local].source_info.span
  }

  fn assignments(&self) -> impl Iterator<Item = (Location, Place<'tcx>, &Rvalue<'tcx>)> + '_ {
    self.mir_body.basic_blocks.iter_enumerated().flat_map(move |(block, bb)| {
      bb.statements.iter().enumerate().filter_map(move |(statement_index, statement)| {
        let StatementKind::Assign(a) = &statement.kind else { return None };
        let at = Location { block, statement_index };
        self.runs_at(at).then_some((at, a.0, &a.1))
      })
    })
  }

  /// The source text of `e`, for a note that names a place, on one line
  /// (CR39: `slots[\n *slots[0]\n ]` kept its line breaks in the tooltip).
  fn snippet(&self, e: &Expr<'_>) -> Option<String> {
    self.tcx.sess.source_map().span_to_snippet(e.span).ok().map(|s| crate::utils::one_line(&s))
  }

  fn binding_local(&self, expr: &Expr<'_>) -> Option<Local> {
    let ExprKind::Path(QPath::Resolved(None, path)) = expr.kind else { return None };
    let Res::Local(id) = path.res else { return None };
    self.facts.bindings.declarations.get(&id).copied()
  }

  fn runs_at(&self, at: Location) -> bool {
    let span = self.mir_body.source_info(at).span.with_parent(None);
    self.facts.effect_sites.get(&span)
      .is_some_and(|sites| sites.contains(&(at.block, true)))
  }

  /// `RefCell::borrow` / `borrow_mut`, `Mutex::lock`, `RwLock::read` /
  /// `write` (#685): at compile time a shared borrow of the receiver,
  /// which is what's drawn; the run-time borrow or lock lasts until the
  /// guard the call returns is dropped, and isn't drawn.
  fn runtime_lock_note(&mut self, e: &Expr<'tcx>) {
    let ExprKind::MethodCall(_, recv, ..) = e.kind else { return };
    let Some((hash, _)) = self.local_column(recv) else { return };
    let Some(def_id) = self.tcx.typeck(e.hir_id.owner).type_dependent_def_id(e.hir_id) else { return };
    let Some(text) = self.runtime_lock_text(def_id) else { return };
    let Some(site) = self.facts.value_flow.call(e.span, Some(def_id)).and_then(|call| call.site) else { return };
    if self.runs_at(site.at) {
      self.notes.push(ApproxNote::Operation { hash, at: self.receiver_borrow(site.at), text });
    }
  }

  /// Where the receiver a call at `at` is passed was borrowed: the
  /// assignment in the call's block to the local its first argument moves
  /// (`_3 = &_1; _2 = RefCell::borrow_mut(move _3)`).
  fn receiver_borrow(&self, at: Location) -> Option<Location> {
    use rustc_middle::mir::Operand;
    let data = &self.mir_body.basic_blocks[at.block];
    let TerminatorKind::Call { args, .. } = &data.terminator().kind else { return None };
    let (Operand::Move(arg) | Operand::Copy(arg)) = &args.first()?.node else { return None };
    data.statements.iter().enumerate().rev().find_map(|(statement_index, st)| match &st.kind {
      StatementKind::Assign(a) if a.0.local == arg.local && a.0.projection.is_empty()
        && matches!(a.1, Rvalue::Ref(..)) => Some(Location { block: at.block, statement_index }),
      _ => None,
    })
  }

  /// Runtime behavior of a resolved standard-library guard acquisition.
  fn runtime_lock_text(&self, def_id: rustc_hir::def_id::DefId) -> Option<String> {
    let impl_id = self.tcx.impl_of_assoc(def_id)?;
    let adt = self.tcx.type_of(impl_id).skip_binder().ty_adt_def()?;
    let method = self.tcx.item_name(def_id);
    let method = method.as_str();
    let is = |sym| self.tcx.is_diagnostic_item(sym, adt.did());
    match method {
      "borrow" | "borrow_mut" if is(rustc_span::sym::RefCell) => Some(hover_messages::approx_note_refcell(method)),
      "lock" if is(rustc_span::sym::Mutex) => Some(hover_messages::approx_note_lock("Mutex", method, None)),
      "read" | "write" if is(rustc_span::sym::RwLock) => Some(hover_messages::approx_note_lock("RwLock", method, Some(method == "read"))),
      _ => None,
    }
  }

  /// When an extended temporary lacks a column, explain the drop on
  /// its proven holder's normal scope end.
  fn branch_extended_temp_note(&mut self, l: &'tcx LetStmt<'tcx>) {
    let Some(init) = l.init else { return };
    let mut bindings = Bindings(Vec::new());
    bindings.visit_pat(l.pat);
    for (expr, borrow, end) in branch_extended_temps(self.tcx, Some(self.facts), init) {
      let Some(temp) = self.facts.expression_temp(expr.hir_id) else { continue };
      if self.cols.by_local.contains_key(&temp.local) {
        continue;
      }
      if !temp.root_flags.contains_key(&None) {
        continue;
      }
      for p in &bindings.0 {
        let Some(&holder) = self.facts.bindings.declarations.get(&p.hir_id) else { continue };
        if !self.facts.loans.iter().any(|loan| {
          loan.runs && loan.lender_local == Some(temp.local) && loan.direct_locals.contains(&holder)
        }) {
          continue;
        }
        let Some((hash, name)) = self.column_of_binding(p.hir_id) else { continue };
        let line = span_to_line(&borrow.span, &self.tcx);
        let code = self.snippet(borrow).filter(|t| t.chars().count() <= 32 && !t.contains('\n'));
        let text = hover_messages::approx_note_branch_extended_temp(&name, code.as_deref(), line);
        self.notes.push(ApproxNote::SourceRow { hash, line: end, event: NoteEvent::ScopeEnd, text });
      }
    }
  }

  /// `*p` with `p` a raw pointer (#194): drawn on p's column only.
  fn raw_deref_note(&mut self, e: &'tcx Expr<'tcx>) {
    let ExprKind::Unary(UnOp::Deref, inner) = e.kind else { return };
    let Some((hash, name)) = self.local_column(inner) else { return };
    let Some(local) = self.binding_local(inner) else { return };
    if !self.mir_body.local_decls[local].ty.is_raw_ptr() {
      return;
    }
    let Some(at) = self.deref_site(e.span, |p| {
      p.local == local && p.projection.first() == Some(&ProjectionElem::Deref)
    }) else { return };
    self.note_at_line(hash, self.mir_body.source_info(at).span, NoteEvent::Access, hover_messages::approx_note_raw_deref(&name));
  }

  /// `let p = &mut x as *mut T;` (#194). The place behind the
  /// conversion must be the reaching reference borrow's actual place.
  fn raw_cast_note(&mut self, l: &'tcx LetStmt<'tcx>) {
    let (PatKind::Binding(..), Some(init)) = (l.pat.kind, l.init) else { return };
    let Some((hash, name)) = self.column_of_binding(l.pat.hir_id) else { return };
    let Some(&local) = self.facts.bindings.declarations.get(&l.pat.hir_id) else { return };
    if !matches!(init.kind, ExprKind::Cast(..)) || !self.mir_body.local_decls[local].ty.is_raw_ptr() {
      return;
    }
    let mut origins = self.assignments().filter(|(at, dest, _)| {
      dest.as_local() == Some(local) && init.span.contains(self.mir_body.source_info(*at).span)
    });
    let Some((at, _, rhs)) = origins.next() else { return };
    if origins.next().is_some() {
      return;
    }
    let origin = match rhs {
      Rvalue::RawPtr(_, place) => Some((at, *place)),
      Rvalue::Cast(rustc_middle::mir::CastKind::PtrToPtr, operand, _) => operand.place().and_then(|p| {
        crate::facts::call_wording::raw_pointer_origin(self.mir_body, at, p)
      }),
      _ => None,
    };
    let Some((raw_at, place)) = origin else { return };
    if place.projection.as_slice() != [ProjectionElem::Deref] {
      return;
    }
    let Some((_, lender)) = crate::facts::call_wording::operand_borrow(self.mir_body, raw_at, Place::from(place.local)) else { return };
    let Some(lender) = lender.as_local().and_then(|local| self.facts.bindings.locals.get(&local)) else { return };
    let text = hover_messages::approx_note_raw_cast(&name, lender);
    drop(origins);
    self.note_at_line(hash, self.definition_span(local), NoteEvent::Acquire, text);
  }

  /// Finds an assignment with a place access for this source expression.
  /// Rustc can give a write the containing assignment's span.
  fn deref_site(&self, span: Span, accepts: impl Fn(Place<'tcx>) -> bool) -> Option<Location> {
    struct Access<F> {
      accepts: F,
      found: bool,
    }
    impl<'tcx, F: Fn(Place<'tcx>) -> bool> MirVisitor<'tcx> for Access<F> {
      fn visit_place(&mut self, place: &Place<'tcx>, _: PlaceContext, _: Location) {
        self.found |= (self.accepts)(*place);
      }
    }
    self.assignments().find_map(|(at, dest, rhs)| {
      let site = self.mir_body.source_info(at).span;
      if !site.contains(span) && !span.contains(site) {
        return None;
      }
      let mut access = Access { accepts: &accepts, found: accepts(dest) };
      access.visit_rvalue(rhs, at);
      access.found.then_some(at)
    })
  }

  /// `*slots[0]` with `slots[0]` a reference stored in an element
  /// (#689): drawn on slots's column.
  fn element_ref_deref_note(&mut self, e: &'tcx Expr<'tcx>) {
    let ExprKind::Unary(UnOp::Deref, place) = e.kind else { return };
    if !self.tcx.typeck(e.hir_id.owner).expr_ty(place).is_ref() {
      return;
    }
    let mut base = place;
    while let ExprKind::Field(b, _) = base.kind {
      base = b;
    }
    let ExprKind::Index(coll, _, brackets) = base.kind else { return };
    let Some((hash, _)) = self.local_column(coll) else { return };
    let Some(local) = self.binding_local(coll) else { return };
    let site = if let Some(method) = self.tcx.typeck(base.hir_id.owner).type_dependent_def_id(base.hir_id) {
      self.index_call(brackets, method)
    } else {
      self.deref_site(e.span, |p| {
        p.local == local && p.projection.split_last().is_some_and(|(last, prefix)| {
          *last == ProjectionElem::Deref && prefix.iter().any(|part| {
            matches!(part, ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. })
          })
        })
      })
    };
    let Some(at) = site else { return };
    let Some(text) = self.snippet(place) else { return };
    self.note_at_line(hash, self.mir_body.source_info(at).span, NoteEvent::Access, hover_messages::approx_note_element_ref(&text));
  }

  /// The call selecting the element of the resolved receiver.
  fn index_call(&self, brackets: Span, method: rustc_hir::def_id::DefId) -> Option<Location> {
    let mut calls = self.mir_body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| {
      let term = data.terminator();
      let TerminatorKind::Call { func, .. } = &term.kind else { return None };
      let at = self.mir_body.terminator_loc(bb);
      (brackets.source_equal(term.source_info.span) && func.const_fn_def()?.0 == method && self.runs_at(at)).then_some(at)
    });
    let at = calls.next()?;
    calls.next().is_none().then_some(at)
  }

  /// Captures may have a picture while uses in the closure or future
  /// have none. The note belongs to the stored closure or call result.
  fn closure_let_note(&mut self, l: &'tcx LetStmt<'tcx>) {
    let (PatKind::Binding(..), Some(init)) = (l.pat.kind, l.init) else { return };
    let Some((hash, name)) = self.column_of_binding(l.pat.hir_id) else { return };
    let Some(&local) = self.facts.bindings.declarations.get(&l.pat.hir_id) else { return };
    let (event, text) = match init.kind {
      ExprKind::Closure(c) => {
        let stored = self.assignments().any(|(_, dest, rhs)| {
          dest.as_local() == Some(local) && matches!(rhs, Rvalue::Aggregate(kind, _)
            if matches!(**kind, AggregateKind::Closure(id, _) | AggregateKind::Coroutine(id, _)
              if id == c.def_id.to_def_id()))
        });
        if !stored { return; }
        let text = match c.kind {
          ClosureKind::Closure if !self.tcx.closure_captures(c.def_id).is_empty() && !self.is_fn_once(init) =>
            if crate::facts::draws_inline(self.tcx, c.def_id) { hover_messages::approx_note_closure_inline(&name) } else { hover_messages::approx_note_closure(&name) },
          ClosureKind::Coroutine(CoroutineKind::Desugared(CoroutineDesugaring::Async, _)) => {
            self.async_explained.insert(c.def_id.to_def_id());
            hover_messages::approx_note_async_block(&name)
          }
          _ => return,
        };
        (NoteEvent::Initialize, text)
      }
      ExprKind::Call(..) | ExprKind::MethodCall(..) => {
        let Some(def_id) = self.mir_body.basic_blocks.iter_enumerated().find_map(|(bb, data)| {
          let term = data.terminator();
          let TerminatorKind::Call { func, destination, .. } = &term.kind else { return None };
          if destination.as_local() != Some(local) || !init.span.source_equal(term.source_info.span)
            || !self.runs_at(self.mir_body.terminator_loc(bb))
          {
            return None;
          }
          let (id, _) = func.const_fn_def()?;
          self.tcx.asyncness(id).is_async().then_some(id)
        }) else { return };
        self.async_explained.insert(def_id);
        (NoteEvent::Initialize, hover_messages::approx_note_async_call(&name, self.tcx.item_name(def_id).as_str()))
      }
      _ => return,
    };
    self.note_at_line(hash, self.definition_span(local), event, text);
  }

  /// Whether `e` is a closure rustc inferred to be `FnOnce`.
  fn is_fn_once(&self, e: &Expr<'_>) -> bool {
    match self.tcx.typeck(e.hir_id.owner).expr_ty(e).kind() {
      rustc_middle::ty::Closure(_, args) => args.as_closure().kind() == rustc_middle::ty::ClosureKind::FnOnce,
      _ => false,
    }
  }

  /// The parameters of an `async fn` (#135): its body isn't drawn.
  fn async_fn_notes(&mut self, body: &'tcx rustc_hir::Body<'tcx>) {
    let owner = body.value.hir_id.owner.def_id;
    if !matches!(self.tcx.def_kind(owner), DefKind::Fn | DefKind::AssocFn) || !self.tcx.asyncness(owner).is_async() {
      return;
    }
    let fn_name = self.tcx.item_name(owner.to_def_id()).as_str().to_owned();
    for (param, local) in body.params.iter().zip(self.mir_body.args_iter()) {
      let span = self.definition_span(local);
      param.pat.walk_always(|p| {
        if let PatKind::Binding(..) = p.kind {
          if let Some((hash, _)) = self.column_of_binding(p.hir_id) {
            self.note_at_line(hash, span, NoteEvent::Parameter, hover_messages::approx_note_async_fn(&fn_name));
          }
        }
      });
    }
  }

  /// A `ref` / `ref mut` binding into a temporary tuple or constructor
  /// scrutinee (`match (x, y) { (Some(ref a), _) => ... }`): the tuple has no
  /// column, so the binding's first dot explains what it borrows (#580, #1363).
  fn tuple_elem_borrow_notes(&mut self, e: &'tcx Expr<'tcx>) {
    let (scrutinee, pats): (&'tcx Expr<'tcx>, Vec<&'tcx Pat<'tcx>>) = match e.kind {
      ExprKind::Match(s, arms, MatchSource::Normal) => (s, arms.iter().map(|a| a.pat).collect()),
      ExprKind::Let(l) => (l.init, vec![l.pat]),
      _ => return,
    };
    let Some(_) = self.literal_elems(scrutinee) else { return };
    let tuple = self.tuple_scrutinee_text(scrutinee);
    let from = self.notes.len();
    self.or_bindings.clear();
    for pat in pats {
      self.walk_tuple_pat(scrutinee, pat, &tuple);
    }
    // (txfix23 C059: one binding of every alternative of an or-pattern,
    // `(Some(ref x), _) | (_, Some(ref x))`, borrows a's part or b's: one
    // note naming each, not the first alternative's alone.)
    let pushed: Vec<ApproxNote> = self.notes.drain(from..).collect();
    let mut merged: Vec<(u64, usize, String, bool, Vec<String>)> = Vec::new();
    for note in pushed {
      let ApproxNote::SourceRow { hash, line, event: NoteEvent::Borrow, text } = note else { self.notes.push(note); continue };
      let Some((name, mutable, var)) = self.tuple_elem_parts.remove(&text) else { self.notes.push(ApproxNote::SourceRow { hash, line, event: NoteEvent::Borrow, text }); continue };
      match merged.iter_mut().find(|m| m.0 == hash && m.1 == line && m.2 == name && m.3 == mutable) {
        Some(m) => if !m.4.contains(&var) { m.4.push(var) },
        None => merged.push((hash, line, name, mutable, vec![var])),
      }
    }
    for (hash, line, name, mutable, vars) in merged {
      let text = hover_messages::approx_note_tuple_elem_borrow(&name, &vars, &tuple, mutable);
      self.notes.push(ApproxNote::SourceRow { hash, line, event: NoteEvent::Borrow, text });
    }
  }

  fn literal_elems(&self, e: &'tcx Expr<'tcx>) -> Option<&'tcx [Expr<'tcx>]> {
    match e.kind {
      ExprKind::Tup(elems) => Some(elems),
      ExprKind::Call(callee, args) if !args.is_empty() => {
        let ExprKind::Path(ref q) = callee.kind else { return None };
        let res = self.tcx.typeck(e.hir_id.owner).qpath_res(q, callee.hir_id);
        matches!(res, Res::Def(DefKind::Ctor(..), _)).then_some(args)
      }
      _ => None,
    }
  }

  fn tuple_scrutinee_text(&self, scrutinee: &'tcx Expr<'tcx>) -> String {
    let text = self.tcx.sess.source_map().span_to_snippet(scrutinee.span).ok()
      .map(|t| crate::utils::one_line(&t))
      .filter(|t| t.chars().count() <= 32);
    match (text, scrutinee.kind) {
      (Some(t), _) => t,
      (None, ExprKind::Call(callee, _)) => self.tcx.sess.source_map()
        .span_to_snippet(callee.span)
        .map(|c| format!("{c}(..)"))
        .unwrap_or_default(),
      (None, _) => String::new(),
    }
  }

  fn ctor_variant_key(&self, e: &'tcx Expr<'tcx>) -> Option<String> {
    let ExprKind::Call(callee, _) = e.kind else { return None };
    let ExprKind::Path(ref q) = callee.kind else { return None };
    let res = self.tcx.typeck(e.hir_id.owner).qpath_res(q, callee.hir_id);
    let id = match res {
      Res::Def(DefKind::Ctor(..), id) => self.tcx.parent(id),
      Res::Def(DefKind::Variant | DefKind::Struct, id) => id,
      _ => return None,
    };
    Some(self.tcx.def_path_str(id))
  }

  fn pat_variant_key(&self, pat: &'tcx Pat<'tcx>) -> Option<String> {
    let typeck = self.tcx.typeck(pat.hir_id.owner);
    let res = match pat.kind {
      PatKind::TupleStruct(ref q, ..) | PatKind::Struct(ref q, ..) => typeck.qpath_res(q, pat.hir_id),
      _ => return None,
    };
    let id = match res {
      Res::Def(DefKind::Ctor(..), id) => self.tcx.parent(id),
      Res::Def(DefKind::Variant | DefKind::Struct, id) => id,
      _ => return None,
    };
    Some(self.tcx.def_path_str(id))
  }

  fn moved_source_var(&self, e: &'tcx Expr<'tcx>) -> Option<String> {
    let typeck = self.tcx.typeck(e.hir_id.owner);
    let ty = typeck.node_type(e.hir_id);
    if ty.is_ref() || self.tcx.type_is_copy_modulo_regions(self.mir_body.typing_env(self.tcx), ty) {
      return None;
    }
    match e.kind {
      ExprKind::Path(QPath::Resolved(_, p)) if matches!(p.res, Res::Local(_)) => {
        let Res::Local(id) = p.res else { return None };
        Some(self.column_of_binding(id)?.1)
      }
      ExprKind::Field(..) => {
        // Only a field path rooted at a local whose column exists (e.g. `y.name`).
        let mut fields = Vec::new();
        let mut cur = e;
        while let ExprKind::Field(base, ident) = cur.kind {
          fields.push(ident.as_str().to_owned());
          cur = base;
        }
        let ExprKind::Path(QPath::Resolved(_, p)) = cur.kind else { return None };
        let Res::Local(id) = p.res else { return None };
        let (_, root) = self.column_of_binding(id)?;
        fields.reverse();
        let full = format!("{root}.{}", fields.join("."));
        self.cols.by_name.contains_key(&full).then_some(full)
      }
      _ => None,
    }
  }

  fn walk_tuple_pat(&mut self, expr: &'tcx Expr<'tcx>, pat: &'tcx Pat<'tcx>, tuple: &str) {
    if let PatKind::Or(alts) = pat.kind {
      for alt in alts {
        self.walk_tuple_pat(expr, alt, tuple);
      }
      return;
    }
    if let Some(elems) = self.literal_elems(expr) {
      if let (Some(pv), Some(cv)) = (self.pat_variant_key(pat), self.ctor_variant_key(expr)) {
        if pv != cv {
          return;
        }
      }
      match pat.kind {
        PatKind::Tuple(sub, dd) | PatKind::TupleStruct(_, sub, dd) => {
          let split = dd.as_opt_usize().unwrap_or(sub.len());
          let tail_start = elems.len().saturating_sub(sub.len() - split);
          for (i, sp) in sub[..split].iter().enumerate() {
            if let Some(el) = elems.get(i) {
              self.walk_tuple_pat(el, sp, tuple);
            }
          }
          for (j, sp) in sub[split..].iter().enumerate() {
            if let Some(el) = elems.get(tail_start + j) {
              self.walk_tuple_pat(el, sp, tuple);
            }
          }
        }
        PatKind::Binding(BindingMode(ByRef::Yes(_, mutbl), _), _, _, sub) => {
          if let Some(sp) = sub {
            self.walk_tuple_pat(expr, sp, tuple);
          }
          let _ = mutbl;
        }
        _ => {}
      }
      return;
    }
    let Some(src_var) = self.moved_source_var(expr) else { return };
    pat.walk_always(|p| {
      let PatKind::Binding(BindingMode(ByRef::Yes(_, mutbl), _), _, ident, _) = p.kind else { return };
      // (txfix23 C059: a later or-pattern alternative's binding of the
      // same name is the first alternative's variable, whose HIR id is the
      // declared one.)
      let hir_id = if self.facts.bindings.declarations.contains_key(&p.hir_id) { p.hir_id }
        else if let Some(&first) = self.or_bindings.get(ident.as_str()) { first } else { return };
      self.or_bindings.entry(ident.as_str().to_owned()).or_insert(hir_id);
      let Some((hash, name)) = self.column_of_binding(hir_id) else { return };
      let Some(&local) = self.facts.bindings.declarations.get(&hir_id) else { return };
      // Confirm in MIR that this binding holds a borrow of a temporary local
      // (not a direct borrow of a user variable).
      let borrows_temp = self.facts.loans.iter().any(|loan| {
        loan.direct_locals.contains(&local)
          && loan.lender_local.is_some_and(|l| !self.mir_body.local_decls[l].is_user_variable())
      });
      if !borrows_temp {
        return;
      }
      let text = hover_messages::approx_note_tuple_elem_borrow(&name, std::slice::from_ref(&src_var), tuple, mutbl == Mutability::Mut);
      self.tuple_elem_parts.insert(text.clone(), (name.clone(), mutbl == Mutability::Mut, src_var.clone()));
      let line = span_to_line(&self.mir_body.local_decls[local].source_info.span, &self.tcx);
      self.notes.push(ApproxNote::SourceRow { hash, line, event: NoteEvent::Borrow, text });
    });
  }

  /// `let v = vec![..., (|| panic!())(), ...];`: `v` is never initialized
  /// because every `Init` lies in `skipped_closure_returns`.
  fn unreached_vec_let_note(&mut self, l: &'tcx LetStmt<'tcx>) {
    if self.facts.skipped_closure_returns.is_empty() {
      return;
    }
    let Some(init) = l.init else { return };
    if vec_macro_elems(self.tcx, init).is_none()
      || !self.facts.constructed_vecs.contains_key(&init.span.ctxt().outer_expn())
    {
      return;
    }
    let PatKind::Binding(..) = l.pat.kind else { return };
    let Some((hash, _)) = self.column_of_binding(l.pat.hir_id) else { return };
    let Some(&local) = self.facts.bindings.declarations.get(&l.pat.hir_id) else { return };
    if !self.facts.vars.iter().any(|v| v.local == local.index() && v.local > self.mir_body.arg_count && v.capture.is_none()) {
      return;
    }
    let mut inits = self.facts.rows.iter().flat_map(|r| &r.facts)
      .filter(|e| e.changed_local() == Some(local) && matches!(&e.fact, crate::facts::Fact::Init { .. }))
      .peekable();
    if inits.peek().is_some() && inits.all(|e| self.facts.skipped_closure_returns.contains_key(&e.location.block)) {
      self.notes.push(ApproxNote::UnreachedValue { hash });
    }
  }

  /// Elements moved/copied into a `vec![...]` after a non-returning closure
  /// call: mark the skipped normal scope-end drops of the involved columns.
  fn unreached_vec_transfer_notes(&mut self, exprs: &[&'tcx Expr<'tcx>]) {
    if self.facts.skipped_closure_returns.is_empty() {
      return;
    }
    let mut vec_spans: Vec<Span> = Vec::new();
    for &e in exprs {
      if crate::facts::is_vec_expansion(self.tcx, e.span.ctxt().outer_expn()) {
        if let Some(elems) = vec_macro_elems(self.tcx, e) {
          for el in elems {
            vec_spans.push(el.span.source_callsite());
          }
        }
      }
    }
    if vec_spans.is_empty() {
      return;
    }
    let mut endpoint_names: BTreeSet<String> = BTreeSet::new();
    for r in &self.facts.rows {
      for ev in &r.facts {
        if !self.facts.skipped_closure_returns.contains_key(&ev.location.block) {
          continue;
        }
        let span = self.mir_body.source_info(ev.location).span.source_callsite();
        if !vec_spans.iter().any(|s| s.contains(span) || span.contains(*s)) {
          continue;
        }
        match &ev.fact {
          crate::facts::Fact::Move { path, to, .. } | crate::facts::Fact::Copy { path, to, .. } => {
            endpoint_names.insert(path.clone());
            endpoint_names.insert(to.clone());
          }
          _ => {}
        }
      }
    }
    if endpoint_names.is_empty() {
      return;
    }
    let mut scope_ends = Vec::new();
    for r in &self.facts.rows {
      for ev in &r.facts {
        let crate::facts::Fact::Drop { path, at_reassign: false, early_exit: None, .. } = &ev.fact else { continue };
        if ev.drop_route == crate::facts::DropRoute::Unwind {
          continue;
        }
        if endpoint_names.contains(path) && self.facts.skipped_closure_returns.contains_key(&ev.location.block) {
          if let Some(&hash) = self.cols.by_name.get(path) {
            scope_ends.push((hash, r.line));
          }
        }
      }
    }
    if !scope_ends.is_empty() {
      self.notes.push(ApproxNote::UnreachedTransfer { scope_ends });
    }
  }
}

#[cfg(test)]
/// Standalone loop-note helper retained only for unit tests that assert
/// iterator-binding attribution (`note_review_nested_for_uses_its_own_iterator_binding`).
pub(crate) fn collect_loop_notes<'tcx>(
  tcx: TyCtxt<'tcx>,
  mir_body: &Body<'tcx>,
  hir_body: &'tcx rustc_hir::Body<'tcx>,
  facts: &BodyFacts,
  cols: &ColumnLookup,
) -> Vec<ApproxNote> {
  use crate::expr_visitor_utils::span_end_line;
  use rustc_hir::LoopSource;
  let mut sites = Sites { exprs: Vec::new(), lets: Vec::new() };
  sites.visit_expr(hir_body.value);
  let mut found: Vec<(&'tcx Expr<'tcx>, usize, usize)> = Vec::new();
  for &l in &sites.exprs {
    if !matches!(l.kind, ExprKind::Loop(..)) {
      continue;
    }
    if l.span.from_expansion() && l.span.desugaring_kind().is_none() {
      continue;
    }
    let Some(boundary) = facts.loops.get(&l.hir_id) else { continue };
    found.push((l, boundary.row, span_end_line(&l.span, &tcx)));
  }
  let mut notes = Vec::new();
  for &(l, head, end) in &found {
    let ExprKind::Loop(block, _, source, _) = l.kind else { continue };
    let at_most_once = facts.loops.get(&l.hir_id)
      .is_some_and(|b| !b.edges.iter().any(|e| e.runs && e.kind == crate::facts::LoopEdgeKind::Backedge));
    let always_matches = block.expr.is_some_and(|e| matches!(e.kind, ExprKind::If(cond, ..)
      if matches!(cond.kind, ExprKind::Let(binding) if crate::expr_visitor_utils::pat_is_irrefutable(binding.pat, tcx.typeck(binding.pat.hir_id.owner))
        || crate::facts::loop_enters_pattern(tcx, mir_body, facts, l.span, binding.pat.span))));
    if at_most_once && (matches!(source, LoopSource::Loop) || always_matches) {
      continue;
    }
    let from = if matches!(source, LoopSource::While) { head } else { head + 1 };
    let pass = (from, end.saturating_sub(1));
    let mut bindings = Bindings(Vec::new());
    bindings.visit_block(block);
    let mut head_cols: Vec<u64> = Vec::new();
    let storage = if matches!(source, LoopSource::ForLoop) {
      tcx.hir_parent_iter(l.hir_id).find_map(|(_, node)| {
        let rustc_hir::Node::Expr(parent) = node else { return None };
        let ExprKind::Match(constructor, [arm], MatchSource::ForLoopDesugar) = parent.kind else { return None };
        (arm.body.hir_id == l.hir_id).then_some(constructor)
      }).and_then(|constructor| {
        let span = constructor.span.with_parent(None);
        let mut iter = facts.iterators.iter().filter(|it| it.site.with_parent(None) == span);
        let site = iter.next()?;
        iter.next().is_none().then_some(site)
      })
    } else {
      None
    };
    for p in &bindings.0 {
      let Some(&(hash, _)) = cols.by_hir.get(&p.hir_id) else { continue };
      if facts.bindings.declarations.get(&p.hir_id).is_some_and(|local| {
          storage.is_some_and(|it| it.bindings.iter().any(|b| b.local == *local))
        })
        && !head_cols.contains(&hash)
      {
        head_cols.push(hash);
      }
    }
    let nested: Vec<(usize, usize)> = found
      .iter()
      .filter(|(o, ..)| o.hir_id != l.hir_id && l.span.contains(o.span))
      .map(|&(_, h, e)| (h, e))
      .collect();
    notes.push(ApproxNote::Loop { head, pass, head_cols, nested });
  }
  notes
}
