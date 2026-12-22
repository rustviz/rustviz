//! clos1: closures drawn inline in the body they are written in
//! (`facts::draws_inline`), by the maintainer's design (12-10).
//!
//! - A closure's own body is drawn as a body of its own (`plugin.rs`): its
//!   locals and parameters get columns, laid out after the enclosing
//!   body's (`DrawingColumns::inline_parents`), whose lines exist only on
//!   the rows of the closure's code.
//! - What the closure's code does to a variable it captures (a move, a
//!   borrow, a drop) is drawn on that variable's own column, on the row
//!   where the code is written, said as conditional on the closure running
//!   (`capture_marks`). Writes through a capture are said by
//!   `teaching::CaptureWrite`.
//! - A light frame around the rows of the closure's code says that they
//!   run where the closure is called, not where it is written
//!   (`ClosureFrame`).
//!
//! Every effect comes from the closure's MIR facts: a captured variable
//! is found by the closure's environment field (rustc's
//! `closure_captures`, `places::Names::aliases`) and the enclosing body's
//! capture of that field (`call_relationships::Capture`), never by name.

use crate::facts::call_relationships::CaptureTransfer;
use crate::facts::places::Capture;
use crate::facts::schema::{BodyFacts, DropHow, DropRoute, Fact, FactBorrowKind, PlaceId};
use crate::svg_generator::hover_messages::styled_name_html;
use rustc_hir::def_id::LocalDefId;
use rustc_middle::ty::TyCtxt;

/// The frame drawn around an inline closure's rows.
#[derive(Clone)]
pub(crate) struct ClosureFrame {
    /// The first and last source rows the frame covers.
    pub first: usize,
    pub last: usize,
    /// Its hover text. A line number in it is written `L{ROW}` (see
    /// `ROW`): the source row `def_row`, which `frames_svg` replaces with
    /// the line the code panel prints (NC10: hidden lines renumber it).
    pub text: String,
    /// The row the closure is written on (a model row).
    pub def_row: usize,
    /// The closure's name for `data-rv-var`: its binding, or `closure`.
    pub label: String,
    pub direct_copy: bool,
}

/// One statement about what a closure's code does to a variable it
/// captures, drawn on that variable's column (`source`) on `row`.
pub(crate) struct CaptureMark {
    pub source: String,
    pub row: usize,
    pub event: &'static str,
    pub text: String,
    /// The closure whose code it is, and the MIR occurrences of the facts
    /// it states (a borrow with its end on the same row, a move, ...).
    pub closure: Option<rustc_hir::def_id::DefId>,
    pub occurrences: Vec<crate::facts::schema::Occurrence>,
    /// Said on a column of the closure's own drawing (a local that takes or
    /// borrows the captured value), not on the enclosing body's.
    pub local: bool,
    /// S5 (`RV3_CONTRACT=1`): the statement tags of those effects in the
    /// closure's drawn model (`tag_capture_marks`).
    pub tokens: Vec<String>,
}

/// S5: tags each capture mark's line with the statement tags of the
/// effects it states, from the transfer inventory of its closure's drawn
/// model (by MIR occurrence), so the contract check finds the closure's
/// transfers of its captured variables stated where they are drawn: on
/// the enclosing body's columns.
pub(crate) fn tag_capture_marks(bodies: &mut [super::SingleBody]) {
    // A FnOnce bound doesn't tell us whether a callback runs. Use
    // the library operation and its actual MIR argument on this path.
    let mut invocations=std::collections::HashMap::new();
    for b in bodies.iter() {
        let label=|l| b.model.place_wording(&crate::facts::PlaceId::local(l)).map(styled_name_html);
        for (id,call) in &b.selection.closures {
            let what = if call.error {
                match label(call.holder) {
                    Some(l)=>format!("If {l} is Err, unwrap_or_else calls this closure with the error"),
                    None=>"On Err, unwrap_or_else calls this closure with the error".into(),
                }
            } else {
                "On Some, map calls this closure with the payload".into()
            };
            invocations.insert(*id,what);
        }
    }
    for b in bodies.iter_mut() {
        if let (Some(frame),Some(what))=(&mut b.closure_frame,invocations.get(&b.function.body)) {
            if frame.direct_copy {
                frame.text=format!("{what}. This closure captures nothing and is copyable.");
            }
        }
    }
    let mut tags: std::collections::BTreeMap<((u32, u32), crate::facts::schema::Occurrence), Vec<String>> = Default::default();
    let key = |d: rustc_hir::def_id::DefId| (d.krate.as_u32(), d.index.as_u32());
    for b in bodies.iter().filter(|b| b.closure_frame.is_some()) {
        for t in &b.model.transfer_inventory {
            let tag = crate::facts::draw_model::sites::effect_stmt(&t.id);
            let v = tags.entry((key(b.function.body), t.id.occurrence)).or_default();
            if !v.contains(&tag) { v.push(tag); }
        }
    }
    let mut returns = std::collections::BTreeMap::new();
    for b in bodies.iter().filter(|b| b.closure_frame.is_some()) {
        for r in &b.model.arrow_records {
            let crate::facts::draw_model::Arrow::Return { from, .. } = &r.arrow else { continue };
            let (Some(place),Some(at)) = (from.place(),r.at) else {continue};
            if place.local.index()!=1 { continue }
            let stores:Vec<_> = b.flow.defs(rustc_middle::mir::RETURN_PLACE).collect();
            if stores.len()!=1 {continue}
            use crate::facts::claims::fam2::{P,Relation};
            let wrapped=b.flow.variant(stores[0]).is_some();
            let pred=if wrapped {P::Derived{producer:None,to:0,relation:Relation::Wrapped}}else{P::Returned{producer:None,to:0}};
            let token = b.claims.as_ref().map(|reg|reg.flow(&b.model,pred,place.local,stores,String::new(),&Default::default()));
            returns.insert((key(b.function.body),at),(wrapped,token));
        }
    }
    for b in bodies.iter_mut() {
        for m in b.capture_marks.iter_mut() {
            let Some(closure) = m.closure else { continue };
            for o in &m.occurrences {
                if m.event=="closure_body_move" && m.text.ends_with("as the closure's return value") {
                    if let Some((wrapped,t))=returns.get(&(key(closure),o.at)) {
                        if *wrapped {m.text=m.text.replace("as the closure's return value","as part of the closure's return value");}
                        m.tokens.extend(t.iter().cloned());
                    }
                }
                for t in tags.get(&(key(closure), *o)).into_iter().flatten() {
                    if !m.tokens.contains(t) { m.tokens.push(t.clone()); }
                }
            }
        }
    }
}

