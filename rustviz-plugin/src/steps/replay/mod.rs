//! Reconstruct the history from the compiler's actual operands,
//! ordinary successors and elaborated drops. The proposed events
//! enter only in compare(). No calls into the source interpreter.
mod construction;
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
    words::Ground,
    written::{Function, Place, Slot, TargetPath},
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

type Target = super::written::Target<Site>;

struct Replacement<'tcx> {
    place: mir::Place<'tcx>,
    // Even a candidate eliminated at a hole belongs to this
    // particular assignment and projection.
    value: Option<Id>,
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
    outline: Outline,
    program: &'a lowered::Chain,
    events: Vec<Event>,
    parts: Vec<usize>,
    /// A named local holds its entry or last installing instruction.
    named: Vec<Option<Id>>,
    /// Independent of the named local's own initialized bit.
    children: Vec<Vec<Option<Id>>>,
    /// A scratch carries its producer through to the consuming operand.
    scratch: Vec<Option<Value>>,
    /// Each generated address supplies one tuple position. Save
    /// the event here even when later arguments make more events.
    format_inputs: BTreeMap<mir::Local, Id>,
    /// A Drop terminator in front of a store has no new value operand
    /// itself. Wait for the store to identify the replacement row.
    replacement: Option<Replacement<'tcx>>,
    retained: VecDeque<runtime::Group>,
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

    fn available(&self, slot: Slot, field: Option<&Selection>) -> Check<Id> {
        let root = self.named[slot].ok_or(Error::Ownership)?;
        let children = &self.children[slot];
        match field {
            Some(_) if self.outline.vars[slot].kind.is_reference() => Ok(root),
            Some(f) => {
                let tree = self.outline.vars[slot].members.subtree(Some(f.index));
                if children[tree].iter().any(Option::is_none) {
                    return Err(Error::Ownership);
                }
                children[f.index].ok_or(Error::Ownership)
            }
            None if children.iter().all(Option::is_some) => Ok(root),
            None => Err(Error::Ownership),
        }
    }

    fn field_at(&self, p: mir::Place<'tcx>, base: Site, token: Site, at: Span) -> Check<Selection> {
        let slot = self.outline.named(p.local).ok_or(Error::Binding)?;
        let f = lowered::selection(
            self.tcx,
            self.body,
            self.file,
            p,
            (base, token),
            &self.outline.vars[slot].members,
            at,
        )
        .ok_or(Error::Operand)?;
        let d = self.outline.vars[slot]
            .members
            .get(f.index)
            .ok_or(Error::Binding)?;
        if d.definition != f.definition || !d.visible {
            return Err(Error::Binding);
        }
        Ok(f)
    }

    fn destination(&self, p: mir::Place<'tcx>, dest: Target, at: Span) -> Check<Option<Selection>> {
        let slot = dest.place.slot;
        if self.outline.named(p.local) != Some(slot) {
            return Err(Error::Destination);
        }
        match (dest.path, p.projection.as_ref()) {
            (TargetPath::Binding, []) | (TargetPath::Through(None), [mir::PlaceElem::Deref]) => {
                Ok(None)
            }
            (
                TargetPath::Through(Some(site)),
                [mir::PlaceElem::Deref, mir::PlaceElem::Field(..), ..],
            ) if matches!(self.outline.vars[slot].kind, Kind::Mutable(_)) => {
                self.field_at(p, dest.place.token, site, at).map(Some)
            }
            (TargetPath::Field(site), [mir::PlaceElem::Field(..), ..])
                if self.outline.vars[slot].mutable =>
            {
                self.field_at(p, dest.place.token, site, at).map(Some)
            }
            _ => Err(Error::Destination),
        }
    }

    fn projection(
        &self,
        p: mir::Place<'tcx>,
        span: Span,
        address: Option<BorrowKind>,
    ) -> Check<(Site, Selection)> {
        if span.from_expansion() {
            return Err(Error::Source);
        }
        let (base, token) = self
            .file
            .projected(span, address, p.is_indirect())
            .ok_or(Error::Source)?;
        Ok((base, self.field_at(p, base, token, span)?))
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
        if p.is_indirect() {
            if !matches!(operand, Operand::Copy(_)) {
                return Err(Error::Operand);
            }
            let ty = lowered::place_type(self.tcx, self.body, p, false).ok_or(Error::Operand)?;
            let result =
                lowered::classify(self.tcx, self.file, ty, span).map_err(|_| Error::Operand)?;
            let (source, field, part, row) = if lowered::member(self.tcx, self.body, p).is_some() {
                let (token, f) = self.projection(p, span, None)?;
                let slot = self.outline.named(local).ok_or(Error::Binding)?;
                (
                    Place { slot, token },
                    Some(f.clone()),
                    f.token.end,
                    f.token.last,
                )
            } else {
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
                (source, None, source.token.end, row)
            };
            if result.moves() {
                return Err(Error::Operand);
            }
            let receipt = self.named[source.slot].ok_or(Error::Ownership)?;
            let id = self.record(
                part,
                row,
                Load {
                    source,
                    field,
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
            if !p.projection.is_empty() {
                return Err(Error::Operand);
            }
            return self.scratch[local.index()].take().ok_or(Error::Operand);
        };
        let (token, field) = if p.projection.is_empty() {
            (token(self.file, span, false)?, None)
        } else {
            let (base, f) = self.projection(p, span, None)?;
            (base, Some(f))
        };
        let part = field.as_ref().map_or(token.end, |f| f.token.end);
        let receipt = self.available(slot, field.as_ref())?;
        // A move from anonymous storage can carry a copy. Only this
        // first read of the *named* place decides how it left the name.
        let moved = matches!(operand, Operand::Move(_));
        let ty = field
            .as_ref()
            .map_or(&self.outline.vars[slot].kind, |f| &f.ty);
        if moved != ty.moves() {
            return Err(Error::Ownership);
        }
        let mode = if moved {
            if let Some(f) = &field {
                self.children[slot][self.outline.vars[slot].members.subtree(Some(f.index))]
                    .fill(None);
            } else {
                self.named[slot] = None;
            }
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
                field,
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
    fn replace(
        &mut self,
        dest: Target,
        place: mir::Place<'tcx>,
        field: Option<&Selection>,
        part: usize,
        row: usize,
    ) -> Check<()> {
        let slot = dest.place.slot;
        if let Some(prior) = self.replacement.take() {
            if prior.place != place || prior.next != self.events.len() {
                return Err(Error::Order);
            }
            let Some(value) = prior.value else {
                return Ok(());
            };
            let action = match place.projection.as_ref() {
                [] => Drop {
                    value,
                    cause: Cause::Replace(slot),
                },
                [mir::PlaceElem::Deref, ..] => DropThrough {
                    target: dest.place,
                    field: field.cloned(),
                    receipt: value,
                },
                [mir::PlaceElem::Field(..), ..] => Drop {
                    value,
                    cause: Cause::Field {
                        slot,
                        index: field.ok_or(Error::Destination)?.index,
                    },
                },
                _ => return Err(Error::Destination),
            };
            let id = self.record(part, row, action);
            self.points[id] = prior.point;
        }
        Ok(())
    }

    fn store(&mut self, p: mir::Place<'tcx>, value: Value, span: Span) -> Check<()> {
        let dst = p.local;
        let through = p.is_indirect();
        let ty = lowered::place_type(self.tcx, self.body, p, true).ok_or(Error::Destination)?;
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
            let field = self.destination(p, store.target, span)?;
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
                        if through || field.is_some() || direct.replace(slot).is_some() {
                            return Err(Error::Destination);
                        }
                    }
                }
            }
            self.replace(store.target, p, field.as_ref(), part, row)?;
            if let (false, Some(field)) = (through, field.as_ref()) {
                let i = field.index;
                if self.named[slot].is_none()
                    || (self.children[slot][i].is_some() && field.ty.needs_drop())
                {
                    return Err(Error::Ownership);
                }
                let k = self.record(
                    part,
                    row,
                    WriteField {
                        target,
                        field: field.clone(),
                        input: value.input,
                    },
                );
                let members = &self.outline.vars[slot].members;
                if members
                    .parent_of(i)
                    .is_some_and(|j| self.children[slot][j].is_none())
                {
                    return Err(Error::Ownership);
                }
                self.children[slot][members.subtree(Some(i))].fill(Some(k));
                self.last_store = Some((target.token, row));
                return Ok(());
            }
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
                    && !matches!(prev,Some(Event{action:DropThrough{target:t,field:f,receipt:r},..}) if *t==target && *r==receipt && *f==field)
                {
                    return Err(Error::RuntimeDrop);
                }
                self.record(
                    part,
                    row,
                    Store {
                        target,
                        field,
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
            self.children[slot].fill(Some(receipt));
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
                || self.outline.stores.front().map(|s| s.target) != Some(target)
            {
                return Err(Error::Destination);
            }
            let source = target.place;
            let field = self.destination(dst, target, span)?;
            let receipt = self.available(source.slot, field.as_ref())?;
            let read = if matches!(target.path, TargetPath::Through(_)) {
                let ty = lowered::place_type(self.tcx, body, dst, true).ok_or(Error::Operand)?;
                let result =
                    lowered::classify(self.tcx, self.file, ty, span).map_err(|_| Error::Operand)?;
                Load {
                    source,
                    field,
                    receipt,
                    result,
                    implicit: true,
                    direct: None,
                }
            } else {
                Read {
                    source,
                    field,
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
                if place.projection.len() == 1
                    && !self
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
        let field = if lowered::member(self.tcx, self.body, place).is_some() {
            let (base, selected) = self.projection(place, span, Some(access.kind))?;
            if source.token != base
                || (!access.through
                    && access.kind != BorrowKind::Shared
                    && !self.outline.vars[source.slot].mutable)
            {
                return Err(Error::Binding);
            }
            Some(selected)
        } else {
            None
        };
        let part = field.as_ref().map_or(source.token.end, |f| f.token.end);
        let receipt = self.available(source.slot, field.as_ref())?;
        let row = source.token.first;
        let action = if share {
            Read {
                source,
                receipt,
                field,
                mode: Mode::Share,
            }
        } else {
            Borrow {
                source,
                field,
                receipt,
                access,
            }
        };
        let id = self.record(part, row, action);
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
        let through = p.is_indirect();
        if !p.projection.is_empty()
            && (!replace || lowered::place_type(self.tcx, self.body, p, true).is_none())
        {
            return Err(Error::RuntimeDrop);
        }
        let kept = if self.retained.front().is_some_and(|d| d.candidate == bb) {
            self.retained.pop_front()
        } else {
            None
        };
        let survives = kept.is_some();
        if let Some(slot) = self.outline.named(local) {
            let members = self.outline.vars[slot].owned();
            let live = if through {
                if kept.as_ref().is_some_and(|d| d.fields.is_some()) {
                    return Err(Error::RuntimeDrop);
                }
                Some(self.named[slot].ok_or(Error::Ownership)?)
            } else {
                let at = if p.projection.is_empty() {
                    None
                } else {
                    let (path, _, _) =
                        lowered::member(self.tcx, self.body, p).ok_or(Error::RuntimeDrop)?;
                    let i = members.index_of(&path).ok_or(Error::RuntimeDrop)?;
                    if !members[i].drops() || self.named[slot].is_none() {
                        return Err(Error::RuntimeDrop);
                    }
                    Some(i)
                };
                let receipt = match at {
                    None => self.named[slot].take(),
                    Some(i) => self.children[slot][i],
                };
                if receipt.is_some() && !members.is_empty() {
                    // A retained instruction pays the glue of its entire
                    // projected subtree. Two instructions may neither
                    // overlap nor skip any remaining destructible leaf.
                    let glue = |i: Option<usize>| {
                        members
                            .subtree(i)
                            .filter(|&j| members.leaf(j) && members[j].drops())
                    };
                    let mut due = glue(at).filter(|&i| self.children[slot][i].is_some());
                    let mut pay = |i| {
                        let mut count = 0;
                        for j in glue(i) {
                            if due.next() != Some(j) {
                                return Err(Error::RuntimeDrop);
                            }
                            count += 1;
                        }
                        if count == 0 {
                            return Err(Error::RuntimeDrop);
                        }
                        Ok(())
                    };
                    if let Some(group) = &kept {
                        if let Some(paths) = &group.fields {
                            if paths.is_empty() {
                                return Err(Error::RuntimeDrop);
                            }
                            for path in paths {
                                let i = members.index_of(path).ok_or(Error::RuntimeDrop)?;
                                if at == Some(i) || !members.contains_path(at, i) {
                                    return Err(Error::RuntimeDrop);
                                }
                                pay(Some(i))?;
                            }
                        } else {
                            pay(at)?;
                        }
                    }
                    if due.next().is_some() {
                        return Err(Error::RuntimeDrop);
                    }
                    if let Some(i) = at {
                        self.children[slot][members.subtree(Some(i))].fill(None);
                    }
                    receipt.filter(|_| survives)
                } else {
                    if kept.as_ref().is_some_and(|d| d.fields.is_some()) {
                        return Err(Error::RuntimeDrop);
                    }
                    receipt
                }
            };
            if survives != live.is_some() {
                return Err(Error::RuntimeDrop);
            }
            if replace {
                if self
                    .replacement
                    .replace(Replacement {
                        place: p,
                        value: live,
                        next: self.events.len(),
                        point: self.path.len(),
                    })
                    .is_some()
                {
                    return Err(Error::Order);
                }
            } else if let Some(value) = live {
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
        } else {
            let temp = self.scratch[local.index()].take();
            if survives != temp.is_some() || kept.as_ref().is_some_and(|d| d.fields.is_some()) {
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
                let event = if let Some(slot) = self.outline.named(input.source) {
                    let source = Place {
                        slot,
                        token: input.token,
                    };
                    let receipt =
                        if input.field.is_some() && self.outline.vars[slot].members.is_empty() {
                            // A packed operand of a final address in step 60.
                            self.named[slot].ok_or(Error::Ownership)?
                        } else {
                            self.available(slot, input.field.as_ref())?
                        };
                    let (at, row) = if input.before_call {
                        (source.token.end, source.token.first)
                    } else {
                        (op.site.end, op.site.last)
                    };
                    let field = input.field.clone();
                    let kind = &self.outline.vars[slot].kind;
                    let through = field.is_some() && kind.is_reference();
                    let op = match kind {
                        Kind::Shared(_) if through => Read {
                            source,
                            receipt,
                            field,
                            mode: Mode::Share,
                        },
                        _ => Borrow {
                            source,
                            receipt,
                            field,
                            access: Access {
                                kind: BorrowKind::Shared,
                                through,
                            },
                        },
                    };
                    self.record(at, row, op)
                } else {
                    let temp = self
                        .program
                        .formats
                        .scalars
                        .get(&input.source)
                        .ok_or(Error::Binding)?;
                    let value = self.scratch[input.source.index()]
                        .take()
                        .ok_or(Error::Operand)?;
                    let Input::From(k) = value.input else {
                        return Err(Error::Operand);
                    };
                    if !matches!(self.events[k].action, Call { format: None, .. })
                        || self.path.get(self.points[k] - 1) != Some(&temp.producer)
                        || self.parts[k] != input.token.end
                    {
                        return Err(Error::Operand);
                    }
                    k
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
            self.children[slot].fill(Some(receipt));
        }

        let body = self.body;
        let mut bb = mir::START_BLOCK;
        let mut seen = BTreeSet::new();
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
                let value = self.product(op.site, op.site.last, shape, vec![], op.result.clone());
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
                    let ty = lowered::place_type(self.tcx, self.body, *destination, true)
                        .ok_or(Error::Destination)?;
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
        if !self.format_inputs.is_empty()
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
    compare(
        "parts",
        std::slice::from_ref(&proposed.parts),
        std::slice::from_ref(&observed.parts),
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
                    || v.members != b.members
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
            path: vec![],
            named: vec![None; outline.vars.len()],
            children: outline
                .vars
                .iter()
                .map(|v| vec![None; v.owned().len()])
                .collect(),
            scratch: (0..body.local_decls.len()).map(|_| None).collect(),
            format_inputs: BTreeMap::new(),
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
        let drops = self.retained.iter().map(|d| d.candidate.index()).collect();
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
