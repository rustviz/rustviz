//! Which of rustc's syntax and MIR constructs a program contains. Prints one
//! line per construct (`expr Call`, `mir-rvalue Ref`) and per expression
//! directly inside another (`in Loop Match`), and with `--all` the names of
//! every construct there is.
//!
//! The matches have no wildcard: when a new nightly adds a construct, this
//! file no longer compiles, and `constructs.py`'s table needs a program for
//! it. MIR is the input of the borrow checker, which RustViz's facts rest on;
//! a body rustc doesn't borrow-check (`#[custom_mir]`) isn't counted.
#![feature(rustc_private)]
extern crate rustc_driver;
extern crate rustc_hir;
extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_span;

use rustc_hir::{self as hir, intravisit::{self, Visitor}};
use rustc_middle::{hir::nested_filter, mir, mir::visit::Visitor as _, ty::TyCtxt};
use std::{collections::BTreeSet, sync::Mutex};

static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
fn saw(kind: &str, name: &str) { SEEN.lock().unwrap().insert(format!("{kind} {name}")); }

macro_rules! kinds {
    ($($group:literal $name:ident $($path:ident)::+ : $($v:ident)*;)*) => {
        $(fn $name(x: &$($path)::+) -> &'static str {
            use $($path)::+ as K;
            match x { $(K::$v { .. } => stringify!($v),)* }
        })*
        fn all() { $($(println!("{} {}", $group, stringify!($v));)*)* }
    };
}
kinds! {
    "expr" expr hir::ExprKind: ConstBlock Array Call MethodCall Use Tup Binary Unary Lit Cast Type DropTemps Let If Loop Match Closure Block
        Assign AssignOp Field Index Path AddrOf Break Continue Ret Become InlineAsm OffsetOf Struct Repeat Yield UnsafeBinderCast Err;
    "pat" pat hir::PatKind: Missing Wild Binding Struct TupleStruct Or Never Tuple Box Deref Ref Expr Guard Range Slice Err;
    "pat-expr" pat_expr hir::PatExprKind: Lit Path;
    "stmt" stmt hir::StmtKind: Let Item Expr Semi;
    "item" item hir::ItemKind: ExternCrate Use Static Const Fn Macro Mod ForeignMod GlobalAsm TyAlias Enum Struct Union Trait TraitAlias Impl;
    "impl-item" impl_item hir::ImplItemKind: Const Fn Type;
    "trait-item" trait_item hir::TraitItemKind: Const Fn Type;
    "foreign-item" foreign_item hir::ForeignItemKind: Fn Static Type;
    "ty" ty hir::TyKind: InferDelegation Slice Array Ptr Ref FnPtr UnsafeBinder Never Tup Path OpaqueDef TraitAscription TraitObject Err Pat FieldOf Infer;
    "mir-statement" statement mir::StatementKind: Assign FakeRead SetDiscriminant StorageLive StorageDead Retag PlaceMention AscribeUserType Coverage
        Intrinsic ConstEvalCounter Nop BackwardIncompatibleDropHint;
    "mir-intrinsic" intrinsic mir::NonDivergingIntrinsic: Assume CopyNonOverlapping;
    "mir-terminator" terminator mir::TerminatorKind: Goto SwitchInt UnwindResume UnwindTerminate Return Unreachable Drop Call TailCall Assert Yield
        CoroutineDrop FalseEdge FalseUnwind InlineAsm;
    "mir-rvalue" rvalue mir::Rvalue: Use Repeat Ref ThreadLocalRef RawPtr Cast BinaryOp UnaryOp Discriminant Aggregate CopyForDeref WrapUnsafeBinder;
    "mir-cast" cast mir::CastKind: PointerExposeProvenance PointerWithExposedProvenance PointerCoercion IntToInt FloatToInt FloatToFloat IntToFloat
        PtrToPtr FnPtrToPtr Transmute Subtype;
    "mir-aggregate" aggregate mir::AggregateKind: Array Tuple Adt Closure Coroutine CoroutineClosure RawPtr;
    "mir-borrow" borrow mir::BorrowKind: Shared Fake Mut;
    "mir-operand" operand mir::Operand: Copy Move Constant RuntimeChecks;
    "mir-projection" projection mir::PlaceElem: Deref Field Index ConstantIndex Subslice Downcast OpaqueCast UnwrapUnsafeBinder;
}

