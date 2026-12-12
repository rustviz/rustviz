//! D53: the transfer census's own MIR facts. Every runtime transfer the
//! census inventories (a move, a copy, a parameter's value arriving from the
//! caller, a store, a loan's start and its end) owes a typed statement; these
//! are the facts its requirement is typed by where the fact layer's endpoint
//! is a compiler temporary (`<temp>`, `<operand>`): where the value really
//! goes, from the MIR use of that temporary, never from its spelling.
use super::*;
use rustc_middle::mir::{CallSource, Location, Operand};

/// Where a value copied or moved into a compiler temporary goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Consumer {
    /// An operator's or a condition's operand, or a `Copy` value fed to
    /// `?` (answer 3, D51): no teaching fact. `operator`, `condition`, `try`.
    Operand(&'static str),
    /// A call the desugaring makes (`?`'s `branch`, a `for` loop's
    /// `into_iter`, an index): the written construct's, by its tag.
    Protocol(&'static str),
    /// The written call it is passed to, by its callee as written.
    Call(String),
    /// The place is itself the callee (`f(a)` copies `f` to call it).
    SelfCall,
    /// An aggregate the program builds (`Some(s)`, `(p, q)`): what it is
    /// called ("tuple", "array", its constructor `Some`).
    Aggregate(String),
    /// A store into a static (`NAME = v`), by its path.
    Static { #[serde(skip)] def: rustc_hir::def_id::DefId, name: String },
    /// The function's return value.
    Caller,
    /// Nothing reads the temporary before its storage ends: the value is
    /// discarded (`o?;`), given to no place.
    Discarded,
}

/// Where the value the transfer at `at` reads goes, when the fact layer
/// names no destination (a compiler temporary's): the instruction there,
/// else the first use of the temporary it stores into, following plain
/// copies and moves of it (a few steps, in order, through `goto`s and
/// call returns). `None`: the MIR doesn't say in these terms.
pub(crate) fn consumer<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, statics: &BTreeMap<Local, rustc_hir::def_id::DefId>, names: &BTreeMap<Local, String>, at: Location) -> Option<Consumer> {
    let data = body.basic_blocks.get(at.block)?;
    match data.statements.get(at.statement_index).map(|s| &s.kind) {
        Some(StatementKind::Assign(assign)) => match &assign.1 {
            Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) => Some(Consumer::Operand("operator")),
            Rvalue::Discriminant(..) => Some(Consumer::Operand("condition")),
            Rvalue::Aggregate(..) => aggregate(tcx, body, at),
            Rvalue::Use(_) | Rvalue::Cast(..) | Rvalue::Ref(..) | Rvalue::RawPtr(..) | Rvalue::CopyForDeref(_) => stored(tcx, body, statics, names, assign.0, at, 0),
            _ => None,
        },
        Some(_) => None,
        None => call_consumer(tcx, body, names, at, None),
    }
}

/// What an aggregate built at `at` is called; one a macro's expansion
/// builds (`format_args!`'s arguments inside `println!`) is the macro's,
/// as the student wrote it.
fn aggregate<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location) -> Option<Consumer> {
    if let Some(name) = written_macro(body.source_info(at).span) { return Some(Consumer::Call(name)); }
    transfers::built_at(tcx, body, &BTreeMap::new(), at).map(|b| Consumer::Aggregate(match b {
        transfers::Built::Tuple => "tuple".to_owned(),
        transfers::Built::Array => "array".to_owned(),
        transfers::Built::Named(name) => name,
    }))
}

