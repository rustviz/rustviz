//! Reconstruct the history from the compiler's actual operands,
//! ordinary successors and elaborated drops. The proposed events
//! enter only in compare(). No calls into the source interpreter.
mod construction;
mod control;
mod loans;
mod outline;
mod places;
mod questions;
mod runtime;

use super::{
    arithmetic::Step,
    file::{File, Site},
    formatting::instructions::Role,
    history::{Action::*, *},
    lowered,
    paths::Choice,
    written::{Function, Place, Slot},
    Kind, LocalDefId, Paths, TyCtxt,
};
pub(super) use loans::pointers::{Instructions, Source};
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
    #[serde(skip_serializing_if = "loans::Evidence::empty")]
    pub(super) loans: loans::Evidence,
    #[serde(skip)]
    pub(super) string_view: Option<rustc_hir::def_id::DefId>,
    /// Retain the compiler history as the independent source of
    /// obligations for the reader of the serialized page.
    #[serde(skip)]
    pub(super) observed: History,
}

// Distinguish public aggregates from the unit result of a statement.
// Private arithmetic pairs never enter scratch in this machine.
fn whole_value(ty: rustc_middle::ty::Ty<'_>) -> bool {
    ty.is_adt() || matches!(ty.kind(), rustc_middle::ty::Tuple(fields) if !fields.is_empty())
}

struct Value {
    input: Input,
    row: Option<usize>,
    // Preserve the actual immediate, including across a tail block.
    constant: Option<Constant>,
}

struct Replacement {
    slot: Slot,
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
    slices: std::collections::BTreeMap<usize, Id>,
    /// Number of completed MIR operations at each event.
    points: Vec<usize>,
    outline: Outline,
    program: &'a lowered::Program,
    events: Vec<Event>,
    parts: Vec<usize>,
    /// A named local holds its entry or last installing instruction.
    named: Vec<Option<Id>>,
    /// Number of unnamed whole values already dropped.
    discarded: usize,
    /// A scratch carries its producer through to the consuming operand.
    scratch: Vec<Option<Value>>,
    /// A Drop terminator in front of a store has no new value operand
    /// itself. Wait for the store to identify the replacement row.
    replacement: Option<Replacement>,
    retained: VecDeque<BasicBlock>,
    last_store: Option<(Site, usize)>,
}

