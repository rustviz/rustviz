//! A construct-specific notice is a positive claim even without a
//! history. Recover the exact HIR occurrence at the reported bytes.
//! No source Positions, slot numbers or lowered exclusions enter.
use super::*;
use crate::steps::Reason;
use rustc_hir::{
    self as hir,
    def::Res,
    intravisit::{self, Visitor},
    ExprKind as E, PatKind as P,
};
use rustc_middle::ty::{TyCtxt, TypeckResults};
use rustc_span::Span;
use std::collections::HashMap;

pub(super) fn drop_call(
    tcx: TyCtxt<'_>,
    types: &TypeckResults<'_>,
    file: &File,
    locate: &dyn Fn(Span) -> Option<Site>,
    f: &hir::Expr<'_>,
) -> bool {
    let E::Path(hir::QPath::Resolved(_, path)) = f.kind else {
        return false;
    };
    let Some(name) = path.segments.last().map(|s| s.ident) else {
        return false;
    };
    let rustc_middle::ty::FnDef(id, _) = *types.expr_ty(f).kind() else {
        return false;
    };
    !id.is_local()
        && tcx.crate_name(id.krate).as_str() == "core"
        && tcx.get_diagnostic_item(rustc_span::sym::mem_drop) == Some(id)
        && matches!(
            locate(name.span).and_then(|s| fragment(file, s)),
            Some("drop" | "r#drop")
        )
}

// Only the list arm of the standard macro uses the private
// constructor, even when the repetition count happens to be zero.
pub(super) fn vector(
    tcx: TyCtxt<'_>,
    types: &TypeckResults<'_>,
    file: &File,
    locate: &dyn Fn(Span) -> Option<Site>,
    e: &hir::Expr<'_>,
) -> Option<(Notice, Span)> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let E::Call(func, args) = e.kind else {
        return None;
    };
    let inv = crate::steps::lowered::invocation::vector(tcx, e.span).ok()??;
    let rustc_middle::ty::FnDef(call, _) = *types.expr_ty(func).kind() else {
        return None;
    };
    let id = inv.id.expn_data().macro_def_id?;
    if id.krate != call.krate {
        return None;
    }
    let (item, notice) = match args {
        [_] => ("box_assume_init_into_vec_unsafe", Notice::VectorElements),
        [_, _] => ("vec_from_elem", Notice::VectorRepeat),
        _ => return None,
    };
    if tcx.get_diagnostic_item(rustc_span::Symbol::intern(item)) != Some(call) {
        return None;
    }
    let text = fragment(file, locate(inv.span)?)?;
    let mut i = 0;
    let mut previous = "";
    for token in tokenize(text, FrontmatterAllowed::No) {
        let start = i;
        i += token.len as usize;
        match token.kind {
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => {}
            K::Bang => return matches!(previous, "vec" | "r#vec").then_some((notice, inv.span)),
            _ => previous = &text[start..i],
        }
    }
    None
}

struct Scan<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    file: &'a File,
    locate: &'a dyn Fn(Span) -> Option<Site>,
    site: Site,
    reason: Reason,
    types: &'tcx TypeckResults<'tcx>,
    initialized: HashMap<hir::HirId, Vec<hir::HirId>>,
    argument: bool,
    direct: Option<(hir::HirId, bool)>,
    found: bool,
}

