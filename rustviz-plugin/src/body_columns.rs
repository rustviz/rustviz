//! Walk-free column, function-RAP, and `binding_columns` registration for RustViz 3.
//!
//! Builds every body's drawn columns (`Owner`, `Struct`, `StaticRef`, `MutRef`),
//! temporary columns, static columns, function/macro/operator RAP hashes,
//! `approx_notes::ColumnLookup`, and let-chain `binding_columns` directly from
//! `BodyFacts`, `BodyModel`, MIR, and HIR — without `ExprVisitor`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{self as hir, Expr, ExprKind, HirId, LetStmt, Pat, PatKind, QPath, Stmt, StmtKind};
use rustc_middle::mir::visit::Visitor as MirVisitor;
use rustc_middle::mir::{Body as MirBody, Local, Location, Operand, ProjectionElem};
use rustc_middle::ty::{AdtKind, Mutability, Ty, TyCtxt, TyKind};

use crate::approx_notes::ColumnLookup;
use crate::expr_visitor_utils::{
    fn_key, hirid_to_var_name,
    overloaded_by_value_binop, overloaded_comparison, span_to_line,
    static_of_path, ty_is_special_owner, typing_env, BindingNameCache,
};
use crate::facts::draw_model::Arrow;
use crate::facts::semantics::CallKind;
use crate::facts::table::FunctionStart;
use crate::facts::{BodyFacts, PlaceId};
use crate::svg_generator::data::{
    Function, InteriorMut, MutRef, Owner, RcCall, RefBinding, ResourceAccessPoint,
    ShadowNote, StaticRef, Struct, Timeline, parameter_label, temporary_label,
};
use crate::svg_generator::svg_frontend::timeline_panel::single::SingleBody;
use crate::ty_notes::{holds_phrase, rc_fields_kind, rc_inside_kind, rc_kind, ty_has_interior_mut};

/// Crate-wide drawing column and function-RAP registry, owned independently of
/// the 2.x walk (`ExprVisitor`).
#[derive(Default)]
pub struct DrawingColumns {
    pub(crate) occurrences: crate::annotated_source_gen::Occurrences,
    /// A captured field expression may be visited both with its declaring
    /// body's columns and with the closure's. Keep one annotation slot
    /// (source line, index, resolved by typed place) for that HIR access.
    pub(crate) field_tokens: HashMap<HirId, (usize, usize, bool)>,
    /// All non-function column RAPs registered across drawn bodies, keyed by hash.
    pub timelines: BTreeMap<u64, Timeline>,
    /// Owning body and unshifted function start line for each column hash.
    pub fn_source_lines: HashMap<u64, FunctionStart>,
    /// Shadow notes for shadowed variables (by column hash).
    pub shadow_notes: HashMap<u64, ShadowNote>,
    /// Compiler places represented by each column hash (multiple for shared columns).
    pub column_places: BTreeMap<u64, Vec<PlaceId>>,
    /// Synthetic compiler place for each temporary column hash.
    pub synthetic_places: BTreeMap<u64, PlaceId>,
    /// Function/call RAP by `(body_def, call_loc, operator)`.
    pub call_raps: BTreeMap<((u32, u32), Location, bool), ResourceAccessPoint>,
    /// Callee RAP by `(callee_def, operator, rc_call, is_method)`.
    pub callee_raps: BTreeMap<((u32, u32), bool, Option<RcCall>, bool), ResourceAccessPoint>,
    /// Macro RAP by macro `DefId`.
    pub macro_raps: BTreeMap<(u32, u32), ResourceAccessPoint>,
    /// Function/method/ctor/operator hashes by `fn_key(name)` (or raw operator name).
    pub functions: HashMap<String, u64>,
    /// Let-chain `(source_hash, binding_hash)` pairs drawn side-by-side.
    pub binding_columns: Vec<(u64, u64)>,
    /// clos1: the enclosing body's start line of each closure drawn inline
    /// (`facts::draws_inline`), by the closure's body: its columns are
    /// headed and laid out with that body's, to the right of them.
    pub inline_parents: HashMap<DefId, usize>,
}

impl DrawingColumns {
    /// Each column's header line: its body's start line, or for a closure
    /// drawn inline, the enclosing body's.
    pub fn fn_start_lines(&self) -> HashMap<u64, usize> {
        #[expect(clippy::disallowed_methods, reason = "copies into HashMap keyed by unique hash")]
        self.fn_source_lines
            .iter()
            .map(|(&h, start)| (h, self.inline_parents.get(&start.body).copied().unwrap_or(start.line)))
            .collect()
    }

    /// The page's columns: each one's body (its `DefIndex`) and places.
    pub(crate) fn places(&self) -> BTreeMap<u64, (u32, Vec<PlaceId>)> {
        let mut out: BTreeMap<u64, (u32, Vec<PlaceId>)> = BTreeMap::new();
        let body = |hash: &u64| self.fn_source_lines.get(hash).map(|start| start.body.index.as_u32());
        for (&hash, places) in &self.column_places {
            if let Some(body) = body(&hash) { out.insert(hash, (body, places.clone())); }
        }
        for (&hash, place) in &self.synthetic_places {
            if let Some(body) = body(&hash) { out.entry(hash).or_insert_with(|| (body, Vec::new())).1.push(place.clone()); }
        }
        out
    }

    pub(crate) fn get_or_alloc_fn_hash(&mut self, key: String, rap_hash_num: &mut usize) -> u64 {
        *self.functions.entry(key).or_insert_with(|| {
            let h = *rap_hash_num as u64;
            *rap_hash_num += 1;
            h
        })
    }
}

/// Per-body column index used by `single_body`, `approx_notes`, and
/// `annotated_source_gen`.
pub struct BodyColumnIndex {
    /// Column name -> hash (non-fn columns in this body).
    pub by_name: BTreeMap<String, u64>,
    /// Column hash -> column name (non-fn columns in this body).
    pub hash_to_name: BTreeMap<u64, String>,
    /// Declaring HIR id -> `(hash, name)` for locals and parameters.
    pub by_hir: HashMap<HirId, (u64, String)>,
    /// MIR `Local` -> `(hash, name)` for locals, parameters, and temporaries.
    pub by_local: BTreeMap<Local, (u64, String)>,
    /// Static `DefId` -> `(hash, name)` for statics referenced in this body.
    pub by_static: HashMap<DefId, (u64, String)>,
    /// Column names suppressed by `// rustviz: skip`.
    pub skip_raps: HashSet<String>,
    /// Body-local `BodyBindings` declarations map (decl HirId -> MIR Local).
    pub declarations: HashMap<HirId, Local>,
    /// Column hashes that are struct groups or struct members.
    pub struct_or_member: HashSet<u64>,
    /// Skipped locals `(local, col_name, is_mut)` kept in case a non-skipped
    /// statement draws an arrow referencing them (e.g. `match n { x => ... }`).
    pub skipped_locals: Vec<(Local, String, bool)>,
    /// Number of `(temporary ...)` columns already registered in this body
    /// (shared between `register_body` for `for`-loop iterators and `finish_body`).
    pub temp_counter: usize,
}

impl BodyColumnIndex {
    /// Columns that draw multiple MIR locals (same-name bindings in disjoint scopes).
    pub fn shared_columns(&self, column_places: &BTreeMap<u64, Vec<PlaceId>>) -> Vec<(String, Vec<PlaceId>)> {
        self.hash_to_name
            .iter()
            .filter_map(|(&hash, name)| {
                let places = column_places.get(&hash)?;
                (places.len() > 1).then(|| (name.clone(), places.clone()))
            })
            .collect()
    }

    /// Build `approx_notes::ColumnLookup` for this body.
    pub fn column_lookup(&self, drawing: &DrawingColumns) -> ColumnLookup {
        let mut out = ColumnLookup::default();
        #[expect(clippy::iter_over_hash_type, reason = "inserted into lookup map keyed by unique HirId")]
        for (&hir, (hash, name)) in &self.by_hir {
            out.by_hir.insert(hir, (*hash, name.clone()));
        }
        for (&local, (hash, name)) in &self.by_local {
            out.by_local.insert(local, (*hash, name.clone()));
        }
        for (name, &hash) in &self.by_name {
            out.by_name.insert(name.clone(), hash);
            if let Some(places) = drawing.column_places.get(&hash) {
                for p in places {
                    if p.projection.is_empty() {
                        out.by_local.entry(p.local).or_insert_with(|| (hash, name.clone()));
                    }
                }
            }
            if let Some(p) = drawing.synthetic_places.get(&hash) {
                if p.projection.is_empty() {
                    out.by_local.entry(p.local).or_insert_with(|| (hash, name.clone()));
                }
            }
        }
        out
    }

    /// Resolve a HIR `Res::Local(id)` to `(hash, name)` if registered.
    pub fn binding(&self, hir_id: HirId) -> Option<(u64, &str)> {
        if let Some((h, n)) = self.by_hir.get(&hir_id) {
            return Some((*h, n.as_str()));
        }
        let local = self.declarations.get(&hir_id)?;
        self.by_local.get(local).map(|(h, n)| (*h, n.as_str()))
    }

    /// Resolve a HIR path (`Res::Local`, `Res::Def(Static)`, or fn key) to its hash.
    pub fn path_hash(&self, path: &hir::Path<'_>, tcx: TyCtxt<'_>, drawing: &DrawingColumns) -> Option<u64> {
        match path.res {
            Res::Local(id) => self.binding(id).map(|(h, _)| h),
            Res::Def(DefKind::Static { .. }, def) => self.by_static.get(&def).map(|(h, _)| *h),
            _ => {
                let name = tcx.hir_name(path.segments[0].hir_id).as_str().to_owned();
                drawing.functions.get(&fn_key(&name)).copied()
            }
        }
    }

    /// Resolve a HIR place expression (`x`, `p.a`, `t.0`) to a registered column name.
    pub fn place_name(&self, expr: &Expr<'_>, tcx: TyCtxt<'_>) -> Option<String> {
        match expr.kind {
            ExprKind::Path(QPath::Resolved(_, p)) => match p.res {
                Res::Local(id) => self.binding(id).map(|(_, n)| n.to_owned()),
                _ if static_of_path(p).is_some() => static_of_path(p).map(|d| tcx.def_path_str(d)),
                _ => None,
            },
            ExprKind::Field(base, ident) => {
                let b = self.place_name(base, tcx)?;
                Some(format!("{b}.{}", ident.as_str()))
            }
            _ => None,
        }
    }
}

/// Pure type-classification helpers (walk-free).
pub fn ty_is_plain<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, owner: hir::OwnerId) -> bool {
    let env = typing_env(tcx, owner);
    let ty = tcx.erase_and_anonymize_regions(ty);
    !tcx.type_is_copy_modulo_regions(env, ty) && !ty.needs_drop(tcx, env)
}

fn conditional_payload<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, owner: hir::OwnerId) -> bool {
    let t = crate::facts::semantics::ValueType::of(tcx, typing_env(tcx, owner), ty);
    t.needs_drop && !t.resource
}

fn ty_is_copy<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, owner: hir::OwnerId) -> bool {
    let env = typing_env(tcx, owner);
    let ty = tcx.erase_and_anonymize_regions(ty);
    tcx.type_is_copy_modulo_regions(env, ty)
}

fn ty_is_manually_drop<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> bool {
    matches!(ty.kind(), TyKind::Adt(def, _) if tcx.is_lang_item(def.did(), hir::LangItem::ManuallyDrop))
}

fn ty_is_maybe_uninit<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> bool {
    matches!(ty.kind(), TyKind::Adt(def, _) if tcx.is_lang_item(def.did(), hir::LangItem::MaybeUninit))
}

fn ty_union_info<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> (bool, bool) {
    match ty.kind() {
        TyKind::Adt(def, _) if def.is_union() => (true, def.has_dtor(tcx)),
        _ => (false, false),
    }
}

fn member_fields<'tcx>(tcx: TyCtxt<'tcx>, env: rustc_middle::ty::TypingEnv<'tcx>, ty: Ty<'tcx>) -> Vec<(String, Ty<'tcx>)> {
    if !crate::facts::type_parts::drawn_in_parts(tcx, env, ty) { return Vec::new(); }
    match ty.kind() {
        TyKind::Adt(adt_def, args)
            if matches!(adt_def.adt_kind(), AdtKind::Struct) && !ty_is_special_owner(&ty) =>
        {
            adt_def
                .all_fields()
                .map(|f| (f.name.as_str().to_owned(), crate::facts::type_parts::field_ty(tcx, env, f, args)))
                .collect()
        }
        TyKind::Tuple(elems) => elems
            .iter()
            .enumerate()
            .map(|(i, t)| (i.to_string(), t))
            .collect(),
        _ => Vec::new(),
    }
}

fn has_member_columns<'tcx>(tcx: TyCtxt<'tcx>, env: rustc_middle::ty::TypingEnv<'tcx>, ty: Ty<'tcx>) -> bool {
    !member_fields(tcx, env, ty).is_empty()
}

/// True if a field is moved out through a `Box<T>` in `mir_body` (`take(b.name)`).
fn box_with_field_moved_out<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir_body: &MirBody<'tcx>,
    local: Local,
    ty: Ty<'tcx>,
) -> Option<Ty<'tcx>> {
    if !ty.is_box() {
        return None;
    }
    let inner = ty.boxed_ty()?;
    if !has_member_columns(tcx, mir_body.typing_env(tcx), inner) {
        return None;
    }
    struct BoxFieldMoves {
        local: Local,
        found: bool,
    }
    impl<'tcx> MirVisitor<'tcx> for BoxFieldMoves {
        fn visit_operand(&mut self, op: &Operand<'tcx>, _: Location) {
            if let Operand::Move(place) = op {
                if place.local == self.local
                    && place.projection.first() == Some(&ProjectionElem::Deref)
                    && place.projection.len() >= 2
                {
                    self.found = true;
                }
            }
        }
    }
    let mut v = BoxFieldMoves { local, found: false };
    v.visit_body(mir_body);
    v.found.then_some(inner)
}

/// Collect HIR binding declarations, static references, and `// rustviz: skip`
/// bindings in source visit order (skipping nested closure bodies and
/// compiler-desugared bindings such as `val` from `?` or `iter` from `for`).
struct DeclOrderCollector<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    skip_lines: &'a HashSet<usize>,
    /// Bindings encountered in source order: `(hir_id, mutability_from_pat, skipped, is_let_pat)`.
    bindings: Vec<(HirId, bool, bool, bool)>,
    /// Uninitialized `let x: T;` bindings deferred until their first assignment
    /// (so `let saved: String; if let binding = input { saved = binding; }`
    /// orders `binding` before `saved`, and never-assigned `let unused: String;`
    /// gets no column).
    deferred_uninit: HashMap<HirId, (bool, bool)>,
    /// Order in which deferred uninitialized bindings were declared, for fallback
    /// if initialized without a direct `Assign` (e.g. via macro or pattern assign).
    deferred_uninit_order: Vec<HirId>,
    /// Statics referenced in source order: `(def_id, written_name)`.
    statics: Vec<(DefId, String)>,
    /// If-let / while-let chains for `binding_columns`.
    let_chains: Vec<&'tcx Expr<'tcx>>,
    in_skipped_stmt: bool,
    in_let_pat: bool,
    defer_pat: bool,
}

