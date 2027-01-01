//! Reconstruct the history from the compiler's actual operands,
//! ordinary successors and elaborated drops. The proposed events
//! enter only in compare(). No calls into the source interpreter.
mod construction;
mod loans;
mod outline;
mod parameters;
mod places;
mod questions;
mod runtime;

use super::{
    arithmetic::Step,
    file::{File, Site},
    formatting::instructions::Role,
    history::{Action::*, *},
    lowered,
    words::Ground,
    written::{Function, Place, Slot, Target},
    Kind, LocalDefId, Paths, TyCtxt,
};
use outline::{site, token, Outline};
use rustc_middle::mir::{
    self, BasicBlock, Body, Operand, Rvalue, StatementKind as S, TerminatorKind as T,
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
    // Preserve the actual immediate, including across a tail block.
    constant: Option<Constant>,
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
    /// Number of completed MIR operations at each event.
    points: Vec<usize>,
    /// Real initialization on the call edge for a unit delivered
    /// to an enclosing let after tail temporaries have gone.
    unit_inits: BTreeMap<Id, usize>,
    outline: Outline,
    program: &'a lowered::Chain,
    events: Vec<Event>,
    parts: Vec<usize>,
    /// A named local holds its entry or last installing instruction.
    named: Vec<Option<Id>>,
    /// A scratch carries its producer through to the consuming operand.
    scratch: Vec<Option<Value>>,
    /// Each generated address supplies one tuple position. Save
    /// the event here even when later arguments make more events.
    format_inputs: BTreeMap<mir::Local, Input>,
    /// A format result is delivered after argument storage ends.
    format_result: Option<(usize, usize, Option<Id>, Action)>,
    /// A Drop terminator in front of a store has no new value operand
    /// itself. Wait for the store to identify the replacement row.
    replacement: Option<Replacement>,
    retained: VecDeque<BasicBlock>,
    last_store: Option<(Site, usize)>,
    literal: Option<Site>,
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
                let c = value.constant.ok_or(Error::Operand)?;
                if !matches!(c.value, Literal::Scalar { .. })
                    || self.literal.replace(c.site).is_some()
                {
                    return Err(Error::Operand);
                }
            }
            let point = self.outline.tail.take().ok_or(Error::Scope)?;
            // The return place receives its value after every edit
            // cut, including one after a tail of type unit.
            self.record(point, row, Return { input: value.input });
        } else if let Some(slot) = self.outline.named(dst) {
            let store = self.outline.stores.pop_front().ok_or(Error::Destination)?;
            let target = store.target.place;
            if target.slot != slot || store.target.through != through {
                return Err(Error::Destination);
            }
            let part = store.point;
            let row = match (store.brace, &value.input) {
                (Some(b), Input::From(_))
                    if self.outline.vars[slot].kind.is_mutable_reference() =>
                {
                    let loc = *self.path.last().ok_or(Error::Destination)?;
                    let Some(S::Assign(a)) = self.body[loc.block]
                        .statements
                        .get(loc.statement_index)
                        .map(|s| &s.kind)
                    else {
                        return Err(Error::Destination);
                    };
                    if !matches!(&a.1, Rvalue::Ref(_,mir::BorrowKind::Mut{kind:mir::MutBorrowKind::Default},p)
                        if self.outline.named(p.local).is_none()
                        && matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref]))
                    {
                        return Err(Error::Destination);
                    }
                    b.last
                }
                (Some(b), Input::Constant)
                    if self.outline.vars[slot].kind == Kind::Value(Ground::Unit) =>
                {
                    b.last
                }
                (Some(_), Input::Constant) => token(self.file, span, false)?.first,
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
        let here = self.path.last().ok_or(Error::Operand)?;
        if let Some(&base) = self.program.temporaries.addresses.saved.get(here) {
            if place.as_local() != Some(base) || !access.direct_shared() {
                return Err(Error::Operand);
            }
            return self.scratch[base.index()].take().ok_or(Error::Operand);
        }
        if let Some(&(producer, site)) = self.program.temporaries.borrows.get(here) {
            let Some(Value {
                input: Input::From(k),
                ..
            }) = &self.scratch[place.local.index()]
            else {
                return Err(Error::Operand);
            };
            if *k + 1 != self.events.len()
                || self.parts[*k] != site.end
                || self.path.get(self.points[*k] - 1) != Some(&producer)
                || !matches!(self.events[*k].action, Call { .. } | Build { .. })
            {
                return Err(Error::Operand);
            }
            let id = self.record(
                site.end,
                site.last,
                Lend {
                    value: *k,
                    site,
                    access,
                },
            );
            return Ok(Value {
                constant: None,
                input: Input::From(id),
                row: Some(site.last),
            });
        }
        // A generated reborrow can still have the expansion span.
        // The private location and exact pointer are checked below.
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
                let outer = site(self.file, span)?;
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
        let outer = site(self.file, span)?;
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
                        self.discard(value, false)?;
                    }
                }
            }
            S::FakeRead(pair) => {
                if let Some(slot) = self.outline.named(pair.1.local) {
                    let v = &self.outline.vars[slot];
                    if v.kind.has_lifetimes() {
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
            if let Some(value) = temp {
                self.discard(value, true)?;
            }
        }
        Ok(())
    }

    fn end_temporary(&mut self, loc: mir::Location, l: mir::Local, site: Site) -> Check<()> {
        let temp = self.scratch[l.index()].take().ok_or(Error::Ownership)?;
        let Input::From(value) = temp.input else {
            return Err(Error::Operand);
        };
        let dropped = self.body.terminator_loc(loc.block) == loc;
        if dropped && self.retained.pop_front() != Some(loc.block) {
            return Err(Error::RuntimeDrop);
        }
        let id = self.record(
            site.end,
            site.last,
            EndTemporary {
                value,
                dropped,
                end: site.end,
            },
        );
        if id > 0
            && self.parts[id - 1] >= site.end
            && self.file.text.as_bytes().get(self.parts[id - 1]) == Some(&b'}')
        {
            // Rustc can write unit on the call edge. A semicolon
            // can intercept it up to the brace. Only an unobservable
            // unit receipt may wait through this destruction.
            match self.events[id - 1].action {
                Return { .. } if self.outline.unit_at_brace => {}
                Write { target, .. }
                    if self.outline.vars[target.slot].kind == Kind::UNIT
                        && target.token == self.outline.vars[target.slot].token
                        && self.named[target.slot] == Some(id - 1) =>
                {
                    self.named[target.slot] = Some(id);
                    let init = self
                        .unit_inits
                        .remove(&(id - 1))
                        .unwrap_or(self.points[id - 1]);
                    self.unit_inits.insert(id, init);
                }
                _ => return Ok(()),
            }
            self.events.swap(id - 1, id);
            self.parts.swap(id - 1, id);
            self.points[id - 1] = self.points[id];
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
                let event = if let Some(slot) = self.outline.named(input.source) {
                    let source = Place {
                        slot,
                        token: input.token,
                    };
                    let receipt = self.named[slot].ok_or(Error::Ownership)?;
                    let (at, row) = if input.before_call {
                        (source.token.end, source.token.first)
                    } else {
                        (op.site.end, op.site.last)
                    };
                    Input::From(self.record(
                        at,
                        row,
                        Borrow {
                            source,
                            receipt,
                            access: Access::SHARED,
                        },
                    ))
                } else {
                    let temp = self
                        .program
                        .formats
                        .temporaries
                        .get(&input.source)
                        .ok_or(Error::Binding)?;
                    let value = self.scratch[input.source.index()]
                        .take()
                        .ok_or(Error::Operand)?;
                    let k = match value.input {
                        Input::Computed(k) if matches!(self.events[k].action, Compute { .. }) => k,
                        Input::From(k)
                            if matches!(self.events[k].action, Call { .. } | Build { .. }) =>
                        {
                            k
                        }
                        _ => return Err(Error::Operand),
                    };
                    if self.path.get(self.points[k] - 1) != Some(&temp.producer)
                        || self.parts[k] != input.token.end
                    {
                        return Err(Error::Operand);
                    }
                    if temp.whole {
                        self.scratch[input.source.index()] = Some(value);
                        Input::From(self.record(
                            input.token.end,
                            input.token.last,
                            Lend {
                                value: k,
                                site: input.token,
                                access: Access::SHARED,
                            },
                        ))
                    } else {
                        value.input
                    }
                };
                if self.format_inputs.insert(input.local, event).is_some() {
                    return Err(Error::Order);
                }
            }
            Role::Consume => {
                let call = self.outline.take_call(op.path, None)?;
                let mut args = vec![];
                for input in &op.addresses {
                    let k = self
                        .format_inputs
                        .remove(&input.local)
                        .ok_or(Error::Operand)?;
                    args.push(k);
                }
                let sink = (!args.is_empty())
                    .then(|| self.record(call.point, call.finish, Complete { call: usize::MAX }));
                let action = Call {
                    path: op.path,
                    definition: op.definition.clone(),
                    parameters: vec![],
                    views: Default::default(),
                    format: Some(op.format.clone()),
                    args,
                    result: op.result.clone(),
                };
                let row = call.wait.max(call.finish);
                if self
                    .format_result
                    .replace((call.point, row, sink, action))
                    .is_some()
                {
                    return Err(Error::Order);
                }
            }
            Role::EndTemporary(l) => self.end_temporary(loc, l, op.site)?,
            Role::Deliver => {
                let (part, row, sink, action) = self.format_result.take().ok_or(Error::Order)?;
                if let Some(i) = sink {
                    let id = self.events.len();
                    let Complete { call } = &mut self.events[i].action else {
                        return Err(Error::Order);
                    };
                    *call = id;
                }
                if !matches!(action,Call{path,..} if path==op.path) {
                    return Err(Error::Order);
                }
                let id = self.record(part, row, action);
                self.store(
                    op.to.into(),
                    Value {
                        input: Input::From(id),
                        row: Some(row),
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
        let mut pending_array = None;
        loop {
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
                if let Some(&(owner, end)) = self.program.temporaries.ends.get(&loc) {
                    self.end_temporary(loc, owner, end)?;
                } else if let Some(&(index, role)) = self.program.formats.steps.get(&loc) {
                    self.formatting(loc, index, role)?;
                } else if let Some(step) = self.program.arithmetic.steps.get(&loc).cloned() {
                    self.arithmetic(loc, step)?;
                } else if self.program.vectors.arrays.contains_key(&loc) {
                    let S::Assign(store) = &s.kind else {
                        return Err(Error::Operand);
                    };
                    let Rvalue::Aggregate(_, args) = &store.1 else {
                        return Err(Error::Operand);
                    };
                    let values = args
                        .iter()
                        .map(|op| self.argument(op, s.source_info.span).map(Some))
                        .collect::<Check<Vec<_>>>()?;
                    if pending_array
                        .replace((loc, self.events.len(), values))
                        .is_some()
                    {
                        return Err(Error::Order);
                    }
                } else if !self.program.vectors.private.contains(&loc) {
                    self.statement(s)?;
                }
            }
            self.path.push(body.terminator_loc(bb));
            let t = block.terminator();
            let loc = body.terminator_loc(bb);
            if let Some(&(owner, end)) = self.program.temporaries.ends.get(&loc) {
                let T::Drop { target, .. } = t.kind else {
                    return Err(Error::Order);
                };
                self.end_temporary(loc, owner, end)?;
                bb = target;
                continue;
            }
            if let Some(&(index, role)) = self.program.formats.steps.get(&loc) {
                let next = match (role, &t.kind) {
                    (Role::EndTemporary(_), T::Drop { target, .. }) => *target,
                    (
                        _,
                        T::Call {
                            target: Some(target),
                            ..
                        },
                    ) => *target,
                    _ => return Err(Error::Order),
                };
                self.formatting(loc, index, role)?;
                bb = next;
                continue;
            }
            if self.program.vectors.private.contains(&loc) {
                let T::Call {
                    target: Some(next), ..
                } = t.kind
                else {
                    return Err(Error::Order);
                };
                bb = next;
                continue;
            }
            if let Some(op) = self.program.vectors.calls.get(&loc) {
                let T::Call {
                    ref args,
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
                let value = self.vector(op, &mut pending_array, args)?;
                self.store(destination, value, op.invocation.span)?;
                bb = next;
                continue;
            }
            bb = match &t.kind {
                T::Goto { target } => *target,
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
                    call_source,
                    ..
                } => {
                    let Operand::Constant(c) = func else {
                        return Err(Error::Operand);
                    };
                    let rustc_middle::ty::FnDef(id, params) = *c.const_.ty().kind() else {
                        return Err(Error::Operand);
                    };
                    let views = &self.program.temporaries.views;
                    if views.calls.contains_key(&loc) {
                        let [arg] = &args[..] else {
                            return Err(Error::Operand);
                        };
                        let value = self.operand(&arg.node, arg.span)?;
                        self.store(*destination, value, t.source_info.span)?;
                        bb = *target;
                        continue;
                    }
                    let views = views.arguments.get(&loc).cloned().unwrap_or_default();
                    let definition = self.tcx.def_path_str(id);
                    let reference_call = self
                        .tcx
                        .get_diagnostic_item(rustc_span::Symbol::intern("from_fn"))
                        != Some(id)
                        && args.iter().any(|arg| {
                            arg.node
                                .ty(&self.body.local_decls, self.tcx)
                                .walk()
                                .any(|p| p.as_region().is_some())
                        });
                    // fn_span can cover the arguments too. The function
                    // operand carries the path itself, possibly grouped.
                    let path = self.outline.callee(self.file, c.span, *call_source)?;
                    let call = self.outline.take_call(path, Some(id))?;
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
                    let result = lowered::classify(self.tcx, self.file, ty, t.source_info.span)
                        .map_err(|_| Error::Operand)?;
                    let id = self.record(
                        part,
                        row,
                        Call {
                            path,
                            definition,
                            parameters: if reference_call || result.has_lifetimes() {
                                parameters::positions(self.tcx, id, params)?
                            } else {
                                vec![]
                            },
                            format: None,
                            views,
                            args: inputs,
                            result,
                        },
                    );
                    self.store(
                        *destination,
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
        if pending_array.is_some()
            || self.format_result.is_some()
            || !self.format_inputs.is_empty()
            || !self.outline.borrows.is_empty()
            || !self.outline.loads.is_empty()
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
                .any(|(value, local)| value.is_some() && tracked_result(local.ty))
        {
            return Err(Error::Ownership);
        }
        questions::finish(
            self.file,
            &self.outline,
            std::mem::take(&mut self.events),
            &self.parts,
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
    program: &lowered::Chain,
) -> Check<Paths<Proof>> {
    // The walk is independent of the source paths and their contents.
    let proofs = program
        .normal
        .try_map(|path| Machine::load(tcx, file, def, f, program)?.observe(&path.value))?;
    for (history, proof) in proposed.pair(&proofs).ok_or(Error::Choices)? {
        agree(history, &proof.observed)?;
    }
    Ok(proofs)
}

impl<'a, 'tcx: 'a> Machine<'a, 'tcx> {
    fn load(
        tcx: TyCtxt<'tcx>,
        file: &'a File,
        def: LocalDefId,
        f: &Function,
        program: &'a lowered::Chain,
    ) -> Check<Self> {
        let machine = Self::from_compiler(tcx, file, def, program)?;
        let outline = &machine.outline;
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
        Ok(machine)
    }

    fn from_compiler(
        tcx: TyCtxt<'tcx>,
        file: &'a File,
        def: LocalDefId,
        program: &'a lowered::Chain,
    ) -> Check<Self> {
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let body = &facts.body;
        let outline = Outline::read(tcx, file, def, body, program)?;
        let retained = runtime::drops(tcx, body)?;
        Ok(Self {
            tcx,
            file,
            body,
            facts,
            points: vec![],
            unit_inits: BTreeMap::new(),
            path: vec![],
            named: vec![None; outline.vars.len()],
            scratch: (0..body.local_decls.len()).map(|_| None).collect(),
            format_inputs: BTreeMap::new(),
            format_result: None,
            outline,
            program,
            retained,
            replacement: None,
            last_store: None,
            literal: None,
            events: Vec::new(),
            parts: Vec::new(),
        })
    }

    fn observe(mut self, blocks: &[usize]) -> Check<Proof> {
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
        places::check(&self, &observed)?;
        let loans = loans::check(&self, &mut observed)?;
        let literal = self.literal;
        Ok(Proof {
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
