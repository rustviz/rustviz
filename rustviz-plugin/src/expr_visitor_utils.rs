
use crate::row_space::RowOf;
use std::collections::HashMap;
use rustc_hir::Mutability;
use crate::svg_generator::data::{ShadowNote, RcCall, RcKind};
use rustc_middle::ty::{Ty, TyCtxt, TypeckResults};
use rustc_middle::ty::adjustment::{Adjust, AutoBorrow, DerefAdjustKind};
use rustc_span::Span;
use rustc_hir::{Expr, ExprKind, Path, def::{CtorOf, DefKind, Res}, Pat, PatKind, QPath, HirId, UnOp};

/// True iff the path `raw` ends in the whole function `String::from`, not in
/// a longer name that merely starts with it (`String::from_utf8_lossy`,
/// `String::from_utf8`; #1631).
fn is_string_from(raw: &str) -> bool {
  raw == "String::from" || raw.ends_with("::String::from")
}

// Best-effort name extraction from a HIR id. Originally implemented by
// pretty-printing the node and grepping for backticked tokens; that pretty
// printer (`Map::node_to_string`) was removed in rustc 1.85, so we now walk
// the node directly.
pub fn hirid_to_var_name(id: HirId, tcx: &TyCtxt) -> Option<String> {
  fn name_of_path(p: &Path<'_>) -> String {
    // A leading `::` is the path-root segment `{{root}}`: not a name.
    let segs: Vec<String> = p.segments.iter().map(|s| s.ident.as_str().to_owned()).filter(|s| s != "{{root}}").collect();
    segs.join("::")
  }
  // For `T::method`, recover the qself's type name so the returned string
  // covers the same source range that the path's span does (e.g. "String::from"
  // rather than just "from").
  fn name_of_ty(ty: &rustc_hir::Ty<'_>) -> Option<String> {
    match ty.kind {
      rustc_hir::TyKind::Path(QPath::Resolved(_, path)) => Some(name_of_path(path)),
      rustc_hir::TyKind::Path(QPath::TypeRelative(_, segment)) => Some(segment.ident.as_str().to_owned()),
      _ => None,
    }
  }
  let raw = match tcx.hir_node(id) {
    rustc_hir::Node::Expr(e) => match e.kind {
      ExprKind::Path(QPath::Resolved(_, path)) => name_of_path(path),
      ExprKind::Path(QPath::TypeRelative(qself, segment)) => {
        match name_of_ty(qself) {
          Some(qname) => format!("{}::{}", qname, segment.ident.as_str()),
          None => segment.ident.as_str().to_owned(),
        }
      }
      _ => return None,
    },
    n => n.ident().map(|i| i.as_str().to_owned())?,
  };
  // Preserve the historical normalization for std::string::String::from only:
  // never strip module qualifiers from a user-defined `other::String::from` (#1781).
  let is_std_string_from = is_string_from(&raw) && matches!(tcx.hir_node(id), rustc_hir::Node::Expr(e) if match e.kind {
    ExprKind::Path(QPath::TypeRelative(qself, segment)) if segment.ident.as_str() == "from" => {
      matches!(qself.kind, rustc_hir::TyKind::Path(QPath::Resolved(_, path))
        if path.res.opt_def_id().is_some_and(|did| tcx.is_diagnostic_item(rustc_span::sym::String, did)))
    }
    ExprKind::Path(QPath::Resolved(_, path)) => {
      path.res.opt_def_id().is_some_and(|did| !did.is_local())
    }
    _ => false,
  });
  if is_std_string_from {
    Some(String::from("String::from"))
  } else {
    Some(raw)
  }
}

// BINDING NAMES
//
// Every local binding (`let s`, a parameter, a pattern binding in a
// `match` arm or `if let`, a `for` loop variable) is its own variable,
// even when it reuses a name: `let s = …; let s = …;` declares two
// variables, and the second shadows the first. RAPs (and so timeline
// columns) are keyed by name, so each binding gets a name of its own
// here, and every place that registers or looks up a variable goes
// through `binding_name` / `path_name` instead of the bare identifier.
//
// Within a fn body, a binding keeps the plain name (`s`) unless it
// shadows: if k variables of the same name are still in scope where it's
// declared, it is `s` with the subscript k+1 (`s₂`, `s₃`, …). Bindings
// that shadow the same number of variables share a column: they are
// never in scope together (sibling blocks, different arms of a `match`,
// the two blocks of an `if`, the two `if let`s of an `else if let`
// chain), so at most one of them exists at a time, unless they are
// different kinds of value (see `ColumnKind` below, e.g. `(ref x, _) =>
// …` in one `match` and `Ok(x) => …` in a later one, #598). Then the
// later one gets a column of its own, under a name with `SCOPE_MARK`s
// appended: it shadows nothing, so it is labelled `x` like the first,
// and the marks are removed from the output (`display_text`); its
// header says it is a different variable. Neither a subscript nor the
// mark can be part of a Rust identifier, so these names never clash
// with a real variable. (#173)

/// Appended to the name of a column for a variable of the same name as
/// another in a separate scope, which can't share its column (#598).
/// A private-use character: invisible in the output, which drops it.
pub const SCOPE_MARK: char = '\u{E000}';

/// `s` with the `SCOPE_MARK`s (see above) removed: what is shown.
pub fn display_text(s: &str) -> String {
  s.replace(SCOPE_MARK, "")
}

/// The identifier a binding's column name (`s`, `s₂`, `s` + marks) was
/// written as.
pub fn written_name(name: &str) -> &str {
  split_numbered_name(name).map_or(name, |(base, _)| base).trim_end_matches(SCOPE_MARK)
}