/// How the closure written at `closure` is named: by the variable it is
/// bound to (`let inc = || ..`), as the closure passed to a call
/// (`map(|x| ..)`), or neither.
pub(crate) enum ClosureName {
    Bound(String),
    Passed(String),
    Other,
}

pub(crate) fn closure_name(tcx: TyCtxt<'_>, closure: LocalDefId, bindings: &crate::expr_visitor_utils::BindingNameCache) -> ClosureName {
    use rustc_hir::{ExprKind, Node, PatKind};
    let hir_id = tcx.local_def_id_to_hir_id(closure);
    match tcx.parent_hir_node(hir_id) {
        Node::LetStmt(l) if l.init.is_some_and(|e| e.hir_id == hir_id) => match l.pat.kind {
            PatKind::Binding(..) => ClosureName::Bound(bindings.binding_name(&tcx, l.pat.hir_id)),
            _ => ClosureName::Other,
        },
        Node::Expr(e) => match e.kind {
            ExprKind::MethodCall(seg, _, args, _) if args.iter().any(|a| a.hir_id == hir_id) => ClosureName::Passed(seg.ident.to_string()),
            ExprKind::Call(callee, args) if args.iter().any(|a| a.hir_id == hir_id) => match callee.kind {
                ExprKind::Path(rustc_hir::QPath::Resolved(_, path)) => path.segments.last()
                    .map_or(ClosureName::Other, |s| ClosureName::Passed(s.ident.to_string())),
                ExprKind::Path(rustc_hir::QPath::TypeRelative(_, seg)) => ClosureName::Passed(seg.ident.to_string()),
                _ => ClosureName::Other,
            },
            _ => ClosureName::Other,
        },
        _ => ClosureName::Other,
    }
}

/// The frame of the closure written at `closure`: from the row its code
/// starts on to its closing row. A closure with parameters binds them
/// where it is written (`|x| {`), so its frame starts on that row; a
/// closure without starts on its first statement's row (`let f = || {`
/// on its own row stays outside, with the captures drawn there).
/// Returns `true` iff the closure's MIR body actually moves a non-Copy captured
/// field out of its environment (`_1.i`), forcing `FnOnce` regardless of any
/// outer call-site `FnOnce` trait bound.
fn closure_body_consumes_capture<'tcx>(tcx: TyCtxt<'tcx>, closure: LocalDefId) -> bool {
    use rustc_middle::mir::{Local, Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
    let body = &crate::portable::get_body_with_borrowck_facts(tcx, closure).body;
    let env = Local::from_usize(1);
    let typing_env = body.typing_env(tcx);
    let moves_env_field = |op: &Operand<'tcx>| {
        let Operand::Move(p) = op else { return false };
        if p.local != env { return false; }
        if !p.projection.iter().any(|e| matches!(e, ProjectionElem::Field(..))) { return false; }
        let ty = p.ty(body, tcx).ty;
        !tcx.type_is_copy_modulo_regions(typing_env, tcx.erase_and_anonymize_regions(ty))
    };
    for bb in body.basic_blocks.iter() {
        for stmt in &bb.statements {
            let StatementKind::Assign(a) = &stmt.kind else { continue };
            match &a.1 {
                Rvalue::Use(op) | Rvalue::Cast(_, op, _) | Rvalue::UnaryOp(_, op) | Rvalue::Repeat(op, _) => {
                    if moves_env_field(op) { return true; }
                }
                Rvalue::BinaryOp(_, ops) => {
                    if moves_env_field(&ops.0) || moves_env_field(&ops.1) { return true; }
                }
                Rvalue::Aggregate(_, ops) => {
                    if ops.iter().any(&moves_env_field) { return true; }
                }
                _ => {}
            }
        }
        match &bb.terminator().kind {
            TerminatorKind::Call { func, args, .. } => {
                if moves_env_field(func) || args.iter().any(|a| moves_env_field(&a.node)) {
                    return true;
                }
            }
            TerminatorKind::Yield { value, .. } => {
                if moves_env_field(value) { return true; }
            }
            _ => {}
        }
    }
    false
}