impl<'tcx> DeclOrderCollector<'_, 'tcx> {
    fn activate_deferred_in_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        match expr.kind {
            ExprKind::Path(QPath::Resolved(_, p)) => {
                if let Res::Local(id) = p.res {
                    if let Some((is_mut, skipped)) = self.deferred_uninit.remove(&id) {
                        self.bindings.push((id, is_mut, skipped, true));
                    }
                }
            }
            ExprKind::Field(base, _) => self.activate_deferred_in_expr(base),
            ExprKind::Tup(es) | ExprKind::Array(es) => {
                for e in es {
                    self.activate_deferred_in_expr(e);
                }
            }
            ExprKind::Struct(_, fs, _) => {
                for f in fs {
                    self.activate_deferred_in_expr(f.expr);
                }
            }
            _ => {}
        }
    }
}

impl<'tcx> Visitor<'tcx> for DeclOrderCollector<'_, 'tcx> {
    fn visit_local(&mut self, local: &'tcx LetStmt<'tcx>) {
        if local.span.from_expansion() && !(crate::text_oracle::v2::enabled() && matches!(local.source,hir::LocalSource::AsyncFn)) {
            return;
        }
        if matches!(local.source, hir::LocalSource::AssignDesugar) {
            if let Some(init) = local.init {
                self.visit_expr(init);
            }
            return;
        }
        let line = span_to_line(&local.span, &self.tcx);
        let prev = self.in_skipped_stmt;
        if self.skip_lines.contains(&line) {
            self.in_skipped_stmt = true;
        }
        let init_diverges = local
            .init
            .is_some_and(|e| expr_diverges_before_binding(self.tcx, e));
        if !init_diverges {
            let prev_let = self.in_let_pat;
            let prev_defer = self.defer_pat;
            self.in_let_pat = true;
            self.defer_pat = local.init.is_none();
            self.visit_pat(local.pat);
            self.in_let_pat = prev_let;
            self.defer_pat = prev_defer;
        }
        if let Some(init) = local.init {
            self.visit_expr(init);
        }
        if let Some(els) = local.els {
            self.visit_block(els);
        }
        self.in_skipped_stmt = prev;
    }

    fn visit_pat(&mut self, pat: &'tcx Pat<'tcx>) {
        if let PatKind::Binding(bm, hir_id, _, sub) = pat.kind {
            if !pat.span.from_expansion() {
                let is_mut = matches!(bm.1, Mutability::Mut);
                if self.defer_pat {
                    self.deferred_uninit
                        .insert(hir_id, (is_mut, self.in_skipped_stmt));
                    self.deferred_uninit_order.push(hir_id);
                } else {
                    self.bindings
                        .push((hir_id, is_mut, self.in_skipped_stmt, self.in_let_pat));
                }
            }
            if let Some(sub) = sub {
                self.visit_pat(sub);
            }
            return;
        }
        intravisit::walk_pat(self, pat);
    }

    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        if matches!(expr.kind, ExprKind::Closure(..)) {
            return;
        }
        // `?` desugaring binds a synthetic `val` whose pattern span is NOT
        // marked `from_expansion()`: only visit its scrutinee, never its arms.
        if let ExprKind::Match(scrut, _, hir::MatchSource::TryDesugar(_)) = expr.kind {
            self.visit_expr(scrut);
            return;
        }
        // Macro-expanded `match` / `if` (e.g. `matches!(x, Pat(r) if ...)`,
        // `assert_eq!`, `dbg!`): do not register pattern bindings introduced
        // inside a macro's generated control flow; still visit the scrutinee
        // / condition so user expressions inside macro arguments are walked.
        // Compiler desugarings (`for`, `while`, `while let`) have a
        // `DesugaringKind` and keep walking their arms.
        if expr.span.from_expansion() && expr.span.desugaring_kind().is_none() {
            match expr.kind {
                ExprKind::Match(scrut, _, _) => {
                    self.visit_expr(scrut);
                    return;
                }
                ExprKind::If(cond, _, _) => {
                    self.visit_expr(cond);
                    return;
                }
                _ => {}
            }
        }
        if let ExprKind::Assign(lhs, rhs, _) = expr.kind {
            self.visit_expr(rhs);
            self.activate_deferred_in_expr(lhs);
            self.visit_expr(lhs);
            return;
        }
        if let ExprKind::If(cond, ..) = expr.kind {
            if is_let_chain_expr(cond) {
                self.let_chains.push(cond);
            }
        }
        if let ExprKind::Path(QPath::Resolved(_, p)) = expr.kind {
            if !expr.span.from_expansion() {
                if let Some(def_id) = static_of_path(p) {
                    self.statics.push((def_id, self.tcx.def_path_str(def_id)));
                }
            }
        }
        intravisit::walk_expr(self, expr);
    }
}

fn is_let_chain_expr(expr: &Expr<'_>) -> bool {
    match expr.kind {
        ExprKind::DropTemps(inner) => is_let_chain_expr(inner),
        ExprKind::Binary(op, l, r) if op.node == hir::BinOpKind::And => {
            contains_let_expr(l) || contains_let_expr(r)
        }
        _ => false,
    }
}

fn contains_let_expr(expr: &Expr<'_>) -> bool {
    match expr.kind {
        ExprKind::DropTemps(inner) => contains_let_expr(inner),
        ExprKind::Let(_) => true,
        ExprKind::Binary(op, l, r) if op.node == hir::BinOpKind::And => {
            contains_let_expr(l) || contains_let_expr(r)
        }
        _ => false,
    }
}

/// Phase 1 (before `single_body`): register all user variables, parameters,
/// struct members, and statics for one body into `drawing`.
#[allow(clippy::too_many_arguments)]
pub fn register_body<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir_body: &MirBody<'tcx>,
    hir_body: &'tcx hir::Body<'tcx>,
    facts: &BodyFacts,
    def_id: LocalDefId,
    fn_start_line: usize,
    skip_lines: &HashSet<usize>,
    rap_hash_num: &mut usize,
    drawing: &mut DrawingColumns,
    bindings: &BindingNameCache,
) -> BodyColumnIndex {
    let owner_id = hir::OwnerId { def_id };
    let fn_start = FunctionStart {
        body: def_id.to_def_id(),
        line: fn_start_line,
    };
    let shadow_info = bindings.binding_names(&tcx, owner_id);

    let mut idx = BodyColumnIndex {
        by_name: BTreeMap::new(),
        hash_to_name: BTreeMap::new(),
        by_hir: HashMap::new(),
        by_local: BTreeMap::new(),
        by_static: HashMap::new(),
        skip_raps: HashSet::new(),
        declarations: facts.bindings.declarations.clone(),
        struct_or_member: HashSet::new(),
        skipped_locals: Vec::new(),
        temp_counter: 0,
    };

    // Collect parameters first, then body bindings & statics in source order.
    let mut collector = DeclOrderCollector {
        tcx,
        skip_lines,
        bindings: Vec::new(),
        deferred_uninit: HashMap::new(),
        deferred_uninit_order: Vec::new(),
        statics: Vec::new(),
        let_chains: Vec::new(),
        in_skipped_stmt: false,
        in_let_pat: false,
        defer_pat: false,
    };
    for param in hir_body.params {
        collector.visit_pat(param.pat);
    }
    collector.visit_expr(hir_body.value);

    // Any deferred uninitialized `let x: T;` that WAS actually initialized
    // (e.g. via destructuring assignment or a macro) gets appended here;
    // never-initialized `let unused: T;` bindings get no column.
    if !collector.deferred_uninit.is_empty() {
        let mut init_locals: BTreeSet<Local> = BTreeSet::new();
        for row in &facts.rows {
            for ev in &row.facts {
                if matches!(ev.fact, crate::facts::schema::Fact::Init { .. }) {
                    if let Some(p) = &ev.place {
                        init_locals.insert(p.local);
                    }
                }
            }
        }
        for hir_id in collector.deferred_uninit_order {
            if let Some((is_mut, skipped)) = collector.deferred_uninit.remove(&hir_id) {
                if facts
                    .bindings
                    .declarations
                    .get(&hir_id)
                    .is_some_and(|l| init_locals.contains(l))
                {
                    collector.bindings.push((hir_id, is_mut, skipped, true));
                }
            }
        }
    }

    // Record skipped column names from `// rustviz: skip` statements.
    for &(hir_id, pat_mut, skipped, _) in &collector.bindings {
        if skipped {
            let local_opt = facts.bindings.declarations.get(&hir_id).copied();
            let name = local_opt
                .and_then(|l| facts.bindings.locals.get(&l).cloned())
                .unwrap_or_else(|| bindings.binding_name(&tcx, hir_id));
            idx.skip_raps.insert(name.clone());
            if let Some(local) = local_opt {
                let is_mut = pat_mut || mir_body.local_decls[local].mutability.is_mut();
                idx.skipped_locals.push((local, name, is_mut));
            }
        }
    }

    // Track which MIR locals we already registered.
    let mut seen_locals: BTreeSet<Local> = BTreeSet::new();

    // 1. Register parameters, including unnamed ABI parameters `(parameter N)` (D75.5)
    //    and synthetic `(parameter)` columns for `ref` bindings of parts of a
    //    by-value parameter (`(ref kept, moved): (String, String)`, #691, #1966).
    let mut param_value_count = 0usize;
    for (param_idx, param) in hir_body.params.iter().enumerate() {
        let arg_local = Local::from_usize(param_idx + 1);
        let mut pat_had_direct_binding = false;
        param.pat.each_binding(|bm, hir_id, _, _| {
            if let Some(&local) = facts.bindings.declarations.get(&hir_id) {
                if local == arg_local {
                    pat_had_direct_binding = true;
                }
                // `ref x` binding a part of a by-value parameter whose pointee
                // needs drop gets a synthetic `(parameter)` owner column bound
                // to the part's ABI projection (`synthetic_places`).
                if hir_id != param.pat.hir_id && !matches!(bm.0, rustc_hir::ByRef::No) {
                    let local_ty = mir_body.local_decls[local].ty;
                    if let Some(pointee) = local_ty.builtin_deref(false) {
                        if crate::expr_visitor_utils::needs_drop(tcx, pointee, owner_id) {
                            let param_place = mir_body
                                .basic_blocks
                                .iter()
                                .flat_map(|bb| &bb.statements)
                                .find_map(|st| {
                                    let rustc_middle::mir::StatementKind::Assign(a) = &st.kind else {
                                        return None;
                                    };
                                    if a.0.as_local() != Some(local) {
                                        return None;
                                    }
                                    let rustc_middle::mir::Rvalue::Ref(_, _, p) = a.1 else {
                                        return None;
                                    };
                                    (p.local == arg_local && !p.projection.is_empty())
                                        .then(|| PlaceId::new(tcx, p))
                                });
                            if let Some(place) = param_place {
                                param_value_count += 1;
                                let col = if param_value_count == 1 {
                                    "(parameter)".to_owned()
                                } else {
                                    format!("(parameter part {})", param_value_count)
                                };
                                let h_param = *rap_hash_num as u64;
                                *rap_hash_num += 1;
                                let is_mut = matches!(
                                    local_ty.ref_mutability(),
                                    Some(Mutability::Mut)
                                );
                                let owner = Owner {
                                    name: col.clone(),
                                    hash: h_param,
                                    is_mut,
                                    is_copy: false,
                                    is_plain_value: ty_is_plain(tcx, pointee, owner_id),
                                    conditional_payload: conditional_payload(tcx, pointee, owner_id),
                                    interior_mut: ty_has_interior_mut(
                                        tcx,
                                        typing_env(tcx, owner_id),
                                        pointee,
                                    ),
                                    rc: rc_kind(tcx, pointee),
                                    rc_inside: rc_inside_kind(tcx, typing_env(tcx, owner_id), pointee),
                                    holds: holds_phrase(tcx, typing_env(tcx, owner_id), pointee),
                                    ..Default::default()
                                };
                                let rap = ResourceAccessPoint::Owner(owner);
                                drawing.timelines.insert(
                                    h_param,
                                    Timeline {
                                        resource_access_point: rap,
                                    },
                                );
                                drawing.fn_source_lines.insert(h_param, fn_start);
                                drawing.synthetic_places.insert(h_param, place);
                                idx.by_name.entry(col.clone()).or_insert(h_param);
                                idx.hash_to_name.insert(h_param, col);
                            }
                        }
                    }
                }
                if let Some(col_name) = facts.bindings.locals.get(&local) {
                    if !idx.skip_raps.contains(col_name) {
                        let is_mut = matches!(bm.1, Mutability::Mut)
                            || mir_body.local_decls[local].mutability.is_mut();
                        let h = register_local_column(
                            tcx,
                            mir_body,
                            facts,
                            owner_id,
                            fn_start,
                            &shadow_info.notes,
                            local,
                            col_name,
                            is_mut,
                            false,
                            rap_hash_num,
                            drawing,
                            &mut idx,
                        );
                        idx.by_hir.insert(hir_id, (h, col_name.clone()));
                        seen_locals.insert(local);
                    }
                }
            }
        });
        if !pat_had_direct_binding && !seen_locals.contains(&arg_local) {
            let param_name = facts
                .bindings
                .locals
                .get(&arg_local)
                .cloned()
                .unwrap_or_else(|| parameter_label(param_idx + 1));
            if facts.columns.iter().any(|c| c.local == arg_local && c.name == param_name) {
                // Unnamed ABI parameters (`_: &String`, `_: String`) are marked
                // `Mut` internally in MIR, but are immutable as written. A
                // `ref mut` parameter pattern (`fn grow(ref mut v: Vec<i32>)`)
                // mutably borrows the parameter place, so it is mutable.
                let mut pat_has_ref_mut = false;
                param.pat.each_binding(|bm, _, _, _| {
                    if matches!(bm.0, rustc_hir::ByRef::Yes(_, Mutability::Mut)) {
                        pat_has_ref_mut = true;
                    }
                });
                let is_mut = pat_has_ref_mut
                    || facts.loans.iter().any(|l| {
                        l.source == crate::facts::schema::LoanSource::Borrow
                            && l.lender_local == Some(arg_local)
                            && l.through.is_none()
                            && l.kind.is_exclusive()
                    });
                register_local_column(
                    tcx,
                    mir_body,
                    facts,
                    owner_id,
                    fn_start,
                    &shadow_info.notes,
                    arg_local,
                    &param_name,
                    is_mut,
                    false,
                    rap_hash_num,
                    drawing,
                    &mut idx,
                );
                seen_locals.insert(arg_local);
            }
        }
    }

    // 2. Register body bindings in HIR declaration order.
    //    For `for pat in expr`, register the loop's dropping iterator temporary
    //    column right before `pat`'s first binding so column order matches
    //    evaluation order (`v`, `(temporary)`, `s`).
    let mut dropped_iter_temps: BTreeSet<Local> = BTreeSet::new();
    for row in &facts.rows {
        for ev in &row.facts {
            if ev.drop_route != crate::facts::schema::DropRoute::Unwind {
                if let crate::facts::schema::Fact::TempDrop { place, .. } = &ev.fact {
                    if place.projection.is_empty() {
                        dropped_iter_temps.insert(place.local);
                    }
                }
            }
        }
    }
    for &(hir_id, pat_mut, skipped, is_let_pat) in &collector.bindings {
        if skipped {
            continue;
        }
        let Some(&local) = facts.bindings.declarations.get(&hir_id) else {
            continue;
        };
        let Some(col_name) = facts.bindings.locals.get(&local) else {
            continue;
        };
        if idx.skip_raps.contains(col_name) {
            continue;
        }
        // Register the `for`-loop iterator temporary before its binding column.
        if let Some(it) = facts
            .iterators
            .iter()
            .find(|it| it.bindings.iter().any(|b| b.local == local))
        {
            let iter_local = it.storage;
            if !idx.by_local.contains_key(&iter_local)
                && dropped_iter_temps.contains(&iter_local)
                && facts
                    .temporary(iter_local)
                    .is_some_and(|t| t.needs_drop && t.iterator_binding.is_some())
            {
                register_temp_column(
                    tcx,
                    mir_body,
                    facts,
                    owner_id,
                    fn_start,
                    PlaceId::local(iter_local),
                    rap_hash_num,
                    drawing,
                    &mut idx,
                );
            }
        }
        if seen_locals.contains(&local) {
            if let Some(&(h, ref n)) = idx.by_local.get(&local) {
                idx.by_hir.entry(hir_id).or_insert_with(|| (h, n.clone()));
            }
            continue;
        }
        let is_mut = pat_mut || mir_body.local_decls[local].mutability.is_mut();
        let h = register_local_column(
            tcx,
            mir_body,
            facts,
            owner_id,
            fn_start,
            &shadow_info.notes,
            local,
            col_name,
            is_mut,
            is_let_pat,
            rap_hash_num,
            drawing,
            &mut idx,
        );
        idx.by_hir.insert(hir_id, (h, col_name.clone()));
        seen_locals.insert(local);
    }

    // 3. Register any remaining unnamed parameter columns `(parameter N)`.
    for (&local, col_name) in &facts.bindings.locals {
        if seen_locals.contains(&local)
            || idx.skip_raps.contains(col_name)
            || local.as_usize() > mir_body.arg_count
        {
            continue;
        }
        if !facts.columns.iter().any(|c| c.local == local) {
            continue;
        }
        let is_mut = mir_body.local_decls[local].mutability.is_mut();
        register_local_column(
            tcx,
            mir_body,
            facts,
            owner_id,
            fn_start,
            &shadow_info.notes,
            local,
            col_name,
            is_mut,
            false,
            rap_hash_num,
            drawing,
            &mut idx,
        );
        seen_locals.insert(local);
    }

    // 4. Register the initializer's own destination before any statics
    // it reads. Only the defining body has the item's result place.
    if let Some(ident) = crate::facts::declared_static(tcx, def_id) {
        collector.statics.insert(0, (def_id.to_def_id(), ident.name.to_string()));
    }
    for (def, name) in collector.statics {
        if idx.by_static.contains_key(&def) {
            continue;
        }
        let hash = *rap_hash_num as u64;
        *rap_hash_num += 1;
        let ty = tcx.type_of(def).instantiate_identity().skip_norm_wip();
        let is_copy = ty_is_copy(tcx, ty, owner_id);
        let is_plain_value = ty_is_plain(tcx, ty, owner_id);
        let interior_mut = ty_has_interior_mut(tcx, typing_env(tcx, owner_id), ty);
        let is_mut = matches!(tcx.static_mutability(def), Some(Mutability::Mut));
        let rap = ResourceAccessPoint::Owner(Owner {
            local: None,
            name: name.clone(),
            hash,
            is_mut,
            is_copy,
            is_plain_value,
            conditional_payload: conditional_payload(tcx, ty, owner_id),
            interior_mut,
            is_static: true,
            static_def: Some(def),
            rc: rc_kind(tcx, ty),
            rc_inside: rc_inside_kind(tcx, typing_env(tcx, owner_id), ty),
            holds: holds_phrase(tcx, typing_env(tcx, owner_id), ty),
            ..Default::default()
        });
        drawing.timelines.insert(hash, Timeline { resource_access_point: rap });
        drawing.fn_source_lines.insert(hash, fn_start);
        if def == def_id.to_def_id() {
            drawing.column_places.insert(hash, vec![PlaceId::local(rustc_middle::mir::RETURN_PLACE)]);
        }
        idx.by_static.insert(def, (hash, name.clone()));
        idx.by_name.entry(name.clone()).or_insert(hash);
        idx.hash_to_name.insert(hash, name);
    }

    idx
}

