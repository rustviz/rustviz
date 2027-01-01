//! Positive witnesses for notices. Some obstructions suffice even
//! without a written if or match. Keep that minimum separately.
//!
//! The membership reader is entitled to stop, e.g. at the type of
//! an enclosing block. Look for a sufficient obstacle in source
//! order, even when membership never reached that part of the body.
//! Do not enter another function, closure or anonymous constant.
mod expressions;
mod holders;
use super::{words::Notice, File, LocalDefId, Obstacle, Span, TyCtxt};
use rustc_hir::{
    self as hir,
    def::{CtorKind, CtorOf, DefKind, Res},
    def_id::DefId,
    intravisit::{self, Visitor},
    ExprKind as E, PatKind as P,
};
use rustc_middle::ty::{self, TypeckResults};
use std::collections::HashSet;

pub(super) fn first(tcx: TyCtxt<'_>, file: &File, def: LocalDefId) -> Option<Obstacle> {
    let hir::Node::Item(item) = tcx.hir_node_by_def_id(def) else {
        return None;
    };
    let hir::ItemKind::Fn { generics, .. } = item.kind else {
        return None;
    };
    let body = tcx.hir_body_owned_by(def);
    let mut inputs = HashSet::new();
    let mut parameters = HashSet::new();
    for arg in body.params {
        arg.pat.each_binding(|_, id, _, _| {
            inputs.insert(id);
        });
        if let P::Binding(_, _, name, None) = arg.pat.kind {
            parameters.insert(name.name);
        }
    }
    let mut scan = Search {
        tcx,
        nesting: Default::default(),
        expanded: HashSet::new(),
        file,
        inputs,
        parameters,
        initialized: body
            .params
            .iter()
            .filter_map(|p| holders::binding(p.pat))
            .collect(),
        part: false,
        independent: None,
        types: tcx.typeck(def),
        choice: false,
        first: None,
        last: None,
    };
    for p in generics.params {
        match p.kind {
            hir::GenericParamKind::Lifetime {
                kind: hir::LifetimeParamKind::Explicit,
            } => scan.record(p.span, Notice::NamedLifetime),
            hir::GenericParamKind::Type {
                synthetic: false, ..
            }
            | hir::GenericParamKind::Const { .. } => scan.record(p.span, Notice::Generic),
            _ => {}
        }
    }
    if let E::Block(block, _) = body.value.kind {
        scan.holders(block);
        scan.last = block
            .expr
            .or_else(|| match block.stmts.last()?.kind {
                hir::StmtKind::Semi(e) | hir::StmtKind::Expr(e) => Some(e),
                _ => None,
            })
            .map(|e| e.hir_id);
    }
    scan.visit_expr(body.value);
    if scan.choice {
        scan.first
    } else {
        scan.independent
    }
}

struct Search<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    nesting: expressions::Nesting,
    expanded: HashSet<rustc_span::ExpnId>,
    file: &'a File,
    inputs: HashSet<hir::HirId>,
    parameters: HashSet<rustc_span::Symbol>,
    initialized: HashSet<hir::HirId>,
    part: bool,
    independent: Option<Obstacle>,
    types: &'tcx TypeckResults<'tcx>,
    choice: bool,
    first: Option<Obstacle>,
    last: Option<hir::HirId>,
}

// A repeated key is sufficient for a repeated pattern. For
// integers we need only exact duplicates of the signed magnitude,
// including different radices, separators and suffixes.
#[derive(PartialEq, Eq, Hash)]
enum Case {
    Scalar(bool, u128),
    Variant(DefId),
}

impl Search<'_, '_> {
    fn record(&mut self, at: Span, kind: Notice) {
        if let Ok(site) = self.file.written(at) {
            if site.start >= site.end {
                return;
            }
            let insert = |slot: &mut Option<Obstacle>| {
                if slot.is_none_or(|o| {
                    (site.start, site.end, kind) < (o.site.start, o.site.end, o.kind)
                }) {
                    *slot = Some(Obstacle { site, kind })
                }
            };
            if matches!(kind, Notice::SecondReference | Notice::And | Notice::Or) {
                insert(&mut self.independent)
            }
            insert(&mut self.first);
        }
    }

    fn pattern(&mut self, pat: &hir::Pat<'_>) -> Option<Case> {
        use rustc_ast::LitKind::*;
        use Notice::*;
        if !pat.walk_short(|q| !matches!(q.kind, P::Binding(..))) {
            self.record(pat.span, PatternBinding);
            return None;
        }
        let reason = match pat.kind {
            P::Or(_) => PatternOr,
            P::Range(..) => PatternRange,
            P::TupleStruct(_, ps, _) if !ps.is_empty() => PatternFields,
            P::Struct(_, fs, _) if !fs.is_empty() => PatternFields,
            P::Expr(p) => match p.kind {
                hir::PatExprKind::Path(q) => match self.types.qpath_res(&q, p.hir_id) {
                    Res::Def(DefKind::Const { .. } | DefKind::AssocConst { .. }, _) => {
                        PatternConstant
                    }
                    Res::Def(DefKind::Ctor(CtorOf::Variant, CtorKind::Const), id) => {
                        return Some(Case::Variant(id))
                    }
                    _ => return None,
                },
                hir::PatExprKind::Lit { lit, negated } => {
                    let bits = match lit.node {
                        Int(n, _) => n.0,
                        Byte(b) => u128::from(b),
                        Char(c) => u128::from(c),
                        Bool(b) => u128::from(b),
                        _ => return None,
                    };
                    return Some(Case::Scalar(negated && bits != 0, bits));
                }
            },
            _ => return None,
        };
        self.record(pat.span, reason);
        None
    }