/// Where a value stored into `place` at `at` goes.
fn stored<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, statics: &BTreeMap<Local, rustc_hir::def_id::DefId>, names: &BTreeMap<Local, String>, place: Place<'tcx>, at: Location, depth: usize) -> Option<Consumer> {
    if let Some(&def) = statics.get(&place.local).filter(|_| !place.projection.is_empty()) { return Some(Consumer::Static { def, name: tcx.def_path_str(def) }); }
    if place.local == rustc_middle::mir::RETURN_PLACE { return Some(Consumer::Caller); }
    // (Only a compiler temporary's single slot is followed: a binding the
    // student wrote is a destination the facts name.)
    if !place.projection.is_empty() || body.local_kind(place.local) != rustc_middle::mir::LocalKind::Temp
        || body.local_decls[place.local].is_user_variable() || depth > 6 {
        return None;
    }
    let local = place.local;
    let reads = |op: &Operand<'tcx>| op.place().is_some_and(|p| p.local == local);
    let mut location = Location { block: at.block, statement_index: at.statement_index + 1 };
    for _ in 0..16 {
        let data = body.basic_blocks.get(location.block)?;
        for (statement_index, stmt) in data.statements.iter().enumerate().skip(location.statement_index) {
            let here = Location { block: location.block, statement_index };
            if matches!(stmt.kind, StatementKind::StorageDead(l) if l == local) { return Some(Consumer::Discarded); }
            let StatementKind::Assign(assign) = &stmt.kind else { continue };
            // (An index operand, `xs[i]`: the indexing's operator.)
            if assign.0.projection.iter().any(|e| matches!(e, ProjectionElem::Index(l) if l == local)) { return Some(Consumer::Operand("operator")); }
            let used = match &assign.1 {
                Rvalue::Use(op) | Rvalue::Cast(_, op, _) | Rvalue::Repeat(op, _) => reads(op),
                Rvalue::BinaryOp(_, ops) => reads(&ops.0) || reads(&ops.1),
                Rvalue::UnaryOp(_, op) => reads(op),
                Rvalue::Aggregate(_, ops) => ops.iter().any(reads),
                Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) | Rvalue::Discriminant(p) | Rvalue::CopyForDeref(p) => p.local == local,
                _ => false,
            } || matches!(&assign.1, Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Ref(_, _, p)
                if p.projection.iter().any(|e| matches!(e, ProjectionElem::Index(l) if l == local)));
            if !used { continue; }
            return match &assign.1 {
                _ if matches!(&assign.1, Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Ref(_, _, p) if p.local != local) => Some(Consumer::Operand("operator")),
                Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) => Some(Consumer::Operand("operator")),
                Rvalue::Discriminant(..) => Some(Consumer::Operand("condition")),
                Rvalue::Aggregate(..) => aggregate(tcx, body, here),
                // (A reborrow of it, or a borrow of the temporary, passes the
                // value on: where that reference goes.)
                Rvalue::Use(_) | Rvalue::Cast(..) | Rvalue::Ref(..) | Rvalue::CopyForDeref(_) => stored(tcx, body, statics, names, assign.0, here, depth + 1),
                _ => None,
            };
        }
        let terminator = data.terminator();
        let here = body.terminator_loc(location.block);
        match &terminator.kind {
            TerminatorKind::SwitchInt { discr, .. } if reads(discr) => return Some(Consumer::Operand("condition")),
            TerminatorKind::Assert { cond, .. } if reads(cond) => return Some(Consumer::Operand("condition")),
            TerminatorKind::Call { func, args, .. } if reads(func) || args.iter().any(|a| reads(&a.node)) => return call_consumer(tcx, body, names, here, Some(local)),
            TerminatorKind::Goto { target } => location = Location { block: *target, statement_index: 0 },
            TerminatorKind::Call { target: Some(target), .. } | TerminatorKind::Drop { target, .. } | TerminatorKind::Assert { target, .. } =>
                location = Location { block: *target, statement_index: 0 },
            _ => return None,
        }
    }
    None
}

/// The call at `at` a value is passed to (`local`'s, or the transfer's
/// own operand there).
fn call_consumer<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, names: &BTreeMap<Local, String>, at: Location, local: Option<Local>) -> Option<Consumer> {
    let TerminatorKind::Call { func, call_source, .. } = &body.basic_blocks.get(at.block)?.terminator().kind else {
        return match &body[at.block].terminator().kind {
            TerminatorKind::SwitchInt { .. } | TerminatorKind::Assert { .. } => Some(Consumer::Operand("condition")),
            _ => None,
        };
    };
    if local.is_some_and(|l| func.place().is_some_and(|p| p.local == l)) { return Some(Consumer::SelfCall); }
    match call_source {
        CallSource::OverloadedOperator => return Some(Consumer::Operand("operator")),
        CallSource::MatchCmp => return Some(Consumer::Operand("condition")),
        _ => {}
    }
    if let Some(tag) = call_protocol(tcx, func) {
        return Some(if tag == "try" { Consumer::Operand("try") } else { Consumer::Protocol(tag) });
    }
    written_callee_at(tcx, body, at, names).map(|name| Consumer::Call(name.trim_matches('`').to_owned()))
}