/// Whether the immediate enclosing call/method-call passing `closure` has a
/// `FnOnce` trait predicate in its own signature (true for `thread::spawn`,
/// `Option::map`, `apply<F: FnOnce()>`, etc.; false for `Box::new<T>(x: T)`).
fn enclosing_call_has_fnonce_bound(tcx: TyCtxt<'_>, closure: LocalDefId) -> bool {
    use rustc_hir::{ExprKind, Node};
    let hir_id = tcx.local_def_id_to_hir_id(closure);
    let Node::Expr(e) = tcx.parent_hir_node(hir_id) else { return false };
    let typeck = tcx.typeck(hir_id.owner);
    let def_id = match e.kind {
        ExprKind::MethodCall(_, _, args, _) if args.iter().any(|a| a.hir_id == hir_id) => {
            typeck.type_dependent_def_id(e.hir_id)
        }
        ExprKind::Call(callee, args) if args.iter().any(|a| a.hir_id == hir_id) => {
            match typeck.node_type(callee.hir_id).kind() {
                rustc_middle::ty::TyKind::FnDef(did, _) => Some(*did),
                _ => None,
            }
        }
        _ => None,
    };
    let Some(did) = def_id else { return false };
    let fn_once = tcx.lang_items().fn_once_trait();
    tcx.predicates_of(did).predicates.iter().any(|(clause, _)| {
        matches!(
            clause.kind().skip_binder(),
            rustc_middle::ty::ClauseKind::Trait(tr) if Some(tr.def_id()) == fn_once
        )
    })
}

pub(crate) fn frame(tcx: TyCtxt<'_>, closure: LocalDefId, bindings: &crate::expr_visitor_utils::BindingNameCache) -> ClosureFrame {
    use crate::row_space::RowOf;
    let sm = tcx.sess.source_map();
    let body = tcx.hir_body_owned_by(closure);
    let def_row = sm.row_of(tcx.def_span(closure)).0;
    let code_start = match body.value.kind {
        rustc_hir::ExprKind::Block(block, _) => block.stmts.first().map(|s| s.span)
            .or(block.expr.map(|e| e.span)).map_or(def_row, |sp| sm.row_of(sp.source_callsite()).0),
        _ => sm.row_of(body.value.span.source_callsite()).0,
    };
    let first = if body.params.is_empty() { code_start.max(def_row) } else { def_row };
    let last = sm.end_row_of(body.value.span.source_callsite()).0.max(first);
    // (The row it is written on, where it captures, is inside the frame:
    // the captures drawn there are made when it is created.)
    let captures_inside = first == def_row && !tcx.closure_captures(closure).is_empty();
    // (c13_02: a closure the type checker infers to be only `FnOnce` (its
    // body moves a captured value out) is consumed by its call: its code
    // runs at most once.)
    // A FnOnce bound at the call site alone does not require
    // consuming the environment of a noncapturing closure.
    let closure_ty = tcx
        .typeck(closure)
        .node_type(tcx.local_def_id_to_hir_id(closure));
    let by_value = match closure_ty.kind() {
        rustc_middle::ty::TyKind::Closure(_, args) => {
            args.as_closure().kind() == rustc_middle::ty::ClosureKind::FnOnce
        }
        _ => false,
    };
    let is_copy = tcx.type_is_copy_modulo_regions(
        crate::expr_visitor_utils::typing_env(tcx, tcx.local_def_id_to_hir_id(closure).owner),
        tcx.erase_and_anonymize_regions(closure_ty),
    );
    let captures = tcx.closure_captures(closure);
    let has_by_value_capture = captures.iter().any(|c|
        matches!(c.info.capture_kind, rustc_middle::ty::UpvarCapture::ByValue));
    let once = by_value && !is_copy && has_by_value_capture && closure_body_consumes_capture(tcx, closure);
    let callee_fnonce = enclosing_call_has_fnonce_bound(tcx, closure);
    let runs = if once { "runs when" } else { "runs each time" };
    let kind=closure_name(tcx, closure, bindings);
    let direct_copy=matches!(kind,ClosureName::Passed(_)) && tcx.closure_captures(closure).is_empty();
    let (text, label) = match kind {
        ClosureName::Bound(name) => {
            let n = styled_name_html(&name);
            let mut text = format!("Body of {n}: this code {runs} {n} is called, not when {n} is defined.");
            if once { text.push_str(&format!(" {n} can be called at most once: calling it consumes {n}.")); }
            else if by_value && is_copy && !captures.is_empty() {
                text.push_str(" The FnOnce bound allows the callee to consume a copy of this closure (each call consumes one copy).");
            }
            else if by_value && has_by_value_capture {
                text.push_str(&format!(" Calling {n} through a FnOnce bound consumes it (its body does not move its captures out)."));
            }
            if captures_inside { text.push_str(&format!(" {n} captures its variables on L{ROW}, when it is defined.")); }
            (text, name)
        }
        named => {
            let what = match named {
                ClosureName::Passed(callee) => format!("the closure passed to {}", styled_name_html(&callee)),
                _ => "the closure".to_owned(),
            };
            let mut text = format!("Body of {what}: this code {runs} the closure is called, not when it is created.");
            if once { text.push_str(" The closure can be called at most once: calling it consumes it."); }
            else if by_value && is_copy && !captures.is_empty() {
                if callee_fnonce {
                    text.push_str(" The FnOnce bound allows the callee to consume a copy of this closure (each call consumes one copy).");
                } else {
                    text.push_str(" Calling this closure through a FnOnce trait or bound consumes a copy of it (each call consumes one copy).");
                }
            }
            else if by_value && has_by_value_capture {
                if callee_fnonce {
                    text.push_str(" The FnOnce bound allows the callee to consume the closure (its body does not move its captures out).");
                } else {
                    text.push_str(" Calling this closure through a FnOnce trait or bound consumes it (its body does not move its captures out).");
                }
            }
            else if by_value && !captures.is_empty() {
                if callee_fnonce {
                    text.push_str(" The FnOnce bound allows the callee to consume the closure.");
                } else {
                    text.push_str(" Calling this closure through a FnOnce trait or bound consumes it.");
                }
            }
            else if by_value {
                if callee_fnonce {
                    text.push_str(" This closure captures nothing. A FnOnce bound allows the callee to consume its copy.");
                } else {
                    text.push_str(" This closure captures nothing; calling it through a FnOnce trait or bound consumes its copy.");
                }
            }
            if captures_inside { text.push_str(&format!(" The closure captures its variables on L{ROW}, when it is created.")); }
            (text, "closure".to_owned())
        }
    };
    ClosureFrame { first, last, text, label, def_row, direct_copy }
}