#[allow(clippy::too_many_arguments)]
fn register_local_column<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir_body: &MirBody<'tcx>,
    facts: &BodyFacts,
    owner_id: hir::OwnerId,
    fn_start: FunctionStart,
    shadow_notes: &HashMap<String, ShadowNote>,
    local: Local,
    name: &str,
    is_mut: bool,
    is_let_pat: bool,
    rap_hash_num: &mut usize,
    drawing: &mut DrawingColumns,
    idx: &mut BodyColumnIndex,
) -> u64 {
    let ty = mir_body.local_decls[local].ty;
    let column_place = facts.registered_place(local, name).cloned();
    let existing_hash = idx.by_name.get(name).copied();
    let hash = existing_hash.unwrap_or_else(|| {
        let h = *rap_hash_num as u64;
        *rap_hash_num += 1;
        h
    });

    if let Some(ref place) = column_place {
        let places = drawing.column_places.entry(hash).or_default();
        if !places.contains(place) {
            places.push(place.clone());
            places.sort();
        }
    }

    let is_for_binding = facts
        .iterators
        .iter()
        .any(|it| it.bindings.iter().any(|b| b.local == local));
    let box_inner = if is_for_binding {
        None
    } else {
        box_with_field_moved_out(tcx, mir_body, local, ty)
    };
    let is_tuple_struct =
        !is_for_binding && matches!(ty.kind(), TyKind::Tuple(_)) && has_member_columns(tcx, mir_body.typing_env(tcx), ty);
    let is_user_struct = !is_for_binding
        && matches!(ty.kind(), TyKind::Adt(def, _) if matches!(def.adt_kind(), AdtKind::Struct) && !ty_is_special_owner(&ty));

    if existing_hash.is_some() {
        // Shared column (multiple MIR locals sharing one column name in disjoint
        // scopes): clear single-local identity fields on the existing RAP so
        // `titles.rs` matches cells from every local sharing this column.
        if let Some(tl) = drawing.timelines.get_mut(&hash) {
            match &mut tl.resource_access_point {
                ResourceAccessPoint::Owner(o) => {
                    o.local = None;
                    o.is_mut |= is_mut;
                }
                ResourceAccessPoint::Struct(s) => {
                    s.local = None;
                    s.is_mut |= is_mut;
                }
                ResourceAccessPoint::StaticRef(r) => {
                    r.binding.local = None;
                    r.is_mut |= is_mut;
                }
                ResourceAccessPoint::MutRef(r) => {
                    r.binding.local = None;
                    r.is_mut |= is_mut;
                }
                ResourceAccessPoint::Function(_) => {}
            }
        }
        idx.by_local.insert(local, (hash, name.to_owned()));
        let skip_tuple_refs = is_tuple_struct && !is_let_pat;
        if let Some(inner) = box_inner {
            register_member_columns(
                tcx, facts, owner_id, fn_start, local, name, inner, hash, is_mut, false,
                rap_hash_num, drawing, idx,
            );
        } else if is_tuple_struct || is_user_struct {
            register_member_columns(
                tcx, facts, owner_id, fn_start, local, name, ty, hash, is_mut, skip_tuple_refs,
                rap_hash_num, drawing, idx,
            );
        }
        return hash;
    }

    let rap = if let TyKind::Ref(_, _, m) = ty.kind() {
        let pointee_copy = crate::expr_visitor_utils::ref_pointee_is_copy(tcx, ty, owner_id);
        let binding = RefBinding {
            scope_owner: None,
            local: Some(local),
        };
        if m.is_mut() {
            ResourceAccessPoint::MutRef(MutRef {
                binding,
                name: name.to_owned(),
                hash,
                is_mut,
                pointee_copy,
                member_of: None,
            })
        } else {
            ResourceAccessPoint::StaticRef(StaticRef {
                binding,
                name: name.to_owned(),
                hash,
                is_mut,
                pointee_copy,
                member_of: None,
            })
        }
    } else if box_inner.is_some() || is_tuple_struct || is_user_struct {
        let is_box = box_inner.is_some();
        let (is_union, union_drop) = ty_union_info(tcx, ty);
        let parent_copy = !is_box && ty_is_copy(tcx, ty, owner_id);
        let parent_plain = !is_box && ty_is_plain(tcx, ty, owner_id);
        let parent_im = if is_box {
            InteriorMut::No
        } else {
            ty_has_interior_mut(tcx, typing_env(tcx, owner_id), ty)
        };
        idx.struct_or_member.insert(hash);
        ResourceAccessPoint::Struct(Struct {
            local: Some(local),
            name: name.to_owned(),
            hash,
            owner: hash,
            is_mut,
            is_member: false,
            is_copy: parent_copy,
            is_plain_value: parent_plain,
            conditional_payload: conditional_payload(tcx, ty, owner_id),
            interior_mut: parent_im,
            is_manually_drop: ty_is_manually_drop(tcx, ty),
            is_union,
            union_drop,
            is_maybe_uninit: ty_is_maybe_uninit(tcx, ty),
            rc: rc_kind(tcx, ty),
            rc_fields: rc_fields_kind(tcx, typing_env(tcx, owner_id), ty),
            rc_inside: rc_inside_kind(tcx, typing_env(tcx, owner_id), ty),
            holds: holds_phrase(tcx, typing_env(tcx, owner_id), ty),
            is_box,
            holds_borrow: false,
        })
    } else {
        let (is_union, union_drop) = ty_union_info(tcx, ty);
        let is_copy = ty_is_copy(tcx, ty, owner_id);
        let is_plain_value = ty_is_plain(tcx, ty, owner_id);
        let interior_mut = ty_has_interior_mut(tcx, typing_env(tcx, owner_id), ty);
        let is_closure = matches!(ty.kind(), TyKind::Closure(..));
        let receives_method_receiver = facts.call_relationships.calls.iter().any(|call| {
            call.holders
                .as_ref()
                .and_then(|h| h.receiver.as_ref())
                .is_some_and(|r| r.place.local == local.index() && r.place.name == name)
        });
        let stored_via_arg_call = |loan_id: usize| {
            facts.call_relationships.calls.iter().any(|call| {
                call.holders.as_ref().is_some_and(|h| {
                    h.stores
                        .iter()
                        .any(|s| s.holder_place.local == local && s.loans.contains(&loan_id))
                })
            })
        };
        let holds_borrow = !is_closure
            && !matches!(ty.kind(), TyKind::RawPtr(..))
            && (receives_method_receiver
                || facts.loans.iter().any(|l| {
                    l.runs
                        && l.source != crate::facts::schema::LoanSource::Static
                        && (l.direct_holders.iter().any(|p| p.local == local)
                            || (l.via_call.iter().any(|p| p.local == local)
                                && !stored_via_arg_call(l.loan)))
                }));
        ResourceAccessPoint::Owner(Owner {
            local: Some(local),
            name: name.to_owned(),
            hash,
            is_mut,
            is_copy,
            is_plain_value,
            conditional_payload: conditional_payload(tcx, ty, owner_id),
            interior_mut,
            is_closure,
            is_union,
            union_drop,
            is_manually_drop: ty_is_manually_drop(tcx, ty),
            is_maybe_uninit: ty_is_maybe_uninit(tcx, ty),
            holds_borrow,
            rc: rc_kind(tcx, ty),
            rc_inside: rc_inside_kind(tcx, typing_env(tcx, owner_id), ty),
            holds: holds_phrase(tcx, typing_env(tcx, owner_id), ty),
            ..Default::default()
        })
    };

    drawing
        .timelines
        .insert(hash, Timeline { resource_access_point: rap });
    drawing.fn_source_lines.insert(hash, fn_start);
    if let Some(note) = shadow_notes.get(name) {
        drawing.shadow_notes.insert(hash, note.clone());
    }
    idx.by_name.insert(name.to_owned(), hash);
    idx.hash_to_name.insert(hash, name.to_owned());
    idx.by_local.insert(local, (hash, name.to_owned()));

    if event_fields() && ty.is_ref() {
        borrowed_fields(tcx,mir_body.typing_env(tcx),facts,fn_start,PlaceId::local(local),name,ty,hash,rap_hash_num,drawing);
    }
    // Register struct/tuple/partial-box members recursively.
    let skip_tuple_refs = is_tuple_struct && !is_let_pat;
    if let Some(inner) = box_inner {
        register_member_columns(
            tcx,
            facts,
            owner_id,
            fn_start,
            local,
            name,
            inner,
            hash,
            is_mut,
            false,
            rap_hash_num,
            drawing,
            idx,
        );
    } else if is_tuple_struct || is_user_struct {
        register_member_columns(
            tcx,
            facts,
            owner_id,
            fn_start,
            local,
            name,
            ty,
            hash,
            is_mut,
            skip_tuple_refs,
            rap_hash_num,
            drawing,
            idx,
        );
    }

    hash
}

pub(crate) fn event_fields() -> bool {
    crate::text_oracle::v2::enabled()
}

// A separately named field is useful when its access diverges from
// its parent. A bare Copy, or an implicit scope event projected from
// dropping the whole, doesn't introduce a separate access.
fn own_access(facts:&BodyFacts, field:&PlaceId)->bool{
    use crate::facts::schema::Fact;
    use crate::facts::value_flow::OperandEffect;
    let affects=|p:&PlaceId| field.contains(p);
    // A move of an enclosing member affects every nested field.
    // A copied member supplying an actual destination has its own
    // transfer, unlike a Copy consumed by an operator.
    let part=|p:&PlaceId| !p.projection.is_empty() && p.contains(field);
    facts.checked_drops.iter().any(|(_,q)|affects(q)) ||
    facts.value_flow.writes.iter().any(|(at,(q,_))|affects(q) && !facts.dead_blocks.contains(&at.block)) ||
    facts.value_flow.transfers.iter().any(|(r,destinations)|match &r.effect{
        OperandEffect::Move(s)=>affects(&s.place)||part(&s.place),
        OperandEffect::Borrow{source:s,..}=>affects(&s.place),
        OperandEffect::Copy(s)=>!destinations.is_empty() && affects(&s.place),
    }) ||
    facts.loans.iter().any(|l|l.runs && l.issue.is_some() &&
        l.lender_place.as_ref().is_some_and(affects)) ||
    facts.rows.iter().flat_map(|r|&r.facts).any(|ev|{
        !facts.dead_blocks.contains(&ev.location.block) &&
            matches!(ev.fact,Fact::Move{..}|Fact::Borrow{..}|Fact::Init{..}|
            Fact::Repoint{..}|Fact::Drop{at_reassign:true,..}) &&
            ev.place.as_ref().is_some_and(|q|affects(q)||matches!(ev.fact,Fact::Move{..}) && part(q))
    })
}