/// Per-fn-body table built by `collect_binding_names`.
#[derive(Default)]
pub struct BindingNames {
  /// Name of each binding, by the binding pattern's `HirId` (what a
  /// path's `Res::Local` points to).
  pub by_hir: HashMap<HirId, String>,
  /// MIR consumers enter through the compiler local. HIR ids above are
  /// used only at the compiler's binding-to-local bridge and by HIR visitors.
  by_local: std::cell::RefCell<std::collections::BTreeMap<rustc_middle::mir::Local, (HirId, String)>>,
  /// For each numbered column name (`s₂`, `s₃`, …): what to say about it
  /// in the column header's hover text (see `ShadowNote`).
  pub notes: HashMap<String, ShadowNote>,
}

impl BindingNames {
  pub(crate) fn local(&self, tcx: TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, local: rustc_middle::mir::Local) -> Option<(HirId, String)> {
    if let Some(binding) = self.by_local.borrow().get(&local) { return Some(binding.clone()); }
    let root = body.local_decls[local].source_info.scope.lint_root(&body.source_scopes)?;
    let pat = match tcx.hir_node(root) {
      rustc_hir::Node::Pat(p) => p,
      rustc_hir::Node::Param(p) => p.pat,
      _ => return None,
    };
    let rustc_hir::PatKind::Binding(_, id, ..) = pat.kind else { return None };
    let binding = (id, self.by_hir.get(&id)?.clone());
    self.by_local.borrow_mut().insert(local, binding.clone());
    Some(binding)
  }
}

/// Per-compilation cache of `BindingNames` tables keyed by body `LocalDefId`.
/// Owned by `RenderCtx` so compiler ids never outlive a compilation.
#[derive(Default)]
pub struct BindingNameCache {
  tables: std::cell::RefCell<HashMap<rustc_hir::def_id::LocalDefId, std::rc::Rc<BindingNames>>>,
}

impl BindingNameCache {
  #[cfg(test)]
  pub fn new() -> Self {
    Self::default()
  }

  /// The (cached) binding-name table of the fn body that `owner` owns.
  pub fn binding_names(&self, tcx: &TyCtxt, owner: rustc_hir::OwnerId) -> std::rc::Rc<BindingNames> {
    self.body_binding_names(tcx, owner.def_id)
  }

  pub(crate) fn body_binding_names(&self, tcx: &TyCtxt, owner: rustc_hir::def_id::LocalDefId) -> std::rc::Rc<BindingNames> {
    if let Some(t) = self.tables.borrow().get(&owner).cloned() {
      return t;
    }
    let t = std::rc::Rc::new(collect_binding_names(tcx, owner, self));
    self.tables.borrow_mut().insert(owner, t.clone());
    t
  }

  /// Name (and `raps` key) of the local variable bound by the binding
  /// pattern `hir_id`. Falls back to the identifier for a binding outside
  /// the table (e.g. one inside a closure body).
  pub fn binding_name(&self, tcx: &TyCtxt, hir_id: HirId) -> String {
    self.body_binding_names(tcx, tcx.hir_enclosing_body_owner(hir_id))
      .by_hir
      .get(&hir_id)
      .cloned()
      .unwrap_or_else(|| tcx.hir_name(hir_id).as_str().to_owned())
  }

  /// Name to look up for the path `p`: the variable it refers to if it
  /// names a local, its first segment otherwise.
  pub fn path_name(&self, p: &Path, tcx: &TyCtxt) -> String {
    match p.res {
      Res::Local(hir_id) => self.binding_name(tcx, hir_id),
      // A `static`'s column is named by its path (#690): `X`, or `a::X`
      // for one in module `a`, so two statics called X in different
      // modules get different columns.
      Res::Def(rustc_hir::def::DefKind::Static { .. }, def_id) => tcx.def_path_str(def_id),
      _ => tcx.hir_name(p.segments[0].hir_id).as_str().to_owned(),
    }
  }
}

/// `x`, `x₂`, `x₃`, …: the display name of the `n`th (1-based) variable
/// called `ident` in a fn body.
pub fn numbered_name(ident: &str, n: usize) -> String {
  if n <= 1 {
    return ident.to_owned();
  }
  const SUB: [char; 10] = ['₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉'];
  let digits: String = n.to_string().chars().map(|d| SUB[d.to_digit(10).unwrap() as usize]).collect();
  format!("{}{}", ident, digits)
}

/// If `name` was made by `numbered_name` with `n >= 2`, the plain
/// identifier and `n`.
pub fn split_numbered_name(name: &str) -> Option<(&str, usize)> {
  const SUB: [char; 10] = ['₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉'];
  let base = name.trim_end_matches(|c| SUB.contains(&c));
  if base.len() == name.len() || base.is_empty() {
    return None;
  }
  let n: usize = name[base.len()..].chars()
    .map(|c| char::from(b'0' + SUB.iter().position(|d| *d == c).unwrap() as u8))
    .collect::<String>().parse().ok()?;
  Some((base, n))
}