/// The placeholder for `ClosureFrame::def_row`'s line in its text.
const ROW: &str = "{ROW}";

/// The capture marks of the closures written directly in `parent` that
/// are drawn inline (`facts::draws_inline`), from their facts (`bodies`):
/// each move, borrow (and a named borrow's end) and drop of a captured
/// variable in the closure's code, on the captured variable's column.
/// Copies and reads say nothing about ownership; writes through a capture
/// are `teaching::CaptureWrite`'s.
pub(crate) fn capture_marks(tcx: TyCtxt<'_>, parent: LocalDefId, bodies: &[BodyFacts], bindings: &crate::expr_visitor_utils::BindingNameCache,
    parent_model: Option<&crate::facts::draw_model::BodyModel>) -> Vec<CaptureMark> {
    let mut out: Vec<CaptureMark> = Vec::new();
    let Some(parent_facts) = bodies.iter().find(|b| b.def_id == parent.to_def_id()) else { return out };
    for b in bodies {
        let Some(closure) = b.def_id.as_local() else { continue };
        if !crate::facts::draws_inline(tcx, closure) || tcx.opt_parent(b.def_id) != Some(parent.to_def_id()) { continue; }
        // A capture built only on imaginary edges cannot be called.
        if never_created(closure, parent, bodies) { continue; }
        let mir = &crate::portable::get_body_with_borrowck_facts(tcx, closure).body;
        let names = crate::facts::places::Names::new(tcx, mir, bindings);
        // (Whether every path that returns from the closure passes `at`:
        // its block dominates each `Return` block.)
        let every_return = |at: rustc_middle::mir::Location| {
            let dominators = mir.basic_blocks.dominators();
            mir.basic_blocks.iter_enumerated().filter(|(_, d)| matches!(d.terminator().kind, rustc_middle::mir::TerminatorKind::Return))
                .all(|(block, _)| dominators.dominates(at.block, block))
        };
        // (Each captured variable: its place in the closure's environment,
        // how it is captured, and the enclosing body's column it is
        // captured from, by the environment field.)
        // (The column: the captured place's own (`p.name`), else the
        // variable it starts at, by the capture's source local: a capture of
        // `*r` is drawn on r's column, named `*r`.)
        let mut captured: Vec<(PlaceId, Capture, String, bool, String)> = Vec::new();
        // (clfix1: what each captured reference points to, by field.)
        let mut referents: std::collections::BTreeMap<usize, Option<String>> = std::collections::BTreeMap::new();
        for (alias, _, kind) in &names.aliases {
            let Some(field) = alias.projection.iter().find_map(|p| match p {
                rustc_middle::mir::ProjectionElem::Field(f, _) => Some(f.index()), _ => None,
            }) else { continue };
            let mut sources = parent_facts.call_relationships.captures.iter().filter(|c| c.closure == b.def_id && c.field == field);
            let Some(cap) = sources.next() else { continue };
            let Some(source) = cap.source.clone() else { continue };
            // (One closure expression captures each field once.)
            if sources.any(|c| c.source.as_ref() != Some(&source)) { continue; }
            let column = if parent_facts.columns.iter().any(|c| c.name == source) { source.clone() } else {
                let Some(root) = cap.source_place.as_ref().and_then(|p| parent_facts.bindings.locals.get(&p.local())) else { continue };
                root.clone()
            };
            captured.push((PlaceId::new(tcx, *alias), *kind, column, cap.transfer == CaptureTransfer::Copy, source));
            referents.insert(field, model_referent(tcx, parent, parent_model, cap).or_else(|| capture_referent(tcx, parent, parent_facts, cap)));
        }
        // (Longest first: a capture of `p.a` before one of `p`.)
        captured.sort_by_key(|(p, ..)| std::cmp::Reverse(p.projection.len()));
        let capture_of = |place: &PlaceId| captured.iter().find(|(alias, ..)| alias.contains(place));
        // (The loans of a captured variable a named local of the closure
        // holds, by id: their ends are said too.)
        let mut named_loans: std::collections::BTreeMap<usize, (String, String, bool, String)> = std::collections::BTreeMap::new();
        for row in &b.rows {
            for ev in row.facts.iter().filter(|ev| ev.drop_route != DropRoute::Unwind) {
                let Some(place) = &ev.place else { continue };
                let Some((_, kind, source, copy, written)) = capture_of(place) else { continue };
                let n = styled_name_html(written);
                let by_value = *kind == Capture::ByValue;
                // (What the code acts on: the closure's own value captured
                // from the variable, its copy, or the variable itself
                // through the reference the closure captured.)
                let captured_value = if *copy { format!("the closure's copy of {n}") } else { format!("the closure's captured {n}") };
                let alias_len = captured.iter().find(|(a, ..)| a.contains(place)).map_or(0, |(a, ..)| a.projection.len());
                let whole = place.projection.len() == alias_len;
                // (clfix1: a place reached through a reference the closure
                // holds, `*r` of a captured `r: &String`, or a capture of
                // `*r` itself: the code acts on what the reference points to,
                // never on the reference.)
                let through_ref = place.projection[alias_len..].contains(&crate::facts::schema::EndProjection::Deref);
                let deref_capture = written.starts_with('*');
                let field = place.projection.iter().find_map(|p| match p { crate::facts::schema::EndProjection::Field(f) => Some(*f), _ => None });
                let referent = field.and_then(|f| referents.get(&f).cloned().flatten()).map(|r| format!(" ({r})")).unwrap_or_default();
                let reached: Option<String> = if through_ref && by_value {
                    Some(format!("what {n} points to{referent}, through the {}", if *copy { format!("closure's copy of {n}") } else { format!("reference the closure captured from {n}") }))
                } else if through_ref {
                    Some(format!("what {n} points to{referent}, through the closure's captured reference to {n}"))
                } else if deref_capture {
                    let r = styled_name_html(written.trim_start_matches('*'));
                    Some(format!("what {r} pointed to when the closure was created{referent}, through the closure's captured reference"))
                } else { None };
                let mut occurrences = vec![ev.occurrence];
                let (event, text) = match &ev.fact {
                    Fact::Move { to, .. } if by_value => {
                        let what = if whole { captured_value.clone() } else { format!("part of {captured_value}") };
                        let text = match to.as_str() {
                            // (clfix1 class 6: said on every path only where the
                            // move's MIR block dominates each `return`.)
                            "<return>" if every_return(ev.occurrence.at) => format!("When the closure body returns, {what} is moved out as the closure's return value"),
                            "<return>" => format!("On the path where the closure body returns it here, {what} is moved out as the closure's return value"),
                            "<temp>" | "<operand>" => format!("When this code in the closure body runs, {what} is moved out"),
                            call if call.ends_with("()") => format!("When this call in the closure body runs, {what} is moved into {}", styled_name_html(call.trim_end_matches("()"))),
                            var => format!("When this line of the closure body runs, {what} is moved to {}", styled_name_html(var)),
                        };
                        ("closure_body_move", text)
                    }
                    Fact::Borrow { loan, kind: bk, holder, .. } => {
                        let info = b.loans.iter().find(|l| l.loan == *loan);
                        let verb = match bk { FactBorrowKind::Shared => "immutably borrows", FactBorrowKind::Mut => "mutably borrows", FactBorrowKind::Unique => "uniquely borrows" };
                        let what = reached.clone().unwrap_or_else(|| if by_value { captured_value.clone() } else { format!("{n} through the closure's captured reference") });
                        let call = info.and_then(|i| i.to_call.clone().or_else(|| i.in_macro.clone()))
                            .or_else(|| holder.strip_suffix("()").map(str::to_owned));
                        let text = if let Some(call) = call.filter(|_| holder.ends_with("()") || holder == "<temp>") {
                            // (clfix1 class 2: where the borrow ends, by its end's MIR
                            // location: on the call's return edge, "until it returns";
                            // at a temporary's drop the call's result keeps it to
                            // (a `MutexGuard`), "until that temporary is dropped"; a
                            // call that never returns ends it only by unwinding.)
                            let ends: Vec<&crate::facts::schema::Ev> = row.facts.iter().filter(|e| matches!(&e.fact, Fact::BorrowEnd { loan: l, .. } if l == loan)).collect();
                            let call = styled_name_html(call.trim_end_matches("()"));
                            let is_call_return = |at: rustc_middle::mir::Location| at.statement_index == mir[at.block].statements.len()
                                && matches!(mir[at.block].terminator().kind, rustc_middle::mir::TerminatorKind::Call { .. });
                            let temp_at = |at: rustc_middle::mir::Location| row.facts.iter().find_map(|e| match &e.fact {
                                Fact::TempDrop { what, .. } if e.occurrence.at == at => Some(what.clone()), _ => None });
                            let until = match ends.as_slice() {
                                [] => String::new(),
                                [e] if matches!(&e.fact, Fact::BorrowEnd { why, .. } if why == "non-returning call") =>
                                    format!("; {call} never returns, so this borrow ends only if it unwinds"),
                                [e] if temp_at(e.occurrence.at).is_some() => format!(", until the temporary created by {} is dropped at the end of this statement",
                                    crate::facts::draw_model::temporary_source_words(&temp_at(e.occurrence.at).unwrap_or_default())),
                                // (NC12: the call whose return ends the loan, which
                                // is not the borrowing call when its result carries
                                // the loan on: `data.iter().sum()` holds it until
                                // `sum` returns.)
                                ends if ends.iter().all(|e| is_call_return(e.occurrence.at)) => {
                                    let enders: std::collections::BTreeSet<Option<String>> = ends.iter().map(|e| match &mir[e.occurrence.at.block].terminator().kind {
                                        rustc_middle::mir::TerminatorKind::Call { func, fn_span, .. } => crate::facts::draw_model::callee_name(tcx, func, *fn_span),
                                        _ => None,
                                    }).collect();
                                    match enders.into_iter().collect::<Vec<_>>().as_slice() {
                                        [Some(ender)] => format!(", until {} returns", styled_name_html(ender.trim_end_matches("()"))),
                                        _ => String::new(),
                                    }
                                }
                                _ => String::new(),
                            };
                            occurrences.extend(ends.iter().map(|e| e.occurrence));
                            let receiver = ends.iter().any(|e| {
                                let at=e.occurrence.at;
                                is_call_return(at) && matches!(&mir[at.block].terminator().kind,
                                    rustc_middle::mir::TerminatorKind::Call {func,..}
                                    if func.const_fn_def().and_then(|(id,_)|tcx.trait_of_assoc(id))
                                        .and_then(|id| tcx.fn_trait_kind_from_def_id(id)).is_some())
                            });
                            if receiver && whole && !by_value && matches!(bk, FactBorrowKind::Shared) {
                                format!("This closure borrows {n} through its capture for the duration of the call")
                            } else {
                                format!("When this call in the closure body runs, {call} {verb} {what}{until}")
                            }
                        } else if !holder.starts_with('<') && !ev.loan_holders.is_empty() {
                            named_loans.insert(*loan, (source.clone(), holder.clone(), by_value, written.clone()));
                            format!("When this line of the closure body runs, {} {verb} {what}", styled_name_html(holder))
                        } else if holder == "<return>" {
                            // (A reference the closure returns, `|| &mut x`.)
                            let kind = match bk { FactBorrowKind::Mut => "a mutable", FactBorrowKind::Unique => "a unique", FactBorrowKind::Shared => "a shared" };
                            let ret_lead = if every_return(ev.occurrence.at) { "When the closure body returns, it returns" } else { "On the path where the closure body returns it here, it returns" };
                            let target = field.and_then(|f| referents.get(&f).cloned().flatten()).unwrap_or_else(|| format!("what {n} points to"));
                            if through_ref && by_value {
                                // (clfix1 class 3: `move || p` with `p: &i32`
                                // returns p's reference, not one to the closure's
                                // copy: MIR reborrows `*(_1.0)`.)
                                let from = if *copy { format!("the closure's copy of {n}") } else { format!("the reference the closure captured from {n}") };
                                format!("{ret_lead} {from}, {kind} reference to {target}, to the caller")
                            } else if through_ref {
                                format!("{ret_lead} {kind} reference to {target}, made through the closure's captured reference to {n}, to the caller")
                            } else {
                                let through = if by_value { format!("to {captured_value}") } else { format!("to {n}, made through the closure's captured reference,") };
                                format!("{ret_lead} {kind} reference {through} to the caller")
                            }
                        } else { continue };
                        ("closure_body_borrow", text)
                    }
                    // (A Copy value the closure returns, `move || n`.)
                    Fact::Copy { to, .. } if to == "<return>" => {
                        let what = if !by_value { format!("{n}, read through the closure's captured reference,") }
                            else if *copy { format!("{n}'s value (the copy the closure holds)") } else { captured_value.clone() };
                        let when = if every_return(ev.occurrence.at) { "When the closure body returns, it returns" } else { "On the path where the closure body returns it here, it returns" };
                        ("closure_body_copy", format!("{when} a copy of {what} to the caller"))
                    }
                    Fact::Drop { how, .. } if by_value && *how != DropHow::NothingToDrop => {
                        let what = if whole { captured_value.clone() } else { format!("part of {captured_value}") };
                        ("closure_body_drop", format!("When the closure body runs to here, {what} is dropped"))
                    }
                    _ => continue,
                };
                // (A local of the closure that takes or borrows the captured
                // value says so on its own column too: it names where its
                // value comes from, which no arrow there draws.)
                let taker = match &ev.fact {
                    Fact::Move { to, .. } if by_value => Some(to.clone()),
                    Fact::Borrow { holder, .. } if !ev.loan_holders.is_empty() => Some(holder.clone()),
                    _ => None,
                }.filter(|t| b.bindings.locals.values().any(|l| l == t));
                if let Some(t) = taker {
                    if !out.iter().any(|m| m.local && m.source == t && m.row == row.line && m.text == text) {
                        out.push(CaptureMark { source: t, row: row.line, event, text: text.clone(), closure: Some(b.def_id), occurrences: occurrences.clone(), tokens: Vec::new(), local: true });
                    }
                }
                if let Some(m) = out.iter_mut().find(|m| !m.local && m.source == *source && m.row == row.line && m.text == text) {
                    m.occurrences.extend(occurrences);
                    continue;
                }
                out.push(CaptureMark { source: source.clone(), row: row.line, event, text, closure: Some(b.def_id), occurrences, tokens: Vec::new(), local: false });
            }
        }
        for row in &b.rows {
            for ev in row.facts.iter().filter(|ev| ev.drop_route != DropRoute::Unwind) {
                let Fact::BorrowEnd { loan, .. } = &ev.fact else { continue };
                let Some((source, holder, by_value, written)) = named_loans.get(loan) else { continue };
                let n = styled_name_html(written);
                let what = if *by_value { format!("the closure's captured {n}") } else { format!("{n} (through the closure's captured reference)") };
                let text = format!("When the closure body runs, {}'s borrow of {what} ends here", styled_name_html(holder));
                if let Some(m) = out.iter_mut().find(|m| !m.local && m.source == *source && m.row == row.line && m.text == text) {
                    m.occurrences.push(ev.occurrence);
                    continue;
                }
                out.push(CaptureMark { source: source.clone(), row: row.line, event: "closure_body_end", text: text.clone(), closure: Some(b.def_id), occurrences: vec![ev.occurrence], tokens: Vec::new(), local: false });
                // (And on the holder's own column, which names whose borrow ends.)
                if b.bindings.locals.values().any(|l| l == holder) {
                    out.push(CaptureMark { source: holder.clone(), row: row.line, event: "closure_body_end", text, closure: Some(b.def_id), occurrences: vec![ev.occurrence], tokens: Vec::new(), local: true });
                }
            }
        }
        // (A temporary of the closure's code with nothing of the closure's
        // own drawn on its row, `*m.lock().unwrap() += 1` with `m` captured:
        // its drop is said on that row's capture mark, D46.3's statement
        // moved to where the code is written. Every drop is stated.)
        let body_id = crate::facts::draw_model::BodyId::new(b.def_id, tcx.def_path_str(b.def_id));
        for row in &b.rows {
            if local_rows(b).contains(&row.line) { continue; }
            let Some(home) = out.iter().position(|m| !m.local && m.closure == Some(b.def_id) && m.row == row.line && m.event != "closure_param") else { continue };
            for ev in row.facts.iter().filter(|ev| ev.drop_route != DropRoute::Unwind) {
                let Fact::TempDrop { place, what, remainder, early_exit: None, .. } = &ev.fact else { continue };
                if remainder.value == crate::facts::schema::TempValue::Empty { continue; }
                let text = format!("When the closure body runs, the temporary created by {} is dropped here",
                    crate::facts::draw_model::temporary_source_words(what));
                let effect = crate::facts::draw_model::EffectId { body: body_id.clone(), occurrence: ev.occurrence,
                    slot: crate::facts::draw_model::EffectSlot::Place(place.clone()), role: crate::facts::draw_model::EffectKind::TempDrop };
                let source = out[home].source.clone();
                out.push(CaptureMark { source, row: row.line, event: "closure_body_temp_drop", text, closure: Some(b.def_id), occurrences: Vec::new(),
                    tokens: vec![crate::facts::draw_model::sites::effect_stmt(&effect)], local: false });
            }
        }
    }
    out
}

