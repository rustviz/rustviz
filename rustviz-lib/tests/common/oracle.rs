//! rustc as ground truth for the state of a variable between two lines
//! (`derive_states`, used by `rv3_issues.rs`): a statement that uses the
//! variable is put right after the line, and rustc says whether it may.
//!
//! | probe after the line | rustc                | the variable                    |
//! |----------------------|----------------------|---------------------------------|
//! | `let _ = &mut x;`    | accepts it           | has its value, isn't borrowed   |
//! | `let _ = &x;`        | accepts it           | can be read                     |
//! | `let _ = &mut x;`    | E0502, E0505         | is borrowed immutably           |
//! | `let _ = &x;`        | E0502, E0503         | is borrowed mutably             |
//! | `let _ = &x;`        | E0382, E0381         | moved, or has no value yet      |
//!
//! "Accepts" ignores E0596 (`&mut` of a variable not declared `mut`):
//! rustc still reports a borrow conflict next to it, so a probe of a
//! non-`mut` variable tests the borrow all the same.
//!
//! **Where a probe goes.** Only after a statement that ends on line L,
//! where the next statement (or the block's `}`) starts on a later line,
//! found with `syn` (statement spans, not text guessing). The probe is a
//! new statement in the same block, so it changes no control flow and
//! takes nothing: `let _ = &mut x;` borrows for that statement only.
//! Never inside a closure (a use there would change what the closure
//! captures), a macro's arguments, or a block's tail expression.
//!
//! Probes are compiled in two batches per program (moves apart: rustc
//! reports one use of a moved value per move, so a missing E0382 is
//! re-checked with that probe alone) as an edition-2024 lib with the
//! pinned nightly (`rust-toolchain.toml`), like `tools/progen`. Every
//! compile is cached by the hash of its source and toolchain under
//! `$RV_ORACLE_CACHE` (default `<target>/tmp/rv-oracle-cache`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

use syn::spanned::Spanned;
use syn::visit::{self, Visit};

/// Borrow conflicts: the place is borrowed where the probe uses it.
const CONFLICT: &[&str] = &["E0499", "E0500", "E0501", "E0502", "E0503", "E0505", "E0506", "E0510", "E0524"];
/// The place has no value (moved, or not assigned yet).
const NO_VALUE: &[&str] = &["E0381", "E0382"];
/// Mutability of the binding, not a borrow: says nothing either way.
const IGNORED: &[&str] = &["E0596", "E0594"];
/// Recorded for a conflict whose loan is used later only by a probe.
const SELF_CONFLICT: &str = "self-conflict";
/// Recorded for a `&mut` probe rustc refuses for another reason than the
/// binding's mutability (behind a `&` reference, inside an `Rc`).
const BEHIND_REF: &str = "E0596-behind-ref";

// ─── Statement boundaries (syn) ─────────────────────────────────────

#[derive(Debug, Clone)]
struct Point {
    /// The last line of the statement the probe follows.
    line: u32,
    func: usize,
    in_loop: bool,
    /// The blocks the statement is in (indices into `Points::blocks`),
    /// outermost first.
    ancestors: Vec<usize>,
    else_arms: Vec<(u32, usize)>,
    /// The start of an `if`'s first block (`Points::entries` only).
    then: bool,
}