#[derive(Clone, Debug)]
pub(crate) enum ParamPart {
    Field(String),
    Element(u64),
    LastElement,
    ElementsRange(u64, u64),
    ElementsFrom(u64),
}

impl ParamPart {
    pub(crate) fn words(&self, style: &dyn Fn(&str) -> String) -> String {
        match self {
            ParamPart::Field(name) => format!("field {}", style(name)),
            ParamPart::Element(offset) => format!("element {offset}"),
            ParamPart::LastElement => "the last element".to_owned(),
            ParamPart::ElementsRange(from, last) => format!("elements {from} to {last}"),
            ParamPart::ElementsFrom(from) => format!("the elements from {from} on"),
        }
    }
}

/// A parameter's value arriving from the caller where the student's
/// pattern takes it apart (`fn f(P { name, .. }: P)`, `W(w0, ..)`,
/// `[first, ..]`, `&(x, y)`): the binding, the statement that gives it its
/// part of the argument, that part ("field name", "element 0")
/// and how it is bound.
#[derive(Clone, Debug)]
pub(crate) struct ParamArrival {
    pub local: Local,
    pub at: Location,
    /// The part of the argument, outermost last, and whether the argument
    /// is a reference (the part is of the value it points to).
    pub part: Vec<ParamPart>,
    pub through_reference: bool,
    /// `move`, `copy`, `shared` or `mut`.
    pub how: &'static str,
    /// The body is a closure's: its caller is whoever calls the closure.
    pub closure: bool,
}

/// The parts of the parameters the body's patterns bind, by binding.
/// A displayed parameter (`s: String`) has its own arrow from the caller.
pub(crate) fn param_arrivals<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts) -> Vec<ParamArrival> {
    use rustc_middle::mir::BorrowKind;
    let running = running_blocks(tcx, body);
    // (A closure's first argument is its captures, not the caller's value.)
    let closure = tcx.is_closure_like(body.source.def_id());
    let args: BTreeSet<Local> = body.args_iter().skip(usize::from(closure))
        .filter(|a| !facts.bindings.locals.contains_key(a)).collect();
    let mut out = Vec::new();
    for (block, data) in body.basic_blocks.iter_enumerated().filter(|(b, d)| running.contains(b) && !d.is_cleanup) {
        for (statement_index, stmt) in data.statements.iter().enumerate() {
            let StatementKind::Assign(assign) = &stmt.kind else { continue };
            let lhs = assign.0;
            if !lhs.projection.is_empty() || !facts.bindings.locals.contains_key(&lhs.local) { continue; }
            let (place, how) = match &assign.1 {
                Rvalue::Use(Operand::Move(p)) => (*p, "move"),
                Rvalue::Use(Operand::Copy(p)) | Rvalue::CopyForDeref(p) => (*p, "copy"),
                Rvalue::Ref(_, BorrowKind::Shared, p) => (*p, "shared"),
                Rvalue::Ref(_, BorrowKind::Mut { .. }, p) => (*p, "mut"),
                _ => continue,
            };
            if !args.contains(&place.local) || place.projection.is_empty() && how != "shared" && how != "mut" { continue; }
            let through_reference = place.projection.first() == Some(&ProjectionElem::Deref);
            let mut part = Vec::new();
            let mut ty = rustc_middle::mir::PlaceTy::from_ty(body.local_decls[place.local].ty);
            for elem in place.projection.iter() {
                let words = match elem {
                    ProjectionElem::Field(field, _) => match ty.ty.kind() {
                        rustc_middle::ty::Adt(def, _) if def.is_struct() => Some(ParamPart::Field(def.non_enum_variant().fields[field].name.to_string())),
                        _ => Some(ParamPart::Field(field.index().to_string())),
                    },
                    ProjectionElem::ConstantIndex { offset, from_end: false, .. } => Some(ParamPart::Element(offset)),
                    ProjectionElem::ConstantIndex { offset: 1, from_end: true, .. } => Some(ParamPart::LastElement),
                    ProjectionElem::Subslice { from, to, from_end: false } if to > from => Some(ParamPart::ElementsRange(from, to - 1)),
                    ProjectionElem::Subslice { from, from_end: true, .. } => Some(ParamPart::ElementsFrom(from)),
                    ProjectionElem::Deref => None,
                    // (A part these words can't name: say less, no arrival.)
                    _ => { part.clear(); break; }
                };
                part.extend(words);
                ty = ty.projection_ty(tcx, elem);
            }
            if part.is_empty() && !place.projection.is_empty() && !(through_reference && place.projection.len() == 1) { continue; }
            out.push(ParamArrival { local: lhs.local, at: Location { block, statement_index }, part, through_reference, how, closure });
        }
    }
    out
}