/// The rows where the closure's code acts on a place of its own that has a
/// column (a local or a parameter, not the captured environment): its
/// own drawing has a mark there.
pub(crate) fn local_rows(b: &BodyFacts) -> std::collections::BTreeSet<usize> {
    b.rows.iter().filter(|row| row.facts.iter().any(|ev| ev.drop_route != DropRoute::Unwind
        && ev.place.as_ref().is_some_and(|p| p.local.as_usize() != 1 && b.bindings.locals.contains_key(&p.local))))
        .map(|row| row.line).collect()
}

/// `data-rv-kind` of a closure body's frame.
pub(crate) const FRAME: &str = "closure_frame";

/// The frames of the inline closures in `bodies`, as SVG drawn beneath
/// every mark: a light dashed box across the panel over the closure's
/// rows, with its hover text. Theme colours only (`--rv-line-number`).
pub(crate) fn frames_svg(vd: &crate::svg_generator::data::VisualizationData, bodies: &[super::SingleBody], width: i32, drawing: &super::super::rv_attrs::Drawing) -> String {
    use crate::row_space::{ModelRow, SvgRow};
    use crate::svg_generator::data::LINE_SPACE;
    use super::super::layout::get_y_axis_pos;
    let Some(rows) = vd.rows.as_ref() else { return String::new() };
    let first_rows = rows.first_svg_rows();
    // (Frames that share a row, two closures written on one line, are
    // drawn as one, with both texts.)
    let mut frames: Vec<ClosureFrame> = Vec::new();
    // (The row it is written on, as the code panel numbers it.)
    let mut own: Vec<ClosureFrame> = bodies.iter().filter_map(|b| b.closure_frame.as_ref()).map(|f| {
        let line = rows.panel_line_of(ModelRow(f.def_row)).map_or(f.def_row, |l| l.0);
        ClosureFrame { text: f.text.replace(ROW, &line.to_string()), ..f.clone() }
    }).collect();
    own.sort_by_key(|f| (f.first, f.last));
    for f in &own {
        match frames.last_mut() {
            Some(prev) if f.first <= prev.last => {
                prev.last = prev.last.max(f.last);
                if !prev.text.split("&lt;br&gt;").any(|t| t == f.text) { prev.text = format!("{}&lt;br&gt;{}", prev.text, f.text); }
                if prev.label != f.label { prev.label = "closure".to_owned(); }
            }
            _ => frames.push(f.clone()),
        }
    }
    let mut out = String::new();
    for frame in &frames {
        // (The frame's top row: its first row shown, or the next one.)
        let Some((_, &SvgRow(top))) = first_rows.range(ModelRow(frame.first)..=ModelRow(frame.last)).next() else { continue };
        let Some((_, &SvgRow(bottom_first))) = first_rows.range(ModelRow(frame.first)..=ModelRow(frame.last)).next_back() else { continue };
        // (The last row of the frame's last line: the rows added below it
        // for its arrows are its own.)
        let bottom = rows.next_numbered_after(SvgRow(bottom_first)).map_or(bottom_first, |SvgRow(next)| next.saturating_sub(1).max(bottom_first));
        let half = LINE_SPACE / 2;
        let y = get_y_axis_pos(top) - half + 2;
        let h = get_y_axis_pos(bottom) + half - 2 - y;
        let rv = super::super::rv_attrs::Rv::new(FRAME).on(super::super::rv_attrs::Stands::Frame, &frame.label).rows(top, bottom);
        out.push_str(&format!(
            "        <rect class=\"closure-frame tooltip-trigger\" x=\"4\" y=\"{y}\" width=\"{}\" height=\"{h}\" rx=\"8\" ry=\"8\" \
             style=\"fill:var(--rv-line-number);fill-opacity:0.07;stroke:var(--rv-line-number);stroke-opacity:0.7;stroke-width:1;stroke-dasharray:5 3;\" \
             data-tooltip-text=\"{}\"{}/>\n",
            (width - 8).max(0), frame.text, drawing.slot(rv)));
    }
    if out.is_empty() { return out; }
    format!("    <g id=\"closure_frames\">\n{out}    </g>\n")
}