type SourcePos = (u32, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct ArmEntry {
    at: SourcePos,
    wrap_end: Option<SourcePos>,
}

#[derive(Debug, Clone)]
struct BlockSpan {
    open: u32,
    close: u32,
    func: usize,
    /// (first, last) line of each statement.
    stmts: Vec<(u32, u32)>,
}

#[derive(Default)]
struct Points {
    points: Vec<Point>,
    /// The start of each block whose first statement is on a later line than
    /// its `{`, as a point after the `{` line (`denials`).
    entries: Vec<Point>,
    /// Reviewed issue probes may name a local declared in this very block,
    /// even inside a closure or call argument. This prevents a probe from
    /// introducing a capture. The case supplies the MIR body name.
    pending_probes: BTreeSet<(u32, String)>,
    /// Where each explicit probe landed: (row, place) -> the enclosing
    /// function's name and whether the block sits inside a closure.
    probe_sites: BTreeMap<(u32, String), (String, bool)>,
    /// Per function: binding name -> how many patterns bind it.
    bindings: Vec<HashMap<String, u32>>,
    /// Per function: (first line, last line, the line after which a
    /// declaration starts the body, if its first statement starts on a
    /// later line than the `{`).
    spans: Vec<(u32, u32, Option<u32>)>,
    /// Opening brace of each function body (line, zero-based column).
    body_starts: Vec<Option<(u32, u32)>>,
    /// The function (index) each item level is in; None in a const,
    /// static or other non-fn item.
    stack: Vec<Option<usize>>,
    loops: u32,
    closures: u32,
    /// The source's lines.
    src: Vec<String>,
    blocks: Vec<BlockSpan>,
    block_stack: Vec<usize>,
    else_stack: Vec<(usize, SourcePos)>,
    else_entries: BTreeMap<SourcePos, (usize, bool, ArmEntry)>,
    first_stmt: Vec<Option<SourcePos>>,
    /// Per function: inserting lines could change its meaning or land
    /// in a comment (block comments, `line!()` / `column!()` /
    /// `file!()`, a name like the sentinels').
    unprobeable: Vec<bool>,
    /// Inside a call's or method call's arguments or receiver, an index,
    /// a compound assignment's right-hand side (a two-phase `&mut` may be
    /// reserved there), or a const context (array length, const generic
    /// argument): no points.
    no_points: u32,
    /// Every item name in the file (fns, consts, statics, types, enum
    /// variants, `use` names).
    items: HashSet<String>,
    /// Per function: its name (`main`, `Foo::bar` for a method).
    names: Vec<String>,
    /// The `impl` / `trait` blocks being visited: the method path prefix
    /// (`Foo`, `<D as Drop>`, `Trait`).
    impls: Vec<String>,
    /// The modules being visited.
    mods: Vec<String>,
}

fn line_of(s: proc_macro2::Span) -> (u32, u32) {
    (s.start().line as u32, s.end().line as u32)
}

impl Points {
    fn func(&self) -> Option<usize> {
        self.stack.last().copied().flatten()
    }
    fn enter_fn(&mut self, name: &syn::Ident, sig: proc_macro2::Span, body: Option<&syn::Block>) {
        self.bindings.push(HashMap::new());
        let mods: String = self.mods.iter().map(|m| format!("{m}::")).collect();
        self.names.push(match self.impls.last() {
            // A trait impl's method: `<a::D as Drop>::drop` (the module
            // path is inside the brackets).
            Some(p) if self.func().is_none() && p.starts_with('<') => format!("{p}::{name}"),
            // An inherent or a trait's default method; not a fn nested in a
            // method's body.
            Some(p) if self.func().is_none() => format!("{mods}{p}::{name}"),
            _ => format!("{mods}{name}"),
        });
        let open = body.and_then(|b| {
            let o = b.brace_token.span.open().start().line as u32;
            let first = b.stmts.first().map_or(b.brace_token.span.close().start().line as u32, |s| line_of(s.span()).0);
            // Declarations go before the first statement (after any
            // inner attribute such as `#![allow(..)]`).
            (first > o).then_some(first - 1)
        });
        let end = body.map_or(line_of(sig).1, |b| b.brace_token.span.close().start().line as u32);
        let text: String = self.src.iter().skip(line_of(sig).0 as usize - 1).take((end + 1 - line_of(sig).0) as usize)
            .map(|l| l.as_str()).collect::<Vec<_>>().join("\n");
        self.unprobeable.push(["/*", "*/", "__rv_"].iter().any(|t| text.contains(t)));
        self.spans.push((line_of(sig).0, end, open));
        self.body_starts.push(body.map(|b| {
            let pos = b.brace_token.span.open().start();
            (pos.line as u32, pos.column as u32)
        }));
        self.first_stmt.push(body.and_then(|b| b.stmts.first()).map(|stmt| {
            let start = stmt.span().start();
            (start.line as u32, start.column)
        }));
        self.stack.push(Some(self.bindings.len() - 1));
    }
    fn body<F: FnOnce(&mut Self)>(&mut self, f: F) {
        let (loops, closures, no_points) = (self.loops, self.closures, self.no_points);
        self.loops = 0;
        self.closures = 0;
        self.no_points = 0;
        f(self);
        self.loops = loops;
        self.closures = closures;
        self.no_points = no_points;
        self.stack.pop();
    }
}

impl<'ast> Visit<'ast> for Points {
    fn visit_item(&mut self, i: &'ast syn::Item) {
        // Every item name in the file: a probe of `x` could resolve to an
        // item `x` in scope instead of the local.
        let name = match i {
            syn::Item::Fn(f) => Some(&f.sig.ident),
            syn::Item::Const(c) => Some(&c.ident),
            syn::Item::Static(c) => Some(&c.ident),
            syn::Item::Struct(c) => Some(&c.ident),
            syn::Item::Enum(c) => Some(&c.ident),
            syn::Item::Union(c) => Some(&c.ident),
            syn::Item::Type(c) => Some(&c.ident),
            syn::Item::Mod(c) => Some(&c.ident),
            syn::Item::Trait(c) => Some(&c.ident),
            syn::Item::Macro(c) => c.ident.as_ref(),
            syn::Item::ExternCrate(c) => Some(c.rename.as_ref().map_or(&c.ident, |r| &r.1)),
            _ => None,
        };
        if let Some(n) = name {
            self.items.insert(n.to_string().trim_start_matches("r#").to_owned());
        }
        match i {
            syn::Item::Fn(_) | syn::Item::Impl(_) | syn::Item::Trait(_) | syn::Item::Mod(_) => visit::visit_item(self, i),
            _ => {
                self.stack.push(None);
                visit::visit_item(self, i);
                self.stack.pop();
            }
        }
    }
    fn visit_item_impl(&mut self, i: &'ast syn::ItemImpl) {
        let ty = match &*i.self_ty {
            syn::Type::Path(p) => p.path.segments.last().map_or(String::new(), |s| s.ident.to_string()),
            _ => String::new(),
        };
        let prefix = match &i.trait_ {
            // `<a::D as Drop>`: the type keeps its module path.
            Some((_, tr, _)) => {
                let mods: String = self.mods.iter().map(|m| format!("{m}::")).collect();
                format!("<{mods}{} as {}>", ty, tr.segments.last().map_or(String::new(), |s| s.ident.to_string()))
            }
            None => ty,
        };
        self.impls.push(prefix);
        visit::visit_item_impl(self, i);
        self.impls.pop();
    }
    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        self.mods.push(m.ident.to_string());
        visit::visit_item_mod(self, m);
        self.mods.pop();
    }
    fn visit_item_trait(&mut self, t: &'ast syn::ItemTrait) {
        self.impls.push(t.ident.to_string());
        visit::visit_item_trait(self, t);
        self.impls.pop();
    }
    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        self.enter_fn(&f.sig.ident, f.sig.span(), Some(&f.block));
        self.body(|s| visit::visit_item_fn(s, f));
    }
    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        self.enter_fn(&f.sig.ident, f.sig.span(), Some(&f.block));
        self.body(|s| visit::visit_impl_item_fn(s, f));
    }
    fn visit_trait_item_fn(&mut self, f: &'ast syn::TraitItemFn) {
        self.enter_fn(&f.sig.ident, f.sig.span(), f.default.as_ref());
        self.body(|s| visit::visit_trait_item_fn(s, f));
    }
    fn visit_impl_item_const(&mut self, c: &'ast syn::ImplItemConst) {
        self.stack.push(None);
        visit::visit_impl_item_const(self, c);
        self.stack.pop();
    }
    fn visit_pat_ident(&mut self, p: &'ast syn::PatIdent) {
        if let Some(f) = self.func() {
            // `r#x` and `x` are one name.
            *self.bindings[f].entry(p.ident.to_string().trim_start_matches("r#").to_owned()).or_default() += 1;
        }
        visit::visit_pat_ident(self, p);
    }
    fn visit_variant(&mut self, v: &'ast syn::Variant) {
        self.items.insert(v.ident.to_string().trim_start_matches("r#").to_owned());
        visit::visit_variant(self, v);
    }
    fn visit_use_name(&mut self, u: &'ast syn::UseName) {
        self.items.insert(u.ident.to_string().trim_start_matches("r#").to_owned());
    }
    fn visit_use_rename(&mut self, u: &'ast syn::UseRename) {
        self.items.insert(u.rename.to_string().trim_start_matches("r#").to_owned());
    }
    fn visit_foreign_item_fn(&mut self, f: &'ast syn::ForeignItemFn) {
        self.items.insert(f.sig.ident.to_string());
        visit::visit_foreign_item_fn(self, f);
    }
    fn visit_foreign_item_static(&mut self, f: &'ast syn::ForeignItemStatic) {
        self.items.insert(f.ident.to_string());
        visit::visit_foreign_item_static(self, f);
    }
    fn visit_type_array(&mut self, a: &'ast syn::TypeArray) {
        self.visit_type(&a.elem);
        self.no_points += 1;
        self.visit_expr(&a.len);
        self.no_points -= 1;
    }
    fn visit_receiver(&mut self, r: &'ast syn::Receiver) {
        if let Some(f) = self.func() {
            *self.bindings[f].entry("self".to_owned()).or_default() += 1;
        }
        visit::visit_receiver(self, r);
    }
    fn visit_expr_closure(&mut self, c: &'ast syn::ExprClosure) {
        self.closures += 1;
        visit::visit_expr_closure(self, c);
        self.closures -= 1;
    }
    fn visit_expr_async(&mut self, a: &'ast syn::ExprAsync) {
        self.closures += 1;
        visit::visit_expr_async(self, a);
        self.closures -= 1;
    }
    fn visit_expr_const(&mut self, c: &'ast syn::ExprConst) {
        self.closures += 1;
        visit::visit_expr_const(self, c);
        self.closures -= 1;
    }
    fn visit_expr_method_call(&mut self, m: &'ast syn::ExprMethodCall) {
        self.no_points += 1;
        visit::visit_expr_method_call(self, m);
        self.no_points -= 1;
    }
    fn visit_expr_call(&mut self, c: &'ast syn::ExprCall) {
        self.no_points += 1;
        visit::visit_expr_call(self, c);
        self.no_points -= 1;
    }
    fn visit_expr_index(&mut self, i: &'ast syn::ExprIndex) {
        self.no_points += 1;
        visit::visit_expr_index(self, i);
        self.no_points -= 1;
    }
    fn visit_expr_binary(&mut self, b: &'ast syn::ExprBinary) {
        use syn::BinOp::*;
        let compound = matches!(b.op, AddAssign(_) | SubAssign(_) | MulAssign(_) | DivAssign(_) | RemAssign(_)
            | BitXorAssign(_) | BitAndAssign(_) | BitOrAssign(_) | ShlAssign(_) | ShrAssign(_));
        self.no_points += compound as u32;
        visit::visit_expr_binary(self, b);
        self.no_points -= compound as u32;
    }
    fn visit_expr_repeat(&mut self, r: &'ast syn::ExprRepeat) {
        self.visit_expr(&r.expr);
        self.no_points += 1;
        self.visit_expr(&r.len);
        self.no_points -= 1;
    }
    fn visit_generic_argument(&mut self, g: &'ast syn::GenericArgument) {
        let c = matches!(g, syn::GenericArgument::Const(_)) as u32;
        self.no_points += c;
        visit::visit_generic_argument(self, g);
        self.no_points -= c;
    }
    fn visit_expr_loop(&mut self, l: &'ast syn::ExprLoop) {
        self.loops += 1;
        visit::visit_expr_loop(self, l);
        self.loops -= 1;
    }
    fn visit_expr_while(&mut self, l: &'ast syn::ExprWhile) {
        self.loops += 1;
        visit::visit_expr_while(self, l);
        self.loops -= 1;
    }
    fn visit_expr_for_loop(&mut self, l: &'ast syn::ExprForLoop) {
        self.loops += 1;
        visit::visit_expr_for_loop(self, l);
        self.loops -= 1;
    }
    fn visit_expr_if(&mut self, expr: &'ast syn::ExprIf) {
        for attr in &expr.attrs { self.visit_attribute(attr); }
        self.visit_expr(&expr.cond);
        self.visit_block(&expr.then_branch);
        let Some((_, els)) = &expr.else_branch else { return };
        let Some(func) = self.func().filter(|&f| !self.unprobeable[f] && self.closures == 0 && self.no_points == 0) else {
            self.visit_expr(els);
            return;
        };
        let start = els.span().start();
        let source = (start.line as u32, start.column + 1);
        let entry = if let syn::Expr::Block(expr) = &**els {
            let opening = expr.block.brace_token.span.open().end();
            ArmEntry { at: (opening.line as u32, opening.column), wrap_end: None }
        } else {
            // Rust requires a block or `if` after `else`. Put the
            // probe in a block immediately before evaluating the `if`.
            let end = els.span().end();
            ArmEntry { at: (start.line as u32, start.column), wrap_end: Some((end.line as u32, end.column)) }
        };
        self.else_entries.insert(source, (func, self.loops > 0, entry));
        self.else_stack.push((func, source));
        self.visit_expr(els);
        self.else_stack.pop();
    }
    fn visit_block(&mut self, b: &'ast syn::Block) {
        let Some(func) = self.func() else {
            visit::visit_block(self, b);
            return;
        };
        let close = b.brace_token.span.close().start().line as u32;
        let open_at = b.brace_token.span.open().start();
        let open = open_at.line as u32;
        let stmts = b.stmts.iter().map(|st| line_of(st.span())).collect();
        self.blocks.push(BlockSpan { open, close, func, stmts });
        self.block_stack.push(self.blocks.len() - 1);
        let ordinary = self.closures == 0 && self.no_points == 0;
        if !self.unprobeable[func] && (ordinary || !self.pending_probes.is_empty()) {
            let mut locals = HashSet::new();
            let n = b.stmts.len();
            let commented = self.src.get(open as usize - 1).is_some_and(|l| l.rfind("/*").is_some_and(|a| !l[a..].contains("*/")));
            if ordinary && !commented && b.stmts.first().is_some_and(|s| line_of(s.span()).0 > open) {
                self.entries.push(Point {
                    line: open, func, in_loop: self.loops > 0, ancestors: self.block_stack.clone(),
                    else_arms: self.else_stack.iter().filter(|(f, _)| *f == func).map(|(_, pos)| *pos).collect(),
                    then: false,
                });
            }
            for (i, st) in b.stmts.iter().enumerate() {
                if !self.pending_probes.is_empty() {
                    if let syn::Stmt::Local(local) = st {
                        // A cfg-disabled declaration could expose an outer
                        // binding and make a probe change closure captures.
                        if local.attrs.is_empty() {
                            let pat = match &local.pat {
                                syn::Pat::Type(p) => &*p.pat,
                                p => p,
                            };
                            if let syn::Pat::Ident(p) = pat {
                                locals.insert(p.ident.to_string());
                            }
                        }
                    }
                }
                let tail = i + 1 == n && matches!(st, syn::Stmt::Expr(_, None) | syn::Stmt::Macro(syn::StmtMacro { semi_token: None, .. }));
                if tail || matches!(st, syn::Stmt::Item(_)) {
                    continue;
                }
                let (_, end) = line_of(st.span());
                let next = b.stmts.get(i + 1).map_or(close, |s| line_of(s.span()).0);
                // A probe goes on a new line after `end`: not if a block
                // comment opened on that line runs on past it.
                let open_comment = self.src.get(end as usize - 1)
                    .is_some_and(|l| l.rfind("/*").is_some_and(|a| !l[a..].contains("*/")));
                if next > end && !open_comment {
                    if ordinary {
                        self.points.push(Point {
                            line: end, func, in_loop: self.loops > 0, ancestors: self.block_stack.clone(),
                            else_arms: self.else_stack.iter().filter(|(f, _)| *f == func).map(|(_, pos)| *pos).collect(),
                            then: false,
                        });
                    }
                    let (name, in_closure) = (self.names[func].clone(), self.closures > 0);
                    let landed: Vec<(u32, String)> = self.pending_probes.iter()
                        .filter(|(row, place)| *row == end && locals.contains(place)).cloned().collect();
                    for k in landed {
                        self.pending_probes.remove(&k);
                        self.probe_sites.insert(k, (name.clone(), in_closure));
                    }
                }
            }
        }
        visit::visit_block(self, b);
        self.block_stack.pop();
    }
    /// The alternatives of an or-pattern bind the same names once.
    fn visit_pat_or(&mut self, p: &'ast syn::PatOr) {
        let Some(f) = self.func() else {
            visit::visit_pat_or(self, p);
            return;
        };
        let before = self.bindings[f].clone();
        let mut merged = before.clone();
        for case in &p.cases {
            self.bindings[f] = before.clone();
            self.visit_pat(case);
            for (k, v) in &self.bindings[f] {
                let m = merged.entry(k.clone()).or_default();
                *m = (*m).max(*v);
            }
        }
        self.bindings[f] = merged;
    }
}

