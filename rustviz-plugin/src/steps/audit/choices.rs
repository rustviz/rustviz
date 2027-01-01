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
            ("if", IfArgument) | ("match", MatchArgument) => self.argument && !immediate,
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
        if e.span.from_expansion() || self.found {
            return;
        }
        match e.kind {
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
                self.argument = true;
                for arg in args {
                    self.direct = Some((arg.hir_id, takes_reference));
                    self.visit_expr(arg);
                }
                (self.argument, self.direct) = saved;
                return;
            }
            E::Assign(_, rhs, _) | E::AssignOp(_, _, rhs)
                if self.reason == Reason::BlockAssignment && self.at(rhs.span) =>
            {
                if let E::Block(b, _) = rhs.kind {
                    self.found = !b.span.from_expansion()
                        && (self.locate)(b.span).is_some_and(|at| {
                            let Some(s) = fragment(self.file, at) else {
                                return false;
                            };
                            at.start >= self.site.start
                                && at.end <= self.site.end
                                && s.starts_with('{')
                                && s.ends_with('}')
                        });
                }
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