// A reference projection has its own label and typed identity.
// Its access restrictions can be drawn directly. Never give it
// ownership or inherit the outer variable's scope end.
fn borrowed_fields<'tcx>(
    tcx:TyCtxt<'tcx>,env:rustc_middle::ty::TypingEnv<'tcx>,facts:&BodyFacts,fn_start:FunctionStart,
    mut q:PlaceId, name:&str, mut ty:Ty<'tcx>, parent:u64,
    rap_hash_num:&mut usize,drawing:&mut DrawingColumns,
){
    use crate::facts::EndProjection;
    while let TyKind::Ref(_,inner,_) = *ty.kind(){
        q.projection.push(EndProjection::Deref);
        ty=inner;
    }
    for (i,(ident,ft)) in member_fields(tcx,env,ty).into_iter().enumerate(){
        let mut field=q.clone();
        field.projection.push(EndProjection::Field(i));
        if !own_access(facts,&field){continue}
        let label=format!("{name}.{ident}");
        let hash=*rap_hash_num as u64;
        *rap_hash_num+=1;
        // Keep it out of the ownership indices and the parent's
        // drop path. The place identity still selects access marks.
        let rap=ResourceAccessPoint::Owner(Owner{name:label.clone(),hash,borrowed_via:Some(parent),..Default::default()});
        drawing.timelines.insert(hash,Timeline{resource_access_point:rap});
        drawing.fn_source_lines.insert(hash,fn_start);
        drawing.column_places.insert(hash,vec![field.clone()]);
        borrowed_fields(tcx,env,facts,fn_start,field,&label,ft,parent,rap_hash_num,drawing);
    }
}