// ─── Claims ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Drawn {
    Usable,
    Shared,
    MutLent,
    Moved,
    /// A struct with a field moved out ("p is partially moved").
    PartlyMoved,
    Unassigned,
}

#[derive(Debug, Clone)]
struct Claim {
    line: u32,
    func: usize,
    var: String,
    drawn: Drawn,
    in_loop: bool,
    /// The tooltip that says it: the segment's, or the moving dot's.
    tip: String,
    /// A fact (`check_states`), not a drawing: rustc's verdict decides
    /// more (a whole move against "partially moved", a maybe-moved
    /// against "possibly-uninitialized").
    strict: bool,
    /// Probe an imaginary leg at its else expression's entry.
    entry: Option<ArmEntry>,
}

type ClaimSite = (usize, u32, Option<ArmEntry>);

fn entry_wrappers(entries: impl Iterator<Item = ArmEntry>) -> Vec<(u32, Option<usize>, String)> {
    let sites: BTreeSet<_> = entries.collect();
    sites.into_iter().flat_map(|entry| {
        entry.wrap_end.map(|(line, col)| [
            (entry.at.0, Some(entry.at.1), "{".to_owned()),
            (line, Some(col), "}".to_owned()),
        ]).into_iter().flatten()
    }).collect()
}

/// The points rustc reaches: a never-assigned local per point, borrowed
/// there, is an error (E0381) only where the code is reachable. After a
/// `return`, `break`, `panic!` or `process::exit` nothing is
/// borrow-checked, so a probe there would pass whatever is drawn.
fn reachable(src: &str, pts: &Points, sites: &BTreeSet<ClaimSite>) -> Result<HashSet<ClaimSite>, String> {
    let mut ins = entry_wrappers(sites.iter().filter_map(|site| site.2));
    // For each inserted line, the point whose use it is.
    let mut use_of = vec![None; ins.len()];
    for (k, &(f, line, entry)) in sites.iter().enumerate() {
        let open = pts.spans[f].2.map(|line| (line, None)).or_else(|| {
            entry.and(pts.first_stmt[f]).map(|(line, col)| (line, Some(col)))
        });
        let Some((open_line, open_col)) = open else { continue };
        ins.push((open_line, open_col, format!("let __rv_reach_{k}: u8;")));
        use_of.push(None);
        let (row, col) = entry.map_or((line, None), |e| (e.at.0, Some(e.at.1)));
        ins.push((row, col, format!("let _ = &__rv_reach_{k};")));
        use_of.push(Some((f, line, entry)));
    }
    let (text, at) = insert_lines(src, &ins);
    let mut out = HashSet::new();
    for (code, line, msg, _) in rustc_errors(&text)? {
        match (code.as_deref(), line.and_then(|l| at.get(&l)).and_then(|&k| use_of[k])) {
            (Some("E0381"), Some(point)) => {
                out.insert(point);
            }
            _ => return Err(format!("reachability probe: {:?} L{:?}: {}", code, line, msg)),
        }
    }
    Ok(out)
}