impl<'tcx> Scan<'_, 'tcx> {
    fn at(&self, span: Span) -> bool {
        !span.from_expansion() && (self.locate)(span) == Some(self.site)
    }

    fn braces(&self, e: &hir::Expr<'_>) -> bool {
        let E::Block(block, _) = e.kind else {
            return false;
        };
        self.at(e.span)
            && !block.span.from_expansion()
            && (self.locate)(block.span).is_some_and(|at| {
                let Some(s) = fragment(self.file, at) else {
                    return false;
                };
                at.start >= self.site.start
                    && at.end <= self.site.end
                    && s.starts_with('{')
                    && s.ends_with('}')
            })
    }

    fn pattern(&mut self, p: &hir::Pat<'_>) {
        if !self.at(p.span) {
            return;
        }
        let mut binds = false;
        p.each_binding(|_, _, _, _| binds = true);
        self.found |= match self.reason {
            Reason::PatternBinding => binds,
            Reason::PatternFields if !binds => match p.kind {
                P::Struct(_, fields, _) => !fields.is_empty(),
                P::TupleStruct(_, fields, _) => !fields.is_empty(),
                _ => false,
            },
            _ => false,
        };
    }

    // Recover the arm selections enclosing an occurrence directly
    // from the parent links. Two installations can occur on one
    // visit iff they agree on each choice that encloses both.
    fn arms(&self, mut child: hir::HirId) -> impl Iterator<Item = (hir::HirId, hir::HirId)> + 'tcx {
        self.tcx
            .hir_parent_iter(child)
            .filter_map(move |(id, parent)| {
                let part = child;
                child = id;
                let hir::Node::Expr(e) = parent else {
                    return None;
                };
                let (E::If(test, ..) | E::Match(test, ..)) = e.kind else {
                    return None;
                };
                (part != test.hir_id).then_some((id, part))
            })
    }

    fn write(&mut self, id: hir::HirId, here: hir::HirId, at: Span) {
        if self.reason != Reason::SecondReference
            || !self.types.node_type_opt(id).is_some_and(|t| t.is_ref())
        {
            return;
        }
        if self.at(at) {
            let decisions: HashMap<_, _> = self.arms(here).collect();
            self.found = self.initialized.get(&id).is_some_and(|prior| {
                prior.iter().any(|&earlier| {
                    self.arms(earlier)
                        .all(|(k, a)| decisions.get(&k).is_none_or(|&b| a == b))
                })
            });
        }
        self.initialized.entry(id).or_default().push(here);
    }

    // A whole argument loses its result position when the call
    // is already an operand. Check that enclosing role, including
    // the difference between x = f(...); and let t = x = f(...);.
    fn operand(&self, e: &hir::Expr<'_>) -> bool {
        let mut child = e.hir_id;
        let mut assignment = false;
        for (id, node) in self.tcx.hir_parent_iter(e.hir_id) {
            match node {
                hir::Node::Expr(x) => match x.kind {
                    E::Binary(..) | E::Unary(..) | E::AssignOp(..) => return true,
                    E::If(test, ..) | E::Match(test, ..) if child == test.hir_id => return true,
                    E::Assign(_, rhs, _) if child == rhs.hir_id => {
                        let ty = self.types.expr_ty(rhs);
                        if ty.is_ref()
                            || ty.is_unit()
                            || !matches!(
                                rhs.kind,
                                E::Call(..) | E::MethodCall(..) | E::If(..) | E::Match(..)
                            )
                        {
                            return true;
                        }
                        assignment = true;
                    }
                    E::Ret(..) if assignment => return true,
                    _ => {}
                },
                hir::Node::LetStmt(_) if assignment => return true,
                hir::Node::Stmt(_) => assignment = false,
                hir::Node::Item(_) => break,
                _ => {}
            }
            child = id;
        }
        false
    }

    fn choice(&mut self, e: &hir::Expr<'_>, keyword: &str) {
        use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
        use Reason::*;
        if !self.at(e.span) {
            return;
        }
        // Leading grouping and postfix match are allowed. No word
        // inside a comment, a literal or an identifier can stand in.
        let Some(text) = fragment(self.file, self.site) else {
            return;
        };
        let mut i = 0;
        if !tokenize(text, FrontmatterAllowed::No).any(|t| {
            let start = i;
            i += t.len as usize;
            t.kind == K::Ident && &text[start..i] == keyword
        }) {
            return;
        }
        let immediate = self.direct == Some((e.hir_id, true));
        self.found |= match (keyword, self.reason) {
            ("if", If) | ("match", Match) => true,
            ("if", IfWithReference) | ("match", MatchWithReference) => immediate,
            ("if", IfArgument) | ("match", MatchArgument) => {
                !immediate
                    && (self.argument
                        || (self.direct == Some((e.hir_id, false))
                            && (self.types.expr_ty(e).is_unit() || self.operand(e))))
            }
            _ => false,
        };
    }
}