#[allow(clippy::too_many_arguments)]
fn register_member_columns<'tcx>(
    tcx: TyCtxt<'tcx>,
    facts: &BodyFacts,
    owner_id: hir::OwnerId,
    fn_start: FunctionStart,
    root_local: Local,
    parent_name: &str,
    parent_ty: Ty<'tcx>,
    top_owner_hash: u64,
    is_mut: bool,
    skip_ref_fields: bool,
    rap_hash_num: &mut usize,
    drawing: &mut DrawingColumns,
    idx: &mut BodyColumnIndex,
) {
    for (field_ident, field_ty) in member_fields(tcx, typing_env(tcx, owner_id), parent_ty) {
        if skip_ref_fields && field_ty.is_ref() {
            continue;
        }
        let field_name = format!("{parent_name}.{field_ident}");
        let column_place = facts.registered_place(root_local, &field_name).cloned();
        let existing_hash = idx.by_name.get(&field_name).copied();
        let hash = existing_hash.unwrap_or_else(|| {
            let h = *rap_hash_num as u64;
            *rap_hash_num += 1;
            h
        });
        if let Some(ref place) = column_place {
            let places = drawing.column_places.entry(hash).or_default();
            if !places.contains(place) {
                places.push(place.clone());
                places.sort();
            }
        }
        idx.struct_or_member.insert(hash);
        if existing_hash.is_some() {
            if let Some(tl) = drawing.timelines.get_mut(&hash) {
                match &mut tl.resource_access_point {
                    ResourceAccessPoint::Struct(s) => {
                        s.local = None;
                        s.is_mut |= is_mut;
                    }
                    ResourceAccessPoint::StaticRef(r) => {
                        r.binding.scope_owner = None;
                        r.is_mut |= is_mut;
                    }
                    ResourceAccessPoint::MutRef(r) => {
                        r.binding.scope_owner = None;
                        r.is_mut |= is_mut;
                    }
                    _ => {}
                }
            }
            if !field_ty.is_ref() && has_member_columns(tcx, typing_env(tcx, owner_id), field_ty) {
                register_member_columns(
                    tcx, facts, owner_id, fn_start, root_local, &field_name, field_ty,
                    top_owner_hash, is_mut, false, rap_hash_num, drawing, idx,
                );
            }
            continue;
        }

        let rap = if let TyKind::Ref(_, _, m) = field_ty.kind() {
            let pointee_copy =
                crate::expr_visitor_utils::ref_pointee_is_copy(tcx, field_ty, owner_id);
            let binding = RefBinding {
                scope_owner: Some(root_local),
                local: None,
            };
            if m.is_mut() {
                ResourceAccessPoint::MutRef(MutRef {
                    binding,
                    name: field_name.clone(),
                    hash,
                    is_mut,
                    pointee_copy,
                    member_of: Some(top_owner_hash),
                })
            } else {
                ResourceAccessPoint::StaticRef(StaticRef {
                    binding,
                    name: field_name.clone(),
                    hash,
                    is_mut,
                    pointee_copy,
                    member_of: Some(top_owner_hash),
                })
            }
        } else {
            let (is_union, union_drop) = ty_union_info(tcx, field_ty);
            let field_copy = ty_is_copy(tcx, field_ty, owner_id);
            let field_plain = ty_is_plain(tcx, field_ty, owner_id);
            let field_im = ty_has_interior_mut(tcx, typing_env(tcx, owner_id), field_ty);
            let has_sub = has_member_columns(tcx, typing_env(tcx, owner_id), field_ty);
            let receives_method_receiver = facts.call_relationships.calls.iter().any(|call| {
                call.holders
                    .as_ref()
                    .and_then(|h| h.receiver.as_ref())
                    .is_some_and(|r| r.place.local == root_local.index() && r.place.name == field_name)
            });
            let stored_via_arg_call = |loan_id: usize, cp: &PlaceId| {
                facts.call_relationships.calls.iter().any(|call| {
                    call.holders.as_ref().is_some_and(|h| {
                        h.stores
                            .iter()
                            .any(|s| s.holder_place == *cp && s.loans.contains(&loan_id))
                    })
                })
            };
            let holds_borrow = !has_sub
                && !matches!(field_ty.kind(), TyKind::RawPtr(..))
                && (receives_method_receiver
                    || column_place.as_ref().is_some_and(|cp| {
                        facts.loans.iter().any(|l| {
                            l.runs
                                && l.source != crate::facts::schema::LoanSource::Static
                                && (l.direct_holders.contains(cp)
                                    || (l.via_call.contains(cp) && !stored_via_arg_call(l.loan, cp)))
                        })
                    }));
            ResourceAccessPoint::Struct(Struct {
                local: Some(root_local),
                name: field_name.clone(),
                hash,
                owner: top_owner_hash,
                is_mut,
                is_member: true,
                is_copy: field_copy,
                is_plain_value: field_plain,
                conditional_payload: conditional_payload(tcx, field_ty, owner_id),
                interior_mut: field_im,
                is_manually_drop: ty_is_manually_drop(tcx, field_ty),
                is_union,
                union_drop,
                is_maybe_uninit: ty_is_maybe_uninit(tcx, field_ty),
                rc: rc_kind(tcx, field_ty),
                rc_fields: rc_fields_kind(tcx, typing_env(tcx, owner_id), field_ty),
                rc_inside: rc_inside_kind(tcx, typing_env(tcx, owner_id), field_ty),
                holds: holds_phrase(tcx, typing_env(tcx, owner_id), field_ty),
                is_box: false,
                holds_borrow,
            })
        };

        drawing
            .timelines
            .insert(hash, Timeline { resource_access_point: rap });
        drawing.fn_source_lines.insert(hash, fn_start);
        idx.by_name.insert(field_name.clone(), hash);
        idx.hash_to_name.insert(hash, field_name.clone());

        if !field_ty.is_ref() && has_member_columns(tcx, typing_env(tcx, owner_id), field_ty) {
            register_member_columns(
                tcx,
                facts,
                owner_id,
                fn_start,
                root_local,
                &field_name,
                field_ty,
                top_owner_hash,
                is_mut,
                false,
                rap_hash_num,
                drawing,
                idx,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn register_temp_member_columns<'tcx>(
    tcx: TyCtxt<'tcx>,
    owner_id: hir::OwnerId,
    fn_start: FunctionStart,
    parent_place: &PlaceId,
    parent_name: &str,
    parent_ty: Ty<'tcx>,
    top_owner_hash: u64,
    rap_hash_num: &mut usize,
    drawing: &mut DrawingColumns,
    idx: &mut BodyColumnIndex,
) {
    for (field_idx, (field_ident, field_ty)) in member_fields(tcx, typing_env(tcx, owner_id), parent_ty).into_iter().enumerate()
    {
        let field_name = format!("{parent_name}.{field_ident}");
        let mut field_place = parent_place.clone();
        field_place
            .projection
            .push(crate::facts::EndProjection::Field(field_idx));
        let hash = *rap_hash_num as u64;
        *rap_hash_num += 1;
        idx.struct_or_member.insert(hash);
        let rap = if let TyKind::Ref(_, _, m) = field_ty.kind() {
            let pointee_copy =
                crate::expr_visitor_utils::ref_pointee_is_copy(tcx, field_ty, owner_id);
            let binding = RefBinding {
                scope_owner: Some(parent_place.local),
                local: None,
            };
            if m.is_mut() {
                ResourceAccessPoint::MutRef(MutRef {
                    binding,
                    name: field_name.clone(),
                    hash,
                    is_mut: false,
                    pointee_copy,
                    member_of: Some(top_owner_hash),
                })
            } else {
                ResourceAccessPoint::StaticRef(StaticRef {
                    binding,
                    name: field_name.clone(),
                    hash,
                    is_mut: false,
                    pointee_copy,
                    member_of: Some(top_owner_hash),
                })
            }
        } else {
            let (is_union, union_drop) = ty_union_info(tcx, field_ty);
            ResourceAccessPoint::Struct(Struct {
                local: Some(parent_place.local),
                name: field_name.clone(),
                hash,
                owner: top_owner_hash,
                is_mut: false,
                is_member: true,
                is_copy: ty_is_copy(tcx, field_ty, owner_id),
                is_plain_value: ty_is_plain(tcx, field_ty, owner_id),
                conditional_payload: conditional_payload(tcx, field_ty, owner_id),
                interior_mut: ty_has_interior_mut(tcx, typing_env(tcx, owner_id), field_ty),
                is_manually_drop: ty_is_manually_drop(tcx, field_ty),
                is_union,
                union_drop,
                is_maybe_uninit: ty_is_maybe_uninit(tcx, field_ty),
                rc: rc_kind(tcx, field_ty),
                rc_fields: rc_fields_kind(tcx, typing_env(tcx, owner_id), field_ty),
                rc_inside: rc_inside_kind(tcx, typing_env(tcx, owner_id), field_ty),
                holds: holds_phrase(tcx, typing_env(tcx, owner_id), field_ty),
                is_box: false,
                holds_borrow: false,
            })
        };
        drawing
            .timelines
            .insert(hash, Timeline { resource_access_point: rap });
        drawing.fn_source_lines.insert(hash, fn_start);
        drawing.synthetic_places.insert(hash, field_place.clone());
        drawing.column_places.insert(hash, vec![field_place.clone()]);
        idx.by_name.insert(field_name.clone(), hash);
        idx.hash_to_name.insert(hash, field_name.clone());
        if !field_ty.is_ref() && has_member_columns(tcx, typing_env(tcx, owner_id), field_ty) {
            register_temp_member_columns(
                tcx,
                owner_id,
                fn_start,
                &field_place,
                &field_name,
                field_ty,
                top_owner_hash,
                rap_hash_num,
                drawing,
                idx,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn register_temp_column<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir_body: &MirBody<'tcx>,
    facts: &BodyFacts,
    owner_id: hir::OwnerId,
    fn_start: FunctionStart,
    place: PlaceId,
    rap_hash_num: &mut usize,
    drawing: &mut DrawingColumns,
    idx: &mut BodyColumnIndex,
) {
    if idx.by_local.contains_key(&place.local) {
        return;
    }
    idx.temp_counter += 1;
    let label = temporary_label(idx.temp_counter);
    let hash = *rap_hash_num as u64;
    *rap_hash_num += 1;
    let ty = mir_body.local_decls[place.local].ty;
    let ti = facts.temporary(place.local);
    let extended = ti.is_some_and(|t| t.extended || t.extension.is_some());
    let (is_union, union_drop) = ty_union_info(tcx, ty);
    // (clfix1: a `for` loop's iterator is advanced through `&mut` by each
    // `next` call, made on the desugaring's own `mut iter` binding.)
    // (txfix16 C038: any `&mut` of the temporary or a part of it in the
    // MIR, `prefix.into_iter().next()`'s autoref, which the fact layer's
    // loans don't list: a temporary is a mutable place. Not a reborrow
    // through a reference the temporary holds, `&mut *tmp`: that writes
    // what it points to, not the temporary.)
    let is_mut = mir_body.basic_blocks.iter().flat_map(|data| data.statements.iter()).any(|st| matches!(&st.kind,
            rustc_middle::mir::StatementKind::Assign(a) if matches!(&a.1,
                rustc_middle::mir::Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Mut { .. }, borrowed) if borrowed.local == place.local
                    && !borrowed.projection.iter().any(|e| matches!(e, ProjectionElem::Deref)))))
        || ti.is_some_and(|t| t.iterator_binding.is_some());
    let is_struct_temp = extended && has_member_columns(tcx, mir_body.typing_env(tcx), ty);
    let rap = if is_struct_temp {
        idx.struct_or_member.insert(hash);
        ResourceAccessPoint::Struct(Struct {
            local: Some(place.local),
            name: label.clone(),
            hash,
            owner: hash,
            is_mut,
            is_member: false,
            is_copy: ty_is_copy(tcx, ty, owner_id),
            is_plain_value: ty_is_plain(tcx, ty, owner_id),
            conditional_payload: conditional_payload(tcx, ty, owner_id),
            interior_mut: ty_has_interior_mut(tcx, typing_env(tcx, owner_id), ty),
            is_manually_drop: ty_is_manually_drop(tcx, ty),
            is_union,
            union_drop,
            is_maybe_uninit: ty_is_maybe_uninit(tcx, ty),
            rc: rc_kind(tcx, ty),
            rc_fields: rc_fields_kind(tcx, typing_env(tcx, owner_id), ty),
            rc_inside: rc_inside_kind(tcx, typing_env(tcx, owner_id), ty),
            holds: holds_phrase(tcx, typing_env(tcx, owner_id), ty),
            is_box: false,
            holds_borrow: false,
        })
    } else {
        ResourceAccessPoint::Owner(Owner {
            local: Some(place.local),
            name: label.clone(),
            hash,
            is_mut,
            is_copy: ty_is_copy(tcx, ty, owner_id),
            is_plain_value: ty_is_plain(tcx, ty, owner_id),
            conditional_payload: conditional_payload(tcx, ty, owner_id),
            interior_mut: ty_has_interior_mut(tcx, typing_env(tcx, owner_id), ty),
            is_closure: matches!(ty.kind(), TyKind::Closure(..)),
            is_union,
            union_drop,
            is_manually_drop: ty_is_manually_drop(tcx, ty),
            is_maybe_uninit: ty_is_maybe_uninit(tcx, ty),
            rc: rc_kind(tcx, ty),
            rc_inside: rc_inside_kind(tcx, typing_env(tcx, owner_id), ty),
            holds: holds_phrase(tcx, typing_env(tcx, owner_id), ty),
            ..Default::default()
        })
    };
    drawing
        .timelines
        .insert(hash, Timeline { resource_access_point: rap });
    drawing.fn_source_lines.insert(hash, fn_start);
    drawing.synthetic_places.insert(hash, place.clone());
    drawing.column_places.insert(hash, vec![place.clone()]);
    idx.by_name.insert(label.clone(), hash);
    idx.hash_to_name.insert(hash, label.clone());
    idx.by_local.entry(place.local).or_insert((hash, label.clone()));
    if is_struct_temp {
        register_temp_member_columns(
            tcx,
            owner_id,
            fn_start,
            &place,
            &label,
            ty,
            hash,
            rap_hash_num,
            drawing,
            idx,
        );
    }
}

// First build the complete set of typed places. Only decide which
// headers to print after the model has elaborated drops and staged
// operand destinations. Removing a header never changes the census.
fn filter_members<'tcx>(tcx:TyCtxt<'tcx>,mir:&MirBody<'tcx>,facts:&BodyFacts,
    single:&SingleBody,idx:&mut BodyColumnIndex,drawing:&mut DrawingColumns){
    use crate::facts::EndProjection;
    use crate::facts::value_flow::ReturnPart;
    let mut events=BTreeSet::new();
    let mut moves=BTreeSet::new();
    for d in &single.model.drop_records{
        if d.how!=crate::facts::DropHow::NothingToDrop{
            events.insert(d.place.clone());
        }
    }
    for t in &single.model.transfers{
        let proof=&t.proof;
        if let Some(src)=&proof.source {
            events.insert(src.clone());
        }
        if let Some(store)=&proof.store{
            let mut dest=store.clone();
            // A literal is part of constructing the parent, not a
            // separate access to that field. A staged operand, call
            // result or reference does carry a value to it.
            if proof.source.is_some() || proof.producer.is_some() || t.reference{
                for part in &proof.destination_component{
                    let (ReturnPart::Field(i,..)|ReturnPart::Tuple(i))=part else{break};
                    dest.projection.push(EndProjection::Field(*i));
                }
            }
            if t.how!="carried" || proof.source.as_ref().is_some_and(|q|!q.projection.is_empty()){
                events.insert(dest);
            }
        }
    }
    // Even a whole move invalidates the field. A field reinitialized
    // separately may have a different post-join state from its parent.
    struct Moves<'a,'tcx>(TyCtxt<'tcx>, &'a mut BTreeSet<PlaceId>);
    impl<'tcx> MirVisitor<'tcx> for Moves<'_, 'tcx>{
        fn visit_operand(&mut self,op:&Operand<'tcx>,_:Location){
            if let Operand::Move(q)=op{self.1.insert(PlaceId::new(self.0,*q));}
        }
    }
    Moves(tcx,&mut moves).visit_body(mir);
    let keep=|field:&PlaceId|{
        own_access(facts,field) || events.iter().any(|e|field.contains(e)) ||
        moves.iter().any(|m|m.contains(field)||field.contains(m)) ||
        facts.loans.iter().any(|l|l.runs && (l.region_holder.as_ref().is_some_and(|q|field.contains(q))
            || l.inherited_holders.iter().any(|q|field.contains(q))))
    };
    let remove=idx.hash_to_name.keys().copied().filter(|hash|{
        drawing.timelines.get(hash).is_some_and(|t|t.resource_access_point.is_member()) &&
            drawing.column_places.get(hash).is_some_and(|places|!places.is_empty() && !places.iter().any(&keep))
    }).collect::<Vec<_>>();
    for hash in remove{
        if let Some(name)=idx.hash_to_name.remove(&hash){idx.by_name.remove(&name);}
        idx.struct_or_member.remove(&hash);
        drawing.timelines.remove(&hash);
        drawing.fn_source_lines.remove(&hash);
        drawing.column_places.remove(&hash);
    }
}

/// Phase 2 (after `single_body` is constructed): register drawn temporary
/// columns, function/macro/operator RAPs, let-chain `binding_columns`, and
/// annotate the body's code panel without `ExprVisitor`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn finish_body<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir_body: &MirBody<'tcx>,
    hir_body: &'tcx hir::Body<'tcx>,
    facts: &BodyFacts,
    single_body: &SingleBody,
    idx: &mut BodyColumnIndex,
    def_id: LocalDefId,
    fn_start_line: usize,
    rap_hash_num: &mut usize,
    source_map: &BTreeMap<usize, String>,
    annotated_lines: &mut crate::annotated_source_gen::words::CodeLines,
    owner_to_hash: &mut HashMap<String, usize>,
    drawing: &mut DrawingColumns,
    bindings: &BindingNameCache,
) {
    let owner_id = hir::OwnerId { def_id };
    let fn_start = FunctionStart {
        body: def_id.to_def_id(),
        line: fn_start_line,
    };

    if event_fields(){
        filter_members(tcx,mir_body,facts,single_body,idx,drawing);
    }

    // 0. If a `// rustviz: skip` variable participates in an arrow with a
    //    non-skipped column (e.g. `let n = 5; // rustviz: skip` followed by
    //    `match n { x => ... }`), register its column so the arrow draws while
    //    keeping it in `idx.skip_raps` (unhighlighted in the code panel).
    if !crate::text_oracle::v2::enabled() && !idx.skipped_locals.is_empty() {
        let shadow_info = bindings.binding_names(&tcx, owner_id);
        let skipped_list = idx.skipped_locals.clone();
        for (local, col_name, is_mut) in skipped_list {
            let referenced = single_body.model.arrows.iter().any(|a| match a {
                Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => {
                    (from.place().is_some_and(|p| p.local == local)
                        && to.place().is_some_and(|p| idx.by_local.contains_key(&p.local)))
                        || (to.place().is_some_and(|p| p.local == local)
                            && from.place().is_some_and(|p| idx.by_local.contains_key(&p.local)))
                }
                Arrow::Borrow { lender, holder, .. } => {
                    (lender.place().is_some_and(|p| p.local == local)
                        && holder.place().is_some_and(|p| idx.by_local.contains_key(&p.local)))
                        || (holder.place().is_some_and(|p| p.local == local)
                            && lender.place().is_some_and(|p| idx.by_local.contains_key(&p.local)))
                }
                _ => false,
            });
            if referenced && !idx.by_local.contains_key(&local) {
                register_local_column(
                    tcx,
                    mir_body,
                    facts,
                    owner_id,
                    fn_start,
                    &shadow_info.notes,
                    local,
                    &col_name,
                    is_mut,
                    true,
                    rap_hash_num,
                    drawing,
                    idx,
                );
            }
        }
    }

    // 1. Register temporary columns ONLY for temporaries that need drop and are:
    //    (a) lifetime-extended (`let r = &make();`),
    //    (b) `for`-loop iterators that drop (`for s in v`),
    //    (c) `match` / `if let` scrutinee calls/literals (not drawn tuple
    //        scrutinees of user variables like `match (x, y)`), or
    //    (d) normal-path (non-unwind, non-early-exit-only) standalone/partial-move
    //        `Fact::TempDrop` temporaries (not control-flow `if`/`block`, not
    //        macro-internal, and not call-arg staging temps).
    //    Order by `(created_line, span_lo, local)` so `(temporary)`, `(temporary 2)`, ...
    //    follow source order deterministically.
    let mut dropped_temps: BTreeSet<PlaceId> = BTreeSet::new();
    let mut normal_dropped_temps: BTreeSet<PlaceId> = BTreeSet::new();
    for row in &facts.rows {
        for ev in &row.facts {
            if ev.drop_route == crate::facts::schema::DropRoute::Unwind {
                continue;
            }
            if let crate::facts::schema::Fact::TempDrop {
                place, early_exit, ..
            } = &ev.fact
            {
                dropped_temps.insert(place.clone());
                if early_exit.is_none() {
                    normal_dropped_temps.insert(place.clone());
                }
            }
        }
    }
    let mut drawn_temps: Vec<(usize, u32, PlaceId)> = single_body
        .model
        .sites
        .places
        .iter()
        .filter_map(|p| {
            let place = p.synthetic.as_ref()?.clone();
            if !place.projection.is_empty() {
                return None;
            }
            let ti = facts.temporary(place.local)?;
            let extended = ti.extended || ti.extension.is_some();
            if !ti.needs_drop {
                // `let (ref x, _) = (p, q);` with plain non-Copy, no-Drop `P`:
                // an extended literal temporary borrowed by `ref` still gets a
                // `(temporary)` column (not a no-drop call like `let p = &make();`).
                let plain_extended_literal = extended
                    && ti.extension.as_ref().is_none_or(|e| e.borrow.is_none())
                    && ty_is_plain(tcx, mir_body.local_decls[place.local].ty, owner_id)
                    && ti.expression.is_some_and(|h| {
                        matches!(
                            tcx.hir_node(h),
                            hir::Node::Expr(e)
                                if !e.span.from_expansion()
                                    && matches!(
                                        e.kind,
                                        ExprKind::Tup(..) | ExprKind::Struct(..) | ExprKind::Array(..)
                                    )
                        )
                    });
                if !plain_extended_literal {
                    return None;
                }
            }
            let is_iter = ti.iterator_binding.is_some();
            // Lowered ? and for expressions need not have a unique
            // matching HIR expression. Identify the temporary by its
            // actual definition and the compiler's desugaring identity.
            let lowered_result = || {
                use rustc_middle::mir::{StatementKind,Rvalue,TerminatorKind};
                let [at]=ti.created_at.as_slice() else{return false};
                let block=&mir_body[at.block];
                if let Some(stmt)=block.statements.get(at.statement_index) {
                    let StatementKind::Assign(a)=&stmt.kind else{return false};
                    let Rvalue::Use(Operand::Move(q))=a.1 else{return false};
                    a.0.as_local()==Some(place.local) && q.as_local().is_some()
                        && mir_body.var_debug_info.iter().any(|info|matches!(info.value,
                            rustc_middle::mir::VarDebugInfoContents::Place(p) if p==q)
                            && mir_body.source_scopes[info.source_info.scope].span
                                .is_desugaring(rustc_span::DesugaringKind::QuestionMark))
                }else{
                    matches!(&block.terminator().kind,TerminatorKind::Call{func,destination,target:Some(_),..}
                        if destination.as_local()==Some(place.local)
                        && func.const_fn_def().is_some_and(|(id,_)|tcx.is_lang_item(id,hir::LangItem::IteratorNext))
                        && block.terminator().source_info.span.is_desugaring(rustc_span::DesugaringKind::ForLoop))
                }
            };
            let own_drop = crate::text_oracle::v2::enabled()
                && dropped_temps.contains(&place)
                && ti.needs_drop
                && (ti.macro_output || lowered_result() || ti.expression.is_some_and(|e|!tcx.hir_span(e).from_expansion()))
                && single_body.model.drop_records.iter().any(|d|d.temporary && d.place==place
                    && d.column.is_none() && d.lent_with.is_empty());
            let keep = extended || own_drop
                || (is_iter && dropped_temps.contains(&place))
                || ti.expression.is_some_and(|e| {
                    expr_is_drawn_temp(
                        tcx,
                        e,
                        dropped_temps.contains(&place),
                        normal_dropped_temps.contains(&place),
                    )
                });
            if !keep {
                return None;
            }
            let line = ti.created_line;
            let lo = ti
                .expression
                .map_or(0, |h| tcx.hir_span(h).lo().0);
            Some((line, lo, place))
        })
        .collect();
    drawn_temps.sort_by_key(|(line, lo, p)| (*line, *lo, p.clone()));
    drawn_temps.dedup_by(|a, b| a.2 == b.2);

    for (_, _, place) in drawn_temps {
        register_temp_column(
            tcx,
            mir_body,
            facts,
            owner_id,
            fn_start,
            place,
            rap_hash_num,
            drawing,
            idx,
        );
    }

    // 2. Register function, method, constructor, macro, and overloaded-operator RAP hashes
    //    from HIR (for code-panel highlighting & top-level fn annotations) and from
    //    `single_body.model.calls` (for timeline call logos).
    register_hir_call_hashes(tcx, hir_body, rap_hash_num, drawing);
    register_model_call_raps(mir_body, def_id, single_body, idx, rap_hash_num, drawing);

    // 3. Compute let-chain `binding_columns` directly from `single_body.model.arrows`.
    collect_binding_columns(tcx, hir_body, facts, single_body, idx, drawing);

    // 4. Compute dead HIR nodes and annotate the body's code panel.
    let dead_code = collect_dead_hir(tcx, hir_body, facts);
    crate::annotated_source_gen::annotate_body(
        tcx,
        hir_body,
        source_map,
        annotated_lines,
        owner_to_hash,
        idx,
        drawing,
        &dead_code,
        bindings,
    );
}

fn register_hir_call_hashes<'tcx>(
    tcx: TyCtxt<'tcx>,
    hir_body: &'tcx hir::Body<'tcx>,
    rap_hash_num: &mut usize,
    drawing: &mut DrawingColumns,
) {
    struct CallHashCollector<'a, 'tcx> {
        tcx: TyCtxt<'tcx>,
        rap_hash_num: &'a mut usize,
        drawing: &'a mut DrawingColumns,
    }
    impl<'tcx> Visitor<'tcx> for CallHashCollector<'_, 'tcx> {
        fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
            if matches!(expr.kind, ExprKind::Closure(..)) {
                return;
            }
            if expr.span.from_expansion() && crate::text_oracle::v2::enabled() {
                if let Some(name)=crate::facts::syntax_notes::user_macro_name(expr.span) {
                    self.drawing.get_or_alloc_fn_hash(fn_key(&name), self.rap_hash_num);
                }
            }
            if !expr.span.from_expansion() {
                match expr.kind {
                    ExprKind::Call(callee, _) => {
                        if let Some(name) = hirid_to_var_name(callee.hir_id, &self.tcx) {
                            let is_local = matches!(
                                callee.kind,
                                ExprKind::Path(QPath::Resolved(_, p))
                                    if matches!(p.res, Res::Local(_))
                            );
                            if !is_local {
                                self.drawing
                                    .get_or_alloc_fn_hash(fn_key(&name), self.rap_hash_num);
                            }
                        }
                    }
                    ExprKind::MethodCall(seg, ..) => {
                        let name = seg.ident.as_str();
                        self.drawing
                            .get_or_alloc_fn_hash(fn_key(name), self.rap_hash_num);
                    }
                    ExprKind::Path(QPath::Resolved(_, p)) => {
                        if matches!(p.res, Res::Def(DefKind::Ctor(..), _)) {
                            let mut name = String::new();
                            for (i, seg) in p.segments.iter().enumerate() {
                                name.push_str(self.tcx.hir_name(seg.hir_id).as_str());
                                if i + 1 < p.segments.len() {
                                    name.push_str("::");
                                }
                            }
                            self.drawing
                                .get_or_alloc_fn_hash(fn_key(&name), self.rap_hash_num);
                        }
                    }
                    ExprKind::Binary(..) => {
                        if let Some(op_name) = overloaded_by_value_binop(expr, &self.tcx)
                            .or_else(|| overloaded_comparison(expr, &self.tcx).map(|(op, _)| op))
                        {
                            self.drawing
                                .get_or_alloc_fn_hash(op_name.to_owned(), self.rap_hash_num);
                        }
                    }
                    ExprKind::AssignOp(op, ..) => {
                        if self.tcx.typeck(expr.hir_id.owner).is_method_call(expr) {
                            self.drawing.get_or_alloc_fn_hash(
                                op.node.as_str().to_owned(),
                                self.rap_hash_num,
                            );
                        }
                    }
                    ExprKind::Unary(hir::UnOp::Neg | hir::UnOp::Not, _) => {
                        if self.tcx.typeck(expr.hir_id.owner).is_method_call(expr) {
                            let op_name = match expr.kind {
                                ExprKind::Unary(hir::UnOp::Neg, _) => "-",
                                _ => "!",
                            };
                            self.drawing
                                .get_or_alloc_fn_hash(op_name.to_owned(), self.rap_hash_num);
                        }
                    }
                    _ => {}
                }
            }
            intravisit::walk_expr(self, expr);
        }
    }
    let mut v = CallHashCollector {
        tcx,
        rap_hash_num,
        drawing,
    };
    v.visit_expr(hir_body.value);
}

fn register_model_call_raps<'tcx>(
    mir_body: &MirBody<'tcx>,
    def_id: LocalDefId,
    single_body: &SingleBody,
    idx: &BodyColumnIndex,
    rap_hash_num: &mut usize,
    drawing: &mut DrawingColumns,
) {
    let def_key = |d: DefId| (d.krate.as_u32(), d.index.as_u32());
    let body_key = def_key(def_id.to_def_id());
    for (&at, info) in &single_body.model.calls {
        let mut name = info.name.clone();
        // For a shadowed closure call (`let g = ...; let g = ...; g()`), trace
        // the MIR call receiver (`args[0]`) back through same-block staging
        // assignments/reborrows to its registered column name (`g₂`), without
        // collapsing field closure calls like `(w.f)()` to `w`.
        if info.protocol == Some("closure-call") {
            if let rustc_middle::mir::TerminatorKind::Call { args, .. } =
                &mir_body[at.block].terminator().kind
            {
                if let Some(p0) = args.first().and_then(|a| a.node.place()) {
                    if p0.projection.is_empty() {
                        let mut cur = p0.local;
                        let stmts = &mir_body[at.block].statements;
                        for _ in 0..8 {
                            if let Some((_, col_name)) = idx.by_local.get(&cur) {
                                name = col_name.clone();
                                break;
                            }
                            let next = stmts.iter().rev().find_map(|st| {
                                let rustc_middle::mir::StatementKind::Assign(assign) = &st.kind
                                else {
                                    return None;
                                };
                                let (lhs, rv) = assign.as_ref();
                                if lhs.as_local() != Some(cur) {
                                    return None;
                                }
                                match rv {
                                    rustc_middle::mir::Rvalue::Use(
                                        Operand::Move(p) | Operand::Copy(p),
                                    )
                                    | rustc_middle::mir::Rvalue::Ref(_, _, p)
                                    | rustc_middle::mir::Rvalue::CopyForDeref(p) => {
                                        p.projection.is_empty().then_some(p.local)
                                    }
                                    _ => None,
                                }
                            });
                            match next {
                                Some(n) if n != cur => cur = n,
                                _ => break,
                            }
                        }
                    }
                }
            }
        }
        let key = if info.operator {
            name.clone()
        } else {
            fn_key(&name)
        };
        let hash = drawing.get_or_alloc_fn_hash(key, rap_hash_num);
        let rc = single_body.model.rc_calls.get(&at).copied();
        let rap = ResourceAccessPoint::Function(Function {
            call_kind: Some(info.kind),
            mir_result: false,
            mir_constructor: info.kind == CallKind::Constructor,
            operator: info.operator,
            call_receiver: None,
            receiver_has_empty_args: false,
            inline_closure: false,
            callable_result: false,
            result_path: Vec::new(),
            result_is_resource: false,
            result_try: None,
            name: name.clone(),
            hash,
            rc_call: rc,
            cast_to: None,
            inside: None,
            written: None,
            operator_phrase: None,
            chained_method: false,
        });
        if info.is_macro {
            if let Some(mdef) = info.macro_def {
                drawing.macro_raps.entry(def_key(mdef)).or_insert(rap);
            }
        } else {
            drawing
                .call_raps
                .entry((body_key, at, info.operator))
                .or_insert_with(|| rap.clone());
            // Do not cache `FnOnce::call_once` / `FnMut::call_mut` / `Fn::call`
            // by callee DefId, since all closures share that trait method DefId
            // under different variable names.
            if info.protocol != Some("closure-call") {
                if let Some(callee) = info.callee {
                    drawing
                        .callee_raps
                        .entry((def_key(callee), info.operator, rc, false))
                        .or_insert(rap);
                }
            }
        }
    }
}