/// Insert a probe after the given line, or just after its opening brace
/// at the given character column. Return each probe's new line number.
fn insert_lines(src: &str, ins: &[(u32, Option<usize>, String)]) -> (String, HashMap<u32, usize>) {
    let mut at: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, (l, _, _)) in ins.iter().enumerate() {
        at.entry(*l).or_default().push(i);
    }
    let mut out = String::new();
    let mut lines = HashMap::new();
    let mut n = 0u32;
    for (i, l) in src.lines().enumerate() {
        let ids = at.get_mut(&(i as u32 + 1)).map_or(&mut [][..], Vec::as_mut_slice);
        ids.sort_by_key(|&k| ins[k].1.unwrap_or(usize::MAX));
        let mut start = None;
        for &k in ids.iter() {
            let end = ins[k].1.and_then(|col| l.char_indices().nth(col).map(|(at, _)| at)).unwrap_or(l.len());
            if start != Some(end) {
                out.push_str(&l[start.unwrap_or(0)..end]);
                out.push('\n');
                n += 1;
            }
            out.push_str(&ins[k].2);
            out.push('\n');
            n += 1;
            lines.insert(n, k);
            start = Some(end);
        }
        if start != Some(l.len()) {
            out.push_str(&l[start.unwrap_or(0)..]);
            out.push('\n');
            n += 1;
        }
    }
    (out, lines)
}