/// The source range in which the binding pattern `pat` is in scope
/// (from just after the point it's declared to the end of the block,
/// arm, or `if` body it belongs to), as byte offsets; `None` if the
/// binding isn't of a shape handled here. `body_span` is the fn body,
/// the scope of a parameter.
fn binding_scope(tcx: &TyCtxt, pat: HirId, body_span: Span) -> Option<(u32, u32)> {
  use rustc_hir::Node;
  let mut let_expr: Option<Span> = None;
  for (id, node) in tcx.hir_parent_iter(pat) {
    match (node, let_expr) {
      (Node::Pat(_) | Node::PatField(_), None) => {}
      (Node::Param(_), None) => return Some((body_span.lo().0, body_span.hi().0)),
      // `let s = …;`: in scope after the statement, to the end of its block.
      (Node::LetStmt(l), None) => {
        // (The statement wrapping the `let` sits between it and the block.)
        return tcx.hir_parent_iter(id)
          .find_map(|(_, n)| match n {
            Node::Stmt(_) => None,
            Node::Block(b) => Some(Some((l.span.hi().0, b.span.hi().0))),
            _ => Some(None),
          })
          .flatten();
      }
      // (The arm's own span, not its body's: a bare macro call body
      // `Some(x) => println!("{x}"),` has a span inside the macro.)
      (Node::Arm(a), None) => return Some((a.pat.span.lo().0, a.span.hi().0)),
      (Node::Expr(e), None) if matches!(e.kind, ExprKind::Let(_)) => let_expr = Some(e.span),
      // `if let` / `while let` / a `let` guard: in scope after the
      // `let`, through the `if`'s then-branch (or the arm's body).
      (Node::Expr(e), Some(l)) => {
        if let ExprKind::If(_, then, _) = e.kind {
          return Some((l.hi().0, then.span.hi().0));
        }
      }
      (Node::Arm(a), Some(l)) => return Some((l.hi().0, a.span.hi().0)),
      (_, Some(_)) => {}
      _ => return None,
    }
  }
  None
}

