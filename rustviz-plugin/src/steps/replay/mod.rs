//! Reconstruct the history from the compiler's actual operands,
//! ordinary successors and elaborated drops. The proposed events
//! enter only in compare(). No calls into the source interpreter.
mod construction;
mod control;
mod items;
mod leaving;
mod loans;
mod outline;
mod places;
mod questions;
mod runtime;
mod visits;

use super::{
    arithmetic::Step,
    file::{File, Site},
    formatting::instructions::Role,
    history::{Action::*, *},
    lowered,
    paths::Choice,
    words::Ground,
    written::{Function, Place, Slot, Target},
    Kind, LocalDefId, Paths, TyCtxt,
};
use outline::{site, token, Outline};
use rustc_middle::mir::{
    self, BasicBlock, Body, Local, Operand, Rvalue, StatementKind as S, TerminatorKind as T,
};
use rustc_span::Span;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Serialize)]
pub(super) enum Error {
    Source,
    Initialization {
        step: usize,
        slot: usize,
    },
    Binding,
    Scope,
    Loan {
        step: usize,
        reason: &'static str,
    },
    Choices,
    Visits,
    Joined {
        gap: usize,
        slot: Slot,
        reason: &'static str,
    },
    RuntimePath,
    RuntimeDrop,
    Ownership,
    ChangedOperand {
        read: Id,
        at: Id,
    },
    Operand,
    Destination,
    Order,
    Different {
        section: &'static str,
        index: usize,
        observed: String,
    },
}

type Check<T> = Result<T, Error>;

#[derive(Debug, Serialize)]
pub(super) struct Proof {
    events: usize,
    gaps: usize,
    answers: usize,
    /// Original blocks in the order that rustc retained these drops.
    drops: Vec<usize>,
    /// Real instruction or incoming edge at each written break.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cuts: Vec<control::Cut>,
    #[serde(skip)]
    boundaries: Vec<control::Cut>,
    #[serde(skip_serializing_if = "loans::Evidence::empty")]
    loans: loans::Evidence,
    /// Retain the compiler history as the independent source of
    /// obligations for the reader of the serialized page.
    #[serde(skip)]
    pub(super) observed: History,
    /// Byte position of each public operation in the MIR walk. Keep
    /// the positions, including ties, independently of any edit cut.
    #[serde(skip)]
    pub(super) positions: Vec<usize>,
    /// Span of the actual constant installed in the return place.
    #[serde(skip)]
    pub(super) literal: Option<Site>,
}

impl Proof {
    // No loans in this step. Compare the actual witnesses too, including
    // those intentionally absent from a checked trace.
    pub(super) fn same_piece(&self, other: &Self) -> bool {
        self.events == other.events
            && self.gaps == other.gaps
            && self.answers == other.answers
            && self.drops == other.drops
            && self.cuts == other.cuts
            && self.boundaries == other.boundaries
            && self.loans == other.loans
            && self.positions == other.positions
            && self.literal == other.literal
            && self.observed == other.observed
    }
}

// A non-Copy pointer moved to private storage needs a consumer
// even when the source wrote only `r;`. Reborrowed scratch is
// consumed by the Ref before its storage ends.
fn tracked_result(t: rustc_middle::ty::Ty<'_>) -> bool {
    use rustc_middle::ty;
    t.is_adt()
        || matches!(t.kind(),ty::Tuple(fields) if !fields.is_empty())
        || matches!(t.kind(), ty::Ref(_, _, mir::Mutability::Mut))
}

struct Value {
    input: Input,
    row: Option<usize>,
    // Also retain a literal address, separate from aggregate fields.
    text: Option<Site>,
    // Preserve the actual immediate, including across a tail block.
    constant: Option<Constant>,
}

struct Installation {
    turn: usize,
    place: Place,
    point: mir::Location,
    value: Id,
}

struct Argument {
    turn: usize,
    point: mir::Location,
    call: Site,
    index: usize,
}

struct Replacement {
    slot: Slot,
    through: bool,
    value: Id,
    next: Id,
    // Path length just after the actual Drop terminator.
    point: usize,
}

struct Machine<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    file: &'a File,
    body: &'a Body<'tcx>,
    facts: &'a rustc_borrowck::consumers::BodyWithBorrowckFacts<'tcx>,
    path: Vec<mir::Location>,
    /// First position outside each local's storage on this visit.
    dead: BTreeMap<Local, usize>,
    turns: Vec<Turn>,
    visits: Vec<control::Visit>,
    open: Vec<usize>,
    departure: Option<Departure>,
    /// Number of completed MIR operations at each event.
    points: Vec<usize>,
    outline: Outline,
    program: &'a lowered::Program,
    events: Vec<Event>,
    parts: Vec<usize>,
    /// A named local holds its entry or last installing instruction.
    named: Vec<Option<Id>>,
    /// A scratch carries its producer through to the consuming operand.
    scratch: Vec<Option<Value>>,
    /// Whole enum places inspected by their tag, still awaiting
    /// Drop or storage end. The index identifies the exact test.
    tested: BTreeMap<Local, usize>,
    /// A Drop terminator in front of a store has no new value operand
    /// itself. Wait for the store to identify the replacement row.
    replacement: Option<Replacement>,
    /// From a chosen supplier to the common assignment only scope
    /// closes and drops can intervene.
    install: Option<Installation>,
    // An earlier argument survives evaluation of all later ones.
    arguments: BTreeMap<Id, Argument>,
    retained: VecDeque<BasicBlock>,
    last_store: Option<(Site, usize)>,
    literal: Option<Site>,
}