impl<'tcx> Visitor<'tcx> for Scan<'_, 'tcx> {
    fn visit_local(&mut self, l: &'tcx hir::LetStmt<'tcx>) {
        intravisit::walk_local(self, l);
        if let (Some(_), P::Binding(_, id, ..)) = (l.init, l.pat.kind) {
            self.write(id, id, l.pat.span);
        }
    }

    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if self.found {
            return;
        }
        // Only the list notice uses a generated callee as evidence.
        // Its expansion must lead back to the exact written invocation.
        if self.reason == Reason::VectorElements {
            self.found = vector(self.tcx, self.types, self.file, self.locate, e)
                .is_some_and(|(why, span)| why == Notice::VectorElements && self.at(span));
            if !self.found {
                intravisit::walk_expr(self, e);
            }
            return;
        }
        if e.span.from_expansion() {
            return;
        }
        match e.kind {
            E::Call(f, _) if self.reason == Reason::DropCall => {
                self.found =
                    self.at(f.span) && drop_call(self.tcx, self.types, self.file, self.locate, f);
            }
            E::Block(..) if self.reason == Reason::MutableBlock => {
                self.found = self.braces(e)
                    && matches!(self.types.expr_ty(e).kind(), rustc_middle::ty::Ref(_,_,m) if m.is_mut());
            }
            E::If(..) => self.choice(e, "if"),
            E::Match(_, arms, hir::MatchSource::Normal | hir::MatchSource::Postfix) => {
                self.choice(e, "match");
                for a in arms {
                    self.pattern(a.pat)
                }
            }
            E::Let(l) => self.pattern(l.pat),
            E::Call(_, args) | E::MethodCall(_, _, args, _) => {
                let takes_reference = args
                    .iter()
                    .any(|arg| self.types.expr_ty_adjusted(arg).is_ref())
                    || matches!(e.kind,E::MethodCall(_,base,..)if self.types.expr_ty_adjusted(base).is_ref());
                let saved = (self.argument, self.direct);
                for arg in args {
                    self.argument = saved.0
                        || !matches!(
                            arg.kind,
                            E::If(..)
                                | E::Match(
                                    _,
                                    _,
                                    hir::MatchSource::Normal | hir::MatchSource::Postfix
                                )
                        );
                    self.direct = Some((arg.hir_id, takes_reference));
                    self.visit_expr(arg);
                }
                (self.argument, self.direct) = saved;
                return;
            }
            E::Assign(_, rhs, _) | E::AssignOp(_, _, rhs)
                if self.reason == Reason::BlockAssignment && self.at(rhs.span) =>
            {
                self.found = self.braces(rhs);
            }
            E::Assign(place, rhs, _) => {
                self.visit_expr(rhs);
                if let E::Path(ref path) = place.kind {
                    if let Res::Local(id) = self.types.qpath_res(path, place.hir_id) {
                        self.write(id, place.hir_id, place.span);
                    }
                }
                return;
            }
            _ => {}
        }
        if !self.found {
            intravisit::walk_expr(self, e)
        }
    }
}

pub(super) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    r: &Record,
    locate: &dyn Fn(Span) -> Option<Site>,
) -> Result<()> {
    let Err(e) = &r.written else { return Ok(()) };
    match e.reason {
        Reason::ImplItem => {
            ensure!(
                matches!(tcx.hir_node_by_def_id(r.def), hir::Node::ImplItem(_)),
                "wrong enclosing item"
            );
            return Ok(());
        }
        Reason::If
        | Reason::Match
        | Reason::MutableBlock
        | Reason::DropCall
        | Reason::VectorElements
        | Reason::BlockAssignment
        | Reason::IfArgument
        | Reason::MatchArgument
        | Reason::IfWithReference
        | Reason::MatchWithReference
        | Reason::SecondReference
        | Reason::PatternBinding
        | Reason::PatternFields => {}
        _ => return Ok(()),
    }
    let mut scan = Scan {
        tcx,
        file,
        locate,
        site: e.site.context("no construct site")?,
        reason: e.reason,
        types: tcx.typeck(r.def),
        argument: false,
        direct: None,
        initialized: HashMap::new(),
        found: false,
    };
    let body = tcx.hir_body_owned_by(r.def);
    for p in body.params {
        if let P::Binding(_, id, ..) = p.pat.kind {
            scan.write(id, id, p.span)
        }
    }
    scan.visit_expr(body.value);
    ensure!(scan.found, "no source witness for {:?}", e.reason);
    Ok(())
}