fn collect_binding_names(tcx: &TyCtxt, owner: rustc_hir::def_id::LocalDefId, cache: &BindingNameCache) -> BindingNames {
  use rustc_hir::intravisit::{self, Visitor};

  struct Binding {
    span: Span,
    hir_id: HirId,
    ident: String,
    // What kind of column it needs (if the fn's typeck results have it).
    kind: Option<ColumnKind>,
    // Where the binding is in scope (`binding_scope`).
    scope: (u32, u32),
    // Declared `mut` (its binding mode, as the RAP's `is_mut` is).
    mutable: bool,
  }
  struct Collector<'a, 'tcx> {
    tcx: &'a TyCtxt<'tcx>,
    typeck: Option<&'tcx TypeckResults<'tcx>>,
    body_span: Span,
    out: Vec<Binding>,
  }
  impl<'v> Visitor<'v> for Collector<'_, '_> {
    // Closure bodies are nested bodies, which the default visitor
    // doesn't enter; the plugin doesn't draw their locals either.
    fn visit_pat(&mut self, p: &'v Pat<'v>) {
      match p.kind {
        PatKind::Binding(mode, hir_id, ident, sub) => {
          // Desugaring / macro locals (`iter` of a `for` loop, `val`
          // of `?`, `args` of `println!`) never get a column.
          // Lowered loop bindings can have a dummy identifier span while
          // the binding pattern carries rustc's desugaring provenance.
          let async_arg=crate::text_oracle::v2::enabled() &&
              p.span.is_desugaring(rustc_span::DesugaringKind::Async) &&
              matches!(self.tcx.hir_parent_iter(hir_id).next(),Some((_,rustc_hir::Node::Param(_)))) &&
              self.tcx.sess.source_map().span_to_snippet(p.span).ok()
                  .is_some_and(|s|s.split(|c:char|!c.is_alphanumeric() && c!='_').any(|x|x==ident.name.as_str()));
          if !ident.span.from_expansion() && !p.span.from_expansion() || async_arg {
            // A binding of a shape `binding_scope` doesn't know is
            // taken to stay in scope to the end of the fn.
            let scope = binding_scope(self.tcx, hir_id, self.body_span)
              .unwrap_or((ident.span.lo().0, self.body_span.hi().0));
            let kind = self.typeck.and_then(|t| t.node_type_opt(hir_id))
              .map(|ty| ColumnKind::of(*self.tcx, hir_id.owner, ty));
            self.out.push(Binding { span: ident.span, hir_id, ident: ident.to_string(), kind, scope, mutable: mode.1.is_mut() });
          }
          if let Some(sp) = sub {
            self.visit_pat(sp);
          }
        }
        // The alternatives of an or-pattern bind the same variables,
        // and every use resolves to the first alternative's binding.
        PatKind::Or(alts) => {
          if let Some(first) = alts.first() {
            self.visit_pat(first);
          }
        }
        _ => intravisit::walk_pat(self, p),
      }
    }
  }

  let mut names = BindingNames::default();
  let Some(body) = tcx.hir_maybe_body_owned_by(owner) else { return names };
  let typeck = tcx.has_typeck_results(owner).then(|| tcx.typeck(owner));
  let mut c = Collector { tcx, typeck, body_span: body.value.span, out: Vec::new() };
  c.visit_body(body);
  c.out.sort_by_key(|b| (b.span.lo(), b.span.hi()));

  // First pass: how many variables of the same name each binding
  // shadows (those still in scope where it's declared), which numbers
  // its column. Bindings that shadow the same number share a column.
  let n = c.out.len();
  let mut shadowed: Vec<Option<usize>> = vec![None; n];
  let mut depth = vec![0usize; n];
  for i in 0..n {
    let at = c.out[i].span.lo().0;
    let in_scope: Vec<usize> = (0..i)
      .filter(|&j| c.out[j].ident == c.out[i].ident && { let (lo, hi) = c.out[j].scope; lo <= at && at < hi })
      .collect();
    shadowed[i] = in_scope.last().copied();
    depth[i] = in_scope.len();
  }
  // Bindings sharing a column share one RAP, which the first of them
  // registers, so they must be the same kind of value: a reference `x`
  // and a later `String` `x` sharing one drew the `String` as a
  // reference, or panicked looking up its borrow (#598). Each kind of
  // the bindings of one name and depth gets a column of its own: the
  // first kind the plain (or numbered) name, the others that name with
  // one, two, … `SCOPE_MARK`s, shown the same.
  //
  // A binding inside the initializer of a `let` of the same name (`let
  // n = match o { Some(n) => n, .. };`) isn't in scope together with
  // it, but its last row is the row the `let`'s variable starts on: on
  // one column, the arm's `n` went out of scope where the outer `n` was
  // initialized, which then had no line (#1201). It gets a column of its
  // own, as a different kind would (shared by the other such bindings
  // of that `let`, which are in separate arms).
  let inside_init_of: Vec<Option<usize>> = (0..n).map(|i| {
    let at = c.out[i].span.lo().0;
    (0..i).rev().find(|&j| c.out[j].ident == c.out[i].ident && depth[j] == depth[i]
      && c.out[j].span.hi().0 <= at && at < c.out[j].scope.0)
  }).collect();
  // A column draws one place per row, so two distinct variables can
  // share one only if their scopes share no row: sibling blocks or arms
  // written on one line (`{ let b = …; } { let b = …; }`) each get a
  // column of their own, as a different kind would. Otherwise their
  // marks on that row merged into one dot that described both as one
  // variable (lfN, #41).
  let sm = tcx.sess.source_map();
  let rows = |b: &Binding| (sm.row_at(rustc_span::BytePos(b.scope.0.min(b.span.lo().0))).0,
    sm.row_at(rustc_span::BytePos(b.scope.1)).0);
  let mut kinds_seen: HashMap<(&str, usize), Vec<(&Option<ColumnKind>, Option<usize>)>> = HashMap::new();
  let mut members: HashMap<(&str, usize, usize), Vec<(usize, usize)>> = HashMap::new();
  // The captured binding precedes the closure's own shadows. Number all
  // locals once, in the same presentation table used for their HIR paths.
  let mut captured = HashMap::new();
  // The constructor captures the async function's argument and
  // rustc rebinds it inside the coroutine. This is one written name.
  let lowered_parameter=crate::text_oracle::v2::enabled() && matches!(tcx.coroutine_kind(owner),
    Some(rustc_hir::CoroutineKind::Desugared(rustc_hir::CoroutineDesugaring::Async,rustc_hir::CoroutineSource::Fn)));
  if tcx.is_closure_like(owner.to_def_id()) && !lowered_parameter {
    for cap in tcx.closure_captures(owner) {
      if cap.place.projections.is_empty() {
        let name = cache.binding_name(tcx, cap.get_root_variable());
        let (base, depth) = split_numbered_name(&name).unwrap_or((&name, 1));
        captured.insert(base.to_owned(), depth);
      }
    }
  }
  let mut col_names: Vec<String> = Vec::with_capacity(n);
  for i in 0..n {
    let ident = c.out[i].ident.as_str();
    let seen = kinds_seen.entry((ident, depth[i])).or_default();
    let key = (&c.out[i].kind, inside_init_of[i]);
    let (lo, hi) = rows(&c.out[i]);
    let apart = |k: usize| members.get(&(ident, depth[i], k)).is_none_or(|m| m.iter().all(|&(l, h)| h < lo || hi < l));
    let k = match (0..seen.len()).find(|&k| seen[k] == key && apart(k)) {
      Some(k) => k,
      None => { seen.push(key); seen.len() - 1 }
    };
    members.entry((ident, depth[i], k)).or_default().push((lo, hi));
    let marked = format!("{}{}", ident, SCOPE_MARK.to_string().repeat(k));
    col_names.push(numbered_name(&marked, captured.get(ident).copied().unwrap_or(0) + depth[i] + 1));
  }
  // Second pass: names and header notes.
  let line_of = |i: usize| tcx.row_of(c.out[i].span).0;
  // nfix1 (F2): a column whose declarations differ in mutability (`let
  // label` in one arm, `let mut label` in another) can't be called one
  // or the other in its header: its note names each declaration's.
  let mut declared: HashMap<&str, Vec<(usize, bool)>> = HashMap::new();
  for i in 0..n {
    declared.entry(col_names[i].as_str()).or_default().push((line_of(i), c.out[i].mutable));
  }
  for i in 0..n {
    let name = col_names[i].as_str();
    let Some(decls) = declared.get(name).filter(|d| d.iter().any(|&(_, m)| m != d[0].1)) else { continue };
    let note = names.notes.entry(name.to_owned())
      .or_insert_with(|| ShadowNote { shadows: shadowed[i].map(|j| col_names[j].clone()), lines: Vec::new(), apart_from: Vec::new(), mutability: Vec::new() });
    note.mutability = decls.clone();
  }
  for i in 0..n {
    let name = col_names[i].clone();
    let split = kinds_seen[&(c.out[i].ident.as_str(), depth[i])].len() > 1;
    if split_numbered_name(&name).is_some() || split {
      let note = names.notes.entry(name.clone())
        .or_insert_with(|| ShadowNote { shadows: shadowed[i].map(|j| col_names[j].clone()), lines: Vec::new(), apart_from: Vec::new(), mutability: Vec::new() });
      note.lines.push(line_of(i));
      // The same-named variables of the other columns.
      if split {
        for j in (0..n).filter(|&j| c.out[j].ident == c.out[i].ident && depth[j] == depth[i] && col_names[j] != name) {
          if !note.apart_from.contains(&line_of(j)) {
            note.apart_from.push(line_of(j));
          }
        }
        note.apart_from.sort();
      }
    }
    names.by_hir.insert(c.out[i].hir_id, name);
  }
  names
}

/// What kind of column a variable needs (#598): what its RAP is
/// registered as, so variables of the same name in separate scopes can
/// share a column only if this is the same.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ColumnKind {
  /// A reference (`&` or `&mut`), and whether it points to a value
  /// rather than a resource (`ref_pointee_is_copy`): its tooltips say
  /// "the borrowed value" or "the borrowed resource" (#484), so a
  /// `&i32` can't share a column with a `&Vec<i32>` (#917).
  Ref(Mutability, bool),
  /// A struct or tuple, which has a column per field: one per type.
  Fields(String),
  /// A `Copy` value.
  Copy,
  /// A non-`Copy` owner with nothing to drop (`ty_is_plain`): its
  /// tooltips say "value", not "resource" (#484), so it can't share a
  /// column with one that needs drop (#642).
  Plain,
  /// Any other owner.
  Owner,
}

