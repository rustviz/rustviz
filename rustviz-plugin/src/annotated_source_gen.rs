//! In this file we create the 'annotated source' see examples from RustViz1 in the examples library
//! This file is necessary for generating the code panel part of the visualization.
//! Each RAP is assigned a hash (a unique id) and each hash corresponds to a different color (defined in the CSS template)
//! It also allows the Javascript to tell which elements in the svg should be highlighted when hovered over.
//! The logic is quite simple, visit each part of a function body and replace each RAP as it appears in the source string
//! with a new string. (It's a little more complicated but this is the gist)

use std::collections::{BTreeMap, HashMap, HashSet};

use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{
    self as hir, Expr, ExprKind, HirId, LetStmt, MatchSource, Pat, PatKind, QPath, Stmt, StmtKind,
};
use rustc_middle::ty::TyCtxt;
use rustc_span::{BytePos, DesugaringKind, Span};

use crate::body_columns::{BodyColumnIndex, DrawingColumns};
use crate::expr_visitor_utils::{
    fn_key, hirid_to_var_name, overloaded_by_value_binop, overloaded_comparison,
    span_to_line, static_of_path, BindingNameCache,
};
use crate::row_space::RowOf;
mod occurrences;
pub(crate) use occurrences::Occurrences;

/// The std macros whose arguments the renderer traces as uses (the
/// formatting macros and the assertion macros). Their expansions are
/// synthetic, but the argument expressions inside them are the user's,
/// and get highlighted like arguments of a plain call (#817).
const ARG_TRACING_MACROS: &[&str] = &[
    "assert!",
    "assert_eq!",
    "assert_ne!",
    "debug_assert!",
    "debug_assert_eq!",
    "debug_assert_ne!",
    // Formatting macros (#824).
    "println!",
    "print!",
    "eprintln!",
    "eprint!",
    "format!",
    "write!",
    "writeln!",
    "panic!",
    "unreachable!",
    "todo!",
    "unimplemented!",
];

/// Byte ranges (start of the opening quote, end of the closing quote) of
/// the string literals in `src`, including raw strings.
fn string_literal_ranges(src: &str) -> Vec<(usize, usize)> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let start = i;
        let mut hashes = 0;
        let mut j = i;
        if b[j] == b'r'
            && (j == 0 || !(b[j - 1].is_ascii_alphanumeric() || b[j - 1] == b'_'))
        {
            j += 1;
            while j < b.len() && b[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < b.len() && b[j] == b'"' {
                let mut k = j + 1;
                while k < b.len() {
                    if b[k] == b'"'
                        && b[k + 1..]
                            .iter()
                            .take(hashes)
                            .filter(|&&c| c == b'#')
                            .count()
                            == hashes
                    {
                        break;
                    }
                    k += 1;
                }
                let end = (k + 1 + hashes).min(b.len());
                out.push((start, end));
                i = end;
                continue;
            }
        }
        if b[i] == b'"' {
            let mut k = i + 1;
            while k < b.len() && b[k] != b'"' {
                if b[k] == b'\\' {
                    k += 1;
                }
                k += 1;
            }
            let end = (k + 1).min(b.len());
            out.push((start, end));
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

/// Collects the maximal user-written sub-expressions of a macro
/// expansion: the arguments the user typed, not the code the macro
/// built around them.
struct UserArgs<'tcx> {
    args: Vec<&'tcx Expr<'tcx>>,
}

impl<'tcx> Visitor<'tcx> for UserArgs<'tcx> {
    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        if expr.span.from_expansion() {
            intravisit::walk_expr(self, expr);
        } else {
            self.args.push(expr);
        }
    }
}

struct BodyAnnotator<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    source_map: &'a BTreeMap<usize, String>,
    annotated_lines: &'a mut BTreeMap<usize, Vec<String>>,
    id_map: &'a HashMap<String, usize>,
    cols: &'a BodyColumnIndex,
    drawing: &'a mut DrawingColumns,
    dead_code: &'a HashSet<HirId>,
    bindings: &'a BindingNameCache,
}

