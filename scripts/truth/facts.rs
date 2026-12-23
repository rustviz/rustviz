//! Dumps what rustc knows of each function as JSON, for `scripts/text_truth.py`.
//!
//! This is the raw material of the second opinion on RustViz's texts. It reads
//! the compiler only (`mir_borrowck`'s own body, loans and region constraints)
//! and shares no code with the plugin. All reasoning is in `scripts/truth/`.
//!
//! One JSON object per line, one line per body.
#![feature(rustc_private)]
extern crate rustc_abi;
extern crate rustc_borrowck;
extern crate rustc_driver;
extern crate rustc_hir;
extern crate rustc_index;
extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_session;
extern crate rustc_span;

use rustc_borrowck::consumers::*;
use rustc_hir::def_id::LocalDefId;
use rustc_middle::mir::*;
use rustc_middle::ty::{self, Ty, TyCtxt, TypeVisitableExt};
use rustc_span::Span;
use std::fmt::Write as _;
use std::sync::Mutex;

static OUT: Mutex<String> = Mutex::new(String::new());

fn q(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 32 => { let _ = write!(o, "\\u{:04x}", c as u32); }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
fn list<T>(items: impl IntoIterator<Item = T>, f: impl FnMut(T) -> String) -> String {
    format!("[{}]", items.into_iter().map(f).collect::<Vec<_>>().join(","))
}
fn loc(l: Location) -> String { format!("[{},{}]", l.block.as_usize(), l.statement_index) }

struct Cx<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    /// The places whose next step `*` goes through a `&` or a raw pointer.
    through: std::cell::RefCell<std::collections::BTreeSet<String>>,
    /// The numbers of the named fields: "[local, path], n".
    fields: std::cell::RefCell<std::collections::BTreeSet<String>>,
}

