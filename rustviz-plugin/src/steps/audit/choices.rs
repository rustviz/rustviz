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
use std::collections::HashSet;

struct Scan<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    file: &'a File,
    locate: &'a dyn Fn(Span) -> Option<Site>,
    site: Site,
    reason: Reason,
    types: &'tcx TypeckResults<'tcx>,
    initialized: HashSet<hir::HirId>,
    argument: bool,
    direct: Option<(hir::HirId, bool)>,
    found: bool,
}

impl Scan<'_, '_> {
    fn at(&self, span: Span) -> bool {
        !span.from_expansion() && (self.locate)(span) == Some(self.site)
    }

    fn drop_call(&self, f: &hir::Expr<'_>) -> bool {
        use rustc_middle::ty;
        let E::Path(hir::QPath::Resolved(_, path)) = f.kind else {
            return false;
        };
        if !self.at(f.span) {
            return false;
        }
        let Some(name) = path.segments.last().map(|s| s.ident) else {
            return false;
        };
        let ty::FnDef(id, _) = *self.types.expr_ty(f).kind() else {
            return false;
        };
        !id.is_local()
            && self.tcx.crate_name(id.krate).as_str() == "core"
            && self.tcx.get_diagnostic_item(rustc_span::sym::mem_drop) == Some(id)
            && matches!(
                (self.locate)(name.span).and_then(|s| fragment(self.file, s)),
                Some("drop" | "r#drop")
            )
    }

    // On the pin only the list arm of the standard macro calls
    // this function. Its identity distinguishes both an empty
    // invocation and repetition, even with a zero count.
    fn vector_elements(&self, e: &hir::Expr<'_>) -> bool {
        use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
        let E::Call(func, [_]) = e.kind else {
            return false;
        };
        let data = e.span.ctxt().outer_expn_data();
        let Some(id) = data.macro_def_id else {
            return false;
        };
        if id.is_local()
            || data.parent != rustc_span::ExpnId::root()
            || data.call_site.from_expansion()
            || (self.locate)(data.call_site) != Some(self.site)
            || self.tcx.crate_name(id.krate).as_str() != "alloc"
            || self
                .tcx
                .get_diagnostic_item(rustc_span::Symbol::intern("vec_macro"))
                != Some(id)
        {
            return false;
        }
        let rustc_middle::ty::FnDef(call, _) = *self.types.expr_ty(func).kind() else {
            return false;
        };
        let list = rustc_span::Symbol::intern("box_assume_init_into_vec_unsafe");
        if call.krate != id.krate || self.tcx.get_diagnostic_item(list) != Some(call) {
            return false;
        }
        let Some(text) = fragment(self.file, self.site) else {
            return false;
        };
        let mut i = 0;
        let mut previous = "";
        let tokens = tokenize(text, FrontmatterAllowed::No).filter_map(|t| {
            let start = i;
            i += t.len as usize;
            match t.kind {
                K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => None,
                _ => Some((t.kind, &text[start..i])),
            }
        });
        for (kind, text) in tokens {
            if kind == K::Bang {
                return matches!(previous, "vec" | "r#vec");
            }
            previous = text;
        }
        false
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

    fn write(&mut self, id: hir::HirId, at: Span) {
        if self.reason == Reason::SecondReference
            && self.types.node_type_opt(id).is_some_and(|t| t.is_ref())
            && !self.initialized.insert(id)
            && self.at(at)
        {
            self.found = true;
        }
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

    fn choice(&mut self, e: &hir::Expr<'_>, keyword: &str, several: bool) {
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
            (_, SecondReference) => several && self.types.expr_ty(e).is_ref(),
            _ => false,
        };
    }
}

impl<'tcx> Visitor<'tcx> for Scan<'_, 'tcx> {
    fn visit_local(&mut self, l: &'tcx hir::LetStmt<'tcx>) {
        intravisit::walk_local(self, l);
        if let (Some(_), P::Binding(_, id, ..)) = (l.init, l.pat.kind) {
            self.write(id, l.pat.span);
        }
    }

    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if self.found {
            return;
        }
        // Only the list notice uses a generated callee as evidence.
        // Its expansion must lead back to the exact written invocation.
        if self.reason == Reason::VectorElements {
            self.found = self.vector_elements(e);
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
                self.found = self.drop_call(f);
            }
            E::Block(..) if self.reason == Reason::MutableBlock => {
                self.found = self.braces(e)
                    && matches!(self.types.expr_ty(e).kind(), rustc_middle::ty::Ref(_,_,m) if m.is_mut());
            }
            E::If(_, _, other) => self.choice(e, "if", other.is_some()),
            E::Match(_, arms, hir::MatchSource::Normal | hir::MatchSource::Postfix) => {
                self.choice(e, "match", arms.len() >= 2);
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
                        self.write(id, place.span);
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
        initialized: HashSet::new(),
        found: false,
    };
    let body = tcx.hir_body_owned_by(r.def);
    for p in body.params {
        if let P::Binding(_, id, ..) = p.pat.kind {
            scan.write(id, p.span)
        }
    }
    scan.visit_expr(body.value);
    ensure!(scan.found, "no source witness for {:?}", e.reason);
    Ok(())
}