/// Whether every aggregate constructing this closure in the parent
/// lies outside the normal CFG. Both arms of a literal test are normal.
pub(crate) fn never_created(closure: LocalDefId, parent: LocalDefId, bodies: &[BodyFacts]) -> bool {
    let Some(parent_facts) = bodies.iter().find(|b| b.def_id == parent.to_def_id()) else { return false };
    let created: Vec<_> = parent_facts.call_relationships.captures.iter().filter(|c| c.closure == closure.to_def_id()).map(|c| c.aggregate.block).collect();
    !created.is_empty() && created.iter().all(|block| parent_facts.dead_blocks.contains(block))
}

/// txfix3 item 1: what a captured reference points to as the closure is
/// created, as the enclosing body's model says what the source variable's
/// reference refers to on the row the closure is built (its column's
/// reference contents, `PlaceModel::contents`): a part of a place by that
/// part, "the Some payload of o2", "an element of v", never the whole place
/// a loan of it is of (`x` from `o2.as_ref()` borrows `o2` but points to its
/// payload). None where the contents aren't known on every path there, or
/// name the caller's value or a constant (`capture_referent` says those).
fn model_referent(tcx: TyCtxt<'_>, parent: LocalDefId, model: Option<&crate::facts::draw_model::BodyModel>, cap: &crate::facts::call_relationships::Capture) -> Option<String> {
    use crate::row_space::RowOf;
    let model = model?;
    let name = cap.source.as_deref()?.trim_start_matches('*');
    let place = model.places.values().find(|p| p.name == name)?;
    let mir = &crate::portable::get_body_with_borrowck_facts(tcx, parent).body;
    let row = tcx.row_of(mir.source_info(cap.aggregate).span.source_callsite()).0;
    let mut labels: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for ((_, r), targets) in &place.contents {
        if *r != row { continue; }
        let targets = targets.as_ref()?;
        if targets.is_empty() || targets.iter().any(|t| t.caller || t.constant) { return None; }
        labels.extend(crate::svg_generator::svg_frontend::titles::reference_target_labels(targets));
    }
    (!labels.is_empty()).then(|| labels.into_iter().collect::<Vec<_>>().join(" or "))
}