// ─── rustc ──────────────────────────────────────────────────────────

pub(crate) fn toolchain() -> String {
    let t = include_str!("../../../rust-toolchain.toml");
    t.lines()
        .find_map(|l| l.trim().strip_prefix("channel").map(|r| r.trim_start_matches([' ', '=']).trim().trim_matches('"').to_owned()))
        .expect("channel in rust-toolchain.toml")
}

pub(crate) fn cache_dir() -> PathBuf {
    std::env::var_os("RV_ORACLE_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_TARGET_TMPDIR")).join("rv-oracle-cache"))
}

/// One error: (code, primary line, message, lines of the spans that say
/// where a borrow is "later used" / "might be used").
type Diag = (Option<String>, Option<u32>, String, Vec<u32>);

/// `rustc -vV` of the pinned toolchain (version, commit, host): part of
/// every cache key.
pub(crate) fn rustc_version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| {
        Command::new("rustc").arg("-vV").env("RUSTUP_TOOLCHAIN", toolchain()).output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    })
}

/// rustc's errors for `src` as an edition-2024 lib, cached as a JSON list
/// of `[code, line, message]` keyed by the toolchain and source.
/// Whether an E0382 message says the place is only partly moved: rustc's own
/// "partially moved", or a move out of a Box's contents (`let s = *b;`),
/// which it words as a whole move of `b` while the allocation is still owned.
fn partly_msg(msg: &str, var: &str) -> bool {
    msg.contains("partially") || (msg.contains("[moves out of a deref]") && !var.contains('.') && !var.starts_with('*'))
}

fn rustc_errors(src: &str) -> Result<Vec<Diag>, String> {
    let tc = toolchain();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ("rv-oracle-3", tc.as_str(), rustc_version(), src).hash(&mut h);
    let key = format!("{:016x}{:08x}", h.finish(), src.len());
    let dir = cache_dir();
    let cached = dir.join(format!("{}.json", key));
    if let Some(d) = std::fs::read_to_string(&cached).ok().and_then(|s| serde_json::from_str::<Vec<Diag>>(&s).ok()) {
        return Ok(d);
    }
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = tmp.path().join("probe.rs");
    std::fs::write(&file, src).map_err(|e| e.to_string())?;
    let out = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--emit=metadata", "--error-format=json",
               "-A", "warnings", "--crate-name", "rv_oracle_probe", "--out-dir"])
        .arg(tmp.path())
        .arg(&file)
        .env("RUSTUP_TOOLCHAIN", &tc)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .map_err(|e| format!("run rustc: {}", e))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    // A finished compile with errors exits 1 and says "aborting due to";
    // anything else (killed, crashed) gives no verdict.
    if !out.status.success() && (out.status.code() != Some(1) || !stderr.contains("aborting due to")) {
        return Err(format!("rustc didn't finish: {:?} {}", out.status, stderr.chars().take(400).collect::<String>()));
    }
    if !out.status.success() && !stderr.contains("\"level\":\"error\"") {
        return Err(format!("rustc failed without a diagnostic: {}", stderr.chars().take(400).collect::<String>()));
    }
    let mut diags = Vec::new();
    for l in stderr.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(l) else { continue };
        if v["level"] != "error" {
            continue;
        }
        let code = v["code"]["code"].as_str().map(str::to_owned);
        let line = v["spans"].as_array().and_then(|ss| {
            ss.iter().find(|s| s["is_primary"] == true).and_then(|s| s["line_start"].as_u64()).map(|l| l as u32)
        });
        let mut msg = v["message"].as_str().unwrap_or("").to_owned();
        // A move out of a Box's contents (`let s = *b;`) is reported as "moved
        // value: `b`", but the note says "move occurs because `*b` ..." and the
        // Box allocation is still owned: the state is "partly moved".
        if v["children"].as_array().into_iter().flatten().any(|c| {
            c["message"].as_str().is_some_and(|m| m.starts_with("move occurs because `*"))
        }) {
            msg.push_str(" [moves out of a deref]");
        }
        if line.is_none() && code.is_none() {
            continue; // "aborting due to N previous errors"
        }
        let later: Vec<u32> = v["spans"].as_array().into_iter().flatten()
            .filter(|s| s["label"].as_str().is_some_and(|l| l.contains("later used") || l.contains("might be used")))
            .filter_map(|s| s["line_start"].as_u64().map(|l| l as u32))
            .collect();
        diags.push((code, line, msg, later));
    }
    if diags.iter().any(|(c, _, _, _)| c.as_deref() == Some("E0463")) {
        return Err("rustc can't find a crate (E0463): toolchain setup".to_owned());
    }
    if !out.status.success() && diags.is_empty() {
        return Err(format!("rustc failed: {}", stderr.chars().take(400).collect::<String>()));
    }
    let _ = std::fs::create_dir_all(&dir);
    let part = dir.join(format!("{}.{}.{:?}.tmp", key, std::process::id(), std::thread::current().id()));
    if serde_json::to_string(&diags).is_ok_and(|j| std::fs::write(&part, j).is_ok()) {
        let _ = std::fs::rename(&part, &cached);
    }
    Ok(diags)
}

