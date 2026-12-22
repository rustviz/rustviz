//! Walk-free syntax-context annotations and body notes derived directly from
//! `tcx`, HIR, MIR, borrowck facts, and [`BodyModel`].
//!
//! Replaces the 2.x walk's `SingleBody::annotations` channel (`annotations.rs`).
//! Every teaching clause ingredient (implicit borrows, deep derefs, call
//! signature ties, `for`-loop heads, `?`-operator moves, `break` alternatives,
//! constructor copies, carried struct fields, macro/callee names, and body
//! notes) is computed here without running `ExprVisitor`.

use crate::facts::availability::EmptyCause;
use std::collections::{BTreeMap, BTreeSet};

use rustc_borrowck::consumers::{BodyWithBorrowckFacts, BorrowIndex, Borrows};
use rustc_hir::{
    self as hir,
    def::{DefKind, Res},
    intravisit::{self, Visitor},
    Expr, ExprKind, HirId, MatchSource, Mutability, PatKind, QPath, StmtKind, UnOp,
};
use rustc_middle::{
    mir::{
        self, visit::Visitor as MirVisitor, Body as MirBody, BorrowKind, Local, Location, Operand,
        Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind,
    },
    ty::{
        self,
        adjustment::{Adjust, AutoBorrow, AutoBorrowMutability, DerefAdjustKind},
        GenericArgKind, GenericArgsRef, Ty, TyCtxt, TyKind,
    },
};
use rustc_mir_dataflow::Analysis;
use rustc_span::{
    def_id::{DefId, LocalDefId},
    hygiene::{DesugaringKind, ExpnKind, MacroKind},
    Span, Symbol,
};

use crate::expr_visitor_utils::{
    array_elem_ref_deref_depth, borrowed_deref_depth, boxed_ref_deref_depth,
    display_text, hirid_to_var_name, is_method_autoref, overloaded_by_value_binop,
    overloaded_comparison, ref_var_receiver_borrow, span_end_line, span_to_line,
    static_of_path, ty_is_special_owner, typing_env, vec_macro_elems, BindingNameCache,
};
use rustc_utils::BodyExt;
use crate::facts::call_relationships::{CallKind as RelCallKind, ReturnSource};
use crate::facts::draw_model::{Arrow, BodyModel, Endpoint};
use crate::facts::schema::{BodyFacts, Fact, IteratorInput, LoopEdgeKind};
use crate::facts::value_flow::{Call, OperandEffect};
use crate::row_space::RowOf;
use crate::svg_generator::data::{
    AltEnd, AltRuntime, ArgTie, BorrowVia, BreakAlt, ChainUse, DeepPlace, FailPath, ImplicitRef,
    LoopHead, RcDrop, StoredTie, TryMove, ViaCarrier,
};

/// What a fact effect does to one place, as syntax annotations tell it apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum SyntaxEffectKind {
    Init,
    Move,
    Copy,
    Lend { mutable: bool },
    Borrow { mutable: bool },
    Note,
}

impl SyntaxEffectKind {
    pub(crate) fn same_effect(self, other: Self) -> bool {
        use SyntaxEffectKind::*;
        match (self, other) {
            (Lend { .. }, Lend { .. }) | (Borrow { .. }, Borrow { .. }) => true,
            _ => self == other,
        }
    }
}

/// Walk-free replacement for the 6 live `Ingredient::NoteEvent` variants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BodyNote {
    ReslicedInPlace {
        lender: String,
        mutable: bool,
        part: bool,
    },
    DeadLoan {
        loan: usize,
        holder: Local,
        write: Location,
        other_branch: bool,
        lender: String,
        borrower: String,
        repoint: Option<(usize, bool)>,
        /// txfix28 C084: with a later `repoint`, some path from the write
        /// neither uses the borrower nor gives it a new reference.
        unused_after: bool,
        /// txfix28 C011: the write lends the lender again, and that loan is
        /// live past the write's row (`let m2 = &mut s2;`), so the lender
        /// is still borrowed on this path, by the new borrower.
        lent_on: bool,
    },
    ChainFailAssign {
        place: Option<String>,
        drops_old: bool,
        rc_drop: Option<RcDrop>,
        path: FailPath,
    },
    ChainFailUse {
        loans: BTreeSet<usize>,
        uses: Vec<ChainUse>,
        definite: bool,
        path: FailPath,
        is_ref: bool,
        points_to_copy: bool,
    },
    LoopExitKept {
        reassigned: bool,
    },
    LoopMaybeInit {
        before_loop: Option<bool>,
        nested: bool,
        prior_assignment: bool,
        reassigned: Option<bool>,
    },
}

/// One syntax-context ingredient attached to a place/HIR/row effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SyntaxIngredient {
    Callee(String),
    Macro(String),
    Implicit(ImplicitRef),
    Deep(Box<DeepPlace>),
    Via(Box<BorrowVia>),
    LoopHead(LoopHead),
    ViaTry(TryMove),
    BreakAlt(Box<BreakAlt>),
    IntoCtor(String),
    CarriedWith(String, String),
    Note(BodyNote),
}

/// A syntax-context annotation keyed by `(place, hir, kind)` and source row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BodyAnnotation {
    pub place: String,
    pub hir: HirId,
    pub kind: SyntaxEffectKind,
    pub line: usize,
    pub ingredients: Vec<SyntaxIngredient>,
}

/// A fact effect's HIR id and its parents up to the enclosing written
/// statement (or body). Macro-expanded statements don't stop the search.
pub(crate) fn effect_ancestors(tcx: TyCtxt<'_>, hir: HirId) -> Vec<HirId> {
    let written_stmt = |id: HirId, node: hir::Node<'_>| {
        matches!(node, hir::Node::Stmt(_) | hir::Node::LetStmt(_))
            && !tcx.hir_span(id).from_expansion()
    };
    let mut out = vec![hir];
    if written_stmt(hir, tcx.hir_node(hir)) {
        return out;
    }
    for (parent, node) in tcx.hir_parent_iter(hir) {
        if parent.owner != hir.owner {
            break;
        }
        out.push(parent);
        if written_stmt(parent, node)
            || matches!(
                node,
                hir::Node::Item(_) | hir::Node::ImplItem(_) | hir::Node::TraitItem(_)
            )
        {
            break;
        }
    }
    out
}

/// Outermost user-written bang macro name (with `!`) that expanded to `span`.
pub(crate) fn user_macro_name(span: Span) -> Option<String> {
    let mut span = span;
    let mut name = None;
    while span.from_expansion() {
        let data = span.ctxt().outer_expn_data();
        if let Some(n) = bang_macro_name(&data.kind) {
            name = Some(format!("{n}!"));
        }
        span = data.call_site;
    }
    name
}

fn bang_macro_name(kind: &ExpnKind) -> Option<String> {
    match kind {
        ExpnKind::Macro(MacroKind::Bang, sym) => {
            Some(sym.as_str().rsplit("::").next().unwrap_or("").to_owned())
        }
        _ => None,
    }
}

fn innermost_macro(span: Span) -> Option<String> {
    bang_macro_name(&span.ctxt().outer_expn_data().kind)
}

fn borrows_its_args(span: Span) -> bool {
    if let ExpnKind::Desugaring(DesugaringKind::FormatLiteral { .. }) =
        span.ctxt().outer_expn_data().kind
    {
        return true;
    }
    matches!(
        innermost_macro(span).as_deref(),
        Some(
            "format_args"
                | "format_args_nl"
                | "const_format_args"
                | "assert_eq"
                | "assert_ne"
                | "panic_2021"
                | "unreachable_2021"
        )
    )
}

fn ty_is_copy<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, owner: hir::OwnerId) -> bool {
    // For a guard or a let chain this can be a dereferenced MIR
    // local. Its inference regions cannot be incremental query keys.
    let ty = tcx.erase_and_anonymize_regions(ty);
    tcx.type_is_copy_modulo_regions(typing_env(tcx, owner), ty)
}

fn ty_is_plain<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, owner: hir::OwnerId) -> bool {
    let env = typing_env(tcx, owner);
    let ty = tcx.erase_and_anonymize_regions(ty);
    !ty.needs_drop(tcx, env)
        && !ty_is_special_owner(&ty)
        && !matches!(ty.kind(), TyKind::Ref(..) | TyKind::Closure(..))
}

fn needs_drop_ty<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, owner: hir::OwnerId) -> bool {
    tcx.erase_and_anonymize_regions(ty).needs_drop(tcx, typing_env(tcx, owner))
}

/// Collect all walk-free syntax annotations and body notes for one body.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir_body: &MirBody<'tcx>,
    hir_body: &'tcx hir::Body<'tcx>,
    bwf: &BodyWithBorrowckFacts<'tcx>,
    facts: &BodyFacts,
    model: &BodyModel,
    _def_id: LocalDefId,
    bindings: &BindingNameCache,
) -> Vec<BodyAnnotation> {
    let mut cx = Collector::new(tcx, mir_body, hir_body, bwf, facts, model, bindings);
    cx.visit_expr(hir_body.value);
    cx.collect_carried_with();
    cx.collect_loop_notes();
    cx.collect_dead_loan_notes();
    cx.collect_via_returned_closures();
    cx.collect_via_receiver_stores();
    cx.out
}

struct Collector<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    mir_body: &'a MirBody<'tcx>,
    hir_body: &'tcx hir::Body<'tcx>,
    bwf: &'a BodyWithBorrowckFacts<'tcx>,
    facts: &'a BodyFacts,
    model: &'a BodyModel,
    bindings: &'a BindingNameCache,
    /// Known column names in this body (variables, fields, statics).
    known_columns: BTreeSet<String>,
    /// Active `BreakAlt` while visiting break alternative expressions.
    break_alt: Option<BreakAlt>,
    /// Active line override (e.g. loop/block closing brace for `break` alts).
    line_override: Option<usize>,
    /// Already emitted dead-loan notes `(local, location)`.
    dead_loan_checked: BTreeSet<(Local, Location)>,
    /// Outermost macro-expansion expression currently being descended.
    expansion_root: Option<HirId>,
    out: Vec<BodyAnnotation>,
}

impl<'a, 'tcx> Collector<'a, 'tcx> {
    fn new(
        tcx: TyCtxt<'tcx>,
        mir_body: &'a MirBody<'tcx>,
        hir_body: &'tcx hir::Body<'tcx>,
        bwf: &'a BodyWithBorrowckFacts<'tcx>,
        facts: &'a BodyFacts,
        model: &'a BodyModel,
        bindings: &'a BindingNameCache,
    ) -> Self {
        let for_binding_locals: BTreeSet<Local> = facts
            .iterators
            .iter()
            .flat_map(|it| it.bindings.iter().map(|b| b.local))
            .collect();
        let known_columns: BTreeSet<String> = facts
            .columns
            .iter()
            .filter(|c| {
                !c.name.starts_with('*')
                    && !(c.name.contains('.') && for_binding_locals.contains(&c.local))
            })
            .map(|c| c.name.clone())
            .chain(facts.bindings.locals.values().cloned())
            .collect();
        Self {
            tcx,
            mir_body,
            hir_body,
            bwf,
            facts,
            model,
            bindings,
            known_columns,
            break_alt: None,
            line_override: None,
            dead_loan_checked: BTreeSet::new(),
            expansion_root: None,
            out: Vec::new(),
        }
    }

    fn emit(
        &mut self,
        place: String,
        hir: HirId,
        kind: SyntaxEffectKind,
        line: usize,
        ingredients: Vec<SyntaxIngredient>,
    ) {
        if place.is_empty() || ingredients.is_empty() {
            return;
        }
        let line = self.line_override.unwrap_or(line);
        let ann = BodyAnnotation {
            place,
            hir,
            kind,
            line,
            ingredients,
        };
        if !self.out.contains(&ann) {
            self.out.push(ann);
        }
    }

    fn local_name(&self, local: Local) -> Option<String> {
        self.facts.bindings.locals.get(&local).cloned()
    }

    fn hir_local_of_path(&self, expr: &Expr<'_>) -> Option<HirId> {
        match expr.kind {
            ExprKind::Path(QPath::Resolved(None, p)) => match p.res {
                Res::Local(id) => Some(id),
                _ => None,
            },
            _ => None,
        }
    }

    fn mir_local_of_hir(&self, hir_id: HirId) -> Option<Local> {
        self.facts.bindings.declarations.get(&hir_id).copied()
    }

    /// Resolve a HIR place expression to the column name that owns it (field
    /// column if registered, else root local/static column).
    fn place_name(&self, expr: &'tcx Expr<'tcx>) -> Option<String> {
        match expr.kind {
            ExprKind::Path(QPath::Resolved(_, p)) => match p.res {
                Res::Local(id) => self
                    .mir_local_of_hir(id)
                    .and_then(|l| self.local_name(l))
                    .or_else(|| Some(self.bindings.binding_name(&self.tcx, id))),
                _ if static_of_path(p).is_some() => Some(self.bindings.path_name(p, &self.tcx)),
                _ => None,
            },
            ExprKind::Field(base, ident) => {
                let b = self.place_name(base)?;
                let base_ty = self.tcx.typeck(base.hir_id.owner).expr_ty(base);
                let field = format!("{b}.{}", ident.as_str());
                if !base_ty.is_ref() && self.known_columns.contains(&field) {
                    Some(field)
                } else {
                    Some(b)
                }
            }
            ExprKind::Unary(UnOp::Deref, inner)
            | ExprKind::AddrOf(_, _, inner)
            | ExprKind::DropTemps(inner) => self.place_name(inner),
            ExprKind::Index(base, _, _) => self.place_name(base),
            _ => None,
        }
    }

    /// Like `place_name`, but returns the exact dotted field path even if only
    /// the parent has a column, plus the root local if any.
    fn exact_place_path(&self, expr: &'tcx Expr<'tcx>) -> Option<(String, Option<Local>)> {
        match expr.kind {
            ExprKind::Path(QPath::Resolved(_, p)) => match p.res {
                Res::Local(id) => {
                    let local = self.mir_local_of_hir(id);
                    let name = local
                        .and_then(|l| self.local_name(l))
                        .unwrap_or_else(|| self.bindings.binding_name(&self.tcx, id));
                    Some((name, local))
                }
                _ if static_of_path(p).is_some() => Some((self.bindings.path_name(p, &self.tcx), None)),
                _ => None,
            },
            ExprKind::Field(base, ident) => {
                let (mut path, local) = self.exact_place_path(base)?;
                path.push('.');
                path.push_str(ident.as_str());
                Some((path, local))
            }
            ExprKind::DropTemps(inner) => self.exact_place_path(inner),
            _ => None,
        }
    }