struct Syntax<'tcx> { tcx: TyCtxt<'tcx>, inside: Vec<&'static str> }
impl<'tcx> Visitor<'tcx> for Syntax<'tcx> {
    type NestedFilter = nested_filter::All;
    fn maybe_tcx(&mut self) -> TyCtxt<'tcx> { self.tcx }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        let name = expr(&e.kind);
        saw("expr", name);
        if let Some(outer) = self.inside.last() { saw("in", &format!("{outer} {name}")); }
        self.inside.push(name);
        intravisit::walk_expr(self, e);
        self.inside.pop();
    }
    fn visit_item(&mut self, i: &'tcx hir::Item<'tcx>) {
        saw("item", item(&i.kind));
        // (An item written in an expression isn't part of it.)
        let inside = std::mem::take(&mut self.inside);
        intravisit::walk_item(self, i);
        self.inside = inside;
    }
    fn visit_pat(&mut self, p: &'tcx hir::Pat<'tcx>) { saw("pat", pat(&p.kind)); intravisit::walk_pat(self, p) }
    fn visit_pat_expr(&mut self, p: &'tcx hir::PatExpr<'tcx>) { saw("pat-expr", pat_expr(&p.kind)); intravisit::walk_pat_expr(self, p) }
    fn visit_stmt(&mut self, s: &'tcx hir::Stmt<'tcx>) { saw("stmt", stmt(&s.kind)); intravisit::walk_stmt(self, s) }
    fn visit_impl_item(&mut self, i: &'tcx hir::ImplItem<'tcx>) { saw("impl-item", impl_item(&i.kind)); intravisit::walk_impl_item(self, i) }
    fn visit_trait_item(&mut self, i: &'tcx hir::TraitItem<'tcx>) { saw("trait-item", trait_item(&i.kind)); intravisit::walk_trait_item(self, i) }
    fn visit_foreign_item(&mut self, i: &'tcx hir::ForeignItem<'tcx>) { saw("foreign-item", foreign_item(&i.kind)); intravisit::walk_foreign_item(self, i) }
    fn visit_ty(&mut self, t: &'tcx hir::Ty<'tcx, hir::AmbigArg>) { saw("ty", ty(&t.as_unambig_ty().kind)); intravisit::walk_ty(self, t) }
    fn visit_infer(&mut self, _: hir::HirId, _: rustc_span::Span, kind: intravisit::InferKind<'tcx>) {
        if !matches!(kind, intravisit::InferKind::Const(_)) { saw("ty", "Infer") }
    }
}

struct Checked;
impl<'tcx> mir::visit::Visitor<'tcx> for Checked {
    fn visit_statement(&mut self, s: &mir::Statement<'tcx>, at: mir::Location) {
        saw("mir-statement", statement(&s.kind));
        if let mir::StatementKind::Intrinsic(i) = &s.kind { saw("mir-intrinsic", intrinsic(i)) }
        self.super_statement(s, at)
    }
    fn visit_terminator(&mut self, t: &mir::Terminator<'tcx>, at: mir::Location) { saw("mir-terminator", terminator(&t.kind)); self.super_terminator(t, at) }
    fn visit_rvalue(&mut self, r: &mir::Rvalue<'tcx>, at: mir::Location) {
        saw("mir-rvalue", rvalue(r));
        match r {
            mir::Rvalue::Cast(k, ..) => saw("mir-cast", cast(k)),
            mir::Rvalue::Aggregate(k, _) => saw("mir-aggregate", aggregate(k)),
            mir::Rvalue::Ref(_, k, _) => saw("mir-borrow", borrow(k)),
            _ => {}
        }
        self.super_rvalue(r, at)
    }
    fn visit_operand(&mut self, o: &mir::Operand<'tcx>, at: mir::Location) { saw("mir-operand", operand(o)); self.super_operand(o, at) }
    fn visit_place(&mut self, p: &mir::Place<'tcx>, _: mir::visit::PlaceContext, _: mir::Location) {
        for step in p.projection { saw("mir-projection", projection(&step)) }
    }
}

struct Run;
impl rustc_driver::Callbacks for Run {
    fn config(&mut self, config: &mut rustc_interface::Config) {
        config.override_queries = Some(|_, providers| {
            // (The body as the borrow checker gets it; later passes take it.)
            providers.queries.mir_borrowck = |tcx, def| {
                {
                    let body = tcx.mir_promoted(def).0.borrow();
                    if body.tainted_by_errors.is_none() && !body.should_skip() { Checked.visit_body(&body) }
                }
                for nested in tcx.nested_bodies_within(def) {
                    Checked.visit_body(&tcx.mir_promoted(nested).0.borrow())
                }
                (rustc_interface::DEFAULT_QUERY_PROVIDERS.queries.mir_borrowck)(tcx, def)
            };
        });
    }
    fn after_analysis<'tcx>(&mut self, _: &rustc_interface::interface::Compiler, tcx: TyCtxt<'tcx>) -> rustc_driver::Compilation {
        tcx.hir_visit_all_item_likes_in_crate(&mut AllItems(Syntax { tcx, inside: vec![] }));
        rustc_driver::Compilation::Stop
    }
}

/// Every item once, items in bodies included.
struct AllItems<'tcx>(Syntax<'tcx>);
impl<'tcx> Visitor<'tcx> for AllItems<'tcx> {
    fn visit_item(&mut self, i: &'tcx hir::Item<'tcx>) { self.0.visit_item(i) }
    fn visit_impl_item(&mut self, i: &'tcx hir::ImplItem<'tcx>) { self.0.visit_impl_item(i) }
    fn visit_trait_item(&mut self, i: &'tcx hir::TraitItem<'tcx>) { self.0.visit_trait_item(i) }
    fn visit_foreign_item(&mut self, i: &'tcx hir::ForeignItem<'tcx>) { self.0.visit_foreign_item(i) }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--all") { return all(); }
    rustc_driver::run_compiler(&args, &mut Run);
    for line in SEEN.lock().unwrap().iter() { println!("{line}"); }
}