    fn cases(&mut self, e: &hir::Expr<'_>, input: &hir::Expr<'_>, arms: &[hir::Arm<'_>]) {
        use Notice::*;
        if let [a] = arms {
            if a.guard.is_none() && matches!(a.pat.kind, P::Wild) {
                if !matches!(input.kind, E::Path(ref q) if matches!(self.types.qpath_res(q, input.hir_id), Res::Local(_)))
                {
                    self.record(input.span, WildSubject);
                }
                if !self.types.expr_ty(e).is_unit() {
                    self.record(a.pat.span, WildValue);
                }
            }
        }
        let domain = match self.types.expr_ty(input).kind() {
            ty::Bool => Some(2),
            // For an open enum in another crate even the complete list
            // of today's variants leaves a case for the wildcard.
            ty::Adt(d, _) if d.is_enum() && !d.variant_list_has_applicable_non_exhaustive() => {
                Some(d.variants().len())
            }
            _ => None,
        };
        let mut seen = HashSet::new();
        let mut covered = false;
        for a in arms {
            if let Some(guard) = a.guard {
                self.record(guard.span, Guard);
                continue;
            }
            let p = a.pat;
            let key = self.pattern(p);
            if covered {
                self.record(p.span, CoveredArm);
            } else if let Some(k) = key {
                if arms.len() == 1 {
                    self.record(p.span, SingleCase);
                } else if !seen.insert(k) {
                    self.record(p.span, CoveredArm);
                }
                covered = domain == Some(seen.len());
            } else if matches!(p.kind, P::Wild) {
                covered = true;
            }
        }
    }
}

impl<'tcx> Visitor<'tcx> for Search<'_, 'tcx> {
    fn visit_local(&mut self, l: &'tcx hir::LetStmt<'tcx>) {
        if matches!(l.source, hir::LocalSource::Normal)
            && matches!(
                l.pat.kind,
                P::Tuple(..) | P::Struct(..) | P::TupleStruct(..) | P::Slice(..)
            )
        {
            self.record(l.pat.span, Notice::Destructure);
        }
        self.binding(l);
        if let Some(e) = l.init {
            if !e.span.from_expansion() {
                if let E::Assign(_, rhs, _) = e.kind {
                    self.nesting.assignment.insert(rhs.hir_id);
                }
            }
        }
        intravisit::walk_local(self, l);
    }

    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        let enclosing = self.nesting.inside;
        if e.span.from_expansion() {
            self.expansion(e);
        }
        self.nest(e);
        self.expression(e);
        self.nesting.inside = enclosing;
    }
}

impl<'tcx> Search<'_, 'tcx> {
    fn expression(&mut self, e: &'tcx hir::Expr<'tcx>) {
        use Notice::*;
        // Peel precisely the for-loop lowering. A further macro
        // boundary is not evidence of a written loop.
        if let E::Loop(_, _, hir::LoopSource::ForLoop, _) = e.kind {
            if e.span.is_desugaring(rustc_span::DesugaringKind::ForLoop) {
                self.record(e.span.ctxt().outer_expn_data().call_site, Loop);
            }
        }
        if !e.span.from_expansion() {
            self.address(e);
            match e.kind {
                E::Call(f, args) => {
                    self.visit_expr(f);
                    self.arguments(args, false);
                    return;
                }
                E::MethodCall(_, base, args, _) => {
                    self.visit_expr(base);
                    self.arguments(args, self.types.expr_ty_adjusted(base).is_ref());
                    return;
                }
                E::If(cond, ..) => {
                    self.choice |= self
                        .file
                        .ungrouped(e)
                        .is_ok_and(|s| self.file.snippet(s).starts_with("if"));
                    if let E::Let(l) = cond.kind {
                        if matches!(l.pat.kind, P::Wild) {
                            self.record(l.pat.span, IfWildcard);
                        }
                        self.pattern(l.pat);
                    }
                }
                E::Match(input, arms, hir::MatchSource::Normal | hir::MatchSource::Postfix) => {
                    self.choice = true;
                    self.cases(e, input, arms);
                }
                E::Binary(op, ..) if op.node == hir::BinOpKind::And => self.record(op.span, And),
                E::Binary(op, ..) if op.node == hir::BinOpKind::Or => self.record(op.span, Or),
                E::Ret(_) if Some(e.hir_id) != self.last => self.record(e.span, EarlyReturn),
                E::Loop(..) => self.record(e.span, Loop),
                _ => {}
            }
        }
        intravisit::walk_expr(self, e);
    }
}
