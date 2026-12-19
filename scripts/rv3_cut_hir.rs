//! Lexical identity and boundaries for the state reader. Only the
//! compiler's HIR, types and source map are available here.
use hir::intravisit::{self, Visitor};
use rustc_hir as hir;
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::Span;
use std::collections::HashSet;

pub struct Lexical<'tcx>(pub TyCtxt<'tcx>, pub u32);
impl Lexical<'_> {
    fn span(&self, s: Span) -> String {
        let sm = self.0.sess.source_map();
        let s = s.source_callsite();
        format!(
            "{} {} {} {}",
            s.lo().0,
            s.hi().0,
            sm.lookup_char_pos(s.lo()).line,
            sm.lookup_char_pos(s.hi()).line
        )
    }
    fn branch(&self, id: hir::HirId, which: usize, leg: Span, whole: Span, test: Span, tag: &str) {
        println!(
            "a {} {} {which} {} {} {} {tag}",
            self.1,
            id.local_id.as_u32(),
            self.span(leg),
            self.span(whole),
            self.span(test)
        );
    }
}

impl<'tcx> Visitor<'tcx> for Lexical<'tcx> {
    fn visit_local(&mut self, l: &'tcx hir::LetStmt<'tcx>) {
        if let Some(no) = l.els {
            self.branch(l.hir_id, 0, no.span, l.span, l.pat.span, "else-block");
            self.branch(
                l.hir_id,
                1,
                l.span.shrink_to_hi(),
                l.span,
                l.pat.span,
                "matched",
            );
        }
        intravisit::walk_local(self, l)
    }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        use hir::ExprKind::*;
        let id = e.hir_id;
        let leg = |i, span, test, tag| self.branch(id, i, span, e.span, test, tag);
        match e.kind {
            If(test, yes, no) => {
                leg(0, yes.span, test.span, "if");
                if let Some(no) = no {
                    leg(1, no.span, test.span, "else")
                } else {
                    leg(1, e.span.shrink_to_hi(), test.span, "skip")
                }
            }
            Match(_, arms, origin) => {
                let tag = match origin {
                    hir::MatchSource::TryDesugar(..) => "question",
                    hir::MatchSource::ForLoopDesugar => "for",
                    _ => "match",
                };
                for (i, a) in arms.iter().enumerate() {
                    leg(i, a.body.span, a.pat.span, tag);
                }
            }
            Loop(block, _, hir::LoopSource::While, _) => {
                if let Some(If(t, yes, _)) = block.expr.map(|x| x.kind) {
                    leg(0, yes.span, t.span, "while");
                    leg(1, e.span.shrink_to_hi(), t.span, "loop-exit");
                }
            }
            Binary(op, test, rhs)
                if matches!(op.node, hir::BinOpKind::And | hir::BinOpKind::Or) =>
            {
                leg(0, rhs.span, test.span, "rhs");
                leg(1, e.span.shrink_to_hi(), test.span, "short-circuit");
            }
            _ => {}
        }
        intravisit::walk_expr(self, e)
    }
    fn visit_pat(&mut self, p: &'tcx hir::Pat<'tcx>) {
        if let hir::PatKind::Binding(_, _, name, _) = p.kind
            && !name.span.from_expansion()
        {
            let owner = p.hir_id.owner.def_id;
            let ty = self.0.typeck(owner).node_type(p.hir_id);
            let origin = self.span(name.span);
            println!(
                "d {} {origin} {} {}",
                self.1,
                p.hir_id.local_id.as_u32(),
                name.name
            );
            let mut stack = vec![(ty, String::new(), String::new(), HashSet::new())];
            while let Some((t, path, spelling, mut seen)) = stack.pop() {
                if !seen.insert(t) {
                    continue;
                }
                let kind = match t.kind() {
                    ty::Ref(_, _, m) if m.is_mut() => "mut",
                    ty::Ref(..) => "ref",
                    ty::Adt(d, _) if d.is_enum() => "enum",
                    ty::Adt(d, _) if d.is_struct() => "struct",
                    ty::Tuple(..) => "tuple",
                    ty::Array(..) => "array",
                    _ => "other",
                };
                if !spelling.is_empty() && !path.ends_with('*') {
                    println!("f {} {origin} {path} {spelling} {kind}", self.1);
                }
                let mut field = |n: usize, label: String, inner| {
                    stack.push((
                        inner,
                        format!("{path}.{n}"),
                        format!("{spelling}.{label}"),
                        seen.clone(),
                    ));
                };
                match t.kind() {
                    ty::Ref(_, inner, _) => {
                        stack.push((*inner, format!("{path}.*"), spelling, seen))
                    }
                    ty::Adt(..) if t.is_box() => {
                        if let Some(inner) = t.boxed_ty() {
                            stack.push((inner, format!("{path}.*"), spelling, seen))
                        }
                    }
                    ty::Adt(d, args) if d.is_struct() && d.did().is_local() => {
                        for (i, f) in d.non_enum_variant().fields.iter().enumerate() {
                            field(i, f.name.to_string(), f.ty(self.0, args));
                        }
                    }
                    ty::Tuple(ts) => {
                        for (i, t) in ts.iter().enumerate() {
                            field(i, i.to_string(), t)
                        }
                    }
                    _ => {}
                }
            }
        }
        intravisit::walk_pat(self, p);
    }
}
