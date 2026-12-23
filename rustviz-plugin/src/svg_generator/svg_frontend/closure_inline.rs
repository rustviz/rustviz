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

use crate::facts::schema::BodyFacts;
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

/// A frame's text names the library call that runs its closure (`map`,
/// `unwrap_or_else`), where the enclosing body has that call.
pub(crate) fn say_who_calls(bodies: &mut [super::SingleBody]) {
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