impl<'tcx> Machine<'_, 'tcx> {
    fn record(&mut self, part: usize, row: usize, action: Action) -> Id {
        let id = self.events.len();
        self.events.push(Event { row, action });
        self.parts.push(part);
        self.points.push(self.path.len());
        id
    }

    fn operand(&mut self, operand: &Operand<'tcx>, span: Span) -> Check<Value> {
        let local = match operand {
            Operand::Copy(p) | Operand::Move(p) => p.local,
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
                });
            }
            _ => return Err(Error::Operand),
        };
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
            input: Input::From(id),
            row: Some(token.first),
        })
    }

    // The right side dates the receipt on the page. Keep the earlier
    // instruction point of a replacing drop, which is already a write
    // for borrow checking.
    fn replace(&mut self, slot: Slot, part: usize, row: usize) -> Check<()> {
        if let Some(prior) = self.replacement.take() {
            if prior.slot != slot || prior.next != self.events.len() {
                return Err(Error::Order);
            }
            let id = self.record(
                part,
                row,
                Drop {
                    value: prior.value,
                    cause: Cause::Replace(slot),
                },
            );
            self.points[id] = prior.point;
        }
        Ok(())
    }

    fn store(&mut self, dst: Local, value: Value, span: Span) -> Check<()> {
        if dst == mir::RETURN_PLACE {
            let row = match value.row {
                _ if self.body.return_ty().is_unit() && value.input == Input::Constant => {
                    return Ok(())
                }
                Some(row) => row,
                None => token(self.file, span, false)?.first,
            };
            let point = self.outline.tail.take().ok_or(Error::Scope)?;
            // The return place receives its value after every edit
            // cut, including one after a tail of type unit.
            self.record(point, row, Return { input: value.input });
        } else if let Some(slot) = self.outline.named(dst) {
            let store = self.outline.stores.pop_front().ok_or(Error::Destination)?;
            let target = store.place;
            if target.slot != slot {
                return Err(Error::Destination);
            }
            let part = store.point;
            let row = match (store.brace, &value.input) {
                (Some(b), Input::Constant) if self.outline.vars[slot].kind == Kind::UNIT => b.last,
                (Some(_), Input::Constant) => token(self.file, span, false)?.first,
                _ => value.row.unwrap_or(target.token.first),
            };
            self.replace(slot, part, row)?;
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
            self.named[slot] = Some(receipt);
            self.last_store = Some((target.token, row));
        } else if self.scratch[dst.index()].replace(value).is_some() {
            return Err(Error::Destination);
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
        let dst = store.0.local;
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
            if !matches!(first,Some(Operand::Copy(p)) if p.local==dst)
                || self.outline.named(dst) != Some(target.slot)
                || self.outline.stores.front().map(|s| s.place) != Some(target)
            {
                return Err(Error::Destination);
            }
            let receipt = self.named[target.slot].ok_or(Error::Ownership)?;
            let id = self.record(
                at,
                row,
                Read {
                    source: target,
                    receipt,
                    mode: Mode::Update,
                },
            );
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
        if let [mir::ProjectionElem::Deref, mir::ProjectionElem::Field(index, _)] =
            place.projection.as_ref()
        {
            let (source, token) = self.outline.projection.take().ok_or(Error::Operand)?;
            let outer = site(self.file, span)?;
            if kind != mir::BorrowKind::Shared
                || self.outline.named(place.local) != Some(source.slot)
                || source.slot != 0
                || source.token.start < outer.start
                || source.token.end > token.start
                || token.end > outer.end
            {
                return Err(Error::Binding);
            }
            let receipt = self.named[source.slot].ok_or(Error::Ownership)?;
            let field = ProjectedField {
                index: index.index(),
                name: self.file.snippet(token).to_owned(),
                token,
            };
            let row = source.token.first;
            let id = self.record(
                token.end,
                row,
                Read {
                    source,
                    receipt,
                    mode: Mode::Field(field),
                },
            );
            return Ok(Value {
                constant: None,
                input: Input::From(id),
                row: Some(row),
            });
        }
        let access = lowered::access(kind, place, span).map_err(|_| Error::Operand)?;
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
                return self.operand(&Operand::Copy(place.local.into()), span);
            }
        }
        let outer = site(self.file, span)?;
        if access.direct_shared() && self.outline.named(place.local).is_none() {
            // The address is a new operand. Its owner stays in the
            // scratch until the Drop on the successful path.
            let Some(Value {
                input: Input::From(k),
                ..
            }) = &self.scratch[place.local.index()]
            else {
                return Err(Error::Ownership);
            };
            let receipt = *k;
            let owner = &self.events[receipt];
            if !matches!(
                owner.action,
                Call {
                    result: Kind::STRING,
                    ..
                }
            ) {
                return Err(Error::Operand);
            }
            let row = owner.row;
            let slot = self.named.len() + self.discarded;
            let id = self.record(
                outer.end,
                row,
                Borrow {
                    source: Place { slot, token: outer },
                    receipt,
                    access,
                },
            );
            return Ok(Value {
                constant: None,
                input: Input::From(id),
                row: Some(row),
            });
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
        let id = self.record(
            source.token.end,
            row,
            Borrow {
                source,
                receipt,
                access,
            },
        );
        Ok(Value {
            constant: None,
            input: Input::From(id),
            row: Some(row),
        })
    }

    fn statement(&mut self, s: &mir::Statement<'tcx>) -> Check<()> {
        let span = s.source_info.span;
        match &s.kind {
            S::Assign(a) => {
                let value = match &a.1 {
                    Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_adt() => {
                        self.unit_constructor(a.0.local, c)?
                    }
                    Rvalue::Use(arg) => self.operand(arg, span)?,
                    Rvalue::Ref(_, kind, p) => self.borrow(*kind, *p, span)?,
                    Rvalue::Aggregate(k, args) => self.assemble(a.0.local, k, &args.raw, span)?,
                    _ => return Err(Error::Operand),
                };
                self.store(a.0.local, value, span)?;
            }
            S::StorageLive(local) => {
                if let Some(slot) = self.outline.named(*local) {
                    let var = &self.outline.vars[slot];
                    if var.uninitialized {
                        self.record(var.declared.end, var.token.first, Empty { slot });
                    }
                }
            }
            S::StorageDead(local) => {
                if let Some(value) = self.scratch[local.index()].take() {
                    let ty = self.body.local_decls[*local].ty;
                    if whole_value(ty) {
                        let env = rustc_middle::ty::TypingEnv::post_analysis(
                            self.tcx,
                            self.body.source.def_id(),
                        );
                        if ty.needs_drop(self.tcx, env) {
                            return Err(Error::RuntimeDrop);
                        }
                        self.discard(value, false)?;
                    }
                }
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

    fn destruction(&mut self, bb: BasicBlock, local: Local, replace: bool) -> Check<()> {
        let survives = self.retained.front() == Some(&bb);
        if survives {
            self.retained.pop_front();
        }
        if let Some(slot) = self.outline.named(local) {
            let live = self.named[slot].take();
            if survives != live.is_some() {
                return Err(Error::RuntimeDrop);
            }
            if let Some(value) = live {
                if replace {
                    if self
                        .replacement
                        .replace(Replacement {
                            slot,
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
            if let Some(value) = temp {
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
            Role::Private => {}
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
                        slice_of: None,
                        requires: vec![],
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
                    op.to,
                    Value {
                        input: Input::From(id),
                        row: Some(e.row),
                        constant: None,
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
            self.discarded += 1;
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
        for slot in 0..self.body.arg_count {
            let row = self.outline.vars[slot].token.first;
            let receipt = self.record(0, row, Enter { slot });
            self.named[slot] = Some(receipt);
        }

        let body = self.body;
        let mut bb = mir::START_BLOCK;
        let mut seen = BTreeSet::new();
        loop {
            self.arrive(bb)?;
            let block = &body[bb];
            if block.is_cleanup || !seen.insert(bb) {
                return Err(Error::Order);
            }
            for (statement_index, s) in block.statements.iter().enumerate() {
                let loc = mir::Location {
                    block: bb,
                    statement_index,
                };
                self.path.push(loc);
                if let S::StorageDead(l) = s.kind {
                    if self.dead.insert(l, self.path.len()).is_some() {
                        return Err(Error::Order);
                    }
                }
                if self.program.controls.contains(&loc) {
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
            self.path.push(body.terminator_loc(bb));
            let t = block.terminator();
            let loc = body.terminator_loc(bb);
            if let Some(&(index, role)) = self.program.formats.steps.get(&loc) {
                let T::Call {
                    target: Some(next), ..
                } = t.kind
                else {
                    return Err(Error::Order);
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
                let value = self.product(op.site, shape, vec![], op.result.clone());
                self.store(op.to, value, op.invocation.span)?;
                bb = next;
                continue;
            }
            bb = match &t.kind {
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
                    self.destruction(bb, place.local, *replace)?;
                    *target
                }
                // The compiler did not call a written function here.
                // Consume one scratch and forward its exact supplier.
                // The loan replay will verify the private call edges.
                T::Call {
                    call_source: mir::CallSource::OverloadedOperator,
                    args,
                    destination,
                    target: Some(target),
                    ..
                } => {
                    let [arg] = &args[..] else {
                        return Err(Error::Operand);
                    };
                    let value = self.operand(&arg.node, arg.span)?;
                    let Input::From(supplier) = value.input else {
                        return Err(Error::Operand);
                    };
                    self.slices.insert(self.path.len() - 1, supplier);
                    self.store(destination.local, value, t.source_info.span)?;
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
                    for arg in args.iter() {
                        let v = self.operand(&arg.node, arg.span)?;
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
                    let result = lowered::classify(self.tcx, ty, t.source_info.span)
                        .map_err(|_| Error::Operand)?;
                    let slice_of = if !id.is_local()
                        && self
                            .tcx
                            .is_diagnostic_item(rustc_span::Symbol::intern("string_as_str"), id)
                    {
                        let [Input::From(k)] = inputs[..] else {
                            return Err(Error::Operand);
                        };
                        Some(match self.events[k].action {
                            Borrow { source, access, .. }
                                if access.direct_shared()
                                    && self.outline.vars[source.slot].kind == Kind::STRING =>
                            {
                                source.slot
                            }
                            Read {
                                source,
                                mode: Mode::Copy,
                                ..
                            } if self.outline.vars[source.slot].kind
                                == Kind::Shared(super::words::Ground::String) =>
                            {
                                source.slot
                            }
                            _ => return Err(Error::Operand),
                        })
                    } else {
                        None
                    };
                    let mut requires = vec![];
                    if result.is_reference() {
                        let selected = if slice_of.is_some() {
                            vec![0]
                        } else {
                            let local = id.as_local().ok_or(Error::Operand)?;
                            self.program
                                .interfaces
                                .get(&local.local_def_index.as_u32())
                                .ok_or(Error::Operand)?
                                .selected
                                .clone()
                        };
                        for position in selected {
                            let site = *call.sites.get(position).ok_or(Error::Operand)?;
                            requires.push(Requirement { position, site });
                        }
                    }
                    let id = self.record(
                        part,
                        row,
                        Call {
                            path,
                            definition,
                            format: None,
                            slice_of,
                            requires,
                            args: inputs,
                            result,
                        },
                    );
                    self.store(
                        destination.local,
                        Value {
                            constant: None,
                            input: Input::From(id),
                            row: Some(row),
                        },
                        t.source_info.span,
                    )?;
                    *target
                }
                T::Return => break,
                _ => return Err(Error::Order),
            };
        }
        if !self.retained.is_empty() || self.replacement.is_some() {
            return Err(Error::RuntimeDrop);
        }
        if !self.outline.tests.is_empty() || !self.open.is_empty() {
            return Err(Error::Choices);
        }
        if !self.outline.borrows.is_empty()
            || self.outline.projection.is_some()
            || !self.outline.stores.is_empty()
            || !self.outline.builds.is_empty()
            || !self.outline.calculations.is_empty()
            || !self.outline.calls.is_empty()
            || !self.outline.discards.is_empty()
        {
            return Err(Error::Destination);
        }
        if self
            .named
            .iter()
            .zip(&self.outline.vars)
            .any(|(value, var)| value.is_some() && var.kind.needs_drop())
            || self
                .scratch
                .iter()
                .zip(self.body.local_decls.iter())
                .any(|(value, local)| value.is_some() && whole_value(local.ty))
        {
            return Err(Error::Ownership);
        }
        questions::finish(
            self.file,
            &self.outline,
            std::mem::take(&mut self.events),
            &self.parts,
            std::mem::take(&mut self.turns),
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

pub(super) fn check(
    tcx: TyCtxt<'_>,
    file: &File,
    def: LocalDefId,
    f: &Function,
    proposed: &Paths<History>,
    program: &lowered::Program,
) -> Check<Paths<Proof>> {
    // Neither the source paths nor their contents guide the walk.
    let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
    let elaboration = runtime::Runtime::new(tcx, &facts.body)?;
    let mut census = places::Census::new(tcx, &facts.body, program)?;
    let mut proofs = program.normal.try_map(|path| {
        Machine::for_path(tcx, file, def, program, &path.via, &elaboration)?
            .bindings(f)?
            .visit(&path.value, &mut census)
    })?;
    let verified = census.verify(tcx, &facts.body)?;
    if proofs.len() > 1 {
        control::join(&verified, program, &mut proofs)?;
    }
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
        if outline.vars.len() != f.bindings.len()
            || outline.block != f.body.block
            || outline.discards != f.discards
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
        let outline = Outline::read(tcx, file, def, body, program, via)?;
        let retained = elaboration.drops(body, program, via)?;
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
            slices: Default::default(),
            named: vec![None; outline.vars.len()],
            discarded: 0,
            scratch: (0..body.local_decls.len()).map(|_| None).collect(),
            outline,
            program,
            retained,
            replacement: None,
            last_store: None,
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
        Ok(Proof {
            cuts: self.cuts(&observed)?,
            events: observed.events.len(),
            gaps: observed.gaps.len(),
            answers: observed.gaps.iter().map(|g| g.slots.len()).sum(),
            drops,
            loans,
            string_view: self
                .tcx
                .get_diagnostic_item(rustc_span::Symbol::intern("string_as_str")),
            observed,
        })
    }
}

#[cfg(test)]
mod tests;