#[derive(Debug, Clone)]
struct Probe {
    claim: usize,
    after: u32,
    mutable: bool,
}

impl Probe {
    fn text(&self, claims: &[Claim]) -> String {
        format!("let _ = &{}{}; // rv-oracle", if self.mutable { "mut " } else { "" }, claims[self.claim].var)
    }
}

/// `src` with each probe on a new line after its line; the probe's line.
fn with_probes(src: &str, probes: &[&Probe], claims: &[Claim]) -> (String, HashMap<u32, usize>) {
    let mut ins = entry_wrappers(probes.iter().filter_map(|p| claims[p.claim].entry));
    let wrappers = ins.len();
    ins.extend(probes.iter().map(|p| {
        let (line, col) = claims[p.claim].entry.map_or((p.after, None), |entry| (entry.at.0, Some(entry.at.1)));
        (line, col, p.text(claims))
    }));
    let (text, lines) = insert_lines(src, &ins);
    (text, lines.into_iter().filter_map(|(line, k)| k.checked_sub(wrappers).map(|k| (line, k))).collect())
}

/// What rustc said about one probe.
#[derive(Debug, Clone)]
enum Outcome {
    /// The probe compiled with these errors at its line: (code, message).
    Errors(BTreeSet<(String, String)>),
    /// rustc can't type-check it there (out of scope, no such field).
    NoTypecheck,
    /// It makes another line fail: using a reference (or a closure or
    /// iterator holding one) keeps its loan alive up to the probe.
    Disturbs,
}

/// rustc's verdict on each probe. Probes that don't type-check are left
/// out and the rest compiled again; probes that make another line fail
/// are found by halving the set.
fn run_probes(src: &str, probes: &[&Probe], claims: &[Claim]) -> Result<Vec<Outcome>, String> {
    let mut result: Vec<Outcome> = vec![Outcome::NoTypecheck; probes.len()];
    let mut active: Vec<usize> = (0..probes.len()).collect();
    for _ in 0..8 {
        if active.is_empty() {
            return Ok(result);
        }
        let ps: Vec<&Probe> = active.iter().map(|&i| probes[i]).collect();
        let (text, lines) = with_probes(src, &ps, claims);
        let errs = rustc_errors(&text)?;
        let mut got: HashMap<usize, BTreeSet<(String, String)>> = HashMap::new();
        let mut bad = HashSet::new();
        let mut elsewhere = false;
        for (code, line, msg, later) in errs {
            // E0596 for a binding not declared `mut` says nothing about
            // borrows (its span is the binding when reported for several
            // uses). For a place behind a `&` reference (`&mut p.a` with
            // `p: &S`) the `&mut` probe can't test anything: noted.
            if code.as_deref().is_some_and(|c| IGNORED.contains(&c)) {
                if !msg.contains("is not declared as mutable") {
                    if let Some(&k) = line.and_then(|l| lines.get(&l)) {
                        got.entry(k).or_default().insert((BEHIND_REF.to_owned(), msg));
                    }
                }
                continue;
            }
            match line.and_then(|l| lines.get(&l)) {
                Some(&k) => {
                    let c = code.clone().unwrap_or_default();
                    if CONFLICT.contains(&c.as_str()) && !later.iter().any(|l| !lines.contains_key(l)) {
                        // The loan is "later used" only at a probe line (or
                        // nowhere rustc says): the probe's own use of the
                        // borrowing value keeps it alive (`t.1 = Some(&t.0)`
                        // then `&mut t`). No verdict.
                        got.entry(k).or_default().insert((SELF_CONFLICT.to_owned(), msg));
                    } else if CONFLICT.contains(&c.as_str()) || NO_VALUE.contains(&c.as_str()) {
                        got.entry(k).or_default().insert((c, msg));
                    } else {
                        bad.insert(k);
                    }
                }
                None => elsewhere = true,
            }
        }
        if !bad.is_empty() {
            active = active.iter().enumerate().filter(|(k, _)| !bad.contains(k)).map(|(_, &i)| i).collect();
            continue;
        }
        if elsewhere {
            if active.len() == 1 {
                result[active[0]] = Outcome::Disturbs;
                return Ok(result);
            }
            let (a, b) = active.split_at(active.len() / 2);
            for half in [a, b] {
                let ps: Vec<&Probe> = half.iter().map(|&i| probes[i]).collect();
                for (k, o) in run_probes(src, &ps, claims)?.into_iter().enumerate() {
                    result[half[k]] = o;
                }
            }
            return Ok(result);
        }
        for (k, &i) in active.iter().enumerate() {
            result[i] = Outcome::Errors(got.remove(&k).unwrap_or_default());
        }
        return Ok(result);
    }
    Err("probes still don't type-check after 8 rounds".to_owned())
}

// ─── Deriving states (RustViz 3 issue tests) ───────────────────────