impl<'a, 'tcx> Cx<'a, 'tcx> {
    /// [first line, column, last line, column, comes from a macro]
    fn span(&self, s: Span) -> String {
        let exp = s.from_expansion();
        let s = s.source_callsite();
        let sm = self.tcx.sess.source_map();
        let (a, b) = (sm.lookup_char_pos(s.lo()), sm.lookup_char_pos(s.hi()));
        format!("[{},{},{},{},{}]", a.line, a.col.0, b.line, b.col.0, exp as u8)
    }
    fn regions(&self, t: Ty<'tcx>) -> String {
        let mut v = vec![];
        self.tcx.for_each_free_region(&t, |r| if let ty::ReVar(v_) = r.kind() { v.push(v_.as_usize()); });
        v.sort(); v.dedup();
        list(v, |r| r.to_string())
    }
    /// [local, [step...]]: "*", ".name", "@Variant", "[n]" (constant), "[]" (any index).
    fn place(&self, p: Place<'tcx>) -> String {
        let mut steps: Vec<String> = vec![];
        let mut at = PlaceTy::from_ty(self.body.local_decls[p.local].ty);
        for e in p.projection {
            if let (ProjectionElem::Deref, ty::Ref(_, _, rustc_hir::Mutability::Not) | ty::RawPtr(..)) = (e, at.ty.kind()) {
                self.through.borrow_mut().insert(format!("[{},{}]", p.local.as_usize(), list(steps.iter(), |s| q(s))));
            }
            steps.push(match e {
                ProjectionElem::Deref => "*".to_string(),
                ProjectionElem::Field(f, _) => {
                    let name = match at.ty.kind() {
                        ty::Adt(d, _) if !d.is_enum() || at.variant_index.is_some() =>
                            d.variant(at.variant_index.unwrap_or(rustc_abi_first())).fields[f].name.to_string(),
                        _ => f.as_usize().to_string(),
                    };
                    format!(".{name}")
                }
                ProjectionElem::Downcast(n, v) => format!("@{}", n.map_or(v.as_usize().to_string(), |n| n.to_string())),
                ProjectionElem::ConstantIndex { offset, from_end: false, .. } => format!("[{offset}]"),
                ProjectionElem::Index(l) => format!("[_{}]", l.as_usize()),
                ProjectionElem::ConstantIndex { offset, .. } => format!("[-{offset}]"),
                ProjectionElem::Subslice { .. } => "[]".to_string(),
                _ => continue,
            });
            if let ProjectionElem::Field(f, _) = e {
                self.fields.borrow_mut().insert(format!("[{},{},{}]", p.local.as_usize(), list(steps.iter(), |s| q(s)), f.as_usize()));
            }
            at = at.projection_ty(self.tcx, e);
        }
        format!("[{},{}]", p.local.as_usize(), list(steps, |s| q(&s)))
    }
    fn operand(&self, o: &Operand<'tcx>) -> String {
        match o {
            Operand::Copy(p) => format!("[\"copy\",{},{}]", self.place(*p), self.regions(o.ty(self.body, self.tcx))),
            Operand::Move(p) => format!("[\"move\",{},{}]", self.place(*p), self.regions(o.ty(self.body, self.tcx))),
            _ => format!("[\"const\",{},{}]", q(&format!("{o:?}")), self.regions(o.ty(self.body, self.tcx))),
        }
    }
    fn rvalue(&self, r: &Rvalue<'tcx>) -> String {
        let one = |k: &str, o: &Operand<'tcx>| format!("{{\"r\":\"{k}\",\"ops\":[{}]}}", self.operand(o));
        match r {
            Rvalue::Use(o, ..) => one("use", o),
            Rvalue::Cast(_, o, _) => one("cast", o),
            Rvalue::UnaryOp(_, o) => one("op", o),
            Rvalue::Repeat(o, _) => one("repeat", o),
            Rvalue::BinaryOp(_, b) => format!("{{\"r\":\"op\",\"ops\":[{},{}]}}", self.operand(&b.0), self.operand(&b.1)),
            Rvalue::Ref(_, k, p) => {
                let kind = match k { BorrowKind::Shared => "shared", BorrowKind::Fake(_) => "fake", BorrowKind::Mut { .. } => "mut" };
                format!("{{\"r\":\"ref\",\"kind\":\"{kind}\",\"p\":{}}}", self.place(*p))
            }
            Rvalue::RawPtr(k, p) => format!("{{\"r\":\"raw\",\"kind\":\"{}\",\"p\":{}}}", match k { RawPtrKind::Mut => "mut", RawPtrKind::Const => "shared", _ => "copy" }, self.place(*p)),
            Rvalue::Discriminant(p) => {
                let t = p.ty(self.body, self.tcx).ty;
                let names = match t.kind() {
                    ty::Adt(d, _) if d.is_enum() => d.discriminants(self.tcx).map(|(i, x)| format!("[{},{}]", q(&x.val.to_string()), q(&d.variant(i).name.to_string()))).collect(),
                    _ => vec![],
                };
                format!("{{\"r\":\"read\",\"p\":{},\"variants\":[{}]}}", self.place(*p), names.join(","))
            }
            Rvalue::CopyForDeref(p) => format!("{{\"r\":\"use\",\"ops\":[[\"copy\",{},[]]]}}", self.place(*p)),
            Rvalue::Aggregate(k, ops) => {
                let (what, names): (String, Vec<String>) = match &**k {
                    AggregateKind::Adt(d, v, _, _, active) => {
                        let def = self.tcx.adt_def(*d);
                        let var = def.variant(*v);
                        let mut n: Vec<String> = var.fields.iter().map(|f| format!(".{}", f.name)).collect();
                        if let Some(a) = active { n = vec![n[a.as_usize()].clone()]; }
                        (if def.is_enum() { format!("@{}", var.name) } else { String::new() }, n)
                    }
                    AggregateKind::Array(_) => ("array".into(), (0..ops.len()).map(|i| format!("[{i}]")).collect()),
                    AggregateKind::Closure(..) | AggregateKind::Coroutine(..) | AggregateKind::CoroutineClosure(..) =>
                        ("closure".into(), (0..ops.len()).map(|i| format!(".{i}")).collect()),
                    _ => (String::new(), (0..ops.len()).map(|i| format!(".{i}")).collect()),
                };
                // (Which closure it is: its body is dumped under this name.)
                let def = match &**k {
                    AggregateKind::Closure(d, _) | AggregateKind::Coroutine(d, _) | AggregateKind::CoroutineClosure(d, _) => format!(",\"def\":{}", q(&self.tcx.def_path_str(*d))),
                    _ => String::new(),
                };
                format!("{{\"r\":\"agg\"{def},\"what\":{},\"fields\":{},\"ops\":{}}}", q(&what), list(names, |n| q(&n)), list(ops.iter(), |o| self.operand(o)))
            }
            other => format!("{{\"r\":\"other\",\"text\":{},\"ops\":[]}}", q(&format!("{other:?}"))),
        }
    }
    fn flags(&self, t: Ty<'tcx>) -> String {
        let env = self.body.typing_env(self.tcx);
        let e = self.tcx.erase_and_anonymize_regions(t);
        // (What an `impl Trait` hides is only known after its function is checked: asking here is a cycle.)
        if e.has_opaque_types() { return format!("\"copy\":false,\"drop\":true,\"freeze\":false,\"ref\":\"\",\"box\":false"); }
        let copy = self.tcx.type_is_copy_modulo_regions(env, e);
        let freeze = e.is_freeze(self.tcx, env);
        let refm = match t.kind() { ty::Ref(_, _, m) => if m.is_mut() { "mut" } else { "shared" }, _ => "" };
        format!("\"copy\":{},\"drop\":{},\"freeze\":{},\"ref\":\"{refm}\",\"box\":{}", copy, e.needs_drop(self.tcx, env), freeze, t.is_box())
    }
}
/// The parts of a value that need a drop, as paths: [[".name"], ["@Some", ".0"], ["*"], ["box"]].
fn parts<'tcx>(cx: &Cx<'_, 'tcx>, t: Ty<'tcx>, at: Vec<String>, depth: usize, out: &mut Vec<Vec<String>>) {
    let env = cx.body.typing_env(cx.tcx);
    let e = cx.tcx.erase_and_anonymize_regions(t);
    if !e.has_opaque_types() && !e.needs_drop(cx.tcx, env) { return; }
    let more = |s: String| { let mut a = at.clone(); a.push(s); a };
    if depth < 4 && !e.has_opaque_types() {
        if t.is_box() {
            if let Some(i) = t.boxed_ty() { parts(cx, i, more("*".into()), depth + 1, out); }
            out.push(more("box".into()));
            return;
        }
        match t.kind() {
            ty::Tuple(ts) => { for (i, f) in ts.iter().enumerate() { parts(cx, f, more(format!(".{i}")), depth + 1, out); } return; }
            ty::Adt(d, args) if !d.has_dtor(cx.tcx) && !d.is_union() && (d.did().is_local() || d.is_enum()) => {
                for v in d.variants() {
                    for f in &v.fields {
                        let mut a = at.clone();
                        if d.is_enum() { a.push(format!("@{}", v.name)); }
                        a.push(format!(".{}", f.name));
                        parts(cx, f.ty(cx.tcx, args), a, depth + 1, out);
                    }
                }
                return;
            }
            _ => {}
        }
    }
    out.push(at);
}
fn rustc_abi_first() -> rustc_abi::VariantIdx { rustc_abi::FIRST_VARIANT }