impl ColumnKind {
  fn of<'tcx>(tcx: TyCtxt<'tcx>, owner: rustc_hir::OwnerId, ty: Ty<'tcx>) -> ColumnKind {
    use rustc_middle::ty::TyKind;
    if let Some(m) = ty.ref_mutability() {
      return ColumnKind::Ref(m, ref_pointee_is_copy(tcx, ty, owner));
    }
    let fields = match ty.kind() {
      TyKind::Adt(adt, _) => adt.is_struct() && !ty_is_special_owner(&ty) && adt.all_fields().next().is_some(),
      TyKind::Tuple(elems) => !elems.is_empty(),
      _ => false,
    };
    if fields {
      ColumnKind::Fields(without_closure_paths(tcx, ty, ty.to_string()))
    } else if tcx.type_is_copy_modulo_regions(typing_env(tcx, owner), tcx.erase_and_anonymize_regions(ty)) {
      ColumnKind::Copy
    } else if ty_is_plain(tcx, ty, owner) {
      ColumnKind::Plain
    } else {
      ColumnKind::Owner
    }
  }
}

pub fn static_of_path(p: &Path) -> Option<rustc_hir::def_id::DefId> {
  match p.res {
    Res::Def(rustc_hir::def::DefKind::Static { .. }, def_id) => Some(def_id),
    _ => None,
  }
}

/// Key of a Function RAP in a `raps` map. Functions live in their own
/// namespace, under a key no identifier can spell, so a variable named
/// like a function or method called in the same fn (`let len =
/// s.len();`, `let area = area(&rect);`) keeps its own RAP instead of
/// being merged with the function's (#232).
pub fn fn_key(name: &str) -> String {
  format!("fn {}", name)
}

/// Line (in the user's file) where `span` starts. Spans produced by a
/// macro expansion (`println!(..)`, `vec![..]`, ..) point into the
/// macro's definition — for std macros a line in libstd, which the
/// renderer then places far below the SVG. `source_callsite` maps
/// them back to the macro call the user wrote; plain spans are
/// returned unchanged.
pub fn span_to_line(span:&Span, tcx: &TyCtxt) -> usize{
  tcx.row_of(span.source_callsite()).0
}

/// Line (in the user's file) where `span` ends; see `span_to_line`.
pub fn span_end_line(span:&Span, tcx: &TyCtxt) -> usize{
  tcx.end_row_of(span.source_callsite()).0
}

// Render an ADT as a single owning column (like a primitive) rather
// than recursing into its struct fields when the type is defined
// outside the user's crate. RustViz is a teaching tool against a
// single-file crate — anything from `std`/`core`/`alloc` or a third-
// party dep (`String`, `Box`, `Rc`, `Arc`, `RefCell`, `Vec`,
// `HashMap`, ...) is by definition opaque from the user's
// perspective, so surfacing `r.ptr.pointer.pointer` or `r.alloc`
// columns just exposes implementation detail. Local structs the user
// defined (`Rectangle`, `Excerpt`, etc.) keep their per-field
// timeline columns, matching what #84 added.
//
// Escape hatch for "I want to expose a non-local struct's fields
// anyway" (e.g. a teaching example that wants to point at `Vec`'s
// `len` / `cap`) is tracked in #90.
pub fn ty_is_special_owner<'tcx>(t: &Ty<'tcx>) -> bool {
  if let Some(adt_def) = t.ty_adt_def() {
    return !adt_def.did().is_local();
  }
  false
}

/// Whether `pat` is irrefutable (matches every value of its type).
pub(crate) fn pat_is_irrefutable(pat: &Pat, typeck: &rustc_middle::ty::TypeckResults) -> bool {
  let is_struct = |qpath: &QPath| matches!(typeck.qpath_res(qpath, pat.hir_id),
    Res::Def(DefKind::Struct | DefKind::Ctor(CtorOf::Struct, _), _));
  match pat.kind {
    PatKind::Wild => true,
    PatKind::Binding(_, _, _, sub) => sub.is_none_or(|p| pat_is_irrefutable(p, typeck)),
    PatKind::Tuple(pats, _) => pats.iter().all(|p| pat_is_irrefutable(p, typeck)),
    PatKind::Box(p) | PatKind::Deref(p) | PatKind::Ref(p, ..) => pat_is_irrefutable(p, typeck),
    PatKind::Struct(ref qpath, fields, _) =>
      is_struct(qpath) && fields.iter().all(|f| pat_is_irrefutable(f.pat, typeck)),
    PatKind::TupleStruct(ref qpath, pats, _) =>
      is_struct(qpath) && pats.iter().all(|p| pat_is_irrefutable(p, typeck)),
    _ => false,
  }
}

/// Whether what a reference of type `ref_ty` points to is `Copy` or a plain
/// value needing no drop.
pub fn ref_pointee_is_copy<'tcx>(tcx: TyCtxt<'tcx>, ref_ty: Ty<'tcx>, owner: rustc_hir::OwnerId) -> bool {
  // This flag selects the noun for the referent, including unsized
  // referents and enums with a possibly empty payload.
  matches!(ref_ty.kind(), rustc_middle::ty::TyKind::Ref(_, inner, _)
    if !crate::facts::value_flow::always_needs_drop(tcx, *inner, typing_env(tcx, owner)))
}