fn collect_binding_columns<'tcx>(
    tcx: TyCtxt<'tcx>,
    hir_body: &'tcx hir::Body<'tcx>,
    facts: &BodyFacts,
    single_body: &SingleBody,
    idx: &BodyColumnIndex,
    drawing: &mut DrawingColumns,
) {
    struct ChainFinder<'tcx>(Vec<&'tcx Expr<'tcx>>);
    impl<'tcx> Visitor<'tcx> for ChainFinder<'tcx> {
        fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) {
            if matches!(e.kind, ExprKind::Closure(..)) {
                return;
            }
            if let ExprKind::If(cond, ..) = e.kind {
                if is_let_chain_expr(cond) {
                    self.0.push(cond);
                }
            }
            intravisit::walk_expr(self, e);
        }
    }
    let mut finder = ChainFinder(Vec::new());
    finder.visit_expr(hir_body.value);

    for cond in finder.0 {
        let cond_span = cond.span.source_callsite();
        let line = span_to_line(&cond_span, &tcx);
        let end_line = tcx.sess.source_map().lookup_line(cond_span.hi()).map_or(line, |l| l.line + 1);
        if end_line != line {
            continue;
        }
        // Locals declared inside this let-chain.
        #[expect(clippy::disallowed_methods, reason = "collected into BTreeSet")]
        let chain_locals: BTreeSet<Local> = facts
            .bindings
            .declarations
            .iter()
            .filter_map(|(&hir_id, &local)| {
                let sp = tcx.hir_span(hir_id).source_callsite();
                cond_span.contains(sp).then_some(local)
            })
            .collect();
        if chain_locals.len() < 2 {
            continue;
        }
        let mut total_binds: BTreeSet<Local> = BTreeSet::new();
        let mut pairs: Vec<(u64, u64)> = Vec::new();
        for arrow in &single_body.model.arrows {
            let (row, from_ep, to_ep) = match arrow {
                Arrow::Move { row, from, to } | Arrow::Copy { row, from, to } => (*row, from, to),
                Arrow::Borrow { row, lender, holder, .. } => (*row, lender, holder),
                _ => continue,
            };
            if row != line {
                continue;
            }
            let Some(to_p) = to_ep.place() else {
                continue;
            };
            if !chain_locals.contains(&to_p.local) {
                continue;
            }
            total_binds.insert(to_p.local);
            let Some(from_p) = from_ep.place() else {
                continue;
            };
            if chain_locals.contains(&from_p.local) {
                continue;
            }
            let (Some(&(from_h, _)), Some(&(to_h, _))) =
                (idx.by_local.get(&from_p.local), idx.by_local.get(&to_p.local))
            else {
                continue;
            };
            if idx.struct_or_member.contains(&from_h) || idx.struct_or_member.contains(&to_h) {
                continue;
            }
            if !pairs.contains(&(from_h, to_h)) {
                pairs.push((from_h, to_h));
            }
        }
        if total_binds.len() >= 2 && !pairs.is_empty() {
            let froms: HashSet<u64> = pairs.iter().map(|p| p.0).collect();
            let tos: HashSet<u64> = pairs.iter().map(|p| p.1).collect();
            if froms.len() == pairs.len() && tos.len() == pairs.len() {
                drawing.binding_columns.extend(pairs);
            }
        }
    }
}

/// Identify HIR statements/tail expressions that never execute (after a
/// diverging statement in a block), matching `visitor.rs::visit_live_stmts`.
fn collect_dead_hir<'tcx>(
    tcx: TyCtxt<'tcx>,
    hir_body: &'tcx hir::Body<'tcx>,
    facts: &BodyFacts,
) -> HashSet<HirId> {
    struct DeadFinder<'a, 'tcx> {
        tcx: TyCtxt<'tcx>,
        facts: &'a BodyFacts,
        dead: HashSet<HirId>,
    }
    impl<'tcx> DeadFinder<'_, 'tcx> {
        fn expr_diverges(&self, expr: &Expr<'tcx>) -> bool {
            let ty = self.tcx.typeck(expr.hir_id.owner).expr_ty(expr);
            ty.is_never()
        }
        fn stmt_leaves(&self, stmt: &Stmt<'tcx>) -> bool {
            match stmt.kind {
                StmtKind::Expr(e) | StmtKind::Semi(e) => self.expr_diverges(e),
                StmtKind::Let(l) => l.init.is_some_and(|e| self.expr_diverges(e)),
                StmtKind::Item(_) => false,
            }
        }
        fn walk_block(&mut self, blk: &'tcx hir::Block<'tcx>) {
            let mut left = false;
            for st in blk.stmts {
                if left && !matches!(st.kind, StmtKind::Item(_)) {
                    self.dead.insert(st.hir_id);
                } else {
                    intravisit::walk_stmt(self, st);
                    left |= self.stmt_leaves(st);
                }
            }
            if let Some(e) = blk.expr {
                if left {
                    self.dead.insert(e.hir_id);
                } else {
                    self.visit_expr(e);
                }
            }
        }
    }
    impl<'tcx> Visitor<'tcx> for DeadFinder<'_, 'tcx> {
        fn visit_block(&mut self, blk: &'tcx hir::Block<'tcx>) {
            self.walk_block(blk);
        }
        fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
            if matches!(expr.kind, ExprKind::Closure(..)) {
                return;
            }
            let sp = expr.span.source_callsite();
            let lo = span_to_line(&sp, &self.tcx);
            if !expr.span.from_expansion()
                && self.facts.dead_lines.contains(&lo)
                && !self.facts.run_lines.contains(&lo)
            {
                self.dead.insert(expr.hir_id);
                return;
            }
            intravisit::walk_expr(self, expr);
        }
    }
    let mut f = DeadFinder {
        tcx,
        facts,
        dead: HashSet::new(),
    };
    f.visit_expr(hir_body.value);
    f.dead
}

/// True when evaluating `expr` unconditionally diverges before producing a value
/// (e.g., `let bv = vec![format!("first"), { quit(); String::new() }, block_s];`).
fn expr_diverges_before_binding<'tcx>(tcx: TyCtxt<'tcx>, expr: &'tcx Expr<'tcx>) -> bool {
    let typeck = tcx.typeck(expr.hir_id.owner);
    if typeck.expr_ty(expr).is_never() {
        return true;
    }
    if expr.span.from_expansion() {
        if let Some(elems) = crate::expr_visitor_utils::vec_macro_elems(tcx, expr) {
            return elems.iter().any(|e| expr_diverges_before_binding(tcx, e));
        }
        return false;
    }
    match expr.kind {
        // A labeled block (`'b: { break 'b c(); }`) produces a value via
        // `break 'b val` (whose own expr type is `!`); only trust its overall
        // type (checked above), not individual `break` statements inside it.
        ExprKind::Block(blk, None) => {
            blk.stmts.iter().any(|st| match st.kind {
                StmtKind::Expr(e) | StmtKind::Semi(e) => expr_diverges_before_binding(tcx, e),
                StmtKind::Let(l) => l
                    .init
                    .is_some_and(|e| expr_diverges_before_binding(tcx, e)),
                StmtKind::Item(_) => false,
            }) || blk
                .expr
                .is_some_and(|e| expr_diverges_before_binding(tcx, e))
        }
        ExprKind::Call(callee, args) => {
            expr_diverges_before_binding(tcx, callee)
                || args.iter().any(|a| expr_diverges_before_binding(tcx, a))
        }
        ExprKind::MethodCall(_, recv, args, _) => {
            expr_diverges_before_binding(tcx, recv)
                || args.iter().any(|a| expr_diverges_before_binding(tcx, a))
        }
        ExprKind::Tup(es) | ExprKind::Array(es) => {
            es.iter().any(|e| expr_diverges_before_binding(tcx, e))
        }
        ExprKind::Struct(_, fields, tail) => {
            fields
                .iter()
                .any(|f| expr_diverges_before_binding(tcx, f.expr))
                || matches!(tail, hir::StructTailExpr::Base(b) if expr_diverges_before_binding(tcx, b))
        }
        ExprKind::DropTemps(inner)
        | ExprKind::AddrOf(_, _, inner)
        | ExprKind::Unary(_, inner)
        | ExprKind::Cast(inner, _) => expr_diverges_before_binding(tcx, inner),
        _ => false,
    }
}

/// True when `expr` is a tuple literal or constructor call whose elements
/// contain at least one moved (non-Copy) user variable or variable field.
fn tuple_contains_moved_var<'tcx>(tcx: TyCtxt<'tcx>, expr: &'tcx Expr<'tcx>) -> bool {
    let typeck = tcx.typeck(expr.hir_id.owner);
    let env = typing_env(tcx, expr.hir_id.owner);
    match expr.kind {
        ExprKind::Tup(es) => es.iter().any(|e| tuple_contains_moved_var(tcx, e)),
        ExprKind::Call(callee, args) if !expr.span.from_expansion() => {
            let is_ctor = matches!(
                callee.kind,
                ExprKind::Path(QPath::Resolved(_, p))
                    if matches!(p.res, Res::Def(DefKind::Ctor(..), _))
            );
            is_ctor && args.iter().any(|e| tuple_contains_moved_var(tcx, e))
        }
        ExprKind::Path(QPath::Resolved(_, p)) if matches!(p.res, Res::Local(_)) => {
            let ty = tcx.erase_and_anonymize_regions(typeck.expr_ty(expr));
            !tcx.type_is_copy_modulo_regions(env, ty)
        }
        ExprKind::Field(base, _) => {
            let ty = tcx.erase_and_anonymize_regions(typeck.expr_ty(expr));
            !tcx.type_is_copy_modulo_regions(env, ty) && tuple_contains_moved_var(tcx, base)
        }
        _ => false,
    }
}

/// True if `pat` is refutable (can fail to match some value of its type).
fn pat_is_refutable_simple(pat: &Pat<'_>) -> bool {
    match pat.kind {
        PatKind::Wild | PatKind::Binding(.., None) | PatKind::Never => false,
        PatKind::Binding(.., Some(sub)) | PatKind::Ref(sub, _, _) => pat_is_refutable_simple(sub),
        PatKind::Tuple(ps, _) => ps.iter().any(pat_is_refutable_simple),
        _ => true,
    }
}