/// Annotate a function body's source tokens with `<tspan data-hash="N">`
/// markup for the code panel, without `ExprVisitor`.
#[allow(clippy::too_many_arguments)]
pub fn annotate_body<'tcx>(
    tcx: TyCtxt<'tcx>,
    hir_body: &'tcx hir::Body<'tcx>,
    source_map: &BTreeMap<usize, String>,
    annotated_lines: &mut BTreeMap<usize, Vec<String>>,
    id_map: &HashMap<String, usize>,
    cols: &BodyColumnIndex,
    drawing: &mut DrawingColumns,
    dead_code: &HashSet<HirId>,
    bindings: &BindingNameCache,
) {
    if crate::text_oracle::v2::enabled() {
        drawing.occurrences.collect(tcx,hir_body,source_map,cols,dead_code);
    }
    let mut annotator = BodyAnnotator {
        tcx,
        source_map,
        annotated_lines,
        id_map,
        cols,
        drawing,
        dead_code,
        bindings,
    };
    let owner = hir_body.value.hir_id.owner.def_id;
    if let Some(ident) = crate::facts::declared_static(tcx, owner) {
        if let Some((hash, name)) = cols.by_static.get(&owner.to_def_id()) {
            annotator.annotate_src(name.clone(), ident.span, false, *hash);
        }
    }
    for param in hir_body.params {
        annotator.annotate_pat(param.pat);
    }
    annotator.annotate_expr(hir_body.value);
}

/// Return the written name and exact identifier span. Hashes come
/// only from the normal sequential allocator used for all call tokens.
pub(crate) fn macro_token(tcx: TyCtxt<'_>, span: Span) -> Option<(String, Span)> {
    let label=crate::facts::syntax_notes::user_macro_name(span)?;
    let site=span.source_callsite();
    let sm=tcx.sess.source_map();
    let snippet=sm.span_to_snippet(site).ok()?;
    let bang=snippet.find('!')?;
    let start=snippet[..=bang].strip_suffix(&label)?.len();
    let lo=site.lo()+rustc_span::BytePos(start.try_into().ok()?);
    let hi=lo+rustc_span::BytePos(label.len().try_into().ok()?);
    let token=site.with_lo(lo).with_hi(hi);
    Some((label,token))
}