/// Whether `ty` is a non-`Copy` owner with nothing to drop (worded as "value",
/// not "resource").
pub fn ty_is_plain<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, owner: rustc_hir::OwnerId) -> bool {
  let ty = tcx.erase_and_anonymize_regions(ty);
  !tcx.type_is_copy_modulo_regions(typing_env(tcx, owner), ty)
    && !needs_drop(tcx, ty, owner)
    && !ty.is_union()
    && !ty.is_closure()
    && !ty.ty_adt_def().map_or(false, |d| d.is_manually_drop())
    && !ty.is_ref()
}

/// How many references a method call's receiver or a call's argument
/// `e` goes through before rustc borrows it, if it's a local reference
/// variable r, possibly behind written `*`s: the built-in derefs of r
/// (written, then rustc's adjustments) that each deref a reference, and
/// the type of the place they reach. `r.len()` with `r: &&String`
/// derefs r twice and borrows the String `**r` (`str::len(&***r)`, the
/// third deref being `String`'s `Deref`): `(2, String)`; so does
/// `show_str(r)` with `show_str(s: &String)` (`show_str(&**r)`). Only
/// when the adjustments end in a borrow. None for anything else.
pub fn borrowed_deref_depth<'tcx>(e: &Expr<'tcx>, typeck: &TypeckResults<'tcx>) -> Option<(usize, Ty<'tcx>)> {
  let mut base = e;
  let mut written = 0;
  while let ExprKind::Unary(UnOp::Deref, inner) = base.kind {
    base = inner;
    written += 1;
  }
  if !matches!(base.kind, ExprKind::Path(QPath::Resolved(_, Path { res: Res::Local(_), .. }))) {
    return None;
  }
  let adjs = typeck.expr_adjustments(e);
  if !matches!(adjs.last().map(|a| &a.kind), Some(Adjust::Borrow(AutoBorrow::Ref(..)))) {
    return None;
  }
  let auto = adjs.iter().take_while(|a| matches!(a.kind, Adjust::Deref(DerefAdjustKind::Builtin))).count();
  let mut ty = typeck.expr_ty(base);
  let mut n = 0;
  while n < written + auto && ty.is_ref() {
    ty = ty.builtin_deref(true)?;
    n += 1;
  }
  Some((n, ty))
}

/// `borrowed_deref_depth` for a local `Box` (not a reference) that
/// rustc derefs through the Box(es) and then through a reference it
/// holds before borrowing: `k.push('!')` / `k.len()` / `(*k).push('!')`
/// with `k: Box<&mut String>` borrow `**k`, the String the reference
/// `*k` points to (#1282). `Some((derefs, borrowed place's type, whether
/// the reference just before it is a `&mut`))`, only when the borrowed
/// place sits directly behind a reference.
pub fn boxed_ref_deref_depth<'tcx>(e: &Expr<'tcx>, typeck: &TypeckResults<'tcx>) -> Option<(usize, Ty<'tcx>, bool)> {
  let mut base = e;
  let mut written = 0;
  while let ExprKind::Unary(UnOp::Deref, inner) = base.kind {
    base = inner;
    written += 1;
  }
  if !matches!(base.kind, ExprKind::Path(QPath::Resolved(_, Path { res: Res::Local(_), .. }))) {
    return None;
  }
  let mut ty = typeck.expr_ty(base);
  if !ty.is_box() {
    return None;
  }
  let adjs = typeck.expr_adjustments(e);
  if !matches!(adjs.last().map(|a| &a.kind), Some(Adjust::Borrow(AutoBorrow::Ref(..)))) {
    return None;
  }
  let auto = adjs.iter().take_while(|a| matches!(a.kind, Adjust::Deref(DerefAdjustKind::Builtin))).count();
  let mut n = 0;
  let mut last_ref: Option<bool> = None;
  while n < written + auto {
    if ty.is_box() {
      ty = ty.boxed_ty()?;
      last_ref = None;
    } else if let rustc_middle::ty::TyKind::Ref(_, t, m) = ty.kind() {
      last_ref = Some(m.is_mut());
      ty = *t;
    } else {
      return None;
    }
    n += 1;
  }
  let held_mut = last_ref?;
  (n >= 2).then_some((n, ty, held_mut))
}

/// `borrowed_deref_depth` for an element of a local array that holds a
/// reference, which rustc derefs through before borrowing:
/// `k[0].push('!')` / `takes(k[0])` with `k: [&mut String; 1]` borrow
/// `*k[0]`, the String the reference `k[0]` points to, not k (#1319).
/// Array indexing is built in, so only that element is borrowed through,
/// and k needn't be `mut`. `Some((the indexed element expression, derefs
/// past it, the borrowed place's type, whether the reference just before
/// it is a `&mut`))`. Not a `Vec` (its `IndexMut` borrows the Vec
/// itself) or a slice reached through a reference. Also a written
/// reborrow, `takes(&mut *k[0])`.
pub fn array_elem_ref_deref_depth<'tcx, 'a>(e: &'a Expr<'tcx>, typeck: &TypeckResults<'tcx>) -> Option<(&'a Expr<'tcx>, usize, Ty<'tcx>, bool)> {
  let (mut elem, written_borrow) = match e.kind {
    ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, _, operand) => (operand, true),
    _ => (e, false),
  };
  let mut written = 0;
  while let ExprKind::Unary(UnOp::Deref, inner) = elem.kind {
    elem = inner;
    written += 1;
  }
  let ExprKind::Index(coll, ..) = elem.kind else { return None };
  if typeck.is_method_call(elem)
    || !matches!(coll.kind, ExprKind::Path(QPath::Resolved(_, Path { res: Res::Local(_), .. })))
    || !matches!(typeck.expr_ty(coll).kind(), rustc_middle::ty::TyKind::Array(..))
  {
    return None;
  }
  let adjs = typeck.expr_adjustments(e);
  let auto = if written_borrow {
    0
  } else if matches!(adjs.last().map(|a| &a.kind), Some(Adjust::Borrow(AutoBorrow::Ref(..)))) {
    adjs.iter().take_while(|a| matches!(a.kind, Adjust::Deref(DerefAdjustKind::Builtin))).count()
  } else {
    return None;
  };
  let mut ty = typeck.expr_ty(elem);
  let mut n = 0;
  let mut last_ref = None;
  while n < written + auto {
    let rustc_middle::ty::TyKind::Ref(_, t, m) = ty.kind() else { return None };
    last_ref = Some(m.is_mut());
    ty = *t;
    n += 1;
  }
  Some((elem, n.checked_sub(1)?, ty, last_ref?))
}