/// One state rustc decides for a place after a row (`rv3_issues.rs`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Derived {
    pub func: String,
    pub line: u32,
    pub place: String,
    /// `own` (`&mut x` raises no borrow conflict and no missing value;
    /// E0596, x not declared `mut`, is ignored), `shared` (`&x` accepted,
    /// `&mut x` a shared-loan conflict), `mut` (`&x` a conflict: a mutable
    /// or a closure's unique loan), `moved*` (E0382:
    /// moved on at least one path; rustc's message is the same for a
    /// definite and a maybe move), `partly*` (E0382 "partially moved" on
    /// at least one path), `unassigned*` (E0381: no value on at least one
    /// path; its wording doesn't tell never-assigned from maybe-assigned).
    pub is: &'static str,
}

/// An explicit issue-test probe. Its body name is taken from the fixture's
/// rustc MIR. Only a local declared inside the same block can be requested.
#[derive(serde::Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct IssueProbe {
    #[serde(rename = "fn")]
    pub func: String,
    pub row: u32,
    pub place: String,
}

/// The states rustc decides for every variable bound once in its
/// function (and each of `extra`'s field paths, `p.a`) after every probe
/// point, by probing `&x` and `&mut x` there as `check` does. A pair rustc
/// doesn't decide (out of scope, the probe keeps a loan alive, behind a
/// `&`, dead code) gives no state.
pub fn derive_states(src: &str, extra: &[String], explicit: &[IssueProbe]) -> Result<Vec<Derived>, String> {
    if src.contains("macro_rules") {
        return Err("the program defines a macro (bindings syn can't see)".into());
    }
    let file = syn::parse_file(src).map_err(|e| format!("syn: {e}"))?;
    if !explicit.is_empty() && src.contains("::*") {
        // `let Equal = o else {..}` is a variant pattern, not a binding, when a glob import brings `Equal` in.
        return Err("explicit probes need a program with no glob `use` (a bare identifier pattern could be a variant or constant)".into());
    }
    let mut pts = Points { src: src.lines().map(str::to_owned).collect(), ..Default::default() };
    for p in explicit {
        if !pts.pending_probes.insert((p.row, p.place.clone())) {
            return Err(format!("duplicate probe for {} after row {}", p.place, p.row));
        }
    }
    pts.visit_file(&file);
    if let Some((row, place)) = pts.pending_probes.first() {
        return Err(format!("probe of {place} after row {row} needs a local declared in the same block and a statement boundary"));
    }
    for p in explicit {
        // The verdict is labelled with the fixture's MIR body name; it must
        // be the body the syntax puts the probe in (the enclosing fn, or one
        // of its closures), not just any name.
        let (outer, in_closure) = &pts.probe_sites[&(p.row, p.place.clone())];
        let ok = if *in_closure { p.func.starts_with(&format!("{outer}::{{closure#")) } else { p.func == *outer };
        if !ok {
            return Err(format!("probe of {} after row {} is in {}{}, not `{}`", p.place, p.row, outer, if *in_closure { "'s closure" } else { "" }, p.func));
        }
    }
    match rustc_errors(src)? {
        e if e.is_empty() => {}
        e => return Err(format!("doesn't compile as an edition-2024 lib: {:?}", e.first())),
    }
    let mut claims: Vec<Claim> = Vec::new();
    let mut seen = HashSet::new();
    for p in &pts.points {
        if !seen.insert((p.func, p.line)) {
            continue;
        }
        let mut names: Vec<String> = pts.bindings[p.func].iter()
            .filter(|(n, &k)| k == 1 && n.as_str() != "_" && !n.starts_with('_') && !pts.items.contains(n.as_str()))
            .map(|(n, _)| n.clone())
            .collect();
        names.extend(extra.iter().filter(|e| {
            let root = e.split('.').next().unwrap_or("");
            pts.bindings[p.func].get(root) == Some(&1) && !pts.items.contains(root)
        }).cloned());
        names.sort();
        names.dedup();
        for n in names {
            claims.push(Claim { line: p.line, func: p.func, var: n, drawn: Drawn::Usable, in_loop: p.in_loop, tip: String::new(), strict: false, entry: None });
        }
    }
    for p in explicit {
        if pts.items.contains(p.place.trim_start_matches("r#")) {
            return Err(format!("probe of {} after row {} could resolve to an item", p.place, p.row));
        }
        // The reachability sentinel is local to this point, too. Declaring
        // it in the enclosing function would make the closure capture it.
        let func = pts.names.len();
        pts.names.push(p.func.clone());
        pts.spans.push((p.row, p.row, Some(p.row)));
        claims.push(Claim { line: p.row, func, var: p.place.clone(), drawn: Drawn::Usable, in_loop: false, tip: String::new(), strict: false, entry: None });
    }
    let lines: BTreeSet<ClaimSite> = claims.iter().map(|c| (c.func, c.line, c.entry)).collect();
    let live = reachable(src, &pts, &lines)?;
    claims.retain(|c| live.contains(&(c.func, c.line, c.entry)));
    let mut probes = Vec::new();
    for i in 0..claims.len() {
        probes.push(Probe { claim: i, after: claims[i].line, mutable: false });
        probes.push(Probe { claim: i, after: claims[i].line, mutable: true });
    }
    // `&` and `&mut` probes in separate batches; every probe that fails
    // is compiled again alone (another probe can keep a loan alive over
    // it), and so is every clean probe of a variable some probe found
    // moved (rustc reports one use of a moved value per move).
    let mut res: Vec<Outcome> = vec![Outcome::NoTypecheck; probes.len()];
    for want_mut in [false, true] {
        let idx: Vec<usize> = (0..probes.len()).filter(|&i| probes[i].mutable == want_mut).collect();
        let ps: Vec<&Probe> = idx.iter().map(|&i| &probes[i]).collect();
        for (k, v) in run_probes(src, &ps, &claims)?.into_iter().enumerate() {
            res[idx[k]] = v;
        }
    }
    for i in 0..probes.len() {
        if matches!(&res[i], Outcome::Errors(e) if !e.is_empty()) {
            res[i] = run_probes(src, &[&probes[i]], &claims)?.into_iter().next().unwrap();
        }
    }
    let root = |p: &Probe| claims[p.claim].var.split('.').next().unwrap().to_owned();
    let moved_roots: HashSet<String> = probes.iter().zip(&res)
        .filter(|(_, r)| matches!(r, Outcome::Errors(e) if e.iter().any(|(c, _)| NO_VALUE.contains(&c.as_str()))))
        .map(|(p, _)| root(p))
        .collect();
    for i in 0..probes.len() {
        if matches!(&res[i], Outcome::Errors(e) if e.is_empty()) && moved_roots.contains(&root(&probes[i])) {
            res[i] = run_probes(src, &[&probes[i]], &claims)?.into_iter().next().unwrap();
        }
    }
    let has = |e: &BTreeSet<(String, String)>, codes: &[&str]| e.iter().find(|(c, _)| codes.contains(&c.as_str())).cloned();
    let mut out = Vec::new();
    for (i, c) in claims.iter().enumerate() {
        let (Outcome::Errors(shared), Outcome::Errors(mutable)) = (&res[2 * i], &res[2 * i + 1]) else { continue };
        let unsure = |e: &BTreeSet<(String, String)>| e.iter().any(|(c, _)| c == BEHIND_REF || c == SELF_CONFLICT);
        if unsure(shared) {
            continue;
        }
        // E0381's wording ("isn't initialized" / "is possibly-uninitialized")
        // doesn't follow the paths: rustc says "possibly" before the only
        // assignment, and "isn't" after one in an arm. Only "no value on
        // at least one path" is decided.
        let is = if has(shared, &["E0381"]).is_some() {
            "unassigned*"
        } else if let Some((_, msg)) = has(shared, &["E0382"]) {
            if partly_msg(&msg, &c.var) { "partly*" } else { "moved*" }
        } else if has(shared, &["E0501", "E0502", "E0503", "E0505"]).is_some() {
            // E0501: a closure's unique borrow (`|| *r += 1` holds r).
            "mut"
        } else if !shared.is_empty() {
            continue;
        } else if unsure(mutable) {
            continue;
        } else if mutable.is_empty() {
            "own"
        } else if has(mutable, &["E0502", "E0505", "E0506"]).is_some() && has(mutable, NO_VALUE).is_none() {
            "shared"
        } else {
            continue;
        };
        out.push(Derived { func: pts.names[c.func].clone(), line: c.line, place: c.var.clone(), is });
    }
    out.sort();
    out.dedup();
    Ok(out)
}