impl<'tcx> BodyAnnotator<'_, 'tcx> {
    // Columns reached through a reference are separate from the
    // ownership name index. Look up the field's exact typed place and
    // the declared reference it belongs to. A different parameter of
    // the same type can have a column with the same final field name.
    fn borrowed_field(&self, expr: &'tcx Expr<'tcx>) -> Option<u64> {
        use crate::facts::{EndProjection, PlaceId};
        use crate::svg_generator::data::ResourceAccessPoint;
        use rustc_middle::ty::adjustment::{Adjust, DerefAdjustKind};

        if !crate::body_columns::event_fields() {
            return None;
        }
        let typeck = self.tcx.typeck(expr.hir_id.owner);
        let mut e = expr;
        let mut path = Vec::new();
        while let ExprKind::Field(base, _) = e.kind {
            path.push(EndProjection::Field(typeck.opt_field_index(e.hir_id)?.index()));
            for step in typeck.expr_adjustments(base).iter().rev() {
                if !matches!(step.kind, Adjust::Deref(DerefAdjustKind::Builtin)) {
                    return None;
                }
                path.push(EndProjection::Deref);
            }
            e = base;
            // Parentheses around a written * are part of the syntax,
            // not a field adjustment. Follow only builtin references,
            // leaving raw pointers and overloaded Deref untouched.
            while let ExprKind::Unary(hir::UnOp::Deref, inner) = e.kind {
                if !typeck.expr_ty(inner).is_ref()
                    || !typeck.expr_adjustments(inner).is_empty()
                    || typeck.type_dependent_def_id(e.hir_id).is_some()
                {
                    return None;
                }
                path.push(EndProjection::Deref);
                e = inner;
            }
        }
        let ExprKind::Path(QPath::Resolved(None, path_expr)) = e.kind else {
            return None;
        };
        let hir::def::Res::Local(id) = path_expr.res else { return None };
        if !typeck.expr_ty(e).is_ref() || path.last() != Some(&EndProjection::Deref) {
            return None;
        }
        let (parent, _) = self.cols.binding(id)?;
        let local = *self.cols.declarations.get(&id)?;
        path.reverse();
        let field = PlaceId { local, projection: path };
        let mut candidates = self.drawing.column_places.iter().filter_map(|(&hash, places)| {
            if !places.contains(&field) {
                return None;
            }
            let ResourceAccessPoint::Owner(owner) =
                &self.drawing.timelines.get(&hash)?.resource_access_point else {
                return None;
            };
            (owner.borrowed_via == Some(parent)).then_some(hash)
        });
        let only = candidates.next()?;
        candidates.next().is_none().then_some(only)
    }

    fn annotate_src(&mut self, name: String, s: Span, is_func: bool, hash: u64) {
        self.annotate_token(name, s, is_func, hash, None);
    }

    fn annotate_token(
        &mut self, name: String, s: Span, is_func: bool, hash: u64, field: Option<(HirId, bool)>,
    ) {
        // A `// rustviz: skip` variable has no column, so a colour for it
        // would match nothing on the timeline (#1313): leave it plain.
        let skipped = !is_func
            && self
                .cols
                .hash_to_name
                .get(&hash)
                .is_some_and(|n| self.cols.skip_raps.contains(n));
        if skipped {
            return;
        }
        let line: usize = span_to_line(&s, &self.tcx);
        let mut line_contents = match self.source_map.get(&line) {
            Some(c) => c.clone(),
            None => return,
        };
        if self.tcx.row_of(s).0 != line {
            return;
        }
        let Some((left, right)) =
            crate::utils::span_line_bytes(self.tcx.sess.source_map(), s, &line_contents)
        else {
            return;
        };
        let shown = match line_contents.get(left..right) {
            Some(text) if !is_func || crate::text_oracle::v2::enabled() => text.to_owned(),
            _ => name,
        };
        let replace_with: String = crate::utils::tspan_markup(&shown, hash, is_func);
        line_contents.replace_range(left..right, &replace_with);
        let Some(v) = self.annotated_lines.get_mut(&line) else {
            return;
        };
        // A closure's name-only fallback must not nest another colour
        // inside its enclosing body's typed annotation. Either visit
        // may happen first. Keep the exact HIR field in its own slot.
        if let Some((id, resolved)) = field {
            if let Some((row, slot, typed)) = self.drawing.field_tokens.get_mut(&id) {
                if *row == line && !*typed && resolved {
                    v[*slot] = line_contents;
                    *typed = true;
                }
                return;
            }
            if !v.contains(&line_contents) {
                self.drawing.field_tokens.insert(id, (line, v.len(), resolved));
                v.push(line_contents);
            }
            return;
        }
        if !v.contains(&line_contents) {
            v.push(line_contents);
        }
    }

    fn annotate_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        if self.dead_code.contains(&expr.hir_id) {
            return;
        }
        if expr.span.from_expansion() {
            if crate::text_oracle::v2::enabled() {
                if let Some((label,token))=macro_token(self.tcx,expr.span) {
                    if let Some(&hash)=self.drawing.functions.get(&fn_key(&label)) {
                        self.annotate_src(label,token,true,hash);
                    }
                }
            }
            if crate::facts::syntax_notes::user_macro_name(expr.span)
                .is_some_and(|m| ARG_TRACING_MACROS.contains(&m.as_str()))
            {
                let mut found = UserArgs { args: Vec::new() };
                intravisit::walk_expr(&mut found, expr);
                let sm = self.tcx.sess.source_map();
                let call = expr.span.source_callsite();
                let call_text = sm.span_to_snippet(call).unwrap_or_default();
                let strings = string_literal_ranges(&call_text);
                for arg in found.args {
                    if arg.span.lo() >= call.lo() && arg.span.hi() <= call.hi() {
                        let (lo, hi) = (
                            (arg.span.lo() - call.lo()).0 as usize,
                            (arg.span.hi() - call.lo()).0 as usize,
                        );
                        if strings.iter().any(|&(a, b)| lo > a && hi < b) {
                            continue;
                        }
                    }
                    self.annotate_expr(arg);
                }
                return;
            }
            if matches!(expr.span.desugaring_kind(), Some(DesugaringKind::ForLoop)) {
                // A synthetic loop body may contain a statement-form
                // match instead of a tail expression. Walk through
                // desugaring wrappers to each written argument and
                // body, even on that lowering. The regular walk below
                // also recovers the source pattern.
                if crate::text_oracle::v2::enabled() {
                    let mut written=UserArgs {args:Vec::new()};
                    intravisit::walk_expr(&mut written,expr);
                    for arg in written.args {self.annotate_expr(arg)}
                }
                // `for pat in iter { body }` lowers to `match into_iter(iter) { mut iter => loop { match next(&mut iter) { None => break, Some(pat) => body } } }`
                if let ExprKind::Match(ctor_call, [outer_arm], _) = expr.kind {
                    if let ExprKind::Call(_, [iter_arg]) = ctor_call.kind {
                        self.annotate_expr(iter_arg);
                    }
                    if let ExprKind::Loop(loop_blk, ..) = outer_arm.body.kind {
                        if let Some(Expr {
                            kind: ExprKind::Match(_, inner_arms, _),
                            ..
                        }) = loop_blk.expr
                        {
                            for arm in *inner_arms {
                                if let PatKind::TupleStruct(_, [user_pat], _) = arm.pat.kind {
                                    self.annotate_pat(user_pat);
                                    self.annotate_expr(arm.body);
                                }
                            }
                        }
                    }
                }
                return;
            }
            if let ExprKind::Match(scrutinee, _, MatchSource::TryDesugar(_)) = expr.kind {
                if let ExprKind::Call(_, [inner]) = scrutinee.kind {
                    self.annotate_expr(inner);
                }
                return;
            }
            if let ExprKind::Loop(blk, _, hir::LoopSource::While, _) = expr.kind {
                for stmt in blk.stmts {
                    self.annotate_stmt(stmt);
                }
                if let Some(ex) = blk.expr {
                    self.annotate_expr(ex);
                }
                return;
            }
            if let ExprKind::If(guard, then_body, _else) = expr.kind {
                if let ExprKind::Let(let_expr) = guard.kind {
                    self.annotate_pat(let_expr.pat);
                    self.annotate_expr(let_expr.init);
                } else {
                    self.annotate_expr(guard);
                }
                self.annotate_expr(then_body);
                return;
            }
            if let ExprKind::Block(blk, _) = expr.kind {
                for stmt in blk.stmts {
                    self.annotate_stmt(stmt);
                }
                if let Some(ex) = blk.expr {
                    self.annotate_expr(ex);
                }
            }
            return;
        }
        match expr.kind {
            ExprKind::Path(QPath::Resolved(_, p)) => {
                let (name, is_func) = match p.res {
                    rustc_hir::def::Res::Def(rustc_hir::def::DefKind::Ctor(..), _) => {
                        let mut name = String::new();
                        for (i, segment) in p.segments.iter().enumerate() {
                            name.push_str(self.tcx.hir_name(segment.hir_id).as_str());
                            if i < p.segments.len() - 1 {
                                name.push_str("::");
                            }
                        }
                        (name, true)
                    }
                    _ => (self.bindings.path_name(p, &self.tcx), false),
                };
                let hash = match p.res {
                    rustc_hir::def::Res::Local(id) => self.cols.binding(id).map(|(h, _)| h),
                    _ if static_of_path(p).is_some() => {
                        self.cols.path_hash(p, self.tcx, self.drawing)
                    }
                    _ => self.drawing.functions.get(&fn_key(&name)).copied(),
                };
                if let Some(hash) = hash {
                    self.annotate_src(name, p.span, is_func, hash);
                }
            }
            ExprKind::Call(fn_expr, fn_args) => match fn_expr.kind {
                ExprKind::Path(QPath::Resolved(
                    _,
                    rustc_hir::Path {
                        res: rustc_hir::def::Res::Def(_, id),
                        ..
                    },
                )) if !id.is_local() && (!crate::text_oracle::v2::enabled() || fn_expr.span.from_expansion()) => match fn_args {
                    [Expr {
                        kind: ExprKind::Call(_, a),
                        ..
                    }] => match a {
                        [_, Expr {
                            kind:
                                ExprKind::AddrOf(
                                    _,
                                    _,
                                    Expr {
                                        kind: ExprKind::Array(x),
                                        ..
                                    },
                                ),
                            ..
                        }] => {
                            for exp in x.iter() {
                                if let Expr {
                                    kind: ExprKind::Call(_, format_args),
                                    ..
                                } = exp
                                {
                                    for arg in format_args.iter() {
                                        self.annotate_expr(arg);
                                    }
                                }
                            }
                        }
                        _ => {}
                    },
                    _ => {
                        if let Some(fn_name) = hirid_to_var_name(fn_expr.hir_id, &self.tcx) {
                            if let Some(&hash) = self.drawing.functions.get(&fn_key(&fn_name)) {
                                self.annotate_src(fn_name, fn_expr.span, true, hash);
                            }
                        }
                        for a in fn_args.iter() {
                            self.annotate_expr(a);
                        }
                    }
                },
                ExprKind::Path(QPath::Resolved(_, p))
                    if matches!(p.res, rustc_hir::def::Res::Local(_))
                        && self.cols.path_hash(p, self.tcx, self.drawing).is_some() =>
                {
                    self.annotate_expr(fn_expr);
                    for a in fn_args.iter() {
                        self.annotate_expr(a);
                    }
                }
                _ => {
                    match hirid_to_var_name(fn_expr.hir_id, &self.tcx) {
                        Some(fn_name) => {
                            if let Some(&hash) = self.drawing.functions.get(&fn_key(&fn_name)) {
                                // The call span includes explicit type arguments.
                                // Colour just the callee and keep the type syntax.
                                let mut token = fn_expr.span;
                                if crate::text_oracle::v2::enabled() {
                                    let tail = match fn_expr.kind {
                                        ExprKind::Path(QPath::Resolved(_, p)) => p.segments.last(),
                                        ExprKind::Path(QPath::TypeRelative(_, s)) => Some(s),
                                        _ => None,
                                    };
                                    if let Some(s) = tail.filter(|s| s.args.is_some()) {
                                        token = s.ident.span;
                                    }
                                }
                                self.annotate_src(fn_name, token, true, hash);
                            }
                        }
                        None => self.annotate_expr(fn_expr),
                    }
                    for a in fn_args.iter() {
                        self.annotate_expr(a);
                    }
                }
            },
            ExprKind::Unary(op @ (hir::UnOp::Neg | hir::UnOp::Not), ex) => {
                self.annotate_expr(ex);
                let call = self.tcx.typeck(expr.hir_id.owner).is_method_call(expr);
                if call {
                    let op_name = match op {
                        hir::UnOp::Neg => "-",
                        _ => "!",
                    };
                    if let Some(&hash) = self.drawing.functions.get(op_name) {
                        let op_span = expr.span.with_hi(expr.span.lo() + BytePos(1));
                        self.annotate_src(op_name.to_owned(), op_span, true, hash);
                    }
                }
            }
            ExprKind::Unary(_, ex) | ExprKind::AddrOf(_, _, ex) | ExprKind::Ret(Some(ex)) => {
                self.annotate_expr(ex);
            }
            ExprKind::Binary(op, exp1, exp2) => {
                self.annotate_expr(exp1);
                self.annotate_expr(exp2);
                let op_name = overloaded_by_value_binop(expr, &self.tcx)
                    .or_else(|| overloaded_comparison(expr, &self.tcx).map(|(op, _)| op));
                if let Some(op_name) = op_name {
                    if let Some(&hash) = self.drawing.functions.get(op_name) {
                        self.annotate_src(op_name.to_owned(), op.span, true, hash);
                    }
                }
            }
            ExprKind::MethodCall(name_and_generic_args, rcvr, args, _) => {
                let fn_name = name_and_generic_args.ident.as_str().to_owned();
                if let Some(&hash) = self.drawing.functions.get(&fn_key(&fn_name)) {
                    self.annotate_src(fn_name, name_and_generic_args.ident.span, true, hash);
                }
                for arg in args.iter() {
                    self.annotate_expr(arg);
                }
                if matches!(rcvr.kind, ExprKind::MethodCall(..)) {
                    self.annotate_expr(rcvr);
                    return;
                }
                if let Some(rcvr_name) = self.cols.place_name(rcvr, self.tcx) {
                    let hash = match rcvr.kind {
                        ExprKind::Path(QPath::Resolved(_, path))
                            if static_of_path(path).is_some() =>
                        {
                            self.cols.path_hash(path, self.tcx, self.drawing)
                        }
                        _ => self.cols.by_name.get(&rcvr_name).copied(),
                    };
                    if let Some(hash) = hash {
                        // The field can be the whole method receiver
                        // in one traversal and an individual field in
                        // another. Both refer to the same expression.
                        let field = (crate::body_columns::event_fields()
                            && matches!(rcvr.kind, ExprKind::Field(..)))
                            .then_some((rcvr.hir_id, true));
                        self.annotate_token(rcvr_name, rcvr.span, false, hash, field);
                    } else {
                        self.annotate_expr(rcvr);
                    }
                } else {
                    self.annotate_expr(rcvr);
                }
            }
            ExprKind::Assign(exp1, exp2, _) => {
                self.annotate_expr(exp1);
                self.annotate_expr(exp2);
            }
            ExprKind::AssignOp(op, exp1, exp2) => {
                self.annotate_expr(exp1);
                self.annotate_expr(exp2);
                let op_name = op.node.as_str();
                if self.tcx.typeck(expr.hir_id.owner).is_method_call(expr) {
                    if let Some(&hash) = self.drawing.functions.get(op_name) {
                        self.annotate_src(op_name.to_owned(), op.span, true, hash);
                    }
                }
            }
            ExprKind::Block(block, _) => {
                for stmt in block.stmts.iter() {
                    self.annotate_stmt(stmt);
                }
                if let Some(ex) = block.expr {
                    self.annotate_expr(ex);
                }
            }
            ExprKind::Struct(_qpath, fields, _) => {
                if expr.span.desugaring_kind().is_some() || expr.span.from_expansion() {
                    return;
                }
                for field in fields.iter() {
                    let column = self
                        .literal_target(expr)
                        .and_then(|t| {
                            self.cols
                                .by_name
                                .get(&format!("{}.{}", t, field.ident.as_str()))
                                .copied()
                        });
                    if let Some(hash) = column
                        .or_else(|| self.id_map.get(field.ident.as_str()).map(|h| *h as u64))
                    {
                        self.annotate_src(field.ident.to_string(), field.ident.span, false, hash);
                    }
                    self.annotate_expr(field.expr);
                }
            }
            ExprKind::Field(exp, ident) => {
                let typed = self.borrowed_field(expr);
                let column = typed.or_else(|| {
                    self.cols.place_name(expr, self.tcx)
                        .and_then(|n| self.cols.by_name.get(&n).copied())
                });
                if let Some(hash) =
                    column.or_else(|| self.id_map.get(ident.as_str()).map(|h| *h as u64))
                {
                    let field = crate::body_columns::event_fields()
                        .then_some((expr.hir_id, column.is_some()));
                    self.annotate_token(ident.to_string(), ident.span, false, hash, field);
                }
                self.annotate_expr(exp);
            }
            ExprKind::DropTemps(exp) => {
                self.annotate_expr(exp);
            }
            ExprKind::If(guard_expr, if_expr, else_expr) => {
                self.annotate_expr(guard_expr);
                self.annotate_expr(if_expr);
                if let Some(e) = else_expr {
                    self.annotate_expr(e);
                }
            }
            ExprKind::Let(let_expr) => {
                self.annotate_pat(let_expr.pat);
                self.annotate_expr(let_expr.init);
            }
            ExprKind::Loop(block, _, _loop_ty, _span) => {
                for stmt in block.stmts.iter() {
                    self.annotate_stmt(stmt);
                }
                if let Some(ex) = block.expr {
                    self.annotate_expr(ex);
                }
            }
            ExprKind::Match(match_expr, arms, _) => {
                self.annotate_expr(match_expr);
                for arm in arms {
                    self.annotate_pat(arm.pat);
                    if let Some(g) = arm.guard {
                        self.annotate_expr(g);
                    }
                    self.annotate_expr(arm.body);
                }
            }
            ExprKind::Tup(expr_list) | ExprKind::Array(expr_list) => {
                for e in expr_list.iter() {
                    self.annotate_expr(e);
                }
            }
            ExprKind::Index(base, index, _) => {
                self.annotate_expr(base);
                self.annotate_expr(index);
            }
            ExprKind::Cast(ex, _) | ExprKind::Repeat(ex, _) | ExprKind::Break(_, Some(ex)) => {
                self.annotate_expr(ex);
            }
            ExprKind::Closure(closure) => {
                let body = self.tcx.hir_body(closure.body);
                for param in body.params {
                    self.annotate_pat(param.pat);
                }
                self.annotate_expr(body.value);
            }
            _ => {}
        }
    }

    fn literal_target(&self, lit: &Expr<'_>) -> Option<String> {
        use rustc_hir::Node;
        match self.tcx.parent_hir_node(lit.hir_id) {
            Node::LetStmt(l) => match l.pat.kind {
                PatKind::Binding(_, hir_id, ..) => {
                    self.cols.binding(hir_id).map(|(_, n)| n.to_owned())
                }
                _ => None,
            },
            Node::Expr(Expr {
                kind: ExprKind::Assign(lhs, rhs, _),
                ..
            }) if rhs.hir_id == lit.hir_id => self.cols.place_name(lhs, self.tcx),
            _ => None,
        }
    }

    fn annotate_local(&mut self, loc: &'tcx LetStmt<'tcx>) {
        match loc.pat.kind {
            PatKind::Binding(_, hir_id, ident, _) => {
                let lhs_var: String = self.bindings.binding_name(&self.tcx, hir_id);
                if let Some((hash, _)) = self.cols.binding(hir_id) {
                    self.annotate_src(lhs_var, ident.span, false, hash);
                }
                if let Some(exp) = loc.init {
                    self.annotate_expr(exp);
                }
            }
            _ => {
                self.annotate_pat(loc.pat);
                if let Some(exp) = loc.init {
                    self.annotate_expr(exp);
                }
            }
        }
        if let Some(els) = loc.els {
            for stmt in els.stmts.iter() {
                self.annotate_stmt(stmt);
            }
            if let Some(ex) = els.expr {
                self.annotate_expr(ex);
            }
        }
    }

    fn annotate_stmt(&mut self, stmt: &'tcx Stmt<'tcx>) {
        if self.dead_code.contains(&stmt.hir_id) {
            return;
        }
        match stmt.kind {
            StmtKind::Let(ref local) => self.annotate_local(local),
            StmtKind::Item(_) => {}
            StmtKind::Expr(exp) | StmtKind::Semi(exp) => self.annotate_expr(exp),
        }
    }

    fn annotate_pat(&mut self, pat: &Pat<'_>) {
        match pat.kind {
            PatKind::Binding(_, hir_id, ident, sub) => {
                let name = self.bindings.binding_name(&self.tcx, hir_id);
                if let Some((hash, _)) = self.cols.binding(hir_id) {
                    self.annotate_src(name, ident.span, false, hash);
                }
                if let Some(p) = sub {
                    self.annotate_pat(p);
                }
            }
            PatKind::Struct(_, fields, _) => {
                for f in fields.iter() {
                    self.annotate_pat(f.pat);
                }
            }
            PatKind::Slice(before, mid, after) => {
                for p in before.iter().chain(mid).chain(after.iter()) {
                    self.annotate_pat(p);
                }
            }
            PatKind::Ref(inner, ..) | PatKind::Box(inner) | PatKind::Deref(inner) => {
                self.annotate_pat(inner);
            }
            PatKind::TupleStruct(_, pat_list, _) | PatKind::Tuple(pat_list, _) => {
                for p in pat_list.iter() {
                    self.annotate_pat(p);
                }
            }
            PatKind::Or(alts) => {
                for p in alts.iter() {
                    self.annotate_pat(p);
                }
            }
            _ => {}
        }
    }
}