/// True iff the method receiver `rcvr` hands the callee a reference to
/// the local reference variable r itself, not to what r points to:
/// `r.show()` autoref'd (`fn show(&self)` with Self = `&String`), or
/// `(&r).show()` / `(&mut r).bump()` written (#938). The receiver
/// counterpart of `ref_var_borrow`. Not `r.len()`, which derefs
/// through r and borrows `*r`.
pub fn ref_var_receiver_borrow(rcvr: &Expr, typeck: &TypeckResults) -> bool {
  let (inner, written) = match rcvr.kind {
    ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, _, inner) => (inner, 1),
    _ => (rcvr, 0),
  };
  let adjs = typeck.expr_adjustments(rcvr);
  matches!(inner.kind, ExprKind::Path(QPath::Resolved(_, Path { res: Res::Local(_), .. })))
    && typeck.expr_ty(inner).is_ref()
    && adjs.iter().filter(|a| matches!(a.kind, Adjust::Deref(_))).count() == written
    && matches!(adjs.last().map(|a| &a.kind), Some(Adjust::Borrow(AutoBorrow::Ref(..))))
}

/// True iff rustc auto-referenced the method receiver `rcvr` in place:
/// `s.len()` is `String::len(&s)`, `s.push_str(t)` is
/// `String::push_str(&mut s, t)`, `v.iter()` is `<[T]>::iter(&*v)`. The
/// receiver is a place that isn't itself a reference, and its
/// adjustments include an autoborrow (`Adjust::Borrow(AutoBorrow::Ref)`,
/// possibly after auto-derefs through `Box` / `Deref` impls).
///
/// Not an autoref (returns false):
/// - `r.len()` / `r.push_str(..)` with `r: &String` / `&mut String`:
///   rustc derefs and reborrows (`&*r`, `&mut *r`); no new borrow of a
///   place is created. The `&mut` case has its own reborrow note.
/// - `(&s).len()`: the `&` is written; the receiver is a reference.
/// - `(*r).len()`: the place is reached through an explicit `*`, so
///   the inserted `&` reborrows `*r` rather than borrowing a local.
pub fn is_method_autoref(rcvr: &Expr, typeck: &TypeckResults) -> bool {
  let ty = typeck.expr_ty(rcvr);
  if ty.is_ref() || ty.is_raw_ptr() {
    return false;
  }
  if let ExprKind::Unary(UnOp::Deref, _) = rcvr.kind {
    return false;
  }
  typeck.expr_adjustments(rcvr).iter().any(|a| matches!(a.kind, Adjust::Borrow(AutoBorrow::Ref(..))))
}

/// `a <op> b` where `<op>` is an overloaded operator whose trait method
/// takes its operands by value (`String + &str` calls
/// `<String as Add<&str>>::add(self, rhs)`). Returns the operator's
/// source text, which is used as the callee's name. Comparisons
/// (`==`, `<`, ...) take their operands by reference and built-in
/// operators on primitives aren't method calls; both return `None`.
pub fn overloaded_by_value_binop<'tcx>(expr: &Expr<'tcx>, tcx: &TyCtxt<'tcx>) -> Option<&'static str> {
  match expr.kind {
    ExprKind::Binary(op, ..)
      if op.node.is_by_value() && tcx.typeck(expr.hir_id.owner).is_method_call(expr) =>
        Some(op.node.as_str()),
    _ => None,
  }
}

/// `a == b`, `a < b`, … where the comparison is a call to a trait
/// method, i.e. the operands aren't primitives (`String`, `Vec`, a
/// struct with `#[derive(PartialEq)]`). Such a comparison is
/// `PartialEq::eq(&a, &b)` / `PartialOrd::lt(&a, &b)`: rustc inserts a
/// `&` on each operand (an autoref adjustment), so both are borrowed
/// for the call and neither is moved (#366). Returns the operator's
/// text and the operands written in the source (not inside a macro's
/// expansion), in source order. Built-in comparisons on primitives
/// (`i < n` on integers) aren't method calls and return `None`.
pub fn overloaded_comparison<'tcx>(
  expr: &'tcx Expr<'tcx>,
  tcx: &TyCtxt<'tcx>,
) -> Option<(&'static str, Vec<(usize, &'tcx Expr<'tcx>)>)> {
  let ExprKind::Binary(op, lhs, rhs) = expr.kind else { return None };
  if op.node.is_by_value() || !tcx.typeck(expr.hir_id.owner).is_method_call(expr) {
    return None;
  }
  let operands = [lhs, rhs].into_iter().enumerate().collect();
  Some((op.node.as_str(), operands))
}

/// Which `Rc` / `Arc` / `Weak` kind `ty` is, by std diagnostic item.
fn rc_kind_of_ty(tcx: &TyCtxt, ty: rustc_middle::ty::Ty) -> Option<RcKind> {
  use rustc_span::sym;
  let did = ty.ty_adt_def()?.did();
  if tcx.is_diagnostic_item(sym::Rc, did) { Some(RcKind::Rc) }
  else if tcx.is_diagnostic_item(sym::Arc, did) { Some(RcKind::Arc) }
  else if tcx.is_diagnostic_item(sym::RcWeak, did) { Some(RcKind::RcWeak) }
  else if tcx.is_diagnostic_item(sym::ArcWeak, did) { Some(RcKind::ArcWeak) }
  else { None }
}