/// clfix1: what a captured reference points to as the closure is created,
/// by the enclosing body's loans: for a capture by reference, the loans its
/// borrow is made through (`made_through`, rustc's borrow set); for one by
/// value (a copied or moved reference), the loans held both by the source
/// variable and by the closure the environment is built into. A caller's
/// loan is "the caller's value". None where the facts name none.
fn capture_referent(tcx: TyCtxt<'_>, parent: LocalDefId, parent_facts: &BodyFacts, cap: &crate::facts::call_relationships::Capture) -> Option<String> {
    use crate::facts::schema::LoanSource;
    let words = |ids: &mut dyn Iterator<Item = &crate::facts::schema::LoanInfo>| -> Option<String> {
        let mut names: Vec<String> = ids.map(|l| if l.source == LoanSource::Caller { "the caller's value".to_owned() } else { l.lender.clone() }).collect();
        names.sort(); names.dedup();
        (!names.is_empty() && names.iter().all(|n| !n.starts_with('*'))).then(|| names.iter().map(|n| if n.starts_with("the ") { n.clone() } else { styled_name_html(n) }).collect::<Vec<_>>().join(" or "))
    };
    if let Some(issue) = cap.issue {
        let through: Vec<usize> = parent_facts.loans.iter().filter(|l| l.issue == Some(issue)).flat_map(|l| l.made_through.iter().copied()).collect();
        if !through.is_empty() {
            return words(&mut parent_facts.loans.iter().filter(|l| through.contains(&l.loan)));
        }
    }
    let src = cap.source_place.as_ref()?.local();
    let mir = &crate::portable::get_body_with_borrowck_facts(tcx, parent).body;
    let rustc_middle::mir::StatementKind::Assign(a) = &mir[cap.aggregate.block].statements.get(cap.aggregate.statement_index)?.kind else { return None };
    let dest = PlaceId::local(a.0.local);
    let src = PlaceId::local(src);
    words(&mut parent_facts.loans.iter().filter(|l| l.holders.contains(&src) && l.holders.contains(&dest)))
        // (A closure passed straight to a call is built into a temporary no
        // loan names: then the source's loans, where they all lend one place.)
        .or_else(|| {
            let held: Vec<&crate::facts::schema::LoanInfo> = parent_facts.loans.iter().filter(|l| l.holders.contains(&src)).collect();
            let one = held.first().is_some_and(|f| held.iter().all(|l| l.lender == f.lender && l.source == f.source));
            if one { words(&mut held.into_iter()) } else { None }
        })
}
