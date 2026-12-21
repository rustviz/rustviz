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
            let body = l.hir_id.owner.def_id.local_def_index.as_u32();
            let node = l.hir_id.local_id.as_u32();
            if let Some(init) = l.init {
                println!(
                    "initializer {} {body} {node} {} {}",
                    self.span(init.span),
                    self.span(s.span),
                    self.span(l.pat.span)
                );
            }
            if let Some(alt) = l.els {
                println!(
                    "failure {} {body} {node} {} {}",
                    self.span(alt.span),
                    self.span(s.span),
                    self.span(l.pat.span)
                );
            }
        }
        println!("stmt {}", self.span(s.span));
        intravisit::walk_stmt(self, s);
    }
    fn visit_pat(&mut self, p: &'tcx hir::Pat<'tcx>) {
        if let hir::PatKind::Or(parts) = p.kind
            && !p.span.from_expansion()
            && parts.iter().all(|part| !part.span.from_expansion())
        {
            let owner = p.hir_id.owner.def_id.local_def_index.as_u32();
            let node = p.hir_id.local_id.as_u32();
            for (index, part) in parts.iter().enumerate() {
                println!(
                    "or_part {owner} {node} {index} {} {} {}",
                    parts.len(), self.span(p.span), self.span(part.span)
                );
            }
        }
        if let hir::PatKind::Binding(mode, _, id, _) = p.kind
            && !p.span.from_expansion()
        {
            let ty = self.0.typeck(p.hir_id.owner.def_id).node_type(p.hir_id);
            let tag = match ty.kind() {
                ty::Ref(_, _, m) if m.is_mut() => "mutref",
                ty::Ref(..) => "ref",
                _ => "value",
            };
            println!(
                "editable {} {}",
                self.span(id.span),
                usize::from(mode.1.is_mut())
            );
            let mut fields = Vec::new();
            let mut stack = vec![(String::new(), String::new(), ty)];
            let owner = p.hir_id.owner.def_id.local_def_index.as_u32();
            println!(
                "definition {} {owner} {} {}",
                self.span(id.span),
                p.hir_id.local_id.as_u32(),
                id.name
            );
            // Query the type of the written binding in this compiler
            // session. Box::drop also runs for ZSTs, so its presence
            // in elaborated MIR cannot witness allocation.
            if let Some(payload) = ty.boxed_ty() {
                let env = ty::TypingEnv::post_analysis(self.0, p.hir_id.owner.def_id);
                let input = env.as_query_input(self.0.erase_and_anonymize_regions(payload));
                let bytes = self.0.layout_of(input)
                    .map(|layout| layout.size.bytes().to_string())
                    .unwrap_or_else(|_| "unknown".into());
                println!("box_size {} {owner} {bytes} {}", self.span(id.span), id.name);
            }
            while let Some((path, projection, ty)) = stack.pop() {
                if let ty::Adt(d, _) = ty.kind()
                    && d.is_enum()
                {
                    for (i, v) in d.variants().iter().enumerate() {
                        println!(
                            "case {} {owner} :{projection} {i} {} {} {}",
                            self.span(id.span),
                            v.name,
                            v.fields.len(),
                            usize::from(d.has_dtor(self.0))
                        );
                        for (j, field) in v.fields.iter().enumerate() {
                            println!(
                                "payload {} {owner} :{projection} {i} {j} {}",
                                self.span(id.span),
                                field.name
                            );
                        }
                    }
                }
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
                for (index, (name, sub)) in children.into_iter().enumerate() {
                    let field = format!("{path}{name}");
                    let indices = format!("{projection}{index}");
                    println!("member {} {owner} {indices} {field}", self.span(id.span));
                    fields.push(field.clone());
                    stack.push((field + ".", indices + ".", sub));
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
        let body = e.hir_id.owner.def_id.local_def_index.as_u32();
        let node = e.hir_id.local_id.as_u32();
        let leg = |index: usize, span: Span, pattern: Span, kind: &str| {
            println!(
                "leg {} {body} {node} {index} {} {} {kind}",
                self.span(span),
                self.span(e.span),
                self.span(pattern)
            );
        };
        match e.kind {
            Tup(xs) | Array(xs) => {
                let shape = if matches!(e.kind, Tup(..)) { "tuple" } else { "array" };
                println!("product_expr {} {body} {node} {shape} {}", self.span(e.span), xs.len());
                for (i, child) in xs.iter().enumerate() {
                    println!("member_expr {} {body} {node} {i}", self.span(child.span));
                }
            }
            Struct(_, fields, _) => {
                println!("product_expr {} {body} {node} struct {}", self.span(e.span), fields.len());
                for f in fields {
                    println!("member_expr {} {body} {node} {}", self.span(f.expr.span), f.ident.name);
                }
            }
            If(test, yes, no) => {
                leg(0, yes.span, test.span, "if");
                if let Some(alt) = no {
                    leg(1, alt.span, test.span, "else");
                }
            }
            Match(_, arms, hir::MatchSource::Normal) => {
                for (i, arm) in arms.iter().enumerate() {
                    leg(i, arm.body.span, arm.pat.span, "match");
                    if let Some(g) = arm.guard {
                        println!(
                            "guard {} {body} {node} {i} {}",
                            self.span(g.span),
                            self.span(arm.pat.span)
                        );
                    }
                }
            }
            Match(
                _,
                arms,
                which @ (hir::MatchSource::TryDesugar(_) | hir::MatchSource::ForLoopDesugar),
            ) => {
                let which = if matches!(which, hir::MatchSource::TryDesugar(_)) {
                    println!("question {} {body}", self.span(e.span));
                    "question"
                } else {
                    "iteration"
                };
                for (i, arm) in arms.iter().enumerate() {
                    let span = arm.pat.span;
                    let tag = match &arm.pat.kind {
                        hir::PatKind::TupleStruct(path, _, _)
                        | hir::PatKind::Struct(path, _, _)
                        | hir::PatKind::Expr(hir::PatExpr {
                            kind: hir::PatExprKind::Path(path),
                            ..
                        }) => self
                            .0
                            .typeck(e.hir_id.owner.def_id)
                            .qpath_res(path, arm.pat.hir_id)
                            .opt_def_id()
                            .and_then(|def| self.0.opt_item_name(def))
                            .map(|s| s.to_string()),
                        _ => None,
                    };
                    println!(
                        "lowered {} {body} {node} {i} {} {} {which} {}",
                        self.span(arm.body.span),
                        self.span(e.span),
                        self.span(span),
                        tag.as_deref().unwrap_or("unknown")
                    );
                }
            }
            Call(fun, args) => {
                println!(
                    "application {} {body} {node} {} {} call",
                    self.span(e.span),
                    self.span(fun.span),
                    args.len()
                );
                for (i, arg) in args.iter().enumerate() {
                    println!("argument {} {body} {node} {i}", self.span(arg.span));
                }
            }
            MethodCall(m, rcv, args, _) => {
                println!(
                    "application {} {body} {node} {} {} method",
                    self.span(e.span),
                    self.span(m.ident.span),
                    args.len() + 1
                );
                for (i, arg) in std::iter::once(rcv).chain(args).enumerate() {
                    println!("argument {} {body} {node} {i}", self.span(arg.span));
                }
            }
            Binary(_, lhs, rhs)
            | Index(lhs, rhs, _)
            | Assign(lhs, rhs, _)
            | AssignOp(_, lhs, rhs) => {
                let role = match e.kind {
                    Binary(..) => "binary",
                    Index(..) => "index",
                    Assign(..) => "assign",
                    _ => "update",
                };
                println!(
                    "operation {} {body} {node} {} {} {role}",
                    self.span(e.span),
                    self.span(lhs.span),
                    self.span(rhs.span)
                );
            }
            Field(base, name) => println!(
                "field {} {body} {node} {} {}",
                self.span(e.span),
                self.span(base.span),
                name.name
            ),
            AddrOf(..) => println!("address {} {body} {node}", self.span(e.span)),
            Loop(b, _, _, _) => println!(
                "cycle {} {body} {node} {}",
                self.span(e.span),
                self.span(b.span)
            ),
            Break(dst, _) | Continue(dst) => {
                if let Ok(id) = dst.target_id {
                    let which = if matches!(e.kind, Break(..)) {
                        "break"
                    } else {
                        "continue"
                    };
                    println!(
                        "jump {} {body} {node} {} {which}",
                        self.span(e.span),
                        id.local_id.as_u32()
                    );
                }
            }
            Let(test) => println!(
                "test {} {body} {node} {} {}",
                self.span(e.span),
                self.span(test.pat.span),
                self.span(test.init.span)
            ),
            Lit(..) => println!("literal {} {body} {node}", self.span(e.span)),
            Ret(..) => println!("leave {} {body}", self.span(e.span)),
            Path(hir::QPath::Resolved(_, p)) => {
                if let hir::def::Res::Local(id) = p.res
                    && let hir::Node::Pat(pat) = self.0.hir_node(id)
                    && let hir::PatKind::Binding(_, _, ident, _) = pat.kind
                {
                    println!(
                        "use {} {body} {} {}",
                        self.span(e.span),
                        self.span(ident.span),
                        ident.name
                    );
                }
            }
            _ => {}
        }
        // A Cast assignment alone cannot identify the function or
        // distinguish reification from a closure-to-pointer coercion.
        if !e.span.from_expansion() && let Path(ref path) = e.kind {
            use ty::adjustment::{Adjust, Adjustment, PointerCoercion};
            let tables = self.0.typeck(e.hir_id.owner.def_id);
            if let Some(input) = tables.expr_ty_opt(e)
                && let [Adjustment { kind: Adjust::Pointer(coercion), target }] = tables.expr_adjustments(e)
                && matches!(target.kind(), ty::FnPtr(..))
            {
                let res = tables.qpath_res(path, e.hir_id);
                let item = match (coercion, *input.kind(), res) {
                    (PointerCoercion::ReifyFnPointer(_), ty::FnDef(def, _),
                     hir::def::Res::Def(hir::def::DefKind::Fn, id)) if id == def && id.is_local() =>
                        Some(("item", def)),
                    (PointerCoercion::ClosureFnPointer(_), ty::Closure(def, args),
                     hir::def::Res::Local(_)) if def.is_local()
                        && args.as_closure().upvar_tys().is_empty()
                        && self.0.closure_captures(def.expect_local()).is_empty() =>
                        Some(("closure", def)),
                    _ => None,
                };
                if let Some((kind, id)) = item {
                    let ty = self.0.erase_and_anonymize_regions(*target);
                    println!("pointer_cast {} {body} {node} {kind} {} {ty}",
                             self.span(e.span), id.index.as_u32());
                }
            }
        }
        if let Loop(block, _, hir::LoopSource::While, _) = e.kind
            && let Some(If(test, _, Some(_))) = block.expr.map(|e| e.kind)
        {
            let mut term = test;
            while let DropTemps(inner) = term.kind {
                term = inner;
            }
            if let Let(binding) = term.kind {
                println!(
                    "while_pattern {} {}",
                    self.span(binding.pat.span),
                    self.span(e.span)
                );
            }
        }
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
            Closure(cl) => {
                if matches!(cl.kind, hir::ClosureKind::Closure) {
                    let owner = cl.def_id.local_def_index.as_u32();
                    for (field, upvar) in self.0.closure_captures(cl.def_id).iter().enumerate() {
                        if let ty::UpvarCapture::ByRef(mode) = upvar.info.capture_kind {
                            println!("upvar {} {owner} {field} {mode:?}", self.span(e.span));
                        }
                    }
                }
                "closure"
            }
            Loop(..) => "loop",
            Ret(..) => "return",
            Break(..) => "break",
            Continue(..) => "continue",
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
            let body = tcx.hir_body_owned_by(owner);
            let mut reader = Audit(tcx);
            println!(
                "body {} {}",
                reader.span(body.value.span),
                owner.local_def_index.as_u32()
            );
            for (i, p) in body.params.iter().enumerate() {
                println!(
                    "parameter {} {} {i}",
                    reader.span(p.pat.span),
                    owner.local_def_index.as_u32()
                );
            }
            reader.visit_body(body);
        }
        rustc_driver::Compilation::Stop
    }
}
fn main() {
    rustc_driver::run_compiler(&std::env::args().collect::<Vec<_>>(), &mut Run)
}
