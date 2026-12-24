//! Collect operands with rustc's own place visitor. There is one step per
//! instruction, including compiler temporaries, fake reads and implicit calls.
//! A place used twice at one location has two operand numbers.
use super::*;
use mir::visit::{Visitor, PlaceContext as Context, NonUseContext as Marker,
                 NonMutatingUseContext as Read, MutatingUseContext as Write};
use mir::{StatementKind as Statement, TerminatorKind as Term, Rvalue};
use rustc_borrowck::consumers::TwoPhaseActivation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Operation {
    Store, Move, Copy, Read, Borrow, Address, Inspect, Begin, Close, Drop, Mention, Check,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Use {
    pub op: Operation,
    pub slot: Slot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) enum Form {
    #[default] Other,
    Assign, Aggregate, Call, Test, Check, Replace, Destroy, Branch, Return, Diverge, Raw, Yield, Assert,
}

/// Places consumed by these instructions are ordinary MIR accesses. Their
/// effect beyond the operands has no sentence in the closed vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Outside { Assembly, Intrinsic }

#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct Step {
    pub form: Form,
    pub uses: Vec<Use>,
    pub loan: Option<usize>,
    pub call: Option<Call>,
    pub closure: Option<u32>,
    /// Source operands of an aggregate keep their actual positions, even
    /// when there are constants between them.
    pub components: Vec<Vec<Part>>,
    /// A reference written by a constant (no MIR Borrow operand).
    pub constant: Option<usize>,
    pub unlisted: Option<Outside>,
}
impl Step {
    pub fn check(&self) -> bool { matches!(self.form,Form::Check|Form::Assert) }
    pub fn dest(&self) -> Option<Slot> {
        self.uses.iter().find(|u| u.op == Operation::Store).map(|u| u.slot)
    }
    pub fn inputs(&self) -> impl Iterator<Item=&Use> {
        self.uses.iter().filter(|u| matches!(u.op, Operation::Move | Operation::Copy | Operation::Borrow | Operation::Read))
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Call {
    pub name: String,
    pub written: String,
    pub signature: Vec<Tie>,
    #[serde(skip)] pub callee: Option<DefId>,
    #[serde(skip)] pub macro_def: Option<DefId>,
    #[serde(skip)] pub span: Span,
    pub generated: bool,
    pub operator: bool,
}

pub(crate) fn expansion(span: Span) -> Option<(String, Option<DefId>)> {
    use rustc_span::hygiene::ExpnKind;
    let mut inner = span;
    let mut outer = None;
    while inner.from_expansion() {
        let expn = inner.ctxt().outer_expn_data();
        if let ExpnKind::Macro(rustc_span::MacroKind::Bang, name) = expn.kind {
            outer = Some((format!("{name}!"), expn.macro_def_id));
        }
        if expn.call_site == inner { break; }
        inner = expn.call_site;
    }
    outer
}

fn call<'tcx>(tcx: TyCtxt<'tcx>, f: &mir::Operand<'tcx>, span: Span, operator: bool) -> Call {
    let callee = f.const_fn_def().map(|v| v.0);
    let item = callee.and_then(|d| tcx.opt_item_name(d)).map(|n| n.to_string());
    let raw = tcx.sess.source_map().span_to_snippet(span).ok().unwrap_or_default();
    let stem = raw.split(['(', '<', ' ', '\n', '\t']).next().unwrap_or_default().trim_end_matches("::");
    let (invoked, macro_def) = expansion(span).map_or((None, None), |(n, d)| (Some(n), d));
    let path = !stem.is_empty() && stem.chars().all(|c| c.is_alphanumeric() || matches!(c, ':' | '_' | '#'));
    let name = match item {
        Some(n) if path && stem.rsplit("::").next() == Some(n.as_str()) => stem.to_string(),
        Some(n) => n,
        None if path => stem.to_string(),
        None => "the call".into(),
    };
    let signature = callee.map_or_else(Vec::new, |d| signature::read(tcx,d));
    Call { signature, written: invoked.unwrap_or_else(|| name.clone()), name, callee, macro_def, span,
           generated: span.from_expansion(), operator }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Source { Reference, Parameter, Constant }

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Borrow {
    /// Guard borrows and unique closure captures are different operations
    /// even when the corresponding reference type would print identically.
    pub guard: Option<Guard>,
    pub unique: bool,
    pub id: usize,
    pub source: Source,
    pub place: Slot,
    pub into: Slot,
    #[serde(serialize_with = "location")] pub made: Location,
    pub region: usize,
    /// None denotes a fake borrow for a pattern check.
    pub how: Option<How>,
    pub tracked: bool,
    pub two_phase: bool,
    #[serde(serialize_with = "optional_location")] pub activation: Option<Location>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Guard { Shallow, Deep }

fn guard(kind: mir::BorrowKind) -> Option<Guard> {
    match kind {
        mir::BorrowKind::Fake(mir::FakeBorrowKind::Shallow) => Some(Guard::Shallow),
        mir::BorrowKind::Fake(mir::FakeBorrowKind::Deep) => Some(Guard::Deep),
        mir::BorrowKind::Shared | mir::BorrowKind::Mut { .. } => None,
    }
}

fn unique(kind: mir::BorrowKind) -> bool {
    matches!(kind, mir::BorrowKind::Mut { kind: mir::MutBorrowKind::ClosureCapture })
}

impl Borrow {
    /// Borrowck's two-phase interval is the part dominated by the point
    /// *after* reservation and not dominated by activation.
    pub(super) fn active(&self, at: Location, b: &Body<'_>) -> bool {
        if !self.two_phase { return true; }
        let dom = b.basic_blocks.dominators();
        self.activation.is_some_and(|a| a.dominates(at, dom) || !self.made.successor_within_block().dominates(at, dom))
    }

}

impl Table {
    /// The place includes the entire borrowed projection, even when a
    /// different place has the column affected by this restriction.
    pub fn loan(&self, id:usize) -> Option<rustviz_words::Loan> {
        let b=&self.borrows[id];
        let what=self.vars[b.place].name.clone();
        Some(rustviz_words::Loan::record(what,b.how?,b.tracked.then_some(id)))
    }
}

fn how(kind: mir::BorrowKind) -> Option<How> {
    match kind {
        mir::BorrowKind::Shared => Some(How::Shared),
        mir::BorrowKind::Mut { .. } => Some(How::Mutable),
        mir::BorrowKind::Fake(_) => None,
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Detached {
    #[serde(serialize_with = "location")] pub at: Location,
    pub cleanup: bool,
    pub row: usize,
    pub step: Step,
}

/// The visitor calls `visit_place` for operands and `visit_local` for
/// the local in an Index projection. Rustc calls the latter a Copy too,
/// but the index is only read. It does not travel with the operand.
#[derive(Default)]
struct Accesses<'tcx>(Vec<(Place<'tcx>,Context)>);
impl<'tcx> Visitor<'tcx> for Accesses<'tcx> {
    fn visit_place(&mut self,p:&Place<'tcx>,ctxt:Context,at:Location) {
        self.0.push((*p,ctxt));
        self.visit_projection(p.as_ref(),ctxt,at);
    }
    fn visit_local(&mut self,local:Local,ctxt:Context,_:Location) {
        let role=if ctxt==Context::NonMutatingUse(Read::Copy) {
            Context::NonMutatingUse(Read::Projection)
        } else {ctxt};
        self.0.push((Place::from(local),role));
    }
}

pub(super) fn read<'tcx>(tcx: TyCtxt<'tcx>, raw: &'tcx BodyWithBorrowckFacts<'tcx>, g: &Graph,
                          p: &mut Places<'tcx>) -> (Vec<Step>, Vec<Borrow>, Vec<Detached>) {
    let b = &raw.body;
    let set = raw.borrow_set.location_map();
    let mut loans = Vec::new();
    for (id, (&made, data)) in set.iter().enumerate() {
        let (two_phase, activation) = match data.activation_location() {
            TwoPhaseActivation::NotTwoPhase => (false, None),
            TwoPhaseActivation::NotActivated => (true, None),
            TwoPhaseActivation::ActivatedAt(a) => (true, Some(a)),
        };
        loans.push(Borrow { id, source: Source::Reference, made, guard: guard(data.kind()), unique: unique(data.kind()), how: how(data.kind()), place: p.intern(data.borrowed_place()),
            into: p.intern(data.assigned_place()), region: data.region().index(), tracked: true,
            two_phase, activation });
    }
    let label = |loans: &mut Vec<Borrow>, into: Slot, var: &Variable, source, made| {
        let id = loans.len();
        loans.push(Borrow { id, source, made, into, guard: None, unique: false, place: into, how: Some(var.ty.reference?),
            region: var.ty.outer?, tracked: false, two_phase: false, activation: None });
        Some(id)
    };
    for arg in b.args_iter() {
        label(&mut loans, arg.index(), &p.vars[arg.index()], Source::Parameter, g.at(0));
    }
    let mut steps = Vec::with_capacity(g.nodes.len());
    let mut detached = Vec::new();
    let off_graph = b.basic_blocks.iter_enumerated().filter(|(bb,_)| g.id(bb.start_location()).is_none())
            .flat_map(|(block, data)| (0..=data.statements.len()).map(move |statement_index| Location { block, statement_index }));
    for at in g.nodes.iter().map(|q| q.at).chain(off_graph) {
        let mut step = Step { loan: set.get_index_of(&at), ..Default::default() };
        let mut visitor = Accesses::default();
        if let Some(stmt) = b[at.block].statements.get(at.statement_index) {
            visitor.visit_statement(stmt, at);
            match &stmt.kind {
                Statement::Assign(a) => match &a.1 {
                    Rvalue::Ref(region, kind, q) => {
                        step.form = Form::Assign;
                        // Rustc need not track an immutable reborrow through
                        // a shared reference for conflicts. Its MIR still has
                        // an exact source, region, destination and kind.
                        if step.loan.is_none() {
                            if let ty::ReVar(v) = region.kind() {
                                let id = loans.len();
                                loans.push(Borrow { id, source: Source::Reference, made: at, guard: guard(*kind), unique: unique(*kind), how: how(*kind), place: p.intern(*q),
                                    into: p.intern(a.0), region: v.index(), tracked: false, two_phase: false, activation: None });
                                step.loan = Some(id);
                            }
                        }
                    }
                    Rvalue::Use(mir::Operand::Constant(_)) => {
                        step.form = Form::Assign;
                        let dst = p.intern(a.0);
                        step.constant = label(&mut loans, dst, &p.vars[dst], Source::Constant, at);
                    }
                    Rvalue::Use(_) | Rvalue::Cast(..) | Rvalue::CopyForDeref(_) | Rvalue::WrapUnsafeBinder(..) => step.form = Form::Assign,
                    Rvalue::Aggregate(kind, ops) => {
                        for (i, op) in ops.iter_enumerated() {
                            if op.place().is_none() { continue; }
                            step.components.push(match **kind {
                                mir::AggregateKind::Adt(def, v, _, _, _) if tcx.adt_def(def).is_enum() =>
                                    vec![Part::Downcast(v.index()), Part::Field(i.index())],
                                mir::AggregateKind::Array(_) =>
                                    vec![Part::ConstantIndex { offset: i.index() as u64, min_length: ops.len() as u64, from_end: false }],
                                _ => vec![Part::Field(i.index())],
                            });
                        }
                        step.form = Form::Aggregate;
                        if let mir::AggregateKind::Closure(d, _) | mir::AggregateKind::Coroutine(d, _) |
                               mir::AggregateKind::CoroutineClosure(d, _) = **kind { step.closure = Some(d.index.as_u32()); }
                    }
                    Rvalue::Discriminant(_) => step.form = Form::Test,
                    Rvalue::RawPtr(mir::RawPtrKind::FakeForPtrMetadata, _) => step.form = Form::Check,
                    Rvalue::RawPtr(mir::RawPtrKind::Mut | mir::RawPtrKind::Const, _) => step.form = Form::Raw,
                    Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) | Rvalue::Repeat(..) | Rvalue::ThreadLocalRef(..) => {}
                },
                Statement::FakeRead(_) | Statement::PlaceMention(_) | Statement::AscribeUserType(..) |
                    Statement::Retag(..) | Statement::BackwardIncompatibleDropHint { .. } => step.form = Form::Check,
                Statement::StorageLive(_) | Statement::StorageDead(_) | Statement::SetDiscriminant { .. } |
                    Statement::Coverage(..) | Statement::ConstEvalCounter | Statement::Nop => {}
                Statement::Intrinsic(..) => step.unlisted = Some(Outside::Intrinsic),
            }
        } else {
            let term = b[at.block].terminator();
            visitor.visit_terminator(term, at);
            step.form = match &term.kind {
                Term::Drop { replace: true, .. } => Form::Replace,
                Term::Drop { .. } => Form::Destroy,
                Term::Call { func, fn_span, call_source, target, .. } => {
                    step.call = Some(call(tcx, func, *fn_span, matches!(call_source, mir::CallSource::OverloadedOperator)));
                    if target.is_some() { Form::Call } else { Form::Diverge }
                }
                Term::TailCall { func, fn_span, .. } => {
                    step.call = Some(call(tcx, func, *fn_span, false));
                    Form::Return
                }
                Term::Return => Form::Return,
                Term::SwitchInt { .. } => Form::Branch,
                Term::Unreachable | Term::UnwindResume | Term::UnwindTerminate(_) | Term::CoroutineDrop => Form::Diverge,
                Term::Assert { .. } => Form::Assert,
                Term::Yield { .. } => Form::Yield,
                Term::Goto { .. } | Term::FalseEdge { .. } | Term::FalseUnwind { .. } => Form::Other,
                Term::InlineAsm { .. } => { step.unlisted = Some(Outside::Assembly); Form::Other }
            };
        }
        for (place, context) in visitor.0 {
            let slot = p.intern(place);
            let op = match context {
                Context::NonUse(Marker::StorageLive) => Operation::Begin,
                Context::NonUse(Marker::StorageDead) => Operation::Close,
                Context::MutatingUse(Write::Store | Write::Call | Write::SetDiscriminant | Write::Yield | Write::AsmOutput) => Operation::Store,
                Context::MutatingUse(Write::Drop) => Operation::Drop,
                Context::NonMutatingUse(Read::Copy) => Operation::Copy,
                Context::NonMutatingUse(Read::Move) => Operation::Move,
                Context::NonMutatingUse(Read::SharedBorrow) | Context::MutatingUse(Write::Borrow) => Operation::Borrow,
                Context::MutatingUse(Write::RawBorrow) | Context::NonMutatingUse(Read::RawBorrow) => Operation::Address,
                Context::NonMutatingUse(Read::Inspect | Read::FakeBorrow) => Operation::Inspect,
                Context::NonMutatingUse(Read::PlaceMention) => Operation::Mention,
                Context::MutatingUse(Write::Projection) | Context::NonMutatingUse(Read::Projection) => Operation::Read,
                Context::NonUse(Marker::AscribeUserTy(_) | Marker::VarDebugInfo | Marker::BackwardIncompatibleDropHint) |
                    Context::MutatingUse(Write::Retag) => Operation::Check,
            };
            step.uses.push(Use { op, slot });
        }
        if steps.len() < g.nodes.len() {
            steps.push(step);
        } else {
            let row = tcx.row_of(b.source_info(at).span.source_callsite()).0;
            detached.push(Detached { at, cleanup: b[at.block].is_cleanup, row, step });
        }
    }
    (steps, loans, detached)
}