#[cfg(test)]
mod unit {
    use super::*;

    fn points(src: &str) -> Vec<(u32, bool)> {
        let mut p = Points { src: src.lines().map(str::to_owned).collect(), ..Default::default() };
        p.visit_file(&syn::parse_file(src).unwrap());
        let mut v: Vec<(u32, bool)> = p.points.iter().map(|p| (p.line, p.in_loop)).collect();
        v.sort();
        v
    }

    #[test]
    fn statement_boundaries() {
        let src = "fn main() {\n    let a = 1; let b = 2;\n    let s = String::new();\n    if a > b {\n        let t = 1;\n    }\n    for i in 0..2 {\n        let _ = i;\n    }\n    let c = || {\n        let z = 1;\n    };\n    let d = {\n        5\n    };\n    d\n}\n";
        // Not after `let a` (b starts on its line), not in the closure,
        // not after a tail (`5`, `d`).
        assert_eq!(points(src), vec![(2, false), (3, false), (5, false), (6, false), (8, true), (9, false), (12, false), (15, false)]);
    }

    #[test]
    fn or_pattern_binds_once() {
        let src = "fn main() {\n    let u = (1, 2);\n    if let (x, _) | (_, x) = u {\n        let _ = x;\n    }\n}\n";
        let mut p = Points { src: src.lines().map(str::to_owned).collect(), ..Default::default() };
        p.visit_file(&syn::parse_file(src).unwrap());
        assert_eq!(p.bindings[0].get("x"), Some(&1));
    }

    #[test]
    fn no_points_where_inserting_is_unsound() {
        // Call / method arguments (a two-phase `&mut` reservation may be
        // live), an array length (a const context), a function with a
        // block comment, an array type's length (`line!()` and friends
        // skip the whole file).
        let src = "fn main() {\n    let mut v = vec![1];\n    v.push({\n        let n = v.len();\n        n\n    });\n    let a = [0u8; {\n        let k = 2;\n        k\n    }];\n    let b = 1;\n    let _ = (a, b);\n}\nfn g() {\n    let x = 1; /* c */\n    let y = x;\n    let _ = y;\n}\nfn h() {\n    let t: [u8; {\n        let k = 1;\n        k\n    }] = [0];\n    let _ = t;\n}\n";
        assert_eq!(points(src), vec![(2, false), (6, false), (10, false), (11, false), (12, false), (23, false), (24, false)]);
    }

    #[test]
    fn item_names_are_collected() {
        let src = "const N: u8 = 1;\nenum E { A }\nuse std::mem::swap as sw;\nfn main() {\n    fn x() {}\n    let x = 1;\n}\n";
        let mut p = Points { src: src.lines().map(str::to_owned).collect(), ..Default::default() };
        p.visit_file(&syn::parse_file(src).unwrap());
        for n in ["N", "E", "A", "sw", "main", "x"] {
            assert!(p.items.contains(n), "{n}");
        }
    }

    #[test]
    fn raw_identifiers_are_the_same_name() {
        let src = "fn main() {\n    let x = 1;\n    let r#x = 2;\n    let _ = x;\n}\n";
        let mut p = Points { src: src.lines().map(str::to_owned).collect(), ..Default::default() };
        p.visit_file(&syn::parse_file(src).unwrap());
        assert_eq!(p.bindings[0].get("x"), Some(&2));
    }
}