    fn deep_place(&self, e: &'tcx Expr<'tcx>) -> Option<DeepPlace> {
        let typeck = self.tcx.typeck(e.hir_id.owner);
        let owner = e.hir_id.owner;
        let holds_value = |place_ty: Ty<'tcx>| {
            matches!(place_ty.kind(), TyKind::Str)
                || ty_is_copy(self.tcx, place_ty, owner)
                || ty_is_plain(self.tcx, place_ty, owner)
        };
        if let Some((derefs, place_ty, held_mut)) = boxed_ref_deref_depth(e, typeck) {
            return Some(DeepPlace {
                derefs: derefs - 1,
                holds_value: holds_value(place_ty),
                held_mut: Some(held_mut),
                elem: None,
            });
        }
        if let Some((elem, derefs, place_ty, held_mut)) = array_elem_ref_deref_depth(e, typeck) {
            let text = self.tcx.sess.source_map().span_to_snippet(elem.span).ok()?;
            return Some(DeepPlace {
                derefs,
                holds_value: holds_value(place_ty),
                held_mut: Some(held_mut),
                elem: Some(text),
            });
        }
        let (derefs, place_ty) = borrowed_deref_depth(e, typeck)?;
        if derefs < 2 {
            return None;
        }
        Some(DeepPlace {
            derefs: derefs - 1,
            holds_value: holds_value(place_ty),
            held_mut: None,
            elem: None,
        })
    }

    fn operand_label(&self, call: &Expr<'tcx>, index: usize, operand: &Expr<'tcx>) -> Option<String> {
        let typeck = self.tcx.typeck(operand.hir_id.owner);
        crate::facts::call_wording::operand_label(
            self.tcx,
            self.mir_body,
            &self.facts.bindings,
            call.span,
            index,
            operand.span,
            typeck.expr_ty(operand),
        )
    }

    fn mir_callee(&self, expr: &Expr<'_>) -> Option<DefId> {
        let typeck = self.tcx.typeck(expr.hir_id.owner);
        typeck.type_dependent_def_id(expr.hir_id).or_else(|| {
            let ExprKind::Call(f, _) = expr.kind else {
                return None;
            };
            match typeck.expr_ty(f).kind() {
                TyKind::FnDef(def, _) => Some(*def),
                _ => None,
            }
        })
    }

    fn mir_call(&self, expr: &Expr<'_>) -> Option<Call> {
        self.facts.value_flow.call(expr.span, self.mir_callee(expr))
    }

    fn call_relationship(&self, expr: &Expr<'_>) -> Option<&'a crate::facts::call_relationships::CallRelationship> {
        self.facts
            .call_relationships
            .call(self.mir_call(expr)?.site?.at)
    }

    fn callee_name_for_call(&self, expr: &'tcx Expr<'tcx>) -> Option<String> {
        match expr.kind {
            ExprKind::MethodCall(seg, ..) => Some(seg.ident.as_str().to_owned()),
            ExprKind::Call(callee, _) => {
                if let Some(name) = hirid_to_var_name(callee.hir_id, &self.tcx) {
                    return Some(name);
                }
                if let ExprKind::Field(..) = callee.kind {
                    return self.place_name(callee);
                }
                None
            }
            _ => None,
        }
    }

    fn is_struct_ctor_call(&self, expr: &'tcx Expr<'tcx>) -> bool {
        let ExprKind::Call(callee, _) = expr.kind else {
            return false;
        };
        let typeck = self.tcx.typeck(callee.hir_id.owner);
        matches!(
            callee.kind,
            ExprKind::Path(ref qpath)
                if matches!(
                    typeck.qpath_res(qpath, callee.hir_id),
                    Res::Def(DefKind::Ctor(hir::def::CtorOf::Struct, _), _)
                )
        )
    }

    fn is_ctor_call(&self, expr: &'tcx Expr<'tcx>) -> Option<String> {
        let ExprKind::Call(callee, _) = expr.kind else {
            return None;
        };
        let typeck = self.tcx.typeck(callee.hir_id.owner);
        let ExprKind::Path(ref qpath) = callee.kind else {
            return None;
        };
        let is_ctor = matches!(
            typeck.qpath_res(qpath, callee.hir_id),
            Res::Def(DefKind::Ctor(..), _)
        );
        if !is_ctor {
            return None;
        }
        match qpath {
            QPath::Resolved(_, p) => Some(self.bindings.path_name(p, &self.tcx)),
            QPath::TypeRelative(_, seg) => Some(seg.ident.as_str().to_owned()),
        }
    }

    fn enclosing_ctor_name(&self, e: &'tcx Expr<'tcx>) -> Option<String> {
        let mut cur = e.hir_id;
        loop {
            match self.tcx.parent_hir_node(cur) {
                hir::Node::Expr(parent) => match parent.kind {
                    ExprKind::Struct(..) | ExprKind::Tup(..) | ExprKind::Array(..) => {
                        cur = parent.hir_id;
                    }
                    ExprKind::Call(..) => return self.is_ctor_call(parent),
                    _ => return None,
                },
                hir::Node::ExprField(f) => cur = f.hir_id,
                _ => return None,
            }
        }
    }

    fn record_method_call(
        &mut self,
        expr: &'tcx Expr<'tcx>,
        seg: &'tcx hir::PathSegment<'tcx>,
        recv: &'tcx Expr<'tcx>,
        args: &'tcx [Expr<'tcx>],
    ) {
        let fn_name = seg.ident.as_str().to_owned();
        let line = span_to_line(&recv.span, &self.tcx);
        let typeck = self.tcx.typeck(recv.hir_id.owner);
        // When `recv` is a field reached through an owned overloaded `Deref`
        // (`RefMut`, `Ref`, `MutexGuard`, etc. — not `&mut RefMut`) and that
        // field has no column of its own, the guard itself is borrowed by
        // `Deref`/`DerefMut` (not passed as `self` to the field's method).
        let field_through_overloaded_deref = match recv.kind {
            ExprKind::Field(base, ident) => {
                let has_own_col = self
                    .place_name(base)
                    .is_some_and(|b| self.known_columns.contains(&format!("{b}.{}", ident.as_str())));
                !has_own_col
                    && !typeck.expr_ty(base).is_ref()
                    && typeck
                        .expr_adjustments(base)
                        .iter()
                        .any(|a| matches!(a.kind, Adjust::Deref(DerefAdjustKind::Overloaded(_))))
            }
            _ => false,
        };
        let ref_field_through_ref = matches!(
            recv.kind,
            ExprKind::Field(base, _)
                if typeck.expr_ty(base).is_ref() && typeck.expr_ty(recv).is_ref()
        );
        if !field_through_overloaded_deref {
            if let Some(place) = self.place_name(recv) {
            let of_ref_var = ref_var_receiver_borrow(recv, typeck);
            let deep = if of_ref_var {
                None
            } else {
                self.deep_place(recv)
            };
            let through_held_ref = deep.as_ref().is_some_and(|d| d.held_mut.is_some());
            let autoref = ImplicitRef::Receiver {
                autoref: (is_method_autoref(recv, typeck) && !through_held_ref)
                    || (of_ref_var && !matches!(recv.kind, ExprKind::AddrOf(..))),
                place: self.operand_label(expr, 0, recv),
                written: matches!(recv.kind, ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, ..)),
            };
            let mut borrowed = None;
            for adj in typeck.expr_adjustments(recv) {
                if let Adjust::Borrow(AutoBorrow::Ref(m)) = adj.kind {
                    borrowed = Some(matches!(m, AutoBorrowMutability::Mut { .. }));
                }
            }
            if let Some(mutable) = borrowed {
                let mut ings = vec![SyntaxIngredient::Callee(fn_name.clone())];
                if !ref_field_through_ref {
                    ings.push(SyntaxIngredient::Implicit(autoref));
                }
                if let Some(d) = deep {
                    ings.push(SyntaxIngredient::Deep(Box::new(d)));
                }
                if let Some(alt) = &self.break_alt {
                    ings.push(SyntaxIngredient::BreakAlt(Box::new(alt.clone())));
                }
                self.emit(place.clone(), expr.hir_id, SyntaxEffectKind::Lend { mutable }, line, ings.clone());
                if let ExprKind::Field(base, _) = recv.kind {
                    if typeck.expr_ty(base).is_box() {
                        if let Some(base_col) = self.place_name(base) {
                            if base_col != place {
                                self.emit(base_col, expr.hir_id, SyntaxEffectKind::Lend { mutable }, line, ings);
                            }
                        }
                    }
                }
            } else {
                // By-value receiver (Move or Copy into method)
                let copy = ty_is_copy(self.tcx, typeck.expr_ty_adjusted(recv), recv.hir_id.owner);
                let kind = if copy {
                    SyntaxEffectKind::Copy
                } else {
                    SyntaxEffectKind::Move
                };
                let mut ings = vec![SyntaxIngredient::Callee(fn_name.clone())];
                if let Some(alt) = &self.break_alt {
                    ings.push(SyntaxIngredient::BreakAlt(Box::new(alt.clone())));
                }
                self.emit(place, expr.hir_id, kind, line, ings);
            }
            }
        }
        // Check arguments passed to the method call.
        for arg in args {
            self.record_call_arg(expr, &fn_name, arg, None);
        }
    }

    fn record_plain_call(
        &mut self,
        expr: &'tcx Expr<'tcx>,
        callee: &'tcx Expr<'tcx>,
        args: &'tcx [Expr<'tcx>],
    ) {
        let ctor = self.is_ctor_call(expr);
        let fn_name = self.callee_name_for_call(expr);
        // Calling a closure stored in a variable or struct field (`f()`, `(w.f)()`):
        // Fn::call / FnMut::call_mut borrows the closure value itself.
        if ctor.is_none() {
            if let Some(place) = self.place_name(callee) {
                let typeck = self.tcx.typeck(callee.hir_id.owner);
                let callee_ty = typeck.expr_ty(callee);
                let is_fn_item = matches!(callee_ty.kind(), TyKind::FnDef(..));
                if !is_fn_item {
                    let line = span_to_line(&callee.span, &self.tcx);
                    let label = fn_name.clone().unwrap_or_else(|| place.clone());
                    for mutable in [false, true] {
                        self.emit(
                            place.clone(),
                            expr.hir_id,
                            SyntaxEffectKind::Lend { mutable },
                            line,
                            vec![SyntaxIngredient::Callee(label.clone())],
                        );
                    }
                }
            }
        }
        for arg in args {
            if let Some(ref ctor_name) = ctor {
                self.record_ctor_arg_parts(expr.hir_id, arg, ctor_name);
            } else if let Some(ref name) = fn_name {
                self.record_call_arg(expr, name, arg, None);
            }
        }
    }

    fn record_ctor_arg_parts(&mut self, call_hir: HirId, arg: &'tcx Expr<'tcx>, ctor_name: &str) {
        let typeck = self.tcx.typeck(arg.hir_id.owner);
        let line = span_to_line(&arg.span, &self.tcx);
        match arg.kind {
            ExprKind::Tup(elems) | ExprKind::Array(elems) => {
                for elem in elems {
                    self.record_ctor_arg_parts(call_hir, elem, ctor_name);
                }
            }
            ExprKind::Struct(_, fields, _) => {
                for f in fields {
                    self.record_ctor_arg_parts(call_hir, f.expr, ctor_name);
                }
            }
            _ => {
                let ty = typeck.expr_ty_adjusted(arg);
                if ty.is_ref() || ty_is_copy(self.tcx, ty, arg.hir_id.owner) {
                    if let Some(place) = self.place_name(arg) {
                        self.emit(
                            place,
                            call_hir,
                            SyntaxEffectKind::Copy,
                            line,
                            vec![SyntaxIngredient::IntoCtor(ctor_name.to_owned())],
                        );
                    }
                }
            }
        }
    }

    fn record_call_arg(
        &mut self,
        call_expr: &'tcx Expr<'tcx>,
        fn_name: &str,
        arg: &'tcx Expr<'tcx>,
        ctor_name: Option<&str>,
    ) {
        if arg.span.from_expansion() {
            if let Some(elems) = vec_macro_elems(self.tcx, arg) {
                for elem in elems {
                    self.record_call_arg(call_expr, fn_name, elem, ctor_name);
                }
            }
            return;
        }
        match arg.kind {
            ExprKind::Call(_, ctor_args) => {
                if let Some(cname) = self.is_ctor_call(arg) {
                    for ca in ctor_args {
                        self.record_call_arg(call_expr, fn_name, ca, Some(&cname));
                    }
                    return;
                }
            }
            ExprKind::Loop(..) | ExprKind::Block(_, Some(_)) => {
                let in_loop = matches!(arg.kind, ExprKind::Loop(..));
                let breaks = collect_break_values(self.tcx, arg, arg.hir_id);
                let tail = match arg.kind {
                    ExprKind::Block(blk, Some(_)) => blk.expr,
                    _ => None,
                };
                let total_exits = breaks.len() + usize::from(tail.is_some());
                let end_line = span_end_line(&arg.span, &self.tcx);
                let prev_alt = self.break_alt.take();
                let prev_line = self.line_override.replace(end_line);
                for (val, brk_text) in breaks {
                    if total_exits >= 2 {
                        if let Some(brk) = brk_text {
                            self.break_alt = Some(BreakAlt {
                                brk: Some(brk),
                                in_loop,
                                end: if in_loop { AltEnd::Loop } else { AltEnd::Block },
                                reborrow: None,
                                runtime: AltRuntime::Possible,
                            });
                        }
                    }
                    self.record_call_arg(call_expr, fn_name, val, ctor_name);
                    self.break_alt = None;
                }
                if let Some(tail) = tail {
                    self.record_call_arg(call_expr, fn_name, tail, ctor_name);
                }
                self.break_alt = prev_alt;
                self.line_override = prev_line;
                return;
            }
            ExprKind::Array(elems) | ExprKind::Tup(elems) => {
                for elem in elems {
                    self.record_call_arg(call_expr, fn_name, elem, ctor_name);
                }
                return;
            }
            ExprKind::Struct(_, fields, _) => {
                for f in fields {
                    self.record_call_arg(call_expr, fn_name, f.expr, ctor_name);
                }
                return;
            }
            ExprKind::Cast(inner, _) | ExprKind::DropTemps(inner) => {
                self.record_call_arg(call_expr, fn_name, inner, ctor_name);
                return;
            }
            ExprKind::Block(blk, None) => {
                if let Some(tail) = blk.expr {
                    self.record_call_arg(call_expr, fn_name, tail, ctor_name);
                }
                return;
            }
            ExprKind::If(_, then_e, else_e) => {
                self.record_call_arg(call_expr, fn_name, then_e, ctor_name);
                if let Some(el) = else_e {
                    self.record_call_arg(call_expr, fn_name, el, ctor_name);
                }
                return;
            }
            ExprKind::Match(_, arms, MatchSource::Normal) => {
                for arm in arms {
                    self.record_call_arg(call_expr, fn_name, arm.body, ctor_name);
                }
                return;
            }
            _ => {}
        }
        let typeck = self.tcx.typeck(arg.hir_id.owner);
        let line = span_to_line(&arg.span, &self.tcx);
        let (inner, explicit_borrow) = match arg.kind {
            ExprKind::AddrOf(_, m, inner) => (inner, Some(m.is_mut())),
            _ => (arg, None),
        };
        if let Some(place) = self.place_name(inner) {
            let deep = self.deep_place(arg);
            let adj_borrow = typeck.expr_adjustments(arg).iter().rev().find_map(|a| {
                if let Adjust::Borrow(AutoBorrow::Ref(m)) = a.kind {
                    Some(matches!(m, AutoBorrowMutability::Mut { .. }))
                } else {
                    None
                }
            });
            let arg_ty = typeck.expr_ty_adjusted(arg);
            if let Some(mutable) = explicit_borrow.or(adj_borrow) {
                let mut ings = vec![SyntaxIngredient::Callee(fn_name.to_owned())];
                if let Some(d) = deep {
                    ings.push(SyntaxIngredient::Deep(Box::new(d)));
                }
                if let Some(alt) = &self.break_alt {
                    ings.push(SyntaxIngredient::BreakAlt(Box::new(alt.clone())));
                }
                self.emit(
                    place,
                    call_expr.hir_id,
                    SyntaxEffectKind::Lend { mutable },
                    line,
                    ings,
                );
            } else if let TyKind::Ref(_, _, m) = arg_ty.kind() {
                // Passing an existing ref variable: mutable ref reborrows (`Lend`),
                // plain shared ref variable (`show(r)`) emits `Lend` + `Copy`,
                // whereas an aggregate's field/element (`read(copy.0)`) only copies.
                let mut ings = vec![SyntaxIngredient::Callee(fn_name.to_owned())];
                let has_deep = deep.is_some();
                let is_plain_ref_var = matches!(arg.kind, ExprKind::Path(_));
                if let Some(d) = deep {
                    ings.push(SyntaxIngredient::Deep(Box::new(d)));
                }
                if let Some(cname) = ctor_name
                    .map(str::to_owned)
                    .or_else(|| self.enclosing_ctor_name(arg))
                {
                    if !cname.is_empty() {
                        ings.push(SyntaxIngredient::IntoCtor(cname));
                    }
                }
                if let Some(alt) = &self.break_alt {
                    ings.push(SyntaxIngredient::BreakAlt(Box::new(alt.clone())));
                }
                if m.is_mut() || has_deep || is_plain_ref_var {
                    self.emit(
                        place.clone(),
                        call_expr.hir_id,
                        SyntaxEffectKind::Lend { mutable: m.is_mut() },
                        line,
                        ings.clone(),
                    );
                }
                if !m.is_mut() {
                    self.emit(place, call_expr.hir_id, SyntaxEffectKind::Copy, line, ings);
                }
            } else {
                let copy = ty_is_copy(self.tcx, arg_ty, arg.hir_id.owner);
                let mut ings = vec![SyntaxIngredient::Callee(fn_name.to_owned())];
                if let Some(cname) = ctor_name
                    .map(str::to_owned)
                    .or_else(|| self.enclosing_ctor_name(arg))
                {
                    if copy {
                        ings.push(SyntaxIngredient::IntoCtor(cname));
                    }
                }
                if let Some(alt) = &self.break_alt {
                    ings.push(SyntaxIngredient::BreakAlt(Box::new(alt.clone())));
                }
                self.emit(
                    place,
                    call_expr.hir_id,
                    if copy {
                        SyntaxEffectKind::Copy
                    } else {
                        SyntaxEffectKind::Move
                    },
                    line,
                    ings,
                );
            }
        }
    }

    fn record_macro_borrow(
        &mut self,
        expr: &'tcx Expr<'tcx>,
        arg: &'tcx Expr<'tcx>,
        macro_name: String,
        formatting: bool,
    ) {
        if !formatting {
            if let ExprKind::Index(base, _, _) = arg.kind {
                let base_ty = self.tcx.typeck(base.hir_id.owner).expr_ty(base).peel_refs();
                if !base_ty.is_array() && !base_ty.is_slice() {
                    return;
                }
            }
        }
        let Some(place_col) = self.place_name(arg) else {
            return;
        };
        let line = span_to_line(&arg.span, &self.tcx);
        let typeck = self.tcx.typeck(arg.hir_id.owner);
        let deep = self.projected_macro_deep(arg, &place_col);
        let binding = match arg.kind {
            ExprKind::Path(ref path) => match typeck.qpath_res(path, arg.hir_id) {
                Res::Local(id) => self.mir_local_of_hir(id),
                _ => None,
            },
            _ => None,
        };
        let operand = crate::facts::call_wording::macro_operand(
            self.tcx,
            self.mir_body,
            expr.span,
            arg.span,
            typeck.expr_ty(arg),
            binding,
        );
        let root_column = {
            let mut root = arg;
            while let ExprKind::Field(base, _)
            | ExprKind::Index(base, _, _)
            | ExprKind::Unary(UnOp::Deref, base)
            | ExprKind::AddrOf(_, _, base) = root.kind
            {
                root = base;
            }
            match root.kind {
                ExprKind::Path(ref path) => match typeck.qpath_res(path, root.hir_id) {
                    Res::Local(id) => self
                        .mir_local_of_hir(id)
                        .and_then(|l| self.local_name(l)),
                    _ => None,
                },
                _ => None,
            }
        };
        let snippet = |e: &Expr<'_>| {
            operand
                .and_then(|_| self.tcx.sess.source_map().span_to_snippet(e.span).ok())
                .map(|p| {
                    root_column
                        .as_deref()
                        .map_or_else(|| p.clone(), |c| crate::facts::call_wording::with_column_root(&p, c))
                })
        };
        // txfix2: an operand that is itself a borrow the student wrote
        // (`println!("{}", &s)`): the loan of `s` is that `&s`'s, and the
        // macro is handed the reference. Its place is the place `&s`
        // borrows; the written expression is kept to name the reference.
        let (place, written, borrowed) = match arg.kind {
            ExprKind::AddrOf(hir::BorrowKind::Ref, m, referent) => {
                (snippet(referent), snippet(arg).map(|w| (w, m.is_mut())), referent)
            }
            _ => (snippet(arg), None, arg),
        };
        // txfix16: whether the borrowed operand's own type is Copy
        // (`*y` with `y: &mut i32` is an `i32`), not the column's.
        let copy = self
            .tcx
            .type_is_copy_modulo_regions(self.mir_body.typing_env(self.tcx),
                self.tcx.erase_and_anonymize_regions(typeck.expr_ty(borrowed)));
        let implicit = if formatting {
            ImplicitRef::FormatArg { place, written, copy }
        } else {
            ImplicitRef::MacroArg { place, written, copy }
        };
        let mut ings = vec![
            SyntaxIngredient::Macro(macro_name),
            SyntaxIngredient::Implicit(implicit),
        ];
        if let Some(d) = deep {
            ings.push(SyntaxIngredient::Deep(Box::new(d)));
        }
        let emit_hir = self.expansion_root.unwrap_or(expr.hir_id);
        self.emit(
            place_col.clone(),
            emit_hir,
            SyntaxEffectKind::Lend { mutable: false },
            line,
            ings.clone(),
        );
        // A field of an unsplit Box (`b4.0` where only `b4` is drawn): also attach
        // to the root column so `b4`'s arrow/dot gets the formatting clause.
        if let Some(ref root) = root_column {
            if *root != place_col {
                if let ExprKind::Field(base, _) = arg.kind {
                    if self.tcx.typeck(base.hir_id.owner).expr_ty(base).is_box() {
                        self.emit(
                            root.clone(),
                            emit_hir,
                            SyntaxEffectKind::Lend { mutable: false },
                            line,
                            ings,
                        );
                    }
                }
            }
        }
    }

    fn projected_macro_deep(&self, arg: &'tcx Expr<'tcx>, col_name: &str) -> Option<DeepPlace> {
        let span = arg.span.source_callsite();
        let line = span_to_line(&arg.span, &self.tcx);
        let row = self.facts.rows.iter().find(|r| r.line == line)?;
        let lender = row.facts.iter().find_map(|ev| {
            let Fact::Borrow { lender, .. } = &ev.fact else {
                return None;
            };
            let ev_span = self.mir_body.source_info(ev.display_location).span.source_callsite();
            if !(ev_span.contains(span) || span.contains(ev_span)) {
                return None;
            }
            let stars = lender.bytes().take_while(|&b| b == b'*').count();
            (stars >= 2 && &lender[stars..] == col_name).then(|| lender.clone())
        })?;
        let typeck = self.tcx.typeck(arg.hir_id.owner);
        let ty = typeck.expr_ty(arg);
        Some(DeepPlace {
            derefs: lender.len() - col_name.len() - 1,
            holds_value: ty_is_copy(self.tcx, ty, arg.hir_id.owner)
                || ty_is_plain(self.tcx, ty, arg.hir_id.owner),
            held_mut: None,
            elem: None,
        })
    }

    fn descend_expansion(&mut self, expr: &'tcx Expr<'tcx>) {
        if !expr.span.from_expansion() {
            self.visit_expr(expr);
            return;
        }
        // `for pat in iter` desugaring
        if matches!(
            expr.span.desugaring_kind(),
            Some(DesugaringKind::ForLoop)
        ) {
            self.record_for_loop(expr);
            intravisit::walk_expr(self, expr);
            return;
        }
        // `?` operator desugaring
        if matches!(expr.kind, ExprKind::Match(_, _, MatchSource::TryDesugar(_))) {
            self.record_try_move(expr);
            intravisit::walk_expr(self, expr);
            return;
        }
        // `while` / `while let` desugaring
        if let ExprKind::Loop(body_blk, _, hir::LoopSource::While, _) = expr.kind {
            intravisit::walk_block(self, body_blk);
            return;
        }
        match expr.kind {
            ExprKind::Block(b, _) => {
                for s in b.stmts {
                    match s.kind {
                        StmtKind::Let(l) => {
                            if let Some(init) = l.init {
                                self.descend_expansion(init);
                            }
                        }
                        StmtKind::Expr(e) | StmtKind::Semi(e) => self.descend_expansion(e),
                        StmtKind::Item(_) => {}
                    }
                }
                if let Some(e) = b.expr {
                    self.descend_expansion(e);
                }
            }
            ExprKind::Call(_, args) => {
                if let Some(elems) = vec_macro_elems(self.tcx, expr) {
                    if let Some(mname) = user_macro_name(expr.span) {
                        for elem in elems {
                            if let Some(place) = self.place_name(elem) {
                                let line = span_to_line(&elem.span, &self.tcx);
                                let ty = self.tcx.typeck(elem.hir_id.owner).expr_ty_adjusted(elem);
                                let kind = if ty_is_copy(self.tcx, ty, elem.hir_id.owner) {
                                    SyntaxEffectKind::Copy
                                } else {
                                    SyntaxEffectKind::Move
                                };
                                self.emit(
                                    place,
                                    expr.hir_id,
                                    kind,
                                    line,
                                    vec![SyntaxIngredient::Macro(mname.clone())],
                                );
                            }
                        }
                    }
                }
                for a in args {
                    self.descend_expansion(a);
                }
            }
            ExprKind::MethodCall(_, recv, args, _) => {
                if !recv.span.from_expansion()
                    && matches!(innermost_macro(expr.span).as_deref(), Some("write" | "writeln"))
                {
                    self.visit_expr(recv);
                    if let (Some(place), Some(name)) =
                        (self.place_name(recv), user_macro_name(expr.span))
                    {
                        let line = span_to_line(&recv.span, &self.tcx);
                        let typeck = self.tcx.typeck(recv.hir_id.owner);
                        match typeck.expr_ty_adjusted(recv).kind() {
                            TyKind::Ref(_, _, m)
                                if typeck.expr_adjustments(recv).iter().any(|adj| {
                                    matches!(adj.kind, Adjust::Borrow(AutoBorrow::Ref(_)))
                                }) =>
                            {
                                let implicit = ImplicitRef::MacroArg {
                                    place: self.operand_label(expr, 0, recv),
                                    written: None,
                                    copy: self.tcx.type_is_copy_modulo_regions(
                                        self.mir_body.typing_env(self.tcx),
                                        self.tcx.erase_and_anonymize_regions(typeck.expr_ty(recv)),
                                    ),
                                };
                                self.emit(
                                    place,
                                    expr.hir_id,
                                    SyntaxEffectKind::Lend { mutable: m.is_mut() },
                                    line,
                                    vec![
                                        SyntaxIngredient::Macro(name),
                                        SyntaxIngredient::Implicit(implicit),
                                    ],
                                );
                            }
                            _ => {
                                let copy = ty_is_copy(
                                    self.tcx,
                                    typeck.expr_ty_adjusted(recv),
                                    recv.hir_id.owner,
                                );
                                self.emit(
                                    place,
                                    expr.hir_id,
                                    if copy {
                                        SyntaxEffectKind::Copy
                                    } else {
                                        SyntaxEffectKind::Move
                                    },
                                    line,
                                    vec![SyntaxIngredient::Macro(name)],
                                );
                            }
                        }
                    }
                } else {
                    self.descend_expansion(recv);
                }
                for a in args {
                    self.descend_expansion(a);
                }
            }
            ExprKind::AddrOf(hir::BorrowKind::Ref, Mutability::Not, inner)
                if !inner.span.from_expansion() && borrows_its_args(expr.span) =>
            {
                self.visit_expr(inner);
                if let Some(name) = user_macro_name(expr.span) {
                    let formatting = matches!(
                        expr.span.desugaring_kind(),
                        Some(DesugaringKind::FormatLiteral { .. })
                    ) || matches!(
                        innermost_macro(expr.span).as_deref(),
                        Some("format_args" | "format_args_nl" | "const_format_args")
                    );
                    self.record_macro_borrow(expr, inner, name, formatting);
                }
            }
            ExprKind::AddrOf(_, _, inner)
            | ExprKind::Unary(_, inner)
            | ExprKind::DropTemps(inner)
            | ExprKind::Cast(inner, _) => self.descend_expansion(inner),
            ExprKind::Array(es) | ExprKind::Tup(es) => {
                for e in es {
                    self.descend_expansion(e);
                }
            }
            ExprKind::Match(scrutinee, arms, _) => {
                if let Some(args) = dbg_args(expr) {
                    // `let r = dbg!(&b);` / `r = dbg!(&b);` passes `&b` directly
                    // to `r` — don't claim `dbg!` itself holds the borrow.
                    let is_unwrapped_init = args.len() == 1
                        && matches!(
                            self.tcx.parent_hir_node(expr.hir_id),
                            hir::Node::LetStmt(_)
                                | hir::Node::Expr(Expr {
                                    kind: ExprKind::Assign(..),
                                    ..
                                })
                        );
                    let mname = user_macro_name(expr.span).unwrap_or_else(|| "dbg!".to_owned());
                    for arg in args {
                        self.visit_expr(arg);
                        if is_unwrapped_init {
                            continue;
                        }
                        let (inner, explicit_borrow) = match arg.kind {
                            ExprKind::AddrOf(_, m, inner) => (inner, Some(m.is_mut())),
                            _ => (arg, None),
                        };
                        if let Some(place) = self.place_name(inner) {
                            let line = span_to_line(&arg.span, &self.tcx);
                            let typeck = self.tcx.typeck(arg.hir_id.owner);
                            let kind = if let Some(mutable) = explicit_borrow {
                                SyntaxEffectKind::Lend { mutable }
                            } else if let TyKind::Ref(_, _, m) = typeck.expr_ty_adjusted(arg).kind() {
                                SyntaxEffectKind::Lend { mutable: m.is_mut() }
                            } else if ty_is_copy(self.tcx, typeck.expr_ty_adjusted(arg), arg.hir_id.owner) {
                                SyntaxEffectKind::Copy
                            } else {
                                SyntaxEffectKind::Move
                            };
                            self.emit(
                                place,
                                expr.hir_id,
                                kind,
                                line,
                                vec![SyntaxIngredient::Macro(mname.clone())],
                            );
                        }
                    }
                    return;
                }
                self.descend_expansion(scrutinee);
                // For `while let` / `if let` desugared inside expansion: visit user arms
                for arm in arms {
                    if !arm.body.span.from_expansion() {
                        self.visit_expr(arm.body);
                    }
                }
            }
            ExprKind::If(cond, then_e, else_e) => {
                self.descend_expansion(cond);
                if !then_e.span.from_expansion() {
                    self.visit_expr(then_e);
                }
                if let Some(el) = else_e {
                    if !el.span.from_expansion() {
                        self.visit_expr(el);
                    }
                }
            }
            ExprKind::Loop(_, _, hir::LoopSource::Loop, _) => {
                self.record_break_alternatives(expr, &[]);
            }
            ExprKind::Let(let_e) => {
                self.descend_expansion(let_e.init);
            }
            ExprKind::Binary(_, l, r) => {
                self.descend_expansion(l);
                self.descend_expansion(r);
            }
            _ => {}
        }
    }

    fn record_for_loop(&mut self, expr: &'tcx Expr<'tcx>) {
        // `for pat in iter { body }` lowers to `match IntoIterator::into_iter(iter) { mut iter => ... }`
        let ExprKind::Match(ctor_call, [arm], _) = expr.kind else {
            return;
        };
        let span = ctor_call.span.with_parent(None);
        let Some(storage) = self
            .facts
            .iterators
            .iter()
            .find(|it| it.site.with_parent(None) == span)
        else {
            return;
        };
        let ExprKind::Call(_, [iter_arg]) = ctor_call.kind else {
            return;
        };
        let for_line = span_to_line(&iter_arg.span, &self.tcx);
        let typeck = self.tcx.typeck(iter_arg.hir_id.owner);
        let storage_ty = self.mir_body.local_decls[storage.storage].ty;
        let iterator_needs_drop = needs_drop_ty(self.tcx, storage_ty, expr.hir_id.owner);
        let iter_ty = typeck.expr_ty_adjusted(iter_arg);
        let head_is_iterator = !storage.collection && !iter_ty.is_ref();
        let Some((exact_path, root_local)) = self.exact_place_path(iter_arg) else {
            return;
        };
        let col_name = self.place_name(iter_arg).unwrap_or_else(|| exact_path.clone());
        let is_part = exact_path != col_name && root_local.is_some();

        // Find user pattern binding in the loop arm
        let user_binding = storage.bindings.first();
        let elem_copy = user_binding.is_some_and(|b| b.access == IteratorInput::Copy);
        let elem_ref = user_binding
            .is_some_and(|b| matches!(b.access, IteratorInput::Shared | IteratorInput::Mutable));

        let head_kind = if is_part && storage.collection {
            let moved = !ty_is_copy(self.tcx, iter_ty, iter_arg.hir_id.owner);
            Some(LoopHead::Part {
                path: exact_path,
                copy: elem_copy,
                moved,
            })
        } else if head_is_iterator && iterator_needs_drop {
            Some(LoopHead::Iterator)
        } else if storage.collection {
            if elem_ref && iterator_needs_drop {
                Some(LoopHead::Collection)
            } else if elem_copy {
                Some(LoopHead::CollectionCopy)
            } else if iterator_needs_drop {
                Some(LoopHead::Collection)
            } else {
                None
            }
        } else {
            None
        };
        let _ = arm;
        if let Some(lh) = head_kind {
            self.emit(
                col_name,
                expr.hir_id,
                SyntaxEffectKind::Move,
                for_line,
                vec![SyntaxIngredient::LoopHead(lh)],
            );
        }
    }

    fn record_try_move(&mut self, try_expr: &'tcx Expr<'tcx>) {
        let Some((read, kind)) = self.facts.value_flow.try_input(try_expr.span) else {
            return;
        };
        let OperandEffect::Move(source) = &read.effect else {
            return;
        };
        let place_name = if let Some(col) = self.facts.column(&source.place) {
            Some(col.name.clone())
        } else {
            self.local_name(source.place.local)
        };
        if let Some(name) = place_name {
            self.emit(
                name,
                try_expr.hir_id,
                SyntaxEffectKind::Move,
                read.site.row,
                vec![SyntaxIngredient::ViaTry(*kind)],
            );
        }
    }

    fn record_reslice_in_place(&mut self, lhs_expr: &'tcx Expr<'tcx>, rhs_expr: &'tcx Expr<'tcx>) {
        let typeck = self.tcx.typeck(lhs_expr.hir_id.owner);
        if !typeck.node_type(lhs_expr.hir_id).is_ref() {
            return;
        }
        let Some(lhs_hid) = self.hir_local_of_path(lhs_expr) else {
            return;
        };
        let (part, matched) = match rhs_expr.kind {
            ExprKind::AddrOf(_, _, mut place) => {
                let mut has_index = false;
                let mut steps = 0usize;
                loop {
                    match place.kind {
                        ExprKind::Index(base, _, _) => {
                            has_index = true;
                            place = base;
                        }
                        ExprKind::Unary(UnOp::Deref, inner) => place = inner,
                        _ => break,
                    }
                    steps += 1;
                }
                (has_index, steps > 0 && self.hir_local_of_path(place) == Some(lhs_hid))
            }
            // `r = r;` with r a `&mut` (reborrow coercion)
            ExprKind::Path(_)
                if self.hir_local_of_path(rhs_expr) == Some(lhs_hid)
                    && matches!(
                        typeck.node_type(lhs_expr.hir_id).kind(),
                        TyKind::Ref(_, _, Mutability::Mut)
                    ) =>
            {
                (false, true)
            }
            _ => (false, false),
        };
        if !matched {
            return;
        }
        let Some(lhs_local) = self.mir_local_of_hir(lhs_hid) else {
            return;
        };
        let Some(lhs_name) = self.local_name(lhs_local) else {
            return;
        };
        let line = span_to_line(&lhs_expr.span, &self.tcx);
        // Find the single named lender held by `lhs_local` at/before `line`.
        let mut lenders: BTreeSet<(String, bool)> = BTreeSet::new();
        for loan in &self.facts.loans {
            if !loan.runs || loan.line > line {
                continue;
            }
            let holds = loan.holders.iter().any(|h| h.local == lhs_local && h.projection.is_empty())
                || loan.direct_holders.iter().any(|h| h.local == lhs_local && h.projection.is_empty());
            if !holds {
                continue;
            }
            if loan.lender_local == Some(lhs_local) {
                continue;
            }
            let lender = loan
                .lender_place
                .as_ref()
                .and_then(|p| self.facts.column(p).map(|c| c.name.clone()))
                .or_else(|| loan.lender_local.and_then(|l| self.local_name(l)))
                .unwrap_or_else(|| loan.lender.trim_start_matches('*').to_owned());
            if !lender.is_empty() && lender != lhs_name {
                lenders.insert((lender, loan.kind.is_exclusive()));
            }
        }
        if lenders.len() == 1 {
            let (lender, mutable) = lenders.into_iter().next().unwrap();
            self.emit(
                lhs_name,
                lhs_expr.hir_id,
                SyntaxEffectKind::Note,
                line,
                vec![SyntaxIngredient::Note(BodyNote::ReslicedInPlace {
                    lender,
                    mutable,
                    part,
                })],
            );
        }
    }

    /// Collect `BreakAlt` annotations for loops / labeled blocks whose value
    /// comes from multiple `break` expressions (or labeled block tail).
    fn record_break_alternatives(&mut self, expr: &'tcx Expr<'tcx>, dst_places: &[String]) {
        let target_id = match expr.kind {
            ExprKind::Loop(_, _, hir::LoopSource::Loop, _) => expr.hir_id,
            ExprKind::Block(b, Some(_)) => b.hir_id,
            _ => return,
        };
        let values = collect_break_values(self.tcx, expr, target_id);
        if values.len() < 2 {
            return;
        }
        let first = self.hir_local_of_path(values[0].0);
        if first.is_some() && values.iter().all(|(v, _)| self.hir_local_of_path(v) == first) {
            return;
        }
        let end_line = span_end_line(&expr.span, &self.tcx);
        let skipped = |value: &Expr<'_>| {
            let span = value.span.with_parent(None);
            let inside = |effect: &Span| {
                effect.ctxt() == span.ctxt() && !effect.is_empty() && span.contains(*effect)
            };
            let join = self.facts.joins.get(&expr.hir_id).map(|j| j.at.block);
            let sites = || {
                self.facts
                    .effect_sites
                    .iter()
                    .filter(|(effect, _)| inside(effect))
                    .flat_map(|(_, sites)| sites)
                    .filter(|(block, _)| {
                        !join.is_some_and(|j| {
                            self.mir_body.basic_blocks.dominators().dominates(j, *block)
                        })
                    })
            };
            sites().any(|(_, runs)| !runs) && !sites().any(|(_, runs)| *runs)
        };
        let runtime: Vec<bool> = values.iter().map(|(v, _)| skipped(v)).collect();
        let single = runtime.iter().filter(|&&sk| !sk).count() == 1;
        for ((value, brk), is_skipped) in values.iter().zip(runtime) {
            let parts: Vec<&Expr<'tcx>> = match value.kind {
                ExprKind::Tup(es) => es.iter().collect(),
                ExprKind::Struct(_, fields, _) => fields.iter().map(|f| f.expr).collect(),
                _ => vec![*value],
            };
            let end = match expr.kind {
                ExprKind::Block(b, Some(_))
                    if b.expr.is_some_and(|t| t.hir_id == value.hir_id) =>
                {
                    AltEnd::BlockTail
                }
                ExprKind::Block(_, Some(_)) => AltEnd::Block,
                _ => AltEnd::Loop,
            };
            let reborrow = {
                let mut issued = self.facts.loans.iter().filter(|loan| {
                    loan.through.is_some()
                        && loan.issue.is_some_and(|loc| {
                            self.mir_body.source_info(loc).span.source_equal(value.span)
                        })
                });
                issued
                    .next()
                    .and_then(|loan| issued.next().is_none().then_some(loan.loan))
            };
            let rt = if is_skipped {
                AltRuntime::Skipped
            } else if single {
                AltRuntime::Selected
            } else {
                AltRuntime::Possible
            };
            for part in &parts {
                let mut root: &Expr = part;
                while let ExprKind::Field(inner, _) = root.kind {
                    root = inner;
                }
                let in_loop = self
                    .hir_local_of_path(root)
                    .is_some_and(|l| expr.span.contains(self.tcx.hir_span(l)))
                    || self.hir_local_of_path(root).is_some_and(|l| {
                        self.moved_on_other_ways_out(expr, value, &self.bindings.binding_name(&self.tcx, l))
                    });
                let alt = BreakAlt {
                    brk: brk.clone(),
                    in_loop,
                    end,
                    reborrow,
                    runtime: rt,
                };
                let typeck = self.tcx.typeck(part.hir_id.owner);
                let inner = match part.kind {
                    ExprKind::AddrOf(_, _, inner) => inner,
                    _ => part,
                };
                if let Some(src_name) = self.place_name(inner) {
                    let kind = match part.kind {
                        ExprKind::AddrOf(_, m, _) => SyntaxEffectKind::Lend { mutable: m.is_mut() },
                        _ if ty_is_copy(self.tcx, typeck.expr_ty_adjusted(part), part.hir_id.owner) => {
                            SyntaxEffectKind::Copy
                        }
                        _ => SyntaxEffectKind::Move,
                    };
                    self.emit(
                        src_name,
                        part.hir_id,
                        kind,
                        end_line,
                        vec![SyntaxIngredient::BreakAlt(Box::new(alt.clone()))],
                    );
                }
            }
            let alt = BreakAlt {
                brk: brk.clone(),
                in_loop: false,
                end,
                reborrow,
                runtime: rt,
            };
            for dst in dst_places {
                self.emit(
                    dst.clone(),
                    expr.hir_id,
                    SyntaxEffectKind::Init,
                    end_line,
                    vec![SyntaxIngredient::BreakAlt(Box::new(alt.clone()))],
                );
                if let ExprKind::AddrOf(_, m, _) = value.kind {
                    self.emit(
                        dst.clone(),
                        expr.hir_id,
                        SyntaxEffectKind::Borrow { mutable: m.is_mut() },
                        end_line,
                        vec![SyntaxIngredient::BreakAlt(Box::new(alt.clone()))],
                    );
                }
            }
        }
    }

    fn moved_on_other_ways_out(
        &self,
        loop_expr: &'tcx Expr<'tcx>,
        value: &'tcx Expr<'tcx>,
        name: &str,
    ) -> bool {
        let mine = match self.tcx.parent_hir_node(value.hir_id) {
            hir::Node::Expr(e) if matches!(e.kind, ExprKind::Break(..)) => Some(e.hir_id),
            _ => None,
        };
        match loop_expr.kind {
            ExprKind::Loop(_, _, hir::LoopSource::Loop, _) => {
                let Some(facts) = self.facts.loops.get(&loop_expr.hir_id) else {
                    return false;
                };
                let Some(local) = facts.entry.locals.get(name).copied().flatten() else {
                    return false;
                };
                let mut others = facts
                    .edges
                    .iter()
                    .filter(|edge| {
                        edge.runs && edge.kind == LoopEdgeKind::Break && edge.jump != mine
                    })
                    .peekable();
                others.peek().is_some()
                    && others.all(|edge| {
                        edge.state.locals.get(name) == Some(&Some(local))
                            && edge.state.state.get(name) == Some(&crate::facts::table::Init::Moved)
                    })
            }
            _ => false,
        }
    }

    /// Record `Via(BorrowVia)` for a `let` / assignment / pattern binding from a
    /// call or `&mut t` part destructuring.
    fn record_binding_via(
        &mut self,
        pat: &'tcx hir::Pat<'tcx>,
        init: &'tcx Expr<'tcx>,
        line: usize,
        from_pattern_match: bool,
    ) {
        // Case 1: `let (a, b) = &mut t;` / `match &mut t { (a, b) => ... }` -> `ViaCarrier::Part`
        let mut init_unwrapped = init;
        while let ExprKind::DropTemps(inner) = init_unwrapped.kind {
            init_unwrapped = inner;
        }
        if let ExprKind::AddrOf(_, m, place_expr) = init_unwrapped.kind {
            if let Some(whole) = self.place_name(place_expr) {
                pat.each_binding(|_, hir_id, _, _| {
                    if let Some(part_path) = self.binding_part_path(hir_id) {
                        let part = format!("{whole}.{part_path}");
                        if self.known_columns.contains(&part) {
                            let to_name = self
                                .mir_local_of_hir(hir_id)
                                .and_then(|l| self.local_name(l))
                                .unwrap_or_else(|| self.bindings.binding_name(&self.tcx, hir_id));
                            let via = BorrowVia {
                                func: part,
                                lenders: vec![whole.clone()],
                                also_unnamed: false,
                                tie: ArgTie::default(),
                                carrier: ViaCarrier::Part,
                                passed_on: Vec::new(),
                            };
                            let mutable = m.is_mut();
                            self.emit(
                                to_name,
                                init.hir_id,
                                SyntaxEffectKind::Borrow { mutable },
                                line,
                                vec![SyntaxIngredient::Via(Box::new(via))],
                            );
                        }
                    }
                });
            }
        }

        // Case 2: Call result bound to a reference / borrow-holding variable (or pattern binding).
        // Recurse through `Block` tails and `If` / `Match` arms so `let w = match c { ... => first_word(&a) }` gets `Via`.
        let mut leaves: Vec<&'tcx Expr<'tcx>> = Vec::new();
        collect_value_leaves(init_unwrapped, &mut leaves);
        for leaf in leaves {
            let call = peel_try_expr(leaf);
            if !call.span.from_expansion() && matches!(call.kind, ExprKind::Call(..) | ExprKind::MethodCall(..)) {
                let call_line = span_to_line(&call.span, &self.tcx);
                let via_try = call.hir_id != leaf.hir_id;
                pat.each_binding(|_, hir_id, _, _| {
                    let Some(local) = self.mir_local_of_hir(hir_id) else {
                        return;
                    };
                    let Some(dst_name) = self.local_name(local) else {
                        return;
                    };
                    let dst_ty = self.mir_body.local_decls[local].ty;
                    let dst_is_ref = dst_ty.is_ref();
                    let dst_is_mutref = matches!(dst_ty.kind(), TyKind::Ref(_, _, Mutability::Mut));
                    let holds_borrow = dst_is_ref
                        || dst_ty
                            .walk()
                            .any(|g| matches!(g.kind(), GenericArgKind::Lifetime(_)));
                    if !holds_borrow {
                        return;
                    }
                    let by_ref = self
                        .tcx
                        .typeck(hir_id.owner)
                        .pat_binding_modes()
                        .get(hir_id)
                        .is_some_and(|m| !matches!(m.0, hir::ByRef::No));
                    let field_of = self.binding_part_path(hir_id).is_some();
                    self.record_call_result_via(
                        call,
                        local,
                        &dst_name,
                        None,
                        dst_ty,
                        dst_is_ref,
                        dst_is_mutref,
                        call_line,
                        from_pattern_match,
                        by_ref,
                        field_of,
                        via_try,
                    );
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn record_call_result_via(
        &mut self,
        call: &'tcx Expr<'tcx>,
        dst_local: Local,
        dst_name: &str,
        target_col_filter: Option<&str>,
        dst_ty: Ty<'tcx>,
        dst_is_ref: bool,
        dst_is_mutref: bool,
        line: usize,
        from_pattern: bool,
        by_ref: bool,
        field_of: bool,
        via_try: bool,
    ) {
        if self.is_struct_ctor_call(call) {
            return;
        }
        // `let ref t = call(...)` binds `t` by borrowing the temporary holding
        // `call`'s result, never by receiving a reference returned by `call`.
        if !from_pattern && by_ref {
            return;
        }
        let typeck = self.tcx.typeck(call.hir_id.owner);
        // `if let Some(ref r) = make(c)` where `make` returns an owned `Option<String>`
        // borrows the temporary holding the owned result, not a returned reference.
        if from_pattern && by_ref && !typeck.expr_ty(call).is_ref() {
            return;
        }
        let Some(base_func) = self.callee_name_for_call(call) else {
            return;
        };
        let (borrower, mut passed_on, narrowed_target) = self.borrowing_call_chain(call);
        let call_tie = self.call_arg_tie(call);
        let borrower_tie = if borrower.hir_id == call.hir_id {
            call_tie.clone()
        } else {
            self.call_arg_tie(borrower)
        };
        let copied_out = self.copied_out_of_call(call, narrowed_target);
        // Fire the signature-tie only when the call's signature actually ties
        // a non-'static lifetime / reference-carrying type parameter in its
        // return type to at least one input argument.
        if call_tie.tied.is_empty() && borrower_tie.tied.is_empty() && copied_out.is_none() {
            return;
        }
        // Restrict to MIR loans actually carried through THIS call (never
        // direct borrows from sibling arms or other statements on the row).
        let call_rel = self.call_relationship(call);
        let call_loans: Option<BTreeSet<usize>> = if let Some(rel) = call_rel {
            let Some(res) = rel.holders.as_ref().and_then(|h| h.result.as_ref()) else {
                return;
            };
            let mut ids = res.argument_loans.clone();
            for slot in &res.slots {
                ids.extend(slot.loans.iter().copied());
            }
            if ids.is_empty() {
                return;
            }
            Some(ids)
        } else {
            None
        };
        let call_span = call.span.source_callsite();

        // Find all loans held by `dst_local` via THIS call on this row.
        let mut lenders: Vec<(String, bool)> = Vec::new();
        let mut holder_cols: BTreeSet<String> = BTreeSet::new();
        for loan in &self.facts.loans {
            if !loan.runs {
                continue;
            }
            if let Some(ref ids) = call_loans {
                if !ids.contains(&loan.loan) {
                    continue;
                }
            } else {
                // Non-MIR-call constructor (`Some(&a)`): require either `via_call`
                // or a borrow issued inside this call expression's span.
                let from_this_expr = loan.via_call.iter().any(|p| p.local == dst_local)
                    || loan.issue.is_some_and(|loc| {
                        call_span.contains(self.mir_body.source_info(loc).span.source_callsite())
                    });
                if !from_this_expr {
                    continue;
                }
            }
            let matching_places: Vec<&crate::facts::PlaceId> = loan
                .via_call
                .iter()
                .chain(&loan.holders)
                .chain(&loan.direct_holders)
                .filter(|p| {
                    p.local == dst_local
                        && target_col_filter.is_none_or(|want| {
                            self.facts.column(p).is_some_and(|c| c.name == want)
                        })
                })
                .collect();
            if matching_places.is_empty() {
                continue;
            }
            // Must be issued at/before this call (on the same row or earlier for carried borrows)
            if loan.line > line {
                continue;
            }
            for p in matching_places {
                if let Some(c) = self.facts.column(p) {
                    holder_cols.insert(c.name.clone());
                }
            }
            let lender_name = loan
                .through
                .as_ref()
                .cloned()
                .or_else(|| {
                    loan.lender_place
                        .as_ref()
                        .and_then(|p| self.facts.column(p).map(|c| c.name.clone()))
                })
                .or_else(|| loan.lender_local.and_then(|l| self.local_name(l)))
                .unwrap_or_else(|| loan.lender.trim_start_matches('*').to_owned());
            if lender_name.is_empty() || lender_name == dst_name {
                continue;
            }
            let mutable = loan.kind.is_exclusive();
            if !lenders.iter().any(|(n, _)| n == &lender_name) {
                lenders.push((lender_name, mutable));
            }
        }
        if lenders.is_empty() {
            return;
        }
        let func = match borrower.kind {
            ExprKind::MethodCall(seg, ..) if !passed_on.is_empty() => seg.ident.as_str().to_owned(),
            _ => base_func,
        };
        if via_try {
            passed_on.push(crate::svg_generator::hover_messages::TRY_PASSES_ON.to_owned());
        }
        let lender_names: Vec<String> = lenders.iter().map(|(n, _)| n.clone()).collect();
        let base_via = if let Some(inner) = copied_out {
            if dst_is_ref {
                let inner_fn = match inner.kind {
                    ExprKind::MethodCall(seg, ..) => seg.ident.as_str().to_owned(),
                    _ => func.clone(),
                };
                BorrowVia {
                    func: inner_fn,
                    lenders: lender_names,
                    also_unnamed: false,
                    tie: ArgTie::default(),
                    carrier: ViaCarrier::PatternBinding {
                        from_call: true,
                        moved: dst_is_mutref,
                        field_of: false,
                    },
                    passed_on: Vec::new(),
                }
            } else {
                self.build_call_via(
                    call,
                    borrower,
                    func,
                    lender_names,
                    passed_on,
                    dst_is_ref,
                    dst_is_mutref,
                    from_pattern,
                    by_ref,
                    field_of,
                )
            }
        } else {
            self.build_call_via(
                call,
                borrower,
                func,
                lender_names,
                passed_on,
                dst_is_ref,
                dst_is_mutref,
                from_pattern,
                by_ref,
                field_of,
            )
        };
        if holder_cols.is_empty() {
            holder_cols.insert(target_col_filter.unwrap_or(dst_name).to_owned());
        }
        let field_carrier = if matches!(dst_ty.kind(), TyKind::Tuple(_)) {
            ViaCarrier::TupleField
        } else {
            ViaCarrier::StructField
        };
        for (_, mutable) in lenders {
            for target_col in &holder_cols {
                let mut via = base_via.clone();
                if !from_pattern
                    && !dst_is_ref
                    && target_col_filter.is_none()
                    && target_col != dst_name
                    && via.carrier == ViaCarrier::Value
                {
                    via.carrier = field_carrier;
                }
                self.emit(
                    target_col.clone(),
                    call.hir_id,
                    SyntaxEffectKind::Borrow { mutable },
                    line,
                    vec![SyntaxIngredient::Via(Box::new(via))],
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_call_via(
        &self,
        call: &'tcx Expr<'tcx>,
        borrower: &'tcx Expr<'tcx>,
        func: String,
        lenders: Vec<String>,
        passed_on: Vec<String>,
        dst_is_ref: bool,
        dst_is_mutref: bool,
        from_pattern: bool,
        by_ref: bool,
        field_of: bool,
    ) -> BorrowVia {
        if from_pattern {
            let one_lt = self.call_result_has_one_lifetime(call);
            let tie = if one_lt {
                self.call_arg_tie(call)
            } else {
                ArgTie::default()
            };
            let also_unnamed = one_lt && tie.unnamed > 0;
            BorrowVia {
                func,
                lenders,
                also_unnamed,
                tie,
                carrier: if by_ref {
                    ViaCarrier::PatternRef
                } else {
                    ViaCarrier::PatternBinding {
                        from_call: true,
                        moved: dst_is_mutref,
                        field_of,
                    }
                },
                passed_on: Vec::new(),
            }
        } else {
            let tie = self.call_arg_tie(borrower);
            let also_unnamed = self.call_arg_tie(call).unnamed > 0;
            BorrowVia {
                func,
                lenders,
                also_unnamed,
                tie,
                carrier: if dst_is_ref {
                    ViaCarrier::Reference
                } else {
                    ViaCarrier::Value
                },
                passed_on,
            }
        }
    }

    /// Walk pass-through method calls (`w.last_mut().unwrap()` -> `(w.last_mut(), ["unwrap"])`).
    fn borrowing_call_chain(
        &self,
        call: &'tcx Expr<'tcx>,
    ) -> (&'tcx Expr<'tcx>, Vec<String>, Option<(&'tcx Expr<'tcx>, bool)>) {
        let mut steps = vec![call];
        let mut c = call;
        while let ExprKind::MethodCall(_, recv, ..) = c.kind {
            if c.span.from_expansion()
                || recv.span.from_expansion()
                || !matches!(recv.kind, ExprKind::MethodCall(..) | ExprKind::Call(..))
            {
                break;
            }
            let tie = self.call_arg_tie(c);
            if !(tie.receiver && tie.tied == [0] && tie.stored_in.is_empty() && tie.unnamed == 0) {
                break;
            }
            c = recv;
            steps.push(c);
        }
        // Check narrowed target (`copied` / `cloned` out of `&&T`)
        let typeck = self.tcx.typeck(call.hir_id.owner);
        let peel = |t: Ty<'tcx>| -> Ty<'tcx> {
            match t.kind() {
                TyKind::Adt(def, args)
                    if self.tcx.is_diagnostic_item(rustc_span::sym::Option, def.did())
                        || self.tcx.is_diagnostic_item(rustc_span::sym::Result, def.did()) =>
                {
                    args.type_at(0)
                }
                _ => t,
            }
        };
        let holds_ref = |t: Ty<'tcx>| {
            t.walk()
                .any(|g| matches!(g.kind(), GenericArgKind::Lifetime(_)))
        };
        let erase = |t: Ty<'tcx>| self.tcx.erase_and_anonymize_regions(t);
        let outer = peel(typeck.expr_ty(call));
        let narrowed = steps.iter().rev().find_map(|&inner| {
            let from = peel(typeck.expr_ty(inner));
            let TyKind::Ref(_, pointee, _) = from.kind() else {
                return None;
            };
            if !holds_ref(*pointee) {
                None
            } else if erase(from) == erase(outer) {
                Some((inner, false)) // Pointer
            } else if inner.hir_id != call.hir_id && erase(*pointee) == erase(outer) {
                Some((inner, true)) // Pointee (copied out)
            } else {
                None
            }
        });

        let mut passed: Vec<String> = steps[..steps.len() - 1]
            .iter()
            .filter_map(|e| match e.kind {
                ExprKind::MethodCall(seg, ..) => Some(seg.ident.as_str().to_owned()),
                _ => None,
            })
            .collect();
        passed.reverse();
        (steps[steps.len() - 1], passed, narrowed)
    }

    fn copied_out_of_call(
        &self,
        _call: &'tcx Expr<'tcx>,
        narrowed: Option<(&'tcx Expr<'tcx>, bool)>,
    ) -> Option<&'tcx Expr<'tcx>> {
        narrowed.and_then(|(inner, is_pointee)| is_pointee.then_some(inner))
    }

    fn callee_sig(
        &self,
        call: &'tcx Expr<'tcx>,
    ) -> Option<(ty::FnSig<'tcx>, Option<GenericArgsRef<'tcx>>, Vec<&'tcx Expr<'tcx>>, Option<DefId>)> {
        let typeck = self.tcx.typeck(call.hir_id.owner);
        match call.kind {
            ExprKind::Call(fn_expr, args) => {
                let fty = typeck.node_type_opt(fn_expr.hir_id)?;
                match fty.kind() {
                    TyKind::FnDef(def_id, gargs) => {
                        if let Some((sig, gargs, impl_m)) = self.impl_view_sig(call, *def_id, gargs) {
                            return Some((sig, Some(gargs), args.iter().collect(), Some(impl_m)));
                        }
                        let sig = self.tcx.fn_sig(*def_id).instantiate_identity().skip_norm_wip();
                        Some((
                            self.tcx.liberate_late_bound_regions(*def_id, sig),
                            Some(*gargs),
                            args.iter().collect(),
                            Some(*def_id),
                        ))
                    }
                    TyKind::FnPtr(..) => {
                        let sig = fty.fn_sig(self.tcx);
                        let scope = call.hir_id.owner.to_def_id();
                        Some((
                            self.tcx.liberate_late_bound_regions(scope, sig),
                            None,
                            args.iter().collect(),
                            None,
                        ))
                    }
                    _ => None,
                }
            }
            ExprKind::MethodCall(_, rcvr, args, _) => {
                let def_id = typeck.type_dependent_def_id(call.hir_id)?;
                let mut all = vec![rcvr];
                all.extend(args.iter());
                if let Some((sig, gargs, impl_m)) = typeck
                    .node_args_opt(call.hir_id)
                    .and_then(|gargs| self.impl_view_sig(call, def_id, gargs))
                {
                    return Some((sig, Some(gargs), all, Some(impl_m)));
                }
                let sig = self.tcx.fn_sig(def_id).instantiate_identity().skip_norm_wip();
                Some((
                    self.tcx.liberate_late_bound_regions(def_id, sig),
                    typeck.node_args_opt(call.hir_id),
                    all,
                    Some(def_id),
                ))
            }
            _ => None,
        }
    }

    fn impl_view_sig(
        &self,
        call: &'tcx Expr<'tcx>,
        def_id: DefId,
        gargs: GenericArgsRef<'tcx>,
    ) -> Option<(ty::FnSig<'tcx>, GenericArgsRef<'tcx>, DefId)> {
        let tcx = self.tcx;
        tcx.trait_of_assoc(def_id)?;
        let env = typing_env(tcx, call.hir_id.owner);
        let inst = ty::Instance::try_resolve(tcx, env, def_id, tcx.erase_and_anonymize_regions(gargs)).ok()??;
        let ty::InstanceKind::Item(impl_m) = inst.def else {
            return None;
        };
        let impl_id = tcx.trait_impl_of_assoc(impl_m)?;
        let trait_ref = tcx.impl_trait_ref(impl_id).instantiate_identity().skip_norm_wip();
        let own = ty::GenericArgs::identity_for_item(tcx, impl_m);
        let parent = tcx.generics_of(impl_id).count();
        let args = tcx.mk_args_from_iter(trait_ref.args.iter().chain(own.iter().skip(parent)));
        let sig = tcx.fn_sig(def_id).instantiate(tcx, args).skip_norm_wip();
        Some((tcx.liberate_late_bound_regions(impl_m, sig), inst.args, impl_m))
    }

    fn include_outliving_regions(&self, def_id: DefId, regions: &mut Vec<ty::Region<'tcx>>) {
        let outlives: Vec<(ty::Region<'tcx>, ty::Region<'tcx>)> = self
            .tcx
            .predicates_of(def_id)
            .predicates
            .iter()
            .filter_map(|(clause, _)| clause.as_region_outlives_clause())
            .map(|pred| {
                let ty::OutlivesPredicate(a, b) = pred.skip_binder();
                (a, b)
            })
            .collect();
        let mut grew = true;
        while grew {
            grew = false;
            for (a, b) in &outlives {
                if regions.contains(b) && !a.is_static() && !regions.contains(a) {
                    regions.push(*a);
                    grew = true;
                }
            }
        }
    }

    fn call_result_has_one_lifetime(&self, call: &'tcx Expr<'tcx>) -> bool {
        let Some((sig, _, _, _)) = self.callee_sig(call) else {
            return false;
        };
        let mut regions: Vec<ty::Region<'tcx>> = Vec::new();
        for g in sig.output().walk() {
            match g.kind() {
                GenericArgKind::Lifetime(r) => {
                    if !regions.contains(&r) {
                        regions.push(r);
                    }
                }
                GenericArgKind::Type(t) if matches!(t.kind(), TyKind::Param(_)) => return false,
                _ => {}
            }
        }
        regions.len() == 1 && !regions[0].is_static()
    }

    fn call_arg_tie(&self, call: &'tcx Expr<'tcx>) -> ArgTie {
        let Some((sig, gargs, args, def_id)) = self.callee_sig(call) else {
            return ArgTie::default();
        };
        let output = sig.output();
        let carries_ref = |index: u32| -> bool {
            match gargs.and_then(|g| g.get(index as usize).copied()) {
                Some(arg) => arg.walk().any(|g| matches!(g.kind(), GenericArgKind::Lifetime(_))),
                None => true,
            }
        };
        let mut regions: Vec<ty::Region<'tcx>> = Vec::new();
        let mut params: Vec<u32> = Vec::new();
        for g in output.walk() {
            match g.kind() {
                GenericArgKind::Lifetime(r) if !r.is_static() => regions.push(r),
                GenericArgKind::Type(t) => {
                    if let TyKind::Param(p) = t.kind() {
                        if carries_ref(p.index) {
                            params.push(p.index);
                        }
                    }
                }
                _ => {}
            }
        }
        if !params.is_empty() {
            if let Some(def_id) = def_id {
                let bound = params.clone();
                for (clause, _) in self.tcx.predicates_of(def_id).predicates.iter() {
                    let Some(pred) = clause.as_trait_clause() else {
                        continue;
                    };
                    let pred = pred.skip_binder();
                    if !matches!(pred.self_ty().kind(), TyKind::Param(p) if bound.contains(&p.index))
                    {
                        continue;
                    }
                    for arg in pred.trait_ref.args.iter().skip(1) {
                        for g in arg.walk() {
                            match g.kind() {
                                GenericArgKind::Lifetime(r)
                                    if !r.is_static() && !regions.contains(&r) =>
                                {
                                    regions.push(r)
                                }
                                GenericArgKind::Type(t) => {
                                    if let TyKind::Param(p) = t.kind() {
                                        if carries_ref(p.index) && !params.contains(&p.index) {
                                            params.push(p.index);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        if let Some(def_id) = def_id {
            for (clause, _) in self.tcx.predicates_of(def_id).predicates.iter() {
                let Some(pred) = clause.as_type_outlives_clause() else {
                    continue;
                };
                let ty::OutlivesPredicate(t, r) = pred.skip_binder();
                if let TyKind::Param(p) = t.kind() {
                    if regions.contains(&r) && carries_ref(p.index) && !params.contains(&p.index) {
                        params.push(p.index);
                    }
                }
            }
        }
        let direct = regions.clone();
        if let Some(def_id) = def_id {
            self.include_outliving_regions(def_id, &mut regions);
        }
        let shares_in = |t: Ty<'tcx>, regs: &[ty::Region<'tcx>]| -> bool {
            t.walk().any(|g| match g.kind() {
                GenericArgKind::Lifetime(r) => regs.contains(&r),
                GenericArgKind::Type(t) => {
                    matches!(t.kind(), TyKind::Param(p) if params.contains(&p.index))
                }
                GenericArgKind::Const(_) => false,
            })
        };
        let shares = |t: Ty<'tcx>| shares_in(t, &regions);

        let constructs_variant = matches!(call.kind, ExprKind::Call(callee, _) if {
            let typeck = self.tcx.typeck(callee.hir_id.owner);
            matches!(callee.kind, ExprKind::Path(ref q) if matches!(typeck.qpath_res(q, callee.hir_id), Res::Def(DefKind::Ctor(hir::def::CtorOf::Variant, _), _)))
        });
        let mut tie = ArgTie {
            receiver: matches!(call.kind, ExprKind::MethodCall(..)),
            receiver_is_ref: sig.inputs().first().is_some_and(|ty| ty.is_ref()),
            total: args.len(),
            constructs_variant,
            ..ArgTie::default()
        };
        let mut holds_all_literal = false;
        if !regions.is_empty() || !params.is_empty() {
            for (index, (input, arg)) in sig.inputs().iter().zip(&args).enumerate() {
                if index != 0
                    && def_id.is_some_and(|d| {
                        self.tcx
                            .is_diagnostic_item(Symbol::intern("mem_replace"), d)
                    })
                {
                    continue;
                }
                let (place, content) = match input.kind() {
                    TyKind::Ref(r, inner, _) => (regions.contains(r), shares(*inner)),
                    _ => (false, shares(*input)),
                };
                if !(place || content) {
                    continue;
                }
                holds_all_literal = matches!(
                    arg.kind,
                    ExprKind::Array(..)
                        | ExprKind::Struct(..)
                        | ExprKind::Tup(..)
                        | ExprKind::Repeat(..)
                );
                let via_outlives = match input.kind() {
                    TyKind::Ref(r, inner, _) => {
                        !direct.contains(r) && !shares_in(*inner, &direct)
                    }
                    _ => !shares_in(*input, &direct),
                };
                let by_value = !matches!(input.kind(), TyKind::Ref(..));
                let referent_is_ref = !place
                    && match input.kind() {
                        TyKind::Ref(_, inner, _) => match inner.kind() {
                            TyKind::Ref(r, ..) => regions.contains(r),
                            TyKind::Param(p) => {
                                params.contains(&p.index)
                                    && gargs
                                        .and_then(|g| g.get(p.index as usize))
                                        .and_then(|a| a.as_type())
                                        .is_some_and(|t| t.is_ref())
                            }
                            _ => false,
                        },
                        _ => false,
                    };
                tie.tied.push(index);
                tie.via_outlives |= via_outlives;
                if content && !place && !by_value {
                    tie.stored_in.push(StoredTie {
                        index,
                        name: self.stored_in_name(arg, referent_is_ref),
                        referent_is_ref,
                    });
                }
                let named = self.arg_has_named_column(arg);
                if !named && !matches!(arg.kind, ExprKind::Closure(..)) {
                    tie.unnamed += 1;
                }
            }
        }
        tie.holds_all = tie.tied.len() == 1 && holds_all_literal;
        let record = self
            .call_relationship(call)
            .filter(|r| r.kind == RelCallKind::Direct);
        tie.enum_holds_reference = record.and_then(|r| r.enum_holds_reference);
        if tie.enum_holds_reference.is_some() {
            tie.holds_all = false;
        }
        if tie.tied.len() >= 2 {
            tie.returns_alternatives = record
                .and_then(|r| r.return_sources.as_ref())
                .and_then(|sources| {
                    sources
                        .iter()
                        .map(|s| match s {
                            ReturnSource::Input { index, .. } => Some(*index),
                            _ => None,
                        })
                        .collect::<Option<BTreeSet<_>>>()
                })
                .is_some_and(|inputs| inputs.into_iter().eq(tie.tied.iter().copied()));
            tie.proven_lender = record
                .and_then(|r| r.return_lender.as_ref())
                .map(|p| p.name.clone());
            if let Some(rec) = record {
                let mut variants = BTreeMap::<_, Vec<_>>::new();
                for payload in &rec.return_payloads {
                    if payload.sources.iter().all(|s| *s == ReturnSource::Absent) {
                        continue;
                    }
                    variants
                        .entry(&payload.variant)
                        .or_default()
                        .push(payload.lender.as_ref());
                }
                for (variant, lenders) in variants {
                    if let Some(first) = lenders.first().copied().flatten() {
                        if lenders.iter().all(|p| *p == Some(first)) {
                            tie.variant_lenders.push((variant.clone(), first.name.clone()));
                        }
                    }
                }
            }
        }
        if let [index] = tie.tied.as_slice() {
            if tie.stored_in.is_empty() {
                if let Some(src) =
                    crate::facts::reference_argument_source(self.tcx, self.mir_body, call.span, *index)
                {
                    tie.reference_source = Some(src);
                }
            }
        }
        tie
    }

    fn arg_has_named_column(&self, arg: &'tcx Expr<'tcx>) -> bool {
        match arg.kind {
            ExprKind::AddrOf(_, _, inner)
            | ExprKind::Unary(UnOp::Deref, inner)
            | ExprKind::DropTemps(inner) => self.arg_has_named_column(inner),
            ExprKind::Path(_) | ExprKind::Field(..) | ExprKind::Index(..) => self
                .place_name(arg)
                .is_some_and(|n| self.known_columns.contains(&n)),
            ExprKind::Tup(es) | ExprKind::Array(es) => es.iter().any(|e| self.arg_has_named_column(e)),
            ExprKind::Struct(_, fields, _) => {
                fields.iter().any(|f| self.arg_has_named_column(f.expr))
            }
            ExprKind::Call(_, args) => args.iter().any(|a| self.arg_has_named_column(a)),
            ExprKind::MethodCall(_, recv, args, _) => {
                self.arg_has_named_column(recv) || args.iter().any(|a| self.arg_has_named_column(a))
            }
            _ => false,
        }
    }

    fn stored_in_name(&self, arg: &'tcx Expr<'tcx>, is_ref: bool) -> Option<String> {
        let typeck = self.tcx.typeck(arg.hir_id.owner);
        let adjs = typeck.expr_adjustments(arg);
        let place = if let Some(bpos) = adjs.iter().position(|a| matches!(a.kind, Adjust::Borrow(_))) {
            let mut place = arg;
            for a in &adjs[..bpos] {
                if let Adjust::Deref(DerefAdjustKind::Builtin) = a.kind {
                    match place.kind {
                        ExprKind::AddrOf(_, _, inner) => place = inner,
                        _ => return None,
                    }
                }
            }
            place
        } else {
            match arg.kind {
                ExprKind::AddrOf(_, _, inner) => inner,
                _ => return None,
            }
        };
        if let ExprKind::Unary(UnOp::Deref, inner) = place.kind {
            if typeck.expr_ty(inner).is_ref() {
                return None;
            }
        }
        fn plain<'t>(e: &'t Expr<'t>) -> bool {
            match e.kind {
                ExprKind::Path(QPath::Resolved(None, _)) => true,
                ExprKind::Field(base, _) => plain(base),
                _ => false,
            }
        }
        if !plain(place) || typeck.expr_ty(place).is_ref() != is_ref {
            return None;
        }
        self.place_name(place)
    }

    fn binding_part_path(&self, hir_id: HirId) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        let mut cur = hir_id;
        for (parent, node) in self.tcx.hir_parent_iter(hir_id) {
            match node {
                hir::Node::Pat(p) => match p.kind {
                    PatKind::Tuple(elems, _) => {
                        let idx = elems.iter().position(|e| e.hir_id == cur)?;
                        parts.push(idx.to_string());
                        cur = parent;
                    }
                    PatKind::Struct(_, fields, _) => {
                        let f = fields
                            .iter()
                            .find(|f| f.hir_id == cur || f.pat.hir_id == cur)?;
                        parts.push(f.ident.as_str().to_owned());
                        cur = parent;
                    }
                    PatKind::TupleStruct(_, elems, _) => {
                        let idx = elems.iter().position(|e| e.hir_id == cur)?;
                        parts.push(idx.to_string());
                        cur = parent;
                    }
                    PatKind::Ref(..) | PatKind::Deref(_) | PatKind::Slice(..) => return None,
                    _ => cur = parent,
                },
                hir::Node::PatField(_) => cur = parent,
                _ => break,
            }
        }
        if parts.is_empty() {
            None
        } else {
            parts.reverse();
            Some(parts.join("."))
        }
    }

    /// Record `CarriedWith(parent, dest)` when a struct's move carries a field
    /// column along with it.
    fn collect_carried_with(&mut self) {
        let mut parent_moves: Vec<(usize, String, String, Option<Location>)> = Vec::new();
        for rec in &self.model.arrow_records {
            if let Arrow::Move { from, to, row } = &rec.arrow {
                let Some(from_p) = from.place() else { continue };
                let Some(from_col) = self.facts.column(from_p) else { continue };
                let dest = match to {
                    Endpoint::Place(p) => self
                        .facts
                        .column(p)
                        .map(|c| c.name.clone())
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                parent_moves.push((*row, from_col.name.clone(), dest, rec.at));
            }
        }
        for (row, parent, dest, at) in parent_moves {
            let prefix = format!("{parent}.");
            for col in &self.facts.columns {
                if !col.name.starts_with(&prefix) || col.name[prefix.len()..].contains('.') {
                    continue;
                }
                let hir = at
                    .map(|loc| self.mir_body.location_to_hir_id(loc))
                    .unwrap_or_else(|| self.hir_body.value.hir_id);
                if at.is_none() {
                    continue;
                }
                self.emit(
                    col.name.clone(),
                    hir,
                    SyntaxEffectKind::Move,
                    row,
                    vec![SyntaxIngredient::CarriedWith(parent.clone(), dest.clone())],
                );
            }
        }
    }

    /// Record `LoopExitKept` and `LoopMaybeInit` notes directly from `facts.loops`.
    fn collect_loop_notes(&mut self) {
        for (&loop_hir, loop_state) in &self.facts.loops {
            let Some(after) = &loop_state.continuation else {
                continue;
            };
            // For `for` loops, `loop_hir` is the inner `ExprKind::Loop` inside the
            // desugared `ExprKind::Match(..., ForLoopDesugar)`. Anchor to the outer
            // `Match` so both the loop head and closing brace dots match it.
            let emit_hir = match self.tcx.hir_node(loop_hir) {
                hir::Node::Expr(e)
                    if matches!(e.kind, ExprKind::Loop(_, _, hir::LoopSource::ForLoop, _)) =>
                {
                    self.tcx
                        .hir_parent_iter(loop_hir)
                        .find_map(|(pid, node)| match node {
                            hir::Node::Expr(pe)
                                if matches!(pe.kind, ExprKind::Match(_, _, MatchSource::ForLoopDesugar)) =>
                            {
                                Some(pid)
                            }
                            _ => None,
                        })
                        .unwrap_or(loop_hir)
                }
                _ => loop_hir,
            };
            let span = self.tcx.hir_span(emit_hir);
            let line = span_end_line(&span, &self.tcx);
            let only_breaks = loop_state
                .edges
                .iter()
                .all(|e| !e.runs || e.kind != LoopEdgeKind::Exhaustion);
            let outer_loop_ids: Vec<HirId> = self
                .tcx
                .hir_parent_iter(loop_hir)
                .filter_map(|(pid, _)| (pid != loop_hir && self.facts.loops.contains_key(&pid)).then_some(pid))
                .collect();
            for (name, &entry_local) in &loop_state.entry.locals {
                if after.locals.get(name) != Some(&entry_local) {
                    continue;
                }
                let Some(local) = entry_local else { continue };
                if self.mir_body.local_decls[local].ty.is_ref() {
                    continue;
                }
                let Some(change) = loop_state.changes.get(name) else {
                    continue;
                };
                let first = loop_state.entry.state.get(name).copied();
                let maybe_entry =
                    first == Some(crate::facts::table::Init::Maybe) || loop_state.entry.unnamed_maybe.contains(name);
                let back = loop_state
                    .next_iteration
                    .as_ref()
                    .and_then(|s| s.state.get(name))
                    .copied();
                let state = after.state.get(name).copied();
                match state {
                    Some(crate::facts::table::Init::Own)
                        if (change.moved && matches!(back, Some(crate::facts::table::Init::Maybe | crate::facts::table::Init::Moved))
                            || change.moved_away)
                            && only_breaks =>
                    {
                        self.emit(
                            name.clone(),
                            emit_hir,
                            SyntaxEffectKind::Note,
                            line,
                            vec![SyntaxIngredient::Note(BodyNote::LoopExitKept {
                                reassigned: change.writes_on_all_exits,
                            })],
                        );
                    }
                    Some(crate::facts::table::Init::Maybe | crate::facts::table::Init::Partly)
                        if !loop_state.entry.mixed_init.contains_key(name)
                            && (change.wrote
                                && after.cause.get(name) == Some(&EmptyCause::Unassigned)
                                && first != Some(crate::facts::table::Init::Own)
                                || (change.wrote || change.wrote_away)
                                    && !change.moved
                                    && (maybe_entry || first == Some(crate::facts::table::Init::Moved))
                                    && (state == Some(crate::facts::table::Init::Maybe)
                                        || after.unnamed_maybe.contains(name))) =>
                    {
                        let prior_assignment =
                            loop_state.entry.cause.get(name) == Some(&EmptyCause::Unassigned);
                        let has_maybe_entry_wording = (loop_state.entry.cause.get(name) == Some(&EmptyCause::Moved)
                                || loop_state.entry.unnamed_maybe.contains(name))
                            && (change.wrote || change.wrote_away || change.moved);
                        let nested = has_maybe_entry_wording
                            && outer_loop_ids.iter().any(|oid| {
                                self.facts.loops.get(oid).is_some_and(|outer| {
                                    outer.entry.locals.get(name) == Some(&Some(local))
                                })
                            });
                        let before_loop = if has_maybe_entry_wording {
                            Some(false)
                        } else {
                            None
                        };
                        self.emit(
                            name.clone(),
                            emit_hir,
                            SyntaxEffectKind::Note,
                            line,
                            vec![SyntaxIngredient::Note(BodyNote::LoopMaybeInit {
                                before_loop,
                                nested,
                                prior_assignment,
                                reassigned: after.reassigned.get(name).copied(),
                            })],
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    /// Record `DeadLoan` notes directly from borrowck `Borrows` dataflow for
    /// writes/mutable borrows of non-reference locals.
    fn collect_dead_loan_notes(&mut self) {
        if self.bwf.borrow_set.location_map().is_empty() {
            return;
        }
        let body = &self.bwf.body;
        // Collect candidate `(local, site_span, line)` from MIR assignments & mutable borrows.
        let mut candidates: Vec<(Local, Place<'tcx>, Span, usize)> = Vec::new();
        for (block, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup {
                continue;
            }
            for (statement_index, st) in data.statements.iter().enumerate() {
                let loc = Location {
                    block,
                    statement_index,
                };
                let StatementKind::Assign(assign) = &st.kind else {
                    continue;
                };
                let (lhs, rv) = &**assign;
                let place = match rv {
                    Rvalue::Ref(_, BorrowKind::Mut { .. }, p) => *p,
                    _ => *lhs,
                };
                if place.projection.iter().any(|e| matches!(e, ProjectionElem::Deref)) {
                    continue;
                }
                let local = place.local;
                if !self.facts.bindings.locals.contains_key(&local)
                    || body.local_decls[local].ty.is_ref()
                {
                    continue;
                }
                let span = body.source_info(loc).span.source_callsite();
                let line = self.tcx.row_of(span).0;
                candidates.push((local, place, span, line));
            }
            let loc = Location {
                block,
                statement_index: data.statements.len(),
            };
            if let TerminatorKind::Call { destination, .. } = &data.terminator().kind {
                if !destination
                    .projection
                    .iter()
                    .any(|e| matches!(e, ProjectionElem::Deref))
                {
                    let local = destination.local;
                    if self.facts.bindings.locals.contains_key(&local)
                        && !body.local_decls[local].ty.is_ref()
                    {
                        let span = body.source_info(loc).span.source_callsite();
                        let line = self.tcx.row_of(span).0;
                        candidates.push((local, *destination, span, line));
                    }
                }
            }
        }
        // Only run the borrowck dataflow if at least one candidate has an earlier loan.
        let has_earlier_loan = candidates.iter().any(|&(x, _, _, line)| {
            self.bwf.borrow_set.location_map().iter().any(|(issued, b)| {
                let bp = b.borrowed_place();
                bp.local == x
                    && !bp.projection.iter().any(|e| matches!(e, ProjectionElem::Deref))
                    && self.tcx.row_of(body.source_info(*issued).span.source_callsite()).0 < line
            })
        });
        if !has_earlier_loan {
            return;
        }
        let borrows = Borrows::new(
            self.tcx,
            body,
            &self.bwf.region_inference_context,
            &self.bwf.borrow_set,
        );
        let mut cursor = borrows
            .iterate_to_fixpoint(self.tcx, body, None)
            .into_results_cursor(body);

        for (x, place, site, line) in candidates {
            let Some((loc, loan, holder, borrower, repoint, unused_after, lent_on)) =
                self.dead_loan_at_write(&mut cursor, x, site, line)
            else {
                continue;
            };
            if !self.dead_loan_checked.insert((x, loc)) {
                continue;
            }
            let Some(lender) = self.local_name(x) else {
                continue;
            };
            let hir = self.mir_body.location_to_hir_id(loc);
            let target_col = self
                .facts
                .drawn_column(&crate::facts::PlaceId::new(self.tcx, place))
                .map(|c| c.name.clone())
                .unwrap_or_else(|| lender.clone());
            self.emit(
                target_col.clone(),
                hir,
                SyntaxEffectKind::Note,
                line,
                vec![SyntaxIngredient::Note(BodyNote::DeadLoan {
                    loan, holder, write: loc,
                    other_branch: body.basic_blocks.iter().any(|bb| !bb.is_cleanup && matches!(bb.terminator().kind, TerminatorKind::SwitchInt { .. })),
                    lender: lender.clone(),
                    borrower: borrower.clone(),
                    repoint,
                    unused_after,
                    lent_on,
                })],
            );
            if target_col != lender {
                self.emit(
                    lender.clone(),
                    hir,
                    SyntaxEffectKind::Note,
                    line,
                    vec![SyntaxIngredient::Note(BodyNote::DeadLoan {
                        loan, holder, write: loc,
                    other_branch: body.basic_blocks.iter().any(|bb| !bb.is_cleanup && matches!(bb.terminator().kind, TerminatorKind::SwitchInt { .. })),
                        lender,
                        borrower,
                        repoint,
                        unused_after,
                        lent_on,
                    })],
                );
            }
        }
    }

    fn dead_loan_at_write(
        &self,
        cursor: &mut rustc_mir_dataflow::ResultsCursor<'_, 'tcx, Borrows<'_, 'tcx>>,
        x: Local,
        site: Span,
        line: usize,
    ) -> Option<(Location, usize, Local, String, Option<(usize, bool)>, bool, bool)> {
        let body = &self.bwf.body;
        let names = &self.facts.bindings.locals;
        let loc_span = |loc: Location| body.source_info(loc).span.source_callsite();
        let loc_line = |loc: Location| self.tcx.row_of(loc_span(loc)).0;
        let at_site = |loc: Location| {
            let sp = loc_span(loc);
            site.contains(sp) || sp.contains(site)
        };
        let no_deref = |p: &Place<'tcx>| !p.projection.iter().any(|e| matches!(e, ProjectionElem::Deref));

        let mut writes: Vec<(Location, Place<'tcx>)> = Vec::new();
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for (statement_index, st) in data.statements.iter().enumerate() {
                let loc = Location {
                    block,
                    statement_index,
                };
                let StatementKind::Assign(assign) = &st.kind else {
                    continue;
                };
                let (lhs, rv) = &**assign;
                let place = match rv {
                    Rvalue::Ref(_, BorrowKind::Mut { .. }, p) if p.local == x => *p,
                    _ if lhs.local == x => *lhs,
                    _ => continue,
                };
                if no_deref(&place) && at_site(loc) {
                    writes.push((loc, place));
                }
            }
            let loc = Location {
                block,
                statement_index: data.statements.len(),
            };
            if let TerminatorKind::Call { destination, .. } = &data.terminator().kind {
                if destination.local == x && no_deref(destination) && at_site(loc) {
                    writes.push((loc, *destination));
                }
            }
        }
        if writes.is_empty() {
            return None;
        }
        let loans: Vec<(BorrowIndex, Location, Local)> = self
            .bwf
            .borrow_set
            .location_map()
            .iter()
            .enumerate()
            .filter(|(_, (issued, b))| {
                let bp = b.borrowed_place();
                bp.local == x
                    && no_deref(&bp)
                    && writes
                        .iter()
                        .any(|(_, w)| projections_overlap(bp.projection, w.projection))
                    && loc_line(**issued) < line
            })
            .map(|(i, (issued, b))| (BorrowIndex::from_usize(i), *issued, b.assigned_place().local))
            .collect();
        if loans.is_empty() {
            return None;
        }
        let mut live_later: Vec<BorrowIndex> = Vec::new();
        let mut at_write: Vec<BorrowIndex> = Vec::new();
        // (txfix28 C011: the loans the write itself makes, `&mut s2` of
        // `let m2 = &mut s2;`, and whether one is live past its row.)
        let write_loans: Vec<BorrowIndex> = self.bwf.borrow_set.location_map().iter().enumerate()
            .filter(|(_, (issued, _))| writes.iter().any(|(w, _)| w == *issued))
            .map(|(i, _)| BorrowIndex::from_usize(i)).collect();
        let mut lent_on = false;
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for statement_index in 0..=data.statements.len() {
                let location = Location {
                    block,
                    statement_index,
                };
                cursor.seek_before_primary_effect(location);
                let is_write = writes.iter().any(|(l, _)| *l == location);
                let l_line = loc_line(location);
                if l_line > line && !data.is_cleanup && write_loans.iter().any(|w| cursor.get().contains(*w)) {
                    lent_on = true;
                }
                for (b, _, _) in &loans {
                    if !cursor.get().contains(*b) {
                        continue;
                    }
                    if is_write {
                        at_write.push(*b);
                    }
                    if l_line >= line
                        && !(l_line == line
                            && writes.iter().all(|(w, _)| {
                                if location.block == w.block {
                                    location.statement_index < w.statement_index
                                } else {
                                    body.basic_blocks
                                        .dominators()
                                        .dominates(location.block, w.block)
                                }
                            }))
                    {
                        live_later.push(*b);
                    }
                }
            }
        }
        let stmt_assigns = |loc: Location, local: Local| -> bool {
            body.basic_blocks[loc.block]
                .statements
                .get(loc.statement_index)
                .is_some_and(|st| {
                    matches!(&st.kind, StatementKind::Assign(a) if a.0.local == local && a.0.projection.is_empty())
                })
        };
        for (b, issued, assigned) in loans {
            if at_write.contains(&b) || !live_later.contains(&b) {
                continue;
            }
            let (mut holder, mut holder_at) = (assigned, issued);
            for _ in 0..4 {
                if names.contains_key(&holder) {
                    break;
                }
                let next = body.basic_blocks.iter_enumerated().find_map(|(block, data)| {
                    data.statements.iter().enumerate().find_map(|(statement_index, st)| {
                        let StatementKind::Assign(a) = &st.kind else {
                            return None;
                        };
                        let reads = match &a.1 {
                            Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) => {
                                p.local == holder && p.projection.is_empty()
                            }
                            Rvalue::Ref(_, _, p) => {
                                p.local == holder
                                    && matches!(p.projection.as_slice(), [ProjectionElem::Deref])
                            }
                            _ => false,
                        };
                        (reads && a.0.projection.is_empty()).then(|| {
                            (
                                a.0.local,
                                Location {
                                    block,
                                    statement_index,
                                },
                            )
                        })
                    })
                });
                let Some((h, at)) = next else { break };
                (holder, holder_at) = (h, at);
            }
            let Some(borrower) = names.get(&holder) else {
                continue;
            };
            if !body.local_decls[holder].ty.is_ref() {
                continue;
            }
            let succ = |l: Location| -> Vec<Location> {
                let data = &body.basic_blocks[l.block];
                if l.statement_index < data.statements.len() {
                    vec![Location {
                        block: l.block,
                        statement_index: l.statement_index + 1,
                    }]
                } else {
                    crate::facts::graph::borrow_edges(data.terminator())
                        .map(|block| Location {
                            block,
                            statement_index: 0,
                        })
                        .collect()
                }
            };
            let mut seen: BTreeSet<Location> = BTreeSet::new();
            let mut work: Vec<Location> = succ(issued);
            let mut reaches_write = false;
            while let Some(l) = work.pop() {
                if !seen.insert(l) {
                    continue;
                }
                if writes.iter().any(|(w, _)| *w == l) {
                    reaches_write = true;
                    break;
                }
                work.extend(succ(l));
            }
            if !reaches_write {
                continue;
            }
            let uses = |l: Location| -> bool {
                let data = &body.basic_blocks[l.block];
                let mut v = LocalUse {
                    local: holder,
                    found: false,
                };
                match data.statements.get(l.statement_index) {
                    Some(st) => v.visit_statement(st, l),
                    None => v.visit_terminator(data.terminator(), l),
                }
                v.found
            };
            let preds = crate::facts::graph::Inputs(body);
            let pred = |l: Location| -> Vec<Location> {
                if l.statement_index > 0 {
                    vec![Location {
                        block: l.block,
                        statement_index: l.statement_index - 1,
                    }]
                } else {
                    preds[l.block]
                        .iter()
                        .map(|&p| Location {
                            block: p,
                            statement_index: body.basic_blocks[p].statements.len(),
                        })
                        .collect()
                }
            };
            let mut seen: BTreeSet<Location> = BTreeSet::new();
            let mut work: Vec<Location> = writes.iter().flat_map(|(l, _)| pred(*l)).collect();
            let (mut earlier, mut old_value) = (BTreeSet::new(), false);
            while let Some(l) = work.pop() {
                if !seen.insert(l) {
                    continue;
                }
                if stmt_assigns(l, holder) {
                    if l == holder_at {
                        old_value = true;
                    } else {
                        earlier.insert(loc_line(l));
                    }
                    continue;
                }
                let before = pred(l);
                if before.is_empty() {
                    old_value = true;
                }
                work.extend(before);
            }
            let mut seen: BTreeSet<Location> = BTreeSet::new();
            let mut work: Vec<Location> = writes.iter().flat_map(|(l, _)| succ(*l)).collect();
            let (mut later, mut used, mut unused_after) = (BTreeSet::new(), false, false);
            while let Some(l) = work.pop() {
                if !seen.insert(l) {
                    continue;
                }
                let data = &body.basic_blocks[l.block];
                // (Unwinding isn't a path the note speaks of.)
                if data.is_cleanup {
                    continue;
                }
                if let Some(st) = data.statements.get(l.statement_index) {
                    if matches!(st.kind, StatementKind::StorageDead(d) if d == holder) {
                        unused_after = true;
                        continue;
                    }
                }
                if stmt_assigns(l, holder) {
                    // (r57k2 B1: a new reference nothing reads on, `r = &t;`
                    // as an arm's last statement, isn't "given before it is
                    // used again": on that path the holder isn't used again.)
                    let mut seen_new: BTreeSet<Location> = BTreeSet::new();
                    let mut ahead: Vec<Location> = succ(l);
                    let mut read_on = false;
                    while let Some(n) = ahead.pop() {
                        if !seen_new.insert(n) || body.basic_blocks[n.block].is_cleanup { continue; }
                        if body.basic_blocks[n.block].statements.get(n.statement_index)
                            .is_some_and(|st| matches!(st.kind, StatementKind::StorageDead(d) if d == holder)) { continue; }
                        if stmt_assigns(n, holder) { continue; }
                        if uses(n) { read_on = true; break; }
                        ahead.extend(succ(n));
                    }
                    if read_on { later.insert(loc_line(l)); } else { unused_after = true; }
                    continue;
                }
                if uses(l) {
                    used = true;
                    continue;
                }
                let next = succ(l);
                if next.is_empty() {
                    unused_after = true;
                }
                work.extend(next);
            }
            let repoint = match (old_value, earlier.len(), used, later.len()) {
                (false, 1, _, _) => Some((*earlier.first()?, true)),
                (true, _, false, 0) => None,
                (true, _, false, 1) => Some((*later.first()?, false)),
                _ => continue,
            };
            return Some((writes[0].0, b.index(), holder, borrower.clone(), repoint, unused_after && repoint.is_some_and(|(_, before)| !before), lent_on));
        }
        None
    }

    /// Record `ViaCarrier::ReturnedClosure` directly from `facts.call_relationships`.
    fn collect_via_returned_closures(&mut self) {
        for rel in &self.facts.call_relationships.calls {
            let loc = rel.location;
            let Some(holders) = &rel.holders else {
                continue;
            };
            let Some(ret) = &holders.result else {
                continue;
            };
            let Some(call_info) = self.model.calls.get(&loc) else {
                continue;
            };
            let func = call_info.name.clone();
            let line = self.tcx.row_of(self.mir_body.source_info(loc).span.source_callsite()).0;
            for slot in &ret.slots {
                let local = Local::from_usize(slot.place.local);
                let ty = self.mir_body.local_decls[local].ty;
                let is_closure_ret = matches!(ty.kind(), TyKind::Closure(..))
                    || matches!(ty.kind(), TyKind::Adt(def, _) if self.tcx.is_lang_item(def.did(), hir::LangItem::OwnedBox) && ty.walk().any(|g| matches!(g.kind(), GenericArgKind::Type(t) if matches!(t.kind(), TyKind::Dynamic(..)))));
                if !is_closure_ret {
                    continue;
                }
                for &loan_id in &slot.loans {
                    let Some(loan) = self.facts.loans.iter().find(|l| l.loan == loan_id) else {
                        continue;
                    };
                    let Some(lender_local) = loan.lender_local else {
                        continue;
                    };
                    if lender_local == local {
                        continue;
                    }
                    let through_ref = loan.through.is_some();
                    let is_mut = loan.kind.is_exclusive();
                    let lender_name = loan
                        .through
                        .as_ref()
                        .cloned()
                        .or_else(|| self.local_name(lender_local))
                        .unwrap_or_else(|| loan.lender.clone());
                    let via = BorrowVia {
                        func: func.clone(),
                        lenders: vec![lender_name],
                        also_unnamed: false,
                        tie: ArgTie::default(),
                        carrier: ViaCarrier::ReturnedClosure {
                            mutable: is_mut,
                            through_ref,
                        },
                        passed_on: Vec::new(),
                    };
                    self.emit(
                        slot.place.name.clone(),
                        self.mir_body.location_to_hir_id(loc),
                        SyntaxEffectKind::Borrow { mutable: is_mut },
                        line,
                        vec![SyntaxIngredient::Via(Box::new(via))],
                    );
                }
            }
        }
    }

    /// Record `ViaCarrier::StoredBy` directly from `facts.call_relationships`.
    fn collect_via_receiver_stores(&mut self) {
        for rel in &self.facts.call_relationships.calls {
            let loc = rel.location;
            let Some(receiver) = rel.holders.as_ref().and_then(|h| h.receiver.as_ref()) else {
                continue;
            };
            let Some(call_info) = self.model.calls.get(&loc) else {
                continue;
            };
            let func = call_info.name.trim_end_matches("()").to_owned();
            let line = self
                .tcx
                .row_of(self.mir_body.source_info(loc).span.source_callsite())
                .0;
            for held_loan in &receiver.loans {
                if receiver.stored_arguments.contains(&held_loan.argument) || receiver.extends_vec {
                    continue;
                }
                let Some(loan) = self.facts.loans.iter().find(|l| l.loan == held_loan.loan) else {
                    continue;
                };
                let mutable = loan.kind.is_exclusive();
                let via = BorrowVia {
                    func: func.clone(),
                    lenders: Vec::new(),
                    also_unnamed: false,
                    tie: ArgTie::default(),
                    carrier: ViaCarrier::StoredBy,
                    passed_on: Vec::new(),
                };
                self.emit(
                    receiver.place.name.clone(),
                    self.mir_body.location_to_hir_id(loc),
                    SyntaxEffectKind::Borrow { mutable },
                    line,
                    vec![SyntaxIngredient::Via(Box::new(via))],
                );
            }
        }
    }

    /// Collect `ChainFailAssign` / `ChainFailUse` notes for `if let` chains
    /// (from MIR facts inside the condition's parts before the last fallible check).
    fn record_let_chain_fail(
        &mut self,
        if_hir: HirId,
        cond: &'tcx Expr<'tcx>,
        if_expr: &'tcx Expr<'tcx>,
        else_expr: Option<&'tcx Expr<'tcx>>,
    ) {
        if !is_let_chain(cond) {
            return;
        }
        let fail_line = match else_expr {
            Some(_) => self.tcx.end_row_of(if_expr.span).0,
            None => self.tcx.row_of(if_expr.span).0,
        };
        let path = if else_expr.is_some() {
            FailPath::Else
        } else {
            FailPath::NoElse
        };
        let fail_span = else_expr.map(|e| e.span.source_callsite());
        let whole_end_line = else_expr
            .map(|e| self.tcx.end_row_of(e.span).0)
            .unwrap_or_else(|| self.tcx.end_row_of(if_expr.span).0);
        // (txfix14: with no `else`, the failing chain skips the body and
        // goes on after the `if`; its marks are the condition's, on each row
        // from the condition's first to the body's `{` (`if_expr` is the
        // body block), and the single-row-per-note lookup keeps a
        // mark inside the body, which runs only when the chain held, from
        // taking it.)
        let fail_lines: Vec<usize> = match else_expr {
            Some(_) => vec![fail_line],
            None => (self.tcx.row_of(cond.span).0.min(fail_line)..=self.tcx.end_row_of(cond.span).0.max(fail_line)).collect(),
        };
        self.record_chain_fail_parts(if_hir, cond, &fail_lines, path, false, fail_span, whole_end_line);
    }

    fn record_match_guard_fail(
        &mut self,
        arms: &'tcx [hir::Arm<'tcx>],
    ) {
        let whole_end_line = arms
            .last()
            .map(|a| self.tcx.end_row_of(a.span).0)
            .unwrap_or(0);
        for (i, arm) in arms.iter().enumerate() {
            let Some(guard) = arm.guard else { continue };
            let later_arms: Vec<(HirId, usize)> = arms[i + 1..]
                .iter()
                .map(|a| (a.hir_id, span_to_line(&a.pat.span, &self.tcx)))
                .collect();
            if later_arms.is_empty() {
                continue;
            }
            let guard_line = span_to_line(&guard.span, &self.tcx);
            for (arm_hir, arm_line) in later_arms {
                self.record_chain_fail_parts(
                    arm_hir,
                    guard,
                    &[arm_line],
                    FailPath::Guard(guard_line),
                    true,
                    None,
                    whole_end_line,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn record_chain_fail_parts(
        &mut self,
        emit_hir: HirId,
        cond: &'tcx Expr<'tcx>,
        fail_lines: &[usize],
        path: FailPath,
        is_guard: bool,
        fail_span: Option<Span>,
        whole_end_line: usize,
    ) {
        let parts = flatten_let_chain(cond);
        let typeck = self.tcx.typeck(cond.hir_id.owner);
        let is_check = |part: &Expr<'tcx>| match part.kind {
            ExprKind::Let(l) => !crate::expr_visitor_utils::pat_is_irrefutable(l.pat, typeck),
            _ => true,
        };
        let total_checks = parts.iter().filter(|p| is_check(p)).count();
        if total_checks == 0 {
            return;
        }

        let ctx = self.collect_chain_fail_context(
            cond,
            typeck,
            total_checks,
            is_guard,
            fail_span,
            whole_end_line,
        );
        let mut effects = ChainFailEffects::default();
        let mut checks_before = 0usize;

        for (part_idx, part) in parts.iter().enumerate() {
            let is_first = part_idx == 0 && !is_guard;
            let part_is_check = is_check(part);
            let mut part_bindings: BTreeSet<String> = BTreeSet::new();
            if let ExprKind::Let(let_expr) = part.kind {
                let_expr.pat.each_binding(|_, hir_id, _, _| {
                    if let Some(local) = self.mir_local_of_hir(hir_id) {
                        if let Some(name) = self.local_name(local) {
                            part_bindings.insert(name);
                        }
                    }
                });
            }

            if let ExprKind::Let(let_expr) = part.kind {
                if !is_first {
                    self.scan_chain_expr_effects(
                        &ctx,
                        &part_bindings,
                        let_expr.init.span.source_callsite(),
                        let_expr.init,
                        false,
                        true,
                        checks_before,
                        &mut effects,
                    );
                }
                if part_is_check {
                    checks_before += 1;
                }
                self.scan_chain_expr_effects(
                    &ctx,
                    &part_bindings,
                    part.span.source_callsite(),
                    part,
                    true,
                    false,
                    checks_before,
                    &mut effects,
                );
            } else {
                if !is_first {
                    self.scan_chain_expr_effects(
                        &ctx,
                        &part_bindings,
                        part.span.source_callsite(),
                        part,
                        false,
                        true,
                        checks_before,
                        &mut effects,
                    );
                }
                checks_before += 1;
            }
        }

        self.emit_chain_fail_effects(emit_hir, fail_lines, path, &effects);
    }

    /// Stage 1 of `record_chain_fail_parts`: collects chain-local declarations,
    /// chain-local bindings mutated or exclusively reborrowed inside `cond`,
    /// and line bounds from `cond`, `fail_span`, and MIR borrow facts.
    fn collect_chain_fail_context(
        &self,
        cond: &'tcx Expr<'tcx>,
        typeck: &'tcx rustc_middle::ty::TypeckResults<'tcx>,
        total_checks: usize,
        is_guard: bool,
        fail_span: Option<Span>,
        whole_end_line: usize,
    ) -> ChainFailContext<'tcx> {
        // Collect locals declared inside `cond.span` (chain-local bindings do not
        // exist on the failing `else` / `no_else` / later-arm path).
        let cond_span = cond.span.source_callsite();
        #[expect(clippy::disallowed_methods, reason = "collected into BTreeSet")]
        let chain_declared: BTreeSet<String> = self
            .facts
            .bindings
            .declarations
            .iter()
            .filter_map(|(&decl_hir, &local)| {
                let decl_span = self.tcx.hir_span(decl_hir).source_callsite();
                cond_span
                    .contains(decl_span)
                    .then(|| self.local_name(local))
                    .flatten()
            })
            .collect();

        let cond_line = span_to_line(&cond.span, &self.tcx);
        let cond_end_line = self.tcx.end_row_of(cond.span).0;

        // Collect chain-local bindings written through or mutably reborrowed in `cond`
        // (e.g. `if let Some(a) = &mut x && { a.push('!'); ... }`).
        let mut written_through_bindings: BTreeSet<String> = BTreeSet::new();
        for (lhs, _) in collect_assigns_in_expr(cond) {
            if matches!(
                lhs.kind,
                ExprKind::Unary(UnOp::Deref, _) | ExprKind::Index(..) | ExprKind::Field(..)
            ) {
                if let Some(col) = self.place_name(lhs) {
                    if chain_declared.contains(&col) {
                        written_through_bindings.insert(col);
                    }
                }
            }
        }
        for row in &self.facts.rows {
            for ev in &row.facts {
                let ev_span = self
                    .mir_body
                    .source_info(ev.display_location)
                    .span
                    .source_callsite();
                if !cond_span.contains(ev_span) {
                    continue;
                }
                if let Fact::Borrow { lender, kind, .. } = &ev.fact {
                    if kind.is_exclusive() {
                        let base = lender.trim_start_matches('*');
                        if chain_declared.contains(base) {
                            written_through_bindings.insert(base.to_owned());
                        }
                    }
                }
            }
        }

        ChainFailContext {
            owner: cond.hir_id.owner,
            typeck,
            total_checks,
            is_guard,
            fail_span,
            whole_end_line,
            cond_line,
            cond_end_line,
            chain_declared,
            written_through_bindings,
        }
    }

    /// Checks whether a non-projected variable was definitely owned before `cond_line`
    /// using the row state snapshots in `self.facts.rows`.
    fn owned_before_cond(&self, col: &str, cond_line: usize) -> bool {
        self.facts
            .rows
            .iter()
            .rev()
            .find(|r| r.line < cond_line && r.after.state.contains_key(col))
            .is_some_and(|r| r.after.state.get(col).copied() == Some(crate::facts::table::Init::Own))
    }

    /// Finds whether `loan_id` is transferred into a reference variable in
    /// `ref_reassigned` and whether that loan remains held on the failing path,
    /// using `Fact::Repoint`, `facts.loans`, and row `holds` snapshots.
    fn ref_reassigned_loan_target(
        &self,
        ctx: &ChainFailContext<'tcx>,
        loan_id: usize,
        ref_reassigned: &BTreeSet<String>,
    ) -> Option<(String, bool)> {
        let mut holder_ref: Option<String> = None;
        // Check Repoint facts inside `cond_span`
        for row in &self.facts.rows {
            for ev in &row.facts {
                if let Fact::Repoint { holder, new, .. } = &ev.fact {
                    let h = display_text(holder);
                    if ref_reassigned.contains(&h) && new.contains(&loan_id) {
                        holder_ref = Some(h);
                    }
                }
            }
        }
        if holder_ref.is_none() {
            if let Some(li) = self.facts.loans.iter().find(|l| l.loan == loan_id) {
                for p in li.direct_holders.iter().chain(&li.via_call) {
                    if let Some(n) = self.local_name(p.local) {
                        if ref_reassigned.contains(&n) {
                            holder_ref = Some(n);
                            break;
                        }
                    }
                }
            }
        }
        let rname = holder_ref?;
        // Check whether `loan_id` is still held by `rname` on the failing path
        // (inside `fail_span` if there is an `else`, or after `whole_end_line`).
        let fail_line_range = ctx
            .fail_span
            .map(|sp| (span_to_line(&sp, &self.tcx), self.tcx.end_row_of(sp).0));
        let live_on_fail = self.facts.rows.iter().any(|r| {
            let in_fail_or_after = r.line > ctx.whole_end_line
                || fail_line_range.is_some_and(|(lo, hi)| r.line >= lo && r.line <= hi)
                || (fail_line_range.is_none() && r.line > ctx.cond_end_line && !ctx.is_guard);
            let held_here = r
                .after
                .holds
                .get(&rname)
                .is_some_and(|ls| ls.contains(&loan_id))
                || r.before
                    .as_ref()
                    .and_then(|b| b.holds.get(&rname))
                    .is_some_and(|ls| ls.contains(&loan_id));
            in_fail_or_after && held_here
        });
        Some((rname, live_on_fail))
    }

    /// Stage 2 of `record_chain_fail_parts`: scans HIR assignments and MIR move/borrow
    /// facts inside one chain part (`expr_span` / `expr_node`) and accumulates
    /// assignments, reference reassignments, moves, and conditional borrows into `effects`.
    #[allow(clippy::too_many_arguments)]
    fn scan_chain_expr_effects(
        &self,
        ctx: &ChainFailContext<'tcx>,
        part_bindings: &BTreeSet<String>,
        expr_span: Span,
        expr_node: &'tcx Expr<'tcx>,
        allow_bindings: bool,
        allow_non_bindings: bool,
        cur_checks: usize,
        effects: &mut ChainFailEffects,
    ) {
        if cur_checks >= ctx.total_checks {
            return;
        }
        if allow_non_bindings {
            let hir_assigns = collect_assigns_in_expr(expr_node);
            for (lhs, _rhs) in hir_assigns {
                if let Some(col) = self.place_name(lhs) {
                    if ctx.chain_declared.contains(&col) {
                        continue;
                    }
                    let lhs_ty = ctx.typeck.expr_ty(lhs);
                    let is_projected = matches!(
                        lhs.kind,
                        ExprKind::Unary(UnOp::Deref, _)
                            | ExprKind::Index(..)
                            | ExprKind::Field(..)
                    );
                    if !is_projected && lhs_ty.is_ref() {
                        effects.ref_reassigned.insert(col);
                        continue;
                    }
                    effects.any_assigned.insert(col.clone());
                    if !is_projected && !self.owned_before_cond(&col, ctx.cond_line) {
                        continue;
                    }
                    let place = if is_projected {
                        self.tcx
                            .sess
                            .source_map()
                            .span_to_snippet(lhs.span)
                            .ok()
                            .filter(|s| s != &col)
                    } else {
                        None
                    };
                    let drops_old = needs_drop_ty(self.tcx, lhs_ty, ctx.owner);
                    effects
                        .assigned
                        .entry((col, place))
                        .and_modify(|(d, _)| *d |= drops_old)
                        .or_insert((drops_old, None));
                }
            }
        }
        for row in &self.facts.rows {
            for ev in &row.facts {
                let ev_span = self
                    .mir_body
                    .source_info(ev.display_location)
                    .span
                    .source_callsite();
                if !expr_span.contains(ev_span) {
                    continue;
                }
                match &ev.fact {
                    Fact::Move { path: p, .. } if allow_non_bindings => {
                        effects
                            .moved_places
                            .insert(p.trim_start_matches('*').to_owned());
                    }
                    Fact::Borrow {
                        loan,
                        lender,
                        kind,
                        holder,
                    } => {
                        let col = lender.trim_start_matches('*').to_owned();
                        if !self.known_columns.contains(&col)
                            || ctx.chain_declared.contains(&col)
                            || effects.ref_reassigned.contains(&col)
                        {
                            continue;
                        }
                        let mutable = kind.is_exclusive();
                        let holder_clean = display_text(holder);
                        let direct_to = holder_clean.trim_end_matches("()").to_owned();
                        let direct_is_binding = ctx.chain_declared.contains(&direct_to);
                        // Collect `(to_name, is_binding)` targets:
                        // - when `allow_bindings` is true, also inspect MIR's
                        //   `facts.loans` for pattern bindings declared in this
                        //   `let` part that hold `*loan` (e.g. `if let Some(x) = v.first()`
                        //   where `Fact::Borrow.holder` is `"first()"` while MIR
                        //   records `x` in `via_call` / `holders`).
                        let mut targets: Vec<(String, bool)> = Vec::new();
                        if allow_bindings {
                            if direct_is_binding {
                                targets.push((direct_to.clone(), true));
                            }
                            if !part_bindings.is_empty() {
                                if let Some(li) =
                                    self.facts.loans.iter().find(|l| l.loan == *loan)
                                {
                                    for p in li
                                        .via_call
                                        .iter()
                                        .chain(&li.direct_holders)
                                        .chain(&li.holders)
                                    {
                                        if let Some(bname) = self.local_name(p.local) {
                                            if part_bindings.contains(&bname)
                                                && !targets.iter().any(|(n, b)| *b && n == &bname)
                                            {
                                                targets.push((bname, true));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if allow_non_bindings && !direct_is_binding {
                            targets.push((direct_to, false));
                        }
                        for (to_name, holder_is_binding) in targets {
                            // If this loan was transferred to a reassigned reference (`r = &s`,
                            // `r = first(&v)`, `p = &w[0]`): skip when still live on the fail
                            // path, else attribute the ended borrow to `r`.
                            let (effective_to, effective_binding, effective_definite) =
                                if let Some((rname, live_on_fail)) = self
                                    .ref_reassigned_loan_target(ctx, *loan, &effects.ref_reassigned)
                                {
                                    if live_on_fail {
                                        continue;
                                    }
                                    (rname, false, false)
                                } else if effects.ref_reassigned.contains(&to_name) {
                                    continue;
                                } else {
                                    let def =
                                        holder_is_binding && cur_checks == 0 && !ctx.is_guard;
                                    (to_name, holder_is_binding, def)
                                };
                            let call_receiver = !effective_binding && effective_to == col;
                            let local = self
                                .facts
                                .columns
                                .iter()
                                .find(|c| c.name == col)
                                .map(|c| c.local);
                            let is_ref = local
                                .is_some_and(|l| self.mir_body.local_decls[l].ty.is_ref());
                            let points_to_copy = local.is_some_and(|l| {
                                self.mir_body.local_decls[l]
                                    .ty
                                    .builtin_deref(true)
                                    .is_some_and(|t| ty_is_copy(self.tcx, t, ctx.owner))
                            });
                            let changes = mutable
                                && !call_receiver
                                && (!effective_binding
                                    || ctx.written_through_bindings.contains(&effective_to));
                            let use_ = ChainUse {
                                to: effective_to,
                                mutable,
                                binding: effective_binding,
                                changes,
                                call_receiver,
                                definite: effective_definite,
                            };
                            effects.loans.entry(col.clone()).or_default().insert(*loan);
                            let entry = effects.uses.entry(col.clone()).or_insert((
                                Vec::new(),
                                false,
                                is_ref,
                                points_to_copy,
                            ));
                            entry.1 |= effective_definite;
                            if !entry.0.contains(&use_) {
                                entry.0.push(use_);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Stage 3 of `record_chain_fail_parts`: emits `ChainFailAssign` and `ChainFailUse`
    /// syntax notes on each row in `fail_lines` from the accumulated `effects`.
    fn emit_chain_fail_effects(
        &mut self,
        emit_hir: HirId,
        fail_lines: &[usize],
        path: FailPath,
        effects: &ChainFailEffects,
    ) {
        for &fail_line in fail_lines {
            for ((col, place), (drops_old, rc_drop)) in &effects.assigned {
                if effects.moved_places.contains(col) {
                    continue;
                }
                self.emit(
                    col.clone(),
                    emit_hir,
                    SyntaxEffectKind::Note,
                    fail_line,
                    vec![SyntaxIngredient::Note(BodyNote::ChainFailAssign {
                        place: place.clone(),
                        drops_old: *drops_old,
                        rc_drop: *rc_drop,
                        path,
                    })],
                );
            }
            for (col, (use_list, definite, is_ref, points_to_copy)) in &effects.uses {
                if effects.moved_places.contains(col)
                    || effects.any_assigned.contains(col)
                    || effects.ref_reassigned.contains(col)
                {
                    continue;
                }
                if !use_list.is_empty() {
                    self.emit(
                        col.clone(),
                        emit_hir,
                        SyntaxEffectKind::Note,
                        fail_line,
                        vec![SyntaxIngredient::Note(BodyNote::ChainFailUse {
                            loans: effects.loans[col].clone(),
                            uses: use_list.clone(),
                            definite: *definite,
                            path,
                            is_ref: *is_ref,
                            points_to_copy: *points_to_copy,
                        })],
                    );
                }
            }
        }
    }
}

/// Typed context shared across stages of `Collector::record_chain_fail_parts`.
struct ChainFailContext<'tcx> {
    owner: rustc_hir::OwnerId,
    typeck: &'tcx rustc_middle::ty::TypeckResults<'tcx>,
    total_checks: usize,
    is_guard: bool,
    fail_span: Option<Span>,
    whole_end_line: usize,
    cond_line: usize,
    cond_end_line: usize,
    chain_declared: BTreeSet<String>,
    written_through_bindings: BTreeSet<String>,
}

/// Accumulated side effects collected while scanning a let-chain condition.
#[derive(Default)]
struct ChainFailEffects {
    assigned: BTreeMap<(String, Option<String>), (bool, Option<RcDrop>)>,
    any_assigned: BTreeSet<String>,
    ref_reassigned: BTreeSet<String>,
    moved_places: BTreeSet<String>,
    loans: BTreeMap<String, BTreeSet<usize>>,
    uses: BTreeMap<String, (Vec<ChainUse>, bool, bool, bool)>,
}

impl<'a, 'tcx> Visitor<'tcx> for Collector<'a, 'tcx> {
    fn visit_stmt(&mut self, stmt: &'tcx hir::Stmt<'tcx>) {
        if let StmtKind::Let(local) = stmt.kind {
            if let Some(init) = local.init {
                let line = span_to_line(&local.span, &self.tcx);
                self.record_binding_via(local.pat, init, line, false);
                let mut dst_names = Vec::new();
                local.pat.each_binding(|_, id, _, _| {
                    let name = self
                        .mir_local_of_hir(id)
                        .and_then(|l| self.local_name(l))
                        .unwrap_or_else(|| self.bindings.binding_name(&self.tcx, id));
                    dst_names.push(name);
                });
                self.record_break_alternatives(init, &dst_names);
            }
        }
        intravisit::walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        if matches!(expr.kind, ExprKind::Closure(..)) {
            // Do not descend into nested closure bodies (they have their own MIR).
            return;
        }
        if expr.span.from_expansion() {
            let prev = self.expansion_root.replace(expr.hir_id);
            self.descend_expansion(expr);
            self.expansion_root = prev;
            return;
        }
        match expr.kind {
            ExprKind::MethodCall(seg, recv, args, _) => {
                self.record_method_call(expr, seg, recv, args);
            }
            ExprKind::Call(callee, args) => {
                self.record_plain_call(expr, callee, args);
            }
            ExprKind::Binary(_, lhs, rhs) => {
                if let Some((op_name, operands)) = overloaded_comparison(expr, &self.tcx) {
                    let fn_name = op_name.to_owned();
                    let typeck = self.tcx.typeck(expr.hir_id.owner);
                    for (index, operand) in operands {
                        if operand.span.from_expansion() {
                            continue;
                        }
                        let implicit = ImplicitRef::Comparison {
                            place: self.operand_label(expr, index, operand),
                        };
                        let inner = match operand.kind {
                            ExprKind::AddrOf(_, _, inner) => inner,
                            _ => operand,
                        };
                        let auto_or_ref = matches!(operand.kind, ExprKind::AddrOf(..))
                            || typeck.expr_adjustments(operand).iter().any(|a| {
                                matches!(a.kind, Adjust::Borrow(AutoBorrow::Ref(_)))
                            });
                        if auto_or_ref {
                            if let Some(place) = self.place_name(inner) {
                                let line = span_to_line(&operand.span, &self.tcx);
                                self.emit(
                                    place,
                                    expr.hir_id,
                                    SyntaxEffectKind::Lend { mutable: false },
                                    line,
                                    vec![
                                        SyntaxIngredient::Callee(fn_name.clone()),
                                        SyntaxIngredient::Implicit(implicit),
                                    ],
                                );
                            }
                        }
                    }
                } else if let Some(op_name) = overloaded_by_value_binop(expr, &self.tcx) {
                    for operand in [lhs, rhs] {
                        if operand.span.from_expansion() {
                            continue;
                        }
                        self.record_call_arg(expr, op_name, operand, None);
                    }
                }
            }
            ExprKind::AssignOp(op, lhs, rhs) => {
                if self.tcx.typeck(expr.hir_id.owner).is_method_call(expr) {
                    let fn_name = op.node.as_str().to_owned();
                    let line = span_to_line(&lhs.span, &self.tcx);
                    if let Some(place) = self.place_name(lhs) {
                        if !matches!(
                            lhs.kind,
                            ExprKind::Unary(UnOp::Deref, _) | ExprKind::Index(..)
                        ) {
                            self.emit(
                                place,
                                expr.hir_id,
                                SyntaxEffectKind::Lend { mutable: true },
                                line,
                                vec![
                                    SyntaxIngredient::Callee(fn_name.clone()),
                                    SyntaxIngredient::Implicit(ImplicitRef::Autoref),
                                ],
                            );
                        }
                    }
                    self.record_call_arg(expr, &fn_name, rhs, None);
                }
            }
            ExprKind::Assign(lhs, rhs, _) => {
                self.record_reslice_in_place(lhs, rhs);
                let mut dsts = Vec::new();
                collect_lhs_places(self, lhs, &mut dsts);
                self.record_break_alternatives(rhs, &dsts);
                // Also handle `r = call(...)` and `h.r = call(...)` (including inside if/match arms) for `Via`
                let mut leaves = Vec::new();
                collect_value_leaves(rhs, &mut leaves);
                for leaf in leaves {
                    let rhs_unwrapped = peel_try_expr(leaf);
                    if !rhs_unwrapped.span.from_expansion() && matches!(rhs_unwrapped.kind, ExprKind::Call(..) | ExprKind::MethodCall(..)) {
                        let lhs_target: Option<(Local, String, Option<String>, Ty<'tcx>)> =
                            if let Some(lhs_hid) = self.hir_local_of_path(lhs) {
                                self.mir_local_of_hir(lhs_hid).and_then(|local| {
                                    let dst_name = self.local_name(local)?;
                                    let dst_ty = self.mir_body.local_decls[local].ty;
                                    Some((local, dst_name, None, dst_ty))
                                })
                            } else if matches!(lhs.kind, ExprKind::Field(..)) {
                                self.exact_place_path(lhs).and_then(|(path, local)| {
                                    let local = local?;
                                    let dst_name = self.local_name(local)?;
                                    let field_ty = self.tcx.typeck(lhs.hir_id.owner).expr_ty(lhs);
                                    Some((local, dst_name, Some(path), field_ty))
                                })
                            } else {
                                None
                            };
                        if let Some((local, dst_name, col_filter, dst_ty)) = lhs_target {
                            let dst_is_ref = dst_ty.is_ref();
                            let dst_is_mutref =
                                matches!(dst_ty.kind(), TyKind::Ref(_, _, Mutability::Mut));
                            let holds_borrow = dst_is_ref
                                || dst_ty
                                    .walk()
                                    .any(|g| matches!(g.kind(), GenericArgKind::Lifetime(_)));
                            if holds_borrow {
                                let line = span_to_line(&rhs_unwrapped.span, &self.tcx);
                                self.record_call_result_via(
                                    rhs_unwrapped,
                                    local,
                                    &dst_name,
                                    col_filter.as_deref(),
                                    dst_ty,
                                    dst_is_ref,
                                    dst_is_mutref,
                                    line,
                                    false,
                                    false,
                                    false,
                                    rhs_unwrapped.hir_id != leaf.hir_id,
                                );
                            }
                        }
                    }
                }
            }
            ExprKind::If(cond, then_e, else_e) => {
                self.record_let_chain_fail(expr.hir_id, cond, then_e, else_e);
                if let ExprKind::Let(let_e) = cond.kind {
                    let line = span_to_line(&let_e.span, &self.tcx);
                    self.record_binding_via(let_e.pat, let_e.init, line, true);
                }
            }
            ExprKind::Match(scrutinee, arms, MatchSource::Normal) => {
                self.record_match_guard_fail(arms);
                for arm in arms {
                    let line = span_to_line(&arm.pat.span, &self.tcx);
                    self.record_binding_via(arm.pat, scrutinee, line, true);
                }
            }
            ExprKind::Loop(_, _, hir::LoopSource::Loop, _) | ExprKind::Block(_, Some(_)) => {
                self.record_break_alternatives(expr, &[]);
            }
            ExprKind::Let(let_e) => {
                let line = span_to_line(&let_e.span, &self.tcx);
                self.record_binding_via(let_e.pat, let_e.init, line, true);
            }
            _ => {}
        }
        intravisit::walk_expr(self, expr);
    }
}

fn collect_assigns_in_expr<'tcx>(expr: &'tcx Expr<'tcx>) -> Vec<(&'tcx Expr<'tcx>, &'tcx Expr<'tcx>)> {
    struct AssignFinder<'tcx>(Vec<(&'tcx Expr<'tcx>, &'tcx Expr<'tcx>)>);
    impl<'tcx> Visitor<'tcx> for AssignFinder<'tcx> {
        fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) {
            if matches!(e.kind, ExprKind::Closure(..)) {
                return;
            }
            if let ExprKind::Assign(lhs, rhs, _) = e.kind {
                self.0.push((lhs, rhs));
            }
            intravisit::walk_expr(self, e);
        }
    }
    let mut finder = AssignFinder(Vec::new());
    finder.visit_expr(expr);
    finder.0
}

fn collect_value_leaves<'tcx>(expr: &'tcx Expr<'tcx>, out: &mut Vec<&'tcx Expr<'tcx>>) {
    match expr.kind {
        ExprKind::DropTemps(inner) => collect_value_leaves(inner, out),
        ExprKind::Block(blk, None) => {
            if let Some(tail) = blk.expr {
                collect_value_leaves(tail, out);
            }
        }
        ExprKind::If(_, then_e, else_e) => {
            collect_value_leaves(then_e, out);
            if let Some(el) = else_e {
                collect_value_leaves(el, out);
            }
        }
        ExprKind::Match(_, arms, MatchSource::Normal) => {
            for arm in arms {
                collect_value_leaves(arm.body, out);
            }
        }
        _ => out.push(expr),
    }
}

fn collect_lhs_places<'tcx>(cx: &Collector<'_, 'tcx>, lhs: &'tcx Expr<'tcx>, out: &mut Vec<String>) {
    match lhs.kind {
        ExprKind::Tup(es) => {
            for e in es {
                collect_lhs_places(cx, e, out);
            }
        }
        _ => {
            if let Some(name) = cx.place_name(lhs) {
                out.push(name);
            }
        }
    }
}

fn dbg_args<'tcx>(expr: &'tcx Expr<'tcx>) -> Option<&'tcx [Expr<'tcx>]> {
    if !expr.span.from_expansion()
        || !matches!(innermost_macro(expr.span).as_deref(), Some("dbg" | "dbg_internal"))
    {
        return None;
    }
    let ExprKind::Match(scrutinee, _, MatchSource::Normal) = expr.kind else {
        return None;
    };
    match scrutinee.kind {
        ExprKind::Tup(items)
            if scrutinee.span.from_expansion()
                && items.iter().all(|e| !e.span.from_expansion()) =>
        {
            Some(items)
        }
        _ => None,
    }
}

fn peel_try_expr<'tcx>(expr: &'tcx Expr<'tcx>) -> &'tcx Expr<'tcx> {
    if let ExprKind::Match(scrutinee, _, MatchSource::TryDesugar(_)) = expr.kind {
        if let ExprKind::Call(_, [arg]) = scrutinee.kind {
            return arg;
        }
    }
    expr
}

fn is_let_chain(cond: &Expr<'_>) -> bool {
    match cond.kind {
        ExprKind::Binary(op, l, r) if op.node == hir::BinOpKind::And => {
            matches!(l.kind, ExprKind::Let(_))
                || matches!(r.kind, ExprKind::Let(_))
                || is_let_chain(l)
                || is_let_chain(r)
        }
        _ => false,
    }
}

fn flatten_let_chain<'tcx>(cond: &'tcx Expr<'tcx>) -> Vec<&'tcx Expr<'tcx>> {
    match cond.kind {
        ExprKind::Binary(op, l, r) if op.node == hir::BinOpKind::And => {
            let mut out = flatten_let_chain(l);
            out.extend(flatten_let_chain(r));
            out
        }
        _ => vec![cond],
    }
}

fn collect_break_values<'tcx>(
    tcx: TyCtxt<'tcx>,
    root: &'tcx Expr<'tcx>,
    target: HirId,
) -> Vec<(&'tcx Expr<'tcx>, Option<String>)> {
    struct BreakFinder<'tcx> {
        tcx: TyCtxt<'tcx>,
        target: HirId,
        out: Vec<(&'tcx Expr<'tcx>, Option<String>)>,
    }
    impl<'tcx> Visitor<'tcx> for BreakFinder<'tcx> {
        fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) {
            if matches!(e.kind, ExprKind::Closure(..)) {
                return;
            }
            if let ExprKind::Break(dest, Some(val)) = e.kind {
                if dest.target_id.ok() == Some(self.target) {
                    let text = if e.span.from_expansion() {
                        None
                    } else {
                        self.tcx
                            .sess
                            .source_map()
                            .span_to_snippet(e.span)
                            .ok()
                            .filter(|t| t.chars().count() <= 40 && !t.contains('\n'))
                    };
                    self.out.push((val, text));
                    return;
                }
            }
            intravisit::walk_expr(self, e);
        }
    }
    let mut finder = BreakFinder {
        tcx,
        target,
        out: Vec::new(),
    };
    match root.kind {
        ExprKind::Loop(blk, ..) => intravisit::walk_block(&mut finder, blk),
        ExprKind::Block(blk, Some(_)) => {
            for s in blk.stmts {
                finder.visit_stmt(s);
            }
            if let Some(tail) = blk.expr {
                finder.visit_expr(tail);
                if !finder.out.is_empty() {
                    let text = if tail.span.from_expansion() {
                        None
                    } else {
                        tcx.sess
                            .source_map()
                            .span_to_snippet(tail.span)
                            .ok()
                            .filter(|t| t.chars().count() <= 40 && !t.contains('\n'))
                    };
                    finder.out.push((tail, text));
                }
            }
        }
        _ => {}
    }
    finder.out
}

fn projections_overlap<'tcx>(
    a: &[mir::PlaceElem<'tcx>],
    b: &[mir::PlaceElem<'tcx>],
) -> bool {
    for (pa, pb) in a.iter().zip(b.iter()) {
        match (pa, pb) {
            (ProjectionElem::Field(fa, _), ProjectionElem::Field(fb, _)) if fa != fb => {
                return false;
            }
            (ProjectionElem::Downcast(_, va), ProjectionElem::Downcast(_, vb)) if va != vb => {
                return false;
            }
            _ => {}
        }
    }
    true
}

struct LocalUse {
    local: Local,
    found: bool,
}

impl<'tcx> MirVisitor<'tcx> for LocalUse {
    fn visit_local(&mut self, local: Local, context: mir::visit::PlaceContext, _: Location) {
        if local == self.local && context.is_use() {
            self.found = true;
        }
    }
}