/// True when a `match`/`if let` pattern `pat` on a `needs_drop` value `ty` can
/// reject a variant or nested sub-pattern that holds droppable data (matching
/// `visitor::pat_rejects_drop`, e.g. `if let Some(Ok((t, n))) = nested()`).
fn pat_rejects_drop<'tcx>(
    tcx: TyCtxt<'tcx>,
    pat: &'tcx Pat<'tcx>,
    ty: Ty<'tcx>,
    typeck: &'tcx rustc_middle::ty::TypeckResults<'tcx>,
    env: rustc_middle::ty::TypingEnv<'tcx>,
) -> bool {
    let ty = tcx.erase_and_anonymize_regions(ty);
    if !ty.needs_drop(tcx, env) {
        return false;
    }
    match pat.kind {
        PatKind::Wild | PatKind::Binding(.., None) => false,
        PatKind::Binding(.., Some(sub)) => pat_rejects_drop(tcx, sub, ty, typeck, env),
        PatKind::Tuple(ps, _) => ps.iter().any(pat_is_refutable_simple),
        PatKind::TupleStruct(ref q, ..) | PatKind::Struct(ref q, ..) if ty.is_adt() => {
            let TyKind::Adt(def, args) = ty.kind() else {
                return true;
            };
            let subs_refutable = match pat.kind {
                PatKind::TupleStruct(_, ps, _) => ps.iter().any(pat_is_refutable_simple),
                PatKind::Struct(_, fields, _) => fields.iter().any(|f| pat_is_refutable_simple(f.pat)),
                _ => true,
            };
            let v = def.variant_of_res(typeck.qpath_res(q, pat.hir_id));
            let holds_drop = |v: &rustc_middle::ty::VariantDef| {
                v.fields
                    .iter()
                    .any(|f| tcx.erase_and_anonymize_regions(crate::facts::type_parts::field_ty(tcx, env, f, args)).needs_drop(tcx, env))
            };
            (def.is_enum() && def.variants().iter().any(|o| o.def_id != v.def_id && holds_drop(o)))
                || (subs_refutable && holds_drop(v))
        }
        _ => true,
    }
}

/// Inspect the enclosing `match` or `if let` / `while let` / let-chain when
/// `expr` is directly its scrutinee (unwrapping `DropTemps`), returning
/// `(is_scrutinee, is_one_line, pattern_rejects_drop)`.
fn scrutinee_branch_info<'tcx>(tcx: TyCtxt<'tcx>, expr: &'tcx Expr<'tcx>) -> (bool, bool, bool) {
    let sm = tcx.sess.source_map();
    let one_line = |span: rustc_span::Span| {
        let sp = span.source_callsite();
        let lo = sm.lookup_line(sp.lo()).map_or(0, |l| l.line);
        let hi = sm.lookup_line(sp.hi()).map_or(0, |l| l.line);
        lo == hi
    };
    let typeck = tcx.typeck(expr.hir_id.owner);
    let env = typing_env(tcx, expr.hir_id.owner);
    let scrut_ty = typeck.expr_ty(expr);
    let mut cur = expr.hir_id;
    loop {
        match tcx.parent_hir_node(cur) {
            hir::Node::Expr(p) => match p.kind {
                ExprKind::DropTemps(inner) if inner.hir_id == cur => cur = p.hir_id,
                ExprKind::Match(scrut, _, hir::MatchSource::Normal) if scrut.hir_id == cur => {
                    return (true, one_line(p.span), false);
                }
                ExprKind::Let(l) if l.init.hir_id == cur => {
                    let rejects = pat_rejects_drop(tcx, l.pat, scrut_ty, typeck, env);
                    // Walk up through `&&` let-chain nodes to find the enclosing `if`.
                    let mut anc = p.hir_id;
                    let branch_one_line = loop {
                        match tcx.parent_hir_node(anc) {
                            hir::Node::Expr(up)
                                if matches!(
                                    up.kind,
                                    ExprKind::Binary(op, ..) if op.node == hir::BinOpKind::And
                                ) || matches!(up.kind, ExprKind::DropTemps(_)) =>
                            {
                                anc = up.hir_id;
                            }
                            hir::Node::Expr(if_e) => break one_line(if_e.span),
                            _ => break one_line(p.span),
                        }
                    };
                    return (true, branch_one_line, rejects);
                }
                _ => return (false, false, false),
            },
            _ => return (false, false, false),
        }
    }
}

fn is_match_or_let_scrutinee<'tcx>(tcx: TyCtxt<'tcx>, expr: &'tcx Expr<'tcx>) -> bool {
    scrutinee_branch_info(tcx, expr).0
}

/// True if `pat` binds at least one `needs_drop` value by value (not `ref`).
fn pat_binds_drop_by_value<'tcx>(tcx: TyCtxt<'tcx>, pat: &'tcx Pat<'tcx>) -> bool {
    let typeck = tcx.typeck(pat.hir_id.owner);
    let env = typing_env(tcx, pat.hir_id.owner);
    let mut found = false;
    pat.walk_always(|p| {
        if let PatKind::Binding(_, id, _, _) = p.kind {
            if matches!(
                typeck.pat_binding_modes().get(id).map(|m| m.0),
                Some(hir::ByRef::No)
            ) {
                let ty = tcx.erase_and_anonymize_regions(typeck.node_type(id));
                if ty.needs_drop(tcx, env) {
                    found = true;
                }
            }
        }
    });
    found
}

/// True if the enclosing `match`/`if let` scrutinee patterns bind any `needs_drop`
/// value by value (used for constructor scrutinees like `match Some(c) { _ => ... }`,
/// which keep their `(temporary)` column when nothing is moved out by pattern, #794).
fn scrutinee_pats_bind_drop_by_value<'tcx>(tcx: TyCtxt<'tcx>, expr: &'tcx Expr<'tcx>) -> bool {
    let mut cur = expr.hir_id;
    loop {
        match tcx.parent_hir_node(cur) {
            hir::Node::Expr(p) => match p.kind {
                ExprKind::DropTemps(inner) if inner.hir_id == cur => cur = p.hir_id,
                ExprKind::Match(scrut, arms, hir::MatchSource::Normal) if scrut.hir_id == cur => {
                    return arms.iter().any(|a| pat_binds_drop_by_value(tcx, a.pat));
                }
                ExprKind::Let(l) if l.init.hir_id == cur => {
                    return pat_binds_drop_by_value(tcx, l.pat);
                }
                _ => return false,
            },
            _ => return false,
        }
    }
}

/// True when `expr` is a drawn tuple/constructor scrutinee (`match (x, y)` or
/// `match (z, ((pair(), 0), 0))`) whose moves and drop are stated on the
/// moved-in variable(s) rather than given a `(temporary)` column (#327, #794).
fn is_drawn_tuple_scrutinee<'tcx>(tcx: TyCtxt<'tcx>, expr: &'tcx Expr<'tcx>) -> bool {
    if expr.span.from_expansion() {
        return false;
    }
    let is_ctor = match expr.kind {
        ExprKind::Tup(_) => false,
        ExprKind::Call(callee, _)
            if matches!(
                callee.kind,
                ExprKind::Path(QPath::Resolved(_, p))
                    if matches!(p.res, Res::Def(DefKind::Ctor(..), _))
            ) =>
        {
            true
        }
        _ => return false,
    };
    if !is_match_or_let_scrutinee(tcx, expr) || !tuple_contains_moved_var(tcx, expr) {
        return false;
    }
    // A constructor scrutinee whose patterns bind nothing droppable by value
    // (`match Some(c) { _ => ... }`) keeps its `(temporary)` column (#794).
    !is_ctor || scrutinee_pats_bind_drop_by_value(tcx, expr)
}

/// If `expr` is nested inside tuple literals that form a drawn tuple scrutinee
/// (`pair()` inside `match (z, ((pair(), 0), 0))`), return `true`.
fn inside_drawn_tuple_scrutinee<'tcx>(tcx: TyCtxt<'tcx>, expr: &'tcx Expr<'tcx>) -> bool {
    let mut cur = expr.hir_id;
    while let hir::Node::Expr(p) = tcx.parent_hir_node(cur) {
        if matches!(p.kind, ExprKind::Tup(_)) && !p.span.from_expansion() {
            if is_drawn_tuple_scrutinee(tcx, p) {
                return true;
            }
            cur = p.hir_id;
        } else {
            break;
        }
    }
    false
}