impl<'tcx> Machine<'_, 'tcx> {
    fn record(&mut self, part: usize, row: usize, action: Action) -> Id {
        let id = self.events.len();
        let row = self
            .departure
            .filter(|_| {
                self.program
                    .iteration
                    .as_ref()
                    .is_some_and(|p| p.syntax.in_body(part))
            })
            .map_or(row, |d| d.site.first);
        self.events.push(Event {
            row,
            action,
            arm_value: None,
        });
        self.parts.push(part);
        self.points.push(self.path.len());
        id
    }

    fn operand(&mut self, operand: &Operand<'tcx>, span: Span) -> Check<Value> {
        let p = match operand {
            Operand::Copy(p) | Operand::Move(p) => *p,
            Operand::Constant(c) => {
                // rustc gives the unit constant after an assignment
                // that expression's span. Only a store *inside* this
                // span can contribute. Never use a sibling argument.
                let row = if c.const_.ty().is_unit() {
                    let outer = site(self.file, c.span)?;
                    self.last_store
                        .filter(|(at, _)| outer.start <= at.start && at.end <= outer.end)
                        .map(|(_, row)| row)
                } else {
                    None
                };
                return Ok(Value {
                    input: Input::Constant,
                    row,
                    constant: self.constant(c)?,
                    text: c
                        .const_
                        .ty()
                        .is_ref()
                        .then(|| site(self.file, c.span))
                        .transpose()?,
                });
            }
            _ => return Err(Error::Operand),
        };
        let local = p.local;
        if !p.projection.is_empty() {
            if !matches!(operand, Operand::Copy(_)) {
                return Err(Error::Operand);
            }
            let ty = lowered::place_type(self.body, p, false).ok_or(Error::Operand)?;
            let result =
                lowered::classify(self.tcx, self.file, ty, span).map_err(|_| Error::Operand)?;
            let outer = site(self.file, span)?;
            let mut reads = self.outline.loads.range(outer.start..outer.end);
            let (&at, &(source, row)) = reads.next().ok_or(Error::Operand)?;
            if reads.next().is_some()
                || source.token.end > outer.end
                || self.outline.named(local) != Some(source.slot)
                || result.moves()
            {
                return Err(Error::Operand);
            }
            self.outline.loads.remove(&at);
            let receipt = self.named[source.slot].ok_or(Error::Ownership)?;
            let id = self.record(
                source.token.end,
                row,
                Load {
                    source,
                    receipt,
                    result,
                    implicit: false,
                    direct: None,
                },
            );
            return Ok(Value {
                constant: None,
                text: None,
                input: Input::From(id),
                row: Some(row),
            });
        }
        let Some(slot) = self.outline.named(local) else {
            return self.scratch[local.index()].take().ok_or(Error::Operand);
        };
        let token = token(self.file, span, false)?;
        let part = token.end;
        let receipt = self.named[slot].ok_or(Error::Ownership)?;
        // A move from anonymous storage can carry a copy. Only this
        // first read of the *named* place decides how it left the name.
        let moved = matches!(operand, Operand::Move(_));
        if moved != self.outline.vars[slot].kind.moves() {
            return Err(Error::Ownership);
        }
        let mode = if moved {
            self.named[slot] = None;
            Mode::Move
        } else {
            Mode::Copy
        };
        let source = Place { slot, token };
        let id = self.record(
            part,
            token.first,
            Read {
                source,
                receipt,
                mode,
            },
        );
        Ok(Value {
            constant: None,
            text: None,
            input: Input::From(id),
            row: Some(token.first),
        })
    }

    // The right side dates the receipt on the page. Keep the earlier
    // instruction point of a replacing drop, which is already a write
    // for borrow checking.
    fn replace(&mut self, dest: Target, part: usize, row: usize) -> Check<()> {
        let slot = dest.place.slot;
        if let Some(prior) = self.replacement.take() {
            if prior.slot != slot
                || prior.through != dest.through
                || prior.next != self.events.len()
            {
                return Err(Error::Order);
            }
            let id = self.record(
                part,
                row,
                if prior.through {
                    DropThrough {
                        target: dest.place,
                        receipt: prior.value,
                    }
                } else {
                    Drop {
                        value: prior.value,
                        cause: Cause::Replace(slot),
                    }
                },
            );
            self.points[id] = prior.point;
        }
        Ok(())
    }

    // Link the selected terminal expression to the actual operand
    // of this store, including when two literals share a line. Only
    // the statement skeleton supplies the region of the arm.
    fn supplier(&self, leaf: Option<Site>, value: &Value) -> Check<Option<Site>> {
        let Some(leaf) = leaf else { return Ok(None) };
        let at = match value.input {
            Input::Constant => value
                .constant
                .as_ref()
                .map(|c| c.site)
                .or(value.text)
                .ok_or(Error::Operand)?,
            Input::Computed(i) => match self.events[i].action {
                Compute { site, .. } if site == leaf => site,
                _ => return Err(Error::Operand),
            },
            Input::From(i) => match self.events[i].action {
                // A head inside the arm could be a nested product.
                // Require the complete supplier before using its head.
                Build {
                    site, ref shape, ..
                } if site == leaf => shape.head,
                Call { path, .. } => path,
                Read { source, .. } => source.token,
                Borrow { source, .. } => source.token,
                Load { source, .. } => source.token,
                _ => return Err(Error::Operand),
            },
        };
        if at.start < leaf.start || at.end > leaf.end || at.start >= at.end {
            return Err(Error::Operand);
        }
        Ok(Some(leaf))
    }

    fn save(
        &mut self,
        dst: Local,
        stage: outline::Stage,
        value: Value,
        span: Span,
    ) -> Check<Value> {
        let turn = self
            .open
            .iter()
            .copied()
            .find(|&t| self.turns[t].fork.extent == stage.choice)
            .ok_or(Error::Choices)?;
        let leaf = self
            .supplier(stage.supply.arm_value, &value)?
            .ok_or(Error::Operand)?;
        let row = match value.input {
            Input::Constant => token(self.file, span, false)?.first,
            _ => value.row.ok_or(Error::Operand)?,
        };
        let result = lowered::classify(self.tcx, self.file, self.body.local_decls[dst].ty, span)
            .map_err(|_| Error::Operand)?;
        if result.is_reference() || result == Kind::Value(Ground::Unit) || self.install.is_some() {
            return Err(Error::Destination);
        }
        let saved = self.record(
            stage.supply.point,
            row,
            Save {
                choice: stage.choice,
                input: value.input,
                result,
            },
        );
        self.events[saved].arm_value = Some(leaf);
        let point = stage.consume;
        match stage.receiver {
            outline::Receiver::Assignment(place) => {
                self.install = Some(Installation {
                    turn,
                    place,
                    point,
                    value: saved,
                })
            }
            outline::Receiver::Argument { call, index } => {
                if self
                    .arguments
                    .insert(
                        saved,
                        Argument {
                            turn,
                            point,
                            call,
                            index,
                        },
                    )
                    .is_some()
                {
                    return Err(Error::Operand);
                }
            }
        }
        Ok(Value {
            input: Input::From(saved),
            row: Some(stage.choice.last),
            constant: None,
            text: None,
        })
    }

    fn store(&mut self, p: mir::Place<'tcx>, value: Value, span: Span) -> Check<()> {
        let dst = p.local;
        let through = !p.projection.is_empty();
        let ty = lowered::place_type(self.body, p, true).ok_or(Error::Destination)?;
        if dst == mir::RETURN_PLACE {
            let row = match value.row {
                _ if self.body.return_ty().is_unit() && value.input == Input::Constant => {
                    return Ok(())
                }
                Some(row) => row,
                None => token(self.file, span, false)?.first,
            };
            if value.input == Input::Constant {
                let c = value.constant.as_ref().ok_or(Error::Operand)?;
                if !matches!(c.value, Literal::Scalar { .. })
                    || self.literal.replace(c.site).is_some()
                {
                    return Err(Error::Operand);
                }
            }
            let tail = self.outline.tail.take().ok_or(Error::Scope)?;
            // Follow the selected producer. A unit tail can have an
            // insertion before delivery to the caller.
            let leaf = self.supplier(tail.arm_value, &value)?;
            let id = self.record(tail.point, row, Return { input: value.input });
            self.events[id].arm_value = leaf;
        } else if let Some(slot) = self.outline.named(dst) {
            let store = self.outline.stores.pop_front().ok_or(Error::Destination)?;
            let target = store.target.place;
            if target.slot != slot || store.target.through != through {
                return Err(Error::Destination);
            }
            if let Some(install) = self.install.take() {
                if self.open.contains(&install.turn)
                    || target != install.place
                    || self.path.last() != Some(&install.point)
                    || value.input != Input::From(install.value)
                {
                    return Err(Error::Destination);
                }
            }
            let leaf = self.supplier(store.receipt.arm_value, &value)?;
            let part = store.receipt.point;
            let row = match (store.receipt.brace, &value.input) {
                (Some(b), _) if !store.transfers.is_empty() => {
                    self.delivery(dst, &store.transfers)?;
                    b.last
                }
                (_, Input::Constant)
                    if value.text.is_some()
                        && (leaf.is_some() || store.receipt.brace.is_some()) =>
                {
                    value.text.ok_or(Error::Operand)?.first
                }
                (Some(b), Input::Constant)
                    if self.outline.vars[slot].kind == Kind::Value(Ground::Unit) =>
                {
                    b.last
                }
                (Some(_), Input::Constant) => token(self.file, span, false)?.first,
                (_, Input::Constant) if store.receipt.arm_value.is_some() => {
                    token(self.file, span, false)?.first
                }
                _ => value.row.unwrap_or(target.token.first),
            };
            // Which, if any, visible slot received this copy at
            // the very same instruction? A scratch transfer or an
            // intervening call necessarily has another point.
            if let Input::From(k) = value.input {
                if self.points[k] == self.path.len() {
                    if let Load { direct, .. } = &mut self.events[k].action {
                        if through || direct.replace(slot).is_some() {
                            return Err(Error::Destination);
                        }
                    }
                }
            }
            self.replace(store.target, part, row)?;
            if through {
                let receipt = self.named[slot].ok_or(Error::Ownership)?;
                let env =
                    rustc_middle::ty::TypingEnv::post_analysis(self.tcx, self.body.source.def_id());
                // A tuple can be built between the old drop and this
                // store. Its private assembly never destroys anything.
                let prev = self
                    .events
                    .iter()
                    .rev()
                    .find(|e| !matches!(e.action, Build { .. }));
                if ty.needs_drop(self.tcx, env)
                    && !matches!(prev,Some(Event{action:DropThrough{target:t,receipt:r},..}) if *t==target && *r==receipt)
                {
                    return Err(Error::RuntimeDrop);
                }
                self.record(
                    part,
                    row,
                    Store {
                        target,
                        receipt,
                        input: value.input,
                    },
                );
                self.last_store = Some((target.token, row));
                return Ok(());
            }
            if self.named[slot].is_some() && self.outline.vars[slot].kind.needs_drop() {
                return Err(Error::Ownership);
            }
            let receipt = self.record(
                part,
                row,
                Write {
                    target,
                    input: value.input,
                },
            );
            self.events[receipt].arm_value = leaf;
            self.named[slot] = Some(receipt);
            self.last_store = Some((target.token, row));
        } else {
            let value = match self.outline.stages.remove(&dst) {
                Some(stage) => self.save(dst, stage, value, span)?,
                None => value,
            };
            if self.scratch[dst.index()].replace(value).is_some() {
                return Err(Error::Destination);
            }
        }
        Ok(())
    }

    fn argument(&mut self, arg: &Operand<'tcx>, span: Span) -> Check<Value> {
        // Normal nonconstant operands have already been materialized.
        // A direct named operand is reserved for the compound target.
        if arg
            .place()
            .is_some_and(|p| self.outline.named(p.local).is_some())
        {
            return Err(Error::Operand);
        }
        self.operand(arg, span)
    }

    fn arithmetic(&mut self, loc: mir::Location, step: Step) -> Check<()> {
        let Step::Compute {
            operator,
            source,
            first_left,
            kind,
            result,
        } = step
        else {
            return Ok(());
        };
        let calc = self
            .outline
            .calculations
            .pop_front()
            .ok_or(Error::Operand)?;
        let body = self.body;
        let span = body.source_info(source).span;
        let written = site(self.file, span)?;
        // A direct assignment can give its rvalue the whole assignment
        // span. Parentheses can enlarge an expression on the source side.
        if written.end <= calc.site.start || calc.site.end <= written.start {
            return Err(Error::Order);
        }
        let S::Assign(action) = &body[source.block].statements[source.statement_index].kind else {
            return Err(Error::Operand);
        };
        let S::Assign(store) = &body[loc.block].statements[loc.statement_index].kind else {
            return Err(Error::Destination);
        };
        let dst = store.0;
        let (first, last) = match &action.1 {
            Rvalue::UnaryOp(_, arg) => (None, arg),
            Rvalue::BinaryOp(_, args) => (Some(&args.0), &args.1),
            _ => return Err(Error::Operand),
        };
        let mut args = vec![];
        if let (Some(left), None) = (first, calc.target) {
            args.push(self.argument(left, span)?.input);
        }
        let right = self.argument(last, span)?;
        let row = calc.last.or(right.row).ok_or(Error::Operand)?;
        let at = calc.site.end;
        if let Some(target) = calc.target {
            if !matches!(first,Some(Operand::Copy(p)) if *p==dst)
                || self.outline.named(dst.local) != Some(target.place.slot)
                || target.through != !dst.projection.is_empty()
                || self.outline.stores.front().map(|s| s.target) != Some(target)
            {
                return Err(Error::Destination);
            }
            let source = target.place;
            let receipt = self.named[source.slot].ok_or(Error::Ownership)?;
            let read = if target.through {
                let ty = lowered::place_type(body, dst, true).ok_or(Error::Operand)?;
                let result =
                    lowered::classify(self.tcx, self.file, ty, span).map_err(|_| Error::Operand)?;
                Load {
                    source,
                    receipt,
                    result,
                    implicit: true,
                    direct: None,
                }
            } else {
                Read {
                    source,
                    receipt,
                    mode: Mode::Update,
                }
            };
            let id = self.record(at, row, read);
            // The guard can already observe the old value. No
            // named store intervenes between it and the result.
            self.points[id] = self
                .path
                .iter()
                .rposition(|&p| p == first_left)
                .ok_or(Error::Order)?
                + 1;
            args.push(Input::From(id));
        }
        args.push(right.input);
        let id = self.record(
            at,
            row,
            Compute {
                site: calc.site,
                operator,
                kind,
                args,
                result,
            },
        );
        self.store(
            dst,
            Value {
                constant: None,
                text: None,
                input: Input::Computed(id),
                row: Some(row),
            },
            span,
        )
    }

    fn borrow(
        &mut self,
        kind: mir::BorrowKind,
        place: mir::Place<'tcx>,
        span: Span,
    ) -> Check<Value> {
        let access = lowered::access(kind, place, span).map_err(|_| Error::Operand)?;
        let outer = site(self.file, span)?;
        let mut share = false;
        if access.through {
            if self.outline.named(place.local).is_none() {
                // Forward this value's public supplier. The carrier
                // proof checks the Ref and any private loan separately.
                return self.scratch[place.local.index()]
                    .take()
                    .ok_or(Error::Operand);
            }
            if matches!(
                self.body.local_decls[place.local].ty.kind(),
                rustc_middle::ty::Ref(_, _, mir::Mutability::Not)
            ) {
                if access.kind != BorrowKind::Shared {
                    return Err(Error::Operand);
                }
                // A bare shared path may have a type-directed
                // reborrow. Distinguish a written borrow / method
                // receiver by the token contained in this Ref.
                if !self
                    .outline
                    .borrows
                    .front()
                    .is_some_and(|p| outer.start <= p.token.start && p.token.end <= outer.end)
                {
                    return self.operand(&Operand::Copy(place.local.into()), span);
                }
                share = true;
            }
        }
        let source = self.outline.borrows.pop_front().ok_or(Error::Operand)?;
        if self.outline.named(place.local) != Some(source.slot)
            || source.token.start < outer.start
            || source.token.end > outer.end
        {
            return Err(Error::Binding);
        }
        let receipt = self.named[source.slot].ok_or(Error::Ownership)?;
        let row = source.token.first;
        let action = if share {
            Read {
                source,
                receipt,
                mode: Mode::Share,
            }
        } else {
            Borrow {
                source,
                receipt,
                access,
            }
        };
        let id = self.record(source.token.end, row, action);
        Ok(Value {
            constant: None,
            text: None,
            input: Input::From(id),
            row: Some(row),
        })
    }

    fn statement(&mut self, s: &mir::Statement<'tcx>) -> Check<()> {
        let span = s.source_info.span;
        match &s.kind {
            S::Assign(a) => {
                let value = match &a.1 {
                    Rvalue::Use(arg) => self.operand(arg, span)?,
                    Rvalue::Ref(_, kind, p) => self.borrow(*kind, *p, span)?,
                    Rvalue::Aggregate(k, args) => self.assemble(a.0, k, &args.raw, span)?,
                    _ => return Err(Error::Operand),
                };
                self.store(a.0, value, span)?;
            }
            S::StorageLive(local) => {
                if let Some(slot) = self.outline.named(*local) {
                    self.named[slot] = None;
                    let var = &self.outline.vars[slot];
                    if var.uninitialized {
                        self.record(var.declared.end, var.token.first, Empty { slot });
                    }
                }
            }
            S::StorageDead(local) => {
                if let Some(slot) = self.outline.named(*local) {
                    let v = &self.outline.vars[slot];
                    if v.kind.is_mutable_reference() {
                        let end = site(self.file, span)?;
                        if end.end != v.scope.end || end.last != v.scope.last {
                            return Err(Error::Scope);
                        }
                        self.record(end.start, end.last, Retire { slot });
                    }
                }
                if let Some(value) = self.scratch[local.index()].take() {
                    let ty = self.body.local_decls[*local].ty;
                    if tracked_result(ty) {
                        let env = rustc_middle::ty::TypingEnv::post_analysis(
                            self.tcx,
                            self.body.source.def_id(),
                        );
                        if ty.needs_drop(self.tcx, env) {
                            return Err(Error::RuntimeDrop);
                        }
                        if let Some(i) = self.tested.remove(local) {
                            if self.turns[i].input != value.input {
                                return Err(Error::Operand);
                            }
                        } else {
                            self.discard(value, false)?;
                        }
                    }
                }
            }
            S::PlaceMention(p) => {
                let m = self.outline.mentions.pop_front().ok_or(Error::Choices)?;
                if site(self.file, span)? != m.subject
                    || p.as_local() != Some(self.outline.vars[m.slot].local)
                {
                    return Err(Error::Choices);
                }
                let token = token(self.file, span, false)?;
                let source = Place {
                    slot: m.slot,
                    token,
                };
                let receipt = self.named[m.slot];
                let former =
                    if receipt.is_none() && self.outline.vars[m.slot].kind.is_mutable_reference() {
                        self.events.iter().rev().find_map(|e| match e.action {
                            Read {
                                source,
                                receipt,
                                mode: Mode::Move,
                            } if source.slot == m.slot => Some(receipt),
                            _ => None,
                        })
                    } else {
                        None
                    };
                self.record(
                    m.subject.end,
                    token.first,
                    Mention {
                        source,
                        pattern: m.pattern,
                        receipt,
                        former,
                    },
                );
            }
            S::FakeRead(pair) => {
                if let Some(slot) = self.outline.named(pair.1.local) {
                    let v = &self.outline.vars[slot];
                    if v.kind.is_reference() {
                        let receipt = self.named[slot].ok_or(Error::Ownership)?;
                        let row = v.initializer_close.unwrap_or(self.events[receipt].row);
                        self.record(v.declared.end, row, Inspect { slot, receipt });
                    }
                }
            }
            S::AscribeUserType(pair, _) => {
                // An explicit type can add one last use right after ForLet.
                if let Some(slot) = self.outline.named(pair.0.local) {
                    if matches!(self.events.last().map(|e|&e.action),Some(Inspect{slot:s,..}) if slot==*s)
                    {
                        *self.points.last_mut().ok_or(Error::Order)? = self.path.len();
                    }
                }
            }
            S::Nop => {}
            _ => return Err(Error::Operand),
        }
        Ok(())
    }

    fn destruction(&mut self, bb: BasicBlock, p: mir::Place<'tcx>, replace: bool) -> Check<()> {
        let local = p.local;
        let through = !p.projection.is_empty();
        if through && (!replace || lowered::place_type(self.body, p, true).is_none()) {
            return Err(Error::RuntimeDrop);
        }
        let survives = self.retained.front() == Some(&bb);
        if survives {
            self.retained.pop_front();
        }
        if let Some(slot) = self.outline.named(local) {
            let live = if through {
                Some(self.named[slot].ok_or(Error::Ownership)?)
            } else {
                self.named[slot].take()
            };
            if survives != live.is_some() {
                return Err(Error::RuntimeDrop);
            }
            if let Some(value) = live {
                if replace {
                    if self
                        .replacement
                        .replace(Replacement {
                            slot,
                            through,
                            value,
                            next: self.events.len(),
                            point: self.path.len(),
                        })
                        .is_some()
                    {
                        return Err(Error::Order);
                    }
                } else {
                    let scope = self.outline.vars[slot].scope;
                    self.record(
                        scope.end - 1,
                        scope.last,
                        Drop {
                            value,
                            cause: Cause::Exit(slot),
                        },
                    );
                }
            }
        } else {
            let temp = self.scratch[local.index()].take();
            if survives != temp.is_some() {
                return Err(Error::RuntimeDrop);
            }
            if let Some(turn) = self.tested.remove(&local) {
                if replace {
                    return Err(Error::Order);
                }
                self.destroy_test(bb, turn, temp.ok_or(Error::RuntimeDrop)?)?;
            } else if let Some(value) = temp {
                self.discard(value, true)?;
            }
        }
        Ok(())
    }

    // Materialize only the effects of the direct invocation. Keep
    // all intervening locations on the path for the loan walk.
    fn formatting(&mut self, loc: mir::Location, index: usize, role: Role) -> Check<()> {
        let op = &self.program.formats.calls[index];
        match role {
            Role::Private | Role::Leave => {}
            Role::Address(i) => {
                let input = &op.addresses[i];
                let slot = self.outline.named(input.source).ok_or(Error::Binding)?;
                let source = Place {
                    slot,
                    token: input.token,
                };
                let receipt = self.named[slot].ok_or(Error::Ownership)?;
                self.record(
                    op.site.end,
                    op.site.last,
                    Borrow {
                        source,
                        receipt,
                        access: Access::SHARED,
                    },
                );
            }
            Role::Consume => {
                let call = self
                    .outline
                    .calls
                    .remove(&op.path.start)
                    .ok_or(Error::Operand)?;
                let first = self
                    .events
                    .len()
                    .checked_sub(op.addresses.len())
                    .ok_or(Error::Order)?;
                let mut args = vec![];
                for (k, input) in (first..self.events.len()).zip(&op.addresses) {
                    let Borrow { source, .. } = self.events[k].action else {
                        return Err(Error::Order);
                    };
                    if self.outline.named(input.source) != Some(source.slot)
                        || input.token != source.token
                    {
                        return Err(Error::Binding);
                    }
                    args.push(Input::From(k));
                }
                if !args.is_empty() {
                    self.record(
                        call.point,
                        call.finish,
                        Complete {
                            call: self.events.len() + 1,
                        },
                    );
                }
                self.record(
                    call.point,
                    call.wait.max(call.finish),
                    Call {
                        path: op.path,
                        definition: op.definition.clone(),
                        format: Some(op.format.clone()),
                        args,
                        result: op.result.clone(),
                    },
                );
            }
            Role::Deliver => {
                // must_use forwards the owned String. A printing block
                // supplies unit after the inner sink returns.
                let id = self.events.len().checked_sub(1).ok_or(Error::Order)?;
                let e = &self.events[id];
                if !matches!(e.action,Call{path,..} if path==op.path) {
                    return Err(Error::Order);
                }
                self.store(
                    op.to.into(),
                    Value {
                        input: Input::From(id),
                        row: Some(e.row),
                        constant: None,
                        text: None,
                    },
                    self.body.source_info(loc).span,
                )?;
            }
        }
        Ok(())
    }

    fn discard(&mut self, temp: Value, dropped: bool) -> Check<()> {
        let Input::From(value) = temp.input else {
            return Err(Error::Ownership);
        };
        let stmt = self.outline.discards.pop_front().ok_or(Error::Scope)?;
        if self.parts[value] < stmt.start || self.parts[value] > stmt.end {
            return Err(Error::Scope);
        }
        let action = if dropped {
            Drop {
                value,
                cause: Cause::Discard,
            }
        } else {
            Unused { value }
        };
        self.record(stmt.end, stmt.last, action);
        Ok(())
    }

    fn trace(&mut self) -> Check<History> {
        self.begin();
        if self.walk(mir::START_BLOCK)?.is_some() {
            return Err(Error::Choices);
        }
        self.finish(None)
    }

    fn begin(&mut self) {
        for slot in 0..self.body.arg_count {
            let row = self.outline.vars[slot].token.first;
            let receipt = self.record(0, row, Enter { slot });
            self.named[slot] = Some(receipt);
        }
    }

    /// An ordinary word ends either at Return or just before a test.
    /// The machine keeps its actual locals and operands across the cut.
    fn walk(&mut self, mut bb: BasicBlock) -> Check<Option<BasicBlock>> {
        let body = self.body;
        let mut seen = BTreeSet::new();
        let header = self.program.iteration.as_ref().map(|p| p.header());
        let mut to = None;
        let start = self.path.len();
        loop {
            if self.path.len() > start {
                self.resume_after_arm()?;
            }
            self.arrive(bb)?;
            if Some(bb) == header && !seen.is_empty() {
                // The generated if writes the discarded () of the
                // true arm once per iteration without StorageDead.
                for (i, local) in body.local_decls.iter().enumerate() {
                    if local.ty.is_unit()
                        && local.source_info.span == body.span
                        && !local.is_user_variable()
                    {
                        self.scratch[i] = None;
                    }
                }
                to = Some(bb);
                break;
            }
            let block = &body[bb];
            if block.is_cleanup || !seen.insert(bb) {
                return Err(Error::Order);
            }
            for (statement_index, s) in block.statements.iter().enumerate() {
                let loc = mir::Location {
                    block: bb,
                    statement_index,
                };
                if statement_index != 0 {
                    self.resume_after_arm()?;
                }
                self.path.push(loc);
                if let S::StorageDead(l) = s.kind {
                    if self.dead.insert(l, self.path.len()).is_some() {
                        return Err(Error::Order);
                    }
                }
                if self.program.controls.contains(&loc) {
                    self.iteration_statement(loc, s)?;
                    if let Some((at, site)) = self.outline.jump {
                        if at == loc
                            && self
                                .program
                                .iteration
                                .as_ref()
                                .is_some_and(|p| p.jumps.contains_key(&at))
                        {
                            self.departure_at(site)?;
                        }
                    }
                    if self
                        .program
                        .iteration
                        .as_ref()
                        .is_some_and(|p| p.generated(s.source_info.span))
                    {
                        if let S::StorageDead(l) = s.kind {
                            self.scratch[l.index()] = None;
                        }
                    }
                    continue;
                }
                if let Some(&(index, role)) = self.program.formats.steps.get(&loc) {
                    self.formatting(loc, index, role)?;
                } else if let Some(step) = self.program.arithmetic.steps.get(&loc).cloned() {
                    self.arithmetic(loc, step)?;
                } else {
                    self.statement(s)?;
                }
            }
            if !block.statements.is_empty() {
                self.resume_after_arm()?;
            }
            self.path.push(body.terminator_loc(bb));
            let t = block.terminator();
            let loc = body.terminator_loc(bb);
            if let Some(target) = self.iteration_call(loc, t)? {
                bb = target;
                continue;
            }
            if let Some(&(index, role)) = self.program.formats.steps.get(&loc) {
                let next = match (role, &t.kind) {
                    (Role::Leave, T::Goto { target }) => *target,
                    (
                        Role::Private | Role::Consume | Role::Deliver,
                        T::Call {
                            target: Some(to), ..
                        },
                    ) => *to,
                    _ => return Err(Error::Order),
                };
                self.formatting(loc, index, role)?;
                bb = next;
                continue;
            }
            if let Some(op) = self.program.vectors.calls.get(&loc) {
                let T::Call {
                    destination,
                    target: Some(next),
                    ..
                } = t.kind
                else {
                    return Err(Error::Order);
                };
                if destination.as_local() != Some(op.to)
                    || t.source_info.span.ctxt().outer_expn() != op.invocation.id
                {
                    return Err(Error::Destination);
                }
                let shape = Shape {
                    head: op.path,
                    constructor: Constructor::EmptyVector,
                };
                let value = self.product(op.site, op.site.last, shape, vec![], op.result.clone());
                self.store(destination, value, op.invocation.span)?;
                bb = next;
                continue;
            }
            bb = match &t.kind {
                T::FalseUnwind { real_target, .. }
                    if self
                        .program
                        .iteration
                        .as_ref()
                        .is_some_and(|p| p.control() == bb) =>
                {
                    *real_target
                }
                T::Goto { target }
                | T::FalseEdge {
                    real_target: target,
                    ..
                } => *target,
                T::SwitchInt { discr, targets } => self.depart(bb, discr, targets)?,
                T::Assert { target, .. }
                    if matches!(
                        self.program.arithmetic.steps.get(&body.terminator_loc(bb)),
                        Some(Step::Diagnostic)
                    ) =>
                {
                    *target
                }
                T::Drop {
                    place,
                    target,
                    replace,
                    ..
                } => {
                    self.destruction(bb, *place, *replace)?;
                    *target
                }
                T::Call {
                    func,
                    args,
                    destination,
                    target: Some(target),
                    ..
                } => {
                    let Operand::Constant(c) = func else {
                        return Err(Error::Operand);
                    };
                    let rustc_middle::ty::FnDef(id, _) = *c.const_.ty().kind() else {
                        return Err(Error::Operand);
                    };
                    let definition = self.tcx.def_path_str(id);
                    let reference_call = self
                        .tcx
                        .get_diagnostic_item(rustc_span::Symbol::intern("from_fn"))
                        != Some(id)
                        && args
                            .iter()
                            .any(|arg| arg.node.ty(&self.body.local_decls, self.tcx).is_ref());
                    // fn_span can cover the arguments too. The function
                    // operand carries the path itself, possibly grouped.
                    let path = token(self.file, c.span, true)?;
                    let call = self
                        .outline
                        .calls
                        .remove(&path.start)
                        .ok_or(Error::Operand)?;
                    let part = call.point;
                    let mut inputs = Vec::new();
                    let mut row = path.first.max(call.wait);
                    for (index, arg) in args.iter().enumerate() {
                        let v = self.operand(&arg.node, arg.span)?;
                        if let Input::From(k) = v.input {
                            if matches!(self.events[k].action, Save { .. }) {
                                let a = self.arguments.remove(&k).ok_or(Error::Operand)?;
                                if self.open.contains(&a.turn)
                                    || a.call != path
                                    || a.index != index
                                    || self.path.last() != Some(&a.point)
                                {
                                    return Err(Error::Operand);
                                }
                            }
                        }
                        if let Some(at) = v.row {
                            row = row.max(at);
                        }
                        inputs.push(v.input);
                    }
                    if reference_call {
                        let next = self.events.len() + 1;
                        self.record(part, call.finish, Complete { call: next });
                        row = row.max(call.finish);
                    }
                    let ty = self.body.local_decls[destination.local].ty;
                    let result = lowered::classify(self.tcx, self.file, ty, t.source_info.span)
                        .map_err(|_| Error::Operand)?;
                    let id = self.record(
                        part,
                        row,
                        Call {
                            path,
                            definition,
                            format: None,
                            args: inputs,
                            result,
                        },
                    );
                    self.store(
                        *destination,
                        Value {
                            constant: None,
                            text: None,
                            input: Input::From(id),
                            row: Some(row),
                        },
                        t.source_info.span,
                    )?;
                    *target
                }
                T::Return => {
                    for slot in (0..body.arg_count).rev() {
                        let v = &self.outline.vars[slot];
                        if v.mutable && v.kind.is_mutable_reference() {
                            self.record(v.scope.end - 1, v.scope.last, Retire { slot });
                        }
                    }
                    break;
                }
                _ => return Err(Error::Order),
            };
        }
        self.complete_departure()?;
        if let Some(d) = self.departure {
            let p = self.program.iteration.as_ref().ok_or(Error::Choices)?;
            if p.syntax.continues.contains(&d.site) != to.is_some() {
                return Err(Error::Choices);
            }
        }
        if self.replacement.is_some() || !self.tested.is_empty() {
            return Err(Error::RuntimeDrop);
        }
        if !self.outline.tests.is_empty()
            || !self.outline.mentions.is_empty()
            || !self.open.is_empty()
        {
            return Err(Error::Choices);
        }
        if !self.outline.borrows.is_empty()
            || !self.outline.loads.is_empty()
            || !self.outline.stores.is_empty()
            || !self.outline.stages.is_empty()
            || self.install.is_some()
            || !self.arguments.is_empty()
            || !self.outline.builds.is_empty()
            || !self.outline.calculations.is_empty()
            || !self.outline.calls.is_empty()
            || !self.outline.discards.is_empty()
        {
            return Err(Error::Destination);
        }
        if to.is_none()
            && self
                .named
                .iter()
                .zip(&self.outline.vars)
                .any(|(value, var)| value.is_some() && var.kind.needs_drop())
            || self
                .scratch
                .iter()
                .zip(self.body.local_decls.iter())
                .any(|(value, local)| value.is_some() && tracked_result(local.ty))
        {
            return Err(Error::Ownership);
        }
        self.item_storage(start, to.is_some())?;
        Ok(to)
    }

    fn finish(&mut self, piece: Option<Piece>) -> Check<History> {
        if !self.retained.is_empty() {
            return Err(Error::RuntimeDrop);
        }
        questions::finish(
            self.file,
            &self.outline,
            std::mem::take(&mut self.events),
            &self.parts,
            std::mem::take(&mut self.turns),
            piece,
        )
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(
    section: &'static str,
    proposed: &[T],
    observed: &[T],
) -> Check<()> {
    if proposed != observed {
        let index = proposed
            .iter()
            .zip(observed)
            .take_while(|(a, b)| a == b)
            .count();
        return Err(Error::Different {
            section,
            index,
            observed: format!("{:?}", observed.get(index)),
        });
    }
    Ok(())
}

fn agree(proposed: &History, observed: &History) -> Check<()> {
    compare(
        "piece",
        std::slice::from_ref(&proposed.piece),
        std::slice::from_ref(&observed.piece),
    )?;
    compare("turns", &proposed.turns, &observed.turns)?;
    compare("events", &proposed.events, &observed.events)?;
    compare("closes", &proposed.closes, &observed.closes)?;
    compare("gaps", &proposed.gaps, &observed.gaps)?;
    compare(
        "shared",
        std::slice::from_ref(&proposed.shared),
        std::slice::from_ref(&observed.shared),
    )?;
    compare("exit", &proposed.exit, &observed.exit)
}

pub(super) fn exceeds_visits(
    tcx: TyCtxt<'_>,
    file: &File,
    def: LocalDefId,
    f: &Function,
    program: &lowered::Program,
) -> bool {
    program.iteration.as_ref().is_some_and(|cycle| {
        matches!(
            visits::check(tcx, file, def, f, program, cycle),
            Err(Error::Visits)
        )
    })
}

pub(super) fn check(
    tcx: TyCtxt<'_>,
    file: &File,
    def: LocalDefId,
    f: &Function,
    proposed: &Paths<History>,
    program: &lowered::Program,
) -> Check<Paths<Proof>> {
    if let Some(cycle) = &program.iteration {
        let proofs = visits::check(tcx, file, def, f, program, cycle)?;
        for (history, proof) in proposed.pair(&proofs).ok_or(Error::Choices)? {
            agree(history, &proof.observed)?;
        }
        return Ok(proofs);
    }
    // Neither the source paths nor their contents guide the walk.
    let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
    let elaboration = runtime::Runtime::new(tcx, &facts.body)?;
    let mut census = places::Census::new(tcx, &facts.body, program)?;
    let mut proofs = program.normal.try_map(|path| {
        Machine::for_path(tcx, file, def, program, &path.via, &elaboration)?
            .bindings(f)?
            .visit(&path.value, &mut census)
    })?;
    for (definitions, proof) in program.definitions.pair(&proofs).ok_or(Error::Choices)? {
        compare(
            "reference definitions",
            definitions,
            &proof.loans.definitions,
        )?;
    }
    let verified = census.verify(tcx, &facts.body)?;
    loans::coverage(tcx, &facts, &mut proofs)?;
    if proofs.len() > 1 {
        control::join(&verified, program, &mut proofs)?;
    }
    loans::edits::check(&facts, program, &mut proofs)?;
    for (history, proof) in proposed.pair(&proofs).ok_or(Error::Choices)? {
        agree(history, &proof.observed)?;
    }
    Ok(proofs)
}

impl<'a, 'tcx: 'a> Machine<'a, 'tcx> {
    #[cfg(test)]
    fn load(
        tcx: TyCtxt<'tcx>,
        file: &'a File,
        def: LocalDefId,
        f: &Function,
        program: &'a lowered::Program,
    ) -> Check<Self> {
        Self::from_compiler(tcx, file, def, program)?.bindings(f)
    }

    fn bindings(self, f: &Function) -> Check<Self> {
        let outline = &self.outline;
        // The instruction reader recovered just the entered
        // statements. Check even two semicolons on the same line.
        let statements: BTreeSet<_> = outline
            .blocks
            .iter()
            .flat_map(|(_, body)| body.iter().map(|s| s.end))
            .collect();
        let here = f
            .discards
            .iter()
            .map(|(s, _)| s)
            .filter(|s| statements.contains(&s.end));
        if outline.vars.len() != f.bindings.len()
            || outline.block != f.body.block
            || outline.discards.iter().ne(here)
            || outline.vars.iter().zip(&f.bindings).any(|(v, b)| {
                v.name != b.name
                    || v.token != b.token
                    || v.kind != b.ty
                    || v.mutable != b.mutable
                    || v.scope != b.scope
                    || v.declared != b.declared
            })
        {
            return Err(Error::Binding);
        }
        Ok(self)
    }

    #[cfg(test)]
    fn from_compiler(
        tcx: TyCtxt<'tcx>,
        file: &'a File,
        def: LocalDefId,
        program: &'a lowered::Program,
    ) -> Check<Self> {
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let elaboration = runtime::Runtime::new(tcx, &facts.body)?;
        Self::for_path(tcx, file, def, program, &[], &elaboration)
    }

    fn for_path(
        tcx: TyCtxt<'tcx>,
        file: &'a File,
        def: LocalDefId,
        program: &'a lowered::Program,
        via: &[Choice],
        elaboration: &runtime::Runtime<'tcx>,
    ) -> Check<Self> {
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let body = &facts.body;
        let outline = Outline::read(tcx, file, def, body, program, via, false)?;
        let retained = elaboration.drops(body, program, via, 0)?;
        Ok(Self {
            tcx,
            file,
            body,
            facts,
            points: vec![],
            path: vec![],
            dead: BTreeMap::new(),
            turns: vec![],
            visits: vec![],
            open: vec![],
            departure: None,
            named: vec![None; outline.vars.len()],
            scratch: (0..body.local_decls.len()).map(|_| None).collect(),
            outline,
            program,
            retained,
            replacement: None,
            install: None,
            arguments: BTreeMap::new(),
            tested: BTreeMap::new(),
            last_store: None,
            literal: None,
            events: Vec::new(),
            parts: Vec::new(),
        })
    }

    #[cfg(test)]
    fn observe(self, blocks: &[usize]) -> Check<Proof> {
        let (tcx, body) = (self.tcx, self.body);
        let mut census = places::Census::new(tcx, body, self.program)?;
        let proof = self.visit(blocks, &mut census)?;
        census.verify(tcx, body)?;
        Ok(proof)
    }

    fn visit(mut self, blocks: &[usize], census: &mut places::Census<'tcx>) -> Check<Proof> {
        let drops = self.retained.iter().map(|bb| bb.index()).collect();
        let mut observed = self.trace()?;
        // Even an empty block has a terminator at index zero.
        if !self
            .path
            .iter()
            .filter(|p| p.statement_index == 0)
            .map(|p| p.block.index())
            .eq(blocks.iter().copied())
        {
            return Err(Error::RuntimePath);
        }
        census.visit(&self, &observed)?;
        let loans = loans::check(&self, &mut observed)?;
        let literal = self.literal;
        Ok(Proof {
            cuts: self.cuts(&observed, &loans)?,
            boundaries: vec![],
            events: observed.events.len(),
            gaps: observed.gaps.len(),
            answers: observed.gaps.iter().map(|g| g.slots.len()).sum(),
            drops,
            loans,
            observed,
            positions: self.parts,
            literal,
        })
    }
}

#[cfg(test)]
mod tests;
