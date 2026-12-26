//! Shadowing is numbered across a function and its nested bodies.
//! Slots keep different identities even where two shadows have no
//! common live range. Forwarded async parameters share one binding.
use rustc_hir::{ExprKind, HirId, Pat, PatKind};
use rustc_middle::ty::TyCtxt;
use rustc_span::Span;
use std::collections::{HashMap, HashSet};

pub(crate) use rustviz_page::code::{display_text, SCOPE_MARK};

/// Print field and variant identifiers the same way as bindings. A
/// bare symbol has lost the edition information for reserved words.
/// Tuple fields can have no identifier span.
pub(super) fn definition(tcx:TyCtxt<'_>,id:rustc_hir::def_id::DefId,symbol:rustc_span::Symbol)->String {
    let span=tcx.def_ident_span(id).unwrap_or(rustc_span::DUMMY_SP);
    rustc_span::Ident::new(symbol,span).to_string()
}

pub(super) fn member(tcx:TyCtxt<'_>,field:&rustc_middle::ty::FieldDef)->String {
    definition(tcx,field.did,field.name)
}

/// The identifier a binding's column name (`s`, `s₂`, `s` + marks) was
/// written as.
pub fn written_name(name: &str) -> &str {
    split_numbered_name(name)
        .map_or(name, |(base, _)| base)
        .trim_end_matches(SCOPE_MARK)
}

/// Per-fn-body table built by `collect_binding_names`.
#[derive(Default)]
pub struct BindingNames {
    /// Introductions on a line marked with a real skip comment. All
    /// alternatives of a pattern and any later captures share these ids.
    pub(super) skipped: HashSet<HirId>,
    pub(super) marked_lets: HashSet<usize>,
    /// Name of each binding, by the binding pattern's `HirId` (what a
    /// path's `Res::Local` points to).
    pub by_hir: HashMap<HirId, String>,
    /// A single written argument may enter a generated body via
    /// an outer parameter and a field with the very same identifier.
    pub(crate) forwarded: HashMap<HirId, HirId>,
}

/// Per-compilation cache of `BindingNames` tables keyed by body `LocalDefId`.
/// Owned by the checker so compiler ids never outlive a compilation.
#[derive(Default)]
pub struct BindingNameCache {
    pub(super) skip_rows: HashSet<usize>,
    tables: std::cell::RefCell<HashMap<rustc_hir::def_id::LocalDefId, std::rc::Rc<BindingNames>>>,
}

impl BindingNameCache {
    /// The (cached) binding-name table of the fn body that `owner` owns.
    pub fn binding_names(
        &self,
        tcx: &TyCtxt,
        owner: rustc_hir::OwnerId,
    ) -> std::rc::Rc<BindingNames> {
        self.body_binding_names(tcx, owner.def_id)
    }

    pub(crate) fn body_binding_names(
        &self,
        tcx: &TyCtxt,
        owner: rustc_hir::def_id::LocalDefId,
    ) -> std::rc::Rc<BindingNames> {
        let owner = tcx.typeck_root_def_id(owner.to_def_id()).expect_local();
        if let Some(t) = self.tables.borrow().get(&owner).cloned() {
            return t;
        }
        let t = std::rc::Rc::new(collect_binding_names(tcx, owner, &self.skip_rows));
        self.tables.borrow_mut().insert(owner, t.clone());
        t
    }

    /// Name of the local variable bound by the binding
    /// pattern `hir_id`. Falls back to the identifier for a binding outside
    /// the table (e.g. one inside a closure body).
    pub fn binding_name(&self, tcx: &TyCtxt, hir_id: HirId) -> String {
        self.body_binding_names(tcx, tcx.hir_enclosing_body_owner(hir_id))
            .by_hir
            .get(&hir_id)
            .cloned()
            .unwrap_or_else(|| tcx.hir_name(hir_id).as_str().to_owned())
    }
}

pub use rustviz_words::numbered_name;

