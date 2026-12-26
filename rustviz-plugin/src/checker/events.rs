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
    pub closure: Option<rustviz_words::Environment>,
    /// Source operands of an aggregate keep their actual positions, even
    /// when there are constants between them.
    pub components: Vec<Vec<Part>>,
    /// A reference written by a constant (no MIR Borrow operand).
    pub constant: Option<usize>,
    /// rustc represented this &str as slice data in the operand.
    pub literal: bool,
    pub literals: Vec<Vec<Part>>,
    pub unlisted: Option<Outside>,
}
fn string_literal(op:&mir::Operand<'_>)->bool {
    matches!(op,mir::Operand::Constant(value) if matches!(value.const_,
        mir::Const::Val(mir::ConstValue::Slice{..},t)
        if matches!(t.kind(),ty::Ref(_,inner,m) if !m.is_mut() && matches!(inner.kind(),ty::Str))))
}
pub(super) fn environment(kind:Option<rustc_hir::CoroutineKind>)->rustviz_words::Environment {
    use rustc_hir::{CoroutineKind,CoroutineDesugaring,CoroutineSource};
    use rustviz_words::Environment;
    match kind {
        Some(CoroutineKind::Desugared(CoroutineDesugaring::Async,CoroutineSource::Block))=>Environment::AsyncBlock,
        _=>Environment::Closure,
    }
}
impl Step {
    pub fn invocation(&self)->Option<&calls::WrittenCall> {self.call.as_ref()?.written.as_ref()}
    pub fn adjustment(&self)->bool {self.call.as_ref().is_some_and(|c|c.written.is_none())}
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
    /// A MIR adjustment has an implementation and signature but no
    /// written call. It passes its input along to the next recipient.
    #[serde(flatten)] pub written:Option<calls::WrittenCall>,
    #[cfg(test)] #[serde(skip)] pub name:String,
    pub signature: Vec<Tie>,
    #[serde(skip)] pub callee: Option<DefId>,
    pub generated: bool,
    pub operator: bool,
    pub projection: Option<ProjectionOp>,
    /// For a built-in Try implementation, the input variant whose
    /// field is delivered on success.
    #[serde(skip_serializing_if="Option::is_none")]
    pub success:Option<String>,
}

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize)]
pub(crate) enum ProjectionOp { Deref, Index }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Source { Reference, Parameter, Constant }

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Borrow {
    /// Guard borrows and unique closure captures are different operations
    /// even when the corresponding reference type would print identically.
    pub guard: Option<Guard>,
    pub unique: bool,
    /// A closure's environment field can contain a larger place
    /// than the accesses that make it exclusive. The restriction is
    /// still on `place`, with a single BorrowIndex.
    pub through: Vec<Slot>,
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
    /// Rustc makes a pointer for the guard before transferring the
    /// matched value. RefForGuard names the binding on the arm.
    pub fn guard_binding(&self,loan:usize)->Option<Slot> {
        let receiver=&self.vars[self.borrows[loan].into];
        debug_assert!(receiver.guard_of.is_none() || self.temporaries.hidden(receiver));
        receiver.guard_of.map(|l|l.index())
    }

    pub fn internal_guard(&self,loan:usize)->bool { self.guard_binding(loan).is_some() }

    /// The evidence retains the full borrowed MIR place. For an
    /// address passed through an unnamed reference, the name describes
    /// the equivalent projection of the written variable.
    fn loan_from(&self,b:&Borrow,source:Option<(&Variable,usize)>,column:Option<Slot>)->Option<rustviz_words::Loan> {
        let mut what=self.vars[b.place].name.clone();
        if let Some((&s,more))=b.through.split_first() {
            let subject=|s:Slot| {
                let mut name=self.vars[s].name.clone();
                // The BorrowSet loan remains on the captured prefix.
                // Keep that place as evidence even for a narrower use.
                name.place.clone_from(&what.place);
                name
            };
            if let Some(slot)=column {
                // A line reports one reason for this column's state.
                // Prefer the actual projection under that member. The
                // one issuance still explains every captured access.
                let here=&self.vars[slot].key;
                let use_of=b.through.iter().find(|&&part|here.contains(&self.vars[part].key));
                return Some(rustviz_words::Loan::record(subject(use_of.copied().unwrap_or(s)),
                    b.how?,b.tracked.then_some(b.id)));
            }
            return Some(rustviz_words::Loan::record(subject(s),b.how?,b.tracked.then_some(b.id))
                .with_others(more.iter().map(|&s|subject(s))));
        }
        if let Some((v,depth))=source {
            what.text=if depth==1 {v.dereferenced(&self.vars,false)}
                else {v.name.transitively_pointed_to().text};
            what.var.clone_from(&v.name.var);
        }
        Some(rustviz_words::Loan::record(what,b.how?,b.tracked.then_some(b.id)))
    }

    pub fn loan(&self,id:usize)->Option<rustviz_words::Loan> {
        self.loan_from(&self.borrows[id],None,None)
    }

    /// At an assignment to the reference itself, a release still
    /// concerns the previous target. A write through it, or a write
    /// to a sibling field, leaves the target's name unchanged.
    pub fn ending_loan(&self,r:&Release)->Option<rustviz_words::Loan> {
        let b=&self.borrows[r.loan];
        let v=&self.vars[b.place];
        if b.through.is_empty() && v.key.projection.last()==Some(&Part::Deref) {
            if let (Some(holder),Some(to))=(v.parent,self.steps[r.at].dest()) {
                let base=&self.vars[holder];
                if base.ty.reference.is_some() && self.vars[to].key.contains(&base.key) {
                    let mut target=v.name.clone();
                    target.text=base.dereferenced(&self.vars,true);
                    return self.reloan(r.loan,target);
                }
            }
        }
        self.loan(r.loan)
    }

    /// A reborrow retains the original source name while its
    /// evidence is the loan on the hidden dereference.
    pub fn reloan(&self,id:usize,mut target:rustviz_words::Name)->Option<rustviz_words::Loan> {
        let b=&self.borrows[id];
        target.place=Some(self.vars[b.place].key.source());
        Some(rustviz_words::Loan::record(target,b.how?,b.tracked.then_some(id)))
    }

    pub fn shared_again(&self,id:usize)->Option<rustviz_words::Loan> {
        let &last=self.routes.shared_again.get(&id)?;
        self.reloan(last,self.loan(id)?.what().clone())
    }

    pub fn restriction_on(&self,id:usize,slot:Slot)->Option<rustviz_words::Loan> {
        self.loan_from(&self.borrows[id],None,Some(slot))
    }

    /// An incoming address may last only until the reborrow.
    /// Passing it on doesn't end a restriction that the reader
    /// could have observed in a gap between operations.
    pub fn passing(&self,id:usize)->bool {
        self.routes.reborrowed.contains_key(&id) && !self.temporaries.across.contains(&id)
    }

    pub fn delivered(&self,id:usize)->(&Borrow,rustviz_words::Loan) {
        let initial=&self.borrows[id];
        let handoff=self.routes.reborrowed.get(&id);
        let actual=handoff.map_or(initial,|r|&self.borrows[r.loan]);
        let name=handoff.map(|r|(&self.vars[initial.place],r.depth));
        (actual,self.loan_from(actual,name,None).expect("MIR Ref operand"))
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
struct Accesses<'tcx>(Vec<(Place<'tcx>,Context,Location)>);
impl<'tcx> Visitor<'tcx> for Accesses<'tcx> {
    fn visit_place(&mut self,p:&Place<'tcx>,ctxt:Context,at:Location) {
        self.0.push((*p,ctxt,at));
        self.visit_projection(p.as_ref(),ctxt,at);
    }
    fn visit_local(&mut self,local:Local,ctxt:Context,at:Location) {
        let role=if ctxt==Context::NonMutatingUse(Read::Copy) {
            Context::NonMutatingUse(Read::Projection)
        } else {ctxt};
        self.0.push((Place::from(local),role,at));
    }
}