/// "field name of the argument the caller passes to f", "field 0 of the
/// value the caller's reference points to": a parameter's part in words
/// (`function` as the text names it).
pub(crate) fn argument_part_words(arrival: &ParamArrival, function: &str, style: &dyn Fn(&str) -> String) -> String {
    let root = match (arrival.through_reference, arrival.closure) {
        (true, _) => "the value the caller's reference points to".to_owned(),
        (false, true) => "the argument the closure is called with".to_owned(),
        (false, false) => format!("the argument the caller passes to {function}"),
    };
    arrival.part.iter().fold(root, |words, p| format!("{} of {words}", p.words(style)))
}

/// The outermost function-like macro the student wrote that `span` comes
/// from (`println!`), if any.
pub(crate) fn written_macro(span: rustc_span::Span) -> Option<String> {
    let (mut span, mut written) = (span, None);
    while span.from_expansion() {
        let data = span.ctxt().outer_expn_data();
        if let rustc_span::hygiene::ExpnKind::Macro(rustc_span::hygiene::MacroKind::Bang, name) = data.kind { written = Some(format!("{name}!")); }
        span = data.call_site;
    }
    written
}

/// The parameters the body never reads (`fn show(_s: &String) {}`, a
/// `Drop::drop` that ignores `self`): a reference among them holds the
/// caller's loan without a last use in this function (D14).
pub(crate) fn unused_args(body: &Body<'_>) -> BTreeSet<Local> {
    use rustc_middle::mir::visit::{PlaceContext, Visitor};
    struct Uses(BTreeSet<Local>);
    impl<'tcx> Visitor<'tcx> for Uses {
        fn visit_local(&mut self, local: Local, context: PlaceContext, _: Location) {
            if context.is_use() && !matches!(context, PlaceContext::MutatingUse(rustc_middle::mir::visit::MutatingUseContext::Drop)) { self.0.insert(local); }
        }
    }
    let mut uses = Uses(BTreeSet::new());
    uses.visit_body(body);
    body.args_iter().filter(|a| !uses.0.contains(a)).collect()
}

/// The statements that read a value out of a union's field (`unsafe {
/// w.u.a }`), by location.
/// txfix14: the statements that store into a union's field (`d.a = 3`):
/// the fields share the union's storage, so the store overwrites what the
/// union held in place; it drops nothing and gives it no new resource.
pub(crate) fn union_writes<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> BTreeSet<Location> {
    let mut out = BTreeSet::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, stmt) in data.statements.iter().enumerate() {
            let StatementKind::Assign(assign) = &stmt.kind else { continue };
            if assign.0.iter_projections().any(|(base, elem)| matches!(elem, ProjectionElem::Field(..)) && base.ty(body, tcx).ty.is_union()) {
                out.insert(Location { block, statement_index });
            }
        }
    }
    out
}

pub(crate) fn union_reads<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> BTreeSet<Location> {
    let through_union = |place: Place<'tcx>| place.iter_projections().any(|(base, elem)|
        matches!(elem, ProjectionElem::Field(..)) && base.ty(body, tcx).ty.is_union());
    let mut out = BTreeSet::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, stmt) in data.statements.iter().enumerate() {
            let StatementKind::Assign(assign) = &stmt.kind else { continue };
            if let Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) = &assign.1 {
                if through_union(*p) { out.insert(Location { block, statement_index }); }
            }
        }
    }
    out
}
