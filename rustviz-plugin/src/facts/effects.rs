//! What happens to a value, by the compiler's own identities: which body,
//! which MIR instruction (and which way out of it), which place, loan or
//! operand, and what kind of thing. Two marks or two sentences are about one
//! event when its `EffectId` is the same; a row or a name never says so.
use super::{BodyFacts, Ev, Fact, LoanSource, Occurrence, PlaceId};
use rustc_middle::mir::{Body, Place, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum EffectKind { Init, Move, Copy, Borrow, BorrowEnd, HoldEnd, Repoint, Drop, ScopeEnd, StorageDead, TempDrop, ValueTransfer }

impl EffectKind {
    pub(crate) fn of(fact: &Fact) -> Self {
        match fact {
            Fact::Init { .. } => Self::Init,
            Fact::Move { .. } => Self::Move,
            Fact::Copy { .. } => Self::Copy,
            Fact::Borrow { .. } => Self::Borrow,
            Fact::BorrowEnd { .. } => Self::BorrowEnd,
            Fact::HoldEnd { .. } => Self::HoldEnd,
            Fact::Repoint { .. } => Self::Repoint,
            Fact::Drop { .. } => Self::Drop,
            Fact::ScopeEnd { .. } => Self::ScopeEnd,
            Fact::TempDrop { .. } => Self::TempDrop,
        }
    }
}

/// Compiler identity of a body. Its path is retained only for the existing
/// diagnostic schema; equality and ordering use the compiler's DefId.
#[derive(Clone, Debug)]
pub struct BodyId {
    def: rustc_hir::def_id::DefId,
    label: String,
}

impl BodyId {
    pub(crate) fn new(def: rustc_hir::def_id::DefId, label: String) -> Self { Self { def, label } }

    fn key(&self) -> (u32, u32) { (self.def.krate.as_u32(), self.def.index.as_u32()) }

    /// S5: the body's def index, the prefix of its statement tags
    /// (`sites::effect_stmt`).
    pub(crate) fn def_index(&self) -> u32 { self.def.index.as_u32() }
}

impl PartialEq for BodyId {
    fn eq(&self, other: &Self) -> bool { self.def == other.def }
}
impl Eq for BodyId {}
impl PartialOrd for BodyId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) }
}
impl Ord for BodyId {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering { self.key().cmp(&other.key()) }
}
impl Serialize for BodyId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { self.label.serialize(s) }
}
impl std::fmt::Display for BodyId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { self.label.fmt(f) }
}

/// M0 item 1: a semantic effect's identity. A source row, callee name,
/// displayed name or loan number without its body is not one: two calls
/// of one function on a row, or an init and a move of one place, differ
/// here by occurrence and slot.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct EffectId {
    /// The compiler body; its path is diagnostic text only.
    pub body: BodyId,
    /// The MIR instruction, with the exit and successor that distinguish
    /// this execution of it.
    pub occurrence: Occurrence,
    pub slot: EffectSlot,
    pub role: EffectKind,
}

/// What within an occurrence an effect acts on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum EffectSlot {
    /// A typed place of this body (its local and full projection).
    Place(PlaceId),
    /// A call's or an aggregate's operand, by index.
    Operand(usize),
    /// A call's result, on its return edge.
    Result,
    /// A loan, by its body-scoped borrowck identity.
    Loan(LoanId),
    /// No MIR occurrence names it (a parameter's value on entry, a scope
    /// end at the function's exit): the model's structural boundary.
    Structural(&'static str),
}

/// A loan's identity: rustc's borrow index in its body, or a typed
/// synthetic origin for a restriction borrowck has no loan for here.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct LoanId {
    pub body: BodyId,
    pub loan: usize,
    /// "borrowck" (a loan issued in this body), "caller" (a parameter's
    /// incoming loan), or the synthetic kind.
    pub origin: &'static str,
}

