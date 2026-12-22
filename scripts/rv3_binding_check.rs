//! Resolve inserted local uses before borrow checking can reject an edit.
//! The same compiler invocation then reports the ordinary diagnostics.
#![feature(rustc_private)]
extern crate rustc_driver;
extern crate rustc_hir as hir;
extern crate rustc_interface;
extern crate rustc_middle;

use hir::intravisit::{self, Visitor};
use rustc_middle::ty::TyCtxt;

struct Names<'tcx>(TyCtxt<'tcx>);
impl<'tcx> Visitor<'tcx> for Names<'tcx> {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if let hir::ExprKind::Path(hir::QPath::Resolved(_, path)) = e.kind
            && let hir::def::Res::Local(id) = path.res
            && let hir::Node::Pat(pat) = self.0.hir_node(id)
            && let hir::PatKind::Binding(_, _, ident, _) = pat.kind
            && !e.span.from_expansion()
        {
            println!(
                "use {} {} {} {}",
                e.span.lo().0, e.span.hi().0, ident.span.lo().0, ident.span.hi().0
            );
        }
        intravisit::walk_expr(self, e);
    }
}

struct Run;
impl rustc_driver::Callbacks for Run {
    fn after_expansion<'tcx>(
        &mut self,
        _: &rustc_interface::interface::Compiler,
        tcx: TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
        for id in tcx.hir_body_owners() {
            Names(tcx).visit_body(tcx.hir_body_owned_by(id));
        }
        rustc_driver::Compilation::Continue
    }
}
fn main() -> std::process::ExitCode {
    rustc_driver::catch_with_exit_code(|| {
        rustc_driver::run_compiler(&std::env::args().collect::<Vec<_>>(), &mut Run)
    })
}
