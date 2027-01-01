//! Read the source of a branch refusal from rustc's owner index.
//! The proposed reason (including the absence of a reason) and the
//! two membership failures are deliberately not inputs to this walk.
mod expressions;
mod holders;
use super::{fragment, File, Notice, Site};
use crate::steps::Obstacle;
use rustc_hir::{
    self as hir,
    def::{CtorKind, CtorOf, DefKind, Res},
    def_id::{DefId, LocalDefId},
    ExprKind as E, Node, PatKind as P,
};
use rustc_middle::ty::{self, TyCtxt, TypeckResults};
use rustc_span::Span;
use std::collections::HashSet;

struct Index<'a, 'tcx> {
    file: &'a File,
    expanded: HashSet<rustc_span::ExpnId>,
    at: &'a dyn Fn(Span) -> Option<Site>,
    types: &'tcx TypeckResults<'tcx>,
    tcx: TyCtxt<'tcx>,
    body: &'tcx hir::Body<'tcx>,
    independent: Option<Obstacle>,
    positions: std::collections::HashMap<hir::HirId, usize>,
    result: Option<Obstacle>,
}

pub(super) fn find(
    tcx: TyCtxt<'_>,
    file: &File,
    def: LocalDefId,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Option<Obstacle> {
    use hir::GenericParamKind::*;
    use Notice::*;
    let Node::Item(top) = tcx.hir_node_by_def_id(def) else {
        return None;
    };
    let hir::ItemKind::Fn { generics, .. } = top.kind else {
        return None;
    };
    let body = tcx.hir_body_owned_by(def).value;
    let positions = match body.kind {
        E::Block(root, _) => root
            .stmts
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let op = match s.kind {
                    hir::StmtKind::Let(l) => l.init?,
                    hir::StmtKind::Semi(e) | hir::StmtKind::Expr(e) => e,
                    _ => return None,
                };
                Some((op.hir_id, i))
            })
            .chain(root.expr.map(|e| (e.hir_id, root.stmts.len())))
            .collect(),
        _ => Default::default(),
    };
    let mut index = Index {
        file,
        expanded: HashSet::new(),
        positions,
        at: locate,
        types: tcx.typeck(def),
        tcx,
        body: tcx.hir_body_owned_by(def),
        independent: None,
        result: None,
    };
    let mut choices = false;
    for n in tcx.hir_owner_nodes(top.owner_id).nodes.iter() {
        match n.node {
            Node::LetStmt(l)
                if matches!(l.source, hir::LocalSource::Normal)
                    && tcx.hir_enclosing_body_owner(l.hir_id) == def =>
            {
                index.reference(l);
                if let P::Struct(..) | P::TupleStruct(..) | P::Slice(..) | P::Tuple(..) = l.pat.kind
                {
                    index.add(Destructure, l.pat.span);
                }
            }
            Node::Expr(e) if tcx.hir_enclosing_body_owner(e.hir_id) == def => {
                if e.span.from_expansion() {
                    index.expansion(e);
                    if matches!(e.kind, E::Loop(..)) {
                        let outer = e.span.ctxt().outer_expn_data();
                        if matches!(
                            outer.kind,
                            rustc_span::ExpnKind::Desugaring(rustc_span::DesugaringKind::ForLoop)
                        ) {
                            index.add(Loop, outer.call_site)
                        }
                    }
                    continue;
                }
                index.operand(e);
                index.expression(e);
                match e.kind {
                    E::Loop(..) => index.add(Loop, e.span),
                    E::Ret(..) if !terminal(e, body) => index.add(EarlyReturn, e.span),
                    E::Binary(op, ..) => match op.node {
                        hir::BinOpKind::Or => index.add(Or, op.span),
                        hir::BinOpKind::And => index.add(And, op.span),
                        _ => {}
                    },
                    E::If(test, ..) => {
                        choices |= locate(e.span)
                            .and_then(|s| fragment(file, s))
                            .is_some_and(starts_if);
                        if let E::Let(l) = test.kind {
                            index.pattern(l.pat);
                            if let P::Wild = l.pat.kind {
                                index.add(IfWildcard, l.pat.span)
                            }
                        }
                    }
                    E::Match(scrutinee, arms, source)
                        if matches!(
                            source,
                            hir::MatchSource::Normal | hir::MatchSource::Postfix
                        ) =>
                    {
                        choices = true;
                        index.dispatch(e, scrutinee, arms);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if !choices {
        return index.independent;
    }
    for param in generics.params {
        if let Lifetime {
            kind: hir::LifetimeParamKind::Explicit,
        } = param.kind
        {
            index.add(NamedLifetime, param.span)
        } else if matches!(
            param.kind,
            Const { .. }
                | Type {
                    synthetic: false,
                    ..
                }
        ) {
            index.add(Generic, param.span)
        }
    }
    index.result
}

fn starts_if(text: &str) -> bool {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let mut i = 0;
    for token in tokenize(text, FrontmatterAllowed::No) {
        let start = i;
        i += token.len as usize;
        match token.kind {
            K::Whitespace | K::OpenParen | K::LineComment { .. } | K::BlockComment { .. } => {
                continue
            }
            K::Ident => return &text[start..i] == "if",
            _ => return false,
        }
    }
    false
}

fn terminal(ret: &hir::Expr<'_>, body: &hir::Expr<'_>) -> bool {
    let E::Block(b, _) = body.kind else {
        return false;
    };
    if let Some(tail) = b.expr {
        return ret.hir_id == tail.hir_id;
    }
    b.stmts.last().is_some_and(|s| {
        matches!(s.kind,
        hir::StmtKind::Semi(last) | hir::StmtKind::Expr(last) if last.hir_id == ret.hir_id)
    })
}

#[derive(Eq, PartialEq, Hash)]
enum Test {
    Number(u128, bool),
    Constructor(DefId),
}

impl Index<'_, '_> {
    fn add(&mut self, kind: Notice, at: Span) {
        if at.from_expansion() || at.is_empty() {
            return;
        }
        let Some(site) = (self.at)(at) else { return };
        let next = Obstacle { kind, site };
        let earlier = |old| {
            [old, Some(next)]
                .into_iter()
                .flatten()
                .min_by_key(|x| (x.site.start, x.site.end, x.kind))
        };
        if matches!(kind, Notice::And | Notice::Or | Notice::SecondReference) {
            self.independent = earlier(self.independent)
        }
        self.result = earlier(self.result);
    }

    fn pattern(&mut self, p: &hir::Pat<'_>) -> Option<Test> {
        use Notice::*;
        let mut binds = false;
        p.each_binding(|_, _, _, _| binds = true);
        if binds {
            self.add(PatternBinding, p.span);
            return None;
        }
        let fields = match p.kind {
            P::TupleStruct(_, args, _) => args.len(),
            P::Struct(_, fields, _) => fields.len(),
            _ => 0,
        };
        if fields > 0 {
            self.add(PatternFields, p.span)
        }
        match p.kind {
            P::Range(..) => self.add(PatternRange, p.span),
            P::Or(..) => self.add(PatternOr, p.span),
            P::Expr(expr) => match expr.kind {
                hir::PatExprKind::Path(q) => {
                    if let Res::Def(kind, id) = self.types.qpath_res(&q, expr.hir_id) {
                        match kind {
                            DefKind::Ctor(CtorOf::Variant, CtorKind::Const) => {
                                return Some(Test::Constructor(id))
                            }
                            DefKind::AssocConst { .. } | DefKind::Const { .. } => {
                                self.add(PatternConstant, p.span)
                            }
                            _ => {}
                        }
                    }
                }
                hir::PatExprKind::Lit { lit, negated } => {
                    use rustc_ast::LitKind as L;
                    let value = match lit.node {
                        L::Bool(v) => v as u128,
                        L::Char(v) => v as u128,
                        L::Byte(v) => v as u128,
                        L::Int(v, _) => v.0,
                        _ => return None,
                    };
                    return Some(Test::Number(value, negated && value > 0));
                }
            },
            _ => {}
        }
        None
    }

    fn dispatch(&mut self, whole: &hir::Expr<'_>, input: &hir::Expr<'_>, arms: &[hir::Arm<'_>]) {
        use Notice::*;
        let subject = self.types.expr_ty(input);
        let mut earlier = HashSet::new();
        let mut covered = false;
        for a in arms {
            let p = a.pat;
            if let Some(g) = a.guard {
                self.add(Guard, g.span);
                continue;
            }
            let test = self.pattern(p);
            if arms.len() == 1 {
                if test.is_some() {
                    self.add(SingleCase, p.span)
                }
                if let P::Wild = p.kind {
                    if !self.types.expr_ty(whole).is_unit() {
                        self.add(WildValue, p.span)
                    }
                    let local = match input.kind {
                        E::Path(q) => {
                            matches!(self.types.qpath_res(&q, input.hir_id), Res::Local(_))
                        }
                        _ => false,
                    };
                    if !local {
                        self.add(WildSubject, input.span)
                    }
                }
                continue;
            }
            if covered {
                self.add(CoveredArm, p.span);
                continue;
            }
            let Some(t) = test else {
                covered = matches!(p.kind, P::Wild);
                continue;
            };
            if !earlier.insert(t) {
                self.add(CoveredArm, p.span);
                continue;
            }
            // Check the identities of the alternatives, and that these
            // suffice in this crate. Scan a variant list at most once,
            // when the number of distinct selectors reaches its length.
            covered = match subject.kind() {
                ty::Bool => [0, 1]
                    .iter()
                    .all(|&v| earlier.contains(&Test::Number(v, false))),
                ty::Adt(d, _) if d.is_enum() => {
                    (d.did().is_local() || !d.is_variant_list_non_exhaustive())
                        && earlier.len() == d.variants().len()
                        && d.variants().iter().all(|v| {
                            v.ctor_def_id()
                                .is_some_and(|id| earlier.contains(&Test::Constructor(id)))
                        })
                }
                _ => false,
            };
        }
    }
}