/// If `name` was made by `numbered_name` with `n >= 2`, the plain
/// identifier and `n`.
pub fn split_numbered_name(name: &str) -> Option<(&str, usize)> {
    const SUB: [char; 10] = ['₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉'];
    let base = name.trim_end_matches(|c| SUB.contains(&c));
    if base.len() == name.len() || base.is_empty() {
        return None;
    }
    let n: usize = name[base.len()..]
        .chars()
        .map(|c| char::from(b'0' + SUB.iter().position(|d| *d == c).unwrap() as u8))
        .collect::<String>()
        .parse()
        .ok()?;
    Some((base, n))
}

/// `owner`: a function, not a closure in it (whose variables are in its table).
fn collect_binding_names(
    tcx: &TyCtxt, owner: rustc_hir::def_id::LocalDefId, skip_rows: &HashSet<usize>,
) -> BindingNames {
    use super::RowOf;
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
        skip_rows: &'a HashSet<usize>,
        marked: HashMap<usize, (Span, Vec<HirId>)>,
    }
    impl<'v> Visitor<'v> for Collector<'_, '_> {
        // (Closure bodies are nested bodies, which the default visitor
        // doesn't enter.)
        fn visit_expr(&mut self, e: &'v rustc_hir::Expr<'v>) {
            let ExprKind::Closure(c) = e.kind else {
                return intravisit::walk_expr(self, e);
            };
            let body = self.tcx.hir_body(c.body);
            let outer = self.body;
            self.body = c.def_id;
            self.visit_body(body);
            self.body = outer;
        }
        fn visit_local(&mut self, l: &'v rustc_hir::LetStmt<'v>) {
            // The directive names the last written let starting on
            // its line. It can share that line with the fn or a sibling.
            if !self.skip_rows.is_empty() && !l.span.from_expansion() {
                let row = self.tcx.row_of(l.span).0;
                if self.skip_rows.contains(&row) &&
                    self.marked.get(&row).is_none_or(|(span, _)| span.lo() < l.span.lo())
                {
                    let mut ids = vec![];
                    l.pat.each_binding(|_, id, _, _| ids.push(id));
                    self.marked.insert(row, (l.span, ids));
                }
            }
            intravisit::walk_local(self, l);
        }
        fn visit_pat(&mut self, p: &'v Pat<'v>) {
            match p.kind {
                PatKind::Binding(_, hir_id, ident, sub) => {
                    if crate::checker::written_identifier(*self.tcx, ident) {
                        self.out.push(Binding {
                            span: ident.span,
                            hir_id,
                            ident: ident.to_string(),
                            body: self.body,
                        });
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
    let Some(body) = tcx.hir_maybe_body_owned_by(owner) else {
        return names;
    };
    let mut c = Collector {
        tcx,
        body: owner,
        out: Vec::new(),
        skip_rows,
        marked: HashMap::new(),
    };
    c.visit_body(body);
    for (row, (_, ids)) in c.marked {
        names.marked_lets.insert(row);
        names.skipped.extend(ids);
    }
    c.out.sort_by_key(|b| (b.span.lo(), b.span.hi()));

    // Two introductions of one written argument are one name.
    // All other declarations have their own compiler identity. The
    // body-to-column table already gives each of them a separate column.
    let mut used = HashMap::<&str, Vec<&Binding>>::new();
    for binding in &c.out {
        let ident = binding.ident.as_str();
        let earlier = used.entry(ident).or_default();
        if let Some(first) = earlier.iter().find(|x| x.span == binding.span) {
            if first.body != binding.body
                && matches!(
                    tcx.hir_parent_iter(first.hir_id).next(),
                    Some((_, rustc_hir::Node::Param(_)))
                )
            {
                names.forwarded.insert(first.hir_id, binding.hir_id);
            }
            names
                .by_hir
                .insert(binding.hir_id, names.by_hir[&first.hir_id].clone());
            continue;
        }
        let label = numbered_name(ident, earlier.len() + 1);
        names.by_hir.insert(binding.hir_id, label);
        earlier.push(binding);
    }
    names
}