/// True when a `needs_drop` temporary at `expr_hir` should get its own
/// `(temporary)` column (matching `visitor::note_temporary_drop` and
/// `is_unmoved_temporary`), rather than being a control-flow, staging, or
/// macro-internal operand.
fn expr_is_drawn_temp<'tcx>(
    tcx: TyCtxt<'tcx>,
    expr_hir: HirId,
    has_non_unwind_drop: bool,
    has_normal_drop: bool,
) -> bool {
    let hir::Node::Expr(expr) = tcx.hir_node(expr_hir) else {
        return false;
    };
    // Control-flow expressions (`if`, `match`, `block`, `loop`) do not get
    // standalone `(temporary)` columns; their operands state their own transfers.
    if !expr.span.from_expansion()
        && matches!(
            expr.kind,
            ExprKind::If(..) | ExprKind::Match(..) | ExprKind::Block(..) | ExprKind::Loop(..)
        )
    {
        return false;
    }
    // Drawn tuple/constructor scrutinees (`match (x, y)`, `match (z, ((pair(), 0), 0))`)
    // state their moves/drop on the moved-in variables instead of a `(temporary)` column.
    if is_drawn_tuple_scrutinee(tcx, expr) {
        return false;
    }
    // A call/struct/array/macro element nested inside a drawn tuple scrutinee
    // (`pair()` in `match (z, ((pair(), 0), 0))`) DOES get a `(temporary)` column
    // (its remainder is dropped with the enclosing tuple), while a moved user
    // variable (`z`, `ExprKind::Path`) or a constructor wrapping moved user
    // variable(s) (`Some(b)` in `match (Some(b), n)`) does NOT.
    let is_ctor_wrapping_moved_var = matches!(
        expr.kind,
        ExprKind::Call(callee, _)
            if matches!(
                callee.kind,
                ExprKind::Path(QPath::Resolved(_, p))
                    if matches!(p.res, Res::Def(DefKind::Ctor(..), _))
            )
    ) && tuple_contains_moved_var(tcx, expr);
    if !is_ctor_wrapping_moved_var
        && (expr.span.from_expansion()
            || matches!(
                expr.kind,
                ExprKind::Call(..) | ExprKind::MethodCall(..) | ExprKind::Struct(..) | ExprKind::Array(..)
            ))
        && inside_drawn_tuple_scrutinee(tcx, expr)
    {
        return true;
    }
    // A `match` or `if let` scrutinee gets a `(temporary)` column when it drops
    // on any non-unwind path (including an early exit like `Err(_) => break`),
    // OR when a multi-line `if let` pattern can reject a nested droppable
    // payload (`if let Some(Ok((t, n))) = nested()`, `pat_rejects_drop`).
    let (is_scrut, one_line_branch, rejects_drop) = scrutinee_branch_info(tcx, expr);
    if is_scrut {
        return has_non_unwind_drop || (!one_line_branch && rejects_drop);
    }
    if !has_normal_drop {
        return false;
    }
    let typeck = tcx.typeck(expr.hir_id.owner);
    let is_me = |e: &Expr<'_>| e.hir_id == expr.hir_id;
    let from_exp = expr.span.from_expansion();
    match tcx.parent_hir_node(expr.hir_id) {
        hir::Node::Stmt(s) => {
            matches!(s.kind, StmtKind::Semi(e) | StmtKind::Expr(e) if is_me(e))
        }
        hir::Node::LetStmt(l) => l.init.is_some_and(is_me),
        hir::Node::Expr(p) => {
            // A macro-expanded temporary inside another macro expansion (e.g.
            // `vec![2, 3, 4]` inside `assert_eq!(v2, vec![2, 3, 4])`) is stated
            // on the enclosing statement's column, not given its own column.
            if from_exp && p.span.from_expansion() {
                return false;
            }
            match p.kind {
                ExprKind::Assign(_, rhs, _) if is_me(rhs) => true,
                ExprKind::MethodCall(_, rcvr, _, _) if is_me(rcvr) => {
                    typeck.expr_ty_adjusted(rcvr).is_ref()
                }
                ExprKind::AddrOf(..) => true,
                ExprKind::Index(base, _, _) if is_me(base) => true,
                ExprKind::Field(base, _) if is_me(base) => true,
                ExprKind::Binary(op, l, r) if is_me(l) || is_me(r) => op.node.is_comparison(),
                ExprKind::Call(callee, _) if is_me(callee) => true,
                ExprKind::Struct(_, _, hir::StructTailExpr::Base(b)) if is_me(b) => true,
                ExprKind::DropTemps(inner) if is_me(inner) => {
                    expr_is_drawn_temp(tcx, p.hir_id, has_non_unwind_drop, has_normal_drop)
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// Refuse the small set of language constructs RustViz explicitly declines to
/// visualize (user-defined `macro_rules!` using a local variable, unsupported
/// multi-place or-patterns, and match guards / `if let` chains that reassign an
/// outer reference variable in unsupported positions).
/// Each refusal goes through `crate::refuse`, which words it as a known
/// limitation, not as a crash (walkthrough item 7).
pub fn check_unsupported<'tcx>(tcx: TyCtxt<'tcx>, hir_body: &'tcx hir::Body<'tcx>) {
    use rustc_span::hygiene::{ExpnKind, MacroKind};

    fn first_user_local_use<'tcx>(tcx: TyCtxt<'tcx>, expr: &'tcx Expr<'tcx>) -> Option<(usize, String)> {
        struct Finder<'tcx> {
            tcx: TyCtxt<'tcx>,
            found: Option<(usize, String)>,
        }
        impl<'tcx> Visitor<'tcx> for Finder<'tcx> {
            fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) {
                if self.found.is_some() || matches!(e.kind, ExprKind::Closure(..)) {
                    return;
                }
                // Stop when descending into a non-local macro (e.g. `println!`,
                // `format_args!`, `vec!`): a user macro that merely forwards
                // its argument to a std macro is supported (`user_macro_forwards`).
                if e.span.from_expansion() {
                    let d = e.span.ctxt().outer_expn_data();
                    let is_local_bang = matches!(d.kind, ExpnKind::Macro(MacroKind::Bang, _))
                        && d.macro_def_id.is_some_and(|id| id.is_local());
                    if !is_local_bang {
                        return;
                    }
                }
                if !e.span.from_expansion() {
                    if let ExprKind::Path(QPath::Resolved(_, p)) = e.kind {
                        if let Res::Local(id) = p.res {
                            let line = span_to_line(&e.span, &self.tcx);
                            let name = self.tcx.hir_name(id).to_string();
                            self.found = Some((line, name));
                            return;
                        }
                    }
                }
                intravisit::walk_expr(self, e);
            }
        }
        let mut f = Finder { tcx, found: None };
        f.visit_expr(expr);
        f.found
    }

    fn user_macro_name(span: rustc_span::Span) -> Option<String> {
        let mut s = span;
        while s.from_expansion() {
            let d = s.ctxt().outer_expn_data();
            if matches!(d.kind, ExpnKind::Macro(MacroKind::Bang, _))
                && d.macro_def_id.is_some_and(|id| id.is_local())
            {
                if let ExpnKind::Macro(MacroKind::Bang, sym) = d.kind {
                    return Some(format!("{}!", sym.as_str()));
                }
            }
            s = d.call_site;
        }
        None
    }

    /// Check `PatKind::Or` bindings in a `match` / `if let` arm.
    fn check_or_arm<'tcx>(tcx: TyCtxt<'tcx>, pat: &'tcx Pat<'tcx>) {
        if let PatKind::Or(alts) = pat.kind {
            let typeck = tcx.typeck(pat.hir_id.owner);
            // Collect `(binding_name, hir_id, tuple_index_path)` for each alternative.
            fn collect_paths(pat: &Pat<'_>, path: &mut Vec<usize>, out: &mut Vec<(String, HirId, Vec<usize>)>) {
                match pat.kind {
                    PatKind::Binding(_, id, ident, sub) => {
                        out.push((ident.as_str().to_owned(), id, path.clone()));
                        if let Some(sub) = sub {
                            collect_paths(sub, path, out);
                        }
                    }
                    PatKind::Tuple(ps, _) | PatKind::TupleStruct(_, ps, _) => {
                        for (i, p) in ps.iter().enumerate() {
                            path.push(i);
                            collect_paths(p, path, out);
                            path.pop();
                        }
                    }
                    PatKind::Struct(_, fs, _) => {
                        for (i, f) in fs.iter().enumerate() {
                            path.push(i);
                            collect_paths(f.pat, path, out);
                            path.pop();
                        }
                    }
                    PatKind::Ref(sub, _, _) => collect_paths(sub, path, out),
                    _ => {}
                }
            }
            let mut per_alt: Vec<Vec<(String, HirId, Vec<usize>)>> = Vec::new();
            for alt in alts {
                let mut v = Vec::new();
                collect_paths(alt, &mut Vec::new(), &mut v);
                per_alt.push(v);
            }
            if let Some(first) = per_alt.first() {
                for (name, id, path0) in first {
                    let differs = per_alt[1..].iter().any(|alt| {
                        alt.iter().any(|(n, _, p)| n == name && p != path0)
                    });
                    if !differs {
                        continue;
                    }
                    let ty = typeck.node_type(*id);
                    // (#2027: a tuple of reference variables, `match (a, b)
                    // { (Some(x), None) | (None, Some(x)) => … }`, is drawn:
                    // x's loans come from MIR, as for `match (&a, &b)`.)
                    // Moving a `&mut` reference out of different places:
                    let by_val = matches!(
                        typeck.pat_binding_modes().get(*id).map(|m| m.0),
                        Some(hir::ByRef::No)
                    );
                    if by_val && matches!(ty.kind(), TyKind::Ref(_, _, Mutability::Mut)) {
                        crate::refuse(format!("or-patterns that bind the mutable reference `{name}` from different places in the value being matched aren't supported yet"));
                    }
                }
            }
        }
    }

    /// Check `let (p, (x, _) | (_, x)) = (s, u);`: nested or-pattern on a tuple/struct
    /// literal element moving a non-Copy variable into a temporary.
    fn check_let_or<'tcx>(tcx: TyCtxt<'tcx>, pat: &'tcx Pat<'tcx>, init: &'tcx Expr<'tcx>) {
        if let (PatKind::Tuple(ps, _), ExprKind::Tup(es)) = (pat.kind, init.kind) {
            for (p, e) in ps.iter().zip(es.iter()) {
                if let PatKind::Or(alts) = p.kind {
                    if let ExprKind::Path(QPath::Resolved(_, qp)) = e.kind {
                        if let Res::Local(src_id) = qp.res {
                            let typeck = tcx.typeck(e.hir_id.owner);
                            let env = typing_env(tcx, e.hir_id.owner);
                            let src_ty = tcx.erase_and_anonymize_regions(typeck.expr_ty(e));
                            if !tcx.type_is_copy_modulo_regions(env, src_ty) {
                                let src_name = tcx.hir_name(src_id).to_string();
                                let mut bind_name = None;
                                if let Some(first) = alts.first() {
                                    first.walk_always(|sub| {
                                        if bind_name.is_none() {
                                            if let PatKind::Binding(_, id, ident, _) = sub.kind {
                                                if matches!(
                                                    typeck.pat_binding_modes().get(id).map(|m| m.0),
                                                    Some(hir::ByRef::No)
                                                ) {
                                                    bind_name = Some(ident.as_str().to_owned());
                                                }
                                            }
                                        }
                                    });
                                }
                                if let Some(name) = bind_name {
                                    crate::refuse(format!("or-patterns that bind `{name}` from different parts of `{src_name}`, which the tuple or struct being matched moves into a temporary aren't supported yet"));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    struct Checker<'tcx> {
        tcx: TyCtxt<'tcx>,
        loop_depth: usize,
    }

    impl<'tcx> Checker<'tcx> {
        fn check_cond_ref_assigns(&self, expr: &'tcx Expr<'tcx>, kind: &'static str, scope_label: &'static str) {
            struct AssignFinder<'tcx> {
                tcx: TyCtxt<'tcx>,
                in_loop: bool,
                kind: &'static str,
                scope_label: &'static str,
                local_decls: HashSet<HirId>,
            }
            impl<'tcx> Visitor<'tcx> for AssignFinder<'tcx> {
                fn visit_pat(&mut self, pat: &'tcx Pat<'tcx>) {
                    if let PatKind::Binding(_, id, _, sub) = pat.kind {
                        self.local_decls.insert(id);
                        if let Some(sub) = sub {
                            self.visit_pat(sub);
                        }
                        return;
                    }
                    intravisit::walk_pat(self, pat);
                }
                fn visit_expr(&mut self, e: &'tcx Expr<'tcx>) {
                    if matches!(e.kind, ExprKind::Closure(..)) {
                        return;
                    }
                    if let ExprKind::Assign(lhs, _, _) = e.kind {
                        if let ExprKind::Path(QPath::Resolved(_, p)) = lhs.kind {
                            if let Res::Local(id) = p.res {
                                if !self.local_decls.contains(&id) {
                                    let typeck = self.tcx.typeck(e.hir_id.owner);
                                    // (A new reference copied from another one, `r = q`,
                                    // is drawn since fubatch2 (#1068): the lane on the
                                    // path past the failed test names every referent the
                                    // paths that meet there bring. Inside a loop, where
                                    // the loans come back round to the test, where they
                                    // end isn't worked out: still refused via `crate::refuse`.)
                                    if self.in_loop && typeck.expr_ty(lhs).is_ref() {
                                        let name = self.tcx.hir_name(id).to_string();
                                        let line = span_to_line(&e.span, &self.tcx);
                                        crate::refuse(format!(
                                            "{} that assign a new reference to a variable declared outside the {} (`{}`, line {}) aren't supported yet",
                                            self.kind, self.scope_label, name, line
                                        ));
                                    }
                                }
                            }
                        }
                    }
                    intravisit::walk_expr(self, e);
                }
            }
            let mut f = AssignFinder {
                tcx: self.tcx,
                in_loop: self.loop_depth > 0,
                kind,
                scope_label,
                local_decls: HashSet::new(),
            };
            f.visit_expr(expr);
        }
    }

    impl<'tcx> Visitor<'tcx> for Checker<'tcx> {
        fn visit_stmt(&mut self, stmt: &'tcx Stmt<'tcx>) {
            if !crate::text_oracle::v2::enabled() && stmt.span.from_expansion() {
                let data = stmt.span.ctxt().outer_expn_data();
                if matches!(data.kind, ExpnKind::Macro(MacroKind::Bang, _))
                    && data.macro_def_id.is_some_and(|d| d.is_local())
                {
                    let init_expr = match stmt.kind {
                        StmtKind::Let(l) => l.init,
                        StmtKind::Expr(e) | StmtKind::Semi(e) => Some(e),
                        StmtKind::Item(_) => None,
                    };
                    if let Some(e) = init_expr {
                        if let Some((line, var)) = first_user_local_use(self.tcx, e) {
                            let name =
                                user_macro_name(stmt.span).unwrap_or_else(|| "a macro!".to_owned());
                            crate::refuse(format!(
                                "user-defined macros that use a variable (`{}`, line {}) aren't supported yet (the use inside `{}` isn't visualized)",
                                var, line, name
                            ));
                        }
                    }
                }
            }
            intravisit::walk_stmt(self, stmt);
        }

        fn visit_local(&mut self, local: &'tcx LetStmt<'tcx>) {
            if !local.span.from_expansion() {
                if let Some(init) = local.init {
                    check_let_or(self.tcx, local.pat, init);
                }
            }
            intravisit::walk_local(self, local);
        }

        fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
            if let ExprKind::Closure(closure) = expr.kind {
                // V2 draws a user macro's uses of a variable, but a closure or
                // `async` block the macro itself makes has no line of its own,
                // so what its body does with the variable would go unsaid.
                if let Some(name) = user_macro_name(expr.span).filter(|_| crate::text_oracle::v2::enabled()) {
                    let captured = self.tcx.upvars_mentioned(closure.def_id).into_iter().flatten()
                        .map(|(id, _)| *id).find(|id| !self.tcx.hir_span(*id).from_expansion());
                    if let Some(id) = captured {
                        crate::refuse(format!(
                            "a closure or `async` block made by a user-defined macro that uses a variable (`{}`, line {}) isn't supported yet (the use inside `{}` isn't visualized)",
                            self.tcx.hir_name(id), span_to_line(&expr.span.source_callsite(), &self.tcx), name
                        ));
                    }
                }
                return;
            }
            if !crate::text_oracle::v2::enabled() && expr.span.from_expansion() {
                let data = expr.span.ctxt().outer_expn_data();
                if matches!(data.kind, ExpnKind::Macro(MacroKind::Bang, _))
                    && data.macro_def_id.is_some_and(|d| d.is_local())
                {
                    if let Some((line, var)) = first_user_local_use(self.tcx, expr) {
                        let name = user_macro_name(expr.span).unwrap_or_else(|| "a macro!".to_owned());
                        crate::refuse(format!(
                            "user-defined macros that use a variable (`{}`, line {}) aren't supported yet (the use inside `{}` isn't visualized)",
                            var, line, name
                        ));
                    }
                }
            }
            match expr.kind {
                ExprKind::Loop(..) => {
                    self.loop_depth += 1;
                    intravisit::walk_expr(self, expr);
                    self.loop_depth -= 1;
                    return;
                }
                ExprKind::Match(_, arms, hir::MatchSource::Normal) if !expr.span.from_expansion() => {
                    for arm in arms {
                        check_or_arm(self.tcx, arm.pat);
                        if let Some(g) = arm.guard {
                            self.check_cond_ref_assigns(g, "match guards", "guard");
                        }
                    }
                }
                ExprKind::If(cond, ..) if !expr.span.from_expansion() && is_let_chain_expr(cond) => {
                    self.check_cond_ref_assigns(cond, "`if let` chains", "condition");
                }
                _ => {}
            }
            intravisit::walk_expr(self, expr);
        }
    }

    let mut checker = Checker { tcx, loop_depth: 0 };
    checker.visit_expr(hir_body.value);
}

/// Whether the shown source has async code, whose inside V2 leaves out of
/// the figure (`facts::in_async`). Not counted: a fn the author hid or
/// asked RustViz to skip.
pub fn omits_async(tcx: TyCtxt<'_>, owners: &[LocalDefId], skip_lines: &HashSet<usize>, hidden: &HashSet<usize>) -> bool {
    owners.iter().any(|&d| {
        let line = |id: DefId| span_to_line(&tcx.def_span(id), &tcx);
        crate::facts::in_async(tcx, d)
            && !hidden.contains(&line(d.to_def_id()))
            && !skip_lines.contains(&line(tcx.typeck_root_def_id(d.to_def_id())))
    })
}

/// #135 (walkthrough item 8): RustViz doesn't draw the body of an `async fn`
/// or an `async` block; it runs when the future is polled. Where a variable
/// of a drawn body holds the future, that variable's first dot says so
/// (`approx_notes::collect`, `explained`). An async body that
/// binds variables (its parameters or its own `let`s) and that no such note
/// explains would leave the student's code with no marks and no word, an
/// empty figure when nothing else is drawn. Such a program is refused.
/// (A body nested in an async fn is the fn's: the fn's note covers it.)
pub fn check_async<'tcx>(
    tcx: TyCtxt<'tcx>,
    explained: &HashSet<DefId>,
    in_target: &dyn Fn(rustc_span::Span) -> bool,
    skip_lines: &HashSet<usize>,
) {
    use hir::{CoroutineDesugaring, CoroutineKind, CoroutineSource};
    // (The variables the student wrote: not the desugaring's, the
    // coroutine's `_task_context` or an async fn's parameters moved into
    // its body.)
    struct Binds(bool);
    impl<'tcx> Visitor<'tcx> for Binds {
        fn visit_pat(&mut self, p: &'tcx Pat<'tcx>) {
            if matches!(p.kind, PatKind::Binding(..)) && !p.span.from_expansion() { self.0 = true; }
            intravisit::walk_pat(self, p);
        }
    }
    for def in tcx.hir_body_owners() {
        let Some(CoroutineKind::Desugared(CoroutineDesugaring::Async, source)) = tcx.coroutine_kind(def) else { continue };
        let span = tcx.def_span(def);
        if span.from_expansion() || !in_target(span) {
            continue;
        }
        let root = tcx.typeck_root_def_id(def.to_def_id());
        let async_fn = (source == CoroutineSource::Fn).then(|| tcx.local_parent(def));
        // (A block inside an async fn: the fn decides.)
        if async_fn.is_none() && matches!(tcx.def_kind(root), DefKind::Fn | DefKind::AssocFn) && tcx.asyncness(root).is_async() {
            continue;
        }
        let owner = async_fn.map_or(def.to_def_id(), LocalDefId::to_def_id);
        if explained.contains(&owner) || skip_lines.contains(&span_to_line(&tcx.def_span(owner), &tcx)) {
            continue;
        }
        let mut binds = Binds(false);
        binds.visit_expr(tcx.hir_body_owned_by(def).value);
        for param in async_fn.map_or(&[][..], |f| tcx.hir_body_owned_by(f).params) {
            binds.visit_pat(param.pat);
        }
        if !binds.0 {
            continue;
        }
        match async_fn {
            Some(f) => crate::refuse(format!(
                "async functions aren't supported yet (RustViz doesn't draw the body of `{}`, which runs when the future it returns is polled)",
                tcx.item_name(f.to_def_id())
            )),
            None => crate::refuse(format!(
                "`async` blocks aren't supported yet (RustViz doesn't draw the body of the block at line {}, which runs when its future is polled)",
                span_to_line(&span, &tcx)
            )),
        }
    }
}