impl EffectId {
    /// The identity of what a fact says.
    pub(crate) fn of<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, ev: &Ev, id: &BodyId) -> Self {
        // (A loan the caller made doesn't end here: what holds it does.)
        let caller_end = matches!(ev.fact, Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. }
            if facts.loans.iter().any(|l| l.loan == loan && l.source == LoanSource::Caller));
        EffectId { body: id.clone(), occurrence: ev.occurrence, slot: effect_slot(tcx, body, facts, ev, id),
            role: if caller_end { EffectKind::HoldEnd } else { EffectKind::of(&ev.fact) } }
    }
}

/// The typed place or loan a fact acts on (M0 item 1's slot).
pub(crate) fn effect_slot<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, ev: &Ev, body_id: &BodyId) -> EffectSlot {
    if matches!(ev.fact, Fact::Move { .. } | Fact::Copy { .. }) {
        let at = ev.occurrence.at;
        if at.statement_index == body[at.block].statements.len() {
            if let (TerminatorKind::Call { args, .. }, Some((place, _))) = (&body[at.block].terminator().kind, fact_transfer(tcx, body, ev)) {
                let slots: Vec<_> = args.iter().enumerate().filter(|(_, arg)| arg.node.place() == Some(place)).map(|(i, _)| i).collect();
                if let [slot] = slots.as_slice() { return EffectSlot::Operand(*slot); }
            }
        }
    }
    let loan = |loan: usize| {
        let origin = if facts.loans.iter().any(|info| info.loan == loan && info.source == LoanSource::Caller) { "caller" } else { "borrowck" };
        EffectSlot::Loan(LoanId { body: body_id.clone(), loan, origin })
    };
    match &ev.fact {
        Fact::Borrow { loan: l, .. } | Fact::BorrowEnd { loan: l, .. } | Fact::HoldEnd { loan: l, .. } => loan(*l),
        Fact::TempDrop { place, .. } => EffectSlot::Place(place.clone()),
        _ => ev.place.as_ref().map_or(EffectSlot::Structural("fact"), |place| EffectSlot::Place(place.clone())),
    }
}

/// The fact producer records the particular MIR operand, including at a
/// multi-operand instruction. Select the original MIR place by that identity:
/// reconstructing its field types can erase the inference regions needed by
/// the value-flow graph. Labels never select a capture or call argument.
pub(crate) fn fact_transfer<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, ev: &Ev) -> Option<(Place<'tcx>, &'static str)> {
    use rustc_middle::mir::{BorrowKind, MutBorrowKind, Operand};
    let wanted = ev.place.as_ref()?;
    let selected = |place: Place<'tcx>| PlaceId::new(tcx, place) == *wanted;
    let operand = |op: &Operand<'tcx>| match op {
        Operand::Move(p) if selected(*p) => Some((*p, "move")),
        Operand::Copy(p) if selected(*p) => Some((*p, "copy")),
        _ => None,
    };
    let at = ev.occurrence.at;
    let data = &body[at.block];
    if let Some(stmt) = data.statements.get(at.statement_index) {
        let StatementKind::Assign(a) = &stmt.kind else { return None };
        return match &a.1 {
            Rvalue::Aggregate(kind, operands) if matches!(**kind, rustc_middle::mir::AggregateKind::Closure(..)) =>
                operands.iter().find_map(operand).map(|(place, _)| (place, "capture")),
            Rvalue::Use(op) => operand(op),
            Rvalue::Ref(_, kind, place) if selected(*place) => Some((*place, match kind {
                BorrowKind::Shared => "shared",
                BorrowKind::Mut { kind: MutBorrowKind::ClosureCapture } => "unique",
                BorrowKind::Mut { .. } => "mut",
                BorrowKind::Fake(_) => return None,
            })),
            _ => None,
        };
    }
    match &data.terminator().kind {
        TerminatorKind::Call { args, .. } => args.iter().find_map(|arg| operand(&arg.node)),
        _ => None,
    }
}