fn dump<'tcx>(tcx: TyCtxt<'tcx>, def: LocalDefId, b: &BodyWithBorrowckFacts<'tcx>) -> String {
    let body = &b.body;
    let cx = Cx { tcx, body, through: Default::default(), fields: Default::default() };
    let mut o = String::from("{");
    let _ = write!(o, "\"name\":{},\"kind\":{},\"span\":{},\"args\":{}", q(&tcx.def_path_str(def)), q(&format!("{:?}", tcx.def_kind(def))), cx.span(body.span), body.arg_count);
    let _ = write!(o, ",\"parent\":{}", q(&tcx.def_path_str(tcx.typeck_root_def_id(def.to_def_id()))));
    let _ = write!(o, ",\"locals\":{}", list(body.local_decls.iter(), |d| format!(
        "{{\"ty\":{},\"ety\":{},\"mut\":{},\"user\":{},\"regions\":{},\"span\":{},\"parts\":{},{}}}",
        q(&format!("{}", d.ty)), q(&tcx.erase_and_anonymize_regions(d.ty).to_string()), d.mutability.is_mut(), d.is_user_variable(), cx.regions(d.ty), cx.span(d.source_info.span), { let mut v = vec![]; if d.is_user_variable() || !d.ty.is_scalar() { parts(&cx, d.ty, vec![], 0, &mut v); } list(v, |p| list(p, |s| q(&s))) }, cx.flags(d.ty))));
    let _ = write!(o, ",\"names\":{}", list(body.var_debug_info.iter(), |v| {
        let scope = body.source_scopes[v.source_info.scope].span;
        let p = match v.value { VarDebugInfoContents::Place(p) => cx.place(p), _ => "null".into() };
        format!("{{\"name\":{},\"place\":{p},\"decl\":{},\"scope\":{}}}", q(v.name.as_str()), cx.span(v.source_info.span), cx.span(scope))
    }));
    let _ = write!(o, ",\"blocks\":{}", list(body.basic_blocks.iter(), |bb| {
        let st = list(bb.statements.iter(), |s| {
            let k = match &s.kind {
                StatementKind::Assign(a) => format!("\"k\":\"assign\",\"to\":{},\"v\":{}", cx.place(a.0), cx.rvalue(&a.1)),
                StatementKind::StorageDead(l) => format!("\"k\":\"dead\",\"l\":{}", l.as_usize()),
                StatementKind::StorageLive(l) => format!("\"k\":\"live\",\"l\":{}", l.as_usize()),
                StatementKind::FakeRead(f) => format!("\"k\":\"fake\",\"why\":{},\"p\":{}", q(&format!("{:?}", f.0).split('(').next().unwrap_or("").to_string()), cx.place(f.1)),
                // (`let _ = *a;` reads nothing, but rustc counts it as a use of a.)
                StatementKind::PlaceMention(p) => format!("\"k\":\"fake\",\"why\":\"mention\",\"p\":{}", cx.place(**p)),
                _ => "\"k\":\"nop\"".to_string(),
            };
            format!("{{{k},\"s\":{}}}", cx.span(s.source_info.span))
        });
        let t = bb.terminator();
        // Edges a program can take; `never` are those only the borrow checker follows.
        let mut never: Vec<usize> = vec![];
        let mut unwind: Vec<usize> = vec![];
        if let Some(UnwindAction::Cleanup(c)) = t.unwind() { unwind.push(c.as_usize()); }
        let k = match &t.kind {
            // (A guard that fails: both edges may lead to one block, and that way is real.)
            TerminatorKind::FalseEdge { real_target, imaginary_target } => { if imaginary_target != real_target { never.push(imaginary_target.as_usize()); } "\"k\":\"goto\"".to_string() }
            TerminatorKind::FalseUnwind { .. } | TerminatorKind::Goto { .. } => "\"k\":\"goto\"".to_string(),
            TerminatorKind::SwitchInt { discr, targets } => format!("\"k\":\"switch\",\"on\":{},\"vals\":{},\"otherwise\":{}", cx.operand(discr),
                list(targets.iter(), |(v, b)| format!("[{},{}]", q(&v.to_string()), b.as_usize())), targets.otherwise().as_usize()),
            TerminatorKind::Drop { place, replace, .. } => format!("\"k\":\"drop\",\"p\":{},\"replace\":{replace}", cx.place(*place)),
            TerminatorKind::Call { func, args, destination, fn_span, .. } => {
                let name = match func.const_fn_def() { Some((d, _)) => tcx.def_path_str(d), None => String::new() };
                format!("\"k\":\"call\",\"f\":{},\"fop\":{},\"ops\":{},\"to\":{},\"fs\":{}", q(&name), cx.operand(func),
                    list(args.iter(), |a| cx.operand(&a.node)), cx.place(*destination), cx.span(*fn_span))
            }
            TerminatorKind::Assert { cond, .. } => format!("\"k\":\"assert\",\"on\":{}", cx.operand(cond)),
            TerminatorKind::Return => "\"k\":\"return\"".to_string(),
            TerminatorKind::Yield { value, resume_arg, .. } => format!("\"k\":\"yield\",\"ops\":[{}],\"to\":{}", cx.operand(value), cx.place(*resume_arg)),
            TerminatorKind::Unreachable => "\"k\":\"unreachable\"".to_string(),
            _ => "\"k\":\"end\"".to_string(),
        };
        let next = list(t.successors().map(|s| s.as_usize()).filter(|s| !never.contains(s) && !unwind.contains(s)), |s| s.to_string());
        format!("{{\"st\":{st},\"t\":{{{k},\"next\":{next},\"never\":{},\"unwind\":{},\"s\":{}}}}}",
            list(never, |s| s.to_string()), list(unwind, |s| s.to_string()), cx.span(t.source_info.span))
    }));
    let _ = write!(o, ",\"loans\":{}", list(b.borrow_set.location_map().values(), |d| {
        let act = match d.activation_location() { TwoPhaseActivation::ActivatedAt(l) => loc(l), _ => "null".into() };
        let kind = match d.kind() { BorrowKind::Shared => "shared", BorrowKind::Fake(_) => "fake", BorrowKind::Mut { .. } => "mut" };
        let oty = tcx.erase_and_anonymize_regions(d.borrowed_place().ty(body, tcx).ty);
        format!("{{\"oty\":{},\"at\":{},\"active\":{act},\"kind\":\"{kind}\",\"of\":{},\"to\":{},\"region\":{}}}",
            q(&oty.to_string()), loc(d.reserve_location()), cx.place(d.borrowed_place()), cx.place(d.assigned_place()), d.region().as_usize())
    }));
    // The borrows rustc keeps no loan for: behind a `&` nothing could conflict with
    // them. Their regions say how long they last all the same.
    let mut quiet = vec![];
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        for (i, s) in data.statements.iter().enumerate() {
            let at = Location { block: bb, statement_index: i };
            let StatementKind::Assign(a) = &s.kind else { continue };
            let Rvalue::Ref(r, k, p) = &a.1 else { continue };
            let ty::ReVar(v) = r.kind() else { continue };
            if b.borrow_set.location_map().contains_key(&at) { continue; }
            let kind = match k { BorrowKind::Shared => "shared", BorrowKind::Fake(_) => "fake", BorrowKind::Mut { .. } => "mut" };
            let oty = tcx.erase_and_anonymize_regions(p.ty(body, tcx).ty);
            quiet.push(format!("{{\"oty\":{},\"at\":{},\"active\":null,\"kind\":\"{kind}\",\"of\":{},\"to\":{},\"region\":{},\"quiet\":true}}",
                q(&oty.to_string()), loc(at), cx.place(*p), cx.place(a.0), v.as_usize()));
        }
    }
    let _ = write!(o, ",\"quiet\":[{}]", quiet.join(","));
    let out = calculate_borrows_out_of_scope_at_location(body, &b.region_inference_context, &b.borrow_set);
    let mut ends: Vec<(Location, Vec<usize>)> = out.iter().map(|(l, v)| (*l, v.iter().map(|x| x.as_usize()).collect())).collect();
    ends.sort();
    let _ = write!(o, ",\"loan_ends\":{}", list(ends, |(l, v)| format!("[{},{}]", loc(l), list(v, |x| x.to_string()))));
    // "a outlives b, asked for at this point": loans in a may flow into b.
    let (table, input) = (b.location_table.as_ref().unwrap(), b.input_facts.as_ref().unwrap());
    let mut sub: std::collections::BTreeMap<(usize, usize), Vec<Location>> = Default::default();
    for (a, c, p) in &input.subset_base {
        let e = sub.entry((usize::from(rustc_vid(*a)), usize::from(rustc_vid(*c)))).or_default();
        let l = table.to_location(*p);
        if e.last() != Some(&l) { e.push(l); }
    }
    let all = body.basic_blocks.iter().map(|b| b.statements.len() + 1).sum::<usize>();
    let _ = write!(o, ",\"subset\":{}", list(sub, |((a, c), mut ls)| {
        ls.sort(); ls.dedup();
        if ls.len() >= all { format!("[{a},{c},null]") } else { format!("[{a},{c},{}]", list(ls, loc)) }
    }));
    let _ = write!(o, ",\"universal\":{}", list(input.universal_region.iter(), |r| usize::from(rustc_vid(*r)).to_string()));
    // Dropping this variable needs what these regions borrow.
    let _ = write!(o, ",\"drops\":{}", list(input.drop_of_var_derefs_origin.iter(), |(l, r)| format!("[{},{}]", l.as_usize(), usize::from(rustc_vid(*r)))));
    let _ = write!(o, ",\"through\":[{}]", cx.through.borrow().iter().cloned().collect::<Vec<_>>().join(","));
    let _ = write!(o, ",\"numbers\":[{}]", cx.fields.borrow().iter().cloned().collect::<Vec<_>>().join(","));
    o.push('}');
    o
}
fn rustc_vid(r: PoloniusRegionVid) -> usize { r.as_usize() }

