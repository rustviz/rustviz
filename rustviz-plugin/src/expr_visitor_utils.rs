
use crate::row_space::RowOf;
use std::collections::HashMap;
use rustc_middle::ty::TyCtxt;
use rustc_span::Span;
use rustc_hir::{Expr, ExprKind, Path, def::Res, Pat, PatKind, QPath, HirId};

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
// Within a function, its closures included, the first column of a name
// keeps it (`s`); each further one has the next subscript (`s₂`, `s₃`, …),
// in the order they are written: no two columns have the same head.
// A subscript cannot be part of a Rust identifier. Each binding
// keeps its own number, including in disjoint arms or blocks.

/// A private-use character that a name can carry while the page is made:
/// invisible in the output, which drops it.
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
  /// A single written argument may enter a generated body via
  /// an outer parameter and a field with the very same identifier.
  pub(crate) forwarded: HashMap<HirId,HirId>,
}

/// Per-compilation cache of `BindingNames` tables keyed by body `LocalDefId`.
/// Owned by `RenderCtx` so compiler ids never outlive a compilation.
#[derive(Default)]
pub struct BindingNameCache {
  tables: std::cell::RefCell<HashMap<rustc_hir::def_id::LocalDefId, std::rc::Rc<BindingNames>>>,
}

impl BindingNameCache {
  /// The (cached) binding-name table of the fn body that `owner` owns.
  pub fn binding_names(&self, tcx: &TyCtxt, owner: rustc_hir::OwnerId) -> std::rc::Rc<BindingNames> {
    self.body_binding_names(tcx, owner.def_id)
  }

  pub(crate) fn body_binding_names(&self, tcx: &TyCtxt, owner: rustc_hir::def_id::LocalDefId) -> std::rc::Rc<BindingNames> {
    let owner = tcx.typeck_root_def_id(owner.to_def_id()).expect_local();
    if let Some(t) = self.tables.borrow().get(&owner).cloned() {
      return t;
    }
    let t = std::rc::Rc::new(collect_binding_names(tcx, owner));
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

/// `owner`: a function, not a closure in it (whose variables are in its table).
fn collect_binding_names(tcx: &TyCtxt, owner: rustc_hir::def_id::LocalDefId) -> BindingNames {
  use rustc_hir::intravisit::{self, Visitor};

  struct Binding {
    span: Span,
    hir_id: HirId,
    ident: String,
    // The body it is written in: the function's or a closure's.
    body: rustc_hir::def_id::LocalDefId,
  }
  struct Collector<'a, 'tcx> {
    tcx: &'a TyCtxt<'tcx>,
    body: rustc_hir::def_id::LocalDefId,
    out: Vec<Binding>,
  }
  impl<'v> Visitor<'v> for Collector<'_, '_> {
    // (Closure bodies are nested bodies, which the default visitor
    // doesn't enter.)
    fn visit_expr(&mut self, e: &'v rustc_hir::Expr<'v>) {
      let ExprKind::Closure(c) = e.kind else { return intravisit::walk_expr(self, e) };
      let body = self.tcx.hir_body(c.body);
      let outer = self.body;
      self.body = c.def_id;
      self.visit_body(body);
      self.body = outer;
    }
    fn visit_pat(&mut self, p: &'v Pat<'v>) {
      match p.kind {
        PatKind::Binding(_, hir_id, ident, sub) => {
          if crate::checker::written_identifier(*self.tcx,ident) {
            self.out.push(Binding { span: ident.span, hir_id, ident: ident.to_string(), body: self.body });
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
  let mut c = Collector { tcx, body: owner, out: Vec::new() };
  c.visit_body(body);
  c.out.sort_by_key(|b| (b.span.lo(), b.span.hi()));

  // Two introductions of one written argument are one name.
  // All other declarations have their own compiler identity. The
  // body-to-column table already gives each of them a separate column.
  let mut used=HashMap::<&str,Vec<&Binding>>::new();
  for binding in &c.out {
    let ident=binding.ident.as_str();
    let earlier=used.entry(ident).or_default();
    if let Some(first)=earlier.iter().find(|x|x.span==binding.span) {
      if first.body!=binding.body &&
          matches!(tcx.hir_parent_iter(first.hir_id).next(),Some((_,rustc_hir::Node::Param(_)))) {
        names.forwarded.insert(first.hir_id,binding.hir_id);
      }
      names.by_hir.insert(binding.hir_id,names.by_hir[&first.hir_id].clone());
      continue;
    }
    let label=numbered_name(ident,earlier.len()+1);
    names.by_hir.insert(binding.hir_id,label);
    earlier.push(binding);
  }
  names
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