/// Whether a resolved callee and its generic args (a MIR `Call` terminator's
/// `func` has both) is `<Rc<T> as Clone>::clone`, `<Arc<T> as Clone>::clone`,
/// `Rc::downgrade`, or `Arc::downgrade`.
pub fn rc_call_of_def<'tcx>(tcx: &TyCtxt<'tcx>, def_id: rustc_hir::def_id::DefId, args: rustc_middle::ty::GenericArgsRef<'tcx>) -> Option<RcCall> {
  if tcx.lang_items().clone_fn() == Some(def_id) {
    // The trait method `Clone::clone`; its `Self` is the first generic arg.
    let self_ty = args.types().next()?;
    return rc_kind_of_ty(tcx, self_ty).map(RcCall::Clone);
  }
  // An inherent method of `Rc` / `Arc`: the impl's self type says which.
  if tcx.item_name(def_id).as_str() == "downgrade" {
    let impl_id = tcx.opt_parent(def_id)?;
    if !matches!(tcx.def_kind(impl_id), rustc_hir::def::DefKind::Impl { .. }) { return None; }
    return rc_kind_of_ty(tcx, tcx.type_of(impl_id).skip_binder()).map(RcCall::Downgrade);
  }
  None
}

/// For an expression expanded from `vec![…]`, the elements the user
/// wrote: `vec![s, t]` (an array literal inside the expansion) gives
/// `[s, t]`, `vec![x; n]` (`from_elem(x, n)`) gives `[x]`. `None` for
/// anything else, including `vec![]`.
pub fn vec_macro_elems<'tcx>(tcx: TyCtxt<'tcx>, expr: &'tcx Expr<'tcx>) -> Option<&'tcx [Expr<'tcx>]> {
  let expansion = expr.span.ctxt().outer_expn();
  if !crate::facts::is_vec_expansion(tcx, expansion) {
    return None;
  }
  fn find<'tcx>(tcx: TyCtxt<'tcx>, e: &'tcx Expr<'tcx>, expansion: rustc_span::hygiene::ExpnId) -> Option<&'tcx [Expr<'tcx>]> {
    if e.span.ctxt().outer_expn() != expansion {
      return None;
    }
    match e.kind {
      ExprKind::Array(elems) => Some(elems),
      ExprKind::Call(f, args) => {
        let from_elem = matches!(f.kind, ExprKind::Path(QPath::Resolved(_, p))
          if p.res.opt_def_id().is_some_and(|id| tcx.is_diagnostic_item(rustc_span::Symbol::intern("vec_from_elem"), id)));
        if from_elem { args.get(..1) } else { args.iter().find_map(|arg| find(tcx, arg, expansion)) }
      }
      ExprKind::Block(b, _) => b.expr.and_then(|e| find(tcx, e, expansion)),
      ExprKind::AddrOf(_, _, inner) | ExprKind::Unary(_, inner) | ExprKind::DropTemps(inner) => find(tcx, inner, expansion),
      _ => None,
    }
  }
  find(tcx, expr, expansion)
}

/// The typing environment for judging types that occur in the body of
/// `owner` (an `expr.hir_id.owner` or `pat.hir_id.owner`).
pub fn typing_env<'tcx>(tcx: TyCtxt<'tcx>, owner: rustc_hir::OwnerId) -> rustc_middle::ty::TypingEnv<'tcx> {
  rustc_middle::ty::TypingEnv::post_analysis(tcx, owner)
}

/// Whether `ty` has drop glue, in the environment of `owner`: the one
/// place the plugin asks rustc `needs_drop`. The answer is the same on
/// every host: `portable::override_queries` gives std's platform lock
/// layer no drop glue, as on Linux and Windows, so `Mutex<i32>` needs no
/// drop on macOS either. Wording about what a column holds goes through
/// `expr_visitor::ty_is_plain`, which also treats closures by their
/// captures (#813, #822).
pub fn needs_drop<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, owner: rustc_hir::OwnerId) -> bool {
  needs_drop_in(tcx, ty, typing_env(tcx, owner))
}

/// `needs_drop` with an environment the caller already has (for example
/// `TypingEnv::fully_monomorphized()` for a type taken from a library
/// definition, or an `env` threaded through helpers that also ask
/// `is_copy`).
pub fn needs_drop_in<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, env: rustc_middle::ty::TypingEnv<'tcx>) -> bool {
  ty.needs_drop(tcx, env)
}

/// `printed`, rustc's rendering of `ty`, with each closure, coroutine or
/// async block type in it written as the student can find it in their
/// code, `closure at L36`: rustc prints `{closure@/path/to/src/main.rs:36:26:
/// 36:33}`, a filesystem path the student never wrote, which also differs
/// between checkouts. (Every printing mode prints it on its own the same
/// way it prints it inside `ty`.)
pub fn without_closure_paths<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, printed: String) -> String {
  use rustc_middle::ty::TyKind;
  let mut out = printed;
  for part in ty.walk().filter_map(|arg| arg.as_type()) {
    let (TyKind::Closure(did, _) | TyKind::Coroutine(did, _) | TyKind::CoroutineClosure(did, _)) = *part.kind() else { continue };
    if !did.is_local() { continue; }
    let line = tcx.row_of(tcx.def_span(did)).0;
    let forms = [part.to_string(), rustc_middle::ty::print::with_forced_trimmed_paths!(part.to_string()),
      rustc_middle::ty::print::with_no_trimmed_paths!(part.to_string())];
    for form in forms {
      let Some((what, _)) = form.strip_prefix('{').and_then(|f| f.split_once('@')) else { continue };
      out = out.replace(&form, &format!("{what} at L{line}"));
    }
  }
  out
}