fn borrowck(tcx: TyCtxt<'_>, def: LocalDefId) -> rustc_middle::queries::mir_borrowck::ProvidedValue<'_> {
    let found = get_bodies_with_borrowck_facts(tcx, def, ConsumerOptions::PoloniusInputFacts);
    let mut lines: Vec<(u32, String)> = found.into_iter().filter(|(_, b)| !b.body.references_error()).map(|(d, b)| (d.local_def_index.as_u32(), dump(tcx, d, &b))).collect();
    lines.sort();
    let mut o = OUT.lock().unwrap();
    for (_, l) in lines { o.push_str(&l); o.push('\n'); }
    let mut p = rustc_middle::util::Providers::default();
    rustc_borrowck::provide(&mut p.queries);
    (p.queries.mir_borrowck)(tcx, def)
}

struct Cb;
impl rustc_driver::Callbacks for Cb {
    fn config(&mut self, c: &mut rustc_interface::interface::Config) {
        c.override_queries = Some(|_, p| p.queries.mir_borrowck = borrowck);
    }
    fn after_analysis<'tcx>(&mut self, _: &rustc_interface::interface::Compiler, _: TyCtxt<'tcx>) -> rustc_driver::Compilation {
        rustc_driver::Compilation::Stop
    }
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    rustc_driver::run_compiler(&args, &mut Cb);
    print!("{}", OUT.lock().unwrap());
}