/// Both the enclosing loan and the closure border explain the same
/// writes. Cache the projection once, with the child's source span.
/// Only the suffix after the environment field belongs on the loan.
pub(super) struct Through<'tcx> {
    pub field:usize,
    pub place:Place<'tcx>,
    pub span:Span,
    suffix:usize,
}

#[derive(Default)]
pub(super) struct Writes<'tcx>(std::cell::RefCell<std::collections::HashMap<LocalDefId,Rc<Vec<Through<'tcx>>>>>);

impl<'tcx> Writes<'tcx> {
    pub fn of(&self,tcx:TyCtxt<'tcx>,def:LocalDefId)->Rc<Vec<Through<'tcx>>> {
        if let Some(found)=self.0.borrow().get(&def) {return found.clone()}
        let uses=Rc::new(writes_through(tcx,&session::facts(tcx,def).body));
        self.0.borrow_mut().insert(def,uses.clone());
        uses
    }
}

/// The first dereference of a captured reference reaches the parent's
/// captured place. Subsequent projections are written inside the body.
/// A shared use of the whole parent can force rustc to capture more
/// than any of the mutable reborrows alone would have required.
fn writes_through<'tcx>(tcx:TyCtxt<'tcx>,body:&Body<'tcx>)->Vec<Through<'tcx>> {
    use mir::ProjectionElem::{Deref,Field};
    let mut visitor=Accesses::default();
    visitor.visit_body(body);
    let mut out=Vec::new();
    let mut seen=std::collections::HashSet::new();
    for (use_of,context,at) in visitor.0 {
        if use_of.local.index()!=1 || !matches!(context,Context::MutatingUse(
            Write::Store|Write::Call|Write::Borrow|Write::SetDiscriminant|Write::AsmOutput|Write::Yield)) {continue}
        let path=use_of.projection.as_slice();
        let path=path.strip_prefix(&[Deref]).unwrap_or(path);
        let [Field(field,_),Deref,rest @ ..]=path else {continue};
        let suffix=use_of.projection.len()-rest.len();
        let mut place=Place::from(use_of.local).project_deeper(&use_of.projection[..suffix],tcx);
        let mut address=None;
        // Stop at opaque or indexed storage. An index local belongs
        // to the closure, not to the enclosing body's MIR.
        for &part in rest {
            match part {
                Deref if matches!(place.ty(body,tcx).ty.kind(),
                    ty::Ref(_,_,mir::Mutability::Mut)) => {
                    place=place.project_deeper(&[part],tcx);
                    address=Some(place);
                }
                Field(..)|Deref => place=place.project_deeper(&[part],tcx),
                _=>break,
            }
        }
        if let Some(address)=address {
            if seen.insert(address) {
                out.push(Through {field:field.index(),place:address,suffix,span:body.source_info(at).span});
            }
        }
    }
    out
}

pub(super) fn read<'tcx>(tcx: TyCtxt<'tcx>, raw: &'tcx BodyWithBorrowckFacts<'tcx>, g: &Graph,
                          p: &mut Places<'tcx>,calls:&calls::Calls,
                          writes:&Writes<'tcx>) -> (Vec<Step>, Vec<Borrow>, Vec<Detached>) {
    let b = &raw.body;
    let set = raw.borrow_set.location_map();
    let mut loans = Vec::new();
    for (id, (&made, data)) in set.iter().enumerate() {
        let (two_phase, activation) = match data.activation_location() {
            TwoPhaseActivation::NotTwoPhase => (false, None),
            TwoPhaseActivation::NotActivated => (true, None),
            TwoPhaseActivation::ActivatedAt(a) => (true, Some(a)),
        };
        loans.push(Borrow { through:vec![], id, source: Source::Reference, made, guard: guard(data.kind()), unique: unique(data.kind()), how: how(data.kind()), place: p.intern(data.borrowed_place()),
            into: p.intern(data.assigned_place()), region: data.region().index(), tracked: true,
            two_phase, activation });
    }
    let exclusive=loans.iter().filter(|l|l.unique)
        .map(|l|(p.raw[l.into],l.id)).collect::<std::collections::HashMap<_,_>>();
    let label = |loans: &mut Vec<Borrow>, into: Slot, var: &Variable, source, made| {
        let id = loans.len();
        loans.push(Borrow { through:vec![], id, source, made, into, guard: None, unique: false, place: into, how: Some(var.ty.reference?),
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
                                loans.push(Borrow { through:vec![], id, source: Source::Reference, made: at, guard: guard(*kind), unique: unique(*kind), how: how(*kind), place: p.intern(*q),
                                    into: p.intern(a.0), region: v.index(), tracked: false, two_phase: false, activation: None });
                                step.loan = Some(id);
                            }
                        }
                    }
                    Rvalue::Use(mir::Operand::Constant(value)) => {
                        step.literal=string_literal(&mir::Operand::Constant(value.clone()));
                        step.form = Form::Assign;
                        let dst = p.intern(a.0);
                        step.constant = label(&mut loans, dst, &p.vars[dst], Source::Constant, at);
                    }
                    Rvalue::Use(_) | Rvalue::Cast(..) | Rvalue::CopyForDeref(_) | Rvalue::WrapUnsafeBinder(..) => step.form = Form::Assign,
                    Rvalue::Aggregate(kind, ops) => {
                        if let mir::AggregateKind::Closure(def,_)|mir::AggregateKind::CoroutineClosure(def,_)|
                            mir::AggregateKind::Coroutine(def,_)=**kind {
                            let fields=ops.iter_enumerated().filter_map(|(i,o)|
                                Some((i.index(),*exclusive.get(&o.place()?)?))).collect::<BTreeMap<_,_>>();
                            if let Some(d)=def.as_local().filter(|&d| !fields.is_empty() && session::captured(d)) {
                                for use_of in writes.of(tcx,d).iter() {
                                    let Some(&id)=fields.get(&use_of.field) else {continue};
                                    let loan=&mut loans[id];
                                    let rest=&use_of.place.projection[use_of.suffix..];
                                    let s=p.intern(p.raw[loan.place].project_deeper(rest,tcx));
                                    if !loan.through.contains(&s) {loan.through.push(s);}
                                }
                            }
                        }
                        for (i, op) in ops.iter_enumerated() {
                            let path=match **kind {
                                mir::AggregateKind::Adt(def, v, _, _, _) if tcx.adt_def(def).is_enum() =>
                                    vec![Part::Downcast(v.index()), Part::Field(i.index())],
                                mir::AggregateKind::Array(_) =>
                                    vec![Part::ConstantIndex { offset: i.index() as u64, min_length: ops.len() as u64, from_end: false }],
                                _ => vec![Part::Field(i.index())],
                            };
                            if op.place().is_some() {step.components.push(path);}
                            else if string_literal(op) {step.literals.push(path);}
                        }
                        step.form = Form::Aggregate;
                        step.closure=match **kind {
                            mir::AggregateKind::Closure(..)|mir::AggregateKind::CoroutineClosure(..)=>Some(rustviz_words::Environment::Closure),
                            mir::AggregateKind::Coroutine(d,_)=>Some(environment(tcx.coroutine_kind(d))),
                            _=>None,
                        };
                    }
                    Rvalue::Discriminant(_) => step.form = Form::Test,
                    Rvalue::RawPtr(mir::RawPtrKind::FakeForPtrMetadata, _) => step.form = Form::Check,
                    Rvalue::RawPtr(mir::RawPtrKind::Mut | mir::RawPtrKind::Const, _) => step.form = Form::Raw,
                    Rvalue::Repeat(_, count) => {
                        if count.try_to_target_usize(tcx) != Some(0) { step.form = Form::Aggregate; }
                    }
                    Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) | Rvalue::ThreadLocalRef(..) => {}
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
                    step.call = Some(calls.lower(tcx, func, *fn_span, matches!(call_source, mir::CallSource::OverloadedOperator)));
                    if target.is_some() { Form::Call } else { Form::Diverge }
                }
                Term::TailCall { func, fn_span, .. } => {
                    step.call = Some(calls.lower(tcx, func, *fn_span, false));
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
        for (place, context, _) in visitor.0 {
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
            let row = source::row(tcx,b.source_info(at).span);
            detached.push(Detached { at, cleanup: b[at.block].is_cleanup, row, step });
        }
    }
    (steps, loans, detached)
}
