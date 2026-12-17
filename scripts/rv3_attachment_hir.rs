//! Independent HIR spans for the offline attachment audit. No plugin dependencies.
#![feature(rustc_private)]
extern crate rustc_driver;
extern crate rustc_hir as hir;
extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_span;
use hir::intravisit::{self, Visitor};
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::Span;

struct Audit<'tcx>(TyCtxt<'tcx>);
impl Audit<'_> {
    fn span(&self, span: Span) -> String {
        let sm = self.0.sess.source_map();
        let span = span.source_callsite();
        format!(
            "{} {} {} {}",
            span.lo().0,
            span.hi().0,
            sm.lookup_char_pos(span.lo()).line,
            sm.lookup_char_pos(span.hi()).line
        )
    }
}
impl<'tcx> Visitor<'tcx> for Audit<'tcx> {
    fn visit_stmt(&mut self, s: &'tcx hir::Stmt<'tcx>) {
        if let hir::StmtKind::Let(l) = s.kind {
            println!("let {} {}", self.span(s.span), self.span(l.pat.span));
        }
        println!("stmt {}", self.span(s.span));
        intravisit::walk_stmt(self, s);
    }
    fn visit_pat(&mut self, p: &'tcx hir::Pat<'tcx>) {
        if let hir::PatKind::Binding(_, _, id, _) = p.kind
            && !p.span.from_expansion()
        {
            let ty = self.0.typeck(p.hir_id.owner.def_id).node_type(p.hir_id);
            let tag = match ty.kind() {
                ty::Ref(_, _, m) if m.is_mut() => "mutref",
                ty::Ref(..) => "ref",
                _ => "value",
            };
            let mut fields = Vec::new();
            let mut stack = vec![(String::new(), ty)];
            while let Some((path, ty)) = stack.pop() {
                let children = match ty.kind() {
                    ty::Adt(d, args) if d.is_struct() && d.did().is_local() => d
                        .non_enum_variant()
                        .fields
                        .iter()
                        .map(|f| (f.name.to_string(), f.ty(self.0, args)))
                        .collect::<Vec<_>>(),
                    ty::Tuple(t) => t
                        .iter()
                        .enumerate()
                        .map(|(i, ty)| (i.to_string(), ty))
                        .collect(),
                    _ => vec![],
                };
                for (name, sub) in children {
                    let field = format!("{path}{name}");
                    fields.push(field.clone());
                    stack.push((field + ".", sub));
                }
            }
            println!(
                "binding {} {} {} {}",
                self.span(id.span),
                id.name,
                tag,
                fields.join(" ")
            );
        }
        intravisit::walk_pat(self, p);
    }
    fn visit_block(&mut self, b: &'tcx hir::Block<'tcx>) {
        println!("block {}", self.span(b.span));
        if let Some(e) = b.expr {
            println!("tail {}", self.span(e.span));
        }
        intravisit::walk_block(self, b);
    }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        use hir::ExprKind::*;
        if let Match(_, arms, _) = e.kind {
            for a in arms {
                println!("arm {}", self.span(a.body.span));
            }
        }
        if let Break(dest, _) = e.kind
            && let Ok(id) = dest.target_id
            && let hir::Node::Expr(target) = self.0.hir_node(id)
            && matches!(target.kind, Loop(..))
        {
            println!("exits {} {}", self.span(e.span), self.span(target.span));
        }
        let k = match e.kind {
            Closure(..) => "closure",
            Loop(..) => "loop",
            Ret(..) => "return",
            Break(..) => "break",
            If(..) => "if",
            Match(..) => "match",
            Block(_, Some(_)) => "label",
            _ => "",
        };
        if !k.is_empty() {
            println!("{} {}", k, self.span(e.span));
        }
        intravisit::walk_expr(self, e);
    }
}
struct Run;
impl rustc_driver::Callbacks for Run {
    fn after_analysis<'tcx>(
        &mut self,
        _: &rustc_interface::interface::Compiler,
        tcx: TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
        for owner in tcx.hir_body_owners() {
            Audit(tcx).visit_body(tcx.hir_body_owned_by(owner));
        }
        rustc_driver::Compilation::Stop
    }
}
fn main() {
    rustc_driver::run_compiler(&std::env::args().collect::<Vec<_>>(), &mut Run)
}
